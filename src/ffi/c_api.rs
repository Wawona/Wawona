// C FFI Exports (Plain C, no mangling)
// These are callable directly from Objective-C without Swift
use super::api::WawonaCore as WWNCore;
use super::types::{
    AxisSource, ButtonState, KeyState, KeyboardModifiers, PointerAxis, PointerButton, WindowId,
};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Arc;

/// Create a new WWNCore instance
#[no_mangle]
pub extern "C" fn WWNCoreNew() -> *mut WWNCore {
    // Before in-process zsh dup2()s fds 0-2 onto the terminal PTY.
    crate::util::logging::init_preserved_stderr();
    // Must run before Smithay/xkbcommon init (compositor start). On iOS the
    // bundled share/X11/xkb tree is the only valid keymap root.
    crate::core::input::xkb::ensure_xkb_data_root();
    let core = WWNCore::new();
    Arc::into_raw(core) as *mut WWNCore
}

/// Exact Android native module's real JNI boundary probe. This creates and
/// releases an idle WawonaCore, without starting a compositor or claiming a
/// client, surface, frame, input, or hardware import. The receiver/env are
/// opaque JNI pointers; no Java object access or external resource is needed.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_exact_local_wawona_1present_CoreLibrary_nativeProbeCore(
    _env: *mut std::ffi::c_void,
    _receiver: *mut std::ffi::c_void,
) -> i32 {
    let core = WWNCoreNew();
    if core.is_null() {
        return 0;
    }
    let idle = !WWNCoreIsRunning(core);
    WWNCoreFree(core);
    if idle { 1 } else { 0 }
}

/// Native Android startup/teardown gate. This does not create a client or
/// present any pixels; the Kotlin host prepares its real bundled XKB data
/// and private runtime directory before the first core call.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_exact_local_wawona_1present_CoreLibrary_nativeProbeStartStop(
    _env: *mut std::ffi::c_void, _receiver: *mut std::ffi::c_void,
) -> i32 {
    use std::os::unix::fs::FileTypeExt;
    let core = WWNCoreNew();
    if core.is_null() { return 0; }
    let name = CString::new(format!("wawona-startup-proof-{}", std::process::id())).unwrap();
    let started = WWNCoreStart(core, name.as_ptr()) && WWNCoreIsRunning(core);
    let path = std::path::PathBuf::from(unsafe { &*core }.get_socket_path());
    let bound = started && std::fs::metadata(&path).is_ok_and(|m| m.file_type().is_socket());
    if started { let _ = WWNCoreProcessEvents(core); }
    let stopped = WWNCoreStop(core) && !WWNCoreIsRunning(core);
    let removed = !path.exists();
    WWNCoreFree(core);
    if started && bound && stopped && removed { 1 } else { 0 }
}

/// Start the compositor
#[no_mangle]
pub extern "C" fn WWNCoreStart(core: *mut WWNCore, socket_name: *const c_char) -> bool {
    if core.is_null() {
        return false;
    }

    let core = unsafe { &*core };
    let socket = if socket_name.is_null() {
        None
    } else {
        unsafe { CStr::from_ptr(socket_name) }
            .to_str()
            .ok()
            .map(|s| s.to_string())
    };

    match core.start(socket) {
        Ok(()) => {
            crate::ffi::bridge_present::bridge_present_auto_start_from_env();
            crate::wlog!(
                crate::util::logging::C_API,
                "Compositor started successfully"
            );
            true
        }
        Err(e) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "Compositor start failed: {:?}",
                e
            );
            false
        }
    }
}

/// Stop the compositor
#[no_mangle]
pub extern "C" fn WWNCoreStop(core: *mut WWNCore) -> bool {
    if core.is_null() {
        return false;
    }

    let core = unsafe { &*core };
    core.stop().is_ok()
}

/// Check if compositor is running
#[no_mangle]
pub extern "C" fn WWNCoreIsRunning(core: *const WWNCore) -> bool {
    if core.is_null() {
        return false;
    }

    let core = unsafe { &*core };
    core.is_running()
}

/// Get socket path (returns malloc'd string, caller must free)
#[no_mangle]
pub extern "C" fn WWNCoreGetSocketPath(core: *const WWNCore) -> *mut c_char {
    if core.is_null() {
        return std::ptr::null_mut();
    }

    let core = unsafe { &*core };
    let path = core.get_socket_path();

    CString::new(path)
        .ok()
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Get socket name (returns malloc'd string, caller must free)
#[no_mangle]
pub extern "C" fn WWNCoreGetSocketName(core: *const WWNCore) -> *mut c_char {
    if core.is_null() {
        return std::ptr::null_mut();
    }

    let core = unsafe { &*core };
    let name = core.get_socket_name();

    CString::new(name)
        .ok()
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Create a connected Wayland client socket for an in-process test harness.
/// The caller owns the returned fd. Returns -1 on failure.
#[no_mangle]
pub extern "C" fn WWNCoreCreateTestClientSocket(
    core: *mut WWNCore,
    out_client_id: *mut u32,
) -> i32 {
    if core.is_null() {
        return -1;
    }
    let core = unsafe { &*core };
    match core.create_test_client_socket() {
        Ok((fd, client_id)) => {
            if !out_client_id.is_null() {
                unsafe {
                    *out_client_id = client_id;
                }
            }
            fd
        }
        Err(_) => -1,
    }
}

/// Move a mapped toplevel by its client-scoped wl_surface object id.
#[no_mangle]
pub extern "C" fn WWNCorePositionWindowForProtocolSurface(
    core: *mut WWNCore,
    client_id: u32,
    protocol_surface_id: u32,
    x: i32,
    y: i32,
) -> bool {
    if core.is_null() {
        return false;
    }
    let core = unsafe { &*core };
    core.position_window_for_protocol_surface(client_id, protocol_surface_id, x, y)
}

/// Free a string returned by this API
#[no_mangle]
pub extern "C" fn WWNStringFree(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            drop(CString::from_raw(s));
        }
    }
}

/// Process events
#[no_mangle]
pub extern "C" fn WWNCoreProcessEvents(core: *mut WWNCore) -> bool {
    if core.is_null() {
        return false;
    }

    let core = unsafe { &*core };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| core.process_events())) {
        Ok(ok) => ok,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCoreProcessEvents panicked; keeping process alive and skipping this tick"
            );
            false
        }
    }
}

/// Set output size
#[no_mangle]
pub extern "C" fn WWNCoreSetOutputSize(core: *mut WWNCore, width: u32, height: u32, scale: f32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }

        let core = unsafe { &*core };
        core.set_output_size(width, height, scale);
    }));
}

/// Set output size and notify only the Wayland client that owns `window_id`
/// (wl_output / xdg_output), without spamming other sessions.
#[no_mangle]
pub extern "C" fn WWNCoreSetOutputGeometryForWindow(
    core: *mut WWNCore,
    window_id: u64,
    width: u32,
    height: u32,
    scale: f32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.set_output_geometry_for_window(WindowId { id: window_id }, width, height, scale);
    }));
}

/// Set platform safe area insets (iOS notch, home indicator, etc.)
/// These are applied as implicit exclusive zones for layer-shell positioning.
#[no_mangle]
pub extern "C" fn WWNCoreSetSafeAreaInsets(
    core: *mut WWNCore,
    top: i32,
    right: i32,
    bottom: i32,
    left: i32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }

        let core = unsafe { &*core };
        core.set_safe_area_insets(top, right, bottom, left);
    }));
}

/// Set force SSD policy
#[no_mangle]
pub extern "C" fn WWNCoreSetForceSSD(core: *mut WWNCore, enabled: bool) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }

        let core = unsafe { &*core };
        core.set_force_ssd(enabled);
    }));
}

/// `0` multi-touch, `1` single-touch, `2` touchpad. See `HostSeatMode`.
#[no_mangle]
pub extern "C" fn WWNCoreSetHostSeatMode(core: *mut WWNCore, mode: u32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.set_host_seat_mode(mode);
    }));
}

/// Pref-gated pointer stream for clients that never bind `wl_touch`.
/// Default off. Nested compositor chrome is a separate Rust seat policy.
#[no_mangle]
pub extern "C" fn WWNCoreSetTouchPointerEmulation(core: *mut WWNCore, enabled: bool) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }

        let core = unsafe { &*core };
        core.set_touch_pointer_emulation(enabled);
    }));
}

