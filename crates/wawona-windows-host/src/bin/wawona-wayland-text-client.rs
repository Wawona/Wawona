//! Wayland text-input-v3 lab client. Records enter, preedit, commit, and leave.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-wayland-text-client runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = client::run() {
        eprintln!("wawona-wayland-text-client: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod client {
    use std::fs::OpenOptions;
    use std::io::{Seek, SeekFrom, Write};

    use wawona_portable_io::AsFd;
    use wayland_client::{
        protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_registry, wl_seat, wl_shm,
            wl_shm_pool, wl_surface,
        },
        Connection, Dispatch, QueueHandle, WEnum,
    };
    use wayland_protocols::wp::text_input::zv3::client::{
        zwp_text_input_manager_v3, zwp_text_input_v3,
    };
    use wayland_protocols::xdg::decoration::zv1::client::{
        zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    const WIDTH: u32 = 480;
    const HEIGHT: u32 = 240;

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
            keys: 0,
            key_downs: 0,
            key_ups: 0,
            last_key: 0,
            last_key_state: 0,
            mods: 0,
            entered: false,
            enabled: false,
            allow_enable: std::env::var_os("WWN_TEXT_NO_ENABLE").is_none(),
            title: std::env::var("WWN_TEXT_TITLE").unwrap_or_else(|_| "Text input client".into()),
            preedit: String::new(),
            committed: String::new(),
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
            keyboard: None,
            text_manager: None,
            text_input: None,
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
            event_queue
                .blocking_dispatch(&mut state)
                .map_err(|err| format!("dispatch: {err}"))?;
        }
        state.write_status();
        Ok(())
    }

    fn stop_requested() -> bool {
        std::env::var_os("WWN_TEXT_STOP")
            .map(std::path::PathBuf::from)
            .is_some_and(|path| path.exists())
    }

    struct Client {
        running: bool,
        configured: bool,
        frame_ready: bool,
        seq: u32,
        keys: u32,
        key_downs: u32,
        key_ups: u32,
        last_key: u32,
        last_key_state: u32,
        mods: u32,
        entered: bool,
        enabled: bool,
        allow_enable: bool,
        title: String,
        preedit: String,
        committed: String,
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
        keyboard: Option<wl_keyboard::WlKeyboard>,
        text_manager: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
        text_input: Option<zwp_text_input_v3::ZwpTextInputV3>,
    }

    impl Client {
        fn record(&mut self, line: &str) {
            eprintln!("text-client: {line}");
            self.events.push(line.to_string());
            self.write_status();
        }

        fn write_status(&self) {
            let Some(dir) = std::env::var_os("WWN_TEXT_STATUS") else {
                return;
            };
            let dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&dir);
            let body = format!(
                "frames={}\nkeys={}\nkey_downs={}\nkey_ups={}\nlast_key={}\nlast_key_state={}\nmods={}\nentered={}\nenabled={}\npreedit={}\ncommitted={}\nevents={}\n",
                self.seq,
                self.keys,
                self.key_downs,
                self.key_ups,
                self.last_key,
                self.last_key_state,
                self.mods,
                self.entered as u8,
                self.enabled as u8,
                self.preedit,
                self.committed,
                self.events.join("|")
            );
            let _ = std::fs::write(dir.join("status"), body);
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

        fn enable_text(&mut self) {
            if !self.allow_enable {
                return;
            }
            let Some(text) = self.text_input.as_ref() else {
                return;
            };
            if self.enabled {
                return;
            }
            text.enable();
            text.set_surrounding_text(
                self.committed.clone(),
                self.committed.len() as i32,
                self.committed.len() as i32,
            );
            text.set_content_type(
                zwp_text_input_v3::ContentHint::None,
                zwp_text_input_v3::ContentPurpose::Normal,
            );
            text.set_cursor_rectangle(24, 48, 2, 18);
            text.commit();
            self.enabled = true;
            self.record("enable");
        }

        fn disable_text(&mut self) {
            let Some(text) = self.text_input.as_ref() else {
                return;
            };
            if !self.enabled {
                return;
            }
            text.disable();
            text.commit();
            self.enabled = false;
            self.preedit.clear();
            self.record("disable");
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
            toplevel.set_app_id("wawona.text.client".into());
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

        fn draw_and_commit(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            self.ensure_buffer(qh)?;
            self.seq = self.seq.wrapping_add(1);
            let preedit = !self.preedit.is_empty();
            let committed = !self.committed.is_empty();
            if let Some(file) = self.file.as_mut() {
                paint(file, preedit, committed)?;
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
            paint(&mut file, false, false)?;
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

    fn paint(file: &mut std::fs::File, preedit: bool, committed: bool) -> Result<(), String> {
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
                } else if preedit && y >= 48 && y < 96 {
                    (0x20, 0xc0, 0xe0)
                } else if committed && y >= 112 && y < 160 {
                    (0x30, 0xa0, 0x40)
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
                "zwp_text_input_manager_v3" => {
                    state.text_manager = Some(registry.bind(name, 1, qh, ()));
                }
                _ => {}
            }
            if let (Some(manager), Some(seat), None) = (
                state.text_manager.as_ref(),
                state.seat.as_ref(),
                state.text_input.as_ref(),
            ) {
                state.text_input = Some(manager.get_text_input(seat, qh, ()));
            }
            state.maybe_init(qh);
        }
    }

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
                if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                    state.keyboard = Some(seat.get_keyboard(qh, ()));
                }
            }
        }
    }

    impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
        fn event(
            state: &mut Self,
            _: &wl_keyboard::WlKeyboard,
            event: wl_keyboard::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_keyboard::Event::Enter { .. } => {
                    state.entered = true;
                    state.record("keyboard-enter");
                    state.enable_text();
                }
                wl_keyboard::Event::Leave { .. } => {
                    state.entered = false;
                    state.record("keyboard-leave");
                    state.disable_text();
                }
                wl_keyboard::Event::Key {
                    key,
                    state: key_state,
                    ..
                } => {
                    let pressed = matches!(key_state, WEnum::Value(wl_keyboard::KeyState::Pressed));
                    state.keys = state.keys.saturating_add(1);
                    if pressed {
                        state.key_downs = state.key_downs.saturating_add(1);
                        state.last_key_state = 1;
                    } else {
                        state.key_ups = state.key_ups.saturating_add(1);
                        state.last_key_state = 0;
                    }
                    state.last_key = key;
                    state.record(&format!(
                        "key {key} {}",
                        if pressed { "down" } else { "up" }
                    ));
                }
                wl_keyboard::Event::Modifiers { mods_depressed, .. } => {
                    state.mods = mods_depressed;
                    state.record(&format!("mods {mods_depressed}"));
                }
                _ => {}
            }
        }
    }

    impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for Client {
        fn event(
            state: &mut Self,
            _: &zwp_text_input_v3::ZwpTextInputV3,
            event: zwp_text_input_v3::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                zwp_text_input_v3::Event::Enter { .. } => {
                    state.record("text-enter");
                    state.enable_text();
                }
                zwp_text_input_v3::Event::Leave { .. } => {
                    state.preedit.clear();
                    state.record("text-leave");
                    state.disable_text();
                }
                zwp_text_input_v3::Event::PreeditString {
                    text,
                    cursor_begin,
                    cursor_end,
                } => {
                    state.preedit = text.unwrap_or_default();
                    state.record(&format!(
                        "preedit {} cursor={},{}",
                        state.preedit, cursor_begin, cursor_end
                    ));
                }
                zwp_text_input_v3::Event::CommitString { text } => {
                    let text = text.unwrap_or_default();
                    state.committed.push_str(&text);
                    state.preedit.clear();
                    state.record(&format!("commit {text}"));
                }
                zwp_text_input_v3::Event::Done { serial } => {
                    state.record(&format!("done {serial}"));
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
    ignore_dispatch!(zwp_text_input_manager_v3::ZwpTextInputManagerV3);
}
