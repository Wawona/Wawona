//! SHM client for wp_presentation. Not an EGL client.

use std::fs::File;
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use memmap2::MmapMut;
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::wp::presentation_time::client::{wp_presentation, wp_presentation_feedback};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const W: i32 = 8;
const H: i32 = 4;
const STRIDE: i32 = W * 4;

struct App {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    presentation: Option<wp_presentation::WpPresentation>,
    configured: bool,
    presented: u32,
    discarded: u32,
}

impl App {
    fn new() -> Self {
        Self {
            compositor: None,
            shm: None,
            wm: None,
            presentation: None,
            configured: false,
            presented: 0,
            discarded: 0,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind(name, version.min(1), qh, ()));
                }
                "xdg_wm_base" => {
                    state.wm = Some(registry.bind(name, version.min(1), qh, ()));
                }
                "wp_presentation" => {
                    state.presentation = Some(registry.bind(name, version.min(1), qh, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for App {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for App {
    fn event(_: &mut Self, _: &wl_shm::WlShm, _: wl_shm::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for App {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: wl_shm_pool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for App {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            println!("event=wl_buffer.release");
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for App {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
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

impl Dispatch<xdg_surface::XdgSurface, ()> for App {
    fn event(
        state: &mut Self,
        surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
            state.configured = true;
            println!("event=xdg_surface.configure serial={serial}");
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for App {
    fn event(
        _: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        _: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_presentation::WpPresentation, ()> for App {
    fn event(
        _: &mut Self,
        _: &wp_presentation::WpPresentation,
        event: wp_presentation::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_presentation::Event::ClockId { clk_id } = event {
            println!("event=wp_presentation.clock_id clk_id={clk_id}");
        }
    }
}

impl Dispatch<wp_presentation_feedback::WpPresentationFeedback, u64> for App {
    fn event(
        state: &mut Self,
        _: &wp_presentation_feedback::WpPresentationFeedback,
        event: wp_presentation_feedback::Event,
        content: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wp_presentation_feedback::Event::Presented { tv_sec_hi, tv_sec_lo, tv_nsec, refresh, seq_hi, seq_lo, flags } => {
                state.presented += 1;
                println!(
                    "event=presented content={content} tv={tv_sec_hi}:{tv_sec_lo}.{tv_nsec} refresh={refresh} seq={seq_hi}:{seq_lo} flags={flags:?}"
                );
            }
            wp_presentation_feedback::Event::Discarded => {
                state.discarded += 1;
                println!("event=discarded content={content}");
            }
            _ => {}
        }
    }
}

fn paint(map: &mut MmapMut, mark: u8) {
    for y in 0..H {
        for x in 0..W {
            let i = ((y * STRIDE) + x * 4) as usize;
            map[i] = mark;
            map[i + 1] = x as u8;
            map[i + 2] = y as u8;
            map[i + 3] = 0xff;
        }
    }
}

fn main() {
    let conn = Connection::connect_to_env().expect("connect");
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let mut app = App::new();
    let _registry = conn.display().get_registry(&qh, ());
    queue.roundtrip(&mut app).expect("globals");
    let compositor = app.compositor.take().expect("wl_compositor");
    let shm = app.shm.take().expect("wl_shm");
    let wm = app.wm.take().expect("xdg_wm_base");
    let presentation = app.presentation.take().expect("wp_presentation");
    println!("globals compositor shm xdg_wm_base wp_presentation");

    let surface = compositor.create_surface(&qh, ());
    let xdg = wm.get_xdg_surface(&surface, &qh, ());
    let _top = xdg.get_toplevel(&qh, ());
    surface.commit();
    let start = Instant::now();
    while !app.configured && start.elapsed() < Duration::from_secs(2) {
        queue.blocking_dispatch(&mut app).expect("configure");
    }
    if !app.configured {
        println!("summary presented=0 discarded=0 configured=false");
        std::process::exit(2);
    }

    let mut file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open("/tmp/shm-present-buffer")
        .expect("file");
    let bytes = (STRIDE * H) as u64;
    file.set_len(bytes * 2).expect("len");
    let mut map = unsafe { MmapMut::map_mut(&file).expect("mmap") };
    paint(&mut map, 0x11);
    let pool = shm.create_pool(file.as_fd(), (bytes * 2) as i32, &qh, ());
    let buffer = pool.create_buffer(
        0,
        W,
        H,
        STRIDE,
        wl_shm::Format::Argb8888,
        &qh,
        (),
    );
    let _feedback = presentation.feedback(&surface, &qh, 1);
    surface.attach(Some(&buffer), 0, 0);
    surface.damage(0, 0, W, H);
    surface.commit();
    println!("commit content=1");

    paint(&mut map, 0x22);
    let buffer2 = pool.create_buffer(
        bytes as i32,
        W,
        H,
        STRIDE,
        wl_shm::Format::Argb8888,
        &qh,
        (),
    );
    let _feedback2 = presentation.feedback(&surface, &qh, 2);
    surface.attach(Some(&buffer2), 0, 0);
    surface.damage(0, 0, W, H);
    surface.commit();
    println!("commit content=2");

    let start = Instant::now();
    while app.discarded + app.presented < 1 && start.elapsed() < Duration::from_secs(3) {
        queue.blocking_dispatch(&mut app).expect("feedback");
    }
    surface.destroy();
    for _ in 0..8 {
        queue.roundtrip(&mut app).expect("destroy");
        if app.discarded + app.presented >= 1 {
            break;
        }
    }
    println!(
        "summary presented={} discarded={} configured=true",
        app.presented, app.discarded
    );
    if app.discarded + app.presented == 0 {
        std::process::exit(1);
    }
}
