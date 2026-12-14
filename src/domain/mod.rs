//! Product domain: machine profiles, validation, store.
//!
//! UniFFI + this module own the schema. `WWNCore*` stays the compositor ABI.
//!
//! `settings_catalog` lives in this file so a dirty git flake (no commit)
//! still ships the module. Nix `git+file` copies tracked files only.

pub mod c_api;
pub mod client_catalog;
pub mod darwin_cli;
pub mod error;
pub mod host_lifecycle;
pub mod launch_resolve;
pub mod machine_profile;
pub mod prefs_keys;
pub mod profile_store;
pub mod quit_policy;
pub mod sanitize_ssh_host;
pub mod tab_overview;
pub mod terminal_liveness;
pub mod terminal_shell;
pub mod uniffi_api;
pub mod validation;
pub mod welcome_copy;

pub mod settings_catalog {
    //! Global Settings sidebar catalog. One list for every host UI
    //! (SwiftUI split, Watch list, Android Compose, GTK).

    #[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
    pub enum SettingsHost {
        MacOs,
        Ios,
        TvOs,
        WatchOs,
        VisionOs,
        Android,
        Linux,
        /// Exact / product Windows host (planned ship).
        Windows,
        /// Exact web / browser host.
        Web,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
    pub enum SettingsSectionId {
        Display,
        Input,
        Graphics,
        Connection,
        Environment,
        LocalShell,
        Machines,
        ICloudSync,
        AppleWatch,
        Desktop,
        /// Permissions, Launch Agents / services, Open at Login, Updates, Tray.
        Permissions,
        Waypipe,
        Ssh,
        About,
        Dependencies,
    }

    impl SettingsSectionId {
        pub fn title(self) -> &'static str {
            match self {
                Self::Display => "Display",
                Self::Input => "Input",
                Self::Graphics => "Graphics",
                Self::Connection => "Connection",
                Self::Environment => "Env Vars",
                Self::LocalShell => "Local Shell",
                Self::Machines => "Machines",
                Self::ICloudSync => "iCloud Sync",
                Self::AppleWatch => "Apple Watch",
                Self::Desktop => "Desktop",
                Self::Permissions => "Permissions",
                Self::Waypipe => "Waypipe",
                Self::Ssh => "SSH",
                Self::About => "About",
                Self::Dependencies => "Dependencies",
            }
        }

