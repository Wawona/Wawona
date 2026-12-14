//! Host-app lifecycle chrome: menubar/tray, updates, open-at-login,
//! background services, and application permissions.
//!
//! Policy lives here. Native hosts paint TCC / privacy portals / tray APIs.
//! Exact Contract shows gated rows; never fake success on forbidden targets.
//!
//! Four-state gates match `capabilities::gate` / `CapabilityGate`:
//! `available` | `planned` | `blocked` | `forbidden`.

/// Lifecycle surface keys used by Settings → Permissions and MCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleFeature {
    /// Status item / tray applet (NSStatusItem, NotifyIcon, AppIndicator).
    MenubarTray,
    /// Auto-update channel prefs + Check Now (GitHub / store / WinGet).
    AppUpdates,
    /// Open at login / Login Items / XDG autostart / Startup folder.
    OpenAtLogin,
    /// launchd agents, systemd --user, Windows services / Task Scheduler.
    BackgroundServices,
    /// Host privacy grants (TCC, Windows privacy, portals, runtime prompts).
    HostPermissions,
}

impl LifecycleFeature {
    pub fn slug(self) -> &'static str {
        match self {
            Self::MenubarTray => "menubar_tray",
            Self::AppUpdates => "app_updates",
            Self::OpenAtLogin => "open_at_login",
            Self::BackgroundServices => "background_services",
            Self::HostPermissions => "host_permissions",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug.trim().to_ascii_lowercase().as_str() {
            "menubar_tray" | "menubar" | "tray" | "status_item" => Some(Self::MenubarTray),
            "app_updates" | "updates" | "check_for_updates" => Some(Self::AppUpdates),
            "open_at_login" | "login_item" | "autostart" => Some(Self::OpenAtLogin),
            "background_services" | "launch_agents" | "launchd" | "systemd" => {
                Some(Self::BackgroundServices)
            }
            "host_permissions" | "permissions" | "privacy" | "tcc" => Some(Self::HostPermissions),
            _ => None,
        }
    }
}

/// Normalize product platform ids (ALL_TARGETS + Exact aliases).
fn norm_platform(platform: &str) -> String {
    match platform.trim().to_ascii_lowercase().as_str() {
        "macos" | "mac" | "osx" => "macos".into(),
        "ios" | "iphone" => "ios".into(),
        "ipados" | "ipad" => "ipados".into(),
        "tvos" | "appletv" => "tvos".into(),
        "watchos" | "watch" => "watchos".into(),
        "visionos" | "vision" => "visionos".into(),
        "android" => "android".into(),
        "wearos" | "wear" => "wearos".into(),
        "linux" => "linux".into(),
        "windows" | "win" | "win32" => "windows".into(),
        "web" | "browser" | "wasm-ui" => "web".into(),
        "asteroidos" | "asteroid" => "asteroidos".into(),
        other => other.to_string(),
    }
}

