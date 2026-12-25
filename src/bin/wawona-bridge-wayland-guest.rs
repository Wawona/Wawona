//! Read-only CPU Wayland guest for one explicitly scoped bridge session.
//! Uses the existing WawonaCore / Smithay Wayland socket and owned present
//! queue, not a second compositor or synthetic frame renderer.

#[cfg(target_os = "linux")]
mod guest {
    use anyhow::{bail, ensure, Context, Result};
    use clap::Parser;
    use std::os::unix::{fs::PermissionsExt, net::UnixStream};
    use std::path::PathBuf;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};
    use wawona::{BufferData, BufferFormat, WawonaCore, WindowEvent, WindowId};
    use wawona_bridge::{
        BufferKind, OwnedFrame, ProducerSession, SharedPool, SurfaceCommit, DEFAULT_POOL_BYTES,
        MAX_SHM_FRAME_BYTES,
    };

    #[derive(Parser)]
    struct Args {
        /// A trusted local host control socket. No network listener is opened.
        #[arg(long)]
        control: PathBuf,
        /// Per-session shared pool; the bridge host must use this exact file.
        #[arg(long)]
        pool: PathBuf,
        /// Existing private 0700 directory for this dedicated compositor.
        #[arg(long)]
        runtime_dir: PathBuf,
        #[arg(long, default_value = "wawona-web-0")]
        wayland_display: String,
        /// Linux host's real XKB data tree, validated by WawonaCore.
        #[arg(
            long,
            env = "WAWONA_XKB_DATAROOT",
            default_value = "/usr/share/X11/xkb"
        )]
        xkb_dataroot: PathBuf,
    }

    #[derive(Default)]
    struct Queue {
        latest: Option<OwnedFrame>,
        stopped: bool,
    }
    type Slot = Arc<(Mutex<Queue>, Condvar)>;

    fn offer(slot: &Slot, frame: OwnedFrame) -> Result<()> {
        let (lock, cv) = &**slot;
        let mut queue = lock
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge queue poisoned"))?;
        ensure!(!queue.stopped, "bridge worker stopped");
        // One newest unsent owned frame, plus at most one in-flight frame.
        queue.latest = Some(frame);
        cv.notify_one();
        Ok(())
    }

    fn stop(slot: &Slot) {
        let (lock, cv) = &**slot;
        if let Ok(mut queue) = lock.lock() {
            queue.stopped = true;
            queue.latest = None;
            cv.notify_one();
        }
    }

    fn forward(
        mut producer: ProducerSession<UnixStream>,
        mut pool: SharedPool,
        slot: Slot,
    ) -> Result<()> {
        let (lock, cv) = &*slot;
        loop {
            let mut queue = lock
                .lock()
                .map_err(|_| anyhow::anyhow!("bridge queue poisoned"))?;
            if queue.latest.is_none() && !queue.stopped {
                let (next, _) = cv
                    .wait_timeout(queue, Duration::from_secs(5))
                    .map_err(|_| anyhow::anyhow!("bridge queue poisoned"))?;
                queue = next;
            }
            if queue.stopped {
                return producer.finish().context("bridge close");
            }
            let frame = queue.latest.take();
            drop(queue);
            match frame {
                Some(frame) => {
                    let seq = frame.commit.frame_seq;
                    let surface = frame.commit.surface_id;
                    producer.submit(&mut pool, frame.commit, &frame.pixels)?;
                    eprintln!(
                        "[wayland-guest] host copied actual Wayland surface={surface} seq={seq}"
                    );
                }
                None => producer.ping()?,
            }
        }
    }

    fn prepare_frame(data: BufferData, surface_id: u32, frame_seq: u64) -> Result<OwnedFrame> {
        let BufferData::Shm {
            mut pixels,
            width,
            height,
            format,
            stride,
        } = data
        else {
            bail!("this read-only guest supports CPU wl_shm only");
        };
        ensure!(
            format == BufferFormat::Argb8888 || format == BufferFormat::Xrgb8888,
            "unsupported SHM format"
        );
        ensure!(
            surface_id != 0
                && width > 0
                && height > 0
                && width <= 4096
                && height <= 4096
                && stride >= width * 4
                && stride % 4 == 0,
            "invalid compositor SHM geometry"
        );
        let len = u64::from(stride) * u64::from(height);
        ensure!(
            len <= MAX_SHM_FRAME_BYTES && pixels.len() as u64 == len,
            "invalid compositor SHM length"
        );
        if format == BufferFormat::Xrgb8888 {
            for row in pixels.chunks_exact_mut(stride as usize) {
                for px in row[..width as usize * 4].chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
        }
        Ok(OwnedFrame {
            commit: SurfaceCommit {
                surface_id: u64::from(surface_id),
                width,
                height,
                stride,
                pool_offset: 0,
                kind: BufferKind::ShmArgb8888,
                frame_seq,
            },
            pixels,
        })
    }

    fn dispatch(
        core: &WawonaCore,
        slot: &Slot,
        worker: &std::thread::JoinHandle<Result<()>>,
    ) -> Result<()> {
        let mut selected: Option<WindowId> = None;
        let mut selected_surface: Option<u32> = None;
        let mut seq = 0u64;
        let clock = Instant::now();
        while core.is_running() {
            ensure!(!worker.is_finished(), "bridge transport worker ended");
            core.dispatch_events(16);
            for event in core.poll_window_events() {
                match event {
                    WindowEvent::Created { window_id, config } => {
                        ensure!(config.parent.is_none(), "popup/subsurface presentation is not supported by single-surface guest");
                        ensure!(selected.is_none() || selected == Some(window_id),
                            "second toplevel refused; one bridge session is one dedicated Wayland window");
                        selected = Some(window_id);
                        eprintln!("[wayland-guest] actual xdg window={} created", window_id.id);
                    }
                    WindowEvent::PopupCreated { .. } => {
                        bail!("popup presentation unsupported by single-surface guest")
                    }
                    WindowEvent::Destroyed { window_id } if selected == Some(window_id) => {
                        return Ok(())
                    }
                    _ => {}
                }
            }
            // Drain the actual Wawona-owned present queue. No wl_shm offset
            // access here: WawonaCore already copied client SHM into this Vec.
            while let Some(buf) = core.pop_pending_buffer() {
                let surface = buf.surface_id;
                let buffer_id = buf.buffer.id;
                let stamp = clock.elapsed().as_millis() as u32;
                core.notify_buffer_consumed(surface, Some(buffer_id), stamp);
                core.notify_frame_paced(surface, stamp);
                // A headless consumer is not physical display evidence.
                loop {
                    let content = core.latest_presentation_content(surface.id);
                    if content == 0 || core.discard_content(surface, content) == 0 {
                        break;
                    }
                }
                ensure!(
                    selected == Some(buf.window_id),
                    "unscoped window buffer refused"
                );
                ensure!(
                    selected_surface.is_none() || selected_surface == Some(surface.id),
                    "second Wayland surface refused"
                );
                ensure!(
                    buf.buffer_scale == 1,
                    "nonunit surface scale unsupported by scoped guest"
                );
                selected_surface = Some(surface.id);
                seq = seq.checked_add(1).context("frame sequence exhausted")?;
                let frame = prepare_frame(buf.buffer.data, surface.id, seq)?;
                offer(slot, frame)?;
            }
            // Drain requests not supported in this read-only presentation mode.
            let _ = core.poll_client_events();
            let _ = core.poll_redraw_requests();
        }
        Ok(())
    }

    pub fn run() -> Result<()> {
        ensure!(
            cfg!(target_endian = "little"),
            "BGRA transport currently requires little-endian guest"
        );
        let args = Args::parse();
        let meta = std::fs::symlink_metadata(&args.runtime_dir)?;
        ensure!(
            args.runtime_dir.is_absolute()
                && meta.file_type().is_dir()
                && meta.permissions().mode() & 0o077 == 0,
            "runtime directory must be an absolute private directory"
        );
        ensure!(
            !args.wayland_display.is_empty()
                && args.wayland_display.len() <= 64
                && args
                    .wayland_display
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'),
            "invalid Wayland socket name"
        );
        ensure!(
            !args.runtime_dir.join(&args.wayland_display).exists(),
            "dedicated Wayland socket already exists"
        );
        std::env::set_var("XDG_RUNTIME_DIR", &args.runtime_dir);
        std::env::set_var("WAWONA_XKB_DATAROOT", &args.xkb_dataroot);
        let pool = SharedPool::create_or_open(&args.pool, DEFAULT_POOL_BYTES)?;
        let stream =
            UnixStream::connect(&args.control).context("connect trusted bridge control")?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        let producer = ProducerSession::connect(stream, pool.size())?;

        let core = WawonaCore::new();
        core.set_output_size(1280, 800, 1.0);
        core.set_force_ssd(true);
        core.start(Some(args.wayland_display.clone()))?;
        eprintln!(
            "[wayland-guest] ready path={} scope=one-cpu-surface read-only",
            core.get_socket_path()
        );
        let slot: Slot = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let child_slot = Arc::clone(&slot);
        let worker = std::thread::spawn(move || forward(producer, pool, child_slot));
        let result = dispatch(&core, &slot, &worker);
        stop(&slot);
        let core_result = core.stop();
        let worker_result = worker
            .join()
            .map_err(|_| anyhow::anyhow!("bridge worker panicked"))?;
        result?;
        core_result?;
        worker_result
    }
}

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    guest::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("wawona-bridge-wayland-guest currently supports Linux guests only");
    std::process::exit(2);
}