        pub fn slug(self) -> &'static str {
            match self {
                Self::Display => "display",
                Self::Input => "input",
                Self::Graphics => "graphics",
                Self::Connection => "connection",
                Self::Environment => "environment",
                Self::LocalShell => "localShell",
                Self::Machines => "machines",
                Self::ICloudSync => "iCloudSync",
                Self::AppleWatch => "appleWatch",
                Self::Desktop => "desktop",
                Self::Permissions => "permissions",
                Self::Waypipe => "waypipe",
                Self::Ssh => "ssh",
                Self::About => "about",
                Self::Dependencies => "dependencies",
            }
        }
    }

    /// Parse the host slug used by C / UniFFI callers (`macos`, `ios`, …).
    pub fn host_from_slug(slug: &str) -> Option<SettingsHost> {
        match slug {
            "macos" | "macOS" | "MacOs" => Some(SettingsHost::MacOs),
            "ios" | "iOS" | "Ios" | "ipados" | "iPadOS" => Some(SettingsHost::Ios),
            "tvos" | "tvOS" | "TvOs" => Some(SettingsHost::TvOs),
            "watchos" | "watchOS" | "WatchOs" => Some(SettingsHost::WatchOs),
            "visionos" | "visionOS" | "VisionOs" => Some(SettingsHost::VisionOs),
            "android" | "Android" => Some(SettingsHost::Android),
            "linux" | "Linux" => Some(SettingsHost::Linux),
            "windows" | "Windows" => Some(SettingsHost::Windows),
            "web" | "Web" => Some(SettingsHost::Web),
            _ => None,
        }
    }

    /// Sidebar order for a host. Swift `GlobalSettingsCatalog.visibleSections`
    /// and Android / GTK sidebars must match this list (Linux extras such as
    /// Launch Agent stay under Permissions; GTK may also keep a Launch Agent
    /// alias page that deep-links the same controls).
    pub fn visible_sections(host: SettingsHost) -> Vec<SettingsSectionId> {
        use SettingsSectionId::*;
        match host {
            SettingsHost::MacOs => vec![
                Display,
                Input,
                Graphics,
                Environment,
                ICloudSync,
                Desktop,
                Permissions,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
            SettingsHost::Ios => {
                let mut sections = vec![
                    Display,
                    Input,
                    Graphics,
                    Environment,
                    ICloudSync,
                    AppleWatch,
                ];
                // Store IPA must not list Desktop. TrollStore tipa and Sileo
                // Mode B compile with profile-ios-mode-b (IOMFB + igetty).
                #[cfg(feature = "profile-ios-mode-b")]
                sections.push(Desktop);
                // Privacy deep links only. No Launch Agents / in-app updater.
                sections.extend([Permissions, Waypipe, Ssh, About, Dependencies]);
                sections
            }
            SettingsHost::VisionOs => vec![
                Display,
                Input,
                Graphics,
                Environment,
                ICloudSync,
                Permissions,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
            // Android Mode A: Default Home + LockScreen replacement (no SIP).
            // Linux: Desktop/LockScreen forbidden (product map).
            SettingsHost::Android => vec![
                Display,
                Input,
                Graphics,
                Environment,
                Desktop,
                Permissions,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
            SettingsHost::Linux => vec![
                Display,
                Input,
                Graphics,
                Environment,
                Permissions,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
            SettingsHost::Windows => vec![
                Display,
                Input,
                Graphics,
                Environment,
                Permissions,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
            SettingsHost::Web => vec![
                Display,
                Input,
                Graphics,
                Environment,
                Permissions,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
            // tvOS / watchOS: omit Permissions (narrow catalog; no menubar/login).
            SettingsHost::TvOs => vec![
                Display,
                Input,
                Graphics,
                Environment,
                ICloudSync,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
            SettingsHost::WatchOs => vec![
                Display,
                Input,
                Graphics,
                Environment,
                ICloudSync,
                Waypipe,
                Ssh,
                About,
                Dependencies,
            ],
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
    pub enum SettingsFieldId {
        ForceSsd,
        RespectSafeArea,
        ColorOperations,
        NestedCompositors,
        CompositorBackend,
        MultipleClients,
        ShowVirtualCursor,
        TouchInputType,
        TouchpadMode,
        PointerEmulationForTouch,
        SwapCmdWithAlt,
        UniversalClipboard,
        KeyRepeat,
        Renderer,
        VulkanDriver,
        OpenGlDriver,
        SessionThumbnails,
        ShakeToClose,
        SwipeBackToClose,
        VirtualMachine,
        Containers,
        ICloudSync,
        ICloudDriveHome,
        AppleWatch,
        DesktopReplacement,
        /// Pref `CheckForUpdatesEnabled` (desktop + Android). Not Apple-mobile Mode A.
        CheckForUpdates,
        /// Open at login / Login Item / XDG autostart.
        OpenAtLogin,
        /// Menubar applet / tray icon presence.
        MenubarTray,
        /// launchd / systemd user units / Windows services controls.
        LaunchAgents,
        /// Deep-link / prompt host privacy (screen, mic, camera, accessibility).
        HostPrivacy,
        Waypipe,
        Ssh,
        About,
        Dependencies,
    }

    /// Allowed Vulkan ICD drivers for each host.
    /// Android and Linux strictly use Mesa/system or SwiftShader CPU fallback.
    /// macOS, iOS and visionOS have no user pick: `auto` loads `forced_vulkan_icd`
    /// for the running OS, `none` turns Vulkan off.
    pub fn allowed_vulkan_drivers(host: SettingsHost) -> &'static [&'static str] {
        match host {
            SettingsHost::MacOs | SettingsHost::Ios | SettingsHost::VisionOs => &["auto", "none"],
            SettingsHost::TvOs => &["moltenvk", "none"],
            SettingsHost::WatchOs | SettingsHost::Web => &["none"],
            SettingsHost::Android | SettingsHost::Linux | SettingsHost::Windows => {
                &["system", "swiftshader", "none"]
            }
        }
    }

    /// Default Vulkan driver for a host.
    pub fn default_vulkan_driver(host: SettingsHost) -> &'static str {
        match host {
            SettingsHost::MacOs | SettingsHost::Ios | SettingsHost::VisionOs => "auto",
            SettingsHost::TvOs => "moltenvk",
            SettingsHost::WatchOs | SettingsHost::Web => "none",
            SettingsHost::Android | SettingsHost::Linux | SettingsHost::Windows => "system",
        }
    }

    /// Driver names stored by builds that still had an Apple Vulkan picker.
    /// Accepted on load and read as `auto`.
    pub const LEGACY_APPLE_VULKAN_DRIVERS: &[&str] =
        &["kosmickrisp", "moltenvk", "swiftshader", "system"];

    /// True when `host` chooses its ICD by OS and ignores stored picks.
    pub fn vulkan_icd_is_forced(host: SettingsHost) -> bool {
        matches!(
            host,
            SettingsHost::MacOs | SettingsHost::Ios | SettingsHost::VisionOs
        )
    }

    /// The Vulkan ICD a host loads when Vulkan is on. Apple OS 26+ is
    /// KosmicKrisp, earlier Apple OS is MoltenVK, never both
    /// (`wawona_bridge::forced_host_icd_name`). macOS's floor is 26.
    pub fn forced_vulkan_icd(host: SettingsHost, os_major: u32) -> Option<&'static str> {
        match host {
            SettingsHost::MacOs | SettingsHost::Ios | SettingsHost::VisionOs => {
                Some(wawona_bridge::forced_host_icd_name(os_major))
            }
            SettingsHost::TvOs => Some("moltenvk"),
            SettingsHost::WatchOs | SettingsHost::Web => None,
            SettingsHost::Android | SettingsHost::Linux | SettingsHost::Windows => Some("system"),
        }
    }

    /// Allowed OpenGL/GLES drivers for each host.
    pub fn allowed_opengl_drivers(host: SettingsHost) -> &'static [&'static str] {
        match host {
            SettingsHost::MacOs
            | SettingsHost::Ios
            | SettingsHost::VisionOs
            | SettingsHost::TvOs => &["angle", "none"],
            SettingsHost::WatchOs | SettingsHost::Web => &["none"],
            SettingsHost::Android | SettingsHost::Linux | SettingsHost::Windows => {
                &["system", "angle", "none"]
            }
        }
    }

    /// Default OpenGL driver for a host.
    pub fn default_opengl_driver(host: SettingsHost) -> &'static str {
        match host {
            SettingsHost::MacOs
            | SettingsHost::Ios
            | SettingsHost::VisionOs
            | SettingsHost::TvOs => "angle",
            SettingsHost::WatchOs | SettingsHost::Web => "none",
            SettingsHost::Android | SettingsHost::Linux | SettingsHost::Windows => "system",
        }
    }

    /// Check if a Vulkan driver is valid on the given host.
    pub fn is_valid_vulkan_driver(host: SettingsHost, driver: &str) -> bool {
        let norm = driver.trim().to_ascii_lowercase();
        allowed_vulkan_drivers(host).iter().any(|&d| d == norm)
    }

    /// Check if an OpenGL driver is valid on the given host.
    pub fn is_valid_opengl_driver(host: SettingsHost, driver: &str) -> bool {
        let norm = driver.trim().to_ascii_lowercase();
        allowed_opengl_drivers(host).iter().any(|&d| d == norm)
    }

    /// Sanitize Vulkan driver selection, falling back to host default if invalid.
    pub fn sanitize_vulkan_driver(host: SettingsHost, driver: &str) -> &'static str {
        let norm = driver.trim().to_ascii_lowercase();
        for &allowed in allowed_vulkan_drivers(host) {
            if allowed == norm {
                return allowed;
            }
        }
        default_vulkan_driver(host)
    }

    /// Sanitize OpenGL driver selection, falling back to host default if invalid.
    pub fn sanitize_opengl_driver(host: SettingsHost, driver: &str) -> &'static str {
        let norm = driver.trim().to_ascii_lowercase();
        for &allowed in allowed_opengl_drivers(host) {
            if allowed == norm {
                return allowed;
            }
        }
        default_opengl_driver(host)
    }

    /// Whether a specific settings field is permitted on a host.
    /// The UI must not lie by presenting toggles for features that do not exist or are forbidden.
    pub fn is_field_allowed(field: SettingsFieldId, host: SettingsHost) -> bool {
        match field {
            SettingsFieldId::ForceSsd => {
                matches!(host, SettingsHost::MacOs | SettingsHost::Windows)
            }
            SettingsFieldId::RespectSafeArea => host == SettingsHost::Ios,
            SettingsFieldId::ColorOperations
            | SettingsFieldId::NestedCompositors
            | SettingsFieldId::CompositorBackend
            | SettingsFieldId::MultipleClients
            | SettingsFieldId::SessionThumbnails => true,
            SettingsFieldId::ShowVirtualCursor => host != SettingsHost::WatchOs,
            SettingsFieldId::TouchInputType => {
                matches!(
                    host,
                    SettingsHost::Ios | SettingsHost::Android | SettingsHost::VisionOs
                )
            }
            SettingsFieldId::TouchpadMode => host == SettingsHost::Android,
            SettingsFieldId::PointerEmulationForTouch => {
                matches!(
                    host,
                    SettingsHost::Ios
                        | SettingsHost::Android
                        | SettingsHost::VisionOs
                        | SettingsHost::WatchOs
                )
            }
            SettingsFieldId::SwapCmdWithAlt => {
                matches!(host, SettingsHost::MacOs | SettingsHost::Ios)
            }
            SettingsFieldId::UniversalClipboard => host != SettingsHost::TvOs,
            SettingsFieldId::KeyRepeat => {
                matches!(host, SettingsHost::Linux | SettingsHost::MacOs)
            }
            SettingsFieldId::Renderer => true,
            SettingsFieldId::VulkanDriver | SettingsFieldId::OpenGlDriver => {
                host != SettingsHost::WatchOs
            }
            SettingsFieldId::ShakeToClose => {
                matches!(
                    host,
                    SettingsHost::Ios
                        | SettingsHost::Android
                        | SettingsHost::WatchOs
                        | SettingsHost::VisionOs
                        | SettingsHost::TvOs
                )
            }
            SettingsFieldId::SwipeBackToClose => {
                matches!(
                    host,
                    SettingsHost::Ios
                        | SettingsHost::Android
                        | SettingsHost::WatchOs
                        | SettingsHost::VisionOs
                )
            }
            SettingsFieldId::VirtualMachine | SettingsFieldId::Containers => {
                matches!(
                    host,
                    SettingsHost::MacOs
                        | SettingsHost::Ios
                        | SettingsHost::Android
                        | SettingsHost::Linux
                )
            }
            SettingsFieldId::ICloudSync => {
                matches!(
                    host,
                    SettingsHost::MacOs
                        | SettingsHost::Ios
                        | SettingsHost::TvOs
                        | SettingsHost::WatchOs
                        | SettingsHost::VisionOs
                )
            }
            SettingsFieldId::ICloudDriveHome => {
                matches!(
                    host,
                    SettingsHost::MacOs | SettingsHost::Ios | SettingsHost::VisionOs
                )
            }
            SettingsFieldId::AppleWatch => host == SettingsHost::Ios,
            SettingsFieldId::DesktopReplacement => {
                matches!(host, SettingsHost::MacOs | SettingsHost::Android)
            }
            SettingsFieldId::CheckForUpdates => matches!(
                host,
                SettingsHost::MacOs
                    | SettingsHost::Linux
                    | SettingsHost::Windows
                    | SettingsHost::Android
                    | SettingsHost::Web
            ),
            SettingsFieldId::OpenAtLogin => {
                matches!(
                    host,
                    SettingsHost::MacOs | SettingsHost::Linux | SettingsHost::Windows
                )
            }
            SettingsFieldId::MenubarTray => {
                matches!(
                    host,
                    SettingsHost::MacOs | SettingsHost::Linux | SettingsHost::Windows
                )
            }
            SettingsFieldId::LaunchAgents => {
                matches!(
                    host,
                    SettingsHost::MacOs | SettingsHost::Linux | SettingsHost::Windows
                )
            }
            SettingsFieldId::HostPrivacy => matches!(
                host,
                SettingsHost::MacOs
                    | SettingsHost::Ios
                    | SettingsHost::VisionOs
                    | SettingsHost::Android
                    | SettingsHost::Linux
                    | SettingsHost::Windows
                    | SettingsHost::Web
            ),
            SettingsFieldId::Waypipe
            | SettingsFieldId::Ssh
            | SettingsFieldId::About
            | SettingsFieldId::Dependencies => true,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn macos_has_desktop_ios_store_does_not() {
            let mac = visible_sections(SettingsHost::MacOs);
            let ios = visible_sections(SettingsHost::Ios);
            assert!(mac.contains(&SettingsSectionId::Desktop));
            assert!(mac.contains(&SettingsSectionId::Permissions));
            #[cfg(not(feature = "profile-ios-mode-b"))]
            assert!(!ios.contains(&SettingsSectionId::Desktop));
            #[cfg(feature = "profile-ios-mode-b")]
            assert!(ios.contains(&SettingsSectionId::Desktop));
            assert!(ios.contains(&SettingsSectionId::AppleWatch));
            assert!(ios.contains(&SettingsSectionId::Permissions));
            assert!(!mac.contains(&SettingsSectionId::AppleWatch));
            assert!(
                !visible_sections(SettingsHost::WatchOs).contains(&SettingsSectionId::Permissions)
            );
            assert!(visible_sections(SettingsHost::Linux).contains(&SettingsSectionId::Permissions));
        }

        #[test]
        fn tvos_has_cloudkit_sync_but_no_local_shell() {
            let tv = visible_sections(SettingsHost::TvOs);
            assert!(tv.contains(&SettingsSectionId::ICloudSync));
            assert!(
                visible_sections(SettingsHost::WatchOs).contains(&SettingsSectionId::ICloudSync)
            );
            assert!(
                !visible_sections(SettingsHost::Android).contains(&SettingsSectionId::ICloudSync)
            );
            assert!(!visible_sections(SettingsHost::Linux).contains(&SettingsSectionId::ICloudSync));
            assert!(!tv.contains(&SettingsSectionId::LocalShell));
            assert!(!tv.contains(&SettingsSectionId::Desktop));
        }

        #[test]
        fn android_has_desktop_linux_does_not() {
            let android = visible_sections(SettingsHost::Android);
            let linux = visible_sections(SettingsHost::Linux);
            assert!(android.contains(&SettingsSectionId::Desktop));
            assert!(!linux.contains(&SettingsSectionId::Desktop));
            assert_eq!(host_from_slug("ios"), Some(SettingsHost::Ios));
        }

        #[test]
        fn driver_options_enforce_platform_rules() {
            // Linux and Android must never allow KosmicKrisp or MoltenVK
            let linux_vk = allowed_vulkan_drivers(SettingsHost::Linux);
            assert!(!linux_vk.contains(&"kosmickrisp"));
            assert!(!linux_vk.contains(&"moltenvk"));
            assert!(linux_vk.contains(&"system"));
            assert!(linux_vk.contains(&"swiftshader"));
            assert!(linux_vk.contains(&"none"));

            let android_vk = allowed_vulkan_drivers(SettingsHost::Android);
            assert!(!android_vk.contains(&"kosmickrisp"));
            assert!(!android_vk.contains(&"moltenvk"));
            assert!(android_vk.contains(&"system"));

            assert!(!is_valid_vulkan_driver(SettingsHost::Linux, "kosmickrisp"));
            assert!(!is_valid_vulkan_driver(SettingsHost::Linux, "moltenvk"));
            assert!(!is_valid_vulkan_driver(
                SettingsHost::Android,
                "kosmickrisp"
            ));
            assert!(is_valid_vulkan_driver(SettingsHost::Linux, "system"));
            assert!(is_valid_vulkan_driver(SettingsHost::Linux, "swiftshader"));

            // macOS, iOS and visionOS have no user pick: auto or off
            for host in [
                SettingsHost::MacOs,
                SettingsHost::Ios,
                SettingsHost::VisionOs,
            ] {
                assert_eq!(allowed_vulkan_drivers(host), &["auto", "none"]);
                assert!(vulkan_icd_is_forced(host));
            }
            assert_eq!(
                forced_vulkan_icd(SettingsHost::MacOs, 26),
                Some("kosmickrisp")
            );
            assert_eq!(
                forced_vulkan_icd(SettingsHost::Ios, 26),
                Some("kosmickrisp")
            );
            assert_eq!(forced_vulkan_icd(SettingsHost::Ios, 13), Some("moltenvk"));
            assert_eq!(forced_vulkan_icd(SettingsHost::WatchOs, 26), None);
            assert_eq!(forced_vulkan_icd(SettingsHost::Linux, 0), Some("system"));

            // watchOS has GL and VK blocked
            assert_eq!(allowed_vulkan_drivers(SettingsHost::WatchOs), &["none"]);
            assert_eq!(allowed_opengl_drivers(SettingsHost::WatchOs), &["none"]);

            // Sanitization fallback
            assert_eq!(
                sanitize_vulkan_driver(SettingsHost::Linux, "kosmickrisp"),
                "system"
            );
            assert_eq!(
                sanitize_vulkan_driver(SettingsHost::Android, "moltenvk"),
                "system"
            );
            assert_eq!(
                sanitize_vulkan_driver(SettingsHost::MacOs, "kosmickrisp"),
                "auto"
            );
            assert_eq!(sanitize_vulkan_driver(SettingsHost::Ios, "none"), "none");
        }

        #[test]
        fn field_visibility_rules_prevent_ui_lies() {
            // Force SSD is macOS only (other hosts always use SSD)
            assert!(is_field_allowed(
                SettingsFieldId::ForceSsd,
                SettingsHost::MacOs
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::ForceSsd,
                SettingsHost::Linux
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::ForceSsd,
                SettingsHost::Android
            ));

            // Respect Safe Area is iPhone/iPad only
            assert!(is_field_allowed(
                SettingsFieldId::RespectSafeArea,
                SettingsHost::Ios
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::RespectSafeArea,
                SettingsHost::Linux
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::RespectSafeArea,
                SettingsHost::MacOs
            ));

            // Shake to close and swipe back are mobile/wrist only
            assert!(is_field_allowed(
                SettingsFieldId::ShakeToClose,
                SettingsHost::Ios
            ));
            assert!(is_field_allowed(
                SettingsFieldId::ShakeToClose,
                SettingsHost::Android
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::ShakeToClose,
                SettingsHost::Linux
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::SwipeBackToClose,
                SettingsHost::Linux
            ));

            // Swap Cmd with Alt is macOS/iOS only
            assert!(is_field_allowed(
                SettingsFieldId::SwapCmdWithAlt,
                SettingsHost::MacOs
            ));
            assert!(is_field_allowed(
                SettingsFieldId::SwapCmdWithAlt,
                SettingsHost::Ios
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::SwapCmdWithAlt,
                SettingsHost::Linux
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::SwapCmdWithAlt,
                SettingsHost::Android
            ));

            // Desktop replacement is forbidden on Linux
            assert!(!is_field_allowed(
                SettingsFieldId::DesktopReplacement,
                SettingsHost::Linux
            ));
            assert!(is_field_allowed(
                SettingsFieldId::DesktopReplacement,
                SettingsHost::MacOs
            ));
            assert!(is_field_allowed(
                SettingsFieldId::DesktopReplacement,
                SettingsHost::Android
            ));

            // Permissions lifecycle fields
            assert!(is_field_allowed(
                SettingsFieldId::OpenAtLogin,
                SettingsHost::MacOs
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::OpenAtLogin,
                SettingsHost::Ios
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::CheckForUpdates,
                SettingsHost::Ios
            ));
            assert!(is_field_allowed(
                SettingsFieldId::CheckForUpdates,
                SettingsHost::Android
            ));
            assert!(is_field_allowed(
                SettingsFieldId::HostPrivacy,
                SettingsHost::Ios
            ));
            assert!(!is_field_allowed(
                SettingsFieldId::MenubarTray,
                SettingsHost::Android
            ));
        }
    }
}

#[cfg(test)]
mod capability_tests {
    use super::capabilities::gate;

    #[test]
    fn visionos_vm_and_container_forbidden() {
        assert_eq!(gate("visionos", "vm"), "forbidden");
        assert_eq!(gate("visionos", "container"), "forbidden");
        assert_eq!(gate("tvos", "vm"), "forbidden");
        assert_eq!(gate("watchos", "container"), "forbidden");
    }

    #[test]
    fn macos_vm_and_container_available() {
        assert_eq!(gate("macos", "container"), "available");
        assert_eq!(gate("macos", "vm"), "available");
        assert_eq!(gate("ios", "container"), "planned");
        assert_eq!(gate("ios", "vm"), "planned");
    }

    #[test]
    fn watchos_gpu_blocked_wasm_available() {
        assert_eq!(gate("watchos", "gpu"), "blocked");
        assert_eq!(gate("watchos", "wasm"), "available");
        assert_eq!(gate("watchos", "watch_present"), "available");
        assert_eq!(gate("macos", "watch_present"), "forbidden");
        assert_eq!(gate("ios", "apple_containerization"), "forbidden");
        assert_eq!(gate("macos", "apple_containerization"), "available");
    }

    #[test]
    fn cloudkit_sync_on_every_apple_target_drive_home_blocked_on_tv_watch() {
        for p in ["macos", "ios", "ipados", "tvos", "watchos", "visionos"] {
            assert_eq!(gate(p, "cloudkit_sync"), "available", "{p}");
        }
        assert_eq!(gate("android", "cloudkit_sync"), "forbidden");
        assert_eq!(gate("linux", "cloudkit_sync"), "forbidden");
        assert_eq!(gate("watchos", "icloud_drive_home"), "blocked");
        assert_eq!(gate("tvos", "icloud_drive_home"), "blocked");
        assert_eq!(gate("ios", "icloud_drive_home"), "available");
    }

    #[test]
    fn host_lifecycle_gates_via_capability_table() {
        assert_eq!(gate("macos", "menubar_tray"), "available");
        assert_eq!(gate("ios", "launch_agents"), "forbidden");
        assert_eq!(gate("ios", "app_updates"), "forbidden");
        assert_eq!(gate("linux", "background_services"), "available");
        assert_eq!(gate("windows", "open_at_login"), "available");
        assert_eq!(gate("web", "open_at_login"), "blocked");
        assert_eq!(gate("android", "menubar_tray"), "forbidden");
    }
}

/// CloudKit sync policy. Hosts own CKRecord transport only. Which keys
/// travel, what is redacted, which HOME paths are skipped, and who wins a
/// conflict are decided here so every Apple target agrees.
pub mod cloud_sync {
    use super::error::DomainError;
    use super::machine_profile::MachineProfile;

    pub const PROFILES_KEY: &str = "wawona.machineProfiles.v1";

    /// UserDefaults keys mirrored through the private CloudKit database.
    /// Device-shaped prefs (renderer, drivers, display scale, touch mode,
    /// compositor backend, welcome flags, key file paths) stay local.
    /// Passwords and passphrases never leave the device.
    pub const SYNCED_DEFAULTS_KEYS: &[&str] = &[
        PROFILES_KEY,
        "wawona.machines.tags",
        "wawona.machines.tagAssignments",
        "wawona.machines.pinnedMachineIds",
        "wawona.pref.environment.v1",
        "ForceServerSideDecorations",
        "wawona.pref.forceSSD",
        "ColorOperations",
        "wawona.pref.colorOperations",
        "NestedCompositorsSupport",
        "wawona.pref.nestedCompositorsSupport",
        "MultipleClients",
        "wawona.pref.multipleClients",
        "UniversalClipboard",
        "wawona.pref.universalClipboard",
        "MachineSessionThumbnailsEnabled",
        "wawona.pref.machineSessionThumbnailsEnabled",
        "wawona.pref.shakeToCloseEnabled",
        "wawona.pref.swipeBackToCloseEnabled",
        "wawona.pref.logLevel",
        "wawona.pref.diagnostics",
        "wawona.pref.defaultWaypipeEnabled",
        "WaypipeCompress",
        "wawona.pref.waypipeCompress",
        "WaypipeDebug",
        "wawona.pref.waypipeDebug",
        "WaypipeNoGpu",
        "wawona.pref.waypipeNoGpu",
        "WaypipeVideo",
        "wawona.pref.waypipeVideo",
        "WaypipeXwls",
        "wawona.pref.xwaylandSupport",
        "WaypipeRemoteCommand",
        "wawona.pref.waypipeRemoteCommand",
        "WaypipeSSHAuthMethod",
        "SSHHost",
        "wawona.pref.sshHost",
        "SSHUser",
        "wawona.pref.sshUser",
        "SSHPort",
        "wawona.pref.sshPort",
        "SSHAuthMethod",
        "wawona.pref.sshAuthMethod",
        "SSHKeyType",
        "wawona.pref.sshKeyType",
    ];

    pub fn is_synced_defaults_key(key: &str) -> bool {
        SYNCED_DEFAULTS_KEYS.contains(&key)
    }

    /// Largest single HOME file mirrored as a CKAsset.
    pub const HOME_MAX_FILE_BYTES: u64 = 25 * 1024 * 1024;

    /// Most HOME files mirrored per device. Keeps a stray `node_modules`
    /// from turning one sync into thousands of uploads.
    pub const HOME_MAX_FILES: u32 = 2_000;

    /// `rel` is relative to HOME with `/` separators.
    pub fn home_path_excluded(rel: &str) -> bool {
        let rel = rel.trim_start_matches('/');
        if rel.is_empty() {
            return true;
        }
        const SKIP_DIRS: &[&str] = &[".cache", ".Trash", "inbox", ".local/state", ".zsh_sessions"];
        if SKIP_DIRS
            .iter()
            .any(|d| rel == *d || rel.starts_with(&format!("{d}/")))
        {
            return true;
        }
        let name = rel.rsplit('/').next().unwrap_or(rel);
        matches!(name, ".DS_Store" | ".zcompdump")
            || name.starts_with(".zcompdump-")
            || name.ends_with(".icloud")
    }

    /// Last writer wins. A key or file this device never synced yields to
    /// the cloud copy so a fresh install does not overwrite real data with
    /// defaults. Ties keep the local value.
    pub fn prefer_remote(
        local_modified_ms: i64,
        remote_modified_ms: i64,
        local_ever_synced: bool,
    ) -> bool {
        if !local_ever_synced {
            return true;
        }
        remote_modified_ms > local_modified_ms
    }

    fn redact(p: &mut MachineProfile) {
        p.ssh_password.clear();
        p.ssh_key_passphrase.clear();
        p.runtime_overrides.waypipe_ssh_password = None;
    }

    fn parse(json: &str) -> Result<Vec<MachineProfile>, DomainError> {
        let trimmed = json.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        serde_json::from_str(trimmed).map_err(|e| DomainError::invalid_json(e.to_string()))
    }

    fn render(list: &[MachineProfile]) -> Result<String, DomainError> {
        serde_json::to_string(list).map_err(|e| DomainError::invalid_json(e.to_string()))
    }

    /// Profiles document as uploaded: secrets stripped.
    pub fn redact_profiles_json(json: &str) -> Result<String, DomainError> {
        let mut list = parse(json)?;
        list.iter_mut().for_each(redact);
        render(&list)
    }

    /// Apply a cloud profiles document onto the local one. Remote order and
    /// fields win; secrets for the same machine id come from local. On the
    /// first sync (`bootstrap`) local-only machines are kept so a device's
    /// own machines join the shared set instead of disappearing.
    pub fn merge_remote_profiles_json(
        local: &str,
        remote: &str,
        bootstrap: bool,
    ) -> Result<String, DomainError> {
        let local = parse(local)?;
        let mut merged = parse(remote)?;
        for p in merged.iter_mut() {
            redact(p);
            if let Some(l) = local.iter().find(|l| l.id == p.id) {
                p.ssh_password = l.ssh_password.clone();
                p.ssh_key_passphrase = l.ssh_key_passphrase.clone();
                p.runtime_overrides.waypipe_ssh_password =
                    l.runtime_overrides.waypipe_ssh_password.clone();
            }
        }
        if bootstrap {
            for l in local {
                if !merged.iter().any(|m| m.id == l.id) {
                    merged.push(l);
                }
            }
        }
        render(&merged)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn secrets_and_device_prefs_never_sync() {
            for k in [
                "SSHPassword",
                "SSHKeyPassphrase",
                "wawona.pref.waypipeSSHPassword",
                "SSHKeyPath",
                "VulkanDriver",
                "OpenGLDriver",
                "TouchInputType",
                "AutoScale",
                "CompositorBackend",
                "wawona.pref.cloudKitSyncEnabled",
                "wawona.pref.localShellICloudSyncEnabled",
            ] {
                assert!(!is_synced_defaults_key(k), "{k}");
            }
            assert!(is_synced_defaults_key(PROFILES_KEY));
            assert!(is_synced_defaults_key("wawona.machines.pinnedMachineIds"));
        }

        #[test]
        fn home_exclusions() {
            assert!(home_path_excluded(".cache/zsh/x"));
            assert!(home_path_excluded("inbox"));
            assert!(home_path_excluded("a/.DS_Store"));
            assert!(home_path_excluded(".zcompdump-host-5.9"));
            assert!(!home_path_excluded(".zshrc"));
            assert!(!home_path_excluded("notes/todo.txt"));
            assert!(!home_path_excluded(".cacheable"));
        }

        #[test]
        fn fresh_device_yields_then_last_writer_wins() {
            assert!(prefer_remote(10_000, 1, false));
            assert!(prefer_remote(1, 2, true));
            assert!(!prefer_remote(2, 2, true));
            assert!(!prefer_remote(3, 2, true));
        }

        #[test]
        fn profiles_redact_and_merge_keep_local_secrets() {
            let local = r#"[{"id":"a","name":"A","sshPassword":"pw","sshKeyPassphrase":"kp","runtimeOverrides":{"waypipeSSHPassword":"wp"}},{"id":"local","name":"L"}]"#;
            let up = redact_profiles_json(local).unwrap();
            assert!(!up.contains("pw") && !up.contains("kp") && !up.contains("\"wp\""));

            let remote =
                r#"[{"id":"a","name":"Renamed","sshPassword":"leak"},{"id":"b","name":"B"}]"#;
            let merged: Vec<MachineProfile> =
                serde_json::from_str(&merge_remote_profiles_json(local, remote, false).unwrap())
                    .unwrap();
            assert_eq!(merged.len(), 2);
            assert_eq!(merged[0].name, "Renamed");
            assert_eq!(merged[0].ssh_password, "pw");
            assert_eq!(
                merged[0].runtime_overrides.waypipe_ssh_password.as_deref(),
                Some("wp")
            );
            assert_eq!(merged[1].ssh_password, "");

            let boot: Vec<MachineProfile> =
                serde_json::from_str(&merge_remote_profiles_json(local, remote, true).unwrap())
                    .unwrap();
            assert!(boot.iter().any(|p| p.id == "local"));
        }
    }
}

/// Four-state product gates. Swift `PlatformCapabilities` reads this when
/// rust is linked. visionOS / tvOS / watchOS VM and container stay forbidden.
pub mod capabilities {
    pub fn gate(platform: &str, feature: &str) -> &'static str {
        let p = platform.to_ascii_lowercase();
        let f = feature.to_ascii_lowercase();
        match (p.as_str(), f.as_str()) {
            ("visionos" | "tvos" | "watchos", "vm" | "virtual_machine" | "container") => {
                "forbidden"
            }
            // macOS Relay engines: Virtualization.framework + Apple Containerization.
            ("macos", "vm" | "virtual_machine" | "container") => "available",
            (_, "vm" | "virtual_machine" | "container") => "planned",
            (_, "desktop") if matches!(p.as_str(), "macos" | "android") => "planned",
            // Mode B iOS Desktop is a separate compile profile; store iOS stays forbidden.
            ("ios" | "ipados", "desktop") => "forbidden",
            (_, "desktop") => "forbidden",
            (_, "swinging_bridge") if matches!(p.as_str(), "macos" | "android") => "planned",
            (_, "swinging_bridge") => "forbidden",
            // GPU stack: watchOS blocked (no Metal). tvOS planned until bundled.
            ("watchos", "gpu" | "gpu_stack" | "gles" | "vulkan") => "blocked",
            ("tvos", "gpu" | "gpu_stack") => "planned",
            (_, "gpu" | "gpu_stack" | "gles" | "vulkan") => "available",
            // Relay Wasm is mandatory on every product target.
            (_, "wasm" | "wasm_runtime") => "available",
            // SpriteKit Wayland SHM present is watchOS-only.
            ("watchos", "watch_present" | "watch_present_accelerator") => "available",
            (_, "watch_present" | "watch_present_accelerator") => "forbidden",
            // Apple Containerization.framework is macOS-only.
            ("macos", "apple_containerization") => "available",
            (_, "apple_containerization") => "forbidden",
            // CloudKit private database sync (prefs, machines, HOME) is the
            // Apple-account product path. Android and Linux use their own hosts.
            ("android" | "linux", "cloudkit_sync" | "icloud_sync") => "forbidden",
            (_, "cloudkit_sync" | "icloud_sync") => "available",
            // iCloud Drive ubiquity HOME: Apple QA1935, no Drive on tvOS / watchOS.
            ("tvos" | "watchos", "icloud_drive_home") => "blocked",
            ("macos" | "ios" | "ipados" | "visionos", "icloud_drive_home") => "available",
            (_, "icloud_drive_home") => "forbidden",
            // Host lifecycle chrome (Settings → Permissions). Delegate to
            // `host_lifecycle` so Exact / UniFFI / MCP share one matrix.
            (_, "menubar_tray" | "menubar" | "tray" | "status_item") => {
                super::host_lifecycle::gate(
                    &p,
                    super::host_lifecycle::LifecycleFeature::MenubarTray,
                )
            }
            (_, "app_updates" | "updates" | "check_for_updates") => {
                super::host_lifecycle::gate(&p, super::host_lifecycle::LifecycleFeature::AppUpdates)
            }
            (_, "open_at_login" | "login_item" | "autostart") => super::host_lifecycle::gate(
                &p,
                super::host_lifecycle::LifecycleFeature::OpenAtLogin,
            ),
            (_, "background_services" | "launch_agents" | "launchd" | "systemd") => {
                super::host_lifecycle::gate(
                    &p,
                    super::host_lifecycle::LifecycleFeature::BackgroundServices,
                )
            }
            (_, "host_permissions" | "permissions" | "privacy" | "tcc") => {
                super::host_lifecycle::gate(
                    &p,
                    super::host_lifecycle::LifecycleFeature::HostPermissions,
                )
            }
            _ => "available",
        }
    }
}
