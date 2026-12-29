//! Filesystem Wayland socket and two child processes.
//! The in-process socket-pair test is a different gate.

use std::io::{Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_server::ListeningSocket;

use crate::core::state::{ClientState as ServerClient, CompositorState};
use crate::tests::harness::TestEnv;

struct Role {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Role {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
                }
                "wl_shm" => state.shm = Some(registry.bind(name, 1.min(version), qh, ())),
                "xdg_wm_base" => state.wm = Some(registry.bind(name, 1.min(version), qh, ())),
                _ => {}
            }
        }
    }
}

macro_rules! empty_dispatch {
    ($ty:ty) => {
        impl Dispatch<$ty, ()> for Role {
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

empty_dispatch!(wl_compositor::WlCompositor);
empty_dispatch!(wl_shm::WlShm);
empty_dispatch!(wl_shm_pool::WlShmPool);
empty_dispatch!(wl_buffer::WlBuffer);
empty_dispatch!(wl_surface::WlSurface);
empty_dispatch!(xdg_toplevel::XdgToplevel);

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Role {
    fn event(
        _: &mut Self,
        proxy: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            proxy.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for Role {
    fn event(
        state: &mut Self,
        proxy: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            proxy.ack_configure(serial);
            state.configured = true;
        }
    }
}

fn solid(px: [u8; 4]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(16);
    for _ in 0..4 {
        bytes.extend_from_slice(&px);
    }
    bytes
}

fn run_child(role: &str, sock: &str) {
    let stream = UnixStream::connect(sock).expect("connect");
    let conn = Connection::from_socket(stream).expect("conn");
    let mut queue = conn.new_event_queue::<Role>();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut app = Role {
        compositor: None,
        shm: None,
        wm: None,
        configured: false,
    };
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(6) {
        conn.flush().ok();
        if let Some(guard) = conn.prepare_read() {
            let _ = guard.read();
        }
        let _ = queue.dispatch_pending(&mut app);
        if app.compositor.is_some() && app.shm.is_some() && app.wm.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let comp = app.compositor.as_ref().expect("compositor").clone();
    let shm = app.shm.as_ref().expect("shm").clone();
    let wm = app.wm.as_ref().expect("wm").clone();
    let surface = comp.create_surface(&qh, ());
    let xdg = wm.get_xdg_surface(&surface, &qh, ());
    let _top = xdg.get_toplevel(&qh, ());
    surface.commit();
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(6) {
        conn.flush().ok();
        if let Some(guard) = conn.prepare_read() {
            let _ = guard.read();
        }
        let _ = queue.dispatch_pending(&mut app);
        if app.configured {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let px = if role == "b" {
        [1, 2, 9, 255]
    } else {
        [9, 1, 2, 255]
    };
    let bytes = solid(px);
    let mut file = tempfile::tempfile().expect("shm");
    file.write_all(&bytes).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    let pool = shm.create_pool(file.as_fd(), bytes.len() as i32, &qh, ());
    let buffer = pool.create_buffer(0, 2, 2, 8, wl_shm::Format::Xrgb8888, &qh, ());
    surface.attach(Some(&buffer), 0, 0);
    surface.damage(0, 0, 2, 2);
    surface.commit();
    conn.flush().ok();
    std::thread::sleep(Duration::from_millis(200));
    let px2 = if role == "b" {
        [7, 8, 9, 255]
    } else {
        [3, 4, 5, 255]
    };
    let bytes2 = solid(px2);
    let mut file2 = tempfile::tempfile().expect("shm2");
    file2.write_all(&bytes2).unwrap();
    file2.seek(SeekFrom::Start(0)).unwrap();
    let pool2 = shm.create_pool(file2.as_fd(), bytes2.len() as i32, &qh, ());
    let buffer2 = pool2.create_buffer(0, 2, 2, 8, wl_shm::Format::Xrgb8888, &qh, ());
    surface.attach(Some(&buffer2), 0, 0);
    surface.damage(0, 0, 2, 2);
    surface.commit();
    conn.flush().ok();
    let end = Instant::now() + Duration::from_secs(8);
    while Instant::now() < end {
        if let Some(guard) = conn.prepare_read() {
            let _ = guard.read();
        }
        let _ = queue.dispatch_pending(&mut app);
        conn.flush().ok();
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn first_pixel(state: &CompositorState, sid: u32) -> [u8; 4] {
    let row = state.get_surface(sid).expect("surface");
    let surface = row.read().unwrap();
    let client = surface.client_id.clone().expect("client");
    let buffer_id = surface.current.buffer_id.expect("buffer");
    drop(surface);
    let buf = state
        .buffers
        .get(&(client, buffer_id))
        .expect("buf")
        .read()
        .unwrap();
    let resource = buf.resource.clone().expect("resource");
    drop(buf);
    smithay::wayland::shm::with_buffer_contents(&resource, |ptr, _, _| {
        // SAFETY: the shm pool maps at least one XRGB pixel; the client wrote 16 bytes.
        let p = unsafe { std::slice::from_raw_parts(ptr as *const u8, 4) };
        [p[0], p[1], p[2], p[3]]
    })
    .expect("map")
}

fn sample(buf: &[u8], stride: u32, x: u32, y: u32) -> [u8; 4] {
    let i = (y * stride + x * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn boot(
    path: &std::path::Path,
) -> (
    wayland_server::Display<CompositorState>,
    CompositorState,
    ListeningSocket,
) {
    let env = TestEnv::new();
    let socket = ListeningSocket::bind(path).expect("bind");
    (env.display, env.state, socket)
}

#[test]
fn fs_role_client() {
    let Ok(role) = std::env::var("WAWONA_FS_ROLE") else {
        return;
    };
    let sock = std::env::var("WAWONA_FS_SOCK").expect("sock");
    run_child(&role, &sock);
}

#[test]
fn filesystem_two_processes_reach_output_contract() {
    if std::env::var_os("WAWONA_FS_ROLE").is_some() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("wawona-fs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let sock_path = dir.join("wayland-0");
    let (mut display, mut state, socket) = boot(std::path::Path::new("wayland-0"));
    let exe = std::env::current_exe().unwrap();
    let spawn = |role: &str| {
        let err = std::fs::File::create(dir.join(format!("{role}.err"))).unwrap();
        let out = std::fs::File::create(dir.join(format!("{role}.out"))).unwrap();
        Command::new(&exe)
            .env("WAWONA_FS_ROLE", role)
            .env("WAWONA_FS_SOCK", &sock_path)
            .args(["fs_role_client", "--nocapture"])
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err))
            .spawn()
            .expect("spawn")
    };
    let mut child_a = spawn("a");
    let mut child_b = spawn("b");
    eprintln!(
        "fs socket={} pid_a={} pid_b={}",
        sock_path.display(),
        child_a.id(),
        child_b.id()
    );
    assert!(
        sock_path.exists(),
        "socket missing at {}",
        sock_path.display()
    );
    let start = Instant::now();
    let mut accepted = 0u32;
    while start.elapsed() < Duration::from_secs(15) && state.buffers.len() < 2 {
        if let Ok(Some(stream)) = socket.accept() {
            accepted += 1;
            let data = ServerClient { id: Some(accepted) };
            let client = display
                .handle()
                .insert_client(stream, Arc::new(data.clone()))
                .expect("insert");
            state.clients.insert(client.id(), data);
        }
        display.dispatch_clients(&mut state).ok();
        display.flush_clients().ok();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        state.buffers.len() >= 2,
        "buffers={} accepted={} aerr={} berr={} aout={} bout={}",
        state.buffers.len(),
        accepted,
        std::fs::read_to_string(dir.join("a.err")).unwrap_or_default(),
        std::fs::read_to_string(dir.join("b.err")).unwrap_or_default(),
        std::fs::read_to_string(dir.join("a.out")).unwrap_or_default(),
        std::fs::read_to_string(dir.join("b.out")).unwrap_or_default(),
    );
    state.headless_host = true;
    let mut wins = Vec::new();
    for (sid, row) in state.surfaces.iter() {
        let _ = row;
        if let Some(win) = state.get_window_by_surface(*sid) {
            wins.push((*sid, win));
        }
    }
    assert!(wins.len() >= 2, "windows {}", wins.len());
    let (sid_a, win_a) = wins
        .iter()
        .find(|(sid, _)| first_pixel(&state, *sid) == [9, 1, 2, 255])
        .expect("role a pixels")
        .clone();
    let (sid_b, win_b) = wins
        .iter()
        .find(|(sid, _)| first_pixel(&state, *sid) == [1, 2, 9, 255])
        .expect("role b pixels")
        .clone();
    let id_a = win_a.read().unwrap().id;
    let id_b = win_b.read().unwrap().id;
    {
        let mut a = win_a.write().unwrap();
        a.x = 0;
        a.y = 0;
        a.minimized = false;
    }
    {
        let mut b = win_b.write().unwrap();
        b.x = 1;
        b.y = 1;
        b.minimized = false;
    }
    state.window_tree.stacking_order = vec![id_a, id_b];
    let frame = state.compose_offscreen(4, 4, 21);
    let copied = frame.pixels.len();
    assert!(copied >= 64);
    let handed = fb_contract::ComposedOutput {
        output_id: frame.output_id,
        frame_id: frame.frame_id,
        width: frame.width,
        height: frame.height,
        stride: frame.stride,
        format: fb_contract::PixelFormat::Bgra8,
        pixels: frame.pixels.clone(),
        native_id: 0,
        native_generation: 0,
    };
    let kept = handed.pixels.clone();
    let mut backend = fb_contract::TestOutput::new();
    let rejected = backend.submit_output(&handed);
    assert!(matches!(
        rejected,
        fb_contract::HandoffOutcome::Rejected { frame_id: 21 }
    ));
    assert_eq!(handed.pixels, kept);
    assert!(!backend.native_scanout);
    let simulated = backend.simulate_complete(21);
    assert!(matches!(
        simulated,
        fb_contract::HandoffOutcome::SimulatedComplete { .. }
    ));
    assert_ne!(
        std::mem::discriminant(&simulated),
        std::mem::discriminant(&fb_contract::HandoffOutcome::Rejected { frame_id: 0 })
    );
    eprintln!(
        "handoff frame={} bytes={} socket_clients={} surfaces={} {}",
        handed.frame_id, copied, accepted, sid_a, sid_b
    );
    // Overlap is B. Movement of A must change a pixel that was A's.
    assert_eq!(sample(&handed.pixels, handed.stride, 0, 0), [9, 1, 2, 255]);
    assert_eq!(sample(&handed.pixels, handed.stride, 1, 1), [1, 2, 9, 255]);
    {
        let w = state.get_window_by_surface(sid_a).unwrap();
        w.write().unwrap().x = 2;
    }
    let moved = state.compose_offscreen(4, 4, 22);
    assert_ne!(sample(&moved.pixels, moved.stride, 0, 0), [9, 1, 2, 255]);
    {
        let w = state.get_window_by_surface(sid_b).unwrap();
        w.write().unwrap().minimized = true;
    }
    let hidden = state.compose_offscreen(4, 4, 23);
    assert_ne!(sample(&hidden.pixels, hidden.stride, 1, 1), [1, 2, 9, 255]);
    {
        let w = state.get_window_by_surface(sid_a).unwrap();
        w.write().unwrap().x = 0;
    }
    let replaced_deadline = Instant::now() + Duration::from_secs(3);
    loop {
        display.dispatch_clients(&mut state).ok();
        display.flush_clients().ok();
        if first_pixel(&state, sid_a) == [3, 4, 5, 255] {
            break;
        }
        assert!(
            Instant::now() < replaced_deadline,
            "second buffer commit missing"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let replaced = state.compose_offscreen(4, 4, 25);
    assert_eq!(
        sample(&replaced.pixels, replaced.stride, 0, 0),
        [3, 4, 5, 255]
    );
    #[cfg(target_os = "macos")]
    {
        let pool = fb_backend_macos::PoolSession::new();
        let before_gpu = pool.bytes_copied();
        assert_eq!(pool.configure(4, 4), 0);
        let mut generation = 0u64;
        let native_id = pool.acquire(&mut generation);
        assert_ne!(native_id, 0);
        assert_ne!(generation, 0);
        assert_eq!(
            pool.metal_store(
                native_id,
                generation,
                &replaced.pixels,
                4,
                4,
                replaced.stride
            ),
            0
        );
        let gpu_copied = pool.bytes_copied() - before_gpu;
        assert_eq!(gpu_copied, replaced.pixels.len() as u64);
        assert_eq!(
            pool.pixel(native_id, 0, 0).expect("live native slot pixel"),
            [3, 4, 5, 255]
        );
        assert_eq!(pool.complete(native_id, generation.wrapping_sub(1)), -1);
        assert_eq!(
            pool.pixel(native_id, 0, 0).expect("live native slot pixel"),
            [3, 4, 5, 255]
        );
        let native_handed = fb_contract::ComposedOutput {
            output_id: replaced.output_id,
            frame_id: replaced.frame_id,
            width: replaced.width,
            height: replaced.height,
            stride: replaced.stride,
            format: fb_contract::PixelFormat::Bgra8,
            pixels: replaced.pixels.clone(),
            native_id: native_id as u64,
            native_generation: generation,
        };
        let rejected_native = backend.submit_output(&native_handed);
        assert!(matches!(
            rejected_native,
            fb_contract::HandoffOutcome::Rejected { frame_id: 25 }
        ));
        assert_eq!(native_handed.pixels, replaced.pixels);
        assert_eq!(
            pool.pixel(native_id, 0, 0).expect("live native slot pixel"),
            [3, 4, 5, 255]
        );
        assert_eq!(pool.complete(native_id, generation), 0);
        drop(pool);
        let shm_import_bytes = 16u64 * 2 * 4;
        eprintln!(
            "gpu frame=25 iosurface={} gen={} gpu_copied={} shm_import_estimate={} output_bytes={}",
            native_id,
            generation,
            gpu_copied,
            shm_import_bytes,
            replaced.pixels.len()
        );
    }
    let _ = child_b.kill();
    let _ = child_b.wait();
    for _ in 0..40 {
        display.dispatch_clients(&mut state).ok();
        display.flush_clients().ok();
    }
    let after_disconnect = state.compose_offscreen(4, 4, 24);
    assert_ne!(
        sample(&after_disconnect.pixels, after_disconnect.stride, 1, 1),
        [1, 2, 9, 255],
        "disconnected client B still composited"
    );
    let _ = child_a.kill();
    let _ = child_a.wait();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = PathBuf::from(&sock_path);
}
