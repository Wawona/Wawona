//! XDG toplevel decoration (`zxdg_decoration_manager_v1` / `zxdg_toplevel_decoration_v1`).
//!
//! Smithay's `delegate_xdg_decoration!` dispatches client requests; this module
//! holds policy helpers and per-window bookkeeping.
//!
//! ## Negotiation flow
//!
//! 1. Client creates `zxdg_toplevel_decoration_v1` → [`extension_handlers::XdgDecorationHandler::new_decoration`]
//! 2. Compositor picks a mode via [`preferred_xdg_decoration_mode`] and writes it into the
//!    pending xdg toplevel state, then sends `xdg_toplevel.configure`.
//! 3. After the client acks that configure and commits, Smithay copies the acked
//!    decoration mode into current state. [`CompositorState::commit_decoration_mode`]
//!    then updates the host `Window` and emits `DecorationModeChanged` once.
//! 4. Client `set_mode` / `unset_mode` requests go through [`request_mode`] /
//!    [`unset_mode`], which may override the client preference according to
//!    [`DecorationPolicy`] (see [`negotiate_decoration_mode`]).
//!
//! ## Platform mapping (per window, never global)
//!
//! | XDG mode    | macOS                         | Linux GTK              |
//! |-------------|-------------------------------|------------------------|
//! | ServerSide  | titled/resizable NSWindow     | `gtk_window.set_decorated(true)` |
//! | ClientSide  | borderless NSWindow, transparent host chrome | `set_decorated(false)` |
//!
//! Host resize injection always uses **content** size (inside SSD chrome when present).
//! Decoration changes must resize before configure so nested compositors see matching
//! `wl_output.mode` and `xdg_toplevel` dimensions.
//!
//! ## Interactive move (not an app_id allowlist)
//!
//! Weston demos that look “chrome-less and content-draggable” (flower, simple-egl)
//! do **not** ask the host for special AppKit drag. They:
//!
//! 1. Skip `window_frame_create` → no CSD chrome painted into the buffer (fixed
//!    content size, e.g. flower 200×200).
//! 2. Negotiate **ClientSide** decorations when policy allows → host borderless
//!    (no AppKit titlebar), matching a floating square on weston.
//! 3. On `BTN_LEFT` / touch-down call `xdg_toplevel.move(seat, serial)` (see
//!    upstream `clients/flower.c` `button_handler`, `clients/window.c`
//!    `window_move`). Framed clients do the same from
//!    `FRAME_STATUS_MOVE` on the painted titlebar.
//!
//! Wawona must answer (3) with `WindowMoveRequested` → host
//! `performWindowDragWithEvent`, never `movableByWindowBackground` or
//! mouseDown-initiated whole-surface drag. Clients that never call move
//! (smoke, simple-shm) are not content-draggable on Linux either. Super+drag
//! / compositor bindings only.
//!
//! ## Policy
//!
//! Decided by protocol negotiation and per-machine policy only, never by app_id:
//!
//! - `ForceServer` → always `Mode::ServerSide`.
//! - `PreferServer` / `PreferClient` → an explicit client `set_mode` wins; the
//!   policy only picks the default for a client that has no preference
//!   (no request yet, or `unset_mode`).
//! - A client that never binds a decoration manager draws its own frame, as on
//!   any other compositor.

use wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::{
    self, Mode, ZxdgToplevelDecorationV1,
};
use wayland_server::Resource;

use crate::core::state::{CompositorState, DecorationPolicy};
use crate::core::window::DecorationMode;
use smithay::wayland::shell::xdg::ToplevelSurface;
use std::collections::HashMap;

/// Nested compositor process (weston/niri), not weston-terminal or toys.
pub fn is_nested_compositor_app_id(app_id: &str) -> bool {
    let id = app_id.trim();
    if id.is_empty() {
        return false;
    }
    let lower = id.to_ascii_lowercase();
    lower == "weston"
        || lower == "org.freedesktop.weston"
        || lower == "niri"
        || lower.starts_with("niri.")
}

/// Nested Weston compositor only. Not niri, not weston-terminal.
pub fn is_nested_weston_compositor_app_id(app_id: &str) -> bool {
    let lower = app_id.trim().to_ascii_lowercase();
    lower == "weston" || lower == "org.freedesktop.weston"
}

