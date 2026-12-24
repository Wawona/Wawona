//! Global compositor state.
//!
//! This module contains the `CompositorState` struct which holds all the
//! "business logic" state of the compositor, separate from the Wayland
//! protocol mechanics or the platform UI.
//!
//! The state is designed to be:
//! - Thread-safe (accessed via Arc<RwLock<CompositorState>>)
//! - Serializable for debugging
//! - Decoupled from Wayland protocol types where possible

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::core::input::keyboard::KeyboardState;
use crate::core::input::pointer::PointerState;
use crate::core::input::touch::TouchState;
use crate::core::wayland::ext::pointer_gestures::PointerGesturesState;

use wayland_server::Resource;

use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use wayland_server::protocol::wl_callback::WlCallback;

use crate::core::surface::Surface;
use crate::core::window::focus::FocusManager;
use crate::core::window::tree::WindowTree;
use crate::core::window::{DecorationMode, Window};

use crate::core::compositor::CompositorEvent;

use crate::core::wayland::protocol::server::xdg::shell::server::{
    xdg_popup, xdg_surface, xdg_toplevel, xdg_wm_base,
};

use crate::core::wayland::ext::fractional_scale::FractionalScaleState;
use crate::core::wayland::ext::pointer_constraints::PointerConstraintsState;
use crate::core::wayland::ext::relative_pointer::RelativePointerState;
use crate::core::wayland::ext::viewporter::{ViewportData, ViewporterState};
use crate::core::wayland::wlr::export_dmabuf::{DmabufExportFrame, ExportDmabufState};

use crate::core::wayland::ext::idle_inhibit::IdleInhibitState;
use crate::core::wayland::ext::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState;
use crate::core::wayland::ext::linux_dmabuf::LinuxDmabufState;
use crate::core::wayland::ext::presentation_time::PresentationState;

use crate::core::wayland::xdg::xdg_activation::ActivationState;
use crate::core::wayland::xdg::xdg_foreign::WawonaForeignTracking;

use crate::core::render::damage::SceneDamage;
use crate::core::render::node::SceneNode;
use crate::core::render::scene::Scene;
use crate::core::wayland::xdg::decoration::DecorationState;
use crate::core::wayland::xdg::xdg_output::XdgOutputState;
use crate::ffi::types::ContentRect;

use crate::core::wayland::wlr::data_control::DataControlState;
use crate::core::wayland::wlr::screencopy::PendingScreencopy;

use crate::core::wayland::policy::{resolve_profile, ProtocolProfile};
use crate::core::wayland::wlr::virtual_keyboard::VirtualKeyboardState;
use crate::core::wayland::wlr::virtual_pointer::VirtualPointerState;

#[cfg(feature = "desktop-protocols")]
use crate::core::wayland::ext::drm_lease::DrmLeaseState;
#[cfg(feature = "desktop-protocols")]
use crate::core::wayland::ext::linux_drm_syncobj::SyncObjState;

use crate::core::traits::ProtocolState;

/// Runtime-owned Smithay protocol state wired into compositor lifecycle.
///
/// This is the runtime boundary used to ensure protocol globals are owned by
/// Smithay state objects rather than compile-only probes.
pub struct SmithayRuntimeState {
    /// Display handle captured at global registration; needed by seat focus
    /// callbacks (data-device/selection focus) that fire outside dispatch.
    pub display_handle: Option<wayland_server::DisplayHandle>,
    pub compositor: Option<smithay::wayland::compositor::CompositorState>,
    pub xdg_shell: Option<smithay::wayland::shell::xdg::XdgShellState>,
    pub shm: Option<smithay::wayland::shm::ShmState>,
    pub output_manager: Option<smithay::wayland::output::OutputManagerState>,
    pub smithay_outputs: Vec<smithay::output::Output>,
    pub seat_state: Option<smithay::input::SeatState<crate::core::state::CompositorState>>,
    pub seat: Option<smithay::input::Seat<crate::core::state::CompositorState>>,
    pub data_device: Option<smithay::wayland::selection::data_device::DataDeviceState>,
    pub primary_selection:
        Option<smithay::wayland::selection::primary_selection::PrimarySelectionState>,
    pub xdg_decoration: Option<smithay::wayland::shell::xdg::decoration::XdgDecorationState>,
    pub xdg_foreign: Option<smithay::wayland::xdg_foreign::XdgForeignState>,
    pub xdg_activation: Option<smithay::wayland::xdg_activation::XdgActivationState>,
    pub xdg_dialog: Option<smithay::wayland::shell::xdg::dialog::XdgDialogState>,
    pub xdg_system_bell: Option<smithay::wayland::xdg_system_bell::XdgSystemBellState>,
    pub xdg_toplevel_icon: Option<smithay::wayland::xdg_toplevel_icon::XdgToplevelIconManager>,
    pub xdg_toplevel_tag: Option<smithay::wayland::xdg_toplevel_tag::XdgToplevelTagManager>,
    pub text_input: Option<smithay::wayland::text_input::TextInputManagerState>,
    pub input_method: Option<smithay::wayland::input_method::InputMethodManagerState>,
    pub virtual_keyboard: Option<smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState>,
    pub layer_shell: Option<smithay::wayland::shell::wlr_layer::WlrLayerShellState>,
    pub client_compositor_state: smithay::wayland::compositor::CompositorClientState,
    pub core_shell_initialized: bool,
    pub extension_wlr_initialized: bool,
}

impl Default for SmithayRuntimeState {
    fn default() -> Self {
        Self {
            display_handle: None,
            compositor: None,
            xdg_shell: None,
            shm: None,
            output_manager: None,
            smithay_outputs: Vec::new(),
            seat_state: None,
            seat: None,
            data_device: None,
            primary_selection: None,
            xdg_decoration: None,
            xdg_foreign: None,
            xdg_activation: None,
            xdg_dialog: None,
            xdg_system_bell: None,
            xdg_toplevel_icon: None,
            xdg_toplevel_tag: None,
            text_input: None,
            input_method: None,
            virtual_keyboard: None,
            layer_shell: None,
            client_compositor_state: smithay::wayland::compositor::CompositorClientState::default(),
            core_shell_initialized: false,
            extension_wlr_initialized: false,
        }
    }
}

// Sub-modules containing extracted CompositorState impl blocks
mod host_lock;
mod input;
pub mod pointer_focus;
pub mod popup_grab;
mod scene;
mod surfaces;
mod windows;

// ============================================================================
// Subsurface State
// ============================================================================

/// Subsurface tracking information
#[derive(Debug, Clone)]
pub struct SubsurfaceState {
    /// Surface ID of the subsurface
    pub surface_id: u32,
    /// Parent surface ID
    pub parent_id: u32,
    /// Position relative to parent
    pub position: (i32, i32),
    /// Pending position (`wl_subsurface.set_position`, before the parent commits)
    pub pending_position: (i32, i32),
    /// Position captured by the parent's `wl_surface.commit`, applied when
    /// the parent's state is applied (later, for a synchronized parent)
    pub committed_position: (i32, i32),
    /// Whether in synchronized mode
    pub sync: bool,
    /// Z-order relative to siblings (higher = on top)
    pub z_order: i32,
}

// ============================================================================
// SHM Pool State (for buffer pixel access)
// ============================================================================

use wawona_portable_io::{AsFd, AsRawFd, OwnedFd};

/// Shared memory pool for SHM buffer pixel data
pub struct ShmPool {
    /// File descriptor for the pool (owned - keeps fd alive!)
    pub fd: OwnedFd,
    /// Size of the pool in bytes
    pub size: usize,
    /// mmap'd data pointer (None until first access)
    pub data: Option<*mut u8>,
}

impl ShmPool {
    /// Create a new SHM pool from file descriptor
    pub fn new(fd: OwnedFd, size: i32) -> Self {
        Self {
            fd, // Store the OwnedFd directly to keep it alive
            size: size as usize,
            data: None,
        }
    }

    /// mmap the pool and return pointer to data
    pub fn map(&mut self) -> Option<*mut u8> {
        if self.data.is_some() {
            return self.data;
        }

        // SAFETY: map the pool descriptor (read+write for compositor read and screencopy write)
        unsafe {
            match wawona_portable_io::map_shared(self.fd.as_fd(), self.size, 0) {
                Ok(ptr) => {
                    self.data = Some(ptr);
                    self.data
                }
                Err(_) => {
                    tracing::error!(
                        "Failed to mmap SHM pool (fd={}, size={})",
                        self.fd.as_raw_fd(),
                        self.size
                    );
                    None
                }
            }
        }
    }

    /// Resize the pool
    pub fn resize(&mut self, new_size: i32) {
        let new_size = new_size as usize;
        if new_size == self.size {
            return;
        }

        // If already mapped, we need to unmap and remap at the new size
        if let Some(ptr) = self.data {
            unsafe {
                let _ = wawona_portable_io::unmap_shared(ptr, self.size);
            }
            self.data = None;
        }

        self.size = new_size;

        // We don't mmap immediately here, it will be mapped on the next map() call
        // which usually happens when the compositor tries to access pixels.
        tracing::debug!("Resized SHM pool to {} bytes", self.size);
    }
}

impl Drop for ShmPool {
    fn drop(&mut self) {
        if let Some(ptr) = self.data {
            unsafe {
                let _ = wawona_portable_io::unmap_shared(ptr, self.size);
            }
        }
    }
}

// Safety: ShmPool manages an mmap region. We wrap access with RwLock in state.
unsafe impl Send for ShmPool {}
unsafe impl Sync for ShmPool {}

// ============================================================================
// Layer Shell State
// ============================================================================

/// Layer surface state (wlr-layer-shell-unstable-v1). Smithay owns the
/// protocol object; this mirror holds the committed layout request and the
/// arranged geometry.
#[derive(Debug, Clone)]
pub struct LayerSurface {
    /// Associated surface ID
    pub surface_id: u32,
    /// Associated output ID
    pub output_id: u32,
    /// Layer (background, bottom, top, overlay)
    pub layer: u32,
    /// Namespace
    pub namespace: String,
    /// Anchor edges
    pub anchor: u32,
    /// Margin (top, right, bottom, left)
    pub margin: (i32, i32, i32, i32),
    /// Exclusive zone (-1: ignore other zones, 0: none)
    pub exclusive_zone: i32,
    /// Keyboard interactivity
    pub interactivity: u32,
    /// Size the client requested with `set_size`
    pub requested: (u32, u32),
    /// Arranged (configured) width
    pub width: u32,
    /// Arranged (configured) height
    pub height: u32,
    /// Arranged X position
    pub x: i32,
    /// Arranged Y position
    pub y: i32,
    /// Position pinned by a host/test placement hook
    pub position_override: Option<(i32, i32)>,
    /// The initial commit has been processed
    pub initialized: bool,
    /// A buffer is attached
    pub mapped: bool,
    /// Smithay layer surface handle
    pub handle: Option<smithay::wayland::shell::wlr_layer::LayerSurface>,
}

impl LayerSurface {
    pub fn new(surface_id: u32, output_id: u32, layer: u32, namespace: String) -> Self {
        Self {
            surface_id,
            output_id,
            layer,
            namespace,
            anchor: 0,
            margin: (0, 0, 0, 0),
            exclusive_zone: 0,
            interactivity: 0,
            requested: (0, 0),
            width: 0,
            height: 0,
            x: 0,
            y: 0,
            position_override: None,
            initialized: false,
            mapped: false,
            handle: None,
        }
    }
}

// ============================================================================
// XDG Shell Data Types
// ============================================================================

