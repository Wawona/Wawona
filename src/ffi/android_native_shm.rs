//! Android proof-only adapter: actual WawonaCore local Wayland SHM client
//! and stock ANativeWindow CPU buffer queue. No remote bridge, scene/window
//! management, GPU import or physical scanout claim. Explicit input proof
//! admits one single-contact gesture through the shared compositor seat.
use super::{
    api::WawonaCore,
    cpu_shm::{byte_span, copy_shm32_to_rgba, map_view_to_client, Shm32Format},
    local_shm_probe,
    types::{BufferData, BufferFormat, WindowId},
};
use anyhow::{bail, Context, Result};
use std::{
    collections::VecDeque,
    ffi::c_void,
    net::Shutdown,
    os::fd::FromRawFd,
    os::unix::net::UnixStream,
    ptr::{self, NonNull},
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

const RGBA8888: i32 = 1; // AHardwareBuffer_FORMAT_R8G8B8A8_UNORM
const MAX_DIM: i32 = 16384;

#[repr(C)]
struct NativeWindowBuffer {
    width: i32,
    height: i32,
    stride_pixels: i32,
    format: i32,
    bits: *mut c_void,
    reserved: [u32; 6],
}
const _: () = {
    assert!(std::mem::offset_of!(NativeWindowBuffer, bits) == 16);
    assert!(std::mem::offset_of!(NativeWindowBuffer, reserved) == 24);
    assert!(std::mem::size_of::<NativeWindowBuffer>() == 48);
};

#[link(name = "android")]
extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
    fn ANativeWindow_setBuffersGeometry(
        window: *mut c_void,
        width: i32,
        height: i32,
        format: i32,
    ) -> i32;
    fn ANativeWindow_lock(
        window: *mut c_void,
        out: *mut NativeWindowBuffer,
        dirty: *mut c_void,
    ) -> i32;
    fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
}

struct NativeWindow {
    raw: NonNull<c_void>,
    geometry: Option<(u32, u32)>,
}
// JNI acquires an independent ANativeWindow reference. The worker becomes
// the sole owner of that reference and of all buffer-lock/post operations.
unsafe impl Send for NativeWindow {}
impl Drop for NativeWindow {
    fn drop(&mut self) {
        unsafe { ANativeWindow_release(self.raw.as_ptr()) }
    }
}

