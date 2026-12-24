//! Wayland client that negotiates xdg-decoration and logs the wire sequence.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-wayland-decoration-client runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = client::run() {
        eprintln!("wawona-wayland-decoration-client: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod client {
    use std::io::{Seek, SeekFrom, Write};

    use wawona_portable_io::AsFd;
    use wayland_client::{
        protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat,
            wl_shm, wl_shm_pool, wl_surface,
        },
        Connection, Dispatch, QueueHandle, WEnum,
    };
    use wayland_protocols::xdg::decoration::zv1::client::{
        zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    const TITLE: i32 = 32;

    #[derive(Clone, Copy)]
    struct Insets {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        origin_x: i32,
        origin_y: i32,
    }

    impl Insets {
        fn symmetric() -> Self {
            Self {
                left: 16,
                top: 16,
                right: 16,
                bottom: 16,
                origin_x: 16,
                origin_y: 16,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Request {
        Client,
        Server,
        None,
        Unset,
    }

    pub fn run() -> Result<(), String> {
        let mut request = Request::Client;
        let mut switch_after = 0u32;
        let mut frames_limit = 0u32;
        let mut timing_dir: Option<std::path::PathBuf> = None;
        let mut insets = Insets::symmetric();
        let mut min_size = (0, 0);
        let mut max_size = (0, 0);
        let mut destroy_after = 0u32;
        let mut recreate_decoration = false;
        let mut stale_resize = false;
        let mut invalid_mode = false;
        let mut hold_dir: Option<std::path::PathBuf> = None;
        let mut ack_superseded = false;
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--mode" => {
                    request = match args.next().as_deref() {
                        Some("client") => Request::Client,
                        Some("server") => Request::Server,
                        Some("none") => Request::None,
                        Some("unset") => Request::Unset,
                        other => return Err(format!("unknown mode {other:?}")),
                    };
                }
                "--switch-after" => {
                    switch_after = args
                        .next()
                        .ok_or("--switch-after needs a frame count")?
                        .parse()
                        .map_err(|err| format!("switch-after: {err}"))?;
                }
                "--timing" => {
                    timing_dir = Some(std::path::PathBuf::from(
                        args.next().ok_or("--timing needs a directory")?,
                    ));
                }
                "--inset" => {
                    let spec = args.next().ok_or("--inset needs left,top,right,bottom")?;
                    let parts: Vec<i32> = spec
                        .split(',')
                        .map(|part| part.parse().map_err(|err| format!("inset: {err}")))
                        .collect::<Result<_, _>>()?;
                    if parts.len() != 4 || parts.iter().any(|part| *part < 0) {
                        return Err("--inset needs four non-negative integers".into());
                    }
                    insets.left = parts[0];
                    insets.top = parts[1];
                    insets.right = parts[2];
                    insets.bottom = parts[3];
                    insets.origin_x = parts[0];
                    insets.origin_y = parts[1];
                }
                "--origin" => {
                    let spec = args.next().ok_or("--origin needs x,y")?;
                    let parts: Vec<i32> = spec
                        .split(',')
                        .map(|part| part.parse().map_err(|err| format!("origin: {err}")))
                        .collect::<Result<_, _>>()?;
                    if parts.len() != 2 {
                        return Err("--origin needs two integers".into());
                    }
                    insets.origin_x = parts[0];
                    insets.origin_y = parts[1];
                }
                "--min" => {
                    min_size = parse_pair(args.next().ok_or("--min needs width,height")?, "min")?;
                }
                "--max" => {
                    max_size = parse_pair(args.next().ok_or("--max needs width,height")?, "max")?;
                }
                "--destroy-after" => {
                    destroy_after = args
                        .next()
                        .ok_or("--destroy-after needs a frame count")?
                        .parse()
                        .map_err(|err| format!("destroy-after: {err}"))?;
                }
                "--recreate-decoration" => recreate_decoration = true,
                "--stale-resize" => stale_resize = true,
                "--invalid-mode" => invalid_mode = true,
                "--ack-superseded" => ack_superseded = true,
                "--hold" => {
                    hold_dir = Some(std::path::PathBuf::from(
                        args.next().ok_or("--hold needs a directory")?,
                    ));
                }
                "--frames" => {
                    frames_limit = args
                        .next()
                        .ok_or("--frames needs a count")?
                        .parse()
                        .map_err(|err| format!("frames: {err}"))?;
                }
                other => return Err(format!("unknown argument {other}")),
            }
        }

        let conn = Connection::connect_to_env().map_err(|err| format!("connect: {err}"))?;
        let mut event_queue = conn.new_event_queue();
        let qh = event_queue.handle();
        conn.display().get_registry(&qh, ());

        let mut state = Client {
            running: true,
            configured: false,
            frame_ready: true,
            seq: 0,
            width: 480,
            height: 320,
            insets,
            min_size,
            max_size,
            destroy_after,
            recreate_decoration,
            stale_resize,
            invalid_mode,
            hold_dir,
            ack_superseded,
            destroyed_decoration: false,
            request,
            switch_after,
            frames_limit,
            timing_dir,
            timing_hold: false,
            held_serial: None,
            switched: false,
            committed_mode: "unknown",
            pointer_x: 0,
            pointer_y: 0,
            serial: 0,
            compositor: None,
            shm: None,
            surface: None,
            buffer: None,
            file: None,
            wm_base: None,
            seat: None,
            xdg: None,
            decorations: None,
            decoration: None,
        };

        while state.running {
            if state.timing_dir.is_some() || state.hold_dir.is_some() {
                event_queue
                    .dispatch_pending(&mut state)
                    .map_err(|err| format!("dispatch: {err}"))?;
                conn.flush().map_err(|err| format!("flush: {err}"))?;
                state.wait_destroy_hold();
                if let Some(guard) = event_queue.prepare_read() {
                    let _ = guard.read();
                }
                event_queue
                    .dispatch_pending(&mut state)
                    .map_err(|err| format!("dispatch: {err}"))?;
                state.release_timing_hold(&qh)?;
                std::thread::sleep(std::time::Duration::from_millis(20));
            } else {
                event_queue
                    .blocking_dispatch(&mut state)
                    .map_err(|err| format!("dispatch: {err}"))?;
            }
            if state.configured && state.frame_ready && state.held_serial.is_none() {
                state.draw_and_commit(&qh)?;
            }
            if state.frames_limit > 0 && state.seq >= state.frames_limit {
                eprintln!(
                    "decoration-client: done frames={} mode={}",
                    state.seq, state.committed_mode
                );
                break;
            }
        }
        Ok(())
    }

    struct Client {
        running: bool,
        configured: bool,
        frame_ready: bool,
        seq: u32,
        width: u32,
        height: u32,
        insets: Insets,
        min_size: (i32, i32),
        max_size: (i32, i32),
        destroy_after: u32,
        recreate_decoration: bool,
        stale_resize: bool,
        invalid_mode: bool,
        hold_dir: Option<std::path::PathBuf>,
        ack_superseded: bool,
        destroyed_decoration: bool,
        request: Request,
        switch_after: u32,
        frames_limit: u32,
        timing_dir: Option<std::path::PathBuf>,
        timing_hold: bool,
        held_serial: Option<u32>,
        switched: bool,
        committed_mode: &'static str,
        pointer_x: i32,
        pointer_y: i32,
        serial: u32,
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        surface: Option<wl_surface::WlSurface>,
        buffer: Option<wl_buffer::WlBuffer>,
        file: Option<std::fs::File>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        seat: Option<wl_seat::WlSeat>,
        xdg: Option<(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel)>,
        decorations: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
        decoration: Option<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1>,
    }

    impl Client {
        fn client_side(&self) -> bool {
            self.committed_mode != "server"
        }

        fn wait_destroy_hold(&self) {
            let Some(dir) = &self.hold_dir else {
                return;
            };
            if !self.destroyed_decoration || dir.join("commit").exists() {
                return;
            }
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join("stage"), "destroyed");
            while !dir.join("commit").exists() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }

        fn write_timing_stage(&self, stage: &str) {
            if let Some(dir) = &self.timing_dir {
                let _ = std::fs::create_dir_all(dir);
                let _ = std::fs::write(dir.join("stage"), stage);
            }
        }

        fn release_timing_hold(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            let Some(dir) = self.timing_dir.clone() else {
                return Ok(());
            };
            if self.held_serial.is_some() && dir.join("ack").exists() {
                let serial = self.held_serial.take().expect("held serial");
                if let Some((xdg, _)) = self.xdg.as_ref() {
                    eprintln!("decoration-client: delayed ack serial={serial}");
                    xdg.ack_configure(serial);
                }
                self.write_timing_stage("acked");
                self.timing_hold = false;
                self.configured = false;
            }
            if self.held_serial.is_none()
                && dir.join("commit").exists()
                && !dir.join("committed").exists()
            {
                self.configured = true;
                self.draw_and_commit(qh)?;
                let _ = std::fs::write(dir.join("committed"), "1");
                self.write_timing_stage("committed");
            }
            Ok(())
        }

        fn buffer_size(&self) -> (u32, u32) {
            if self.client_side() {
                (
                    self.width + (self.insets.left + self.insets.right) as u32,
                    self.height + (self.insets.top + self.insets.bottom) as u32,
                )
            } else {
                (self.width, self.height)
            }
        }

        fn maybe_init(&mut self, qh: &QueueHandle<Self>) {
            if self.xdg.is_some() {
                self.ensure_decoration(qh);
                return;
            }
            let (Some(wm), Some(surface)) = (self.wm_base.as_ref(), self.surface.as_ref()) else {
                return;
            };
            let xdg = wm.get_xdg_surface(surface, qh, ());
            let toplevel = xdg.get_toplevel(qh, ());
            toplevel.set_title("Decoration client".into());
            toplevel.set_app_id("wawona.decoration.client".into());
            if self.min_size != (0, 0) {
                eprintln!(
                    "decoration-client: set_min_size {},{}",
                    self.min_size.0, self.min_size.1
                );
                toplevel.set_min_size(self.min_size.0, self.min_size.1);
            }
            if self.max_size != (0, 0) {
                eprintln!(
                    "decoration-client: set_max_size {},{}",
                    self.max_size.0, self.max_size.1
                );
                toplevel.set_max_size(self.max_size.0, self.max_size.1);
            }
            surface.commit();
            self.xdg = Some((xdg, toplevel));
            self.ensure_decoration(qh);
        }

        fn ensure_decoration(&mut self, qh: &QueueHandle<Self>) {
            if self.request == Request::None || self.decoration.is_some() {
                return;
            }
            if self.destroyed_decoration && !self.recreate_decoration {
                return;
            }
            let (Some(manager), Some((_, toplevel))) =
                (self.decorations.as_ref(), self.xdg.as_ref())
            else {
                return;
            };
            let decoration = manager.get_toplevel_decoration(toplevel, qh, ());
            match self.request {
                Request::Client if self.invalid_mode => {
                    eprintln!("decoration-client: request set_mode invalid");
                    use wayland_client::Proxy;
                    decoration
                        .send_request(zxdg_toplevel_decoration_v1::Request::SetMode {
                            mode: WEnum::Unknown(99),
                        })
                        .expect("send invalid set_mode");
                }
                Request::Client => {
                    eprintln!("decoration-client: request set_mode client");
                    decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);
                }
                Request::Server => {
                    eprintln!("decoration-client: request set_mode server");
                    decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ServerSide);
                }
                Request::Unset => {
                    eprintln!("decoration-client: request unset_mode");
                    decoration.unset_mode();
                }
                Request::None => {}
            }
            self.decoration = Some(decoration);
        }

        fn draw_and_commit(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            if self.timing_dir.is_some() && !self.switched && self.seq >= 8 {
                if let Some(decoration) = self.decoration.as_ref() {
                    eprintln!("decoration-client: timing set_mode client");
                    decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);
                    self.switched = true;
                    self.timing_hold = true;
                    self.configured = false;
                    return Ok(());
                }
            }
            if self.destroy_after > 0 && !self.destroyed_decoration && self.seq >= self.destroy_after
            {
                if let Some(decoration) = self.decoration.take() {
                    eprintln!("decoration-client: destroy decoration");
                    decoration.destroy();
                    self.destroyed_decoration = true;
                    if self.recreate_decoration {
                        self.ensure_decoration(qh);
                        eprintln!("decoration-client: recreate decoration");
                    }
                    return Ok(());
                }
            }
            if self.switch_after > 0 && !self.switched && self.seq >= self.switch_after {
                if let Some(decoration) = self.decoration.as_ref() {
                    let next = if self.committed_mode == "server" {
                        eprintln!("decoration-client: runtime set_mode client");
                        zxdg_toplevel_decoration_v1::Mode::ClientSide
                    } else {
                        eprintln!("decoration-client: runtime set_mode server");
                        zxdg_toplevel_decoration_v1::Mode::ServerSide
                    };
                    decoration.set_mode(next);
                    self.switched = true;
                    self.configured = false;
                    return Ok(());
                }
            }
            let (buf_w, buf_h) = self.buffer_size();
            self.ensure_buffer(qh, buf_w, buf_h)?;
            self.seq = self.seq.wrapping_add(1);
            let client_side = self.client_side();
            let seq = self.seq;
            let insets = self.insets;
            if let Some(file) = self.file.as_mut() {
                paint(file, buf_w, buf_h, client_side, seq, insets)?;
            }
            let surface = self.surface.as_ref().ok_or("surface missing")?;
            let buffer = self.buffer.as_ref().ok_or("buffer missing")?;
            if let Some((xdg, _)) = self.xdg.as_ref() {
                if self.client_side() {
                    xdg.set_window_geometry(
                        self.insets.origin_x,
                        self.insets.origin_y,
                        self.width as i32,
                        self.height as i32,
                    );
                    eprintln!(
                        "decoration-client: geometry client {}x{} buffer {}x{} origin {},{} inset {},{},{},{}",
                        self.width,
                        self.height,
                        buf_w,
                        buf_h,
                        self.insets.origin_x,
                        self.insets.origin_y,
                        self.insets.left,
                        self.insets.top,
                        self.insets.right,
                        self.insets.bottom
                    );
                } else {
                    xdg.set_window_geometry(0, 0, self.width as i32, self.height as i32);
                    eprintln!(
                        "decoration-client: geometry server {}x{} buffer {}x{}",
                        self.width, self.height, buf_w, buf_h
                    );
                }
            }
            surface.attach(Some(buffer), 0, 0);
            surface.damage_buffer(0, 0, buf_w as i32, buf_h as i32);
            surface.frame(qh, ());
            surface.commit();
            self.frame_ready = false;
            eprintln!(
                "decoration-client: commit seq={} mode={} ack-ready",
                self.seq, self.committed_mode
            );
            Ok(())
        }

        fn ensure_buffer(
            &mut self,
            qh: &QueueHandle<Self>,
            width: u32,
            height: u32,
        ) -> Result<(), String> {
            if self.buffer.is_some() {
                return Ok(());
            }
            let shm = self.shm.as_ref().ok_or("wl_shm missing")?;
            let mut file = tempfile::tempfile().map_err(|err| err.to_string())?;
            paint(&mut file, width, height, self.client_side(), self.seq, self.insets)?;
            let pool = shm.create_pool(file.as_fd(), (width * height * 4) as i32, qh, ());
            let buffer = pool.create_buffer(
                0,
                width as i32,
                height as i32,
                (width * 4) as i32,
                wl_shm::Format::Argb8888,
                qh,
                (),
            );
            pool.destroy();
            self.file = Some(file);
            self.buffer = Some(buffer);
            Ok(())
        }

        fn drop_buffer(&mut self) {
            if let Some(buffer) = self.buffer.take() {
                buffer.destroy();
            }
            self.file = None;
        }
    }

    fn paint(
        file: &mut std::fs::File,
        width: u32,
        height: u32,
        client_side: bool,
        seq: u32,
        insets: Insets,
    ) -> Result<(), String> {
        file.set_len((width * height * 4) as u64)
            .map_err(|err| err.to_string())?;
        file.seek(SeekFrom::Start(0))
            .map_err(|err| err.to_string())?;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                let (b, g, r, a) = if client_side {
                    let inset = x >= insets.left.max(0) as u32
                        && y >= insets.top.max(0) as u32
                        && x < width - insets.right.max(0) as u32
                        && y < height - insets.bottom.max(0) as u32;
                    if !inset {
                        (0, 0, 0, 0)
                    } else if y < (insets.top.max(0) + TITLE) as u32 {
                        (0x30, 0x30, 0xc0, 0xff)
                    } else if ((seq / 8) + x / 24 + y / 24) % 2 == 0 {
                        (0x40, 0x70, 0x40, 0xff)
                    } else {
                        (0x30, 0x58, 0x30, 0xff)
                    }
                } else if y < 28 {
                    (0xd0, 0x70, 0x20, 0xff)
                } else {
                    (0x48, 0x40, 0x38, 0xff)
                };
                pixels[i] = b;
                pixels[i + 1] = g;
                pixels[i + 2] = r;
                pixels[i + 3] = a;
            }
        }
        file.write_all(&pixels).map_err(|err| err.to_string())?;
        file.flush().map_err(|err| err.to_string())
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
                name, interface, ..
            } = event
            else {
                return;
            };
            eprintln!("decoration-client: global {interface}");
            match interface.as_str() {
                "wl_compositor" => {
                    let compositor =
                        registry.bind::<wl_compositor::WlCompositor, _, _>(name, 4, qh, ());
                    let surface = compositor.create_surface(qh, ());
                    state.compositor = Some(compositor);
                    state.surface = Some(surface);
                    state.maybe_init(qh);
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind::<wl_shm::WlShm, _, _>(name, 1, qh, ()));
                }
                "xdg_wm_base" => {
                    state.wm_base =
                        Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(name, 1, qh, ()));
                    state.maybe_init(qh);
                }
                "zxdg_decoration_manager_v1" => {
                    state.decorations = Some(
                        registry.bind::<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1, _, _>(
                            name,
                            1,
                            qh,
                            (),
                        ),
                    );
                    state.maybe_init(qh);
                }
                "wl_seat" => {
                    state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(name, 5, qh, ()));
                }
                _ => {}
            }
        }
    }

    wayland_client::delegate_noop!(Client: ignore wl_compositor::WlCompositor);
    wayland_client::delegate_noop!(Client: ignore wl_surface::WlSurface);
    wayland_client::delegate_noop!(Client: ignore wl_shm::WlShm);
    wayland_client::delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
    wayland_client::delegate_noop!(Client: ignore wl_buffer::WlBuffer);
    wayland_client::delegate_noop!(Client: ignore zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);

    impl Dispatch<wl_seat::WlSeat, ()> for Client {
        fn event(
            state: &mut Self,
            seat: &wl_seat::WlSeat,
            event: wl_seat::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_seat::Event::Capabilities {
                capabilities: WEnum::Value(caps),
            } = event
            {
                if caps.contains(wl_seat::Capability::Pointer) {
                    seat.get_pointer(qh, ());
                }
                if caps.contains(wl_seat::Capability::Keyboard) {
                    seat.get_keyboard(qh, ());
                }
            }
            let _ = state;
        }
    }

    impl Dispatch<wl_pointer::WlPointer, ()> for Client {
        fn event(
            state: &mut Self,
            _: &wl_pointer::WlPointer,
            event: wl_pointer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_pointer::Event::Enter {
                    serial,
                    surface_x,
                    surface_y,
                    ..
                } => {
                    state.serial = serial;
                    state.pointer_x = surface_x as i32;
                    state.pointer_y = surface_y as i32;
                }
                wl_pointer::Event::Motion {
                    surface_x,
                    surface_y,
                    ..
                } => {
                    state.pointer_x = surface_x as i32;
                    state.pointer_y = surface_y as i32;
                }
                wl_pointer::Event::Button {
                    serial,
                    button,
                    state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                    ..
                } if button == 0x110 && state.client_side() => {
                    state.serial = serial;
                    let Some((_, toplevel)) = state.xdg.as_ref() else {
                        return;
                    };
                    let Some(seat) = state.seat.as_ref() else {
                        return;
                    };
                    let x = state.pointer_x;
                    let y = state.pointer_y;
                    let (buf_w, buf_h) = state.buffer_size();
                    let edge = resize_edge(x, y, buf_w as i32, buf_h as i32, state.insets);
                    eprintln!("decoration-client: button {x},{y} edge={edge:?} serial={serial}");
                    if let Some(edge) = edge {
                        let request_serial = if state.stale_resize {
                            serial.wrapping_sub(1)
                        } else {
                            serial
                        };
                        eprintln!(
                            "decoration-client: request resize {edge:?} serial={request_serial}"
                        );
                        toplevel.resize(seat, request_serial, edge);
                    } else if y >= state.insets.top && y < state.insets.top + TITLE {
                        eprintln!("decoration-client: request move");
                        toplevel._move(seat, serial);
                    }
                }
                _ => {}
            }
        }
    }

    impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
        fn event(
            _: &mut Self,
            _: &wl_keyboard::WlKeyboard,
            _: wl_keyboard::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    fn parse_pair(spec: String, label: &str) -> Result<(i32, i32), String> {
        let parts: Vec<i32> = spec
            .split(',')
            .map(|part| part.parse().map_err(|err| format!("{label}: {err}")))
            .collect::<Result<_, _>>()?;
        if parts.len() != 2 || parts.iter().any(|part| *part < 0) {
            return Err(format!("--{label} needs two non-negative integers"));
        }
        Ok((parts[0], parts[1]))
    }

    fn resize_edge(
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        insets: Insets,
    ) -> Option<xdg_toplevel::ResizeEdge> {
        let left = x < insets.left.max(0) + 6;
        let right = x >= width - insets.right.max(0) - 6;
        let top = y < insets.top.max(0) + 6;
        let bottom = y >= height - insets.bottom.max(0) - 6;
        Some(match (left, right, top, bottom) {
            (true, _, true, _) => xdg_toplevel::ResizeEdge::TopLeft,
            (_, true, true, _) => xdg_toplevel::ResizeEdge::TopRight,
            (true, _, _, true) => xdg_toplevel::ResizeEdge::BottomLeft,
            (_, true, _, true) => xdg_toplevel::ResizeEdge::BottomRight,
            (true, _, _, _) => xdg_toplevel::ResizeEdge::Left,
            (_, true, _, _) => xdg_toplevel::ResizeEdge::Right,
            (_, _, true, _) => xdg_toplevel::ResizeEdge::Top,
            (_, _, _, true) => xdg_toplevel::ResizeEdge::Bottom,
            _ => return None,
        })
    }

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
        fn event(
            _: &mut Self,
            wm_base: &xdg_wm_base::XdgWmBase,
            event: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = event {
                wm_base.pong(serial);
            }
        }
    }

    impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
        fn event(
            state: &mut Self,
            xdg_surface: &xdg_surface::XdgSurface,
            event: xdg_surface::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial, .. } = event {
                if state.timing_hold {
                    if state.ack_superseded && state.held_serial.is_some() {
                        eprintln!(
                            "decoration-client: superseded configure serial={serial} held={}",
                            state.held_serial.unwrap_or(0)
                        );
                        state.write_timing_stage("superseded");
                        return;
                    }
                    eprintln!("decoration-client: hold configure serial={serial}");
                    state.held_serial = Some(serial);
                    state.write_timing_stage("configured");
                    return;
                }
                eprintln!("decoration-client: ack_configure serial={serial}");
                xdg_surface.ack_configure(serial);
                state.configured = true;
                state.drop_buffer();
                if let Err(err) = state.draw_and_commit(qh) {
                    eprintln!("decoration-client: {err}");
                    state.running = false;
                }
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
                xdg_toplevel::Event::Close => {
                    eprintln!("decoration-client: close");
                    state.running = false;
                }
                xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => {
                    eprintln!("decoration-client: toplevel configure {width}x{height}");
                    state.width = width as u32;
                    state.height = height as u32;
                    state.drop_buffer();
                }
                _ => {}
            }
        }
    }

    impl Dispatch<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1, ()> for Client {
        fn event(
            state: &mut Self,
            _: &zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
            event: zxdg_toplevel_decoration_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zxdg_toplevel_decoration_v1::Event::Configure { mode } = event {
                state.committed_mode = match mode {
                    WEnum::Value(zxdg_toplevel_decoration_v1::Mode::ServerSide) => "server",
                    WEnum::Value(zxdg_toplevel_decoration_v1::Mode::ClientSide) => "client",
                    _ => "other",
                };
                state.drop_buffer();
                eprintln!(
                    "decoration-client: decoration configure {}",
                    state.committed_mode
                );
            }
        }
    }

    impl Dispatch<wl_callback::WlCallback, ()> for Client {
        fn event(
            state: &mut Self,
            _: &wl_callback::WlCallback,
            event: wl_callback::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_callback::Event::Done { .. } = event {
                state.frame_ready = true;
            }
        }
    }
}
