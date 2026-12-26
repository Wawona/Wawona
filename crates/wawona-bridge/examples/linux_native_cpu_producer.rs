//! Test-only causal real Wayland CPU producer for the Linux product lane.
//! One immutable real wl_shm frame is written through the existing Wawona
//! SharedPool + ControlMessage protocol; no synthetic frame or user input.
#[cfg(target_os = "linux")]
mod native {
    use std::{
        ffi::{c_char, c_void, CString},
        io::Write,
        os::unix::net::UnixStream,
        path::PathBuf,
        process::{Child, Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    use wawona_bridge::{
        BufferKind, ControlMessage, SharedPool, SurfaceCommit, DEFAULT_POOL_BYTES, PROTOCOL_VERSION,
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
    struct Client(Child);
    impl Drop for Client {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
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
    fn copy(buffer: &Buffer) -> Option<Vec<u8>> {
        let row = (buffer.width as usize).checked_mul(4)?;
        let stride = buffer.stride as usize;
        let length = stride.checked_mul(buffer.height as usize)?;
        if buffer.width == 0
            || buffer.height == 0
            || buffer.width > 4096
            || buffer.height > 4096
            || buffer.surface_id == 0
            || stride < row
            || length > buffer.size
            || length > 64 * 1024 * 1024
            || buffer.iosurface_id != 0
            || buffer.format > 1
            || buffer.pixels.is_null()
        {
            return None;
        }
        let source = unsafe { std::slice::from_raw_parts(buffer.pixels, length) };
        let mut pixels = Vec::with_capacity(row * buffer.height as usize);
        for y in 0..buffer.height as usize {
            let sy = if buffer.top_origin_row_reverse != 0 {
                buffer.height as usize - 1 - y
            } else {
                y
            };
            pixels.extend_from_slice(&source[sy * stride..sy * stride + row]);
        }
        if buffer.format == 1 {
            for p in pixels.chunks_exact_mut(4) {
                p[3] = 255;
            }
        }
        Some(pixels)
    }
    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let mut args = std::env::args_os().skip(1);
        let control = PathBuf::from(args.next().ok_or("control")?);
        let pool_path = PathBuf::from(args.next().ok_or("pool")?);
        let runtime = PathBuf::from(args.next().ok_or("runtime")?);
        let evidence = PathBuf::from(args.next().ok_or("evidence")?);
        let stop = PathBuf::from(args.next().ok_or("stop marker")?);
        if args.next().is_some() {
            return Err("unexpected arguments".into());
        }
        let socket = CString::new(runtime.join("wayland-0").as_os_str().as_encoded_bytes())?;
        let raw = unsafe { WWNCoreNew() };
        if raw.is_null() {
            return Err("actual core unavailable".into());
        }
        let core = Core(raw);
        unsafe {
            WWNCoreSetOutputSize(core.0, 800, 600, 1.0);
            if !WWNCoreStartIsolated(core.0, socket.as_ptr()) {
                return Err("isolated server unavailable".into());
            }
        }
        let mut client = Client(
            Command::new("gtk4-demo")
                .env("XDG_RUNTIME_DIR", &runtime)
                .env("WAYLAND_DISPLAY", "wayland-0")
                .env("GDK_BACKEND", "wayland")
                .env("GSK_RENDERER", "cairo")
                .env_remove("WAYLAND_SOCKET")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let deadline = Instant::now() + Duration::from_secs(30);
        let (width, height, surface, sequence, pixels) = loop {
            if !unsafe { WWNCoreProcessEvents(core.0) } {
                return Err("actual dispatch failed".into());
            }
            if client.0.try_wait()?.is_some() {
                return Err("actual GTK Wayland client exited".into());
            }
            let raw = unsafe { WWNCorePopPendingBuffer(core.0) };
            if !raw.is_null() {
                let pending = Pending(raw);
                let b = unsafe { &*pending.0 };
                if let Some(pixels) = copy(b) {
                    break (
                        b.width,
                        b.height,
                        b.surface_id,
                        b.content_seq.max(1),
                        pixels,
                    );
                }
            }
            if Instant::now() >= deadline {
                return Err("actual client frame not received".into());
            }
            thread::sleep(Duration::from_millis(8));
        };
        let mut shared = SharedPool::create_or_open(pool_path, DEFAULT_POOL_BYTES)?;
        shared.write_at(0, &pixels)?;
        let mut stream = UnixStream::connect(control)?;
        stream.write_all(
            &ControlMessage::Hello {
                version: PROTOCOL_VERSION,
            }
            .encode_line()?,
        )?;
        stream.write_all(
            &ControlMessage::SurfaceCommit(SurfaceCommit {
                surface_id: u64::from(surface),
                width,
                height,
                stride: width * 4,
                pool_offset: 0,
                kind: BufferKind::ShmArgb8888,
                frame_seq: sequence,
            })
            .encode_line()?,
        )?;
        stream.flush()?;
        // This frame is never overwritten. The producer keeps ownership and
        // the real Wayland client alive until the native viewer's Stop gate.
        std::fs::create_dir_all(&evidence)?;
        let mut rgba = Vec::with_capacity(pixels.len());
        for p in pixels.chunks_exact(4) {
            rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
        let mut encoder = png::Encoder::new(
            std::fs::File::create(evidence.join("actual-wayland-source.png"))?,
            width,
            height,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&rgba)?;
        std::fs::write(
            evidence.join("actual-wayland-source.json"),
            serde_json::to_vec_pretty(
                &serde_json::json!({"source":"stock gtk4-demo through actual WawonaCore wl_shm",
             "surface":surface,"sequence":sequence,"width":width,"height":height,"stride":width*4,"oneImmutableFrame":true}),
            )?,
        )?;
        let deadline = Instant::now() + Duration::from_secs(90);
        while !stop.exists() {
            if Instant::now() >= deadline {
                return Err("viewer stop gate timed out".into());
            }
            if client.0.try_wait()?.is_some() {
                return Err("actual source client exited".into());
            }
            if !unsafe { WWNCoreProcessEvents(core.0) } {
                return Err("actual dispatch failed".into());
            }
            thread::sleep(Duration::from_millis(16));
        }
        stream.write_all(&ControlMessage::Goodbye.encode_line()?)?;
        Ok(())
    }
}
fn main() {
    #[cfg(target_os = "linux")]
    if let Err(error) = native::run() {
        eprintln!("actual Wayland producer: {error}");
        std::process::exit(1);
    }
    #[cfg(not(target_os = "linux"))]
    {
        eprintln!("Linux native proof only");
        std::process::exit(1);
    }
}
