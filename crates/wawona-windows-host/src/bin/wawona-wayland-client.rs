//! Lab Wayland client. Connects to the Smithay display and commits wl_shm frames.
//!
//! With WAWONA_CLIENT_CLIPBOARD=<text> it also uses the clipboard: it pastes
//! every text selection another client or the host offers (status
//! `pasted=`), and on a KEY_C press it copies <text> (status `copied=`).
//! Without it the client binds no data device and behaves as before.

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

    use wawona_portable_io::{pipe, read_transfer, write_all_deadline, AsFd};
    use wayland_client::{
        protocol::{
            wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager,
            wl_data_offer, wl_data_source, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
            wl_shm_pool, wl_subcompositor, wl_subsurface, wl_surface,
        },
        Connection, Dispatch, QueueHandle, WEnum,
    };
    use wayland_protocols::xdg::decoration::zv1::client::{
        zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    const INITIAL_WIDTH: u32 = 640;
    const INITIAL_HEIGHT: u32 = 480;
    const SUB_WIDTH: u32 = 96;
    const SUB_HEIGHT: u32 = 64;
    const SUB_X: i32 = 80;
    const SUB_Y: i32 = 140;
    const TEXT_MIME: &str = "text/plain;charset=utf-8";
    const MAX_PASTE: usize = 64 * 1024;
    /// evdev KEY_C: copy WAWONA_CLIENT_CLIPBOARD.
    const KEY_C: u32 = 46;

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
            width: INITIAL_WIDTH,
            height: INITIAL_HEIGHT,
            pointer_events: 0,
            last_key: 0,
            compositor: None,
            shm: None,
            surface: None,
            buffer: None,
            file: None,
            wm_base: None,
            decorations: None,
            decoration: None,
            xdg: None,
            subcompositor: None,
            subsurface: None,
            sub_surface: None,
            sub_buffer: None,
            sub_file: None,
            clipboard: std::env::var("WAWONA_CLIENT_CLIPBOARD").ok(),
            seat: None,
            data_manager: None,
            data_device: None,
            offers: Vec::new(),
            selection: None,
            paste: None,
            source: None,
            pasted: String::new(),
            copied: 0,
        };
        state.write_status();

        while state.running {
            event_queue
                .blocking_dispatch(&mut state)
                .map_err(|err| format!("dispatch: {err}"))?;
            if let Some(offer) = state.paste.take() {
                state.receive(&conn, &offer)?;
            }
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
        width: u32,
        height: u32,
        pointer_events: u32,
        last_key: u32,
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        surface: Option<wl_surface::WlSurface>,
        buffer: Option<wl_buffer::WlBuffer>,
        file: Option<std::fs::File>,
        wm_base: Option<xdg_wm_base::XdgWmBase>,
        decorations: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
        decoration: Option<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1>,
        xdg: Option<(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel)>,
        subcompositor: Option<wl_subcompositor::WlSubcompositor>,
        subsurface: Option<wl_subsurface::WlSubsurface>,
        sub_surface: Option<wl_surface::WlSurface>,
        sub_buffer: Option<wl_buffer::WlBuffer>,
        sub_file: Option<std::fs::File>,
        /// WAWONA_CLIENT_CLIPBOARD: the text to copy; None leaves the clipboard alone.
        clipboard: Option<String>,
        seat: Option<wl_seat::WlSeat>,
        data_manager: Option<wl_data_device_manager::WlDataDeviceManager>,
        data_device: Option<wl_data_device::WlDataDevice>,
        /// Offers introduced by wl_data_device.data_offer, with their mime types.
        offers: Vec<(wl_data_offer::WlDataOffer, Vec<String>)>,
        selection: Option<wl_data_offer::WlDataOffer>,
        /// A text selection to read once dispatch returns.
        paste: Option<wl_data_offer::WlDataOffer>,
        /// This client's own selection, while it is the clipboard owner.
        source: Option<wl_data_source::WlDataSource>,
        pasted: String,
        copied: u32,
    }

    impl Client {
        fn ensure_buffer(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            if self.buffer.is_some() {
                return Ok(());
            }
            let shm = self.shm.as_ref().ok_or("wl_shm missing")?;
            let mut file = tempfile::tempfile().map_err(|err| err.to_string())?;
            paint(&mut file, self.width, self.height)?;
            let pool = shm.create_pool(file.as_fd(), (self.width * self.height * 4) as i32, qh, ());
            let buffer = pool.create_buffer(
                0,
                self.width as i32,
                self.height as i32,
                (self.width * 4) as i32,
                wl_shm::Format::Argb8888,
                qh,
                (),
            );
            pool.destroy();
            self.file = Some(file);
            self.buffer = Some(buffer);
            Ok(())
        }

        fn ensure_subsurface(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            if self.sub_buffer.is_some() {
                return Ok(());
            }
            let (Some(compositor), Some(subcompositor), Some(parent), Some(shm)) = (
                self.compositor.as_ref(),
                self.subcompositor.as_ref(),
                self.surface.as_ref(),
                self.shm.as_ref(),
            ) else {
                return Ok(());
            };
            let child = compositor.create_surface(qh, ());
            let subsurface = subcompositor.get_subsurface(&child, parent, qh, ());
            subsurface.set_position(SUB_X, SUB_Y);
            subsurface.place_above(parent);
            let mut file = tempfile::tempfile().map_err(|err| err.to_string())?;
            paint_subsurface(&mut file)?;
            let pool = shm.create_pool(file.as_fd(), (SUB_WIDTH * SUB_HEIGHT * 4) as i32, qh, ());
            let buffer = pool.create_buffer(
                0,
                SUB_WIDTH as i32,
                SUB_HEIGHT as i32,
                (SUB_WIDTH * 4) as i32,
                wl_shm::Format::Argb8888,
                qh,
                (),
            );
            pool.destroy();
            child.attach(Some(&buffer), 0, 0);
            child.damage_buffer(0, 0, SUB_WIDTH as i32, SUB_HEIGHT as i32);
            child.commit();
            self.sub_surface = Some(child);
            self.subsurface = Some(subsurface);
            self.sub_file = Some(file);
            self.sub_buffer = Some(buffer);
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
            self.request_server_decoration(qh);
        }

        fn request_server_decoration(&mut self, qh: &QueueHandle<Self>) {
            if self.decoration.is_some() {
                return;
            }
            let (Some(manager), Some((_, toplevel)), Some(surface)) = (
                self.decorations.as_ref(),
                self.xdg.as_ref(),
                self.surface.as_ref(),
            ) else {
                return;
            };
            // The host gate resizes this window with SetWindowPos. That path
            // configures the client only while the HWND is server-decorated.
            let decoration = manager.get_toplevel_decoration(toplevel, qh, ());
            decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ServerSide);
            surface.commit();
            self.decoration = Some(decoration);
        }

        fn draw_and_commit(&mut self, qh: &QueueHandle<Self>) -> Result<(), String> {
            self.ensure_buffer(qh)?;
            self.ensure_subsurface(qh)?;
            self.seq = self.seq.wrapping_add(1);
            if let Some(file) = self.file.as_mut() {
                paint(file, self.width, self.height)?;
            }
            let surface = self.surface.as_ref().ok_or("surface missing")?;
            let buffer = self.buffer.as_ref().ok_or("buffer missing")?;
            surface.attach(Some(buffer), 0, 0);
            surface.damage_buffer(0, 0, self.width as i32, self.height as i32);
            surface.frame(qh, ());
            surface.commit();
            self.frame_ready = false;
            if self.seq == 1 || self.seq % 1000 == 0 {
                eprintln!("wawona-wayland-client: committed frame {}", self.seq);
            }
            self.write_status();
            Ok(())
        }

        fn maybe_init_clipboard(&mut self, qh: &QueueHandle<Self>) {
            if self.clipboard.is_none() || self.data_device.is_some() {
                return;
            }
            let (Some(manager), Some(seat)) = (self.data_manager.as_ref(), self.seat.as_ref())
            else {
                return;
            };
            self.data_device = Some(manager.get_data_device(seat, qh, ()));
        }

        /// Read a text selection. The roundtrip lets the Windows handle
        /// transfer finish before this thread blocks on the pipe.
        fn receive(
            &mut self,
            conn: &Connection,
            offer: &wl_data_offer::WlDataOffer,
        ) -> Result<(), String> {
            let (reader, writer) = pipe().map_err(|err| err.to_string())?;
            offer.receive(TEXT_MIME.into(), writer.as_fd());
            conn.flush().map_err(|err| err.to_string())?;
            conn.roundtrip().map_err(|err| err.to_string())?;
            drop(writer);
            let bytes = read_transfer(reader, MAX_PASTE).map_err(|err| err.to_string())?;
            self.pasted = String::from_utf8_lossy(&bytes).replace('\n', "\\n");
            eprintln!("wawona-wayland-client: pasted {} bytes", bytes.len());
            self.write_status();
            Ok(())
        }

        fn copy(&mut self, serial: u32, qh: &QueueHandle<Self>) {
            let (Some(_), Some(manager), Some(device)) = (
                self.clipboard.as_ref(),
                self.data_manager.as_ref(),
                self.data_device.as_ref(),
            ) else {
                return;
            };
            let source = manager.create_data_source(qh, ());
            source.offer(TEXT_MIME.into());
            device.set_selection(Some(&source), serial);
            if let Some(old) = self.source.replace(source) {
                old.destroy();
            }
        }

        fn resize(&mut self, width: u32, height: u32) {
            if width == 0 || height == 0 || (width == self.width && height == self.height) {
                return;
            }
            self.width = width;
            self.height = height;
            if let Some(buffer) = self.buffer.take() {
                buffer.destroy();
            }
            self.file = None;
        }

        fn write_status(&self) {
            let Some(path) = std::env::var_os("WAWONA_CLIENT_STATUS") else {
                return;
            };
            let body = format!(
                "frames={}\nwidth={}\nheight={}\npointer={}\nkey={}\nsubsurface={}\ncopied={}\npasted={}\n",
                self.seq,
                self.width,
                self.height,
                self.pointer_events,
                self.last_key,
                u8::from(self.sub_buffer.is_some()),
                self.copied,
                self.pasted
            );
            let _ = std::fs::write(path, body);
        }
    }

    fn paint_subsurface(file: &mut std::fs::File) -> Result<(), String> {
        file.set_len((SUB_WIDTH * SUB_HEIGHT * 4) as u64)
            .map_err(|err| err.to_string())?;
        file.seek(SeekFrom::Start(0))
            .map_err(|err| err.to_string())?;
        let mut pixels = vec![0u8; (SUB_WIDTH * SUB_HEIGHT * 4) as usize];
        for px in pixels.as_chunks_mut::<4>().0 {
            px[0] = 0xff;
            px[1] = 0x00;
            px[2] = 0xff;
            px[3] = 0xff;
        }
        file.write_all(&pixels).map_err(|err| err.to_string())?;
        file.flush().map_err(|err| err.to_string())
    }

    fn paint(file: &mut std::fs::File, width: u32, height: u32) -> Result<(), String> {
        file.set_len((width * height * 4) as u64)
            .map_err(|err| err.to_string())?;
        file.seek(SeekFrom::Start(0))
            .map_err(|err| err.to_string())?;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                let (b, g, r) = if y < 72 {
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
        stamp(&mut pixels, width, height, 24, 24, b"SMITHAY");
        file.write_all(&pixels).map_err(|err| err.to_string())?;
        file.flush().map_err(|err| err.to_string())
    }

    fn stamp(
        pixels: &mut [u8],
        width: u32,
        height: u32,
        origin_x: u32,
        origin_y: u32,
        text: &[u8],
    ) {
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
                            if x >= width || y >= height {
                                continue;
                            }
                            let i = ((y * width + x) * 4) as usize;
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
                "wl_subcompositor" => {
                    state.subcompositor = Some(
                        registry.bind::<wl_subcompositor::WlSubcompositor, _, _>(name, 1, qh, ()),
                    );
                }
                "xdg_wm_base" => {
                    state.wm_base =
                        Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(name, 1, qh, ()));
                    state.maybe_init_xdg(qh);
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
                    state.maybe_init_xdg(qh);
                    state.request_server_decoration(qh);
                }
                "wl_seat" => {
                    state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(name, 1, qh, ()));
                    state.maybe_init_clipboard(qh);
                }
                "wl_data_device_manager" if state.clipboard.is_some() => {
                    state.data_manager = Some(
                        registry.bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(
                            name,
                            3,
                            qh,
                            (),
                        ),
                    );
                    state.maybe_init_clipboard(qh);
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
    wayland_client::delegate_noop!(Client: ignore wl_subcompositor::WlSubcompositor);
    wayland_client::delegate_noop!(Client: ignore wl_subsurface::WlSubsurface);
    wayland_client::delegate_noop!(Client: ignore zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);
    wayland_client::delegate_noop!(Client: ignore zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1);
    wayland_client::delegate_noop!(Client: ignore wl_data_device_manager::WlDataDeviceManager);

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
                wl_data_device::Event::DataOffer { id } => state.offers.push((id, Vec::new())),
                wl_data_device::Event::Selection { id } => {
                    if let Some(old) = state.selection.take() {
                        state.offers.retain(|(offer, _)| *offer != old);
                        old.destroy();
                    }
                    let Some(offer) = id else {
                        return;
                    };
                    let text = state
                        .offers
                        .iter()
                        .any(|(o, mimes)| *o == offer && mimes.iter().any(|m| m == TEXT_MIME));
                    // Reading this client's own selection would wait on itself.
                    if text && state.source.is_none() {
                        state.paste = Some(offer.clone());
                    }
                    state.selection = Some(offer);
                }
                _ => {}
            }
        }
    }

    impl Dispatch<wl_data_offer::WlDataOffer, ()> for Client {
        fn event(
            state: &mut Self,
            offer: &wl_data_offer::WlDataOffer,
            event: wl_data_offer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_data_offer::Event::Offer { mime_type } = event {
                if let Some((_, mimes)) = state.offers.iter_mut().find(|(o, _)| o == offer) {
                    mimes.push(mime_type);
                }
            }
        }
    }

    impl Dispatch<wl_data_source::WlDataSource, ()> for Client {
        fn event(
            state: &mut Self,
            source: &wl_data_source::WlDataSource,
            event: wl_data_source::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match event {
                wl_data_source::Event::Send { fd, .. } => {
                    let text = state.clipboard.clone().unwrap_or_default();
                    match write_all_deadline(fd, text.as_bytes(), std::time::Duration::from_secs(5))
                    {
                        Ok(()) => {
                            state.copied = state.copied.saturating_add(1);
                            state.write_status();
                        }
                        Err(err) => eprintln!("wawona-wayland-client: copy: {err}"),
                    }
                }
                wl_data_source::Event::Cancelled => {
                    if state.source.as_ref() == Some(source) {
                        state.source = None;
                    }
                    source.destroy();
                }
                _ => {}
            }
        }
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
            match event {
                xdg_toplevel::Event::Close => {
                    state.running = false;
                    state.write_status();
                }
                xdg_toplevel::Event::Configure { width, height, .. } if width > 0 && height > 0 => {
                    state.resize(width as u32, height as u32);
                }
                _ => {}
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
                if capabilities.contains(wl_seat::Capability::Pointer) {
                    seat.get_pointer(qh, ());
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
            qh: &QueueHandle<Self>,
        ) {
            if let wl_keyboard::Event::Key {
                key,
                serial,
                state: key_state,
                ..
            } = event
            {
                state.last_key = key;
                state.write_status();
                if key == 1 {
                    state.running = false;
                }
                let pressed = key_state == WEnum::Value(wl_keyboard::KeyState::Pressed);
                if key == KEY_C && pressed {
                    state.copy(serial, qh);
                }
            }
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
                wl_pointer::Event::Enter { .. }
                | wl_pointer::Event::Motion { .. }
                | wl_pointer::Event::Button { .. } => {
                    state.pointer_events = state.pointer_events.saturating_add(1);
                    state.write_status();
                }
                _ => {}
            }
        }
    }
}
