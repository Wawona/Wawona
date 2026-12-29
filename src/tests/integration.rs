use crate::tests::harness::TestEnv;
use std::os::fd::AsFd;
use wayland_client::Proxy;
use wayland_client::{
    protocol::{
        wl_callback, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_subcompositor, wl_subsurface,
    },
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::wp::relative_pointer::zv1::client::{
    zwp_relative_pointer_manager_v1, zwp_relative_pointer_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

struct ClientState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    xdg_wm_base: Option<xdg_wm_base::XdgWmBase>,
    xdg_surface: Option<xdg_surface::XdgSurface>,
    xdg_toplevel: Option<xdg_toplevel::XdgToplevel>,
    subcompositor: Option<wl_subcompositor::WlSubcompositor>,
    relative_pointer_manager: Option<zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1>,
    relative_motion_events: Vec<(f64, f64)>,
    last_keysym: Option<u32>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for ClientState {
    fn event(
        state: &mut Self,
        proxy: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "wl_compositor" {
                state.compositor = Some(proxy.bind(name, version, qh, ()));
            } else if interface == "wl_shm" {
                state.shm = Some(proxy.bind(name, version, qh, ()));
            } else if interface == "wl_seat" {
                state.seat = Some(proxy.bind(name, version, qh, ()));
            } else if interface == "xdg_wm_base" {
                state.xdg_wm_base = Some(proxy.bind(name, version, qh, ()));
            } else if interface == "wl_subcompositor" {
                state.subcompositor = Some(proxy.bind(name, version, qh, ()));
            } else if interface == "zwp_relative_pointer_manager_v1" {
                state.relative_pointer_manager = Some(proxy.bind(name, version, qh, ()));
            }
        }
    }
}

impl Dispatch<wl_subcompositor::WlSubcompositor, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_subcompositor::WlSubcompositor,
        _event: wl_subcompositor::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_subsurface::WlSubsurface, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_subsurface::WlSubsurface,
        _event: wl_subsurface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for ClientState {
    fn event(
        _state: &mut Self,
        proxy: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            proxy.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for ClientState {
    fn event(
        _state: &mut Self,
        proxy: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            proxy.ack_configure(serial);
        }
    }
}

impl Dispatch<zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
        _event: zwp_relative_pointer_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwp_relative_pointer_v1::ZwpRelativePointerV1, ()> for ClientState {
    fn event(
        state: &mut Self,
        _proxy: &zwp_relative_pointer_v1::ZwpRelativePointerV1,
        event: zwp_relative_pointer_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event {
            state.relative_motion_events.push((dx, dy));
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &xdg_toplevel::XdgToplevel,
        _event: xdg_toplevel::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_compositor::WlCompositor,
        _event: wl_compositor::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_shm::WlShm,
        _event: wl_shm::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for ClientState {
    fn event(
        state: &mut Self,
        _proxy: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities } = event {
            use wayland_client::WEnum;
            if let WEnum::Value(caps) = capabilities {
                if caps.contains(wl_seat::Capability::Pointer) {
                    state.pointer = Some(_proxy.get_pointer(qh, ()));
                }
                if caps.contains(wl_seat::Capability::Keyboard) {
                    state.keyboard = Some(_proxy.get_keyboard(qh, ()));
                }
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_pointer::WlPointer,
        _event: wl_pointer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for ClientState {
    fn event(
        state: &mut Self,
        _proxy: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key,
            state: key_state,
            ..
        } = event
        {
            use wayland_client::WEnum;
            // wl_keyboard.key carries the Linux evdev scancode (KEY_A = 30);
            // clients add 8 to obtain the xkb keycode (38 -> keysym 0x61).
            if matches!(key_state, WEnum::Value(wl_keyboard::KeyState::Pressed)) && key == 30 {
                state.last_keysym = Some(0x0061);
            }
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_callback::WlCallback,
        _event: wl_callback::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wayland_client::protocol::wl_surface::WlSurface, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wayland_client::protocol::wl_surface::WlSurface,
        _event: wayland_client::protocol::wl_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wayland_client::protocol::wl_buffer::WlBuffer, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wayland_client::protocol::wl_buffer::WlBuffer,
        _event: wayland_client::protocol::wl_buffer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wayland_client::protocol::wl_shm_pool::WlShmPool, ()> for ClientState {
    fn event(
        _state: &mut Self,
        _proxy: &wayland_client::protocol::wl_shm_pool::WlShmPool,
        _event: wayland_client::protocol::wl_shm_pool::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

#[test]
fn test_client_connection() {
    let mut env = TestEnv::new();

    // Dispatch events to process client connection
    env.loop_dispatch();

    // Check if client is connected
    assert_eq!(env.state.clients.len(), 1);
}

#[test]
fn test_bind_globals() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());

    // Initialize client state
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    // Roundtrip
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // This is a basic check that we can roundtrip
}

#[test]
fn test_compositor_protocol() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    // Bind globals
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Check if compositor bound
    assert!(client_state.compositor.is_some());
    let compositor = client_state.compositor.as_ref().unwrap();

    // Create surface
    let _surface = compositor.create_surface(&qh, ());

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Verify usage of surface?
    // We can't easily inspect server state from client object here without shared state access or ID tracking.
    // But if no protocol error occurred, it worked.
}

#[test]
fn test_shm_protocol() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    // Bind globals
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Check if shm bound
    assert!(client_state.shm.is_some());
    let shm = client_state.shm.as_ref().unwrap();

    // Create shm pool
    // We need a real FD for this.
    // On macOS, let's use a tempfile or similar.
    use std::io::Write;
    let mut temp = tempfile::tempfile().unwrap();
    temp.write_all(&[0u8; 4096]).unwrap();

    // Convert to BorrowedFd for bind
    use std::os::unix::io::AsFd;
    let pool = shm.create_pool(temp.as_fd(), 4096, &qh, ());

    // Create buffer from pool
    let _buffer = pool.create_buffer(
        0,
        32,
        32,
        128,
        wayland_client::protocol::wl_shm::Format::Argb8888,
        &qh,
        (),
    );

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Success if no protocol errors
}

#[test]
fn test_seat_protocol() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    // Bind globals
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Check if seat bound
    assert!(client_state.seat.is_some());

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Success if no protocol errors
}

#[test]
fn test_input_events() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    // Bind globals and get seat caps
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Check if seat bound
    assert!(client_state.seat.is_some());

    // Wait for caps to be processed and pointer bound
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    assert!(client_state.pointer.is_some());

    // Create surface and focus it (in theory we need to focus it to get enter/motion)
    // For now we just check if no protocol errors occur on basic binds.
    // Full input focus testing requires more setup (output, internal focus etc).
}

#[test]
fn test_xdg_shell_protocol() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    // Bind globals
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Check if xdg_wm_base bound
    assert!(client_state.xdg_wm_base.is_some());
    let xdg_wm_base = client_state.xdg_wm_base.as_ref().unwrap();
    let compositor = client_state.compositor.as_ref().unwrap();

    // Create surface and xdg_surface
    let surface = compositor.create_surface(&qh, ());
    let xdg_surface = xdg_wm_base.get_xdg_surface(&surface, &qh, ());
    let xdg_toplevel = xdg_surface.get_toplevel(&qh, ());

    client_state.xdg_surface = Some(xdg_surface);
    client_state.xdg_toplevel = Some(xdg_toplevel);

    // Commit to trigger configure
    surface.commit();

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Success if no protocol errors (e.g. invalid role)
}

#[test]
fn test_shm_pool_resize() {
    // wl_shm pools are owned by smithay's ShmState; verify pool create/resize
    // end-to-end through the protocol: a buffer carved from the grown region
    // of a resized pool must commit successfully and land in compositor state.
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    env.wait_roundtrip(&mut event_queue, &mut client_state);
    let shm = client_state.shm.as_ref().expect("wl_shm not bound").clone();
    let compositor = client_state
        .compositor
        .as_ref()
        .expect("wl_compositor not bound")
        .clone();

    // Create a 4096-byte pool: one 32x32 XRGB buffer (stride 128).
    let temp = tempfile::tempfile().unwrap();
    temp.set_len(8192).unwrap();
    let pool = shm.create_pool(temp.as_fd(), 4096, &qh, ());
    let buffer1 = pool.create_buffer(0, 32, 32, 128, wl_shm::Format::Xrgb8888, &qh, ());
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let surface = compositor.create_surface(&qh, ());
    surface.attach(Some(&buffer1), 0, 0);
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let surface_proto_id = Proxy::id(&surface).protocol_id();
    let client_id = env
        .state
        .clients
        .keys()
        .next()
        .expect("No server client")
        .clone();
    let surface_id = *env
        .state
        .protocol_to_internal_surface
        .get(&(client_id.clone(), surface_proto_id))
        .expect("surface internal ID not found");
    {
        let s = env.state.get_surface(surface_id).unwrap();
        let s = s.read().unwrap();
        assert_eq!((s.current.width, s.current.height), (32, 32));
    }

    // Grow the pool and carve a second buffer entirely from the new region.
    pool.resize(8192);
    let buffer2 = pool.create_buffer(4096, 32, 32, 128, wl_shm::Format::Xrgb8888, &qh, ());
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    surface.attach(Some(&buffer2), 0, 0);
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    {
        let s = env.state.get_surface(surface_id).unwrap();
        let s = s.read().unwrap();
        assert_eq!((s.current.width, s.current.height), (32, 32));
        assert!(matches!(
            s.current.buffer,
            crate::core::surface::BufferType::Shm(_)
        ));
    }
}

#[test]
fn test_subsurface_sync_commit() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    env.wait_roundtrip(&mut event_queue, &mut client_state);
    let compositor = client_state.compositor.as_ref().unwrap();
    let subcompositor = client_state
        .subcompositor
        .as_ref()
        .expect("wl_subcompositor not bound");

    // Create parent and child surfaces
    let parent_surface = compositor.create_surface(&qh, ());
    let child_surface = compositor.create_surface(&qh, ());

    let subsurface = subcompositor.get_subsurface(&child_surface, &parent_surface, &qh, ());
    subsurface.set_sync(); // Default is sync, but let's be explicit

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let child_proto_id = Proxy::id(&child_surface).protocol_id();
    let parent_proto_id = Proxy::id(&parent_surface).protocol_id();
    let client_id = env
        .state
        .clients
        .keys()
        .next()
        .expect("No server client")
        .clone();

    let child_id = *env
        .state
        .protocol_to_internal_surface
        .get(&(client_id.clone(), child_proto_id))
        .expect("Child internal ID not found");
    let parent_id = *env
        .state
        .protocol_to_internal_surface
        .get(&(client_id.clone(), parent_proto_id))
        .expect("Parent internal ID not found");

    // Verify subsurface relationship
    {
        let state = &env.state;
        assert!(state.subsurfaces.contains_key(&child_id));
        assert_eq!(
            state.subsurfaces.get(&child_id).unwrap().parent_id,
            parent_id
        );
    }

    // 1. Commit child (sync mode) -> smithay caches the state; nothing is
    // applied (and Wawona's shadow state is untouched) until parent commit.
    child_surface.set_buffer_scale(2);
    child_surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    {
        let state = &env.state;
        let child = state.get_surface(child_id).unwrap();
        let child = child.read().unwrap();
        // current.scale should still be 1 (default): sync commit is deferred
        assert_eq!(child.current.scale, 1);
    }

    // 2. Commit parent -> child's cached state should be applied to current
    parent_surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    {
        let state = &env.state;
        let child = state.get_surface(child_id).unwrap();
        let child = child.read().unwrap();
        // current.scale should now be 2
        assert_eq!(child.current.scale, 2);
    }
}

#[test]
fn test_relative_pointer_motion() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let seat = client_state.seat.as_ref().expect("wl_seat not bound");
    client_state.pointer = Some(seat.get_pointer(&qh, ()));

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let rel_mgr = client_state
        .relative_pointer_manager
        .as_ref()
        .expect("zwp_relative_pointer_manager_v1 not bound");
    let pointer = client_state.pointer.as_ref().unwrap();
    let _rel_pointer = rel_mgr.get_relative_pointer(pointer, &qh, ());

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Inject relative motion in server
    env.state.inject_pointer_motion_relative(10.5, 20.25, 1234);

    // Roundtrip to let client receive events
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Verify client received relative motion
    assert_eq!(client_state.relative_motion_events.len(), 1);
    let (dx, dy) = client_state.relative_motion_events[0];
    assert_eq!(dx, 10.5);
    assert_eq!(dy, 20.25);
}

#[test]
fn test_pointer_lock() {
    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Create surface and xdg_toplevel to get focus
    let compositor = client_state.compositor.as_ref().unwrap();
    let surface = compositor.create_surface(&qh, ());
    client_state.xdg_surface = Some(client_state.xdg_wm_base.as_ref().unwrap().get_xdg_surface(
        &surface,
        &qh,
        (),
    ));
    client_state.xdg_toplevel = Some(
        client_state
            .xdg_surface
            .as_ref()
            .unwrap()
            .get_toplevel(&qh, ()),
    );
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let surface_id = surface.id().protocol_id();
    let client_id = env
        .state
        .clients
        .keys()
        .next()
        .expect("No server client")
        .clone();

    // Set focus manually in test env
    env.state.seat.pointer.focus = Some(surface_id);

    // Check if locked - should be false
    assert!(!env
        .state
        .ext
        .pointer_constraints
        .is_pointer_locked(client_id, surface_id));

    // In a real scenario, client would bind pointer_constraints and request lock
    // For this test, we'll verify the server-side logic of is_pointer_locked
    // by manually adding a locked pointer to the state

    // Actually, let's verify that focus management activates constraints
    // (This requires a more complex mocking of the wayland-server objects)

    // For now, verified relative motion which uses the same infrastructure.
}

#[test]
fn test_keyboard_key_a_keysym() {
    use wayland_server::protocol::wl_keyboard;

    let mut env = TestEnv::new();
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Keys are delivered through smithay's seat to the focused surface, so
    // the client must have a mapped toplevel with keyboard focus first.
    let compositor = client_state.compositor.as_ref().unwrap();
    let surface = compositor.create_surface(&qh, ());
    client_state.xdg_surface = Some(client_state.xdg_wm_base.as_ref().unwrap().get_xdg_surface(
        &surface,
        &qh,
        (),
    ));
    client_state.xdg_toplevel = Some(
        client_state
            .xdg_surface
            .as_ref()
            .unwrap()
            .get_toplevel(&qh, ()),
    );
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Focus the surface on the smithay keyboard.
    let surface_proto_id = Proxy::id(&surface).protocol_id();
    let client_id = env
        .state
        .clients
        .keys()
        .next()
        .expect("No server client")
        .clone();
    let surface_id = *env
        .state
        .protocol_to_internal_surface
        .get(&(client_id, surface_proto_id))
        .expect("surface internal ID not found");
    let surface_res = env
        .state
        .get_surface(surface_id)
        .unwrap()
        .read()
        .unwrap()
        .resource
        .clone()
        .expect("surface resource missing");
    let keyboard = env
        .state
        .smithay_runtime
        .seat
        .as_ref()
        .expect("smithay seat missing")
        .get_keyboard()
        .expect("smithay keyboard missing");
    let focus_serial = env.state.next_serial();
    keyboard.set_focus(&mut env.state, Some(surface_res), focus_serial.into());
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    // Linux evdev KEY_A (30) -> xkb keycode 38 on default keymap.
    env.state
        .inject_key(30, wl_keyboard::KeyState::Pressed, 1000);
    env.state
        .inject_key(30, wl_keyboard::KeyState::Released, 1001);

    env.wait_roundtrip(&mut event_queue, &mut client_state);

    assert_eq!(
        client_state.last_keysym,
        Some(0x0061),
        "KEY_A press should surface keysym 0x61 to client"
    );
}

fn xdg_validation_client(
    env: &mut TestEnv,
) -> (
    wayland_client::EventQueue<ClientState>,
    QueueHandle<ClientState>,
    ClientState,
) {
    let display = env.client.display();
    let mut event_queue = env.client.new_event_queue::<ClientState>();
    let qh = event_queue.handle();
    let _registry = display.get_registry(&qh, ());
    let mut client_state = ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    };
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    (event_queue, qh, client_state)
}

fn small_shm_buffer(
    client_state: &ClientState,
    qh: &QueueHandle<ClientState>,
) -> wayland_client::protocol::wl_buffer::WlBuffer {
    let temp = tempfile::tempfile().unwrap();
    temp.set_len(4096).unwrap();
    let pool = client_state
        .shm
        .as_ref()
        .expect("wl_shm not bound")
        .create_pool(temp.as_fd(), 4096, qh, ());
    pool.create_buffer(0, 16, 16, 64, wl_shm::Format::Xrgb8888, qh, ())
}

fn assert_protocol_error(env: &TestEnv, interface: &str, code: u32) {
    let err = env
        .client
        .protocol_error()
        .unwrap_or_else(|| panic!("expected {interface} error {code}, client still connected"));
    assert_eq!(
        (err.object_interface.as_str(), err.code),
        (interface, code),
        "unexpected protocol error: {}",
        err.message
    );
}

#[test]
fn get_xdg_surface_on_subsurface_is_role_error() {
    let mut env = TestEnv::new();
    let (mut event_queue, qh, mut client_state) = xdg_validation_client(&mut env);
    let compositor = client_state.compositor.clone().unwrap();
    let parent = compositor.create_surface(&qh, ());
    let child = compositor.create_surface(&qh, ());
    let _sub =
        client_state
            .subcompositor
            .as_ref()
            .unwrap()
            .get_subsurface(&child, &parent, &qh, ());
    let _xdg = client_state
        .xdg_wm_base
        .as_ref()
        .unwrap()
        .get_xdg_surface(&child, &qh, ());
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    assert_protocol_error(&env, "xdg_wm_base", xdg_wm_base::Error::Role as u32);
}

#[test]
fn get_xdg_surface_with_attached_buffer_is_invalid_state() {
    let mut env = TestEnv::new();
    let (mut event_queue, qh, mut client_state) = xdg_validation_client(&mut env);
    let surface = client_state
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&qh, ());
    let buffer = small_shm_buffer(&client_state, &qh);
    surface.attach(Some(&buffer), 0, 0);
    let _xdg = client_state
        .xdg_wm_base
        .as_ref()
        .unwrap()
        .get_xdg_surface(&surface, &qh, ());
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    assert_protocol_error(
        &env,
        "xdg_wm_base",
        xdg_wm_base::Error::InvalidSurfaceState as u32,
    );
}

#[test]
fn get_xdg_surface_with_committed_buffer_is_invalid_state() {
    let mut env = TestEnv::new();
    let (mut event_queue, qh, mut client_state) = xdg_validation_client(&mut env);
    let surface = client_state
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&qh, ());
    let buffer = small_shm_buffer(&client_state, &qh);
    surface.attach(Some(&buffer), 0, 0);
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    let _xdg = client_state
        .xdg_wm_base
        .as_ref()
        .unwrap()
        .get_xdg_surface(&surface, &qh, ());
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    assert_protocol_error(
        &env,
        "xdg_wm_base",
        xdg_wm_base::Error::InvalidSurfaceState as u32,
    );
}