/// Data stored with each xdg_surface
#[derive(Debug, Clone)]
pub struct XdgSurfaceData {
    /// The underlying wl_surface ID
    pub surface_id: u32,
    /// Associated window ID (if toplevel)
    pub window_id: Option<u32>,
    /// Serial number for configuration
    pub pending_serial: u32,
    /// Configure serials sent to the client and not yet acknowledged.
    pub pending_serials: Vec<u32>,
    /// Most recently acknowledged configure serial.
    pub last_acked_serial: u32,
    /// Whether initial configure was acked
    pub configured: bool,
    /// The actual protocol resource
    pub resource: Option<xdg_surface::XdgSurface>,
    /// Associated zxdg_surface_v6 resource (if v6 surface)
    pub v6_resource:
        Option<crate::core::wayland::xdg::v6::protocol::zxdg_surface_v6::ZxdgSurfaceV6>,
    /// Window geometry from set_window_geometry (content rect for CSD); (x, y, width, height)
    pub geometry: Option<(i32, i32, i32, i32)>,
}

impl XdgSurfaceData {
    pub fn new(surface_id: u32) -> Self {
        Self {
            surface_id,
            window_id: None,
            pending_serial: 0,
            pending_serials: Vec::new(),
            last_acked_serial: 0,
            configured: false,
            resource: None,
            v6_resource: None,
            geometry: None,
        }
    }
}

unsafe impl Send for XdgSurfaceData {}
unsafe impl Sync for XdgSurfaceData {}

/// Data stored with each xdg_toplevel
#[derive(Debug, Clone)]
pub struct XdgToplevelData {
    /// Associated window ID
    pub window_id: u32,
    /// Associated wl_surface ID
    pub surface_id: u32,
    /// Associated XDG surface protocol ID
    pub xdg_surface_id: u32,
    /// Title
    pub title: String,
    /// App ID
    pub app_id: String,
    /// Parent toplevel (if any)
    pub parent: Option<u32>,
    /// Current width
    pub width: u32,
    /// Current height
    pub height: u32,
    /// Minimum size constraints (0 means no minimum)
    pub min_width: i32,
    pub min_height: i32,
    /// Maximum size constraints (0 means no maximum)
    pub max_width: i32,
    pub max_height: i32,
    /// Saved geometry before maximize/fullscreen (x, y, width, height)
    pub saved_geometry: Option<(i32, i32, u32, u32)>,
    /// Pending configure serial
    pub pending_serial: u32,
    /// Most recently acknowledged configure serial.
    pub last_acked_serial: u32,
    /// Activation state
    pub activated: bool,
    /// If the window is currently maximized
    pub maximized: bool,
    /// If the window is currently fullscreen
    pub fullscreen: bool,
    /// Pending maximized state
    pub pending_maximized: bool,
    /// Pending fullscreen state
    pub pending_fullscreen: bool,
    /// The actual protocol resource
    pub resource: Option<xdg_toplevel::XdgToplevel>,
    /// Associated zxdg_toplevel_v6 resource (if v6 toplevel)
    pub v6_resource:
        Option<crate::core::wayland::xdg::v6::protocol::zxdg_toplevel_v6::ZxdgToplevelV6>,
    /// Smithay's `ToplevelSurface` wrapper (owns configure/serial machinery).
    /// Populated when xdg-shell is driven by smithay's `delegate_xdg_shell!`.
    pub toplevel_surface: Option<smithay::wayland::shell::xdg::ToplevelSurface>,
    /// Latest host-requested (width, height) while `xdg_surface` still has an unacked
    /// configure. Coalesces macOS live-resize storms so clients are not flooded with
    /// serials before they can ack (avoids SHM buffer exhaustion in nested compositors).
    pub deferred_configure_size: Option<(u32, u32)>,
    /// Interactive resize in progress (host SSD live-resize or CSD `xdg_toplevel.resize`
    /// grab). Mirrored into `xdg_toplevel.state.resizing` on every configure.
    pub interactive_resize: bool,
    /// `zxdg_toplevel_decoration_v1.destroy` was received and no replacement
    /// decoration has been created. The next surface commit switches to
    /// client-side decorations.
    pub decoration_destroy_pending: bool,
    /// The decoration object was destroyed and no replacement exists.
    /// Later commits must stay client-side instead of restoring the last
    /// Smithay decoration mode.
    pub decoration_object_gone: bool,
}

impl XdgToplevelData {
    pub fn new(window_id: u32, surface_id: u32, xdg_surface_id: u32) -> Self {
        Self {
            window_id,
            surface_id,
            xdg_surface_id,
            title: String::new(),
            app_id: String::new(),
            parent: None,
            width: 0,
            height: 0,
            min_width: 0,
            min_height: 0,
            max_width: 0,
            max_height: 0,
            saved_geometry: None,
            pending_serial: 0,
            last_acked_serial: 0,
            activated: false,
            maximized: false,
            fullscreen: false,
            pending_maximized: false,
            pending_fullscreen: false,
            resource: None,
            v6_resource: None,
            toplevel_surface: None,
            deferred_configure_size: None,
            interactive_resize: false,
            decoration_destroy_pending: false,
            decoration_object_gone: false,
        }
    }

    /// Clamp a proposed size to the client's min/max constraints.
    /// Returns the clamped (width, height).
    pub fn clamp_size(&self, width: u32, height: u32) -> (u32, u32) {
        let mut w = width;
        let mut h = height;

        if self.min_width > 0 {
            w = w.max(self.min_width as u32);
        }
        if self.min_height > 0 {
            h = h.max(self.min_height as u32);
        }
        if self.max_width > 0 {
            w = w.min(self.max_width as u32);
        }
        if self.max_height > 0 {
            h = h.min(self.max_height as u32);
        }
        (w, h)
    }
}

unsafe impl Send for XdgToplevelData {}
unsafe impl Sync for XdgToplevelData {}

/// Data stored with each xdg_popup
#[derive(Debug, Clone)]
pub struct XdgPopupData {
    pub surface_id: u32,
    pub xdg_surface_id: u32,
    pub window_id: u32,
    pub parent_id: Option<u32>,
    /// Layer surface parent (`zwlr_layer_surface_v1.get_popup`)
    pub parent_surface_id: Option<u32>,
    pub geometry: (i32, i32, i32, i32), // x, y, width, height
    pub anchor_rect: (i32, i32, i32, i32),
    pub grabbed: bool,
    pub repositioned_token: Option<u32>,
    /// The actual protocol resource
    pub resource: Option<xdg_popup::XdgPopup>,
    /// Associated zxdg_popup_v6 resource (if v6 popup)
    pub v6_resource: Option<crate::core::wayland::xdg::v6::protocol::zxdg_popup_v6::ZxdgPopupV6>,
    /// Smithay's `PopupSurface` wrapper (owns configure/serial machinery).
    pub popup_surface: Option<smithay::wayland::shell::xdg::PopupSurface>,
}

unsafe impl Send for XdgPopupData {}
unsafe impl Sync for XdgPopupData {}

/// Data stored with each xdg_positioner
#[derive(Debug, Clone, Copy)]
pub struct XdgPositionerData {
    pub width: i32,
    pub height: i32,
    pub anchor_rect: (i32, i32, i32, i32),
    pub anchor: u32,                // xdg_positioner::Anchor
    pub gravity: u32,               // xdg_positioner::Gravity
    pub constraint_adjustment: u32, // xdg_positioner::ConstraintAdjustment
    pub offset: (i32, i32),
}

impl XdgPositionerData {
    /// Calculate final position relative to parent anchor rect, bounded by output_rect
    pub fn calculate_position(&self, output_rect: crate::util::geometry::Rect) -> (i32, i32) {
        let (ax, ay, aw, ah) = self.anchor_rect;
        let mut x = ax;
        let mut y = ay;

        // 1. Calculate base position from anchor
        if (self.anchor & 4) != 0 { // Left
             // x = ax
        } else if (self.anchor & 8) != 0 {
            // Right
            x += aw;
        } else {
            // Center
            x += aw / 2;
        }

        if (self.anchor & 1) != 0 { // Top
             // y = ay
        } else if (self.anchor & 2) != 0 {
            // Bottom
            y += ah;
        } else {
            // Center
            y += ah / 2;
        }

        // 2. Apply gravity and offset
        let mut px = x + self.offset.0;
        let mut py = y + self.offset.1;

        if (self.gravity & 4) != 0 {
            // Left
            px -= self.width;
        } else if (self.gravity & 8) != 0 { // Right
             // px stays
        } else {
            // Center
            px -= self.width / 2;
        }

        if (self.gravity & 1) != 0 {
            // Top
            py -= self.height;
        } else if (self.gravity & 2) != 0 { // Bottom
             // py stays
        } else {
            // Center
            py -= self.height / 2;
        }

        // 3. Apply constraint adjustments (basic Slide and Flip)
        // Adjustments: Slide X(1), Slide Y(2), Flip X(4), Flip Y(8)

        // Horizontal adjustment
        if px < output_rect.x {
            if (self.constraint_adjustment & 4) != 0 {
                // Flip X
                // Simple flip: try mirroring across anchor point
                let flipped_px = x - (px - x) - self.width;
                if flipped_px + self.width <= (output_rect.x + output_rect.width as i32) {
                    px = flipped_px;
                }
            }
            if px < output_rect.x && (self.constraint_adjustment & 1) != 0 {
                // Slide X
                px = output_rect.x;
            }
        } else if px + self.width > (output_rect.x + output_rect.width as i32) {
            if (self.constraint_adjustment & 4) != 0 {
                // Flip X
                let flipped_px = x - (px - x) - self.width;
                if flipped_px >= output_rect.x {
                    px = flipped_px;
                }
            }
            if px + self.width > (output_rect.x + output_rect.width as i32)
                && (self.constraint_adjustment & 1) != 0
            {
                // Slide X
                px = (output_rect.x + output_rect.width as i32) - self.width;
            }
        }

        // Vertical adjustment
        if py < output_rect.y {
            if (self.constraint_adjustment & 8) != 0 {
                // Flip Y
                let flipped_py = y - (py - y) - self.height;
                if flipped_py + self.height <= (output_rect.y + output_rect.height as i32) {
                    py = flipped_py;
                }
            }
            if py < output_rect.y && (self.constraint_adjustment & 2) != 0 {
                // Slide Y
                py = output_rect.y;
            }
        } else if py + self.height > (output_rect.y + output_rect.height as i32) {
            if (self.constraint_adjustment & 8) != 0 {
                // Flip Y
                let flipped_py = y - (py - y) - self.height;
                if flipped_py >= output_rect.y {
                    py = flipped_py;
                }
            }
            if py + self.height > (output_rect.y + output_rect.height as i32)
                && (self.constraint_adjustment & 2) != 0
            {
                // Slide Y
                py = (output_rect.y + output_rect.height as i32) - self.height;
            }
        }

        (px, py)
    }
}

impl Default for XdgPositionerData {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            anchor_rect: (0, 0, 0, 0),
            anchor: 0,
            gravity: 0,
            constraint_adjustment: 0,
            offset: (0, 0),
        }
    }
}

// ============================================================================
// Subcompositor Data Types
// ============================================================================

/// Per-subsurface data
#[derive(Debug, Clone)]
pub struct SubsurfaceData {
    /// The parent surface ID this subsurface is attached to
    pub parent_id: u32,
    /// Position relative to parent (pending)
    pub pending_position: (i32, i32),
    /// Position relative to parent (committed)
    pub position: (i32, i32),
    /// Whether this subsurface is in synchronized mode
    pub sync: bool,
}

impl SubsurfaceData {
    pub fn new(parent_id: u32) -> Self {
        Self {
            parent_id,
            pending_position: (0, 0),
            position: (0, 0),
            sync: true, // Default is synchronized mode
        }
    }
}

// ============================================================================
// Client State
// ============================================================================

/// Data stored with each Wayland client
#[derive(Default, Clone)]
pub struct ClientState {
    /// Client identifier
    pub id: Option<u32>,
}

impl ClientData for ClientState {
    fn initialized(&self, client_id: ClientId) {
        tracing::info!("Client initialized: {:?}", client_id);
    }

    fn disconnected(&self, client_id: ClientId, reason: DisconnectReason) {
        let reason_str = match reason {
            DisconnectReason::ConnectionClosed => "connection closed",
            DisconnectReason::ProtocolError(_) => "protocol error",
        };
        tracing::info!("Client disconnected: {:?} ({})", client_id, reason_str);
    }
}

