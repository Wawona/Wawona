//! Real xdg-shell / wl_shm client used only for hosted integration proof.
//! Two actual commits, never direct writes to the bridge pool.

#[cfg(target_os = "linux")]
mod probe {
    use anyhow::{Context, Result};
    use std::fs::File;
    use std::io::{Seek, SeekFrom, Write};
    use std::os::fd::AsFd;
    use std::time::Duration;
    use wayland_client::{
        protocol::{
            wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
            wl_shm_pool, wl_surface, wl_touch,
        },
        Connection, Dispatch, QueueHandle,
    };
    use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

    const W: i32 = 96;
    const H: i32 = 64;

    #[derive(Debug,Clone,Copy,PartialEq)]
    enum TouchReceipt { Down(i32,f64,f64), Up(i32), Motion(i32,f64,f64), Frame, Cancel }

    #[derive(Default)]
    struct State {
        compositor: Option<wl_compositor::WlCompositor>,
        shm: Option<wl_shm::WlShm>,
        shell: Option<xdg_wm_base::XdgWmBase>,
        configured: bool,
        releases: u32,
        pointer: Option<wl_pointer::WlPointer>,
        pointer_presses: u32,
        pointer_releases: u32,
        axes: Vec<(String, f64)>,
        keyboard: Option<wl_keyboard::WlKeyboard>,
        key_a_press: u32,
        key_a_release: u32,
        key_b_press: u32,
        key_b_release: u32,
        keyboard_enters: u32,
        keyboard_leaves: u32,
        touch: Option<wl_touch::WlTouch>,
        touch_events: Vec<TouchReceipt>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for State {
        fn event(
            s: &mut Self,
            registry: &wl_registry::WlRegistry,
            e: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = e
            {
                match interface.as_str() {
                    "wl_compositor" => {
                        s.compositor = Some(registry.bind(name, version.min(4), qh, ()))
                    }
                    "wl_shm" => s.shm = Some(registry.bind(name, 1, qh, ())),
                    "wl_seat" if std::env::var("WWN_WEB_POINTER_TEST").is_ok_and(|s| s == "1") => {
                        let _: wl_seat::WlSeat = registry.bind(name, version.min(5), qh, ());
                    }
                    "xdg_wm_base" => s.shell = Some(registry.bind(name, 1, qh, ())),
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
        fn event(
            _: &mut Self,
            shell: &xdg_wm_base::XdgWmBase,
            e: xdg_wm_base::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_wm_base::Event::Ping { serial } = e {
                shell.pong(serial);
            }
        }
    }

    impl Dispatch<xdg_surface::XdgSurface, ()> for State {
        fn event(
            s: &mut Self,
            xdg: &xdg_surface::XdgSurface,
            e: xdg_surface::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_surface::Event::Configure { serial } = e {
                xdg.ack_configure(serial);
                s.configured = true;
            }
        }
    }

    impl Dispatch<wl_buffer::WlBuffer, ()> for State {
        fn event(
            s: &mut Self,
            _: &wl_buffer::WlBuffer,
            e: wl_buffer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_buffer::Event::Release = e {
                s.releases += 1;
            }
        }
    }

    impl Dispatch<wl_seat::WlSeat, ()> for State {
        fn event(
            s: &mut Self,
            seat: &wl_seat::WlSeat,
            e: wl_seat::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_seat::Event::Capabilities {
                capabilities: wayland_client::WEnum::Value(c),
            } = e
            {
                if c.contains(wl_seat::Capability::Pointer) && s.pointer.is_none() {
                    s.pointer = Some(seat.get_pointer(qh, ()));
                }
                if std::env::var("WWN_WEB_KEYBOARD_TEST").is_ok_and(|s| s == "1")
                    && c.contains(wl_seat::Capability::Keyboard)
                    && s.keyboard.is_none()
                {
                    s.keyboard = Some(seat.get_keyboard(qh, ()));
                }
                if std::env::var("WWN_WEB_TOUCH_TEST").is_ok_and(|s|s=="1") && c.contains(wl_seat::Capability::Touch) && s.touch.is_none() {
                    s.touch=Some(seat.get_touch(qh,()));
                }
            }
        }
    }

    impl Dispatch<wl_pointer::WlPointer, ()> for State {
        fn event(
            s: &mut Self,
            _: &wl_pointer::WlPointer,
            e: wl_pointer::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_pointer::Event::Axis {
                axis: wayland_client::WEnum::Value(axis),
                value,
                ..
            } = e
            {
                match axis {
                    wl_pointer::Axis::HorizontalScroll => {
                        s.axes.push(("horizontal".into(), value));
                        eprintln!("[wl-shm-client] actual axis receipt horizontal={value}");
                    }
                    wl_pointer::Axis::VerticalScroll => {
                        s.axes.push(("vertical".into(), value));
                        eprintln!("[wl-shm-client] actual axis receipt vertical={value}");
                    }
                    _ => {}
                }
            } else if let wl_pointer::Event::Button {
                button: 0x110,
                state: wayland_client::WEnum::Value(state),
                ..
            } = e
            {
                match state {
                    wl_pointer::ButtonState::Pressed => {s.pointer_presses += 1;if std::env::var("WWN_WEB_TOUCH_TEST").is_ok_and(|v|v=="1"){eprintln!("[wl-shm-client] actual wl_pointer press count={}",s.pointer_presses);}},
                    wl_pointer::ButtonState::Released => {s.pointer_releases += 1;if std::env::var("WWN_WEB_TOUCH_TEST").is_ok_and(|v|v=="1"){eprintln!("[wl-shm-client] actual wl_pointer release count={}",s.pointer_releases);}},
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
        fn event(
            s: &mut Self,
            _: &wl_keyboard::WlKeyboard,
            e: wl_keyboard::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            match e {
                wl_keyboard::Event::Enter { .. } => s.keyboard_enters += 1,
                wl_keyboard::Event::Leave { .. } => s.keyboard_leaves += 1,
                wl_keyboard::Event::Key {
                    key,
                    state: wayland_client::WEnum::Value(state),
                    ..
                } => match (key, state) {
                    (30, wl_keyboard::KeyState::Pressed) => s.key_a_press += 1,
                    (30, wl_keyboard::KeyState::Released) => s.key_a_release += 1,
                    (48, wl_keyboard::KeyState::Pressed) => {
                        s.key_b_press += 1;
                        eprintln!("[wl-shm-client] actual held-key down received");
                    }
                    (48, wl_keyboard::KeyState::Released) => s.key_b_release += 1,
                    _ => {}
                },
                _ => {}
            }
        }
    }

    impl Dispatch<wl_touch::WlTouch, ()> for State {
        fn event(s:&mut Self,_:&wl_touch::WlTouch,e:wl_touch::Event,_:&(),_:&Connection,_:&QueueHandle<Self>) {
            let receipt=match e {
                wl_touch::Event::Down {id,x,y,..} => {eprintln!("[wl-shm-client] actual wl_touch down id={id} x={x} y={y}");TouchReceipt::Down(id,x,y)},
                wl_touch::Event::Up {id,..} => {eprintln!("[wl-shm-client] actual wl_touch up id={id}");TouchReceipt::Up(id)},
                wl_touch::Event::Motion {id,x,y,..} => {eprintln!("[wl-shm-client] actual wl_touch motion id={id} x={x} y={y}");TouchReceipt::Motion(id,x,y)},
                wl_touch::Event::Frame => {eprintln!("[wl-shm-client] actual wl_touch frame");TouchReceipt::Frame},
                wl_touch::Event::Cancel => {eprintln!("[wl-shm-client] actual wl_touch cancel");TouchReceipt::Cancel},
                _ => return,
            };
            s.touch_events.push(receipt);
        }
    }

    wayland_client::delegate_noop!(State: ignore wl_compositor::WlCompositor);
    wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
    wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
    wayland_client::delegate_noop!(State: ignore wl_surface::WlSurface);
    wayland_client::delegate_noop!(State: ignore xdg_toplevel::XdgToplevel);

    // Actual Wayland buffer memory is BGRA (little-endian XRGB8888). The
    // browser separately checks quadrants, orientation, and channel order.
    fn paint(file: &mut File, second: bool) -> Result<()> {
        let mut pixels = vec![0; (W * H * 4) as usize];
        for y in 0..H {
            for x in 0..W {
                let bgra = if second {
                    match (x < W / 2, y < H / 2) {
                        (true, true) => [0, 0, 255, 0],       // red
                        (false, true) => [0, 255, 0, 0],      // green
                        (true, false) => [255, 0, 0, 0],      // blue
                        (false, false) => [255, 255, 255, 0], // white
                    }
                } else {
                    [0, 255, 255, 0]
                }; // yellow first frame
                let i = ((y * W + x) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&bgra);
            }
        }
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&pixels)?;
        Ok(())
    }

    pub fn run() -> Result<()> {
        let conn = Connection::connect_to_env()?;
        let mut q = conn.new_event_queue::<State>();
        let qh = q.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut s = State::default();
        q.roundtrip(&mut s)?;
        let compositor = s.compositor.as_ref().context("wl_compositor missing")?;
        let shell = s.shell.as_ref().context("xdg_wm_base missing")?;
        let surface = compositor.create_surface(&qh, ());
        let xdg = shell.get_xdg_surface(&surface, &qh, ());
        let top = xdg.get_toplevel(&qh, ());
        top.set_title("Wawona real Wayland SHM probe".into());
        top.set_app_id("io.wawona.web-shm-proof".into());
        surface.commit();
        for _ in 0..30 {
            q.roundtrip(&mut s)?;
            if s.configured {
                break;
            }
        }
        anyhow::ensure!(s.configured, "xdg_surface never configured");
        let mut file = tempfile::tempfile()?;
        file.set_len((W * H * 4) as u64)?;
        let pool =
            s.shm
                .as_ref()
                .context("wl_shm missing")?
                .create_pool(file.as_fd(), W * H * 4, &qh, ());
        let buffer = pool.create_buffer(0, W, H, W * 4, wl_shm::Format::Xrgb8888, &qh, ());
        play_commit(&mut file, false, &surface, &buffer)?;
        conn.flush()?;
        eprintln!("[wl-shm-client] actual yellow commit");
        // Reuse exactly the same Wayland client buffer only after real
        // wl_buffer.release from WawonaCore.
        for _ in 0..120 {
            q.roundtrip(&mut s)?;
            if s.releases > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        anyhow::ensure!(s.releases > 0, "client buffer was not released");
        // Give the authenticated viewer time to observe the yellow frame.
        std::thread::sleep(Duration::from_millis(1200));
        play_commit(&mut file, true, &surface, &buffer)?;
        conn.flush()?;
        eprintln!("[wl-shm-client] actual quadrant commit after release");
        if std::env::var("WWN_WEB_POINTER_TEST").is_ok_and(|s| s == "1") {
            // The third client commit happens only after the real Wayland
            // pointer receives both button transitions and releases the previous buffer.
            loop {
                q.blocking_dispatch(&mut s)?;
                if s.pointer_presses > 0 && s.pointer_releases > 0 && s.releases >= 2 {
                    break;
                }
            }
            let pixels = [255, 0, 255, 0].repeat((W * H) as usize);
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&pixels)?;
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(0, 0, W, H);
            surface.commit();
            conn.flush()?;
            eprintln!("[wl-shm-client] actual wl_pointer press/release triggered magenta commit");
            if std::env::var("WWN_WEB_TOUCH_TEST").is_ok_and(|v|v=="1") {
                anyhow::ensure!(s.touch.is_some(),"actual wl_touch capability absent");
                let path=std::env::var("WWN_BROWSER_TOUCH_EXPECTED").context("touch expectation path")?;
                let mut expected=None;
                let mut matched=false;
                for _ in 0..1500 {
                    q.roundtrip(&mut s)?;
                    if expected.is_none()&&std::path::Path::new(&path).exists(){
                        let text=std::fs::read_to_string(&path)?;
                        let (x,y)=text.trim().split_once(' ').context("invalid touch expectation")?;
                        let x:u32=x.parse()?;let y:u32=y.parse()?;
                        anyhow::ensure!(x<W as u32&&y<H as u32,"touch coordinate outside actual surface");
                        expected=Some(vec![TouchReceipt::Down(0,f64::from(x),f64::from(y)),TouchReceipt::Frame,TouchReceipt::Up(0),TouchReceipt::Frame]);
                    }
                    if let Some(ref seq)=expected {
                        anyhow::ensure!(s.touch_events.len()<=seq.len()&&s.touch_events.as_slice()==&seq[..s.touch_events.len()],"actual wl_touch tap callbacks differ from independent native browser expectation");
                        anyhow::ensure!(s.pointer_presses==1&&s.pointer_releases==1,"native touch leaked mouse emulation");
                        if s.touch_events==*seq&&s.releases>=3 {matched=true;break;}
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                anyhow::ensure!(matched,"actual native touch down/up/frame not observed");
                file.seek(SeekFrom::Start(0))?;
                file.write_all(&[0,128,255,0].repeat((W*H) as usize))?;
                surface.attach(Some(&buffer),0,0);surface.damage_buffer(0,0,W,H);surface.commit();conn.flush()?;
                eprintln!("[wl-shm-client] exact actual wl_touch down/frame/up/frame triggered orange commit without mouse emulation");
                let motion_test=std::env::var("WWN_WEB_TOUCH_MOTION_TEST").is_ok_and(|v|v=="1");
                if motion_test {
                    let path=std::env::var("WWN_BROWSER_TOUCH_MOTION_EXPECTED").context("motion expectation path")?;
                    let prefix=expected.take().unwrap();
                    let mut motion_expected=None;
                    let mut matched=false;
                    for _ in 0..1500 {
                        q.roundtrip(&mut s)?;
                        anyhow::ensure!(s.pointer_presses==1&&s.pointer_releases==1,"native motion leaked pointer emulation");
                        if motion_expected.is_none()&&std::path::Path::new(&path).exists() {
                            let text=std::fs::read_to_string(&path)?;
                            let points:Vec<(u32,u32)>=text.lines().map(|line| {
                                let (x,y)=line.split_once(' ').context("invalid motion point")?;
                                let x:u32=x.parse()?;let y:u32=y.parse()?;
                                anyhow::ensure!(x<W as u32&&y<H as u32,"motion point outside client surface");
                                Ok((x,y))
                            }).collect::<anyhow::Result<_>>()?;
                            anyhow::ensure!(points.len()==2&&points[0]!=points[1],"independent native motion requires distinct in-fit coordinates");
                            let mut seq=prefix.clone();
                            seq.extend([TouchReceipt::Down(0,f64::from(points[0].0),f64::from(points[0].1)),TouchReceipt::Frame,
                                TouchReceipt::Motion(0,f64::from(points[1].0),f64::from(points[1].1)),TouchReceipt::Frame,TouchReceipt::Up(0),TouchReceipt::Frame]);
                            motion_expected=Some(seq);
                        }
                        if let Some(ref seq)=motion_expected {
                            anyhow::ensure!(s.touch_events.len()<=seq.len()&&s.touch_events.as_slice()==&seq[..s.touch_events.len()],"actual wl_touch held motion/frame callbacks differ from independently observed browser events");
                            if s.touch_events==*seq&&s.releases>=4 {matched=true;break;}
                        } else {
                            anyhow::ensure!(s.touch_events.starts_with(&prefix)&&s.touch_events.len()<=prefix.len()+6,"unbounded or invalid native motion callback sequence");
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    anyhow::ensure!(matched,"actual held touch motion/up/frame sequence not observed");
                    expected=motion_expected;
                    file.seek(SeekFrom::Start(0))?;
                    file.write_all(&[0,255,0,0].repeat((W*H) as usize))?;
                    surface.attach(Some(&buffer),0,0);surface.damage_buffer(0,0,W,H);surface.commit();conn.flush()?;
                    eprintln!("[wl-shm-client] exact actual wl_touch held motion/frame and up triggered green commit");
                }
                if std::env::var("WWN_WEB_TOUCH_CANCEL_TEST").is_ok_and(|v|v=="1") {
                    let mut seq=expected.take().unwrap();
                    let (x,y)=match seq[0]{TouchReceipt::Down(_,x,y)=>(x,y),_=>unreachable!()};
                    seq.extend([TouchReceipt::Down(0,x,y),TouchReceipt::Frame,TouchReceipt::Cancel]);
                    let mut cancelled=false;
                    for _ in 0..1500 {
                        q.roundtrip(&mut s)?;
                        anyhow::ensure!(s.touch_events.len()<=seq.len()&&s.touch_events.as_slice()==&seq[..s.touch_events.len()],"actual held touch cancellation sequence differs");
                        anyhow::ensure!(s.pointer_presses==1&&s.pointer_releases==1,"touch cancel leaked mouse emulation");
                        if s.touch_events==seq&&s.releases>=if motion_test {5} else {4} {cancelled=true;break;}
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    anyhow::ensure!(cancelled,"actual held contact cancel not observed");
                    file.seek(SeekFrom::Start(0))?;
                    file.write_all(&[255,128,0,0].repeat((W*H) as usize))?;
                    surface.attach(Some(&buffer),0,0);surface.damage_buffer(0,0,W,H);surface.commit();conn.flush()?;
                    eprintln!("[wl-shm-client] actual held wl_touch cancel triggered blue commit");
                }
            }
            if std::env::var("WWN_WEB_SCROLL_TEST").is_ok_and(|s| s == "1") {
                // Fixture-only expectation is an exact ordered sequence
                // derived independently from actual native browser WheelEvents.
                // It cannot manufacture a single compositor event: only the
                // actual wl_pointer callback handler fills s.axes.
                let path = std::env::var("WWN_BROWSER_AXIS_EXPECTED")
                    .context("browser axis expectation path")?;
                let mut expected: Option<Vec<(String, f64)>> = None;
                let mut matched = false;
                for _ in 0..1500 {
                    q.roundtrip(&mut s)?;
                    if expected.is_none() && std::path::Path::new(&path).exists() {
                        let text = std::fs::read_to_string(&path)?;
                        let mut sequence = Vec::new();
                        for line in text.lines() {
                            let (axis, value) =
                                line.split_once(' ').context("invalid axis expectation")?;
                            let delta: i16 = value.parse()?;
                            anyhow::ensure!(
                                (axis == "horizontal" || axis == "vertical")
                                    && delta > 0
                                    && delta <= 256,
                                "invalid test axis expectation"
                            );
                            sequence.push((axis.to_string(), f64::from(delta)));
                        }
                        anyhow::ensure!(
                            sequence.len() >= 2
                                && sequence.len() <= 32
                                && sequence.iter().any(|(a, _)| a == "horizontal")
                                && sequence.iter().any(|(a, _)| a == "vertical"),
                            "two-axis expectation required"
                        );
                        expected = Some(sequence);
                    }
                    if let Some(ref sequence) = expected {
                        anyhow::ensure!(s.axes.len()<=sequence.len() && s.axes.as_slice()==&sequence[..s.axes.len()],
                            "actual wl_pointer axes differ from independently recorded browser expectation");
                        if s.axes == *sequence && s.releases >= 3 {
                            matched = true;
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                anyhow::ensure!(matched,"exact ordered browser axis expectation not matched by actual Wayland client callbacks");
                let pixels = [255, 255, 0, 0].repeat((W * H) as usize);
                file.seek(SeekFrom::Start(0))?;
                file.write_all(&pixels)?;
                surface.attach(Some(&buffer), 0, 0);
                surface.damage_buffer(0, 0, W, H);
                surface.commit();
                conn.flush()?;
                eprintln!("[wl-shm-client] exact ordered browser axis expectation matched actual wl_pointer callbacks; cyan commit");
                if std::env::var("WWN_WEB_KEYBOARD_TEST").is_ok_and(|s| s == "1") {
                    loop {
                        q.blocking_dispatch(&mut s)?;
                        if s.keyboard_enters > 0
                            && s.key_a_press == 1
                            && s.key_a_release == 1
                            && s.releases >= 4
                        {
                            break;
                        }
                        anyhow::ensure!(
                            s.key_a_press <= 1 && s.key_a_release <= 1,
                            "unexpected keyboard transition"
                        );
                    }
                    file.seek(SeekFrom::Start(0))?;
                    file.write_all(&[0, 191, 255, 0].repeat((W * H) as usize))?;
                    surface.attach(Some(&buffer), 0, 0);
                    surface.damage_buffer(0, 0, W, H);
                    surface.commit();
                    conn.flush()?;
                    eprintln!("[wl-shm-client] actual focused wl_keyboard press/release triggered amber commit");
                    let previous_leaves = s.keyboard_leaves;
                    loop {
                        q.blocking_dispatch(&mut s)?;
                        if s.key_b_press == 1
                            && s.key_b_release == 1
                            && s.keyboard_leaves > previous_leaves
                            && s.releases >= 5
                        {
                            break;
                        }
                    }
                    file.seek(SeekFrom::Start(0))?;
                    file.write_all(&[128, 0, 128, 0].repeat((W * H) as usize))?;
                    surface.attach(Some(&buffer), 0, 0);
                    surface.damage_buffer(0, 0, W, H);
                    surface.commit();
                    conn.flush()?;
                    eprintln!("[wl-shm-client] actual held key release and keyboard leave triggered purple commit");
                }
            }
        }
        // Keep the real client surface alive until the harness terminates us.
        loop {
            q.blocking_dispatch(&mut s)?;
        }
    }

    fn play_commit(
        file: &mut File,
        second: bool,
        surface: &wl_surface::WlSurface,
        buffer: &wl_buffer::WlBuffer,
    ) -> Result<()> {
        paint(file, second)?;
        surface.attach(Some(buffer), 0, 0);
        surface.damage_buffer(0, 0, W, H);
        surface.commit();
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    probe::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    std::process::exit(2);
}