/// Stage the decoration policy for the next machine's client launch.
///
/// Force SSD per-machine (#120): call immediately before launching a machine's
/// Wayland client with that machine's resolved `forceSSD`. Unlike
/// `WWNCoreSetForceSSD`, this does not change the global default or restyle any
/// already-connected client, so concurrent CSD + SSD machines do not stomp.
#[no_mangle]
pub extern "C" fn WWNCoreSetForceSSDForClientLaunch(core: *mut WWNCore, enabled: bool) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }

        let core = unsafe { &*core };
        core.set_force_ssd_for_client_launch(enabled);
    }));
}

/// Stage fill-host for the next machine's Wayland client. Nested weston/niri
/// need a non-zero first xdg configure; demos must pass false.
#[no_mangle]
pub extern "C" fn WWNCoreSetFillsHostForClientLaunch(core: *mut WWNCore, fills_host: bool) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }

        let core = unsafe { &*core };
        core.set_fills_host_for_client_launch(fills_host);
    }));
}

/// Mark whether a window is hosted in its own independent OS window/scene
/// (macOS NSWindow-per-toplevel, or one `UIWindowScene` per Wayland client on
/// iPadOS/visionOS). See `WWNCore::set_window_host_scene_independent` (#120).
#[no_mangle]
pub extern "C" fn WWNCoreSetWindowHostSceneIndependent(
    core: *mut WWNCore,
    window_id: u64,
    independent: bool,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.set_window_host_scene_independent(WindowId { id: window_id }, independent);
    }));
}

/// Inject window resize
#[no_mangle]
pub extern "C" fn WWNCoreInjectWindowResize(
    core: *mut WWNCore,
    window_id: u64,
    width: u32,
    height: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.resize_window(WindowId { id: window_id }, width, height);
    }));
}

/// Begin interactive resize (`xdg_toplevel.state.resizing` set).
#[no_mangle]
pub extern "C" fn WWNCoreBeginInteractiveResize(core: *mut WWNCore, window_id: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.begin_interactive_resize(WindowId { id: window_id });
    }));
}

/// End interactive resize: clear Resizing and send settle configure.
/// Pass width/height 0 to keep the last toplevel size.
#[no_mangle]
pub extern "C" fn WWNCoreEndInteractiveResize(
    core: *mut WWNCore,
    window_id: u64,
    width: u32,
    height: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.end_interactive_resize(WindowId { id: window_id }, width, height);
    }));
}

/// Host entered or left native fullscreen. Sync xdg toplevel fullscreen state.
#[no_mangle]
pub extern "C" fn WWNCoreApplyHostWindowFullscreen(
    core: *mut WWNCore,
    window_id: u64,
    fullscreen: bool,
    width: u32,
    height: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.apply_host_window_fullscreen(WindowId { id: window_id }, fullscreen, width, height);
    }));
}

/// Host zoomed or unzoomed (macOS maximize). Sync xdg toplevel maximized state.
#[no_mangle]
pub extern "C" fn WWNCoreApplyHostWindowMaximized(
    core: *mut WWNCore,
    window_id: u64,
    maximized: bool,
    width: u32,
    height: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.apply_host_window_maximized(WindowId { id: window_id }, maximized, width, height);
    }));
}

/// Ask the Wayland client to close this toplevel (`xdg_toplevel.close`).
/// Returns `true` if a matching xdg_toplevel was found.
#[no_mangle]
pub extern "C" fn WWNCoreRequestWindowClose(core: *mut WWNCore, window_id: u64) -> bool {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return false;
        }
        let core = unsafe { &*core };
        core.request_window_close(WindowId { id: window_id })
    })) {
        Ok(v) => v,
        Err(_) => false,
    }
}

/// Host dismissed a popup. Send `xdg_popup.popup_done` to the client.
#[no_mangle]
pub extern "C" fn WWNCoreNotifyPopupDismissed(core: *mut WWNCore, window_id: u64) -> bool {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return false;
        }
        let core = unsafe { &*core };
        core.notify_popup_dismissed(WindowId { id: window_id })
    })) {
        Ok(v) => v,
        Err(_) => false,
    }
}

/// Remove compositor window state immediately. Returns `true` if window existed.
#[no_mangle]
pub extern "C" fn WWNCoreForceDestroyHostWindow(core: *mut WWNCore, window_id: u64) -> bool {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return false;
        }
        let core = unsafe { &*core };
        core.force_destroy_host_window(WindowId { id: window_id })
    })) {
        Ok(v) => v,
        Err(_) => false,
    }
}

/// Set window activation state (focus) and send a configure event.
#[no_mangle]
pub extern "C" fn WWNCoreSetWindowActivated(core: *mut WWNCore, window_id: u64, active: bool) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.set_window_activated(WindowId { id: window_id }, active, true);
    }));
}

/// Set window activation state without emitting a configure.
/// The caller must trigger a configure separately (e.g. via resize).
#[no_mangle]
pub extern "C" fn WWNCoreSetWindowActivatedSilent(
    core: *mut WWNCore,
    window_id: u64,
    active: bool,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.set_window_activated(WindowId { id: window_id }, active, false);
    }));
}

/// Force-disconnect every connected Wayland client (in-process mobile clients).
#[no_mangle]
pub extern "C" fn WWNCoreDisconnectAllClients(core: *mut WWNCore) -> u32 {
    if core.is_null() {
        return 0;
    }
    let core = unsafe { &*core };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        core.disconnect_all_clients()
    })) {
        Ok(count) => count,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCoreDisconnectAllClients panicked; returning 0"
            );
            0
        }
    }
}

/// Flush all pending Wayland events to connected clients immediately.
/// Call after generating events outside of the normal compositor tick
/// to avoid them sitting in the buffer until the next tick fires.
#[no_mangle]
pub extern "C" fn WWNCoreFlushClients(core: *mut WWNCore) {
    if core.is_null() {
        return;
    }
    let core = unsafe { &*core };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        core.flush_clients();
    }));
}

/// Connected Wayland client count (host compositor). Used by the macOS UI to
/// auto-reveal the session Metal surface when waypipe / MicroVM clients attach
/// without an in-process Machines Start.
#[no_mangle]
pub extern "C" fn WWNCoreGetClientCount(core: *const WWNCore) -> u32 {
    if core.is_null() {
        return 0;
    }
    let core = unsafe { &*core };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| core.get_client_count())) {
        Ok(count) => count,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCoreGetClientCount panicked; returning 0"
            );
            0
        }
    }
}

/// Free WWNCore instance
#[no_mangle]
pub extern "C" fn WWNCoreFree(core: *mut WWNCore) {
    if !core.is_null() {
        unsafe {
            drop(Arc::from_raw(core));
        }
    }
}

/// C-compatible window event type
#[repr(u32)]
#[derive(Debug, Copy, Clone)]
pub enum CWindowEventType {
    Created = 0,
    Destroyed = 1,
    TitleChanged = 2,
    SizeChanged = 3,
    PopupCreated = 4,
    PopupRepositioned = 5,
    MoveRequested = 6,
    ResizeRequested = 7,
    DecorationModeChanged = 8,
    MinimizeRequested = 9,
    MaximizeRequested = 10,
    UnmaximizeRequested = 11,
    CursorShapeChanged = 12,
    HostLocked = 13,
    FullscreenRequested = 14,
    UnfullscreenRequested = 15,
    CloseRequested = 16,
    /// `xdg_system_bell_v1.ring` -> host plays platform system alert / beep.
    SystemBell = 17,
}

/// C-compatible window event structure
#[repr(C)]
pub struct CWindowEvent {
    pub event_type: u64, // Use u64 for alignment stability
    pub window_id: u64,
    pub surface_id: u32,
    pub title: *mut c_char,
    pub width: u32,
    pub height: u32,
    pub parent_id: u64,
    pub x: i32,
    pub y: i32,
    /// 0 = ClientSide, 1 = ServerSide
    pub decoration_mode: u8,
    /// 0 = false, 1 = true (fullscreen shell / kiosk - no host chrome)
    pub fullscreen_shell: u8,
    /// 0 = false, 1 = true (host view owns placement/size)
    pub host_locked: u8,
    /// Resize edge (xdg_toplevel resize_edge values)
    pub edges: u8,
    /// GeometrySizeKind: 0=Frame, 1=Content, 2=Buffer
    pub size_kind: u8,
    /// WindowSizeCause: 0=Unknown, 1=HostConfigure, 2=ClientCommit, 3=OutputModeChange
    pub size_cause: u8,
    /// Nested compositor / terminal: do not OWL-shrink the host on first commit.
    pub fills_host: u8,
    pub configure_serial: u32,
    pub transaction_id: u64,
}