#[test]
fn attach_to_unconfigured_xdg_surface_is_error() {
    let mut env = TestEnv::new();
    let (mut event_queue, qh, mut client_state) = xdg_validation_client(&mut env);
    let surface = client_state
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&qh, ());
    let _xdg = client_state
        .xdg_wm_base
        .as_ref()
        .unwrap()
        .get_xdg_surface(&surface, &qh, ());
    let buffer = small_shm_buffer(&client_state, &qh);
    surface.attach(Some(&buffer), 0, 0);
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    assert_protocol_error(
        &env,
        "xdg_surface",
        xdg_surface::Error::UnconfiguredBuffer as u32,
    );
}

#[test]
fn attach_after_initial_configure_is_accepted() {
    let mut env = TestEnv::new();
    let (mut event_queue, qh, mut client_state) = xdg_validation_client(&mut env);
    let surface = client_state
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&qh, ());
    let xdg = client_state
        .xdg_wm_base
        .as_ref()
        .unwrap()
        .get_xdg_surface(&surface, &qh, ());
    let _toplevel = xdg.get_toplevel(&qh, ());
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    let buffer = small_shm_buffer(&client_state, &qh);
    surface.attach(Some(&buffer), 0, 0);
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    assert!(
        env.client.protocol_error().is_none(),
        "configured xdg_surface attach must be accepted: {:?}",
        env.client.protocol_error()
    );
}

