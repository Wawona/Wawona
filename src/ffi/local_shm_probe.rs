//! Shared real SHM witness, derived from Wawona Web proof source
//! 5fe857a485266467a2cc8cb5a93851547e5e6bee, not a synthetic host frame.
//! Caller provides an already-admitted Wayland socket and cancellation.
use anyhow::{Context, Result};
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use wayland_client::{
    protocol::{
        wl_buffer, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
        wl_surface, wl_touch,
    },
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const W: i32 = 96;
const H: i32 = 64;

#[derive(Default)]
struct State {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    shell: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
    releases: u32,
    touch_mode: bool,
    seat: Option<wl_seat::WlSeat>,
    touch: Option<wl_touch::WlTouch>,
    pointer: Option<wl_pointer::WlPointer>,
    target: Option<wl_surface::WlSurface>,
    contact: Option<i32>,
    down: Option<(f64, f64)>,
    last: Option<(f64, f64)>,
    pending: u8,
    down_framed: bool,
    motion_framed: bool,
    complete: bool,
    invalid: bool,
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
                "wl_compositor" => s.compositor = Some(registry.bind(name, version.min(4), qh, ())),
                "wl_shm" => s.shm = Some(registry.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.shell = Some(registry.bind(name, 1, qh, ())),
                "wl_seat" if s.touch_mode => {
                    s.seat = Some(registry.bind(name, version.min(7), qh, ()))
                }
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
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: wayland_client::WEnum::Value(c),
        } = event
        {
            if s.touch_mode && c.contains(wl_seat::Capability::Touch) && s.touch.is_none() {
                s.touch = Some(seat.get_touch(qh, ()));
            }
            if s.touch_mode && c.contains(wl_seat::Capability::Pointer) && s.pointer.is_none() {
                s.pointer = Some(seat.get_pointer(qh, ()));
            }
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button { .. } = event {
            // This fixture deliberately tests wl_touch, not a mirrored button.
            s.invalid = true;
        }
    }
}
fn in_bounds(x: f64, y: f64) -> bool {
    x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0 && x < W as f64 && y < H as f64
}
impl Dispatch<wl_touch::WlTouch, ()> for State {
    fn event(
        s: &mut Self,
        _: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down {
                surface, id, x, y, ..
            } => {
                if s.contact.is_some()
                    || s.complete
                    || s.pending != 0
                    || s.target.as_ref() != Some(&surface)
                    || !in_bounds(x, y)
                    || !(W as f64 * 0.15..=W as f64 * 0.4).contains(&x)
                    || !(H as f64 * 0.15..=H as f64 * 0.4).contains(&y)
                {
                    s.invalid = true;
                    return;
                }
                s.contact = Some(id);
                s.down = Some((x, y));
                s.last = Some((x, y));
                s.pending = 1;
            }
            wl_touch::Event::Motion { id, x, y, .. } => {
                if s.contact != Some(id) || !s.down_framed || !in_bounds(x, y) || s.complete {
                    s.invalid = true;
                    return;
                }
                s.last = Some((x, y));
                s.pending = 2;
            }
            wl_touch::Event::Up { id, .. } => {
                let moved = s.down.zip(s.last).is_some_and(|((x0, y0), (x1, y1))| {
                    x1 - x0 > W as f64 * 0.25 && y1 - y0 > H as f64 * 0.25
                });
                if s.contact != Some(id) || !s.motion_framed || !moved || s.pending != 0 {
                    s.invalid = true;
                    return;
                }
                s.contact = None;
                s.pending = 3;
            }
            wl_touch::Event::Frame => {
                match s.pending {
                    1 => s.down_framed = true,
                    2 => s.motion_framed = true,
                    3 => s.complete = true,
                    _ => {}
                }
                s.pending = 0;
            }
            wl_touch::Event::Cancel => s.invalid = true,
            _ => {}
        }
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

/// Same genuine xdg-shell/wl_shm witness used by Web, from an admitted
/// connected UnixStream rather than a browser transport. Keep it a
/// proof-only client, never part of normal remote session behavior.
pub fn run(socket: UnixStream, stop: Arc<AtomicBool>, progress: Arc<AtomicU32>) -> Result<()> {
    let conn = Connection::from_socket(socket)?;
    let mut q = conn.new_event_queue::<State>();
    let qh = q.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut s = State {
        touch_mode: cfg!(feature = "android-local-shm-input-proof"),
        ..State::default()
    };
    q.roundtrip(&mut s)?;
    if s.touch_mode {
        for _ in 0..20 {
            q.roundtrip(&mut s)?;
            if s.touch.is_some() && s.pointer.is_some() {
                break;
            }
        }
        anyhow::ensure!(
            s.touch.is_some() && s.pointer.is_some(),
            "actual wl_touch/pointer capability missing"
        );
    }
    let compositor = s.compositor.as_ref().context("wl_compositor missing")?;
    let shell = s.shell.as_ref().context("xdg_wm_base missing")?;
    let surface = compositor.create_surface(&qh, ());
    s.target = Some(surface.clone());
    let xdg = shell.get_xdg_surface(&surface, &qh, ());
    let top = xdg.get_toplevel(&qh, ());
    top.set_title("Wawona real Wayland SHM probe".into());
    top.set_app_id("io.wawona.native-shm-proof".into());
    surface.commit();
    for _ in 0..60 {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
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
    progress.fetch_or(1, Ordering::Release);
    for _ in 0..300 {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        q.roundtrip(&mut s)?;
        if s.releases > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    anyhow::ensure!(s.releases > 0, "client buffer was not released");
    progress.fetch_or(2, Ordering::Release);
    // A finite visible interval for independent product screenshot proof.
    // Do not reuse the client's SHM allocation before actual release.
    for _ in 0..400 {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    play_commit(&mut file, true, &surface, &buffer)?;
    conn.flush()?;
    progress.fetch_or(4, Ordering::Release);
    for _ in 0..300 {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        q.roundtrip(&mut s)?;
        if s.releases >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    anyhow::ensure!(s.releases >= 2, "second client buffer was not released");
    progress.fetch_or(8, Ordering::Release);
    if s.touch_mode {
        // No host-synthesized frame. The third commit depends on actual
        // wl_touch down, motion, up and frame callbacks, no button mirror.
        for _ in 0..3000 {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            q.roundtrip(&mut s)?;
            anyhow::ensure!(
                !s.invalid,
                "real touch sequence or pointer isolation failed"
            );
            if s.complete {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        anyhow::ensure!(
            s.complete && !s.invalid,
            "no actual complete framed touch sequence"
        );
        progress.fetch_or(16, Ordering::Release);
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&[255, 0, 255, 0].repeat((W * H) as usize))?;
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, W, H);
        surface.commit();
        conn.flush()?;
        progress.fetch_or(32, Ordering::Release);
        for _ in 0..300 {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            q.roundtrip(&mut s)?;
            anyhow::ensure!(
                !s.invalid,
                "touch/pointer isolation failed after third commit"
            );
            if s.releases >= 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        anyhow::ensure!(s.releases == 3, "third actual client buffer not released");
        progress.fetch_or(64, Ordering::Release);
    }
    // Keep the genuine client surface alive without another commit.
    while !stop.load(Ordering::Acquire) {
        q.roundtrip(&mut s)?;
        anyhow::ensure!(
            !s.invalid,
            "touch/pointer isolation failed after third release"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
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
