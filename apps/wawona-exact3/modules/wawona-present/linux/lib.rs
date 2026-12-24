//! Linux compositor viewport bridge for `local/wawona-present`.
//! Links against `libwawona.so` (Smithay + DRM/Wayland) when available on the host.

/// Returns a structured status message for the Linux `wayland-present` surface.
pub fn status_message(machine_id: &str) -> String {
    let label = if machine_id.is_empty() {
        "Wayland Session"
    } else {
        machine_id
    };
    format!("{label}: Surface ready (attach libwawona.so for live Wayland frames)")
}