const _: () = {
    assert!(std::mem::offset_of!(CWindowEvent, title) == 24);
    assert!(std::mem::offset_of!(CWindowEvent, decoration_mode) == 56);
    assert!(std::mem::offset_of!(CWindowEvent, event_type) == 0);
};

/// Pop the next pending window event
#[no_mangle]
pub extern "C" fn WWNCorePopWindowEvent(core: *mut WWNCore) -> *mut CWindowEvent {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return std::ptr::null_mut();
        }

        let core = unsafe { &*core };

        if let Some(event) = core.pop_window_event() {
            let mut c_event = Box::new(CWindowEvent {
                event_type: CWindowEventType::Created as u64,
                window_id: 0,
                surface_id: 0,
                title: std::ptr::null_mut(),
                width: 0,
                height: 0,
                parent_id: 0,
                x: 0,
                y: 0,
                decoration_mode: 0,
                fullscreen_shell: 0,
                host_locked: 0,
                edges: 0,
                size_kind: 1,
                size_cause: 0,
                fills_host: 0,
                configure_serial: 0,
                transaction_id: 0,
            });

            let should_return = match event {
                super::types::WindowEvent::Created { window_id, config } => {
                    c_event.event_type = CWindowEventType::Created as u64;
                    c_event.window_id = window_id.id;
                    c_event.width = config.width;
                    c_event.height = config.height;
                    c_event.decoration_mode = match config.decoration_mode {
                        super::types::DecorationMode::ClientSide => 0,
                        super::types::DecorationMode::ServerSide => 1,
                    };
                    c_event.fullscreen_shell = if config.fullscreen_shell { 1 } else { 0 };
                    c_event.host_locked = if config.host_locked { 1 } else { 0 };
                    c_event.fills_host = if config.fills_host { 1 } else { 0 };
                    c_event.title = CString::new(config.title)
                        .ok()
                        .map(|s| s.into_raw())
                        .unwrap_or(std::ptr::null_mut());
                    true
                }
                super::types::WindowEvent::Destroyed { window_id } => {
                    c_event.event_type = CWindowEventType::Destroyed as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::TitleChanged { window_id, title } => {
                    c_event.event_type = CWindowEventType::TitleChanged as u64;
                    c_event.window_id = window_id.id;
                    c_event.title = CString::new(title)
                        .ok()
                        .map(|s| s.into_raw())
                        .unwrap_or(std::ptr::null_mut());
                    true
                }
                super::types::WindowEvent::SizeChanged {
                    window_id,
                    width,
                    height,
                    cause,
                    size_kind,
                    configure_serial,
                    transaction_id,
                } => {
                    c_event.event_type = CWindowEventType::SizeChanged as u64;
                    c_event.window_id = window_id.id;
                    c_event.width = width;
                    c_event.height = height;
                    c_event.size_kind = match size_kind {
                        super::types::GeometrySizeKind::Frame => 0,
                        super::types::GeometrySizeKind::Content => 1,
                        super::types::GeometrySizeKind::Buffer => 2,
                    };
                    c_event.size_cause = match cause {
                        super::types::WindowSizeCause::Unknown => 0,
                        super::types::WindowSizeCause::HostConfigure => 1,
                        super::types::WindowSizeCause::ClientCommit => 2,
                        super::types::WindowSizeCause::OutputModeChange => 3,
                    };
                    c_event.configure_serial = configure_serial;
                    c_event.transaction_id = transaction_id;
                    true
                }
                super::types::WindowEvent::PopupCreated {
                    window_id,
                    parent_id,
                    x,
                    y,
                    width,
                    height,
                } => {
                    c_event.event_type = CWindowEventType::PopupCreated as u64;
                    c_event.window_id = window_id.id;
                    c_event.parent_id = parent_id.id;
                    c_event.x = x;
                    c_event.y = y;
                    c_event.width = width;
                    c_event.height = height;
                    c_event.surface_id = window_id.id as u32;

                    tracing::info!(
                        "FFI: PopupCreated {} parent={} at {},{}",
                        window_id.id,
                        parent_id.id,
                        x,
                        y
                    );
                    true
                }
                super::types::WindowEvent::PopupRepositioned {
                    window_id,
                    x,
                    y,
                    width,
                    height,
                } => {
                    c_event.event_type = CWindowEventType::PopupRepositioned as u64;
                    c_event.window_id = window_id.id;
                    c_event.x = x;
                    c_event.y = y;
                    c_event.width = width;
                    c_event.height = height;
                    tracing::info!(
                        "FFI: PopupRepositioned {} at {},{} {}x{}",
                        window_id.id,
                        x,
                        y,
                        width,
                        height
                    );
                    true
                }
                super::types::WindowEvent::MoveRequested {
                    window_id,
                    serial: _,
                } => {
                    c_event.event_type = CWindowEventType::MoveRequested as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::ResizeRequested {
                    window_id,
                    serial: _,
                    edge,
                } => {
                    c_event.event_type = CWindowEventType::ResizeRequested as u64;
                    c_event.window_id = window_id.id;
                    c_event.edges = edge.to_u32() as u8;
                    true
                }
                super::types::WindowEvent::MinimizeRequested { window_id } => {
                    c_event.event_type = CWindowEventType::MinimizeRequested as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::MaximizeRequested { window_id } => {
                    c_event.event_type = CWindowEventType::MaximizeRequested as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::UnmaximizeRequested { window_id } => {
                    c_event.event_type = CWindowEventType::UnmaximizeRequested as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::FullscreenRequested { window_id } => {
                    c_event.event_type = CWindowEventType::FullscreenRequested as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::UnfullscreenRequested { window_id } => {
                    c_event.event_type = CWindowEventType::UnfullscreenRequested as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::CloseRequested { window_id } => {
                    c_event.event_type = CWindowEventType::CloseRequested as u64;
                    c_event.window_id = window_id.id;
                    true
                }
                super::types::WindowEvent::DecorationModeChanged { window_id, mode } => {
                    c_event.event_type = CWindowEventType::DecorationModeChanged as u64;
                    c_event.window_id = window_id.id;
                    c_event.decoration_mode = match mode {
                        super::types::DecorationMode::ClientSide => 0,
                        super::types::DecorationMode::ServerSide => 1,
                    };
                    true
                }
                super::types::WindowEvent::CursorShapeChanged { shape } => {
                    c_event.event_type = CWindowEventType::CursorShapeChanged as u64;
                    c_event.surface_id = shape;
                    true
                }
                super::types::WindowEvent::HostLocked {
                    window_id,
                    width,
                    height,
                } => {
                    c_event.event_type = CWindowEventType::HostLocked as u64;
                    c_event.window_id = window_id.id;
                    c_event.width = width;
                    c_event.height = height;
                    c_event.host_locked = 1;
                    true
                }
                super::types::WindowEvent::SystemBell { surface_id } => {
                    c_event.event_type = CWindowEventType::SystemBell as u64;
                    c_event.surface_id = surface_id;
                    true
                }
                _ => false,
            };

            if should_return {
                return Box::into_raw(c_event);
            }
        }

        std::ptr::null_mut()
    })) {
        Ok(ptr) => ptr,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCorePopWindowEvent panicked; returning NULL"
            );
            std::ptr::null_mut()
        }
    }
}

/// Free a CWindowEvent structure
#[no_mangle]
pub extern "C" fn WWNWindowEventFree(event: *mut CWindowEvent) {
    if !event.is_null() {
        unsafe {
            let event = Box::from_raw(event);
            if !event.title.is_null() {
                drop(CString::from_raw(event.title));
            }
        }
    }
}

/// C-compatible window info structure
#[repr(C)]
pub struct CWindowInfo {
    pub window_id: u64,
    pub width: u32,
    pub height: u32,
    pub title: *mut c_char, // Caller must free with WWNStringFree
}

/// Get count of pending window created events
#[no_mangle]
pub extern "C" fn WWNCorePendingWindowCount(core: *const WWNCore) -> u32 {
    if core.is_null() {
        return 0;
    }
    let core = unsafe { &*core };
    core.pending_window_event_count()
}

/// Pop and return the next pending window creation info
/// Returns NULL if no pending windows
/// Caller must free title with WWNStringFree
#[no_mangle]
pub extern "C" fn WWNCorePopPendingWindow(_core: *mut WWNCore) -> *mut CWindowInfo {
    // DEPRECATED: Use WWNCorePop_window_event instead
    std::ptr::null_mut()
}

/// Free a CWindowInfo structure
#[no_mangle]
pub extern "C" fn WWNWindowInfoFree(info: *mut CWindowInfo) {
    if !info.is_null() {
        unsafe {
            let info = Box::from_raw(info);
            if !info.title.is_null() {
                drop(CString::from_raw(info.title));
            }
        }
    }
}

/// C-compatible buffer data structure
#[repr(C)]
pub struct CBufferData {
    pub window_id: u64,
    pub surface_id: u32,
    pub buffer_id: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: u32,
    pub pixels: *mut u8, // Pointer to pixel data (leaked Vec)
    pub size: usize,     // Size of pixel data
    pub capacity: usize, // Capacity of pixel data (for freeing)
    pub iosurface_id: u32,
    /// 1 = Apple Metal present applies V remap for top-down Wayland rows.
    /// 0 = buffer already Y-corrected for Wayland (nested weston GL).
    pub cpu_y_flip: u8,
    pub _pad_present: [u8; 3],
    /// 1 = reverse rows before a top-origin sampler (CGImage, SpriteKit
    /// `SKTexture(cgImage:)`, Android Bitmap). Those samplers match `wl_shm`
    /// (row 0 is the top). This is the inverse of `cpu_y_flip`: normal SHM
    /// stays 0, nested weston GL (Metal already-corrected) stays 1.
    pub top_origin_row_reverse: u8,
    pub _pad_scale: [u8; 3],
    /// wl_surface buffer scale. Independent of the Mac backing scale.
    pub buffer_scale: u32,
    /// Content update id. Not `wl_buffer`. Not a queue index.
    pub content_seq: u64,
}

const _: () = {
    assert!(std::mem::offset_of!(CBufferData, size) == 48);
    assert!(std::mem::offset_of!(CBufferData, buffer_scale) == 76);
    assert!(std::mem::offset_of!(CBufferData, content_seq) == 80);
};

/// Pop the next bridge shared-pool frame (macOS host-Wayland). Caller frees with WWNBufferDataFree.
#[no_mangle]
pub extern "C" fn WWNBridgePopPendingBuffer() -> *mut CBufferData {
    match crate::ffi::bridge_present::bridge_present_pop() {
        Some(data) => Box::into_raw(data),
        None => std::ptr::null_mut(),
    }
}

/// Pop the next pending buffer update
/// Returns NULL if no updates
/// Caller must free with WWNBufferDataFree
#[no_mangle]
pub extern "C" fn WWNCorePopPendingBuffer(core: *mut WWNCore) -> *mut CBufferData {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return std::ptr::null_mut();
        }

        let core = unsafe { &*core };

        if let Some(event) = core.pop_pending_buffer() {
            let (cpu_y_flip, top_origin_row_reverse) =
                present_row_orientation(core, event.window_id.id);
            // Extract data based on buffer type
            match event.buffer.data {
                super::types::BufferData::Shm {
                    pixels,
                    width,
                    height,
                    stride,
                    format,
                } => {
                    // Convert Vec<u8> to raw pointer by leaking it
                    // We must reconstruct and drop this Vec later in free()
                    let mut pixels = pixels;
                    let size = pixels.len();
                    let capacity = pixels.capacity();
                    let ptr = pixels.as_mut_ptr();
                    std::mem::forget(pixels);

                    let format_tag = match format {
                        super::types::BufferFormat::Xrgb8888 => 1,
                        _ => 0, // ARGB8888 and other 32bpp RGBA variants
                    };

                    let data = Box::new(CBufferData {
                        window_id: event.window_id.id,
                        surface_id: event.surface_id.id,
                        buffer_id: event.buffer.id.id,
                        width,
                        height,
                        stride,
                        format: format_tag,
                        pixels: ptr,
                        size,
                        capacity,
                        iosurface_id: 0,
                        cpu_y_flip,
                        _pad_present: [0; 3],
                        top_origin_row_reverse,
                        _pad_scale: [0; 3],
                        buffer_scale: event.buffer_scale.max(1),
                        content_seq: core.latest_presentation_content(event.surface_id.id),
                    });

                    return Box::into_raw(data);
                }
                super::types::BufferData::Iosurface {
                    id,
                    width,
                    height,
                    format,
                } => {
                    let data = Box::new(CBufferData {
                        window_id: event.window_id.id,
                        surface_id: event.surface_id.id,
                        buffer_id: event.buffer.id.id,
                        width,
                        height,
                        stride: 0,
                        format,
                        pixels: std::ptr::null_mut(),
                        size: 0,
                        capacity: 0,
                        iosurface_id: id,
                        cpu_y_flip,
                        _pad_present: [0; 3],
                        top_origin_row_reverse,
                        _pad_scale: [0; 3],
                        buffer_scale: event.buffer_scale.max(1),
                        content_seq: core.latest_presentation_content(event.surface_id.id),
                    });
                    return Box::into_raw(data);
                }
                super::types::BufferData::DmaBuf {
                    fd: _,
                    width,
                    height,
                    format,
                    modifier: _,
                } => {
                    crate::wlog_hot!(
                        crate::util::logging::FFI,
                        "DMA-BUF buffer popped (buf={} surf={} win={} {}x{} fmt={}): \
                     rendering unsupported, passing metadata so frame_done/release still fire",
                        event.buffer.id.id,
                        event.surface_id.id,
                        event.window_id.id,
                        width,
                        height,
                        format
                    );

                    let data = Box::new(CBufferData {
                        window_id: event.window_id.id,
                        surface_id: event.surface_id.id,
                        buffer_id: event.buffer.id.id,
                        width,
                        height,
                        stride: 0,
                        format,
                        pixels: std::ptr::null_mut(),
                        size: 0,
                        capacity: 0,
                        iosurface_id: 0,
                        cpu_y_flip,
                        _pad_present: [0; 3],
                        top_origin_row_reverse,
                        _pad_scale: [0; 3],
                        buffer_scale: event.buffer_scale.max(1),
                        content_seq: core.latest_presentation_content(event.surface_id.id),
                    });
                    return Box::into_raw(data);
                }
                _ => {
                    crate::wlog_hot!(
                        crate::util::logging::FFI,
                        "Unknown buffer type popped (buf={} surf={} win={}): skipping",
                        event.buffer.id.id,
                        event.surface_id.id,
                        event.window_id.id
                    );
                    return std::ptr::null_mut();
                }
            }
        }

        std::ptr::null_mut()
    })) {
        Ok(ptr) => ptr,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCorePopPendingBuffer panicked; returning NULL"
            );
            std::ptr::null_mut()
        }
    }
}