/// Weston wayland-backend never sends `xdg_toplevel.set_app_id`. The nested
/// window title is `Weston Compositor - <output>` (`WINDOW_TITLE` in
/// `libweston/backend-wayland/wayland.c`).
pub fn is_nested_weston_compositor(app_id: &str, title: &str) -> bool {
    if is_nested_weston_compositor_app_id(app_id) {
        return true;
    }
    let t = title.trim().to_ascii_lowercase();
    t == "weston compositor" || t.starts_with("weston compositor -")
}

/// Loose tolerance for “is this commit related to the last configure?” checks
/// (CSD chrome / geometry insets). **Not** used to drive host window sizing -
/// see [`committed_size_authorizes_host_sync`] (#111).
pub const COMMIT_SIZE_TOLERANCE: i32 = 64;

/// Strict tolerance when adopting a commit as the host window’s size.
/// Near-miss accepts (tens of px) during live host resize let nested
/// compositors (niri/weston) yank `window.width` backward and flash the
/// framebuffer between before/after sizes (#111).
pub const HOST_SYNC_SIZE_TOLERANCE: i32 = 1;

/// Whether a client-committed buffer size satisfies the compositor's last
/// configure expectation (loose).
///
/// First-commit trust (see `shell_handler::new_toplevel`, which sends a 0x0
/// initial configure) means a commit with no known expectation is always the
/// client's own preferred size, and is accepted. After that, a commit is
/// accepted when it is within [`COMMIT_SIZE_TOLERANCE`] of the configured
/// size. There is deliberately no per-app allowlist here.
pub fn committed_size_matches_expected(
    committed_w: i32,
    committed_h: i32,
    expected_toplevel: Option<(i32, i32)>,
) -> bool {
    if committed_w <= 0 || committed_h <= 0 {
        return false;
    }
    match expected_toplevel {
        Some((expected_w, expected_h)) if expected_w > 0 && expected_h > 0 => {
            (committed_w - expected_w).abs() <= COMMIT_SIZE_TOLERANCE
                && (committed_h - expected_h).abs() <= COMMIT_SIZE_TOLERANCE
        }
        // No (or zero) configured size: the client is choosing freely.
        _ => true,
    }
}

/// Whether a commit may update the core/host window size.
///
/// When the compositor has advertised a positive toplevel size (host live
/// resize, etc.), only near-exact commits may move `window.width/height`.
/// Loose [`COMMIT_SIZE_TOLERANCE`] matching is intentionally **not** used
/// here. It caused nested niri/weston framebuffer ping-pong (#111).
pub fn committed_size_authorizes_host_sync(
    committed_w: i32,
    committed_h: i32,
    expected_toplevel: Option<(i32, i32)>,
) -> bool {
    if committed_w <= 0 || committed_h <= 0 {
        return false;
    }
    match expected_toplevel {
        Some((expected_w, expected_h)) if expected_w > 0 && expected_h > 0 => {
            (committed_w - expected_w).abs() <= HOST_SYNC_SIZE_TOLERANCE
                && (committed_h - expected_h).abs() <= HOST_SYNC_SIZE_TOLERANCE
        }
        _ => true,
    }
}

/// Weston demo clients that paint an in-buffer border even when SSD is negotiated.
pub fn is_weston_terminal_app_id(app_id: &str) -> bool {
    app_id.contains("wayland-terminal") || app_id.contains("weston-terminal")
}

/// Whether presentation may clip the buffer to `set_window_geometry`.
///
/// Client-side mode shows the full committed surface, including shadows and
/// transparent margins. Window geometry stays the logical window. Server-side
/// mode may clip leftover client chrome. Decoration policy by itself is not a
/// clip instruction.
pub fn should_crop_buffer_to_window_geometry(
    _policy: DecorationPolicy,
    decoration_mode: DecorationMode,
) -> bool {
    matches!(decoration_mode, DecorationMode::ServerSide)
}

