//! CPU Wayland guest for one explicitly scoped bridge session. Pointer input is opt-in.
//! Uses the existing WawonaCore / Smithay Wayland socket and owned present
//! queue, not a second compositor or synthetic frame renderer.

#[cfg(target_os = "linux")]
mod guest {
    use anyhow::{bail, ensure, Context, Result};
    use clap::Parser;
    use std::collections::BTreeSet;
    use std::os::unix::{fs::PermissionsExt, net::UnixStream};
    use std::path::PathBuf;
    use std::sync::{mpsc, Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};
    use wawona::{
        AxisSource, BufferData, BufferFormat, ButtonState, KeyState, PointerAxis, PointerButton,
        WawonaCore, WindowEvent, WindowId,
    };
    use wawona_bridge::{
        BufferKind, OwnedFrame, ProducerSession, SeatAction, SeatEvent, SharedPool, SurfaceCommit,
        DEFAULT_POOL_BYTES, MAX_SHM_FRAME_BYTES,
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
        /// Opt-in pointer-only seat for this single dedicated compositor.
        #[arg(long)]
        pointer_seat: bool,
        /// Explicitly permit browser wheel axis events as continuous scroll.
        #[arg(long, requires = "pointer_seat")]
        scroll_seat: bool,
        /// Explicit separate keyboard grant on the actual selected window.
        #[arg(long, requires = "pointer_seat")]
        keyboard_seat: bool,
        /// Separately granted single native wl_touch contact; not pointer emulation.
        #[arg(long, requires="pointer_seat", conflicts_with_all=["scroll_seat","keyboard_seat"])]
        touch_seat: bool,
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
        seat: Option<mpsc::SyncSender<SeatEvent>>,
    ) -> Result<()> {
        let (lock, cv) = &*slot;
        loop {
            let mut queue = lock
                .lock()
                .map_err(|_| anyhow::anyhow!("bridge queue poisoned"))?;
            if queue.latest.is_none() && !queue.stopped {
                let (next, _) = cv
                    .wait_timeout(
                        queue,
                        if seat.is_some() {
                            Duration::from_millis(16)
                        } else {
                            Duration::from_secs(5)
                        },
                    )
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
                None if seat.is_none() => producer.ping()?,
                None => {}
            }
            if let Some(ref sender) = seat {
                if let Some(event) = producer.poll_seat()? {
                    sender
                        .try_send(event)
                        .context("seat dispatch overflow or disconnected")?;
                }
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

    #[derive(Default)]
    struct PointerState {
        generation: u64,
        lease: u64,
        sequence: u64,
        pressed: bool,
        entered: bool,
        keyboard_entered: bool,
        keyboard_keys: BTreeSet<u16>,
        touch_granted: bool,
        touch_down: bool,
    }

    impl PointerState {
        fn reset_keyboard(&mut self, core: &WawonaCore, window: WindowId, stamp: u32) {
            for key in std::mem::take(&mut self.keyboard_keys) {
                core.inject_key(u32::from(key), KeyState::Released, stamp);
            }
            if self.keyboard_entered {
                core.inject_keyboard_leave(window);
            }
            self.keyboard_entered = false;
        }
        fn reset_touch(&mut self, core: &WawonaCore) {
            if self.touch_down { core.inject_touch_cancel(); }
            self.touch_down=false;
            self.touch_granted=false;
        }
        fn reset(&mut self, core: &WawonaCore, window: WindowId, stamp: u32) {
            self.reset_keyboard(core, window, stamp);
            self.reset_touch(core);
            if self.pressed {
                core.inject_pointer_button(
                    window,
                    PointerButton::Left,
                    ButtonState::Released,
                    stamp,
                );
            }
            if self.entered {
                core.inject_pointer_leave(window, stamp);
            }
            self.pressed = false;
            self.entered = false;
        }

        fn event(
            &mut self,
            core: &WawonaCore,
            window: WindowId,
            geometry: (u32, u32, u32),
            event: SeatEvent,
            stamp: u32,
        ) -> Result<()> {
            ensure!(
                event.generation != 0 && event.lease != 0 && event.sequence != 0,
                "invalid pointer event identity"
            );
            ensure!(
                self.generation == 0 || event.generation == self.generation,
                "producer generation changed"
            );
            ensure!(event.lease >= self.lease, "stale pointer lease");
            if event.lease > self.lease {
                self.reset(core, window, stamp);
                self.lease = event.lease;
                self.sequence = 0;
            }
            ensure!(event.sequence > self.sequence, "replayed pointer event");
            self.generation = event.generation;
            self.sequence = event.sequence;
            let (surface, width, height) = geometry;
            ensure!(
                event.surface_id == u64::from(surface),
                "unscoped pointer event"
            );
            if matches!(event.action, SeatAction::Reset)
                || event.width != width
                || event.height != height
            {
                self.reset(core, window, stamp);
                return Ok(());
            }
            match event.action {
                SeatAction::TouchGrant => {
                    ensure!(!self.touch_granted && !self.touch_down,"duplicate touch grant");
                    self.touch_granted=true;
                    return Ok(());
                }
                SeatAction::TouchDown { x,y } => {
                    ensure!(self.touch_granted && !self.touch_down && x<width && y<height,"invalid touch down");
                    core.inject_touch_down(window,0,f64::from(x),f64::from(y),stamp)?;
                    core.inject_touch_frame();
                    self.touch_down=true;
                    return Ok(());
                }
                SeatAction::TouchMove { x,y } => {
                    ensure!(self.touch_granted && self.touch_down && x<width && y<height,"invalid touch move");
                    core.inject_touch_motion(0,f64::from(x),f64::from(y),stamp)?;
                    core.inject_touch_frame();
                    return Ok(());
                }
                SeatAction::TouchUp => {
                    ensure!(self.touch_granted && self.touch_down,"invalid touch up");
                    core.inject_touch_up(0,stamp)?;
                    core.inject_touch_frame();
                    self.touch_down=false;
                    return Ok(());
                }
                SeatAction::TouchCancel => {
                    ensure!(self.touch_granted && self.touch_down,"invalid touch cancel");
                    core.inject_touch_cancel();
                    self.touch_down=false;
                    return Ok(());
                }
                SeatAction::TouchReset => {
                    self.reset_touch(core);
                    return Ok(());
                }
                SeatAction::KeyboardEnter => {
                    ensure!(!self.keyboard_entered, "duplicate keyboard focus");
                    core.inject_keyboard_enter(window, Vec::new());
                    self.keyboard_entered = true;
                    return Ok(());
                }
                SeatAction::KeyboardReset => {
                    self.reset_keyboard(core, window, stamp);
                    return Ok(());
                }
                SeatAction::Key { code, pressed } => {
                    ensure!(
                        self.keyboard_entered && wawona_bridge::valid_browser_key(code),
                        "ungranted or unsupported keyboard code"
                    );
                    ensure!(
                        self.keyboard_keys.contains(&code) != pressed,
                        "invalid keyboard transition"
                    );
                    ensure!(
                        !pressed || self.keyboard_keys.len() < 16,
                        "too many held keys"
                    );
                    if pressed {
                        self.keyboard_keys.insert(code);
                    } else {
                        self.keyboard_keys.remove(&code);
                    }
                    core.inject_key(
                        u32::from(code),
                        if pressed {
                            KeyState::Pressed
                        } else {
                            KeyState::Released
                        },
                        stamp,
                    );
                    return Ok(());
                }
                _ => {}
            }
            let (x, y) = match event.action {
                SeatAction::Move { x, y }
                | SeatAction::Button { x, y, .. }
                | SeatAction::Axis { x, y, .. } => (x, y),
                SeatAction::Reset
                | SeatAction::KeyboardEnter
                | SeatAction::KeyboardReset
                | SeatAction::Key { .. }
                | SeatAction::TouchGrant | SeatAction::TouchDown { .. } | SeatAction::TouchMove { .. }
                | SeatAction::TouchUp | SeatAction::TouchCancel | SeatAction::TouchReset => unreachable!(),
            };
            ensure!(
                x < width && y < height,
                "pointer coordinates outside surface"
            );
            if !self.entered {
                core.inject_pointer_enter(window, f64::from(x), f64::from(y), stamp);
                self.entered = true;
            } else {
                core.inject_pointer_motion(window, f64::from(x), f64::from(y), stamp);
            }
            if let SeatAction::Button { pressed, .. } = event.action {
                ensure!(self.pressed != pressed, "invalid pointer transition");
                core.inject_pointer_button(
                    window,
                    PointerButton::Left,
                    if pressed {
                        ButtonState::Pressed
                    } else {
                        ButtonState::Released
                    },
                    stamp,
                );
                self.pressed = pressed;
            } else if let SeatAction::Axis {
                horizontal,
                vertical,
                ..
            } = event.action
            {
                ensure!(
                    (horizontal != 0 || vertical != 0)
                        && horizontal.unsigned_abs() <= 256
                        && vertical.unsigned_abs() <= 256,
                    "invalid axis delta"
                );
                // Browser wheel deltas do not reliably identify physical wheel
                // vs trackpad. Use continuous logical deltas, no invented v120.
                if horizontal != 0 {
                    core.inject_pointer_axis(
                        window,
                        PointerAxis::Horizontal,
                        f64::from(horizontal),
                        0,
                        AxisSource::Continuous,
                        stamp,
                    );
                }
                if vertical != 0 {
                    core.inject_pointer_axis(
                        window,
                        PointerAxis::Vertical,
                        f64::from(vertical),
                        0,
                        AxisSource::Continuous,
                        stamp,
                    );
                }
            }
            Ok(())
        }
    }

    fn dispatch(
        core: &WawonaCore,
        slot: &Slot,
        worker: &std::thread::JoinHandle<Result<()>>,
        seat: mpsc::Receiver<SeatEvent>,
    ) -> Result<()> {
        let mut selected: Option<WindowId> = None;
        let mut selected_surface: Option<u32> = None;
        let mut seq = 0u64;
        let mut geometry = None;
        let mut pointer = PointerState::default();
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
                let new_geometry = (surface.id, frame.commit.width, frame.commit.height);
                if geometry.is_some_and(|old| old != new_geometry) {
                    if let Some(window) = selected {
                        pointer.reset(core, window, stamp);
                    }
                }
                geometry = Some(new_geometry);
                offer(slot, frame)?;
            }
            // Both the host scope and actual selected Wayland surface/geometry
            // must match. No global pointer APIs or arbitrary target IDs.
            while let Ok(event) = seat.try_recv() {
                let Some(window) = selected else {
                    bail!("pointer without selected window")
                };
                let Some(g) = geometry else {
                    bail!("pointer without committed frame")
                };
                pointer.event(core, window, g, event, clock.elapsed().as_millis() as u32)?;
            }
            // Drain requests not supported by this single-surface mode.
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
        let producer = if args.touch_seat {
            ProducerSession::connect_touch_seat(stream,pool.size())?
        } else if args.keyboard_seat {
            ProducerSession::connect_keyboard_seat(stream, pool.size(), args.scroll_seat)?
        } else if args.scroll_seat {
            ProducerSession::connect_scroll_seat(stream, pool.size())?
        } else if args.pointer_seat {
            ProducerSession::connect_seat(stream, pool.size())?
        } else {
            ProducerSession::connect(stream, pool.size())?
        };

        let core = WawonaCore::new();
        core.set_output_size(1280, 800, 1.0);
        core.set_force_ssd(true);
        if args.touch_seat { core.set_touch_pointer_emulation(false); }
        core.start_isolated(&args.runtime_dir.join(&args.wayland_display))?;
        eprintln!(
            "[wayland-guest] ready path={} scope=one-cpu-surface {}",
            core.get_socket_path(),
            if args.touch_seat {
                "pointer-touch-opt-in"
            } else if args.keyboard_seat {
                if args.scroll_seat {
                    "pointer-scroll-keyboard-opt-in"
                } else {
                    "pointer-keyboard-opt-in"
                }
            } else if args.scroll_seat {
                "pointer-scroll-opt-in"
            } else if args.pointer_seat {
                "pointer-opt-in"
            } else {
                "read-only"
            }
        );
        let slot: Slot = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let child_slot = Arc::clone(&slot);
        let (seat_tx, seat_rx) = mpsc::sync_channel(32);
        let seat_tx = args.pointer_seat.then_some(seat_tx);
        let worker = std::thread::spawn(move || forward(producer, pool, child_slot, seat_tx));
        let result = dispatch(&core, &slot, &worker, seat_rx);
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