/// Metal V remap plus the matching top-origin row reverse.
///
/// `wl_shm` stores row 0 at the top. Metal's clip space puts `y = -1` at the
/// bottom, so upright Metal present sets `cpu_y_flip`. CGImage and
/// `SKTexture(cgImage:)` are top-origin, same as Wayland, so they reverse
/// rows only for the nested-weston buffer that Metal treats as already
/// corrected.
fn present_row_orientation(core: &WWNCore, window_id: u64) -> (u8, u8) {
    if core.apple_metal_present_y_flip(window_id) {
        (1, 0)
    } else {
        (0, 1)
    }
}

const _: () = {
    assert!(std::mem::offset_of!(CBufferData, cpu_y_flip) == 68);
    assert!(std::mem::offset_of!(CBufferData, top_origin_row_reverse) == 72);
    assert!(std::mem::offset_of!(CBufferData, buffer_scale) == 76);
};

/// Free a CBufferData structure and its pixel data
#[no_mangle]
pub extern "C" fn WWNBufferDataFree(data: *mut CBufferData) {
    if !data.is_null() {
        unsafe {
            let data = Box::from_raw(data);
            if !data.pixels.is_null() && data.capacity > 0 {
                // Reconstruct Vec to drop it and free memory
                let _ = Vec::from_raw_parts(data.pixels, data.size, data.capacity);
            }
        }
    }
}

/// Monotonic compositor timestamp in milliseconds (wl_callback / input events).
#[no_mangle]
pub extern "C" fn WWNCoreGetTimestampMs(_core: *mut WWNCore) -> u32 {
    crate::core::Compositor::timestamp_ms()
}