/// Four-state gate for one lifecycle feature on one platform.
///
/// Notes (product policy, not OS capability alone):
/// - macOS is never App Store feature-gated (`wawona-macos-no-appstore`).
/// - Apple-mobile Mode A is store-strict: no launchd, no menubar, store updates only.
/// - tvOS / watchOS / visionOS: no menubar/tray, no open-at-login, no launchd.
/// - Web: PWA / Notification API only; no launchd; open-at-login blocked except OS PWA hooks.
pub fn gate(platform: &str, feature: LifecycleFeature) -> &'static str {
    let p = norm_platform(platform);
    match (p.as_str(), feature) {
        // ---- Menubar / tray ----
        ("macos" | "linux" | "windows", LifecycleFeature::MenubarTray) => "available",
        ("android" | "wearos", LifecycleFeature::MenubarTray) => "forbidden", // notification tray ≠ menubar
        ("web", LifecycleFeature::MenubarTray) => "forbidden",
        (
            "ios" | "ipados" | "tvos" | "watchos" | "visionos" | "asteroidos",
            LifecycleFeature::MenubarTray,
        ) => "forbidden",

        // ---- App updates ----
        ("macos" | "linux" | "windows", LifecycleFeature::AppUpdates) => "available",
        ("android", LifecycleFeature::AppUpdates) => "available", // Play / sideload Check Now
        ("ios" | "ipados" | "tvos" | "watchos" | "visionos", LifecycleFeature::AppUpdates) => {
            // Mode A: App Store / TestFlight only. No in-app Sparkle.
            "forbidden"
        }
        ("web", LifecycleFeature::AppUpdates) => "planned", // service worker / deploy channel
        ("wearos" | "asteroidos", LifecycleFeature::AppUpdates) => "planned",

        // ---- Open at login ----
        ("macos" | "linux" | "windows", LifecycleFeature::OpenAtLogin) => "available",
        ("android", LifecycleFeature::OpenAtLogin) => "planned", // BootReceiver / FGS constraints
        ("web", LifecycleFeature::OpenAtLogin) => "blocked",     // OS PWA hooks only; no Wawona API
        (
            "ios" | "ipados" | "tvos" | "watchos" | "visionos" | "wearos" | "asteroidos",
            LifecycleFeature::OpenAtLogin,
        ) => "forbidden",

        // ---- Background services (launchd / systemd / services) ----
        ("macos", LifecycleFeature::BackgroundServices) => "available", // LaunchAgents
        ("linux", LifecycleFeature::BackgroundServices) => "available", // systemd --user
        ("windows", LifecycleFeature::BackgroundServices) => "planned", // Task Scheduler / service
        ("android", LifecycleFeature::BackgroundServices) => "planned", // FGS / BootReceiver
        ("web", LifecycleFeature::BackgroundServices) => "blocked",     // service worker ≠ daemon
        (
            "ios" | "ipados" | "tvos" | "watchos" | "visionos" | "wearos" | "asteroidos",
            LifecycleFeature::BackgroundServices,
        ) => "forbidden",

        // ---- Host permissions (privacy) ----
        ("macos", LifecycleFeature::HostPermissions) => "available", // TCC deep links
        ("ios" | "ipados" | "visionos", LifecycleFeature::HostPermissions) => "available", // Settings URL
        ("tvos" | "watchos", LifecycleFeature::HostPermissions) => "planned", // limited prompts
        ("android" | "wearos", LifecycleFeature::HostPermissions) => "available", // runtime perms
        ("linux", LifecycleFeature::HostPermissions) => "planned",            // xdg-desktop-portal
        ("windows", LifecycleFeature::HostPermissions) => "planned", // privacy capability manifests
        ("web", LifecycleFeature::HostPermissions) => "available",   // browser Permission API
        ("asteroidos", LifecycleFeature::HostPermissions) => "planned",
        _ => "forbidden",
    }
}

/// Whether Settings → Permissions should appear in the Global Settings catalog.
pub fn show_permissions_section(platform: &str) -> bool {
    let p = norm_platform(platform);
    match p.as_str() {
        // Desktop + phone/tablet Android + web Exact: yes.
        "macos" | "linux" | "windows" | "android" | "web" => true,
        // Apple mobile: privacy deep links only (no Launch Agents / updates).
        "ios" | "ipados" | "visionos" => true,
        // Wear / TV: omit full Permissions chrome (narrow catalog).
        "tvos" | "watchos" | "wearos" | "asteroidos" => false,
        _ => false,
    }
}