/// Edge offsets from the committed surface extent to logical window geometry.
///
/// Coordinates are surface-local. A negative geometry origin is a negative
/// left or top offset. This is not a crop.
pub struct WindowGeometryEdges {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

pub fn window_geometry_edges(
    surface_width: i32,
    surface_height: i32,
    geometry: (i32, i32, i32, i32),
) -> Option<WindowGeometryEdges> {
    let (x, y, width, height) = geometry;
    if surface_width <= 0 || surface_height <= 0 || width <= 0 || height <= 0 {
        return None;
    }
    Some(WindowGeometryEdges {
        left: x,
        top: y,
        right: surface_width.saturating_sub(x.saturating_add(width)),
        bottom: surface_height.saturating_sub(y.saturating_add(height)),
    })
}

fn geometry_intersects_buffer(
    gx: i32,
    gy: i32,
    gw: i32,
    gh: i32,
    buf_w: i32,
    buf_h: i32,
) -> Option<(i32, i32, i32, i32)> {
    if gw <= 0 || gh <= 0 || buf_w <= 0 || buf_h <= 0 {
        return None;
    }
    let geom_x2 = gx.saturating_add(gw);
    let geom_y2 = gy.saturating_add(gh);
    let inter_x1 = gx.max(0);
    let inter_y1 = gy.max(0);
    let inter_x2 = geom_x2.min(buf_w);
    let inter_y2 = geom_y2.min(buf_h);
    let inter_w = (inter_x2 - inter_x1).max(0);
    let inter_h = (inter_y2 - inter_y1).max(0);
    if inter_w > 0 && inter_h > 0 {
        Some((inter_x1, inter_y1, inter_w, inter_h))
    } else {
        None
    }
}

fn geometry_covers_full_buffer(gx: i32, gy: i32, gw: i32, gh: i32, buf_w: i32, buf_h: i32) -> bool {
    gx <= 0 && gy <= 0 && gw >= buf_w && gh >= buf_h
}

/// Resolve the buffer region that should be visible to the user.
///
/// Only the client's own `xdg_surface.set_window_geometry` is trusted; there
/// is no guessed inset for clients that keep painting CSD chrome under Force
/// SSD (the old 5px inset produced content/window misalignment and cursor
/// offset for every client that did not match the guess).
pub fn resolve_window_content_geometry(
    policy: DecorationPolicy,
    _app_id: &str,
    decoration_mode: DecorationMode,
    surface_width: i32,
    surface_height: i32,
    xdg_geometry: Option<(i32, i32, i32, i32)>,
) -> Option<(i32, i32, i32, i32)> {
    if !should_crop_buffer_to_window_geometry(policy, decoration_mode) {
        return None;
    }

    let candidate = xdg_geometry
        .filter(|(_, _, gw, gh)| *gw > 0 && *gh > 0)
        // A geometry covering the whole buffer needs no crop.
        .filter(|(gx, gy, gw, gh)| {
            !geometry_covers_full_buffer(*gx, *gy, *gw, *gh, surface_width, surface_height)
        });

    candidate.and_then(|(gx, gy, gw, gh)| {
        geometry_intersects_buffer(gx, gy, gw, gh, surface_width, surface_height)
    })
}

/// Decoration mode for one window from its policy and the client request
/// (`None` = no preference, i.e. not yet requested or `unset_mode`). Shared by
/// `zxdg_toplevel_decoration_v1` and `org_kde_kwin_server_decoration`.
pub fn negotiate_decoration_mode(policy: DecorationPolicy, requested: Option<Mode>) -> Mode {
    match (policy, requested) {
        (DecorationPolicy::ForceServer, _) => Mode::ServerSide,
        (_, Some(mode)) => mode,
        (DecorationPolicy::PreferClient, None) => Mode::ClientSide,
        (DecorationPolicy::PreferServer, None) => Mode::ServerSide,
    }
}

pub fn preferred_xdg_decoration_mode(state: &CompositorState, window_id: u32) -> Mode {
    // Force SSD per-machine (#120): resolve against this window's client policy.
    negotiate_decoration_mode(state.window_decoration_policy(window_id), None)
}

pub fn decoration_mode_from_xdg(mode: Mode) -> DecorationMode {
    match mode {
        Mode::ServerSide => DecorationMode::ServerSide,
        Mode::ClientSide => DecorationMode::ClientSide,
        _ => DecorationMode::ClientSide,
    }
}

pub fn window_id_for_toplevel(state: &CompositorState, toplevel: &ToplevelSurface) -> Option<u32> {
    state
        .xdg_toplevel_key_for_surface(toplevel)
        .and_then(|key| state.xdg.toplevels.get(&key).map(|tl| tl.window_id))
}

/// Data stored with each toplevel decoration (FFI + KDE fallback bookkeeping).
#[derive(Debug, Clone)]
pub struct ToplevelDecorationData {
    pub window_id: u32,
    pub mode: Mode,
    pub resource: Option<ZxdgToplevelDecorationV1>,
    pub kde_resource: Option<
        crate::core::wayland::protocol::server::org_kde_kwin_server_decoration::org_kde_kwin_server_decoration::OrgKdeKwinServerDecoration,
    >,
}

impl ToplevelDecorationData {
    pub fn new(window_id: u32, resource: Option<ZxdgToplevelDecorationV1>) -> Self {
        Self {
            window_id,
            mode: Mode::ClientSide,
            resource,
            kde_resource: None,
        }
    }