/// Notify that a frame has been presented
#[no_mangle]
pub extern "C" fn WWNCoreNotifyFramePresented(
    core: *mut WWNCore,
    surface_id: u32,
    buffer_id: u64,
    timestamp: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let sid = super::types::SurfaceId { id: surface_id };
        let bid = if buffer_id != 0 {
            Some(super::types::BufferId { id: buffer_id })
        } else {
            None
        };

        core.notify_frame_presented(sid, bid, timestamp);
    }));
}

/// Copied SHM may be released, and the client may be paced, before scanout.
/// Does not emit `wp_presentation.presented`.
#[no_mangle]
pub extern "C" fn WWNCoreNotifyBufferConsumed(
    core: *mut WWNCore,
    surface_id: u32,
    buffer_id: u64,
    timestamp: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let sid = super::types::SurfaceId { id: surface_id };
        let bid = if buffer_id != 0 {
            Some(super::types::BufferId { id: buffer_id })
        } else {
            None
        };
        core.notify_buffer_consumed(sid, bid, timestamp);
    }));
}

/// Scanout evidence only. `refresh_ns == 0` means the refresh interval is unknown.
#[no_mangle]
pub extern "C" fn WWNCoreNotifyDisplayed(
    core: *mut WWNCore,
    surface_id: u32,
    content_seq: u64,
    timestamp_ns: u64,
    refresh_ns: u64,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let _ = core.notify_displayed(
            super::types::SurfaceId { id: surface_id },
            content_seq,
            timestamp_ns,
            refresh_ns,
        );
    }));
}

/// `discarded` for this content update only. Not a present, and not a newer commit.
#[no_mangle]
pub extern "C" fn WWNCoreDiscardContent(
    core: *mut WWNCore,
    surface_id: u32,
    content_seq: u64,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let _ = core.discard_content(super::types::SurfaceId { id: surface_id }, content_seq);
    }));
}

/// Frame callback only. Does not emit `wp_presentation.presented`.
#[no_mangle]
pub extern "C" fn WWNCoreNotifyFramePaced(
    core: *mut WWNCore,
    surface_id: u32,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.notify_frame_paced(super::types::SurfaceId { id: surface_id }, timestamp_ms);
    }));
}

/// `keep_oldest != 0` when the oldest committed feedback is already on the GPU.
#[no_mangle]
pub extern "C" fn WWNCoreDiscardUnshown(
    core: *mut WWNCore,
    surface_id: u32,
    keep_oldest: u8,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let _ = core.discard_unshown(
            super::types::SurfaceId { id: surface_id },
            keep_oldest != 0,
        );
    }));
}

/// Present the whole current scene for a headless host. Returns nodes presented.
/// Headless host: the core applies desktop focus policy itself. Call before
/// `WWNCoreStart`. Only for hosts without their own window system (WLCS, CI).
#[no_mangle]
pub extern "C" fn WWNCoreSetHeadlessHost(core: *mut WWNCore, enabled: bool) {
    if core.is_null() {
        return;
    }
    let core = unsafe { &*core };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        core.set_headless_host(enabled)
    }));
}

/// Headless host loop step: drain window events and re-pick the pointer.
#[no_mangle]
pub extern "C" fn WWNCoreHeadlessHostTick(core: *mut WWNCore) {
    if core.is_null() {
        return;
    }
    let core = unsafe { &*core };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| core.headless_host_tick()));
}

#[no_mangle]
pub extern "C" fn WWNCorePresentRenderScene(core: *mut WWNCore, timestamp_ms: u32) -> u32 {
    if core.is_null() {
        return 0;
    }
    let core = unsafe { &*core };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        core.present_render_scene(timestamp_ms)
    }))
    .map_or(0, |presented| u32::try_from(presented).unwrap_or(u32::MAX))
}

// ----------------------------------------------------------------------------
// Input Injection API
// ----------------------------------------------------------------------------

/// Inject absolute pointer motion in compositor-global coordinates.
#[no_mangle]
pub extern "C" fn WWNCoreInjectPointerMotionGlobal(
    core: *mut WWNCore,
    x: f64,
    y: f64,
    timestamp_ms: u32,
) {
    if core.is_null() {
        return;
    }
    let core = unsafe { &*core };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        core.inject_pointer_motion_global(x, y, timestamp_ms)
    }));
}

/// Inject a pointer button using the seat's current global pointer focus.
#[no_mangle]
pub extern "C" fn WWNCoreInjectPointerButtonGlobal(
    core: *mut WWNCore,
    button_code: u32,
    state: u32,
    timestamp_ms: u32,
) {
    if core.is_null() {
        return;
    }
    let core = unsafe { &*core };
    let state = if state == 1 {
        ButtonState::Pressed
    } else {
        ButtonState::Released
    };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        core.inject_pointer_button_global(button_code, state, timestamp_ms)
    }));
}

/// Resolve topmost window id at compositor-global coordinates.
/// Returns 0 when no surface/window exists at that location.
#[no_mangle]
pub extern "C" fn WWNCoreWindowIdAtPoint(core: *mut WWNCore, x: f64, y: f64) -> u64 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return 0;
        }
        let core = unsafe { &*core };
        core.window_id_at_point(x, y).map(|wid| wid.id).unwrap_or(0)
    })) {
        Ok(window_id) => window_id,
        Err(_) => 0,
    }
}

/// Inject pointer motion event
#[no_mangle]
pub extern "C" fn WWNCoreInjectPointerMotion(
    core: *mut WWNCore,
    window_id: u64,
    x: f64,
    y: f64,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.inject_pointer_motion(WindowId { id: window_id }, x, y, timestamp_ms);
    }));
}

/// Inject pointer button event
/// request_code: Linux input event code (0x110=BTN_LEFT, etc)
/// state: 0 = Released, 1 = Pressed
#[no_mangle]
pub extern "C" fn WWNCoreInjectPointerButton(
    core: *mut WWNCore,
    window_id: u64,
    button_code: u32,
    state: u32,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let button = PointerButton::from_button_code(button_code);
        let button_state = if state == 1 {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        };

        core.inject_pointer_button(
            WindowId { id: window_id },
            button,
            button_state,
            timestamp_ms,
        );
    }));
}

/// Inject pointer enter event
#[no_mangle]
pub extern "C" fn WWNCoreInjectPointerEnter(
    core: *mut WWNCore,
    window_id: u64,
    x: f64,
    y: f64,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.inject_pointer_enter(WindowId { id: window_id }, x, y, timestamp_ms);
    }));
}

/// Inject pointer leave event
#[no_mangle]
pub extern "C" fn WWNCoreInjectPointerLeave(core: *mut WWNCore, window_id: u64, timestamp_ms: u32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.inject_pointer_leave(WindowId { id: window_id }, timestamp_ms);
    }));
}

/// Inject pointer axis (scroll) event
/// axis: 0 = vertical, 1 = horizontal
#[no_mangle]
pub extern "C" fn WWNCoreInjectPointerAxis(
    core: *mut WWNCore,
    window_id: u64,
    axis: u32,
    value: f64,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let pa = if axis == 1 {
            PointerAxis::Horizontal
        } else {
            PointerAxis::Vertical
        };
        core.inject_pointer_axis(
            WindowId { id: window_id },
            pa,
            value,
            0,
            AxisSource::Finger,
            timestamp_ms,
        );
    }));
}

/// Push text copied on the native platform (NSPasteboard / UIPasteboard /
/// ClipboardManager) into the compositor so Wayland clients can paste it.
/// `text` must be a valid, NUL-terminated UTF-8 C string; it is copied
/// synchronously and is not retained by the core.
#[no_mangle]
pub extern "C" fn WWNCoreSetClipboardText(core: *mut WWNCore, text: *const c_char) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() || text.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let text = unsafe { CStr::from_ptr(text) };
        if let Ok(text) = text.to_str() {
            core.set_clipboard_text(text.to_string());
        }
    }));
}

/// Pop the most recent text a Wayland client copied to the clipboard,
/// clearing it. Returns NULL if nothing new has been copied since the last
/// poll. Caller must free the returned string with `WWNStringFree`.
#[no_mangle]
pub extern "C" fn WWNCorePollClipboardText(core: *mut WWNCore) -> *mut c_char {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return std::ptr::null_mut();
        }
        let core = unsafe { &*core };
        match core.poll_clipboard_text() {
            Some(text) => CString::new(text)
                .ok()
                .map(|s| s.into_raw())
                .unwrap_or(std::ptr::null_mut()),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Inject keyboard key event
/// keycode: Linux key code
/// state: 0 = Released, 1 = Pressed
#[no_mangle]
pub extern "C" fn WWNCoreInjectKey(
    core: *mut WWNCore,
    keycode: u32,
    state: u32,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let key_state = if state == 1 {
            KeyState::Pressed
        } else {
            KeyState::Released
        };

        core.inject_key(keycode, key_state, timestamp_ms);
    }));
}