// ============================================================================
// Output State
// ============================================================================

/// Output (display/monitor) state
#[derive(Debug, Clone)]
pub struct OutputMode {
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
    pub preferred: bool,
}

/// Output (display/monitor) state
#[derive(Debug, Clone)]
pub struct OutputState {
    /// Output identifier
    pub id: u32,
    /// Output name
    pub name: String,
    /// Description
    pub description: String,
    /// Manufacturer
    pub make: String,
    /// Model
    pub model: String,
    /// Serial number
    pub serial_number: String,
    /// Position X
    pub x: i32,
    /// Position Y
    pub y: i32,
    /// Physical width in mm
    pub physical_width: u32,
    /// Physical height in mm
    pub physical_height: u32,
    /// Current width in pixels
    pub width: u32,
    /// Current height in pixels
    pub height: u32,
    /// Refresh rate in mHz
    pub refresh: u32,
    /// Scale factor
    pub scale: f32,
    /// List of modes
    pub modes: Vec<OutputMode>,
    /// Power mode (0 = off, 1 = on)
    pub power_mode: u32,
    /// Usable area for windows (output area minus exclusive zones and safe area insets)
    pub usable_area: crate::util::geometry::Rect,
    /// Platform safe area insets (top, right, bottom, left) in pixels.
    /// On iOS these come from `safeAreaInsets` (notch, home indicator, etc.).
    /// These are treated as implicit exclusive zones for layer-shell positioning.
    pub safe_area_insets: (i32, i32, i32, i32),
}

impl OutputState {
    pub fn new(id: u32, name: String, width: u32, height: u32) -> Self {
        let mode = OutputMode {
            width,
            height,
            refresh: 60000,
            preferred: true,
        };
        Self {
            id,
            name: name.clone(),
            description: format!("Virtual Display {}", name),
            make: "Wawona".to_string(),
            model: "Virtual".to_string(),
            serial_number: format!("WAW-{}", id),
            x: 0,
            y: 0,
            // Calculate physical dimensions assuming ~96 DPI for defaults
            // 96 DPI = ~3.78 pixels/mm
            physical_width: (width as f32 / 3.78) as u32,
            physical_height: (height as f32 / 3.78) as u32,
            width,
            height,
            refresh: 60000, // 60Hz
            scale: 1.0,
            modes: vec![mode],
            power_mode: 1, // Default to ON
            usable_area: crate::util::geometry::Rect::new(0, 0, width, height),
            safe_area_insets: (0, 0, 0, 0),
        }
    }

    pub fn update(&mut self, width: u32, height: u32, scale: f32) {
        self.width = width;
        self.height = height;
        self.scale = scale;
        // 96 DPI = ~3.78 pixels/mm
        self.physical_width = (width as f32 / 3.78) as u32;
        self.physical_height = (height as f32 / 3.78) as u32;

        // Update or add mode
        if let Some(mode) = self.modes.get_mut(0) {
            mode.width = width;
            mode.height = height;
        } else {
            self.modes.push(OutputMode {
                width,
                height,
                refresh: 60000,
                preferred: true,
            });
        }
    }
}

impl Default for OutputState {
    fn default() -> Self {
        Self::new(0, "default".to_string(), 1920, 1080)
    }
}

// ============================================================================
// Seat State
// ============================================================================

// ============================================================================
// Seat Resources Tracking
// ============================================================================

use wayland_server::protocol::{wl_keyboard, wl_pointer, wl_touch};

use crate::core::wayland::protocol::server::ext::data_control::v1::server::ext_data_control_source_v1::ExtDataControlSourceV1;
use crate::core::wayland::protocol::wlroots::wlr_data_control_unstable_v1::zwlr_data_control_source_v1;

/// Abstract selection source (standard, wlr, or ext-data-control)
#[derive(Debug, Clone)]
pub enum SelectionSource {
    Wayland(wayland_server::protocol::wl_data_source::WlDataSource),
    Wlr(zwlr_data_control_source_v1::ZwlrDataControlSourceV1),
    Ext(ExtDataControlSourceV1),
}

/// Bridges the Wayland `wl_data_device` clipboard selection to/from the
/// native platform pasteboard.
///
/// Deliberately a tiny, independently-lockable struct (rather than living
/// directly on `CompositorState`) because `SelectionHandler::new_selection`
/// must read the client's offered selection data via a pipe fd, and that
/// read can only complete *after* the compositor flushes/dispatches so the
/// client actually receives the `wl_data_source.send` request. Which
/// cannot happen if we block synchronously inside the handler that's
/// running on the same dispatch turn. The read is done on a background
/// thread instead; giving it its own `Arc<RwLock<_>>` (cloned out of
/// `CompositorState` before spawning) means that thread never needs to
/// touch the much larger, contended main compositor state lock.
#[derive(Debug, Default)]
pub struct ClipboardBridge {
    /// Text pulled from a Wayland client's clipboard selection, queued for
    /// the native platform layer to push into its pasteboard. Popped (and
    /// cleared) by the native side polling via FFI.
    pub pending_from_client: Option<String>,
    /// Text most recently pushed from the native pasteboard (host copy).
    /// Served back to Wayland clients via `SelectionHandler::send_selection`
    /// when the compositor is the active selection source.
    pub outgoing_to_client: Option<String>,
}

/// How the host produced the bytes stored on one offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DndPayloadKind {
    /// Original `text/plain` bytes. Send them unchanged.
    Text,
    /// A `text/uri-list`. `text/plain` may be derived from those URIs.
    UriList,
}

/// Immutable payload and MIME list for one server drag offer.
#[derive(Debug, Clone)]
pub struct DndOffer {
    pub generation: u64,
    pub window: u64,
    pub client: Option<String>,
    pub seat: String,
    pub enter_serial: u32,
    pub offer_id: Option<u32>,
    pub mime_types: Vec<String>,
    pub payload: Option<std::sync::Arc<str>>,
    pub payload_kind: Option<DndPayloadKind>,
    /// `None` until the client accepts or rejects. `Some(false)` is a reject.
    pub accepted: Option<bool>,
    pub accepted_mime: Option<String>,
    pub action_copy: bool,
    pub created: Instant,
}

/// Bridges Drag and Drop (DnD) state from the host OS into Wayland.
/// Each offer keeps its own generation, window, client, seat, MIME list, and payload.
#[derive(Debug, Default)]
pub struct DndBridge {
    pub next_generation: u64,
    pub active_generation: Option<u64>,
    pub offers: HashMap<u64, DndOffer>,
}

/// Drop offers that were abandoned, and offers whose window or client is gone.
pub fn expire_dnd_offers(bridge: &mut DndBridge, now: Instant, max_age: std::time::Duration) {
    bridge.offers.retain(|_, offer| now.saturating_duration_since(offer.created) < max_age);
    if let Some(generation) = bridge.active_generation {
        if !bridge.offers.contains_key(&generation) {
            bridge.active_generation = None;
        }
    }
}

#[cfg(test)]
mod dnd_bridge_tests {
    use super::{expire_dnd_offers, DndBridge, DndOffer};
    use std::time::{Duration, Instant};

    fn offer(generation: u64, created: Instant) -> DndOffer {
        DndOffer {
            generation,
            window: 1,
            client: Some("client".into()),
            seat: "seat0".into(),
            enter_serial: 7,
            offer_id: Some(3),
            mime_types: vec!["text/plain".into()],
            payload: None,
            payload_kind: None,
            accepted: None,
            accepted_mime: None,
            action_copy: false,
            created,
        }
    }

    #[test]
    fn expired_offers_free_the_cap() {
        let mut bridge = DndBridge::default();
        let created = Instant::now();
        for generation in 1..=8 {
            bridge.offers.insert(generation, offer(generation, created));
        }
        bridge.active_generation = Some(8);
        expire_dnd_offers(
            &mut bridge,
            created + Duration::from_secs(40),
            Duration::from_secs(30),
        );
        assert!(bridge.offers.is_empty());
        assert!(bridge.active_generation.is_none());
    }
}

/// Collection of seat resources bound by clients.
/// Delegates to sub-state modules: KeyboardState, PointerState, TouchState.
#[derive(Debug)]
pub struct SeatState {
    /// Seat name
    pub name: String,
    /// Current clipboard selection
    pub current_selection: Option<SelectionSource>,
    /// Keyboard sub-state (focus, pressed keys, repeat cache). Smithay owns XKB.
    pub keyboard: KeyboardState,
    /// Pointer sub-state (focus, position, buttons, cursor, resources)
    pub pointer: PointerState,
    /// Touch sub-state (active points, resources)
    pub touch: TouchState,
    /// Active popup grab stack (ClientId, protocol_id)
    pub popup_grab_stack: Vec<(wayland_server::backend::ClientId, u32)>,
}

impl Clone for SeatState {
    fn clone(&self) -> Self {
        // SeatState contains non-Clone fields (Wayland resources in sub-states).
        // We create a new default SeatState preserving configuration values.
        Self::new(&self.name)
    }
}

impl Default for SeatState {
    fn default() -> Self {
        Self::new("default")
    }
}

// Backward-compatible accessors that delegate to sub-states.
// These allow existing code to access `seat.pointer_focus`, `seat.keyboards`, etc.
// without changing every call site at once.
impl SeatState {
    // -- Pointer field accessors (delegate to self.pointer) --
    pub fn get_pointer_focus(&self) -> Option<u32> {
        self.pointer.focus
    }
    pub fn set_pointer_focus(&mut self, v: Option<u32>) {
        self.pointer.focus = v;
    }

    pub fn get_pointer_x(&self) -> f64 {
        self.pointer.x
    }
    pub fn get_pointer_y(&self) -> f64 {
        self.pointer.y
    }
    pub fn set_pointer_pos(&mut self, x: f64, y: f64) {
        self.pointer.x = x;
        self.pointer.y = y;
    }

    pub fn get_pointer_button_count(&self) -> u32 {
        self.pointer.button_count
    }

    pub fn get_cursor_surface(&self) -> Option<u32> {
        self.pointer.cursor_surface
    }
    pub fn get_cursor_hotspot(&self) -> (f64, f64) {
        (self.pointer.cursor_hotspot_x, self.pointer.cursor_hotspot_y)
    }

    // -- Keyboard field accessors (delegate to self.keyboard) --
    pub fn get_keyboard_focus(&self) -> Option<u32> {
        self.keyboard.focus
    }
    pub fn set_keyboard_focus_id(&mut self, v: Option<u32>) {
        self.keyboard.focus = v;
    }
    pub fn get_pressed_keys(&self) -> &[u32] {
        &self.keyboard.pressed_keys
    }
    pub fn get_mods(&self) -> (u32, u32, u32, u32) {
        (
            self.keyboard.mods_depressed,
            self.keyboard.mods_latched,
            self.keyboard.mods_locked,
            self.keyboard.mods_group,
        )
    }

    // -- Resource accessors for backward compat --
    pub fn get_pointers(&self) -> &[wl_pointer::WlPointer] {
        &self.pointer.resources
    }
    pub fn get_keyboards(&self) -> &[wl_keyboard::WlKeyboard] {
        &self.keyboard.resources
    }
    pub fn get_touches(&self) -> &[wl_touch::WlTouch] {
        &[]
    }
}