    pub fn new_kde(
        window_id: u32,
        resource: crate::core::wayland::protocol::server::org_kde_kwin_server_decoration::org_kde_kwin_server_decoration::OrgKdeKwinServerDecoration,
    ) -> Self {
        Self {
            window_id,
            mode: Mode::ClientSide,
            resource: None,
            kde_resource: Some(resource),
        }
    }
}

unsafe impl Send for ToplevelDecorationData {}
unsafe impl Sync for ToplevelDecorationData {}

#[derive(Debug, Default)]
pub struct DecorationState {
    pub decorations: HashMap<(wayland_server::backend::ClientId, u32), ToplevelDecorationData>,
}

impl CompositorState {
    pub(crate) fn track_xdg_decoration(
        &mut self,
        client_id: wayland_server::backend::ClientId,
        decoration: &ZxdgToplevelDecorationV1,
        window_id: u32,
    ) {
        let data = ToplevelDecorationData::new(window_id, Some(decoration.clone()));
        self.xdg
            .decoration
            .decorations
            .insert((client_id, decoration.id().protocol_id()), data);
    }

    /// Publish the decoration mode that became current on this commit.
    ///
    /// Call only after Smithay's post-commit hook has copied the acked
    /// configure into `ToplevelSurface::current_state`. This does not send
    /// another configure.
    pub(crate) fn publish_committed_decoration_mode(&mut self, window_id: u32, preferred: Mode) {
        let new_mode = decoration_mode_from_xdg(preferred);
        let changed = if let Some(window) = self.get_window(window_id) {
            let mut window = window.write().unwrap();
            let changed = window.decoration_mode != new_mode;
            if changed {
                window.decoration_mode = new_mode;
            }
            changed
        } else {
            false
        };

        if changed {
            self.pending_compositor_events.push(
                crate::core::compositor::CompositorEvent::DecorationModeChanged {
                    window_id,
                    mode: new_mode,
                },
            );
        }
    }

    pub(crate) fn clear_decoration_destroy_pending(&mut self, window_id: u32) {
        for toplevel in self.xdg.toplevels.values_mut() {
            if toplevel.window_id == window_id {
                toplevel.decoration_destroy_pending = false;
                toplevel.decoration_object_gone = false;
            }
        }
    }