/// Inject keyboard modifiers
#[no_mangle]
pub extern "C" fn WWNCoreInjectModifiers(
    core: *mut WWNCore,
    mods_depressed: u32,
    mods_latched: u32,
    mods_locked: u32,
    group: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let modifiers = KeyboardModifiers {
            mods_depressed,
            mods_latched,
            mods_locked,
            group,
        };

        core.inject_modifiers(modifiers);
    }));
}

/// Inject keyboard enter event
#[no_mangle]
pub extern "C" fn WWNCoreInjectKeyboardEnter(
    core: *mut WWNCore,
    window_id: u64,
    keys: *const u32,
    count: usize,
    _timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let key_slice = if keys.is_null() || count == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(keys, count) }
        };

        // Convert slice to Vec for API compliance
        let keys_vec = key_slice.to_vec();
        core.inject_keyboard_enter(WindowId { id: window_id }, keys_vec);
    }));
}

/// Inject keyboard leave event
#[no_mangle]
pub extern "C" fn WWNCoreInjectKeyboardLeave(core: *mut WWNCore, window_id: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.inject_keyboard_leave(WindowId { id: window_id });
    }));
}

// ============================================================================
// Text Input (IME / Emoji)
// ============================================================================

/// Returns 1 when a Wayland client has committed `zwp_text_input_v3.enable`.
/// Use for IME routing (commit_string vs key inject), not soft-OSK visibility.
#[no_mangle]
pub extern "C" fn WWNCoreTextInputIsEnabled(core: *mut WWNCore) -> i32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return 0;
        }
        let core = unsafe { &*core };
        if core.text_input_is_enabled() {
            1
        } else {
            0
        }
    })) {
        Ok(v) => v,
        Err(_) => 0,
    }
}

/// Returns 1 when the soft OSK should expand: committed text-input enable
/// OR keyboard-focused allowlisted terminal (synthesis).
#[no_mangle]
pub extern "C" fn WWNCoreTextEntryWanted(core: *mut WWNCore) -> i32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return 0;
        }
        let core = unsafe { &*core };
        if core.text_entry_wanted() {
            1
        } else {
            0
        }
    })) {
        Ok(v) => v,
        Err(_) => 0,
    }
}

/// Push host-layout UTF-32 levels into `HostKeymapBridge` (no running core).
/// `kind`: 1 = macOS kVK, 2 = Android AKEYCODE.
/// `levels4` is `count * 4` (none, Shift, Option, Shift+Option).
#[no_mangle]
pub extern "C" fn WWNApplyHostKeyLevels(
    kind: i32,
    ids: *const i32,
    levels4: *const u32,
    count: usize,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if ids.is_null() || levels4.is_null() || count == 0 {
            return;
        }
        let ids = unsafe { std::slice::from_raw_parts(ids, count) };
        let levels = unsafe { std::slice::from_raw_parts(levels4, count.saturating_mul(4)) };
        crate::core::input::host_keymap::apply_host_key_levels(kind, ids, levels);
    }));
}

/// Rebuild the Smithay seat keymap from `generate_from_host()`.
#[no_mangle]
pub extern "C" fn WWNCoreReloadHostKeymap(core: *mut WWNCore) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.reload_host_keymap();
    }));
}

/// Remaining output height after native OSK occlusion.
///
/// macOS / Linux (`OskHost::Never`) return `output_height` unchanged.
#[no_mangle]
pub extern "C" fn WWNCoreUsableOutputHeight(output_height: i32, keyboard_overlap: i32) -> i32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::core::input::work_area::usable_output_height(
            output_height,
            keyboard_overlap,
            crate::core::input::osk::default_osk_host(),
        )
    })) {
        Ok(v) => v,
        Err(_) => output_height,
    }
}

/// Native OSK should expand. Always 0 on macOS / Linux.
#[no_mangle]
pub extern "C" fn WWNCoreOskShouldShow(
    core: *mut WWNCore,
    hardware_keyboard: i32,
    force: i32,
) -> i32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return 0;
        }
        let core = unsafe { &*core };
        if core.osk_should_show(hardware_keyboard != 0, force != 0) {
            1
        } else {
            0
        }
    })) {
        Ok(v) => v,
        Err(_) => 0,
    }
}

/// Commit a UTF-8 string to the focused Wayland client via text-input-v3.
///
/// This is how platform IME, emoji pickers, and composed text reach the
/// client.  `text` must be a valid NUL-terminated C string.
#[no_mangle]
pub extern "C" fn WWNCoreTextInputCommit(core: *mut WWNCore, text: *const c_char) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() || text.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let s = unsafe { CStr::from_ptr(text) };
        if let Ok(text_str) = s.to_str() {
            core.text_input_commit_string(text_str);
        }
    }));
}

/// Send a preedit (composition preview) string via text-input-v3.
///
/// `cursor_begin` and `cursor_end` are byte offsets into `text`.
/// Pass (0, 0) when not applicable.
#[no_mangle]
pub extern "C" fn WWNCoreTextInputPreedit(
    core: *mut WWNCore,
    text: *const c_char,
    cursor_begin: i32,
    cursor_end: i32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() || text.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let s = unsafe { CStr::from_ptr(text) };
        if let Ok(text_str) = s.to_str() {
            core.text_input_preedit_string(text_str, cursor_begin, cursor_end);
        }
    }));
}

/// Delete surrounding text relative to the cursor via text-input-v3.
#[no_mangle]
pub extern "C" fn WWNCoreTextInputDeleteSurrounding(
    core: *mut WWNCore,
    before_length: u32,
    after_length: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.text_input_delete_surrounding(before_length, after_length);
    }));
}

/// Get surrounding text reported by the Wayland client.
/// Writes the text (as a UTF-8 C string) into `out_buf` (up to `buf_len` bytes),
/// and writes cursor/anchor byte offsets to `out_cursor`/`out_anchor`.
/// Returns the number of bytes written (excluding NUL terminator).
#[no_mangle]
pub extern "C" fn WWNCoreTextInputGetSurrounding(
    core: *mut WWNCore,
    out_buf: *mut u8,
    buf_len: u32,
    out_cursor: *mut i32,
    out_anchor: *mut i32,
) -> u32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() || out_buf.is_null() {
            return 0;
        }
        let core = unsafe { &*core };
        let (text, cursor, anchor) = core.text_input_get_surrounding();
        if !out_cursor.is_null() {
            unsafe {
                *out_cursor = cursor;
            }
        }
        if !out_anchor.is_null() {
            unsafe {
                *out_anchor = anchor;
            }
        }
        let bytes = text.as_bytes();
        let copy_len = std::cmp::min(bytes.len(), (buf_len as usize).saturating_sub(1));
        if copy_len > 0 {
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, copy_len);
            }
        }
        unsafe {
            *out_buf.add(copy_len) = 0;
        } // NUL terminate
        copy_len as u32
    })) {
        Ok(n) => n,
        Err(_) => 0,
    }
}

/// Get content type (hint, purpose) reported by the Wayland client.
#[no_mangle]
pub extern "C" fn WWNCoreTextInputGetContentType(
    core: *mut WWNCore,
    out_hint: *mut u32,
    out_purpose: *mut u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let (hint, purpose) = core.text_input_get_content_type();
        if !out_hint.is_null() {
            unsafe {
                *out_hint = hint;
            }
        }
        if !out_purpose.is_null() {
            unsafe {
                *out_purpose = purpose;
            }
        }
    }));
}

/// Get the cursor rectangle reported by the focused Wayland client
/// via `set_cursor_rectangle`.  The platform uses this to position
/// IME candidate windows and emoji pickers near the text cursor.
///
/// Coordinates are in surface-local pixels.
#[no_mangle]
pub extern "C" fn WWNCoreTextInputGetCursorRect(
    core: *mut WWNCore,
    out_x: *mut i32,
    out_y: *mut i32,
    out_width: *mut i32,
    out_height: *mut i32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let (x, y, w, h) = core.text_input_get_cursor_rect();
        if !out_x.is_null() {
            unsafe {
                *out_x = x;
            }
        }
        if !out_y.is_null() {
            unsafe {
                *out_y = y;
            }
        }
        if !out_width.is_null() {
            unsafe {
                *out_width = w;
            }
        }
        if !out_height.is_null() {
            unsafe {
                *out_height = h;
            }
        }
    }));
}