impl SeatState {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            current_selection: None,
            keyboard: KeyboardState::new(),
            pointer: PointerState::new(),
            touch: TouchState::new(),
            popup_grab_stack: Vec::new(),
        }
    }

    /// Add a pointer resource
    pub fn add_pointer(&mut self, pointer: wl_pointer::WlPointer) {
        self.pointer.add_resource(pointer);
    }

    /// Add a keyboard resource
    pub fn add_keyboard(&mut self, keyboard: wl_keyboard::WlKeyboard, serial: u32) {
        self.keyboard.add_resource(keyboard, serial);
    }

    /// Add a touch resource
    pub fn add_touch(&mut self, touch: wl_touch::WlTouch) {
        self.touch.add_resource(touch);
    }

    /// Remove a keyboard resource
    pub fn remove_keyboard(&mut self, resource: &wl_keyboard::WlKeyboard) {
        self.keyboard.remove_resource(resource);
    }

    /// Remove a touch resource
    pub fn remove_touch(&mut self, resource: &wl_touch::WlTouch) {
        self.touch.remove_resource(resource);
    }

    /// Clean up dead resources
    pub fn cleanup_resources(&mut self) {
        self.pointer.cleanup_resources();
        self.keyboard.cleanup_resources();
        self.touch.cleanup_resources();
    }

    // =========================================================================
    // Broadcast methods. Delegate to sub-state modules
    // =========================================================================

    pub fn broadcast_pointer_motion(
        &mut self,
        time: u32,
        x: f64,
        y: f64,
        focused_client: Option<&wayland_server::Client>,
    ) {
        self.pointer.broadcast_motion(time, x, y, focused_client);
    }

    pub fn broadcast_pointer_button(
        &mut self,
        serial: u32,
        time: u32,
        button: u32,
        state: wl_pointer::ButtonState,
        focused_client: Option<&wayland_server::Client>,
    ) {
        self.pointer
            .broadcast_button(serial, time, button, state, focused_client);
    }

    pub fn broadcast_pointer_enter(
        &mut self,
        serial: u32,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
        x: f64,
        y: f64,
    ) {
        self.pointer.broadcast_enter(serial, surface, x, y);
    }

    pub fn broadcast_pointer_leave(
        &mut self,
        serial: u32,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
    ) {
        self.pointer.broadcast_leave(serial, surface);
    }

    pub fn broadcast_pointer_frame(&mut self, focused_client: Option<&wayland_server::Client>) {
        self.pointer.broadcast_frame(focused_client);
    }

    pub fn broadcast_pointer_axis(
        &mut self,
        time: u32,
        axis: wl_pointer::Axis,
        value: f64,
        source: wl_pointer::AxisSource,
        focused_client: Option<&wayland_server::Client>,
    ) {
        self.pointer
            .broadcast_axis(time, axis, value, source, focused_client);
    }

    pub fn broadcast_key(
        &mut self,
        serial: u32,
        time: u32,
        key: u32,
        state: wl_keyboard::KeyState,
        focused_client: Option<&wayland_server::Client>,
    ) {
        self.keyboard
            .broadcast_key(serial, time, key, state, focused_client);
    }

    pub fn broadcast_modifiers(
        &mut self,
        serial: u32,
        depressed: u32,
        latched: u32,
        locked: u32,
        group: u32,
        focused_client: Option<&wayland_server::Client>,
    ) {
        // Update cached state in keyboard
        self.keyboard.mods_depressed = depressed;
        self.keyboard.mods_latched = latched;
        self.keyboard.mods_locked = locked;
        self.keyboard.mods_group = group;
        self.keyboard.broadcast_modifiers(serial, focused_client);
    }

    pub fn broadcast_keyboard_enter(
        &mut self,
        serial: u32,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
        keys: &[u32],
    ) {
        self.keyboard.broadcast_enter(serial, surface, keys);
    }

    pub fn broadcast_keyboard_leave(
        &mut self,
        serial: u32,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
    ) {
        self.keyboard.broadcast_leave(serial, surface);
    }

    pub fn broadcast_touch_down(
        &mut self,
        _serial: u32,
        _time: u32,
        _surface: &wayland_server::protocol::wl_surface::WlSurface,
        _id: i32,
        _x: f64,
        _y: f64,
    ) {
    }

    pub fn broadcast_touch_up(
        &mut self,
        _serial: u32,
        _time: u32,
        _id: i32,
        _focused_client: Option<&wayland_server::Client>,
    ) {
    }

    pub fn broadcast_touch_motion(
        &mut self,
        _time: u32,
        _id: i32,
        _x: f64,
        _y: f64,
        _focused_client: Option<&wayland_server::Client>,
    ) {
    }

    pub fn broadcast_touch_frame(&mut self, _focused_client: Option<&wayland_server::Client>) {}

    pub fn broadcast_touch_cancel(&mut self, _focused_client: Option<&wayland_server::Client>) {}
}

// ============================================================================
// Focus State
// ============================================================================

// ============================================================================
// Frame Callback State
// ============================================================================

/// Pending frame callback
#[derive(Debug)]
pub struct PendingFrameCallback {
    /// Surface ID
    pub surface_id: u32,
    /// Wayland callback object
    pub callback: WlCallback,
    /// Queued time
    pub queued_at: Instant,
}

// ============================================================================
// Decoration State
// ============================================================================

/// Global decoration policy
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecorationPolicy {
    /// Prefer client-side decorations
    PreferClient,
    /// Prefer server-side decorations
    PreferServer,
    /// Force server-side decorations
    ForceServer,
}

impl Default for DecorationPolicy {
    fn default() -> Self {
        Self::PreferClient
    }
}

// ============================================================================
// Domain Sub-State: XDG Shell
// ============================================================================

/// XDG shell protocol state. Surfaces, toplevels, popups, positioners,
/// activation tokens, foreign toplevel export/import, decorations, outputs.
pub struct XdgState {
    /// Active xdg_wm_base resources (legacy ping bookkeeping; prefer `shell_clients`)
    pub shell_resources: HashMap<(ClientId, u32), xdg_wm_base::XdgWmBase>,
    /// Smithay shell clients tracked for ping/pong via `XdgShellHandler`
    pub shell_clients: Vec<smithay::wayland::shell::xdg::ShellClient>,
    /// Mapping of xdg_surface IDs to their data
    pub surfaces: HashMap<(ClientId, u32), XdgSurfaceData>,
    /// Mapping of xdg_toplevel IDs to their data
    pub toplevels: HashMap<(ClientId, u32), XdgToplevelData>,
    /// Mapping of xdg_popup IDs to their data
    pub popups: HashMap<(ClientId, u32), XdgPopupData>,
    /// Mapping of xdg_positioner IDs to their data
    pub positioners: HashMap<(ClientId, u32), XdgPositionerData>,
    /// Activation protocol state
    pub activation: ActivationState,
    /// Foreign toplevel (exporter/importer) state
    pub foreign: WawonaForeignTracking,
    /// XDG output state
    pub output: XdgOutputState,
    /// Decoration state
    pub decoration: DecorationState,
    /// Ping tracking: maps serial → (shell_clients index, timestamp)
    pub pending_pings: HashMap<u32, (usize, Instant)>,
    /// Toplevel drag state (xdg_toplevel_drag_v1)
    pub toplevel_drag: crate::core::wayland::xdg::xdg_toplevel_drag::ToplevelDragState,
    /// Toplevel icon state (xdg_toplevel_icon_v1)
    pub toplevel_icon: crate::core::wayland::xdg::xdg_toplevel_icon::ToplevelIconState,
}

impl Default for XdgState {
    fn default() -> Self {
        Self {
            shell_resources: HashMap::new(),
            shell_clients: Vec::new(),
            surfaces: HashMap::new(),
            toplevels: HashMap::new(),
            popups: HashMap::new(),
            positioners: HashMap::new(),
            activation: ActivationState::default(),
            foreign: WawonaForeignTracking::default(),
            output: XdgOutputState::default(),
            decoration: DecorationState::default(),
            pending_pings: HashMap::new(),
            toplevel_drag: crate::core::wayland::xdg::xdg_toplevel_drag::ToplevelDragState::default(
            ),
            toplevel_icon: crate::core::wayland::xdg::xdg_toplevel_icon::ToplevelIconState::default(
            ),
        }
    }
}

// ============================================================================
// Domain Sub-State: Extension Protocols
// ============================================================================

/// Extension protocol state. Pointer constraints, relative pointers,
/// viewporter, dmabuf, sync objects, presentation, idle inhibit, etc.
pub struct ExtProtocolState {
    /// Relative pointer state
    pub relative_pointers: RelativePointerState,
    /// Pointer constraints state (locked/confined pointers)
    pub pointer_constraints: PointerConstraintsState,

    /// Viewports (viewport_id -> data)
    pub viewports: HashMap<u32, ViewportData>,
    /// Viewporter State
    pub viewporter: ViewporterState,
    /// Fractional scale objects (preferred_scale refresh on output change)
    pub fractional_scale: FractionalScaleState,

    /// Linux DMABUF state
    pub linux_dmabuf: LinuxDmabufState,

    /// Surface synchronization state (linux-drm-syncobj)
    #[cfg(feature = "desktop-protocols")]
    pub linux_drm_syncobj: SyncObjState,

    /// DRM Lease state
    #[cfg(feature = "desktop-protocols")]
    pub drm_lease: DrmLeaseState,

    /// Presentation time state
    pub presentation: PresentationState,

    /// Idle inhibit state
    pub idle_inhibit: IdleInhibitState,

    /// Keyboard shortcuts inhibit state
    pub keyboard_shortcuts_inhibit: KeyboardShortcutsInhibitState,
    /// Pointer gestures state
    pub pointer_gestures: PointerGesturesState,
    /// Content type hints per surface
    pub content_type: crate::core::wayland::ext::content_type::ContentTypeState,
    /// Tearing control hints per surface
    pub tearing_control: crate::core::wayland::ext::tearing_control::TearingControlState,
    /// Alpha modifier per surface
    pub alpha_modifier: crate::core::wayland::ext::alpha_modifier::AlphaModifierState,
    /// Primary selection (middle-click paste) state
    pub primary_selection: crate::core::wayland::ext::primary_selection::PrimarySelectionState,
    /// Input timestamps subscriptions
    pub input_timestamps: crate::core::wayland::ext::input_timestamps::InputTimestampsState,
    /// Idle notification state
    pub idle_notify: crate::core::wayland::ext::idle_notify::IdleNotifyState,
    /// ext_foreign_toplevel_list_v1 bound lists + handles
    pub foreign_toplevel_list:
        crate::core::wayland::ext::foreign_toplevel_list::ForeignToplevelListState,
    /// FIFO barrier state per surface
    pub fifo: crate::core::wayland::ext::fifo::FifoState,
    /// Commit timing (target presentation time) per surface
    pub commit_timing: crate::core::wayland::ext::commit_timing::CommitTimingState,
    /// Text input (IME) state (v1 weston-editor survivors only)
    pub text_input: crate::core::wayland::ext::text_input::TextInputState,
    /// Text input v2 state
    pub text_input_v2: crate::core::wayland::ext::text_input_v2::TextInputV2State,
    /// Input method v1 state
    pub input_method_v1: crate::core::wayland::ext::input_method_v1::InputMethodV1State,
    /// Session lock state
    #[cfg(feature = "desktop-protocols")]
    pub session_lock: crate::core::wayland::ext::session_lock::SessionLockState,
    /// Security context metadata
    pub security_context: crate::core::wayland::ext::security_context::SecurityContextState,
    /// Workspace state
    pub workspace: crate::core::wayland::ext::workspace::WorkspaceState,
    /// Background effect (blur) state
    pub background_effect: crate::core::wayland::ext::background_effect::BackgroundEffectState,
    /// Color representation metadata per surface
    pub color_representation:
        crate::core::wayland::ext::color_representation::ColorRepresentationState,
    /// ext-data-control clipboard manager state
    pub data_control: crate::core::wayland::ext::data_control::ExtDataControlState,
    /// Legacy linux explicit sync (zwp_linux_explicit_synchronization_v1)
    pub linux_explicit_sync: crate::core::wayland::ext::linux_explicit_sync::LinuxExplicitSyncState,
    /// xwayland_shell_v1 surface ↔ X11 serial pairing
    #[cfg(feature = "desktop-protocols")]
    pub xwayland_shell: crate::core::wayland::ext::xwayland_shell::XwaylandShellState,
    /// Fullscreen shell state (always available. Used as the primary shell on iOS)
    pub fullscreen_shell: crate::core::wayland::ext::fullscreen_shell::FullscreenShellState,
    /// XWayland keyboard grab state
    #[cfg(feature = "desktop-protocols")]
    pub xwayland_keyboard_grab:
        crate::core::wayland::ext::xwayland_keyboard_grab::XwaylandKeyboardGrabState,
    /// Image copy capture: session ObjectId -> (width, height) for active frame tracking
    #[cfg(feature = "desktop-protocols")]
    pub image_copy_capture_active_frame: HashMap<wayland_server::backend::ObjectId, (u32, u32)>,
}

