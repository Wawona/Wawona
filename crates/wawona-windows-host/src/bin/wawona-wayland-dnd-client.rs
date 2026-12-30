//! Wayland drag-and-drop lab client. Records enter, motion, leave, drop, and received data.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-wayland-dnd-client runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = client::run() {
        eprintln!("wawona-wayland-dnd-client: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod client {
    use std::fs::OpenOptions;
    use std::io::{Seek, SeekFrom, Write};

    use wawona_portable_io::{pipe, read_transfer, AsFd};
    use wayland_client::{
        protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager,
            wl_data_offer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
        },
        Connection, Dispatch, QueueHandle,
    };
    use wayland_protocols::xdg::decoration::zv1::client::{
        zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    const WIDTH: u32 = 480;
    const HEIGHT: u32 = 240;
    const MAX_BYTES: usize = 1024 * 1024;

    pub fn run() -> Result<(), String> {
        let conn = Connection::connect_to_env().map_err(|err| format!("connect: {err}"))?;
        let mut event_queue = conn.new_event_queue();
        let qh = event_queue.handle();
        conn.display().get_registry(&qh, ());

        let mut state = Client {
            running: true,
            configured: false,
            frame_ready: true,
            seq: 0,
            title: std::env::var("WWN_DND_TITLE").unwrap_or_else(|_| "DnD client".into()),
            entered: false,
            motions: 0,
            dropped: false,
            left: false,
            last_x: 0.0,
            last_y: 0.0,
            mimes: Vec::new(),
            received: String::new(),
            received_bytes: Vec::new(),
            received_mime: String::new(),
            stall_reader: None,
            events: Vec::new(),
            compositor: None,
            shm: None,
            surface: None,
            buffer: None,
            file: None,
            wm_base: None,
            decorations: None,
            decoration: None,
            xdg: None,
            seat: None,
            manager: None,
            device: None,
            offer: None,
            held_offer: None,
            held_mime: String::new(),
            held_received: String::new(),
            held_serial: 0,
            enter_serial: 0,
            pending_receive: None,
        };
        state.record("start");

        while state.running {
            if stop_requested() {
                state.record("stop");
                break;
            }
            if state.configured && state.frame_ready {
                state.draw_and_commit(&qh)?;
            }
            conn.flush().map_err(|err| err.to_string())?;
            event_queue
                .dispatch_pending(&mut state)
                .map_err(|err| format!("dispatch: {err}"))?;
            if let Some(request) = state.take_receive() {
                state.finish_receive(&conn, request)?;
            }
            state.release_held(&conn)?;
            state.replay_held(&conn)?;
            state.release_stall()?;
            wait_for_events(&event_queue)?;
        }
        state.write_status();
        Ok(())
    }

    fn wait_for_events(event_queue: &wayland_client::EventQueue<Client>) -> Result<(), String> {
        let Some(guard) = event_queue.prepare_read() else {
            return Ok(());
        };
        use wawona_portable_io::AsRawFd;
        let socket = guard.connection_fd().as_raw_fd() as usize;
        let mut fds = [WsaPollFd {
            fd: socket,
            events: 0x0300,
            revents: 0,
        }];
        // SAFETY: the poll set holds the live Wayland socket for this wait.
        let ready = unsafe { WSAPoll(fds.as_mut_ptr(), 1, 50) };
        if ready > 0 {
            let _ = guard.read();
        }
        Ok(())
    }

    #[repr(C)]
    struct WsaPollFd {
        fd: usize,
        events: i16,
        revents: i16,
    }

    #[link(name = "ws2_32")]
    extern "system" {
        fn WSAPoll(fds: *mut WsaPollFd, count: u32, timeout: i32) -> i32;
    }

    fn stop_requested() -> bool {
        std::env::var_os("WWN_DND_STOP")
            .map(std::path::PathBuf::from)
            .is_some_and(|path| path.exists())
    }

    struct Receive {
        offer: wl_data_offer::WlDataOffer,
        mime: String,
    }

    struct Client {
        running: bool,
        configured: bool,
        frame_ready: bool,
        seq: u32,
        title: String,
        entered: bool,
        motions: u32,
        dropped: bool,
        left: bool,
        last_x: f64,
        last_y: f64,
        mimes: Vec<String>,
        received: String,
        received_bytes: Vec<u8>,
        received_mime: String,
        stall_reader: Option<wawona_portable_io::OwnedFd>,
        events: Vec<String>,
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        surface: Option<wl_surface::WlSurface>,
        buffer: Option<wl_buffer::WlBuffer>,
        file: Option<std::fs::File>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        decorations: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
        decoration: Option<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1>,
        xdg: Option<(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel)>,
        seat: Option<wl_seat::WlSeat>,
        manager: Option<wl_data_device_manager::WlDataDeviceManager>,
        device: Option<wl_data_device::WlDataDevice>,
        offer: Option<wl_data_offer::WlDataOffer>,
        held_offer: Option<wl_data_offer::WlDataOffer>,
        held_mime: String,
        held_received: String,
        held_serial: u32,
        enter_serial: u32,
        pending_receive: Option<Receive>,
    }

    impl Client {
        fn record(&mut self, line: &str) {
            eprintln!("dnd-client: {line}");
            self.events.push(line.to_string());
            self.write_status();
        }

        fn write_status(&self) {
            let Some(dir) = std::env::var_os("WWN_DND_STATUS") else {
                return;
            };
            let dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&dir);
            let body = format!(
                "frames={}\nentered={}\nmotions={}\ndropped={}\nleft={}\nx={:.1}\ny={:.1}\nmimes={}\nreceived_mime={}\nreceived={}\nheld={}\nevents={}\n",
                self.seq,
                self.entered as u8,
                self.motions,
                self.dropped as u8,
                self.left as u8,
                self.last_x,
                self.last_y,
                self.mimes.join(","),
                self.received_mime,
                self.received.replace('\n', "\\n"),
                self.held_received.replace('\n', "\\n"),
                self.events.join("|")
            );
            let _ = std::fs::write(dir.join("status"), body);
            let _ = std::fs::write(dir.join("received.bin"), &self.received_bytes);
            if let Ok(mut log) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("events.log"))
            {
                let _ = writeln!(
                    log,
                    "{line}",
                    line = self.events.last().cloned().unwrap_or_default()
                );
            }
        }

        fn maybe_init(&mut self, qh: &QueueHandle<Self>) {
            if self.xdg.is_some() {
                return;
            }
            let (Some(wm), Some(surface)) = (self.wm_base.as_ref(), self.surface.as_ref()) else {
                return;
            };
            let xdg = wm.get_xdg_surface(surface, qh, ());
            let toplevel = xdg.get_toplevel(qh, ());
            toplevel.set_title(self.title.clone());
            toplevel.set_app_id("wawona.dnd.client".into());
            surface.commit();
            self.xdg = Some((xdg, toplevel));
            if let (Some(manager), Some((_, toplevel))) =
                (self.decorations.as_ref(), self.xdg.as_ref())
            {
                let decoration = manager.get_toplevel_decoration(toplevel, qh, ());
                decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ServerSide);
                self.decoration = Some(decoration);
            }
        }

        fn preferred_mime(&self) -> Option<String> {
            ["text/uri-list", "text/plain;charset=utf-8", "text/plain"]
                .into_iter()
                .find(|mime| self.mimes.iter().any(|offered| offered == mime))
                .map(str::to_string)
        }

        fn take_receive(&mut self) -> Option<Receive> {
            self.pending_receive.take()
        }

        fn release_held(&mut self, conn: &Connection) -> Result<(), String> {
            let Some(path) = std::env::var_os("WWN_DND_HOLD") else {
                return Ok(());
            };
            if !std::path::Path::new(&path).exists() {
                return Ok(());
            }
            let Some(offer) = self.held_offer.take() else {
                return Ok(());
            };
            let mime = if self.held_mime.is_empty() {
                "text/plain;charset=utf-8".into()
            } else {
                self.held_mime.clone()
            };
            let (reader, writer) = pipe().map_err(|err| err.to_string())?;
            offer.receive(mime, writer.as_fd());
            conn.flush().map_err(|err| err.to_string())?;
            conn.roundtrip().map_err(|err| err.to_string())?;
            drop(writer);
            let bytes = read_transfer(reader, MAX_BYTES).map_err(|err| err.to_string())?;
            self.held_received = String::from_utf8_lossy(&bytes).into_owned();
            offer.finish();
            offer.destroy();
            self.record(&format!("held-received bytes={}", bytes.len()));
            Ok(())
        }

        fn finish_receive(&mut self, conn: &Connection, request: Receive) -> Result<(), String> {
            let (reader, writer) = pipe().map_err(|err| err.to_string())?;
            request.offer.receive(request.mime.clone(), writer.as_fd());
            conn.flush().map_err(|err| err.to_string())?;
            // Windows handle transfer keeps the sender duplicate until the host
            // acknowledges the copy. Roundtrip so that acknowledgement arrives
            // before this thread blocks on the pipe.
            conn.roundtrip().map_err(|err| err.to_string())?;
            drop(writer);
            if std::env::var_os("WWN_DND_STALL").is_some() {
                self.stall_reader = Some(reader);
                self.record("stalled");
                return Ok(());
            }
            let bytes = read_transfer(reader, MAX_BYTES).map_err(|err| err.to_string())?;
            self.received_mime = request.mime;
            self.received_bytes = bytes.clone();
            self.received = String::from_utf8_lossy(&bytes).into_owned();
            if std::env::var_os("WWN_DND_ABANDON").is_some() {
                request.offer.destroy();
                self.record(&format!("abandoned bytes={}", bytes.len()));
                return Ok(());
            }
            request.offer.finish();
            request.offer.destroy();
            self.record(&format!(
                "received mime={} bytes={}",
                self.received_mime,
                bytes.len()
            ));
            Ok(())
        }

        fn replay_held(&mut self, conn: &Connection) -> Result<(), String> {
            let Some(path) = std::env::var_os("WWN_DND_REPLAY") else {
                return Ok(());
            };
            if !std::path::Path::new(&path).exists() {
                return Ok(());
            }
            let Some(offer) = self.held_offer.as_ref() else {
                return Ok(());
            };
            let mime = if self.held_mime.is_empty() {
                None
            } else {
                Some(self.held_mime.clone())
            };
            offer.accept(self.held_serial, mime);
            offer.set_actions(
                wl_data_device_manager::DndAction::None,
                wl_data_device_manager::DndAction::None,
            );
            conn.flush().map_err(|err| err.to_string())?;
            let _ = std::fs::remove_file(&path);
            self.record("replayed-old-offer");
            Ok(())
        }

        fn release_stall(&mut self) -> Result<(), String> {
            let Some(path) = std::env::var_os("WWN_DND_STALL") else {
                return Ok(());
            };
            if !std::path::Path::new(&path).exists() {
                return Ok(());
            }
            let Some(reader) = self.stall_reader.take() else {
                return Ok(());
            };
            let bytes = read_transfer(reader, MAX_BYTES).unwrap_or_default();
            self.received_bytes = bytes.clone();
            self.received = String::from_utf8_lossy(&bytes).into_owned();
            if let Some(offer) = self.offer.take() {
                offer.destroy();
            }
            self.record(&format!("stall-released bytes={}", bytes.len()));
            Ok(())
        }

        fn draw_and_commit(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            self.ensure_buffer(qh)?;
            self.seq = self.seq.wrapping_add(1);
            if let Some(file) = self.file.as_mut() {
                paint(file, self.entered, self.dropped, !self.received.is_empty())?;
            }
            let surface = self.surface.as_ref().ok_or("surface missing")?;
            let buffer = self.buffer.as_ref().ok_or("buffer missing")?;
            surface.attach(Some(buffer), 0, 0);
            surface.damage_buffer(0, 0, WIDTH as i32, HEIGHT as i32);
            surface.frame(qh, ());
            surface.commit();
            self.frame_ready = false;
            self.write_status();
            Ok(())
        }

        fn ensure_buffer(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            if self.buffer.is_some() {
                return Ok(());
            }
            let shm = self.shm.as_ref().ok_or("wl_shm missing")?;
            let mut file = tempfile::tempfile().map_err(|err| err.to_string())?;
            paint(&mut file, false, false, false)?;
            let pool = shm.create_pool(file.as_fd(), (WIDTH * HEIGHT * 4) as i32, qh, ());
            let buffer = pool.create_buffer(
                0,
                WIDTH as i32,
                HEIGHT as i32,
                (WIDTH * 4) as i32,
                wl_shm::Format::Argb8888,
                qh,
                (),
            );
            pool.destroy();
            self.file = Some(file);
            self.buffer = Some(buffer);
            Ok(())
        }
    }

    fn paint(
        file: &mut std::fs::File,
        entered: bool,
        dropped: bool,
        received: bool,
    ) -> Result<(), String> {
        file.set_len((WIDTH * HEIGHT * 4) as u64)
            .map_err(|err| err.to_string())?;
        file.seek(SeekFrom::Start(0))
            .map_err(|err| err.to_string())?;
        let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let i = ((y * WIDTH + x) * 4) as usize;
                let (b, g, r) = if y < 36 {
                    (0x30, 0x30, 0x30)
                } else if received && y >= 48 && y < 96 {
                    (0x30, 0xa0, 0x40)
                } else if dropped && y >= 48 && y < 96 {
                    (0x20, 0x80, 0xc0)
                } else if entered && y >= 112 && y < 160 {
                    (0xc0, 0x80, 0x20)
                } else {
                    (0x48, 0x40, 0x38)
                };
                pixels[i] = b;
                pixels[i + 1] = g;
                pixels[i + 2] = r;
                pixels[i + 3] = 0xff;
            }
        }
        file.write_all(&pixels).map_err(|err| err.to_string())?;
        Ok(())
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for Client {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            else {
                return;
            };
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
                    if let Some(compositor) = state.compositor.as_ref() {
                        state.surface = Some(compositor.create_surface(qh, ()));
                    }
                }
                "wl_shm" => state.shm = Some(registry.bind(name, 1, qh, ())),
                "xdg_wm_base" => state.wm_base = Some(registry.bind(name, 1, qh, ())),
                "zxdg_decoration_manager_v1" => {
                    state.decorations = Some(registry.bind(name, 1, qh, ()));
                }
                "wl_seat" => {
                    let seat: wl_seat::WlSeat = registry.bind(name, version.min(5), qh, ());
                    state.seat = Some(seat);
                }
                "wl_data_device_manager" => {
                    state.manager = Some(registry.bind(name, version.min(3), qh, ()));
                }
                _ => {}
            }
            if let (Some(manager), Some(seat), None) = (
                state.manager.as_ref(),
                state.seat.as_ref(),
                state.device.as_ref(),
            ) {
                state.device = Some(manager.get_data_device(seat, qh, ()));
            }
            state.maybe_init(qh);
        }
    }

    impl Dispatch<wl_seat::WlSeat, ()> for Client {
        fn event(
            _: &mut Self,
            _: &wl_seat::WlSeat,
            _: wl_seat::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_data_device_manager::WlDataDeviceManager, ()> for Client {
        fn event(
            _: &mut Self,
            _: &wl_data_device_manager::WlDataDeviceManager,
            _: wl_data_device_manager::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wl_data_device::WlDataDevice, ()> for Client {
        wayland_client::event_created_child!(Client, wl_data_device::WlDataDevice, [
            wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
        ]);

        fn event(
            state: &mut Self,
            _: &wl_data_device::WlDataDevice,
            event: wl_data_device::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_data_device::Event::DataOffer { id } => {
                    state.offer = Some(id);
                    state.mimes.clear();
                    state.record("data-offer");
                }
                wl_data_device::Event::Enter {
                    serial, x, y, id, ..
                } => {
                    state.entered = true;
                    state.left = false;
                    state.enter_serial = serial;
                    state.last_x = x.into();
                    state.last_y = y.into();
                    if let Some(offer) = id.or_else(|| state.offer.clone()) {
                        if std::env::var_os("WWN_DND_REJECT").is_some() {
                            offer.accept(serial, None);
                        } else if let Some(mime) = state.preferred_mime() {
                            offer.accept(serial, Some(mime));
                        } else {
                            offer.accept(serial, None);
                        }
                        offer.set_actions(
                            wl_data_device_manager::DndAction::Copy,
                            wl_data_device_manager::DndAction::Copy,
                        );
                        state.offer = Some(offer);
                    }
                    state.record(&format!(
                        "enter x={:.1} y={:.1} mimes={}",
                        state.last_x,
                        state.last_y,
                        state.mimes.join(",")
                    ));
                }
                wl_data_device::Event::Motion { x, y, .. } => {
                    state.motions = state.motions.saturating_add(1);
                    state.last_x = x.into();
                    state.last_y = y.into();
                    state.record(&format!(
                        "motion x={:.1} y={:.1}",
                        state.last_x, state.last_y
                    ));
                }
                wl_data_device::Event::Leave => {
                    state.entered = false;
                    state.left = true;
                    // Smithay sends leave after a validated drop. Keep the offer
                    // until receive/finish; destroy it only when the drag left
                    // without a drop.
                    if !state.dropped {
                        if let Some(offer) = state.offer.take() {
                            offer.destroy();
                        }
                    }
                    state.record("leave");
                }
                wl_data_device::Event::Drop => {
                    state.dropped = true;
                    state.record("drop");
                    if std::env::var_os("WWN_DND_REJECT").is_some() {
                        state.record("rejected");
                    } else if std::env::var_os("WWN_DND_ABANDON").is_some() {
                        if let Some(offer) = state.offer.take() {
                            offer.destroy();
                        }
                        state.record("abandoned");
                    } else if std::env::var_os("WWN_DND_HOLD").is_some()
                        && state.held_offer.is_none()
                    {
                        state.held_offer = state.offer.clone();
                        state.held_mime = state.preferred_mime().unwrap_or_default();
                        state.held_serial = state.enter_serial;
                        state.record("held");
                    } else if let (Some(offer), Some(mime)) =
                        (state.offer.clone(), state.preferred_mime())
                    {
                        state.pending_receive = Some(Receive { offer, mime });
                    }
                }
                _ => {}
            }
        }
    }

    impl Dispatch<wl_data_offer::WlDataOffer, ()> for Client {
        fn event(
            state: &mut Self,
            _: &wl_data_offer::WlDataOffer,
            event: wl_data_offer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_data_offer::Event::Offer { mime_type } => {
                    state.mimes.push(mime_type.clone());
                    state.record(&format!("offer {mime_type}"));
                }
                wl_data_offer::Event::SourceActions { source_actions } => {
                    state.record(&format!("source-actions {source_actions:?}"));
                }
                wl_data_offer::Event::Action { dnd_action } => {
                    state.record(&format!("action {dnd_action:?}"));
                }
                _ => {}
            }
        }
    }

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
        fn event(
            _: &mut Self,
            wm: &xdg_wm_base::XdgWmBase,
            event: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                wm.pong(serial);
            }
        }
    }

    impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
        fn event(
            state: &mut Self,
            xdg: &xdg_surface::XdgSurface,
            event: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = event {
                xdg.ack_configure(serial);
                state.configured = true;
            }
        }
    }

    impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
        fn event(
            state: &mut Self,
            _: &xdg_toplevel::XdgToplevel,
            event: xdg_toplevel::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                xdg_toplevel::Event::Configure { width, height, .. } => {
                    if width > 0 && height > 0 {
                        state.configured = true;
                    }
                }
                xdg_toplevel::Event::Close => state.running = false,
                _ => {}
            }
        }
    }

    macro_rules! ignore_dispatch {
        ($ty:ty) => {
            impl Dispatch<$ty, ()> for Client {
                fn event(
                    _: &mut Self,
                    _: &$ty,
                    _: <$ty as wayland_client::Proxy>::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                }
            }
        };
    }

    ignore_dispatch!(wl_compositor::WlCompositor);
    ignore_dispatch!(wl_shm::WlShm);
    ignore_dispatch!(wl_shm_pool::WlShmPool);
    ignore_dispatch!(wl_surface::WlSurface);
    ignore_dispatch!(wl_buffer::WlBuffer);
    impl Dispatch<wl_callback::WlCallback, ()> for Client {
        fn event(
            state: &mut Self,
            _: &wl_callback::WlCallback,
            _: wl_callback::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            state.frame_ready = true;
        }
    }
    ignore_dispatch!(zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);
    ignore_dispatch!(zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1);
}