// ============================================================================
// Touch Injection
// ============================================================================

/// Inject touch down event
#[no_mangle]
pub extern "C" fn WWNCoreInjectTouchDown(
    core: *mut WWNCore,
    id: i32,
    x: f64,
    y: f64,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let event = super::types::InputEvent::TouchDown {
            id,
            x,
            y,
            time_ms: timestamp_ms,
        };

        core.inject_input_event(event);
    }));
}

/// Inject touch down event scoped to a window-local coordinate space.
#[no_mangle]
pub extern "C" fn WWNCoreInjectTouchDownForWindow(
    core: *mut WWNCore,
    window_id: u64,
    id: i32,
    x: f64,
    y: f64,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let _ = core.inject_touch_down(WindowId { id: window_id }, id, x, y, timestamp_ms);
    }));
}

/// Inject touch up event
#[no_mangle]
pub extern "C" fn WWNCoreInjectTouchUp(core: *mut WWNCore, id: i32, timestamp_ms: u32) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let event = super::types::InputEvent::TouchUp {
            id,
            time_ms: timestamp_ms,
        };

        core.inject_input_event(event);
    }));
}

/// Inject touch up event for parity with window-scoped touch API.
#[no_mangle]
pub extern "C" fn WWNCoreInjectTouchUpForWindow(
    core: *mut WWNCore,
    _window_id: u64,
    id: i32,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let _ = core.inject_touch_up(id, timestamp_ms);
    }));
}

/// Inject touch motion event
#[no_mangle]
pub extern "C" fn WWNCoreInjectTouchMotion(
    core: *mut WWNCore,
    id: i32,
    x: f64,
    y: f64,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let event = super::types::InputEvent::TouchMotion {
            id,
            x,
            y,
            time_ms: timestamp_ms,
        };

        core.inject_input_event(event);
    }));
}

/// Inject touch motion event for parity with window-scoped touch API.
#[no_mangle]
pub extern "C" fn WWNCoreInjectTouchMotionForWindow(
    core: *mut WWNCore,
    _window_id: u64,
    id: i32,
    x: f64,
    y: f64,
    timestamp_ms: u32,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let _ = core.inject_touch_motion(id, x, y, timestamp_ms);
    }));
}

/// Inject touch cancel event
#[no_mangle]
pub extern "C" fn WWNCoreInjectTouchCancel(core: *mut WWNCore) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let event = super::types::InputEvent::TouchCancel;
        core.inject_input_event(event);
    }));
}

/// Inject touch frame event
#[no_mangle]
pub extern "C" fn WWNCoreInject_touch_frame(core: *mut WWNCore) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };

        let event = super::types::InputEvent::TouchFrame;
        core.inject_input_event(event);
    }));
}

// ----------------------------------------------------------------------------
// Scene Graph API
// ----------------------------------------------------------------------------

/// C-compatible RenderNode structure
#[repr(C)]
pub struct CRenderNode {
    pub node_id: u64,
    pub window_id: u64,
    pub surface_id: u32,
    pub buffer_id: u64,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub opacity: f32,
    pub corner_radius: f32,
    pub is_opaque: bool,
    pub buffer_width: u32,
    pub buffer_height: u32,
    pub buffer_stride: u32,
    pub buffer_format: u32,
    pub iosurface_id: u32,
    /// Anchor position in output space for subsurface positioning
    pub anchor_output_x: f32,
    pub anchor_output_y: f32,
    /// Normalized content rect within buffer (0..1). Default: (0,0,1,1).
    pub content_rect_x: f32,
    pub content_rect_y: f32,
    pub content_rect_w: f32,
    pub content_rect_h: f32,
}

/// C-compatible RenderScene structure
#[repr(C)]
pub struct CRenderScene {
    pub nodes: *mut CRenderNode,
    pub count: usize,
    pub capacity: usize,
    // Cursor state. Populated when a Wayland client has set a cursor surface
    pub has_cursor: bool,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cursor_hotspot_x: f32,
    pub cursor_hotspot_y: f32,
    pub cursor_surface_id: u32,
    pub cursor_buffer_id: u64,
    pub cursor_width: u32,
    pub cursor_height: u32,
    pub cursor_stride: u32,
    pub cursor_format: u32,
    pub cursor_iosurface_id: u32,
}

/// Get the current render scene
/// Caller must free the returned pointer with WWNRenderSceneFree
#[no_mangle]
pub extern "C" fn WWNCoreGetRenderScene(core: *mut WWNCore) -> *mut CRenderScene {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return std::ptr::null_mut();
        }
        let core = unsafe { &*core };

        let scene = core.get_render_scene();
        let mut c_nodes = Vec::with_capacity(scene.nodes.len());

        for node in scene.nodes {
            let buffer_id = node.texture.handle;
            let info = core.get_buffer_render_info(node.texture);
            let (stride, format, iosurface_id, width, height) = (
                info.stride,
                info.format,
                info.iosurface_id,
                info.width,
                info.height,
            );

            c_nodes.push(CRenderNode {
                node_id: 0,
                window_id: node.window_id.id,
                surface_id: node.surface_id.id,
                buffer_id,
                x: node.x as f32,
                y: node.y as f32,
                width: node.width as f32,
                height: node.height as f32,
                scale: node.scale,
                opacity: node.opacity,
                corner_radius: 0.0,
                is_opaque: false,
                buffer_width: width,
                buffer_height: height,
                buffer_stride: stride,
                buffer_format: format,
                iosurface_id,
                anchor_output_x: node.anchor_output_x as f32,
                anchor_output_y: node.anchor_output_y as f32,
                content_rect_x: node.content_rect.x,
                content_rect_y: node.content_rect.y,
                content_rect_w: node.content_rect.w,
                content_rect_h: node.content_rect.h,
            });
        }

        let cursor_info = core.get_cursor_render_info();

        let c_scene = Box::new(CRenderScene {
            nodes: c_nodes.as_mut_ptr(),
            count: c_nodes.len(),
            capacity: c_nodes.capacity(),
            has_cursor: cursor_info.has_cursor,
            cursor_x: cursor_info.x,
            cursor_y: cursor_info.y,
            cursor_hotspot_x: cursor_info.hotspot_x,
            cursor_hotspot_y: cursor_info.hotspot_y,
            cursor_surface_id: cursor_info.surface_id,
            cursor_buffer_id: cursor_info.buffer_id,
            cursor_width: cursor_info.width,
            cursor_height: cursor_info.height,
            cursor_stride: cursor_info.stride,
            cursor_format: cursor_info.format,
            cursor_iosurface_id: cursor_info.iosurface_id,
        });
        std::mem::forget(c_nodes);

        Box::into_raw(c_scene)
    })) {
        Ok(ptr) => ptr,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCoreGetRenderScene panicked; returning NULL scene"
            );
            std::ptr::null_mut()
        }
    }
}

/// Free a RenderScene
#[no_mangle]
pub extern "C" fn WWNRenderSceneFree(scene: *mut CRenderScene) {
    if !scene.is_null() {
        unsafe {
            let scene = Box::from_raw(scene);
            if !scene.nodes.is_null() && scene.capacity > 0 {
                let _ = Vec::from_raw_parts(scene.nodes, scene.count, scene.capacity);
            }
        }
    }
}

// ----------------------------------------------------------------------------
// Screencopy API (zwlr_screencopy_manager_v1)
// ----------------------------------------------------------------------------

/// Screencopy request. Platform writes ARGB8888 pixels to ptr, then calls WWNCoreScreencopyDone
#[repr(C)]
pub struct CScreencopyRequest {
    pub capture_id: u64,
    pub ptr: *mut std::ffi::c_void,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub size: usize,
}

/// Get the first pending screencopy. Returns capture_id=0 if none.
/// Platform must memcpy ARGB8888 pixels to ptr, then call WWNCoreScreencopyDone(capture_id).
#[no_mangle]
pub extern "C" fn WWNCoreGetPendingScreencopy(core: *mut WWNCore) -> CScreencopyRequest {
    let empty = || CScreencopyRequest {
        capture_id: 0,
        ptr: std::ptr::null_mut(),
        width: 0,
        height: 0,
        stride: 0,
        size: 0,
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return empty();
        }
        let core = unsafe { &*core };
        core.get_pending_screencopy()
            .map(|r| CScreencopyRequest {
                capture_id: r.capture_id,
                ptr: r.ptr as *mut std::ffi::c_void,
                width: r.width,
                height: r.height,
                stride: r.stride,
                size: r.size as usize,
            })
            .unwrap_or_else(empty)
    })) {
        Ok(req) => req,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCoreGetPendingScreencopy panicked; returning empty request"
            );
            empty()
        }
    }
}