impl Default for ExtProtocolState {
    fn default() -> Self {
        Self {
            relative_pointers: RelativePointerState::default(),
            pointer_constraints: PointerConstraintsState::default(),
            viewports: HashMap::new(),
            viewporter: ViewporterState::default(),
            fractional_scale: FractionalScaleState::default(),
            linux_dmabuf: LinuxDmabufState::default(),
            #[cfg(feature = "desktop-protocols")]
            linux_drm_syncobj: SyncObjState::default(),
            #[cfg(feature = "desktop-protocols")]
            drm_lease: DrmLeaseState::default(),
            presentation: PresentationState::default(),
            idle_inhibit: IdleInhibitState::default(),
            keyboard_shortcuts_inhibit: KeyboardShortcutsInhibitState::default(),
            pointer_gestures: PointerGesturesState::default(),
            content_type: crate::core::wayland::ext::content_type::ContentTypeState::default(),
            tearing_control: crate::core::wayland::ext::tearing_control::TearingControlState::default(),
            alpha_modifier: crate::core::wayland::ext::alpha_modifier::AlphaModifierState::default(),
            primary_selection: crate::core::wayland::ext::primary_selection::PrimarySelectionState::default(),
            input_timestamps: crate::core::wayland::ext::input_timestamps::InputTimestampsState::default(),
            idle_notify: crate::core::wayland::ext::idle_notify::IdleNotifyState::default(),
            foreign_toplevel_list:
                crate::core::wayland::ext::foreign_toplevel_list::ForeignToplevelListState::default(),
            fifo: crate::core::wayland::ext::fifo::FifoState::default(),
            commit_timing: crate::core::wayland::ext::commit_timing::CommitTimingState::default(),
            text_input: crate::core::wayland::ext::text_input::TextInputState::default(),
            text_input_v2: crate::core::wayland::ext::text_input_v2::TextInputV2State::default(),
            input_method_v1: crate::core::wayland::ext::input_method_v1::InputMethodV1State::default(),
            #[cfg(feature = "desktop-protocols")]
            session_lock: crate::core::wayland::ext::session_lock::SessionLockState::default(),
            security_context: crate::core::wayland::ext::security_context::SecurityContextState::default(),
            workspace: crate::core::wayland::ext::workspace::WorkspaceState::default(),
            background_effect: crate::core::wayland::ext::background_effect::BackgroundEffectState::default(),
            color_representation: crate::core::wayland::ext::color_representation::ColorRepresentationState::default(),
            data_control: crate::core::wayland::ext::data_control::ExtDataControlState::default(),
            linux_explicit_sync: crate::core::wayland::ext::linux_explicit_sync::LinuxExplicitSyncState::default(),
            #[cfg(feature = "desktop-protocols")]
            xwayland_shell: crate::core::wayland::ext::xwayland_shell::XwaylandShellState::default(),
            fullscreen_shell: crate::core::wayland::ext::fullscreen_shell::FullscreenShellState::default(),
            #[cfg(feature = "desktop-protocols")]
            xwayland_keyboard_grab: crate::core::wayland::ext::xwayland_keyboard_grab::XwaylandKeyboardGrabState::default(),
            #[cfg(feature = "desktop-protocols")]
            image_copy_capture_active_frame: HashMap::new(),
        }
    }
}

// ============================================================================
// Domain Sub-State: wlroots Protocols
// ============================================================================

/// wlroots protocol state. Layer shell, virtual pointers/keyboards,
/// data control (clipboard managers), output management.
#[derive(Debug, Default)]
pub struct PlasmaProtocolState {
    pub effects: crate::core::wayland::plasma::plasma::PlasmaEffectsState,
}

pub struct WlrState {
    /// All active layer surfaces, keyed by (ClientId, surface_id)
    pub layer_surfaces: HashMap<(ClientId, u32), Arc<RwLock<LayerSurface>>>,
    /// Surface ID to layer surface ID mapping (for buffer handling), keyed by (ClientId, surface_id)
    pub surface_to_layer: HashMap<(ClientId, u32), u32>,
    /// Active virtual pointers (client_id, resource_id) -> pointer_state
    pub virtual_pointers: HashMap<(ClientId, u32), VirtualPointerState>,
    /// Active virtual keyboards (client_id, resource_id) -> keyboard_state
    pub virtual_keyboards: HashMap<(ClientId, u32), VirtualKeyboardState>,
    /// Data control state
    pub data_control: DataControlState,
    /// Exclusive input inhibitor (`zwlr_input_inhibit_manager_v1`)
    pub input_inhibit: crate::core::wayland::wlr::input_inhibitor::InputInhibitState,
    /// Export DMABUF state
    pub export_dmabuf: ExportDmabufState,
    /// Last output manager config serial
    pub last_output_manager_serial: u32,
    /// Pending screencopy captures (platform polls, writes, then signals done)
    pub pending_screencopies: Vec<PendingScreencopy>,
    /// Next capture ID for FFI
    pub next_screencopy_id: u64,
    /// Gamma control: pending apply (platform applies) or restore (platform restores)
    pub gamma_control: GammaControlState,
    /// Bound zwlr_foreign_toplevel_manager_v1 resources (for create/destroy notify).
    pub foreign_toplevel_managers: Vec<
        crate::core::wayland::protocol::wlroots::wlr_foreign_toplevel_management_unstable_v1::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1,
    >,
    /// Per-manager handles keyed by window_id for closed/destroy updates.
    pub foreign_toplevel_handles: HashMap<
        u32,
        Vec<
            crate::core::wayland::protocol::wlroots::wlr_foreign_toplevel_management_unstable_v1::zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1,
        >,
    >,
    /// Pending image copy captures (desktop-protocols, platform writes pixels then signals done)
    #[cfg(feature = "desktop-protocols")]
    pub pending_image_copy_captures: Vec<crate::core::wayland::ext::image_copy_capture::PendingImageCopyCapture>,
    /// Next image copy capture ID for FFI
    #[cfg(feature = "desktop-protocols")]
    pub next_image_copy_capture_id: u64,
}

impl Default for WlrState {
    fn default() -> Self {
        Self {
            layer_surfaces: HashMap::new(),
            surface_to_layer: HashMap::new(),
            virtual_pointers: HashMap::new(),
            virtual_keyboards: HashMap::new(),
            data_control: DataControlState::default(),
            input_inhibit: crate::core::wayland::wlr::input_inhibitor::InputInhibitState::default(),
            export_dmabuf: ExportDmabufState::default(),
            last_output_manager_serial: 1,
            pending_screencopies: Vec::new(),
            next_screencopy_id: 1,
            gamma_control: GammaControlState::default(),
            foreign_toplevel_managers: Vec::new(),
            foreign_toplevel_handles: HashMap::new(),
            #[cfg(feature = "desktop-protocols")]
            pending_image_copy_captures: Vec::new(),
            #[cfg(feature = "desktop-protocols")]
            next_image_copy_capture_id: 1,
        }
    }
}

/// Gamma ramp for one channel (u16 values, protocol little-endian)
pub type GammaRamp = Vec<u16>;

/// Pending gamma apply. Platform calls CGSetDisplayTransferByTable
#[cfg_attr(
    not(any(target_os = "ios", target_os = "visionos", target_os = "watchos")),
    derive(uniffi::Record)
)]
#[derive(Debug, Clone)]
pub struct GammaRampApply {
    pub output_id: u32,
    pub size: u32,
    pub red: GammaRamp,
    pub green: GammaRamp,
    pub blue: GammaRamp,
}

/// Gamma control state
#[derive(Debug, Default)]
pub struct GammaControlState {
    /// Active control per output: output_id -> (control_protocol_id, client_id)
    pub active_controls: HashMap<u32, (u32, wayland_server::backend::ClientId)>,
    /// Pending apply (platform polls and applies)
    pub pending_apply: Option<GammaRampApply>,
    /// Pending restore for output_id (platform restores original gamma)
    pub pending_restore: Option<u32>,
}

// ============================================================================
// Main Compositor State
// ============================================================================

/// Global compositor state.
///
/// This struct holds all the "business logic" state of the compositor.
/// Protocol-specific state is grouped into domain sub-states for clarity.
pub struct CompositorState {
    // =========================================================================
    // Core State
    // =========================================================================
    /// Connected clients
    pub clients: HashMap<wayland_server::backend::ClientId, ClientState>,

    /// All active surfaces, keyed by their Wayland object ID.
    pub surfaces: HashMap<u32, Arc<RwLock<Surface>>>,

    /// All active windows (Toplevels), keyed by their ID.
    pub windows: HashMap<u32, Arc<RwLock<Window>>>,

    /// Surface ID to Window ID mapping
    pub surface_to_window: HashMap<u32, u32>,

    /// Deferred keyboard focus when inject_keyboard_enter fires before the
    /// window's first surface is committed (becomeKeyWindow vs first xdg map).
    pub pending_keyboard_focus_window: Option<u64>,

    /// Host has no window system (WLCS, CI): the core applies desktop focus
    /// policy itself, synchronously, so focus changes are ordered before any
    /// later protocol reply (a new toplevel takes keyboard focus; destroying
    /// the focused one returns focus to the previous window).
    pub headless_host: bool,

    /// Live `xdg_surface` per `wl_surface`, for request-time xdg-shell
    /// validation (`core::wayland::xdg::surface_validation`).
    pub xdg_surface_objects: HashMap<
        wayland_server::backend::ObjectId,
        smithay::reexports::wayland_protocols::xdg::shell::server::xdg_surface::XdgSurface,
    >,

    /// `zxdg_toplevel_decoration_v1` per `xdg_toplevel` (with its manager),
    /// for the `orphaned` check on toplevel destroy.
    pub toplevel_decorations: HashMap<
        wayland_server::backend::ObjectId,
        (
            smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1,
            smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1,
        ),
    >,

    /// Positioners whose anchor rect has a zero axis, and the axes in flight
    /// for the `get_popup` / `reposition` request being dispatched.
    pub zero_anchor_positioners: HashMap<
        wayland_server::backend::ObjectId,
        crate::core::wayland::xdg::surface_validation::ZeroAnchorAxes,
    >,
    pub pending_zero_anchor: Option<crate::core::wayland::xdg::surface_validation::ZeroAnchorAxes>,

    /// MIME types offered by each live `zwp_primary_selection_source_v1`
    /// (Smithay keeps its copy crate-private).
    pub primary_source_mime_types: HashMap<wayland_server::backend::ObjectId, Vec<String>>,

    /// Subsurface registry, keyed by subsurface's surface ID
    pub subsurfaces: HashMap<u32, SubsurfaceState>,

    /// Parent to children mapping for subsurface hierarchy
    pub subsurface_children: HashMap<u32, Vec<u32>>,

    /// Protocol surface ID to internal surface ID mapping, keyed by (ClientId, protocol_id)
    pub protocol_to_internal_surface: HashMap<(wayland_server::backend::ClientId, u32), u32>,

    /// All active buffers, keyed by their (ClientId, protocol_id).
    pub buffers: HashMap<(ClientId, u32), Arc<RwLock<crate::core::surface::Buffer>>>,

    /// Buffers to be released after the next frame is presented
    pub pending_buffer_releases: Vec<(ClientId, u32)>,

    // =========================================================================
    // Focus & Input State
    // =========================================================================
    /// Focus manager
    pub focus: FocusManager,

    /// Window tree
    pub window_tree: WindowTree,

