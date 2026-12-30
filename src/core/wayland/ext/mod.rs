// --- Core protocols (always enabled) ---
pub mod alpha_modifier;
pub mod background_effect;
pub mod color_management;
pub mod color_representation;
pub mod commit_timing;
pub mod content_type;
pub mod cursor_shape;
#[cfg(target_os = "macos")]
pub mod darwin_ipc;
pub mod data_control;
pub mod fifo;
pub mod foreign_toplevel_list;
pub mod fractional_scale;
pub mod gtk_primary_selection;
pub mod idle_inhibit;
pub mod idle_notify;
pub mod input_method;
pub mod input_method_v1;
pub mod input_timestamps;
pub mod keyboard_shortcuts_inhibit;
pub mod linux_dmabuf;
pub mod linux_explicit_sync;
pub mod pointer_constraints;
pub mod pointer_gestures;
pub mod pointer_warp;
pub mod presentation_time;
pub mod primary_selection;
pub mod relative_pointer;
pub mod security_context;
pub mod single_pixel_buffer;
pub mod subcompositor;
pub mod tablet;
pub mod tearing_control;
pub mod text_input;
pub mod text_input_v2;
pub mod transient_seat;
pub mod viewporter;
pub mod wl_fixes;
pub mod workspace;

// --- Linux/desktop-only protocols (not for App Store) ---
// Gated behind feature flag: these are unimplemented or
// inappropriate for iOS/macOS App Store (privacy, DRM, XWayland).
#[cfg(feature = "desktop-protocols")]
pub mod drm_lease;
pub mod fullscreen_shell;
// Always compile: cosmic workspace image-capture CreateSource returns
// ext_image_capture_source_v1, so Dispatch must exist even when the
// ExtOutput manager global stays behind desktop-protocols.
pub mod image_capture_source;
#[cfg(feature = "desktop-protocols")]
pub mod image_copy_capture;
#[cfg(feature = "desktop-protocols")]
pub mod linux_drm_syncobj;
#[cfg(feature = "desktop-protocols")]
pub mod session_lock;
#[cfg(feature = "desktop-protocols")]
pub mod xwayland_keyboard_grab;
#[cfg(feature = "desktop-protocols")]
pub mod xwayland_shell;

use crate::core::state::CompositorState;
use crate::core::wayland::policy;
use wayland_server::DisplayHandle;

/// Register Wayland extension protocols.
///
/// Protocols are split into two tiers:
/// - **Core**: Always registered. These are essential for compositor
///   functionality and safe for App Store distribution.
/// - **Desktop**: Only registered when the `desktop-protocols` feature
///   is enabled. These include DRM, XWayland, screen capture, and
///   session lock protocols that are not applicable or allowed on
///   mobile/App Store platforms.
pub fn register(_state: &mut CompositorState, dh: &DisplayHandle) {
    // Core Wayland `wl_fixes` (Smithay 0.7 has no fixes module yet).
    wl_fixes::register_wl_fixes(dh);

    // ── Core WP Protocols ─────────────────────────────────────────
    viewporter::register_viewporter(dh);
    presentation_time::register_presentation_time(dh);
    #[cfg(target_os = "macos")]
    darwin_ipc::register(dh);
    relative_pointer::register_relative_pointer_manager(dh);
    pointer_constraints::register_pointer_constraints(dh);
    pointer_gestures::register_pointer_gestures(dh);
    idle_inhibit::register_idle_inhibit_manager(dh);
    text_input::register_text_input_manager_v1(dh);
    keyboard_shortcuts_inhibit::register_keyboard_shortcuts_inhibit_manager(dh);
    linux_dmabuf::register_linux_dmabuf(dh);
    linux_explicit_sync::register_linux_explicit_sync(dh);
    input_timestamps::register_input_timestamps(dh);

    // ── Modern Staging & Ext Protocols ────────────────────────────
    alpha_modifier::register_alpha_modifier(dh);
    let _ = commit_timing::register_commit_timing(dh);
    let _ = color_management::register_color_management(dh);
    content_type::register_content_type(dh);
    cursor_shape::register_cursor_shape(dh);
    fifo::register_fifo(dh);
    fractional_scale::register_fractional_scale(dh);
    tearing_control::register_tearing_control(dh);
    idle_notify::register_idle_notify(dh);
    single_pixel_buffer::register_single_pixel_buffer(dh);
    security_context::register_security_context(dh);
    color_representation::register_color_representation(dh);
    transient_seat::register_transient_seat(dh);
    foreign_toplevel_list::register_foreign_toplevel_list(dh);
    data_control::register_data_control(dh);
    workspace::register_workspace(dh);
    background_effect::register_background_effect(dh);

    if _state.advertise_fullscreen_shell
        && policy::allow_desktop_extensions(_state.protocol_profile)
    {
        fullscreen_shell::register_fullscreen_shell(dh);
        crate::wlog!(
            crate::util::logging::COMPOSITOR,
            "Fullscreen shell advertised (user setting enabled)"
        );
    } else {
        crate::wlog!(
            crate::util::logging::COMPOSITOR,
            "Fullscreen shell NOT advertised (disabled or disallowed by profile {})",
            _state.protocol_profile.as_str()
        );
    }

    if policy::allow_privileged_wlr(_state.protocol_profile) {
        pointer_warp::register_pointer_warp(dh);
        tablet::register_tablet(dh);
    } else {
        crate::wlog!(
            crate::util::logging::COMPOSITOR,
            "Skipping pointer warp for profile {}",
            _state.protocol_profile.as_str()
        );
        crate::wlog!(
            crate::util::logging::COMPOSITOR,
            "Skipping tablet for profile {}",
            _state.protocol_profile.as_str()
        );
    }

    // ── Desktop-only protocols (feature-gated) ────────────────────
    #[cfg(feature = "desktop-protocols")]
    {
        if policy::allow_desktop_extensions(_state.protocol_profile) {
            session_lock::register_session_lock(dh);
            image_capture_source::register_image_capture_source(dh);
            image_copy_capture::register_image_copy_capture(dh);
            xwayland_keyboard_grab::register_xwayland_keyboard_grab(dh);
            xwayland_shell::register_xwayland_shell(dh);
            // DRM lease: capability-gated (needs a DRM/KMS node), not OS-gated.
            // Syncobj is protocol-complete under wayland_frontend on every OS
            // (acquire treated as signalled until a GPU backend waits fences).
            if drm_lease::register_drm_lease(dh).is_none() {
                crate::wlog!(
                    crate::util::logging::COMPOSITOR,
                    "wp_drm_lease_device_v1 not advertised (no DRM node)"
                );
            }
            linux_drm_syncobj::register_linux_drm_syncobj(dh);
        } else {
            crate::wlog!(
                crate::util::logging::COMPOSITOR,
                "Skipping desktop-only ext globals for profile {}",
                _state.protocol_profile.as_str()
            );
        }
    }

    if policy::allow_desktop_extensions(_state.protocol_profile) {
        gtk_primary_selection::register_gtk_primary_selection(dh);
        text_input_v2::register_text_input_manager_v2(dh);
        input_method_v1::register_input_method_v1(dh);
    }

    crate::wlog!(
        crate::util::logging::COMPOSITOR,
        "Registered extension protocols"
    );
}