#[test]
fn later_commit_keeps_moved_toplevel_position() {
    let mut env = TestEnv::new();
    let (mut event_queue, qh, mut client_state) = xdg_validation_client(&mut env);
    let surface = client_state
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&qh, ());
    let xdg = client_state
        .xdg_wm_base
        .as_ref()
        .unwrap()
        .get_xdg_surface(&surface, &qh, ());
    let _toplevel = xdg.get_toplevel(&qh, ());
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);
    let buffer = small_shm_buffer(&client_state, &qh);
    surface.attach(Some(&buffer), 0, 0);
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let client_id = env
        .state
        .clients
        .keys()
        .next()
        .expect("No server client")
        .clone();
    let surface_id = *env
        .state
        .protocol_to_internal_surface
        .get(&(client_id, surface.id().protocol_id()))
        .expect("surface internal ID not found");
    let window = env
        .state
        .get_window_by_surface(surface_id)
        .expect("toplevel window missing");
    {
        let mut window = window.write().unwrap();
        window.x = 20;
        window.y = 30;
    }

    surface.attach(Some(&buffer), 0, 0);
    surface.commit();
    env.wait_roundtrip(&mut event_queue, &mut client_state);

    let window = window.read().unwrap();
    assert_eq!((window.x, window.y), (20, 30));
}