    /// Apply decoration state that became effective on this `wl_surface.commit`.
    pub(crate) fn commit_decoration_mode(
        &mut self,
        wl_surface: &wayland_server::protocol::wl_surface::WlSurface,
    ) {
        let Some((client_id, toplevel_id)) = self.xdg_toplevel_key_for_wl_surface(wl_surface) else {
            return;
        };
        let Some(toplevel) = self.xdg.toplevels.get(&(client_id, toplevel_id)) else {
            return;
        };
        let window_id = toplevel.window_id;
        let destroy_pending = toplevel.decoration_destroy_pending;
        let decoration_gone = toplevel.decoration_object_gone;
        let surface = toplevel.toplevel_surface.clone();
        if destroy_pending || decoration_gone {
            // Destroy switches to client-side decorations at the next commit,
            // unless a new decoration object was created first. Smithay keeps
            // the previous mode in current state, so later commits must not
            // restore it while no decoration object exists.
            if destroy_pending {
                for toplevel in self.xdg.toplevels.values_mut() {
                    if toplevel.window_id == window_id {
                        toplevel.decoration_destroy_pending = false;
                        toplevel.decoration_object_gone = true;
                    }
                }
            }
            self.publish_committed_decoration_mode(window_id, Mode::ClientSide);
            return;
        }
        let Some(surface) = surface else {
            return;
        };
        if let Some(mode) = surface.current_state().decoration_mode {
            self.publish_committed_decoration_mode(window_id, mode);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_mode_is_not_the_pending_configure() {
        // A configure may name server-side decorations while the window still
        // shows the previously committed client-side mode.
        let pending = Mode::ServerSide;
        let committed = DecorationMode::ClientSide;
        assert_ne!(decoration_mode_from_xdg(pending), committed);
        assert_eq!(
            decoration_mode_from_xdg(Mode::ClientSide),
            DecorationMode::ClientSide
        );
    }

    #[test]
    fn negotiation_follows_policy_and_request_not_app_id() {
        use DecorationPolicy::*;
        assert_eq!(
            negotiate_decoration_mode(ForceServer, None),
            Mode::ServerSide
        );
        assert_eq!(
            negotiate_decoration_mode(ForceServer, Some(Mode::ClientSide)),
            Mode::ServerSide
        );
        assert_eq!(
            negotiate_decoration_mode(PreferServer, None),
            Mode::ServerSide
        );
        assert_eq!(
            negotiate_decoration_mode(PreferServer, Some(Mode::ClientSide)),
            Mode::ClientSide
        );
        assert_eq!(
            negotiate_decoration_mode(PreferClient, None),
            Mode::ClientSide
        );
        assert_eq!(
            negotiate_decoration_mode(PreferClient, Some(Mode::ServerSide)),
            Mode::ServerSide
        );
    }
    use crate::core::compositor::CompositorConfig;
    use crate::core::window::DecorationMode;

    #[test]
    fn force_ssd_never_invents_inset_geometry() {
        // Without client-provided window geometry there is no crop, even for
        // clients historically known to paint CSD chrome under Force SSD.
        let config = CompositorConfig {
            force_ssd: true,
            ..Default::default()
        };
        let state = CompositorState::new(Some(config));
        let geom = resolve_window_content_geometry(
            state.decoration_policy,
            "org.freedesktop.weston.wayland-terminal",
            DecorationMode::ServerSide,
            800,
            600,
            None,
        );
        assert_eq!(geom, None);
    }

    #[test]
    fn force_ssd_skips_nested_weston_compositor_crop() {
        let config = CompositorConfig {
            force_ssd: true,
            ..Default::default()
        };
        let state = CompositorState::new(Some(config));
        let geom = resolve_window_content_geometry(
            state.decoration_policy,
            "weston",
            DecorationMode::ServerSide,
            800,
            600,
            None,
        );
        assert_eq!(geom, None);
    }

    #[test]
    fn nested_compositor_app_id_excludes_toys() {
        assert!(is_nested_compositor_app_id("weston"));
        assert!(is_nested_compositor_app_id("org.freedesktop.weston"));
        assert!(is_nested_compositor_app_id("niri"));
        assert!(is_nested_compositor_app_id("niri.desktop"));
        assert!(!is_nested_compositor_app_id(
            "org.freedesktop.weston.wayland-terminal"
        ));
        assert!(!is_nested_compositor_app_id("weston-terminal"));
        assert!(!is_nested_compositor_app_id("weston-flower"));
        assert!(!is_nested_compositor_app_id(""));
        assert!(is_nested_weston_compositor_app_id("weston"));
        assert!(!is_nested_weston_compositor_app_id("niri"));
        assert!(is_nested_weston_compositor(
            "",
            "Weston Compositor - wayland0"
        ));
        assert!(is_nested_weston_compositor("", "Weston Compositor"));
        assert!(!is_nested_weston_compositor("", "Weston Terminal"));
        assert!(!is_nested_weston_compositor("niri", "niri"));
        assert!(!is_nested_weston_compositor("", ""));
        // Apple Metal present: Wayland SHM row0=top needs V remap for all
        // clients except nested weston (gl-renderer already Y-corrected).
        assert!(
            !is_nested_weston_compositor(
                "org.freedesktop.weston.wayland-terminal",
                "Weston Terminal"
            ),
            "weston-terminal must get Metal V remap (not nested compositor)"
        );
        assert!(
            is_nested_weston_compositor("weston", "Weston Compositor - wayland0"),
            "nested weston must skip host V remap"
        );
    }

    #[test]
    fn force_ssd_uses_client_geometry_when_inset() {
        let config = CompositorConfig {
            force_ssd: true,
            ..Default::default()
        };
        let state = CompositorState::new(Some(config));
        let geom = resolve_window_content_geometry(
            state.decoration_policy,
            "org.freedesktop.weston.wayland-terminal",
            DecorationMode::ServerSide,
            800,
            600,
            Some((10, 8, 780, 584)),
        );
        assert_eq!(geom, Some((10, 8, 780, 584)));
    }

    #[test]
    fn csd_with_inset_geometry_keeps_the_full_buffer() {
        // Window geometry is the logical window. Client-side shadows and
        // transparent margins stay in the presented surface.
        let state = CompositorState::new(None);
        let geom = resolve_window_content_geometry(
            state.decoration_policy,
            "org.gtk.Demo",
            DecorationMode::ClientSide,
            400,
            300,
            Some((12, 28, 360, 250)),
        );
        assert_eq!(geom, None);
        let edges = window_geometry_edges(400, 300, (12, 28, 360, 250)).unwrap();
        assert_eq!(
            (edges.left, edges.top, edges.right, edges.bottom),
            (12, 28, 28, 22)
        );
        let negative = window_geometry_edges(100, 80, (-4, 6, 90, 70)).unwrap();
        assert_eq!(
            (negative.left, negative.top, negative.right, negative.bottom),
            (-4, 6, 14, 4)
        );
    }

    #[test]
    fn force_server_policy_does_not_crop_a_client_side_mode() {
        let policy = CompositorState::new(Some(CompositorConfig {
            force_ssd: true,
            ..Default::default()
        }))
        .decoration_policy;
        assert!(!should_crop_buffer_to_window_geometry(
            policy,
            DecorationMode::ClientSide
        ));
        assert!(resolve_window_content_geometry(
            policy,
            "org.gtk.Demo",
            DecorationMode::ClientSide,
            400,
            300,
            Some((0, 0, 360, 250)),
        )
        .is_none());
    }

    #[test]
    fn csd_mode_without_geometry_keeps_full_buffer() {
        let state = CompositorState::new(None);
        let geom = resolve_window_content_geometry(
            state.decoration_policy,
            "org.freedesktop.weston.wayland-terminal",
            DecorationMode::ClientSide,
            800,
            600,
            None,
        );
        assert_eq!(geom, None);
    }

    #[test]
    fn committed_size_matching_is_app_id_agnostic() {
        // No configured expectation: the client picks its own size.
        assert!(committed_size_matches_expected(200, 200, None));
        assert!(committed_size_matches_expected(200, 200, Some((0, 0))));
        // Within tolerance of the configured size.
        assert!(committed_size_matches_expected(800, 570, Some((800, 600))));
        // Far from the configured size: not a match, regardless of app id.
        assert!(!committed_size_matches_expected(
            200,
            200,
            Some((1680, 1050))
        ));
        // Degenerate commits never match.
        assert!(!committed_size_matches_expected(0, 200, None));
    }

    #[test]
    fn host_sync_rejects_near_miss_during_configured_resize() {
        // #111: loose CSD tolerance must not authorize host size rollback.
        assert!(committed_size_matches_expected(870, 600, Some((900, 600))));
        assert!(!committed_size_authorizes_host_sync(
            870,
            600,
            Some((900, 600))
        ));
        assert!(committed_size_authorizes_host_sync(
            900,
            600,
            Some((900, 600))
        ));
        assert!(committed_size_authorizes_host_sync(200, 200, None));
    }

    #[test]
    fn no_guessed_inset_without_client_geometry() {
        // Force SSD without client-provided window geometry must not invent
        // a crop (the old 5px inset hack).
        assert!(resolve_window_content_geometry(
            CompositorState::new(Some(CompositorConfig {
                force_ssd: true,
                ..Default::default()
            }))
            .decoration_policy,
            "org.freedesktop.weston.wayland-smoke",
            DecorationMode::ClientSide,
            200,
            200,
            None,
        )
        .is_none());
    }
}