    /// Primary seat state
    pub seat: SeatState,

    // =========================================================================
    // Output State
    // =========================================================================
    /// Output states
    pub outputs: Vec<OutputState>,

    /// Primary output index
    pub primary_output: usize,

    /// Bound wl_output resources
    pub output_resources:
        HashMap<wayland_server::backend::ObjectId, wayland_server::protocol::wl_output::WlOutput>,
    /// wl_output ObjectId -> output_id (for image capture source resolution)
    pub output_id_by_resource: HashMap<wayland_server::backend::ObjectId, u32>,
    /// Image capture source ObjectId -> output_id (for CreateSession lookup)
    pub image_capture_source_output: HashMap<wayland_server::backend::ObjectId, u32>,

    // =========================================================================
    // Frame Callbacks
    // =========================================================================
    /// Pending frame callbacks per surface.
    pub frame_callbacks: HashMap<u32, Vec<WlCallback>>,

    // =========================================================================
    // Configuration
    // =========================================================================
    /// Global decoration policy. The **default** for clients (machines) that
    /// have no per-client override. Global Settings seed this; it must not
    /// retroactively rewrite live clients that carry an explicit override.
    pub decoration_policy: DecorationPolicy,

    /// Per-client (per-machine) decoration policy override. Keyed by the
    /// Wayland `ClientId`. When present it wins over `decoration_policy`, so
    /// concurrent machines with different Force SSD settings do not stomp each
    /// other (e.g. machine A CSD while machine B forces SSD). See
    /// `.cursor/plans` Force SSD per-machine and issue #120.
    pub client_decoration_policy: HashMap<ClientId, DecorationPolicy>,

    /// Decoration policy to assign to the **next** client that connects. The
    /// host sets this immediately before launching a machine's Wayland client
    /// (from that machine's resolved `forceSSD`); the first toplevel from that
    /// client claims it. `None` means "use the global default."
    pub pending_client_decoration_policy: Option<DecorationPolicy>,

    /// Whether the **next** connecting client's first toplevel should get a
    /// non-zero xdg configure (fill the parent output). Nested weston/niri
    /// copy the first configure into their output mode; `configure(0,0)`
    /// leaves no mode and a blank parent window. Flower/smoke must stay 0x0.
    pub pending_client_fills_host: Option<bool>,
    /// Per-client fill-host pin, claimed from `pending_client_fills_host`.
    pub client_fills_host: HashMap<ClientId, bool>,

    /// Surfaces that called `wp_color_management_surface_v1.set_image_description`.
    /// Protocol bookkeeping only; does not force host Metal EDR.
    pub surfaces_with_image_description: HashSet<u32>,

    /// Keyboard repeat rate (Hz)
    pub keyboard_repeat_rate: i32,

    /// Keyboard repeat delay (ms)
    pub keyboard_repeat_delay: i32,

    /// Pref-gated `wl_pointer` stream for clients that never bind `wl_touch`.
    /// Default off. Nested compositor chrome uses a separate policy.
    pub touch_pointer_emulation: bool,

    /// CarPlay / Android Auto / external-display controller. See `HostSeatMode`.
    pub host_seat_mode: u32,

    /// Whether to advertise zwp_fullscreen_shell_v1
    pub advertise_fullscreen_shell: bool,
    /// Runtime protocol exposure profile.
    pub protocol_profile: ProtocolProfile,

    /// Host resize generation. Loom checks the atomic bump. The first bump is 0.
    /// Callers that want a 1-based id add one.
    size_generation: crate::core::invariants::GenerationCounter,
    /// Smithay runtime protocol ownership boundary.
    pub smithay_runtime: SmithayRuntimeState,
    /// In-process IM-v2 stand-in so Smithay accepts TI-v3 from apps.
    pub host_im: Option<crate::core::wayland::host_im::HostImRelay>,

    /// Bridge between the Wayland wl_data_device clipboard selection and the
    /// native platform pasteboard (NSPasteboard / UIPasteboard /)
    /// ClipboardManager). See `SelectionHandler` impl in
    /// `core::wayland::mod` and `WWNCoreSetClipboardText` /
    /// `WWNCorePollClipboardText` in the FFI layer.
    pub clipboard_bridge: Arc<RwLock<ClipboardBridge>>,
    /// Bridge for external drag and drop (host to Wayland).
    pub dnd_bridge: Arc<RwLock<DndBridge>>,

    // =========================================================================
    // ID Generators
    // =========================================================================
    /// Next surface ID
    next_surface_id: u32,

    /// Next window ID
    next_window_id: u32,

    /// Serial counter for Wayland events
    serial: u32,

    /// Number of commits observed while an xdg_surface configure is still pending.
    pub commit_before_ack_count: u64,

    // =========================================================================
    // Protocol Domain State (grouped by domain)
    // =========================================================================
    /// XDG shell protocol state
    pub xdg: XdgState,

    /// Extension protocol state (pointer constraints, viewporter, dmabuf, etc.)
    pub ext: ExtProtocolState,

    /// wlroots protocol state (layer shell, virtual devices, data control)
    pub wlr: WlrState,

    /// KDE/Plasma effect / DPMS / idle state
    pub plasma: PlasmaProtocolState,

    /// Hyprland protocol state
    pub hyprland: crate::core::wayland::hyprland::HyprlandState,

    /// River protocol state
    pub river: crate::core::wayland::river::RiverState,

    /// COSMIC protocol state
    pub cosmic: crate::core::wayland::cosmic::CosmicState,

    /// zxdg_shell_v6 protocol state
    pub xdg_v6: crate::core::wayland::xdg::v6::XdgV6State,

    /// wl_shell protocol state
    pub wl_shell: crate::core::wayland::wl_shell::WlShellState,

    /// gtk_primary_selection protocol state
    pub gtk_primary_selection: crate::core::wayland::ext::gtk_primary_selection::GtkPrimarySelectionState,

    // =========================================================================
    // Core Protocol Resources
    // =========================================================================
    /// Bound wl_seat resources
    pub seat_resources: HashMap<u32, wayland_server::protocol::wl_seat::WlSeat>,

    /// Pending compositor events (pushed by protocol handlers)
    pub pending_compositor_events: Vec<CompositorEvent>,

    /// SHM pools for buffer pixel access ((client_id, pool_id) -> pool)
    pub shm_pools: HashMap<(ClientId, u32), ShmPool>,

    /// Regions for wl_region ((client_id, region_id) -> list of rects)
    pub regions: HashMap<(ClientId, u32), Vec<crate::core::surface::damage::DamageRegion>>,

    // =========================================================================
    // Scene Graph
    // =========================================================================
    /// Global scene graph
    pub scene: Scene,

    /// Global damage tracking
    pub scene_damage: SceneDamage,

    /// Next scene node ID
    next_node_id: u32,
}

impl CompositorState {
    pub fn new(config: Option<crate::core::compositor::CompositorConfig>) -> Self {
        let (decoration_policy, advertise_fullscreen_shell, protocol_profile) =
            if let Some(cfg) = config {
                let policy = if cfg.force_ssd {
                    DecorationPolicy::ForceServer
                } else {
                    DecorationPolicy::default()
                };
                (
                    policy,
                    cfg.advertise_fullscreen_shell,
                    resolve_profile(cfg.protocol_profile),
                )
            } else {
                (
                    DecorationPolicy::default(),
                    false,
                    resolve_profile(ProtocolProfile::default()),
                )
            };

        Self {
            clients: HashMap::new(),
            surfaces: HashMap::new(),
            windows: HashMap::new(),
            surface_to_window: HashMap::new(),
            pending_keyboard_focus_window: None,
            headless_host: false,
            xdg_surface_objects: HashMap::new(),
            zero_anchor_positioners: HashMap::new(),
            toplevel_decorations: HashMap::new(),
            pending_zero_anchor: None,
            primary_source_mime_types: HashMap::new(),
            subsurfaces: HashMap::new(),
            subsurface_children: HashMap::new(),
            protocol_to_internal_surface: HashMap::new(),
            buffers: HashMap::new(),
            pending_buffer_releases: Vec::new(),
            focus: FocusManager::new(),
            window_tree: WindowTree::new(),
            seat: SeatState::new("seat0"),
            outputs: vec![OutputState::default()],
            primary_output: 0,
            output_resources: HashMap::new(),
            output_id_by_resource: HashMap::new(),
            image_capture_source_output: HashMap::new(),
            frame_callbacks: HashMap::new(),
            decoration_policy,
            client_decoration_policy: HashMap::new(),
            pending_client_decoration_policy: None,
            pending_client_fills_host: None,
            client_fills_host: HashMap::new(),
            surfaces_with_image_description: HashSet::new(),
            keyboard_repeat_rate: 33,
            keyboard_repeat_delay: 500,
            touch_pointer_emulation: false,
            host_seat_mode: 0,
            advertise_fullscreen_shell,
            protocol_profile,
            smithay_runtime: SmithayRuntimeState::default(),
            host_im: None,
            clipboard_bridge: Arc::new(RwLock::new(ClipboardBridge::default())),
            dnd_bridge: Arc::new(RwLock::new(DndBridge::default())),
            next_surface_id: 1,
            next_window_id: 1,
            size_generation: crate::core::invariants::GenerationCounter::new(),
            serial: 0,
            commit_before_ack_count: 0,

            // Protocol domain sub-states
            xdg: XdgState::default(),
            ext: ExtProtocolState::default(),
            wlr: WlrState::default(),
            plasma: PlasmaProtocolState::default(),
            hyprland: crate::core::wayland::hyprland::HyprlandState::default(),
            river: crate::core::wayland::river::RiverState::default(),
            cosmic: crate::core::wayland::cosmic::CosmicState::default(),
            xdg_v6: crate::core::wayland::xdg::v6::XdgV6State::default(),
            wl_shell: crate::core::wayland::wl_shell::WlShellState::default(),
            gtk_primary_selection:
                crate::core::wayland::ext::gtk_primary_selection::GtkPrimarySelectionState::default(
                ),
            seat_resources: HashMap::new(),

            pending_compositor_events: Vec::new(),
            shm_pools: HashMap::new(),
            regions: HashMap::new(),

            scene: Scene::new(),
            scene_damage: SceneDamage::new(),
            next_node_id: 1,
        }
    }

    /// Generate next window ID
    /// Next 1-based size-authority generation. Distinct across concurrent bumps.
    pub fn next_size_generation(&self) -> u64 {
        self.size_generation.bump().wrapping_add(1)
    }

    pub fn next_window_id(&mut self) -> u32 {
        let id = self.next_window_id;
        self.next_window_id += 1;
        id
    }

    /// Generate next serial for Wayland events
    pub fn next_serial(&mut self) -> u32 {
        let serial = self.serial;
        self.serial = self.serial.wrapping_add(1);
        serial
    }

    /// Resolve window ID for a surface, walking up the subsurface tree if needed.
    /// Returns Some(window_id) for toplevels, popups, and subsurfaces (resolved
    /// via their parent chain); None for layer surfaces or unmapped surfaces.
    pub fn resolve_window_id_for_surface(&self, surface_id: u32) -> Option<u32> {
        if let Some(&wid) = self.surface_to_window.get(&surface_id) {
            return Some(wid);
        }
        if let Some(sub) = self.subsurfaces.get(&surface_id) {
            let mut parent_id = sub.parent_id;
            for _ in 0..16 {
                if let Some(&wid) = self.surface_to_window.get(&parent_id) {
                    return Some(wid);
                }
                if let Some(psub) = self.subsurfaces.get(&parent_id) {
                    parent_id = psub.parent_id;
                } else {
                    break;
                }
            }
        }
        None
    }

    pub(crate) fn xdg_toplevel_key_for_window(&self, window_id: u32) -> Option<(ClientId, u32)> {
        self.xdg
            .toplevels
            .iter()
            .find(|(_, tl)| tl.window_id == window_id)
            .map(|(key, _)| key.clone())
    }