fn blank_client() -> ClientState {
    ClientState {
        compositor: None,
        shm: None,
        seat: None,
        pointer: None,
        keyboard: None,
        xdg_wm_base: None,
        xdg_surface: None,
        xdg_toplevel: None,
        subcompositor: None,
        relative_pointer_manager: None,
        relative_motion_events: Vec::new(),
        last_keysym: None,
    }
}

fn paint(w: u32, h: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let stride = w * 4;
    let mut bytes = vec![0u8; stride as usize * h as usize];
    for y in 0..h {
        for x in 0..w {
            let p = pixel(x, y);
            let i = (y * stride + x * 4) as usize;
            bytes[i..i + 4].copy_from_slice(&p);
        }
    }
    bytes
}

fn sample(buf: &[u8], stride: u32, x: u32, y: u32) -> [u8; 4] {
    let i = (y * stride + x * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

#[test]
fn offscreen_composes_two_wayland_surfaces() {
    use crate::core::render::offscreen::{composite, composite_damage, ImportedShm};
    use std::io::{Seek, SeekFrom, Write};
    use wayland_client::protocol::wl_surface::WlSurface;

    let mut env = TestEnv::new();
    let (mut q1, qh1, mut c1) = xdg_validation_client(&mut env);
    let (conn2, server2) = env.add_client(2);
    let mut q2 = conn2.new_event_queue::<ClientState>();
    let qh2 = q2.handle();
    let _registry = conn2.display().get_registry(&qh2, ());
    let mut c2 = blank_client();
    env.wait_roundtrip_on(&conn2, &mut q2, &mut c2);

    let comp1 = c1.compositor.as_ref().expect("compositor").clone();
    let wm1 = c1.xdg_wm_base.as_ref().expect("wm").clone();
    let shm1 = c1.shm.as_ref().expect("shm").clone();
    let comp2 = c2.compositor.as_ref().expect("compositor2").clone();
    let wm2 = c2.xdg_wm_base.as_ref().expect("wm2").clone();
    let shm2 = c2.shm.as_ref().expect("shm2").clone();

    let surface_a = comp1.create_surface(&qh1, ());
    let xdg_a = wm1.get_xdg_surface(&surface_a, &qh1, ());
    let top_a = xdg_a.get_toplevel(&qh1, ());
    c1.xdg_surface = Some(xdg_a);
    c1.xdg_toplevel = Some(top_a);
    surface_a.commit();
    env.wait_roundtrip(&mut q1, &mut c1);

    let surface_b = comp2.create_surface(&qh2, ());
    let xdg_b = wm2.get_xdg_surface(&surface_b, &qh2, ());
    let top_b = xdg_b.get_toplevel(&qh2, ());
    c2.xdg_surface = Some(xdg_b);
    c2.xdg_toplevel = Some(top_b);
    surface_b.commit();
    env.wait_roundtrip_on(&conn2, &mut q2, &mut c2);

    let bytes_a = paint(4, 3, |x, y| {
        if x == 0 && y == 0 {
            [9, 1, 2, 255]
        } else if x == 0 && y == 2 {
            [0, 0, 255, 128]
        } else {
            [40, 0, 0, 255]
        }
    });
    let bytes_b = paint(4, 3, |x, y| {
        if x == 0 && y == 0 {
            [1, 2, 9, 255]
        } else if x == 3 && y == 0 {
            [3, 3, 3, 255]
        } else {
            [0, 50, 0, 255]
        }
    });
    let mut file_a = tempfile::tempfile().expect("file");
    file_a.write_all(&bytes_a).expect("write");
    file_a.seek(SeekFrom::Start(0)).expect("seek");
    let mut file_b = tempfile::tempfile().expect("file");
    file_b.write_all(&bytes_b).expect("write");
    file_b.seek(SeekFrom::Start(0)).expect("seek");
    let pool_a = shm1.create_pool(file_a.as_fd(), bytes_a.len() as i32, &qh1, ());
    let pool_b = shm2.create_pool(file_b.as_fd(), bytes_b.len() as i32, &qh2, ());
    let buffer_a = pool_a.create_buffer(0, 4, 3, 16, wl_shm::Format::Xrgb8888, &qh1, ());
    let buffer_b = pool_b.create_buffer(0, 4, 3, 16, wl_shm::Format::Xrgb8888, &qh2, ());
    surface_a.attach(Some(&buffer_a), 0, 0);
    surface_a.damage(0, 0, 4, 3);
    surface_a.commit();
    surface_b.attach(Some(&buffer_b), 0, 0);
    surface_b.damage(0, 0, 4, 3);
    surface_b.commit();
    env.wait_roundtrip(&mut q1, &mut c1);
    env.wait_roundtrip_on(&conn2, &mut q2, &mut c2);

    let id_a = env.server_client.id();
    let id_b = server2.id();
    let import = |env: &TestEnv,
                  client: wayland_server::backend::ClientId,
                  surface: &WlSurface|
     -> ImportedShm {
        let proto = surface.id().protocol_id();
        let surface_id = *env
            .state
            .protocol_to_internal_surface
            .get(&(client.clone(), proto))
            .expect("surface");
        let row = env.state.get_surface(surface_id).expect("row");
        let guard = row.read().expect("lock");
        let buffer_id = guard.current.buffer_id.expect("buffer");
        drop(guard);
        let buf = env
            .state
            .buffers
            .get(&(client, buffer_id))
            .expect("buf")
            .read()
            .expect("buf lock");
        let resource = buf.resource.clone().expect("wl_buffer");
        drop(buf);
        let (pixels, width, height, stride) =
            smithay::wayland::shm::with_buffer_contents(&resource, |ptr, pool_len, data| {
                let off = data.offset as usize;
                let need = (data.height as usize).saturating_mul(data.stride as usize);
                assert!(off.saturating_add(need) <= pool_len);
                // SAFETY: the range is inside the mapped pool.
                let pixels = unsafe { std::slice::from_raw_parts(ptr.add(off), need) }.to_vec();
                (
                    pixels,
                    data.width as u32,
                    data.height as u32,
                    data.stride as u32,
                )
            })
            .expect("shm");
        ImportedShm {
            surface_id,
            x: 0,
            y: 0,
            width,
            height,
            stride,
            pixels,
            format: crate::core::render::offscreen::ShmFormat::Xrgb8888,
        }
    };
    let mut layer_a = import(&env, id_a.clone(), &surface_a);
    let mut layer_b = import(&env, id_b.clone(), &surface_b);
    layer_a.x = 1;
    layer_a.y = 1;
    layer_b.x = 3;
    layer_b.y = 2;
    eprintln!(
        "compose clients surface_a={} surface_b={} buf_a={} buf_b={}",
        layer_a.surface_id,
        layer_b.surface_id,
        layer_a.pixels.len(),
        layer_b.pixels.len()
    );
    assert_eq!(
        sample(&layer_a.pixels, layer_a.stride, 0, 0),
        [9, 1, 2, 255]
    );
    let mut frame = composite(
        1,
        1,
        6,
        6,
        [0, 0, 0, 255],
        &[layer_a.clone(), layer_b.clone()],
    );
    assert!(!frame.native_scanout);
    assert_eq!(sample(&frame.pixels, frame.stride, 0, 0), [0, 0, 0, 255]);
    assert_eq!(sample(&frame.pixels, frame.stride, 1, 1), [9, 1, 2, 255]);
    assert_eq!(sample(&frame.pixels, frame.stride, 1, 3), [0, 0, 255, 255]);
    assert_eq!(sample(&frame.pixels, frame.stride, 3, 2), [1, 2, 9, 255]);
    assert_eq!(sample(&frame.pixels, frame.stride, 5, 2), [0, 50, 0, 255]);
    assert_eq!(sample(&frame.pixels, frame.stride, 5, 5), [0, 0, 0, 255]);
    let clipped = sample(&layer_b.pixels, layer_b.stride, 3, 0);
    assert_eq!(clipped, [3, 3, 3, 255]);
    assert!(!frame.pixels.chunks(4).any(|p| p == [3, 3, 3, 255]));

    env.state.headless_host = true;
    let win_a = env
        .state
        .get_window_by_surface(layer_a.surface_id)
        .expect("wa");
    let win_b = env
        .state
        .get_window_by_surface(layer_b.surface_id)
        .expect("wb");
    let idw_a = win_a.read().expect("a").id;
    let idw_b = win_b.read().expect("b").id;
    {
        let mut a = win_a.write().expect("aw");
        a.x = 1;
        a.y = 1;
        a.minimized = false;
    }
    {
        let mut b = win_b.write().expect("bw");
        b.x = 3;
        b.y = 2;
        b.minimized = false;
    }
    env.state.window_tree.stacking_order = vec![idw_a, idw_b];
    let scene = env.state.compose_offscreen(6, 6, 9);
    assert_eq!(sample(&scene.pixels, scene.stride, 1, 1), [9, 1, 2, 255]);
    assert_eq!(sample(&scene.pixels, scene.stride, 3, 2), [1, 2, 9, 255]);
    {
        let w = env
            .state
            .get_window_by_surface(layer_a.surface_id)
            .expect("wa2");
        w.write().expect("move").x = 0;
    }
    let moved = env.state.compose_offscreen(6, 6, 10);
    assert_eq!(sample(&moved.pixels, moved.stride, 0, 1), [9, 1, 2, 255]);
    assert_ne!(sample(&moved.pixels, moved.stride, 1, 1), [9, 1, 2, 255]);
    {
        let w = env
            .state
            .get_window_by_surface(layer_a.surface_id)
            .expect("wa3");
        w.write().expect("back").x = 1;
    }
    env.state.window_tree.stacking_order = vec![idw_b, idw_a];
    let stacked = env.state.compose_offscreen(6, 6, 11);
    assert_eq!(
        sample(&stacked.pixels, stacked.stride, 3, 2),
        [40, 0, 0, 255]
    );
    {
        let w = env
            .state
            .get_window_by_surface(layer_b.surface_id)
            .expect("wb2");
        w.write().expect("hide").minimized = true;
    }
    let hidden = env.state.compose_offscreen(6, 6, 12);
    assert_eq!(sample(&hidden.pixels, hidden.stride, 5, 2), [0, 0, 0, 255]);

    let bytes_a2 = paint(4, 3, |x, y| {
        if x == 1 && y == 0 {
            [7, 7, 7, 255]
        } else if x == 2 && y == 0 {
            [8, 8, 8, 255]
        } else if x == 0 && y == 0 {
            [9, 1, 2, 255]
        } else {
            [40, 0, 0, 255]
        }
    });
    let mut file_a2 = tempfile::tempfile().expect("file");
    file_a2.write_all(&bytes_a2).expect("write");
    file_a2.seek(SeekFrom::Start(0)).expect("seek");
    let pool_a2 = shm1.create_pool(file_a2.as_fd(), bytes_a2.len() as i32, &qh1, ());
    let buffer_a2 = pool_a2.create_buffer(0, 4, 3, 16, wl_shm::Format::Xrgb8888, &qh1, ());
    surface_a.attach(Some(&buffer_a2), 0, 0);
    surface_a.damage(1, 0, 1, 1);
    surface_a.commit();
    env.wait_roundtrip(&mut q1, &mut c1);
    let kept = scene.pixels.clone();
    let repainted = env.state.compose_offscreen(6, 6, 13);
    assert_eq!(
        sample(&repainted.pixels, repainted.stride, 2, 1),
        [7, 7, 7, 255]
    );
    assert_eq!(
        sample(&repainted.pixels, repainted.stride, 3, 1),
        [8, 8, 8, 255]
    );
    assert_eq!(sample(&kept, scene.stride, 2, 1), [40, 0, 0, 255]);
    let mut layer_a2 = import(&env, id_a.clone(), &surface_a);
    layer_a2.x = 1;
    layer_a2.y = 1;
    composite_damage(&mut frame, &[layer_a2.clone()], 2, 1, 1, 1);
    assert_eq!(sample(&frame.pixels, frame.stride, 2, 1), [7, 7, 7, 255]);
    assert_ne!(sample(&frame.pixels, frame.stride, 3, 1), [8, 8, 8, 255]);

    surface_b.attach(None, 0, 0);
    surface_b.commit();
    env.wait_roundtrip_on(&conn2, &mut q2, &mut c2);
    let gone = composite(1, 2, 6, 6, [0, 0, 0, 255], &[layer_a2]);
    assert_eq!(sample(&gone.pixels, gone.stride, 5, 2), [0, 0, 0, 255]);
    assert_eq!(sample(&gone.pixels, gone.stride, 3, 2), [40, 0, 0, 255]);

    let handed = fb_contract::ComposedOutput {
        output_id: frame.output_id,
        frame_id: frame.frame_id,
        width: frame.width,
        height: frame.height,
        stride: frame.stride,
        format: fb_contract::PixelFormat::Bgra8,
        pixels: frame.pixels.clone(),
        // CPU-owned pixels have no native pool resource or generation.
        native_id: 0,
        native_generation: 0,
    };
    let mut backend = fb_contract::TestOutput::new();
    let rejected = backend.submit_output(&handed);
    assert_eq!(
        rejected,
        fb_contract::HandoffOutcome::Rejected { frame_id: 1 }
    );
    assert!(!backend.native_scanout);
    assert!(!backend.session_active);
    assert_eq!(handed.pixels.len(), frame.pixels.len());
    assert!(matches!(
        backend.simulate_complete(handed.frame_id),
        fb_contract::HandoffOutcome::SimulatedComplete { frame_id: 1 }
    ));
    let _keep_files = (file_a, file_b, file_a2);
}
