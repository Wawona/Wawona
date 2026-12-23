//! Lab Wayland client. Connects to the Smithay display and commits wl_shm frames.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-wayland-client runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = client::run() {
        eprintln!("wawona-wayland-client: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod client {
    use std::io::{Seek, SeekFrom, Write};

    use wawona_portable_io::AsFd;
    use wayland_client::{
        protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_registry, wl_seat, wl_shm,
            wl_shm_pool, wl_surface,
        },
        Connection, Dispatch, QueueHandle, WEnum,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    const WIDTH: u32 = 640;
    const HEIGHT: u32 = 480;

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
            compositor: None,
            shm: None,
            surface: None,
            buffer: None,
            file: None,
            wm_base: None,
            xdg: None,
        };

        while state.running {
            event_queue
                .blocking_dispatch(&mut state)
                .map_err(|err| format!("dispatch: {err}"))?;
            if state.configured && state.frame_ready {
                state.draw_and_commit(&qh)?;
            }
        }
        Ok(())
    }

    struct Client {
        running: bool,
        configured: bool,
        frame_ready: bool,
        seq: u32,
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        surface: Option<wl_surface::WlSurface>,
        buffer: Option<wl_buffer::WlBuffer>,
        file: Option<std::fs::File>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        xdg: Option<(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel)>,
    }

    impl Client {
        fn ensure_buffer(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            if self.buffer.is_some() {
                return Ok(());
            }
            let shm = self.shm.as_ref().ok_or("wl_shm missing")?;
            let mut file = tempfile::tempfile().map_err(|err| err.to_string())?;
            paint(&mut file, self.seq)?;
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

        fn maybe_init_xdg(&mut self, qh: &QueueHandle<Self>) {
            if self.xdg.is_some() {
                return;
            }
            let (Some(wm), Some(surface)) = (self.wm_base.as_ref(), self.surface.as_ref()) else {
                return;
            };
            let xdg = wm.get_xdg_surface(surface, qh, ());
            let toplevel = xdg.get_toplevel(qh, ());
            toplevel.set_title("Smithay client".into());
            toplevel.set_app_id("wawona.smithay.client".into());
            surface.commit();
            self.xdg = Some((xdg, toplevel));
        }

        fn draw_and_commit(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            self.ensure_buffer(qh)?;
            self.seq = self.seq.wrapping_add(1);
            if let Some(file) = self.file.as_mut() {
                paint(file, self.seq)?;
            }
            let surface = self.surface.as_ref().ok_or("surface missing")?;
            let buffer = self.buffer.as_ref().ok_or("buffer missing")?;
            surface.attach(Some(buffer), 0, 0);
            surface.damage_buffer(0, 0, WIDTH as i32, HEIGHT as i32);
            surface.frame(qh, ());
            surface.commit();
            self.frame_ready = false;
            if self.seq == 1 || self.seq % 30 == 0 {
                eprintln!("wawona-wayland-client: committed frame {}", self.seq);
            }
            Ok(())
        }
    }

    fn paint(file: &mut std::fs::File, seq: u32) -> Result<(), String> {
        file.seek(SeekFrom::Start(0))
            .map_err(|err| err.to_string())?;
        let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
        let bar = seq.wrapping_mul(4) % WIDTH;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let i = ((y * WIDTH + x) * 4) as usize;
                let on_bar = x.abs_diff(bar) < 10;
                let (b, g, r) = if on_bar {
                    (0xff, 0xff, 0xff)
                } else if y < 72 {
                    (0x20, 0x70, 0xd0)
                } else if ((x / 40) + (y / 40)) % 2 == 0 {
                    (0x28, 0x28, 0x30)
                } else {
                    (0x40, 0x48, 0x58)
                };
                pixels[i] = b;
                pixels[i + 1] = g;
                pixels[i + 2] = r;
                pixels[i + 3] = 0xff;
            }
        }
        stamp(&mut pixels, 24, 24, b"SMITHAY");
        file.write_all(&pixels).map_err(|err| err.to_string())?;
        file.flush().map_err(|err| err.to_string())
    }

    fn stamp(pixels: &mut [u8], origin_x: u32, origin_y: u32, text: &[u8]) {
        for (index, ch) in text.iter().enumerate() {
            let glyph = glyph(*ch);
            for row in 0..7u32 {
                for col in 0..5u32 {
                    if glyph[row as usize] & (1 << (4 - col)) == 0 {
                        continue;
                    }
                    for dy in 0..4u32 {
                        for dx in 0..4u32 {
                            let x = origin_x + index as u32 * 28 + col * 4 + dx;
                            let y = origin_y + row * 4 + dy;
                            if x >= WIDTH || y >= HEIGHT {
                                continue;
                            }
                            let i = ((y * WIDTH + x) * 4) as usize;
                            pixels[i] = 0xff;
                            pixels[i + 1] = 0xff;
                            pixels[i + 2] = 0xff;
                            pixels[i + 3] = 0xff;
                        }
                    }
                }
            }
        }
    }

    fn glyph(ch: u8) -> [u8; 7] {
        match ch {
            b'S' => [
                0b01110, 0b10001, 0b10000, 0b01110, 0b00001, 0b10001, 0b01110,
            ],
            b'M' => [
                0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001,
            ],
            b'I' => [
                0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
            ],
            b'T' => [
                0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
            ],
            b'H' => [
                0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
            ],
            b'A' => [
                0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
            ],
            b'Y' => [
                0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
            ],
            _ => [0; 7],
        }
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
            eprintln!("wawona-wayland-client: global {interface}");
            match interface.as_str() {
                "wl_compositor" => {
                    let compositor =
                        registry.bind::<wl_compositor::WlCompositor, _, _>(name, 4, qh, ());
                    let surface = compositor.create_surface(qh, ());
                    state.compositor = Some(compositor);
                    state.surface = Some(surface);
                    state.maybe_init_xdg(qh);
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind::<wl_shm::WlShm, _, _>(name, 1, qh, ()));
                }
                "xdg_wm_base" => {
                    state.wm_base =
                        Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(name, 1, qh, ()));
                    state.maybe_init_xdg(qh);
                }
                "wl_seat" => {
                    registry.bind::<wl_seat::WlSeat, _, _>(name, 1, qh, ());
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
                xdg_surface.ack_configure(serial);
                state.configured = true;
                if let Err(err) = state.draw_and_commit(qh) {
                    eprintln!("wawona-wayland-client: {err}");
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
            if let xdg_toplevel::Event::Close = event {
                state.running = false;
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

    impl Dispatch<wl_seat::WlSeat, ()> for Client {
        fn event(
            _: &mut Self,
            seat: &wl_seat::WlSeat,
            event: wl_seat::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_seat::Event::Capabilities {
                capabilities: WEnum::Value(capabilities),
            } = event
            {
                if capabilities.contains(wl_seat::Capability::Keyboard) {
                    seat.get_keyboard(qh, ());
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
            if let wl_keyboard::Event::Key { key, .. } = event {
                if key == 1 {
                    state.running = false;
                }
            }
        }
    }
}