    /// Resolve or create an internal surface ID for a protocol wl_surface.
    pub fn ensure_internal_surface_mapping(
        &mut self,
        client_id: ClientId,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
    ) -> u32 {
        let protocol_id = surface.id().protocol_id();
        if let Some(id) = self
            .protocol_to_internal_surface
            .get(&(client_id.clone(), protocol_id))
            .copied()
        {
            if let Some(surface_ref) = self.get_surface(id) {
                let mut surface_state = surface_ref.write().unwrap();
                if surface_state.resource.is_none() {
                    surface_state.resource = Some(surface.clone());
                }
            }
            return id;
        }

        let internal_id = self.next_surface_id();
        self.protocol_to_internal_surface
            .insert((client_id.clone(), protocol_id), internal_id);
        self.add_surface(crate::core::surface::Surface::new(
            internal_id,
            Some(client_id),
            Some(surface.clone()),
        ));
        internal_id
    }

    // =========================================================================
    // Frame Callbacks
    // =========================================================================

    /// Queue a frame callback for a surface.
    pub fn queue_frame_callback(&mut self, surface_id: u32, callback: WlCallback) {
        self.frame_callbacks
            .entry(surface_id)
            .or_insert_with(Vec::new)
            .push(callback);
    }

    /// Flush all pending frame callbacks for a surface.
    pub fn flush_frame_callbacks(&mut self, surface_id: u32, timestamp: Option<u32>) {
        if let Some(callbacks) = self.frame_callbacks.remove(&surface_id) {
            let _count = callbacks.len();
            let timestamp = timestamp.unwrap_or_else(Self::get_timestamp_ms);
            crate::wtrace!(
                crate::util::logging::STATE,
                "Flushing {} frame callbacks for surface {} (timestamp={})",
                callbacks.len(),
                surface_id,
                timestamp
            );
            for callback in callbacks {
                callback.done(timestamp);
            }
        }
    }

    /// Flush all pending frame callbacks for all surfaces.
    pub fn flush_all_frame_callbacks(&mut self) {
        let timestamp = Self::get_timestamp_ms();
        let mut total = 0;

        for (_surface_id, callbacks) in self.frame_callbacks.drain() {
            total += callbacks.len();
            for callback in callbacks {
                callback.done(timestamp);
            }
        }

        if total > 0 {
            tracing::trace!("Flushed {} total frame callbacks", total);
        }
    }

    /// Check if there are pending frame callbacks
    pub fn has_pending_frame_callbacks(&self) -> bool {
        self.frame_callbacks.values().any(|v| !v.is_empty())
    }

    // =========================================================================
    // Output Management (core)
    // =========================================================================

    /// Get primary output
    pub fn primary_output(&self) -> &OutputState {
        &self.outputs[self.primary_output]
    }

    /// Update primary output configuration
    pub fn update_primary_output(&mut self, width: u32, height: u32, scale: f32) {
        let index = self.primary_output;
        if let Some(output) = self.outputs.get_mut(index) {
            output.update(width, height, scale);
            crate::wlog!(
                crate::util::logging::STATE,
                "Updated primary output: {}x{} @ {}x",
                width,
                height,
                scale
            );
        }
        let preferred_scale = self.primary_output().scale;
        self.ext.fractional_scale.notify_all(preferred_scale);
    }

    /// Get primary output mutably
    pub fn primary_output_mut(&mut self) -> &mut OutputState {
        &mut self.outputs[self.primary_output]
    }

    /// Set output size
    pub fn set_output_size(&mut self, width: u32, height: u32, scale: f32) {
        let safe_scale = if scale < 1.0 { 1.0 } else { scale };
        let safe_width = if width == 0 { 1920 } else { width };
        let safe_height = if height == 0 { 1080 } else { height };

        let idx = self.primary_output;
        let (prev_w, prev_h, prev_usable) = self
            .outputs
            .get(idx)
            .map(|output| (output.width, output.height, output.usable_area))
            .unwrap_or((
                safe_width,
                safe_height,
                crate::util::geometry::Rect::new(0, 0, safe_width, safe_height),
            ));

        let (output_rect, phys_w, phys_h) = if let Some(output) = self.outputs.get_mut(idx) {
            output.width = safe_width;
            output.height = safe_height;
            output.scale = safe_scale;
            output.physical_width = ((safe_width as f32 / safe_scale) / 96.0 * 25.4) as u32;
            output.physical_height = ((safe_height as f32 / safe_scale) / 96.0 * 25.4) as u32;
            if let Some(mode) = output.modes.get_mut(0) {
                mode.width = safe_width;
                mode.height = safe_height;
            }
            (
                (
                    output.x,
                    output.y,
                    output.width as i32,
                    output.height as i32,
                ),
                output.physical_width,
                output.physical_height,
            )
        } else {
            (
                (0, 0, safe_width as i32, safe_height as i32),
                ((safe_width as f32 / safe_scale) / 96.0 * 25.4) as u32,
                ((safe_height as f32 / safe_scale) / 96.0 * 25.4) as u32,
            )
        };

        // Rebuild usable_area from the new output plus safe-area / exclusive zones.
        // Without this, rotate keeps the pre-rotate usable rect and maximized
        // fill-primary clients stay portrait-sized in landscape.
        self.reposition_layer_surfaces();
        let usable_rect = self
            .outputs
            .get(idx)
            .map(|output| {
                (
                    output.usable_area.x,
                    output.usable_area.y,
                    output.usable_area.width as i32,
                    output.usable_area.height as i32,
                )
            })
            .unwrap_or((0, 0, safe_width as i32, safe_height as i32));

        // Fill-primary (iOS family / Android): rotate and Split View must
        // xdg_toplevel.configure every in-session client that already filled
        // the host. macOS multi-window and dedicated iPad/vision scenes stay
        // on injectWindowResize via host_scene_independent. Floating demos
        // (flower 200x200) keep their own size.
        let mut resized_window_sizes: std::collections::HashMap<u32, (u32, u32)> =
            std::collections::HashMap::new();
        for (&wid, window_ref) in &self.windows {
            if let Ok(mut window) = window_ref.write() {
                // Windows hosted in their own independent OS window/scene
                // (macOS NSWindow-per-toplevel, iPadOS/visionOS
                // UIWindowScene-per-client) are never sized from the shared
                // primary output. That would snap them to the *other*
                // window's size whenever it resizes/rotates (#120). Their
                // size is driven exclusively via resize_window /
                // injectWindowResize from their own host geometry.
                if window.host_scene_independent {
                    continue;
                }

                let old_w = window.width;
                let old_h = window.height;
                let old_x = window.x;
                let old_y = window.y;
                let matches_prev_output =
                    Self::size_matches_output(window.width, window.height, prev_w, prev_h);
                let matches_prev_usable = Self::size_matches_output(
                    window.width,
                    window.height,
                    prev_usable.width,
                    prev_usable.height,
                );
                let fill_primary = window.fills_host || matches_prev_output || matches_prev_usable;

                if Self::is_host_locked_window_flags(
                    wid,
                    window.host_locked,
                    self.ext.fullscreen_shell.presented_window_id,
                ) || window.fullscreen
                {
                    window.x = output_rect.0;
                    window.y = output_rect.1;
                    window.width = output_rect.2;
                    window.height = output_rect.3;
                } else if window.maximized || matches_prev_usable {
                    window.x = usable_rect.0;
                    window.y = usable_rect.1;
                    window.width = usable_rect.2.max(0);
                    window.height = usable_rect.3.max(0);
                } else if fill_primary {
                    window.x = output_rect.0;
                    window.y = output_rect.1;
                    window.width = output_rect.2;
                    window.height = output_rect.3;
                } else {
                    continue;
                }

                if window.width != old_w
                    || window.height != old_h
                    || window.x != old_x
                    || window.y != old_y
                {
                    resized_window_sizes.insert(
                        wid,
                        (window.width.max(0) as u32, window.height.max(0) as u32),
                    );
                }
            }
        }

        if !resized_window_sizes.is_empty() {
            let mut pending_configures = Vec::new();
            for ((client_id, toplevel_id), data) in &self.xdg.toplevels {
                if let Some(&(w, h)) = resized_window_sizes.get(&data.window_id) {
                    pending_configures.push((
                        client_id.clone(),
                        *toplevel_id,
                        w,
                        h,
                        data.window_id,
                    ));
                }
            }
            for (client_id, toplevel_id, w, h, window_id) in pending_configures {
                let _ = self.send_toplevel_configure(client_id, toplevel_id, w, h);
                self.pending_compositor_events.push(
                    crate::core::compositor::CompositorEvent::WindowSizeChanged {
                        window_id,
                        width: w,
                        height: h,
                    },
                );
            }
        }
        self.ext.fractional_scale.notify_all(safe_scale);

        tracing::info!(
            "Output size set to {}x{} @ {}x (phys: {}x{}mm)",
            safe_width,
            safe_height,
            safe_scale,
            phys_w,
            phys_h
        );
    }

    /// Mark whether a window is hosted in its own independent OS window/scene
    /// (macOS NSWindow-per-toplevel, or one `UIWindowScene` per Wayland client
    /// on iPadOS/visionOS. `ipad-scene-parity` / `vision-shell-parity`,
    /// #120). Independent windows are excluded from the shared-output resize
    /// sweep in [`Self::set_output_size`]; their geometry is driven solely by
    /// `resize_window` calls scoped to their own host window/scene.
    pub fn set_window_host_scene_independent(&mut self, window_id: u32, independent: bool) {
        if let Some(window) = self.get_window(window_id) {
            if let Ok(mut window) = window.write() {
                window.host_scene_independent = independent;
            }
        }
    }

    /// Set platform safe area insets on the primary output.
    pub fn set_safe_area_insets(&mut self, top: i32, right: i32, bottom: i32, left: i32) {
        let idx = self.primary_output;
        if let Some(output) = self.outputs.get_mut(idx) {
            output.safe_area_insets = (top, right, bottom, left);
            tracing::info!(
                "Safe area insets set: top={} right={} bottom={} left={}",
                top,
                right,
                bottom,
                left
            );
        }
        self.reposition_layer_surfaces();
    }

    // =========================================================================
    // Utilities
    // =========================================================================

    /// Get current timestamp in milliseconds.
    pub fn get_timestamp_ms() -> u32 {
        crate::core::Compositor::timestamp_ms()
    }

    /// Get decoration mode for new windows (global default; used where no
    /// client is known. Kept for tests / legacy callers).
    pub fn decoration_mode_for_new_window(&self) -> DecorationMode {
        Self::decoration_mode_for_policy(self.decoration_policy)
    }

    /// Map a decoration policy to the default mode for a new window.
    pub fn decoration_mode_for_policy(policy: DecorationPolicy) -> DecorationMode {
        match policy {
            DecorationPolicy::PreferClient => DecorationMode::ClientSide,
            DecorationPolicy::PreferServer => DecorationMode::ServerSide,
            DecorationPolicy::ForceServer => DecorationMode::ServerSide,
        }
    }

    /// Resolve the effective decoration policy for a client: the per-client
    /// override if present, otherwise the global default.
    pub fn effective_decoration_policy(&self, client: Option<&ClientId>) -> DecorationPolicy {
        client
            .and_then(|c| self.client_decoration_policy.get(c).copied())
            .unwrap_or(self.decoration_policy)
    }

    /// Resolve the effective decoration policy for a window from its stored
    /// per-client override (falling back to the global default).
    pub fn window_decoration_policy(&self, window_id: u32) -> DecorationPolicy {
        self.get_window(window_id)
            .and_then(|w| w.read().ok().and_then(|w| w.decoration_policy))
            .unwrap_or(self.decoration_policy)
    }

    /// Claim the pending per-client decoration policy for `client` if the
    /// client has no override yet. Called when a client's first toplevel maps.
    pub fn claim_pending_decoration_policy(&mut self, client: &ClientId) {
        if self.client_decoration_policy.contains_key(client) {
            return;
        }
        if let Some(policy) = self.pending_client_decoration_policy.take() {
            self.client_decoration_policy.insert(client.clone(), policy);
        }
    }