impl NativeWindow {
    fn post(
        &mut self,
        pixels: &[u8],
        width: u32,
        height: u32,
        stride: u32,
        format: Shm32Format,
    ) -> Result<()> {
        let required = byte_span(width, height, stride as usize)
            .map_err(|e| anyhow::anyhow!("source layout {e:?}"))?;
        if pixels.len() < required {
            bail!("SHM source truncated");
        }
        if self.geometry != Some((width, height)) {
            let result = unsafe {
                ANativeWindow_setBuffersGeometry(
                    self.raw.as_ptr(),
                    width as i32,
                    height as i32,
                    RGBA8888,
                )
            };
            if result != 0 {
                bail!("Android buffer geometry refused: {result}");
            }
            self.geometry = Some((width, height));
        }
        let mut buffer = std::mem::MaybeUninit::<NativeWindowBuffer>::uninit();
        let locked =
            unsafe { ANativeWindow_lock(self.raw.as_ptr(), buffer.as_mut_ptr(), ptr::null_mut()) };
        if locked != 0 {
            bail!("Android native window lock refused: {locked}");
        }
        let buffer = unsafe { buffer.assume_init() };
        // NDK guarantees stride is in pixels. Validate the actual native
        // geometry/format rather than assuming the requested size.
        let copied = (|| -> Result<()> {
            if buffer.bits.is_null()
                || buffer.width != width as i32
                || buffer.height != height as i32
                || buffer.format != RGBA8888
                || buffer.stride_pixels < buffer.width
            {
                bail!("Android returned incompatible native buffer");
            }
            let native_stride = (buffer.stride_pixels as usize)
                .checked_mul(4)
                .context("native stride overflow")?;
            let span = byte_span(width, height, native_stride)
                .map_err(|e| anyhow::anyhow!("native layout {e:?}"))?;
            // The locked ANativeWindow_Buffer owns at least this checked
            // visible span until unlock; no retained pointer crosses frames.
            let destination =
                unsafe { std::slice::from_raw_parts_mut(buffer.bits.cast::<u8>(), span) };
            copy_shm32_to_rgba(
                pixels,
                width,
                height,
                stride as usize,
                format,
                destination,
                native_stride,
            )
            .map_err(|e| anyhow::anyhow!("CPU SHM copy {e:?}"))
        })();
        // NDK has no cancel-lock function. Release the lock even on refusal,
        // but never acknowledge the client's buffer or claim a posted frame.
        let posted = unsafe { ANativeWindow_unlockAndPost(self.raw.as_ptr()) };
        copied?;
        if posted != 0 {
            bail!("Android native window post refused: {posted}");
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct TouchEvent {
    action: i32,
    id: i32,
    x: f64,
    y: f64,
    time: u32,
}

struct Shared {
    stop: Arc<AtomicBool>,
    client: Arc<AtomicU32>,
    posted: AtomicI32,
    cleaned: AtomicI32,
    dimensions: AtomicU64,
    touches: Mutex<VecDeque<TouchEvent>>,
    touch_refused: AtomicBool,
}
fn pack_size(w: i32, h: i32) -> Option<u64> {
    (w > 0 && h > 0 && w <= MAX_DIM && h <= MAX_DIM).then_some((w as u64) << 32 | h as u64)
}
fn unpack_size(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

struct CoreGuard(Arc<WawonaCore>);
impl Drop for CoreGuard {
    fn drop(&mut self) {
        let _ = self.0.stop();
    }
}
struct FixtureGuard {
    socket: UnixStream,
    join: Option<thread::JoinHandle<()>>,
}
impl Drop for FixtureGuard {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn run_proof(window: &mut NativeWindow, shared: &Arc<Shared>, id: i64) -> Result<()> {
    let core = CoreGuard(WawonaCore::new());
    let mut extent = shared.dimensions.load(Ordering::Acquire);
    let (w, h) = unpack_size(extent);
    core.0.set_output_size(w, h, 1.0);
    core.0.start(Some(format!("wawona-shm-proof-{id}")))?;
    let input_proof = cfg!(feature = "android-local-shm-input-proof");
    if input_proof {
        core.0.set_host_seat_mode(0);
        core.0.set_touch_pointer_emulation(false);
    }
    let (fd, _client_id) = core.0.create_test_client_socket()?;
    // The API transfers ownership of this admitted connected fd.
    let socket = unsafe { UnixStream::from_raw_fd(fd) };
    let cancellation = socket.try_clone()?;
    let progress = shared.client.clone();
    let stop = shared.stop.clone();
    let client = thread::Builder::new()
        .name("wawona-genuine-shm-client".into())
        .spawn(move || {
            if let Err(error) = local_shm_probe::run(socket, stop.clone(), progress.clone()) {
                if !stop.load(Ordering::Acquire) {
                    eprintln!("Android local SHM client error: {error:#}");
                    progress.fetch_or(1 << 31, Ordering::Release);
                }
            }
        })?;
    let fixture = FixtureGuard {
        socket: cancellation,
        join: Some(client),
    };
    let socket_path = std::path::PathBuf::from(core.0.get_socket_path());
    let result = (|| -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(if input_proof { 100 } else { 30 });
        let expected = if input_proof { 3 } else { 2 };
        let mut selected_surface = None;
        let mut active_touch: Option<(i32, WindowId)> = None;
        while !shared.stop.load(Ordering::Acquire) {
            let size = shared.dimensions.load(Ordering::Acquire);
            if size != extent {
                extent = size;
                let (w, h) = unpack_size(size);
                core.0.set_output_size(w, h, 1.0);
            }
            core.0.process_events();
            if input_proof {
                if shared.touch_refused.load(Ordering::Acquire) {
                    bail!("native touch ingress refused");
                }
                let events = {
                    let mut queue = shared
                        .touches
                        .lock()
                        .map_err(|_| anyhow::anyhow!("native touch queue poisoned"))?;
                    queue.drain(..).collect::<Vec<_>>()
                };
                for event in events {
                    match event.action {
                        0 => {
                            if active_touch.is_some() {
                                bail!("duplicate diagnostic touch down");
                            }
                            let target = selected_surface.context("no presented touch target")?;
                            let windows: Vec<_> = core
                                .0
                                .get_windows()
                                .into_iter()
                                .filter(|id| {
                                    core.0
                                        .get_window_info(*id)
                                        .is_some_and(|info| info.surface_id.id == target)
                                })
                                .collect();
                            if windows.len() != 1 {
                                bail!("ambiguous actual touch surface ownership");
                            }
                            let id = windows[0];
                            core.0
                                .inject_touch_down(id, event.id, event.x, event.y, event.time)?;
                            active_touch = Some((event.id, id));
                        }
                        2 if active_touch.is_some_and(|(id, _)| id == event.id) => core
                            .0
                            .inject_touch_motion(event.id, event.x, event.y, event.time)?,
                        1 if active_touch.is_some_and(|(id, _)| id == event.id) => {
                            core.0.inject_touch_up(event.id, event.time)?;
                            active_touch = None;
                        }
                        _ => bail!("invalid single-contact event sequence"),
                    }
                    core.0.inject_touch_frame();
                }
            }
            for _ in 0..8 {
                let Some(event) = core.0.pop_pending_buffer() else {
                    break;
                };
                let surface = event.surface_id;
                if selected_surface.is_some_and(|id| id != surface.id) {
                    bail!("unexpected second surface in local single-client proof");
                }
                selected_surface = Some(surface.id);
                let buffer_id = event.buffer.id;
                let BufferData::Shm {
                    pixels,
                    width,
                    height,
                    format,
                    stride,
                } = event.buffer.data
                else {
                    bail!("local SHM proof received non-SHM buffer");
                };
                let format = match format {
                    BufferFormat::Argb8888 => Shm32Format::Argb8888,
                    BufferFormat::Xrgb8888 => Shm32Format::Xrgb8888,
                    _ => bail!("local CPU proof refuses non-admitted pixel format"),
                };
                if shared.posted.load(Ordering::Acquire) >= expected || width != 96 || height != 64
                {
                    bail!("unexpected actual local SHM client buffer");
                }
                window.post(&pixels, width, height, stride, format)?;
                // The native target now owns a copy; only pace/release the real
                // SHM buffer. Never call notify_displayed or fabricate scanout.
                core.0.notify_buffer_consumed(
                    surface,
                    Some(buffer_id),
                    crate::core::Compositor::timestamp_ms(),
                );
                shared.posted.fetch_add(1, Ordering::Release);
            }
            let progress = shared.client.load(Ordering::Acquire);
            if progress & (1 << 31) != 0 {
                bail!("real Wayland client failed");
            }
            if Instant::now() > deadline
                && (progress & (if input_proof { 127 } else { 15 })
                    != (if input_proof { 127 } else { 15 })
                    || shared.posted.load(Ordering::Acquire) != expected)
            {
                bail!("real local SHM commit/release deadline exceeded");
            }
            thread::sleep(Duration::from_millis(16));
        }
        Ok(())
    })();
    shared.stop.store(true, Ordering::Release);
    drop(fixture);
    let stopped = core.0.stop().is_ok() && !core.0.is_running() && !socket_path.exists();
    shared
        .cleaned
        .store(if stopped { 1 } else { -1 }, Ordering::Release);
    result?;
    if !stopped {
        bail!("local compositor did not stop/remove its actual socket");
    }
    Ok(())
}

struct Session {
    id: i64,
    shared: Arc<Shared>,
    done: mpsc::Receiver<()>,
    join: Option<thread::JoinHandle<()>>,
}
static NEXT_ID: AtomicI64 = AtomicI64::new(1);
fn registry() -> &'static Mutex<Option<Session>> {
    static S: OnceLock<Mutex<Option<Session>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

#[no_mangle]
pub extern "system" fn Java_exact_local_wawona_1present_SharedNativeShm_nativeStart(
    env: *mut c_void,
    _receiver: *mut c_void,
    surface: *mut c_void,
    width: i32,
    height: i32,
) -> i64 {
    let Some(size) = pack_size(width, height) else {
        return 0;
    };
    if env.is_null() || surface.is_null() {
        return 0;
    }
    let Ok(mut current) = registry().lock() else {
        return 0;
    };
    if current.is_some() {
        return 0;
    } // explicit one proof surface per process
    let Some(raw) = NonNull::new(unsafe { ANativeWindow_fromSurface(env, surface) }) else {
        return 0;
    };
    let mut window = NativeWindow {
        raw,
        geometry: None,
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if id <= 0 {
        return 0;
    }
    let shared = Arc::new(Shared {
        stop: Arc::new(AtomicBool::new(false)),
        client: Arc::new(AtomicU32::new(0)),
        posted: AtomicI32::new(0),
        cleaned: AtomicI32::new(0),
        dimensions: AtomicU64::new(size),
        touches: Mutex::new(VecDeque::new()),
        touch_refused: AtomicBool::new(false),
    });
    let worker = shared.clone();
    let (tx, done) = mpsc::sync_channel(1);
    let Ok(join) = thread::Builder::new()
        .name("wawona-android-cpu-proof".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_proof(&mut window, &worker, id)
            }));
            if !matches!(result, Ok(Ok(()))) {
                worker.posted.store(-1, Ordering::Release);
            }
            drop(window);
            let _ = tx.send(());
        })
    else {
        return 0;
    };
    *current = Some(Session {
        id,
        shared,
        done,
        join: Some(join),
    });
    id
}

#[no_mangle]
pub extern "system" fn Java_exact_local_wawona_1present_SharedNativeShm_nativeResize(
    _env: *mut c_void,
    _receiver: *mut c_void,
    id: i64,
    width: i32,
    height: i32,
) -> u8 {
    let Some(size) = pack_size(width, height) else {
        return 0;
    };
    let Ok(current) = registry().lock() else {
        return 0;
    };
    let Some(s) = current.as_ref().filter(|s| s.id == id) else {
        return 0;
    };
    s.shared.dimensions.store(size, Ordering::Release);
    1
}
#[no_mangle]
pub extern "system" fn Java_exact_local_wawona_1present_SharedNativeShm_nativeStatus(
    _env: *mut c_void,
    _receiver: *mut c_void,
    id: i64,
) -> i32 {
    let Ok(current) = registry().lock() else {
        return -1;
    };
    let Some(s) = current.as_ref().filter(|s| s.id == id) else {
        return -1;
    };
    let posted = s.shared.posted.load(Ordering::Acquire);
    if posted < 0 {
        return -1;
    }
    posted | ((s.shared.client.load(Ordering::Acquire) & 127) as i32) << 8
}
#[no_mangle]
pub extern "system" fn Java_exact_local_wawona_1present_SharedNativeShm_nativeTouch(
    _env: *mut c_void,
    _receiver: *mut c_void,
    session: i64,
    action: i32,
    id: i32,
    x: f32,
    y: f32,
    width: i32,
    height: i32,
    event_time: i64,
) -> u8 {
    if !cfg!(feature = "android-local-shm-input-proof") {
        return 0;
    }
    let Ok(current) = registry().lock() else {
        return 0;
    };
    let Some(s) = current.as_ref().filter(|s| s.id == session) else {
        return 0;
    };
    let ready = s.shared.posted.load(Ordering::Acquire) == 2
        && s.shared.client.load(Ordering::Acquire) & 15 == 15;
    if !ready {
        return 0;
    }
    let Some((x, y)) = map_view_to_client(x, y, width, height, 96, 64) else {
        s.shared.touch_refused.store(true, Ordering::Release);
        return 0;
    };
    if !matches!(action, 0 | 1 | 2) || id < 0 || event_time < 0 {
        s.shared.touch_refused.store(true, Ordering::Release);
        return 0;
    }
    let Ok(mut queue) = s.shared.touches.lock() else {
        return 0;
    };
    if queue.len() >= 128 {
        s.shared.touch_refused.store(true, Ordering::Release);
        return 0;
    }
    queue.push_back(TouchEvent {
        action,
        id,
        x,
        y,
        time: event_time as u32,
    });
    1
}

#[no_mangle]
pub extern "system" fn Java_exact_local_wawona_1present_SharedNativeShm_nativeStop(
    _env: *mut c_void,
    _receiver: *mut c_void,
    id: i64,
) -> i32 {
    let Ok(mut current) = registry().lock() else {
        return 0;
    };
    let Some(s) = current.as_mut().filter(|s| s.id == id) else {
        return 0;
    };
    s.shared.stop.store(true, Ordering::Release);
    // SurfaceHolder destruction cannot free the worker's native window
    // until drawing has stopped. On timeout, retain ownership and refuse
    // any replacement rather than freeing a live native pointer.
    if s.done.recv_timeout(Duration::from_millis(500)).is_err() {
        return 0;
    }
    let joined = s.join.take().is_some_and(|join| join.join().is_ok());
    let cleaned = joined && s.shared.cleaned.load(Ordering::Acquire) == 1;
    *current = None;
    if cleaned {
        1
    } else {
        -1
    }
}