/// Human note for agents / About footers (no Mode B / jailbreak copy).
pub fn gate_note(platform: &str, feature: LifecycleFeature) -> &'static str {
    match (
        norm_platform(platform).as_str(),
        feature,
        gate(platform, feature),
    ) {
        ("macos", LifecycleFeature::MenubarTray, _) => {
            "NSStatusItem via --menubar LaunchAgent (WWNLaunchAgentManager)."
        }
        ("linux", LifecycleFeature::MenubarTray, _) => {
            "StatusNotifier / AppIndicator via wawona-linux-tray + systemd --user."
        }
        ("windows", LifecycleFeature::MenubarTray, _) => {
            "NotifyIcon tray planned with Exact windows host."
        }
        ("macos", LifecycleFeature::OpenAtLogin, _) => {
            "Login Item = applaunch LaunchAgent (enableAppLaunchAtLogin)."
        }
        ("linux", LifecycleFeature::OpenAtLogin, _) => {
            "XDG autostart + systemd user units from Settings → Launch Agent."
        }
        ("macos", LifecycleFeature::AppUpdates, _) => {
            "CheckForUpdatesEnabled + Check Now opens GitHub latest release (no silent replace)."
        }
        ("ios" | "ipados", LifecycleFeature::AppUpdates, "forbidden") => {
            "Mode A updates are App Store / TestFlight only. No in-app updater."
        }
        (
            "ios" | "ipados" | "tvos" | "watchos" | "visionos",
            LifecycleFeature::BackgroundServices,
            _,
        ) => "No launchd. Background Modes stay limited; never ship Mode B daemons in store IPA.",
        ("web", LifecycleFeature::OpenAtLogin, "blocked") => {
            "No open-at-login API. OS PWA install hooks only."
        }
        ("android", LifecycleFeature::MenubarTray, _) => {
            "Notification shade is not a menubar. No tray Settings row."
        }
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_lifecycle_available() {
        assert_eq!(gate("macos", LifecycleFeature::MenubarTray), "available");
        assert_eq!(gate("macos", LifecycleFeature::OpenAtLogin), "available");
        assert_eq!(
            gate("macos", LifecycleFeature::BackgroundServices),
            "available"
        );
        assert_eq!(gate("macos", LifecycleFeature::AppUpdates), "available");
        assert_eq!(
            gate("macos", LifecycleFeature::HostPermissions),
            "available"
        );
        assert!(show_permissions_section("macos"));
    }

    #[test]
    fn ios_store_forbids_launchd_menubar_updates() {
        assert_eq!(gate("ios", LifecycleFeature::MenubarTray), "forbidden");
        assert_eq!(gate("ios", LifecycleFeature::OpenAtLogin), "forbidden");
        assert_eq!(
            gate("ios", LifecycleFeature::BackgroundServices),
            "forbidden"
        );
        assert_eq!(gate("ios", LifecycleFeature::AppUpdates), "forbidden");
        assert_eq!(gate("ios", LifecycleFeature::HostPermissions), "available");
        assert!(show_permissions_section("ios"));
    }

    #[test]
    fn watch_tv_omit_permissions_catalog() {
        assert!(!show_permissions_section("watchos"));
        assert!(!show_permissions_section("tvos"));
        assert_eq!(gate("watchos", LifecycleFeature::MenubarTray), "forbidden");
        assert_eq!(gate("tvos", LifecycleFeature::OpenAtLogin), "forbidden");
    }

    #[test]
    fn linux_tray_and_systemd_available() {
        assert_eq!(gate("linux", LifecycleFeature::MenubarTray), "available");
        assert_eq!(
            gate("linux", LifecycleFeature::BackgroundServices),
            "available"
        );
        assert_eq!(
            gate("windows", LifecycleFeature::BackgroundServices),
            "planned"
        );
        assert_eq!(gate("web", LifecycleFeature::OpenAtLogin), "blocked");
    }

    #[test]
    fn android_no_menubar_row() {
        assert_eq!(gate("android", LifecycleFeature::MenubarTray), "forbidden");
        assert_eq!(gate("android", LifecycleFeature::AppUpdates), "available");
        assert_eq!(
            gate("android", LifecycleFeature::HostPermissions),
            "available"
        );
    }
}