    /// Claim fill-host for this client's first toplevel. See
    /// `pending_client_fills_host`.
    pub fn claim_pending_fills_host(&mut self, client: &ClientId) {
        if self.client_fills_host.contains_key(client) {
            return;
        }
        if let Some(fills) = self.pending_client_fills_host.take() {
            self.client_fills_host.insert(client.clone(), fills);
        }
    }

    /// First xdg configure size for a fill-host nested compositor. `None`
    /// means `configure(0,0)` (client decides). Uses the live primary
    /// output (seeded from the host window, not a 1920x1080 default) so
    /// niri/weston copy a size that already matches the host window.
    pub fn fill_host_configure_size(&self, client: &ClientId) -> Option<(i32, i32)> {
        if !self.client_fills_host.get(client).copied().unwrap_or(false) {
            return None;
        }
        let out = self.primary_output();
        let w = if out.width > 0 {
            out.width as i32
        } else {
            1024
        };
        let h = if out.height > 0 {
            out.height as i32
        } else {
            768
        };
        Some((w, h))
    }

    /// Drop a client's per-client decoration override (client disconnected).
    pub fn remove_client_decoration_policy(&mut self, client: &ClientId) {
        self.client_decoration_policy.remove(client);
    }
}

#[cfg(test)]
mod tests;

impl Default for CompositorState {
    fn default() -> Self {
        Self::new(None)
    }
}

// ============================================================================
// Tests
// ============================================================================

// NOTE: the external `mod tests;` (src/core/state/tests.rs) already occupies the
// `tests` name in this module, so these inline CompositorState unit tests live
// under a distinct module name to avoid an E0428 duplicate-definition that
// otherwise breaks `cargo test`.
#[cfg(test)]
mod state_tests {
    use super::*;

    #[test]
    fn test_compositor_state_new() {
        let state = CompositorState::new(None);
        assert!(state.surfaces.is_empty());
        assert!(state.windows.is_empty());
        assert_eq!(state.focus.keyboard_focus, None);
    }

    #[test]
    fn test_surface_ids() {
        let mut state = CompositorState::new(None);
        assert_eq!(state.next_surface_id(), 1);
        assert_eq!(state.next_surface_id(), 2);
        assert_eq!(state.next_surface_id(), 3);
    }

    #[test]
    fn test_window_ids() {
        let mut state = CompositorState::new(None);
        assert_eq!(state.next_window_id(), 1);
        assert_eq!(state.next_window_id(), 2);
        assert_eq!(state.next_window_id(), 3);
    }

    #[test]
    fn test_focus_history() {
        let mut focus = crate::core::window::focus::FocusManager::new();

        focus.set_keyboard_focus(Some(1));
        assert_eq!(focus.keyboard_focus, Some(1));

        focus.set_keyboard_focus(Some(2));
        assert_eq!(focus.keyboard_focus, Some(2));
        assert_eq!(focus.focus_history, vec![1]);

        focus.set_keyboard_focus(Some(3));
        assert_eq!(focus.keyboard_focus, Some(3));
        assert_eq!(focus.focus_history, vec![2, 1]);
    }

    #[test]
    fn test_decoration_mode_for_new_window() {
        use crate::core::window::DecorationMode;

        // Force SSD -> ServerSide
        let config = crate::core::compositor::CompositorConfig {
            force_ssd: true,
            ..Default::default()
        };
        let state = CompositorState::new(Some(config));
        assert_eq!(
            state.decoration_mode_for_new_window(),
            DecorationMode::ServerSide
        );

        // PreferClient (default when force_ssd=false)
        let config = crate::core::compositor::CompositorConfig {
            force_ssd: false,
            ..Default::default()
        };
        let state = CompositorState::new(Some(config));
        assert_eq!(
            state.decoration_mode_for_new_window(),
            DecorationMode::ClientSide
        );

        // PreferServer
        let mut state = CompositorState::new(None);
        state.decoration_policy = DecorationPolicy::PreferServer;
        assert_eq!(
            state.decoration_mode_for_new_window(),
            DecorationMode::ServerSide
        );
    }

    #[test]
    fn test_xdg_surface_data_tracks_ack_serial_defaults() {
        let data = XdgSurfaceData::new(123);
        assert_eq!(data.pending_serial, 0);
        assert_eq!(data.last_acked_serial, 0);
        assert!(!data.configured);
    }
}

impl CompositorState {
    /// True when any client holds a `zwp_idle_inhibitor_v1` (portable host idle gate).
    pub fn is_idle_inhibited(&self) -> bool {
        self.ext.idle_inhibit.is_inhibited()
    }

    /// Remove state owned by a disconnected client.
    ///
    /// Nested compositors can be killed abruptly from the host UI. This keeps
    /// the compositor's internal maps coherent even when teardown is abrupt.
    pub fn cleanup_disconnected_client(&mut self, client: ClientId) {
        self.protocol_to_internal_surface
            .retain(|(cid, _), _| *cid != client);

        let owned_surfaces: Vec<u32> = self
            .surfaces
            .iter()
            .filter_map(|(sid, surf)| {
                surf.read()
                    .ok()
                    .and_then(|s| (s.client_id == Some(client.clone())).then_some(*sid))
            })
            .collect();

        let mut owned_windows: Vec<u32> = owned_surfaces
            .iter()
            .filter_map(|sid| self.surface_to_window.get(sid).copied())
            .collect();
        owned_windows.sort_unstable();
        owned_windows.dedup();
        for wid in owned_windows {
            self.destroy_window(wid);
        }

        for sid in owned_surfaces {
            self.subsurfaces.remove(&sid);
            self.subsurface_children.remove(&sid);
            for children in self.subsurface_children.values_mut() {
                children.retain(|child| *child != sid);
            }
            self.remove_surface(sid);
        }

        self.buffers.retain(|(cid, _), _| *cid != client);
        self.pending_buffer_releases
            .retain(|(cid, _)| *cid != client);
        self.shm_pools.retain(|(cid, _), _| *cid != client);
        self.regions.retain(|(cid, _), _| *cid != client);
        self.clients.remove(&client);
        // Force SSD per-machine (#120): drop this machine's decoration override
        // so a reused ClientId cannot inherit a stale policy.
        self.client_decoration_policy.remove(&client);
        self.client_fills_host.remove(&client);

        self.wlr.layer_surfaces.retain(|(cid, _), _| *cid != client);
        self.wlr
            .surface_to_layer
            .retain(|(cid, _), _| *cid != client);
        self.wlr
            .virtual_pointers
            .retain(|(cid, _), _| *cid != client);
        self.wlr
            .virtual_keyboards
            .retain(|(cid, _), _| *cid != client);

        self.xdg.surfaces.retain(|(cid, _), _| *cid != client);
        self.xdg.toplevels.retain(|(cid, _), _| *cid != client);
        self.xdg.popups.retain(|(cid, _), _| *cid != client);
        self.xdg.positioners.retain(|(cid, _), _| *cid != client);
        self.xdg.pending_pings.retain(|_, (idx, _)| {
            self.xdg
                .shell_clients
                .get(*idx)
                .is_some_and(|sc| sc.alive())
        });
    }
}

// ============================================================================
// Protocol State Trait Implementation
// ============================================================================

impl ProtocolState for ExtProtocolState {
    fn client_disconnected(&mut self, client: wayland_server::backend::ClientId) {
        use wayland_server::Resource;
        // Clean up idle notify subscriptions owned by this client
        self.idle_notify
            .notifications
            .retain(|n| n.resource.client().map_or(true, |c| c.id() != client));
        // Clean up input timestamp subscriptions
        self.input_timestamps
            .resources
            .retain(|(r, _kind)| r.client().map_or(true, |c| c.id() != client));
    }
}

impl ProtocolState for WlrState {
    fn client_disconnected(&mut self, client: wayland_server::backend::ClientId) {
        let to_restore: Vec<u32> = self
            .gamma_control
            .active_controls
            .iter()
            .filter(|(_, (_, c))| *c == client)
            .map(|(oid, _)| *oid)
            .collect();
        self.data_control.client_disconnected(client);
        for oid in &to_restore {
            self.gamma_control.active_controls.remove(oid);
            self.gamma_control.pending_restore = Some(*oid);
        }
    }
}

impl ProtocolState for XdgState {
    fn client_disconnected(&mut self, client: wayland_server::backend::ClientId) {
        use wayland_server::Resource;
        // Clean up shell resources owned by this client
        self.shell_resources
            .retain(|_id, res| res.client().map_or(true, |c| c.id() != client));
    }
}

impl ProtocolState for SeatState {
    fn client_disconnected(&mut self, client: wayland_server::backend::ClientId) {
        use wayland_server::Resource;
        // Cleanup pointers
        self.pointer.resources.retain(|p| {
            if let Some(c) = p.client() {
                c.id() != client
            } else {
                true
            }
        });

        // Cleanup keyboards
        self.keyboard.resources.retain(|k| {
            if let Some(c) = k.client() {
                c.id() != client
            } else {
                true
            }
        });

        // Smithay owns wl_touch resources. Drop compositor contact bookkeeping
        // for this client if it had live points.
        let _ = client;
        self.touch.touch_cancel();

        // Focus surface cleanup is handled at the CompositorState level
        // in client_disconnected(), which has access to the surface map
        // to resolve surface ownership.
    }
}

impl ProtocolState for CompositorState {
    fn client_disconnected(&mut self, client: wayland_server::backend::ClientId) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.ext.client_disconnected(client.clone());
        }))
        .map_err(|_| {
            crate::wlog!(
                crate::util::logging::STATE,
                "client_disconnected: ext cleanup panicked for client {:?}",
                client
            );
        });

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.wlr.client_disconnected(client.clone());
        }))
        .map_err(|_| {
            crate::wlog!(
                crate::util::logging::STATE,
                "client_disconnected: wlr cleanup panicked for client {:?}",
                client
            );
        });

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.xdg.client_disconnected(client.clone());
        }))
        .map_err(|_| {
            crate::wlog!(
                crate::util::logging::STATE,
                "client_disconnected: xdg cleanup panicked for client {:?}",
                client
            );
        });

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.seat.client_disconnected(client.clone());
        }))
        .map_err(|_| {
            crate::wlog!(
                crate::util::logging::STATE,
                "client_disconnected: seat cleanup panicked for client {:?}",
                client
            );
        });

        if let Ok(mut bridge) = self.dnd_bridge.write() {
            let key = format!("{:?}", client);
            bridge.offers.retain(|_, offer| offer.client.as_deref() != Some(key.as_str()));
            if let Some(generation) = bridge.active_generation {
                if !bridge.offers.contains_key(&generation) {
                    bridge.active_generation = None;
                }
            }
        }

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.cleanup_disconnected_client(client.clone());
        }))
        .map_err(|_| {
            crate::wlog!(
                crate::util::logging::STATE,
                "client_disconnected: core cleanup panicked for client {:?}",
                client
            );
        });

        // If the disconnected client held keyboard focus, drop the Smithay
        // keyboard focus (which also clears wl_data_device selection focus via
        // SeatHandler::focus_changed). Leaving a dead focus target around lets
        // later selection/data-device dispatch touch dead resources.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            use wayland_server::Resource;
            let Some(seat) = self.smithay_runtime.seat.clone() else {
                return;
            };
            let Some(keyboard) = seat.get_keyboard() else {
                return;
            };
            let focus_was_disconnected_client = keyboard
                .current_focus()
                .and_then(|surface| surface.client())
                .map(|c| c.id() == client)
                .unwrap_or(false);
            if focus_was_disconnected_client {
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                keyboard.set_focus(self, None, serial);
            }
        }))
        .map_err(|_| {
            crate::wlog!(
                crate::util::logging::STATE,
                "client_disconnected: seat focus cleanup panicked for client {:?}",
                client
            );
        });
    }
}
