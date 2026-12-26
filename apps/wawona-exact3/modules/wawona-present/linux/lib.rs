//! Native GTK surface adapter for explicitly selected local CPU clients.
//! Remote SSH/bridge negotiation, input and native toplevel integration are
//! separate acceptance gates; this adapter never substitutes fabricated frames.
use super::api::wayland_present::{Events, Implementation, Props};
use exact_linux::desktop::views::gtk::{self, prelude::*};
use gtk::{gdk, glib};
use std::{
    cell::Cell,
    ffi::{CString, c_char, c_void},
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, TryRecvError},
    },
    thread,
    time::Duration,
};

#[repr(C)]
struct Buffer {
    window_id: u64,
    surface_id: u32,
    buffer_id: u64,
    width: u32,
    height: u32,
    stride: u32,
    format: u32,
    pixels: *mut u8,
    size: usize,
    capacity: usize,
    iosurface_id: u32,
    cpu_y_flip: u8,
    pad_present: [u8; 3],
    top_origin_row_reverse: u8,
    pad_scale: [u8; 3],
    buffer_scale: u32,
    content_seq: u64,
}
const _: () = {
    assert!(std::mem::offset_of!(Buffer, size) == 48);
    assert!(std::mem::offset_of!(Buffer, content_seq) == 80);
};
#[link(name = "wawona")]
unsafe extern "C" {
    fn WWNCoreNew() -> *mut c_void;
    fn WWNCoreStartIsolated(core: *mut c_void, socket: *const c_char) -> bool;
    fn WWNCoreStop(core: *mut c_void) -> bool;
    fn WWNCoreFree(core: *mut c_void);
    fn WWNCoreProcessEvents(core: *mut c_void) -> bool;
    fn WWNCoreSetOutputSize(core: *mut c_void, width: u32, height: u32, scale: f32);
    fn WWNCorePopPendingBuffer(core: *mut c_void) -> *mut Buffer;
    fn WWNBufferDataFree(buffer: *mut Buffer);
}
struct Core(*mut c_void);
impl Drop for Core {
    fn drop(&mut self) {
        unsafe {
            WWNCoreStop(self.0);
            WWNCoreFree(self.0);
        }
    }
}
struct Pending(*mut Buffer);
impl Drop for Pending {
    fn drop(&mut self) {
        unsafe {
            WWNBufferDataFree(self.0);
        }
    }
}
struct Runtime(PathBuf);
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Runtime {
    fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // The directory creation is exclusive; never remove an existing path.
        let base = std::env::temp_dir().canonicalize()?;
        for _ in 0..128 {
            let path = base.join(format!(
                "wwn-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "private session path unavailable",
        ))
    }
}
struct Client(Child);
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Frame {
    width: i32,
    height: i32,
    bytes: Vec<u8>,
}
fn frame(p: &Pending) -> Option<Frame> {
    copy_buffer(unsafe { &*p.0 })
}
fn copy_buffer(b: &Buffer) -> Option<Frame> {
    let (w, h, stride) = (b.width as usize, b.height as usize, b.stride as usize);
    let row = w.checked_mul(4)?;
    let len = stride.checked_mul(h)?;
    if w == 0
        || h == 0
        || w > 8192
        || h > 8192
        || stride < row
        || len > b.size
        || b.size > 64 * 1024 * 1024
        || b.iosurface_id != 0
        || b.format > 1
        || b.pixels.is_null()
    {
        return None;
    }
    let source = unsafe { std::slice::from_raw_parts(b.pixels, len) };
    let mut bytes = Vec::with_capacity(row * h);
    for y in 0..h {
        let sy = if b.top_origin_row_reverse != 0 {
            h - 1 - y
        } else {
            y
        };
        bytes.extend_from_slice(&source[sy * stride..sy * stride + row]);
    }
    if b.format == 1 {
        for p in bytes.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    Some(Frame {
        width: w as i32,
        height: h as i32,
        bytes,
    })
}
fn run_local(stop: &AtomicBool, tx: &mpsc::SyncSender<Frame>) -> Result<(), String> {
    let dir = Runtime::new().map_err(|e| e.to_string())?;
    let socket = dir.0.join("wayland-0");
    let path = CString::new(socket.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
    let raw = unsafe { WWNCoreNew() };
    if raw.is_null() {
        return Err("core unavailable".into());
    }
    let core = Core(raw);
    unsafe {
        WWNCoreSetOutputSize(raw, 800, 600, 1.0);
    }
    if !unsafe { WWNCoreStartIsolated(raw, path.as_ptr()) } {
        return Err("local Wayland server unavailable".into());
    }
    // Only this explicit trusted development fixture is admitted. No shell,
    // arbitrary command from a profile, nor inherited WAYLAND_SOCKET.
    let mut client = Client(
        Command::new("gtk4-demo")
            .env("XDG_RUNTIME_DIR", &dir.0)
            .env("WAYLAND_DISPLAY", "wayland-0")
            .env("GDK_BACKEND", "wayland")
            .env("GSK_RENDERER", "cairo")
            .env_remove("WAYLAND_SOCKET")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?,
    );
    while !stop.load(Ordering::Acquire) {
        if client.0.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("local client exited".into());
        }
        if !unsafe { WWNCoreProcessEvents(core.0) } {
            return Err("local compositor dispatch failed".into());
        }
        // Bounded work per turn. Latest frame wins; do not accumulate stale pixels.
        let mut latest = None;
        for _ in 0..32 {
            let p = unsafe { WWNCorePopPendingBuffer(core.0) };
            if p.is_null() {
                break;
            }
            if let Some(f) = frame(&Pending(p)) {
                latest = Some(f)
            }
        }
        if let Some(f) = latest {
            if let Err(mpsc::TrySendError::Disconnected(_)) = tx.try_send(f) {
                break;
            }
        }
        thread::sleep(Duration::from_millis(8));
    }
    Ok(())
}
struct Session {
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
    tick: Option<glib::SourceId>,
    tick_alive: Rc<Cell<bool>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.tick.take() {
            if self.tick_alive.replace(false) {
                t.remove();
            }
        }
        // The core and child are owned and cleaned up by the worker, never by GTK.
        if let Some(join) = self.join.take() {
            let _ = thread::Builder::new()
                .name("wawona-local-cleanup".into())
                .spawn(move || {
                    let _ = join.join();
                });
        }
    }
}
pub struct WaylandPresent {
    root: gtk::Box,
    picture: gtk::Picture,
    status: gtk::Label,
    session: Option<Session>,
    key: Option<String>,
}
impl Implementation for WaylandPresent {
    fn new(_events: Events) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let status = gtk::Label::new(Some("No client attached"));
        status.set_wrap(true);
        let picture = gtk::Picture::new();
        picture.set_hexpand(true);
        picture.set_vexpand(true);
        picture.set_can_shrink(true);
        root.append(&status);
        root.append(&picture);
        Self {
            root,
            picture,
            status,
            session: None,
            key: None,
        }
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn update(&mut self, props: Props) {
        let local = props.port_command.as_deref() == Some("gtk4-demo")
            && props.host.as_deref().unwrap_or("").is_empty()
            && props.user.as_deref().unwrap_or("").is_empty()
            && props.port.as_deref().unwrap_or("").is_empty();
        let key = if local {
            Some(format!(
                "{}:{}",
                props.machine_id,
                props.client_key.as_deref().unwrap_or("")
            ))
        } else {
            None
        };
        if key == self.key && self.session.is_some() {
            return;
        }
        self.session.take();
        self.key = key;
        self.picture.set_paintable(None::<&gdk::Paintable>);
        if !local {
            self.status
                .set_text("Remote bridge is not connected on this Linux build");
            return;
        }
        self.status
            .set_text("Starting local Wayland development client…");
        let (frames, rx) = mpsc::sync_channel(1);
        let (result_tx, result_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let join = match thread::Builder::new()
            .name("wawona-local-client".into())
            .spawn(move || {
                let _ = result_tx.send(run_local(&flag, &frames));
            }) {
            Ok(j) => j,
            Err(e) => {
                self.status
                    .set_text(&format!("Local client unavailable: {e}"));
                return;
            }
        };
        let picture = self.picture.clone();
        let status = self.status.clone();
        let tick_alive = Rc::new(Cell::new(true));
        let alive = tick_alive.clone();
        let tick = glib::timeout_add_local(Duration::from_millis(16), move || {
            if let Ok(f) = rx.try_recv() {
                let stride = f.width as usize * 4;
                let bytes = glib::Bytes::from_owned(f.bytes);
                let texture = gdk::MemoryTexture::new(
                    f.width,
                    f.height,
                    gdk::MemoryFormat::B8g8r8a8Premultiplied,
                    &bytes,
                    stride,
                );
                picture.set_paintable(Some(&texture));
                status.set_text("Local CPU client preview · input not connected");
            }
            match result_rx.try_recv() {
                Ok(Err(e)) => {
                    picture.set_paintable(None::<&gdk::Paintable>);
                    status.set_text(&format!("Local client unavailable: {e}"));
                    alive.set(false);
                    return glib::ControlFlow::Break;
                }
                Ok(Ok(())) | Err(TryRecvError::Disconnected) => {
                    status.set_text("Local client stopped");
                    alive.set(false);
                    return glib::ControlFlow::Break;
                }
                Err(TryRecvError::Empty) => {}
            }
            glib::ControlFlow::Continue
        });
        self.session = Some(Session {
            stop,
            join: Some(join),
            tick: Some(tick),
            tick_alive,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn padded_xrgb_rows_and_top_origin_are_preserved() {
        let mut pixels = [1u8, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0];
        let mut b = Buffer {
            window_id: 0,
            surface_id: 0,
            buffer_id: 0,
            width: 1,
            height: 2,
            stride: 8,
            format: 1,
            pixels: pixels.as_mut_ptr(),
            size: pixels.len(),
            capacity: pixels.len(),
            iosurface_id: 0,
            cpu_y_flip: 0,
            pad_present: [0; 3],
            top_origin_row_reverse: 1,
            pad_scale: [0; 3],
            buffer_scale: 1,
            content_seq: 0,
        };
        assert_eq!(copy_buffer(&b).unwrap().bytes, [5, 6, 7, 255, 1, 2, 3, 255]);
        b.format = 0;
        b.top_origin_row_reverse = 0;
        assert_eq!(copy_buffer(&b).unwrap().bytes, [1, 2, 3, 4, 5, 6, 7, 8]);
        b.size = 15;
        assert!(copy_buffer(&b).is_none());
    }
}