/// Notify screencopy capture complete (platform has written pixels)
#[no_mangle]
pub extern "C" fn WWNCoreScreencopyDone(core: *mut WWNCore, capture_id: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.screencopy_done(capture_id);
    }));
}

/// Notify screencopy capture failed
#[no_mangle]
pub extern "C" fn WWNCoreScreencopyFailed(core: *mut WWNCore, capture_id: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.screencopy_failed(capture_id);
    }));
}

// ----------------------------------------------------------------------------
// Image Copy Capture API (ext-image-copy-capture-v1, desktop-protocols only)
// ----------------------------------------------------------------------------

/// Get the first pending image copy capture. Returns capture_id=0 if none.
/// Same structure as screencopy; platform writes ARGB8888 pixels then calls WWNCoreImageCopyCaptureDone.
#[cfg(feature = "desktop-protocols")]
#[no_mangle]
pub extern "C" fn WWNCoreGetPendingImageCopyCapture(core: *mut WWNCore) -> CScreencopyRequest {
    let empty = || CScreencopyRequest {
        capture_id: 0,
        ptr: std::ptr::null_mut(),
        width: 0,
        height: 0,
        stride: 0,
        size: 0,
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return empty();
        }
        let core = unsafe { &*core };
        core.get_pending_image_copy_capture()
            .map(|r| CScreencopyRequest {
                capture_id: r.capture_id,
                ptr: r.ptr as *mut std::ffi::c_void,
                width: r.width,
                height: r.height,
                stride: r.stride,
                size: r.size as usize,
            })
            .unwrap_or_else(empty)
    })) {
        Ok(req) => req,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCoreGetPendingImageCopyCapture panicked; returning empty request"
            );
            empty()
        }
    }
}

#[cfg(not(feature = "desktop-protocols"))]
#[no_mangle]
pub extern "C" fn WWNCoreGetPendingImageCopyCapture(core: *mut WWNCore) -> CScreencopyRequest {
    let _ = core;
    CScreencopyRequest {
        capture_id: 0,
        ptr: std::ptr::null_mut(),
        width: 0,
        height: 0,
        stride: 0,
        size: 0,
    }
}

/// Notify image copy capture complete
#[cfg(feature = "desktop-protocols")]
#[no_mangle]
pub extern "C" fn WWNCoreImageCopyCaptureDone(core: *mut WWNCore, capture_id: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.image_copy_capture_done(capture_id);
    }));
}

#[cfg(not(feature = "desktop-protocols"))]
#[no_mangle]
pub extern "C" fn WWNCoreImageCopyCaptureDone(_core: *mut WWNCore, _capture_id: u64) {
    // No-op when desktop-protocols disabled
}

/// Notify image copy capture failed
#[cfg(feature = "desktop-protocols")]
#[no_mangle]
pub extern "C" fn WWNCoreImageCopyCaptureFailed(core: *mut WWNCore, capture_id: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.image_copy_capture_failed(capture_id);
    }));
}

#[cfg(not(feature = "desktop-protocols"))]
#[no_mangle]
pub extern "C" fn WWNCoreImageCopyCaptureFailed(_core: *mut WWNCore, _capture_id: u64) {
    // No-op when desktop-protocols disabled
}

// ----------------------------------------------------------------------------
// Gamma Control API (zwlr_gamma_control_manager_v1)
// ----------------------------------------------------------------------------

/// Gamma ramp apply. Platform uses CGSetDisplayTransferByTable.
/// Convert u16 (0-65535) to float (0-1) for CGGammaValue.
#[repr(C)]
pub struct CGammaApply {
    pub output_id: u32,
    pub size: u32,
    pub red: *const u16,
    pub green: *const u16,
    pub blue: *const u16,
}

/// Gamma apply with owned buffers (CGammaApply is first field, same address)
#[repr(C)]
struct GammaApplyOwned {
    c: CGammaApply,
    _red: Box<[u16]>,
    _green: Box<[u16]>,
    _blue: Box<[u16]>,
}

/// Pop pending gamma apply. Caller must free with WWNGammaApplyFree.
#[no_mangle]
pub extern "C" fn WWNCorePopPendingGammaApply(core: *mut WWNCore) -> *mut CGammaApply {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return std::ptr::null_mut();
        }
        let core = unsafe { &*core };
        if let Some(apply) = core.pop_pending_gamma_apply() {
            let red = apply.red.into_boxed_slice();
            let green = apply.green.into_boxed_slice();
            let blue = apply.blue.into_boxed_slice();
            let owned = Box::new(GammaApplyOwned {
                c: CGammaApply {
                    output_id: apply.output_id,
                    size: apply.size,
                    red: red.as_ptr(),
                    green: green.as_ptr(),
                    blue: blue.as_ptr(),
                },
                _red: red,
                _green: green,
                _blue: blue,
            });
            let ptr = Box::into_raw(owned);
            ptr as *mut CGammaApply
        } else {
            std::ptr::null_mut()
        }
    })) {
        Ok(ptr) => ptr,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCorePopPendingGammaApply panicked; returning NULL"
            );
            std::ptr::null_mut()
        }
    }
}

/// Heap XKB v1 string from `HostKeymapBridge`. Caller must `WWNHostKeymapXkbV1Free`.
#[no_mangle]
pub extern "C" fn WWNHostKeymapXkbV1Copy() -> *mut c_char {
    match std::panic::catch_unwind(|| {
        let km = crate::core::input::host_keymap::generate_from_host();
        std::ffi::CString::new(km)
            .ok()
            .map(|s| s.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }) {
        Ok(p) => p,
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn WWNHostKeymapXkbV1Free(p: *mut c_char) {
    if !p.is_null() {
        let _ = unsafe { std::ffi::CString::from_raw(p) };
    }
}

/// Free gamma apply (call after platform has applied)
#[no_mangle]
pub extern "C" fn WWNGammaApplyFree(apply: *mut CGammaApply) {
    if !apply.is_null() {
        let _ = unsafe { Box::from_raw(apply as *mut GammaApplyOwned) };
    }
}

/// Pop pending gamma restore (output_id to restore)
/// Returns 0 if none, or output_id to restore
#[no_mangle]
pub extern "C" fn WWNCorePopPendingGammaRestore(core: *mut WWNCore) -> u32 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return 0;
        }
        let core = unsafe { &*core };
        core.pop_pending_gamma_restore().unwrap_or(0)
    })) {
        Ok(output_id) => output_id,
        Err(_) => {
            crate::wlog!(
                crate::util::logging::C_API,
                "WWNCorePopPendingGammaRestore panicked; returning 0"
            );
            0
        }
    }
}

/// Inject drag enter
#[no_mangle]
pub extern "C" fn WWNCoreInjectDragEnter(
    core: *mut WWNCore,
    window_id: u64,
    x: f64,
    y: f64,
    mime_types: *const c_char,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let mimes = if mime_types.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(mime_types) }
                .to_string_lossy()
                .into_owned()
        };
        core.inject_drag_enter(WindowId { id: window_id }, x, y, mimes);
    }));
}

/// Inject drag motion
#[no_mangle]
pub extern "C" fn WWNCoreInjectDragMotion(core: *mut WWNCore, window_id: u64, x: f64, y: f64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.inject_drag_motion(WindowId { id: window_id }, x, y);
    }));
}

/// Inject drag drop
#[no_mangle]
pub extern "C" fn WWNCoreInjectDragDrop(core: *mut WWNCore, window_id: u64, data: *const c_char) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        let drop_data = if data.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(data) }
                .to_string_lossy()
                .into_owned()
        };
        core.inject_drag_drop(WindowId { id: window_id }, drop_data);
    }));
}

/// Inject drag leave
#[no_mangle]
pub extern "C" fn WWNCoreInjectDragLeave(core: *mut WWNCore, window_id: u64) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if core.is_null() {
            return;
        }
        let core = unsafe { &*core };
        core.inject_drag_leave(WindowId { id: window_id });
    }));
}
