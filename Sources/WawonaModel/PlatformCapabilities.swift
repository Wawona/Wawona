import Foundation
#if canImport(Darwin)
import Darwin
#endif

#if canImport(UIKit)
import UIKit
#endif

/// Why a capability is unavailable on this target.
///
/// The distinction is load-bearing, and a plain `Bool` erases it. "tvOS and
/// watchOS have no GPU stack" was one flag covering three different situations,
/// so unfinished work read like policy and an SDK limitation read like a
/// decision. Each case has a different correct response:
///
/// - `planned`. Our work is unfinished. Finish it; never harden into removal.
/// - `blocked`. We want it, the platform offers no public API. Re-check on
///                 SDK updates. Never route around it with private API.
/// - `forbidden`. Product or store rule. Never "fix" it by turning it on.
public enum CapabilityGate: Sendable, Equatable {
    case available
    /// Intended, not shipped yet. Opt in with `flag` once the slices are bundled.
    case planned(flag: String)
    /// Wanted, but the platform SDK exposes nothing to build on.
    case blocked(reason: String)
    case forbidden(reason: String)

    public var isAvailable: Bool {
        if case .available = self { return true }
        return false
    }

    /// True when the capability is off only because our work is unfinished.
    public var isPlanned: Bool {
        if case .planned = self { return true }
        return false
    }

    /// True when no amount of Wawona-side work can enable this today.
    public var isBlocked: Bool {
        if case .blocked = self { return true }
        return false
    }
}

/// Platform product gates. Rust `src/domain` capabilities + `wawona_capability_gate`
/// own the matrix when linked; Swift `#if os` is SPM / tip-ahead fallback only.
/// Aligns with `.cursor/rules/wawona-platform-targets.mdc`.
public enum PlatformCapabilities: Sendable {
    private static func isFlagEnabled(_ name: String) -> Bool {
        guard let value = ProcessInfo.processInfo.environment[name] else { return false }
        return value == "1" || value.lowercased() == "true"
    }

    /// Policy: VM machine kinds are offered on macOS, iOS, iPadOS, visionOS,
    /// and Android; only tvOS and watchOS are forbidden.
    ///
    /// macOS product engine is Virtualization.framework via Relay (available).
    /// iOS / Android / Linux stay planned until Relay guest boot is green.
    public static var virtualMachineGate: CapabilityGate {
        if let rust = rustGate("vm") {
            return rust
        }
        #if os(tvOS) || os(watchOS)
        return .forbidden(reason: "VM machine kinds are not offered on tvOS/watchOS")
        #elseif os(macOS)
        return .available
        #else
        return .planned(flag: "WWN_VMS")
        #endif
    }

    public static var allowsVirtualMachine: Bool {
        switch virtualMachineGate {
        case .available:
            return true
        case .planned(let flag):
            // Developer opt-in once engines are embedded (WWN_VMS=1).
            return isFlagEnabled(flag)
        case .blocked, .forbidden:
            return false
        }
    }

    /// Same platform set as VMs. Planned, not shipping yet.
    ///
    /// iOS / iPadOS Mode A: OCI pull is userspace (`wwn-oci`); execution is
    /// container-in-VM via jitless UTM-SE-class interpreter (`wwn-vms`).
    /// Mode B (Sileo Mode B IPA only. Never App Store): same OCI + JIT UTM.
    /// Not Wasm Runtime packages. See docs/mode-a-b.md.
    public static var containerGate: CapabilityGate {
        if let rust = rustGate("container") {
            return rust
        }
        #if os(tvOS) || os(watchOS)
        return .forbidden(reason: "Container machine kinds are not offered on tvOS/watchOS")
        #elseif os(macOS)
        return .available
        #else
        return .planned(flag: "WWN_CONTAINERS")
        #endif
    }

    public static var allowsContainer: Bool {
        switch containerGate {
        case .available:
            return true
        case .planned(let flag):
            // Developer opt-in once engines are embedded (WWN_CONTAINERS=1).
            return isFlagEnabled(flag)
        case .blocked, .forbidden:
            return false
        }
    }

    /// Apple Containerization.framework and the Apple `container` CLI.
    ///
    /// This is the macOS execution engine only (Virtualization.framework,
    /// Apple silicon, macOS 15+ / 26 recommended). Other targets that allow
    /// container *machine kinds* use container-in-VM (`wwn-relay`), never this
    /// engine. Distinct from `containerGate`.
    public static var appleContainerizationGate: CapabilityGate {
        if let rust = rustGate("apple_containerization") {
            return rust
        }
        #if os(macOS)
        return .available
        #else
        return .forbidden(reason: "Apple Containerization.framework and the Apple container CLI are macOS-only")
        #endif
    }

    public static var allowsAppleContainerization: Bool { appleContainerizationGate.isAvailable }

    /// ANGLE / Vulkan / iland GL stack may be bundled and linked.
    ///
    /// tvOS and watchOS are not the same case, verified against the 26.5 SDKs:
    ///
    /// - **tvOS ships `Metal.framework` *and* `OpenGLES.framework`**, and
    ///   `CAMetalLayer` is available since tvOS 9. Both a Vulkan (MoltenVK) and
    ///   a GLES path are legal public API, so this is a porting job. The final
    ///   phase of the graphics plan, not a prohibition.
    /// - **watchOS ships no `Metal.framework` at all** (device or simulator),
    ///   no `OpenGLES.framework`, and `CAMetalLayer` is `API_UNAVAILABLE(watchos)`.
    ///   ANGLE and MoltenVK both terminate in Metal, so neither has a floor.
    ///   Do not use SpriteKit/SceneKit as a shader backdoor, and private Metal
    ///   would forfeit store compliance.
    ///
    /// tvOS: `.available` when this target was linked with MoltenVK and
    /// ANGLE (`WWN_TVOS_GPU_BUNDLED`). watchOS has no public Metal; Metal /
    /// MoltenVK / `CAMetalLayer` stay blocked. Watch *present* is SpriteKit
    /// (`watchPresentAcceleratorGate`). Watch *client* GLES/VK is a separate
    /// CPU ICD gate (`watchSoftwareGlesVkGate`): SwiftShader + ANGLE when
    /// bundled, never public Metal.
    public static var gpuStackGate: CapabilityGate {
        if let rust = rustGate("gpu") {
            #if os(tvOS) && WWN_TVOS_GPU_BUNDLED
            if case .planned = rust { return .available }
            #endif
            #if os(watchOS)
            if case .blocked = rust {
                return .blocked(reason: "watchOS SDK exposes no Metal.framework and CAMetalLayer is API_UNAVAILABLE(watchos)")
            }
            #endif
            return rust
        }
        #if os(tvOS)
        #if WWN_TVOS_GPU_BUNDLED
        return .available
        #else
        return .planned(flag: "WWN_TVOS_GPU")
        #endif
        #elseif os(watchOS)
        return .blocked(reason: "watchOS SDK exposes no Metal.framework and CAMetalLayer is API_UNAVAILABLE(watchos)")
        #else
        return .available
        #endif
    }

    public static var allowsGpuStack: Bool { gpuStackGate.isAvailable }

    /// watchOS client GLES/Vulkan via CPU SwiftShader (+ ANGLE) when the
    /// Watch app links that ICD (`WWN_WATCH_SWIFTSHADER_BUNDLED`). Present
    /// stays SpriteKit/SceneKit. Not MoltenVK. Not public Metal.
    public static var watchSoftwareGlesVkGate: CapabilityGate {
        if let rust = rustGate("watch_software_gles_vk") {
            return rust
        }
        #if os(watchOS)
        #if WWN_WATCH_SWIFTSHADER_BUNDLED
        return .available
        #else
        return .planned(flag: "WWN_WATCH_SWIFTSHADER")
        #endif
        #else
        return .forbidden(reason: "watch software GLES/VK is watchOS-only")
        #endif
    }

    public static var allowsWatchSoftwareGlesVk: Bool {
        watchSoftwareGlesVkGate.isAvailable
    }

    /// SpriteKit (default) GPU composite of Wayland SHM frames on watchOS.
    /// Not GLES, not Vulkan, not `CAMetalLayer`. `WWN_WATCH_SK_PRESENT=0`
    /// forces the CPU `Image` path for A/B. Research weak-link Metal is
    /// `WWN_WATCHOS_METAL` and never ships in the store Watch IPA.
    public static var watchPresentAcceleratorGate: CapabilityGate {
        if let rust = rustGate("watch_present") {
            return rust
        }
        #if os(watchOS)
        return .available
        #else
        return .forbidden(reason: "SpriteKit compositor present is watchOS-only")
        #endif
    }

    /// Relay WASI Runtime (`wwn-wasm` / later `wwn-relay`). Mandatory on every
    /// product target including watchOS. Apple mobile store execute is Pulley.
    public static var wasmRuntimeGate: CapabilityGate {
        if let rust = rustGate("wasm") {
            return rust
        }
        return .available
    }

    public static var allowsWasmRuntime: Bool { wasmRuntimeGate.isAvailable }

    /// CloudKit private database sync (`WWNCloudSync`): machines, prefs, env
    /// vars, shell HOME. Every Apple target, watchOS and tvOS included.
    public static var cloudKitSyncGate: CapabilityGate {
        if let rust = rustGate("cloudkit_sync") {
            return rust
        }
        #if canImport(Darwin)
        return .available
        #else
        return .forbidden(reason: "CloudKit sync is Apple-account only")
        #endif
    }

    /// iCloud Drive ubiquity HOME. Apple QA1935: Drive is unavailable on
    /// tvOS and watchOS (`ubiquityIdentityToken` is always nil there).
    public static var iCloudDriveHomeGate: CapabilityGate {
        if let rust = rustGate("icloud_drive_home") {
            return rust
        }
        #if os(tvOS) || os(watchOS)
        return .blocked(reason: "iCloud Drive is unavailable on this platform (QA1935)")
        #elseif os(iOS) || os(macOS) || os(visionOS)
        return .available
        #else
        return .forbidden(reason: "iCloud Drive is Apple-only")
        #endif
    }

    public static var allowsWatchPresentAccelerator: Bool {
        watchPresentAcceleratorGate.isAvailable
    }

    /// Runtime switch for the Watch SpriteKit presenter. Default on when the
    /// gate is available. `WWN_WATCH_SK_PRESENT=0` keeps SwiftUI Image blit.
    public static var watchPresentAcceleratorEnabled: Bool {
        #if os(watchOS)
        if let value = ProcessInfo.processInfo.environment["WWN_WATCH_SK_PRESENT"] {
            let lowered = value.lowercased()
            if lowered == "0" || lowered == "false" {
                return false
            }
        }
        if UserDefaults.standard.object(forKey: "SpritePresentAccelerator") != nil {
            return UserDefaults.standard.bool(forKey: "SpritePresentAccelerator")
        }
        return allowsWatchPresentAccelerator
        #else
        return false
        #endif
    }

    /// ANGLE / GLES clients (kmscube, opengl-cube, weston-simple-egl).
    /// tvOS ships ANGLE when `WWN_TVOS_GPU_BUNDLED`. watchOS uses CPU
    /// SwiftShader+ANGLE when `watchSoftwareGlesVkGate` is available (never
    /// public Metal / MoltenVK).
    public static var allowsGlesStack: Bool {
        #if os(watchOS)
        return allowsWatchSoftwareGlesVk
        #else
        return allowsGpuStack
        #endif
    }

    /// Machines / launcher ids that need a live OpenGL ES driver (ANGLE).
    public static let glesClientIds: Set<String> = [
        "kmscube",
        "gbm-es2-demo",
        "opengl-cube",
        "weston-simple-egl",
    ]

    /// Settings → Graphics OpenGL driver is a real GLES implementation, not None.
    public static var openGLDriverEnabled: Bool {
        guard allowsGlesStack else { return false }
        return UserDefaults.standard.string(forKey: "OpenGLDriver") != "none"
    }

    /// Desktop + LockScreen host replacement. Coming soon on macOS (Android is
    /// gated in Compose). App Store Apple-mobile builds keep this forbidden and
    /// must never mention alternate distribution paths in UI or strings.
    public static var desktopReplacementGate: CapabilityGate {
        if let rust = rustGate("desktop") {
            #if WWN_MODE_B && os(iOS)
            // Mode B tipa/Sileo compiles may still plan Desktop while store Rust says forbidden.
            return .planned(flag: "WWN_MODE_B_DESKTOP")
            #else
            return rust
            #endif
        }
        #if os(macOS)
        return .planned(flag: "WWN_DESKTOP_REPLACEMENT")
        #elseif WWN_MODE_B && os(iOS)
        return .planned(flag: "WWN_MODE_B_DESKTOP")
        #else
        return .forbidden(reason: "Desktop/LockScreen replacement is not offered in App Store Apple-mobile builds")
        #endif
    }

    public static var allowsDesktopReplacement: Bool { desktopReplacementGate.isAvailable }

    /// Wawona Swinging Bridge (formerly anowaW): host apps → Wayland over
    /// waypipe / nested compositor. Not Desktop/LockScreen.
    /// macOS + Android: Mode A+B planned. iOS/iPadOS: Mode B only (forbidden
    /// in store IPA). See docs/swinging-bridge.md.
    public static var swingingBridgeGate: CapabilityGate {
        if let rust = rustGate("swinging_bridge") {
            return rust
        }
        #if os(macOS)
        return .planned(flag: "WWN_SWINGING_BRIDGE")
        #elseif os(iOS)
        // Store IPA: no Swinging Bridge. Mode B is jailbreak / Sileo only.
        return .forbidden(reason: "Wawona Swinging Bridge on iOS/iPadOS is Mode B (jailbreak) only")
        #else
        return .forbidden(reason: "Wawona Swinging Bridge is macOS and Android (Mode A); iOS Mode B only outside store")
        #endif
    }

    public static var allowsSwingingBridge: Bool { swingingBridgeGate.isAvailable }

    /// - Warning: Deprecated name for ``allowsSwingingBridge``.
    public static var allowsAnowaW: Bool { allowsSwingingBridge }

    /// - Warning: Deprecated name for ``swingingBridgeGate``.
    public static var anowaWGate: CapabilityGate { swingingBridgeGate }

    /// Menubar / tray applet (NSStatusItem, AppIndicator, NotifyIcon).
    /// Forbidden on Apple mobile, Android notification shade, and web.
    public static var menubarTrayGate: CapabilityGate {
        if let rust = rustGate("menubar_tray") { return rust }
        #if os(macOS)
        return .available
        #else
        return .forbidden(reason: "Menubar/tray is desktop-only")
        #endif
    }

    /// Open at login / Login Items / XDG autostart.
    public static var openAtLoginGate: CapabilityGate {
        if let rust = rustGate("open_at_login") { return rust }
        #if os(macOS)
        return .available
        #else
        return .forbidden(reason: "Open at Login is desktop-only")
        #endif
    }

    /// Check for Updates (GitHub / Play). Forbidden on Apple-mobile Mode A
    /// (App Store / TestFlight only).
    public static var appUpdatesGate: CapabilityGate {
        if let rust = rustGate("app_updates") { return rust }
        #if os(macOS)
        return .available
        #else
        return .forbidden(reason: "In-app updates are not offered on this host")
        #endif
    }

    /// launchd / systemd user units / background services.
    public static var backgroundServicesGate: CapabilityGate {
        if let rust = rustGate("background_services") { return rust }
        #if os(macOS)
        return .available
        #else
        return .forbidden(reason: "Background services are desktop-only")
        #endif
    }

    /// Host privacy prompts / Settings deep links (TCC, runtime permissions).
    public static var hostPermissionsGate: CapabilityGate {
        if let rust = rustGate("host_permissions") { return rust }
        #if os(macOS) || os(iOS) || os(visionOS)
        return .available
        #elseif os(tvOS) || os(watchOS)
        return .planned(flag: "WWN_HOST_PERMISSIONS")
        #else
        return .planned(flag: "WWN_HOST_PERMISSIONS")
        #endif
    }

    /// Client-side decorations (CSD) need windowless custom chrome. Product
    /// hosts: **macOS** and **Windows** only (`ALL_TARGETS`). Exact Contract
    /// gates Windows via `showCsdDecorationSettings`. This Apple Swift mirror
    /// is macOS-only. Every other target always SSD (fill-primary / no
    /// windowless CSD). See Force SSD per-machine (#120) and
    /// `.cursor/rules/wawona-platform-targets.mdc`.
    public static var supportsClientSideDecorations: Bool {
        #if os(macOS)
        return true
        #else
        return false
        #endif
    }

    /// One host window/scene per Wayland client (macOS NSWindow parity).
    /// Required on iPadOS + visionOS; optional elsewhere. iPad uses
    /// `UIApplicationSupportsMultipleScenes` (not iPadOS 26; 26 only adds
    /// window control chrome). Gates Default Start Type Prompt / New Window.
    public static var allowsMultiWindowScenes: Bool {
        #if os(visionOS)
        return true
        #elseif os(iOS)
        #if canImport(UIKit)
        return UIDevice.current.userInterfaceIdiom == .pad
        #else
        return false
        #endif
        #elseif os(macOS)
        return true
        #else
        return false
        #endif
    }

    /// In-window tab strip: one tab per Wayland client toplevel (never Shell),
    /// with a Safari-style per-tab close. Phone, tvOS, and the iPad primary
    /// scene. A dedicated iPad scene does not use this strip. watchOS is
    /// single-client (stub WM). Android has its own Compose tab strip.
    public static var allowsClientTabs: Bool {
        #if os(tvOS)
        return true
        #elseif os(watchOS)
        // watchOS runs a single client at a time (stub host WM, no tab surface);
        // native + remote only per wawona-platform-targets. No tab consumer.
        return false
        #elseif os(iOS) || os(visionOS)
        // Phone, iPad primary scene, visionOS (multi-scene fill-primary).
        return true
        #else
        return false
        #endif
    }

    /// How xdg maximize / fullscreen / minimize map onto the host.
    /// - `nativeAppKit`: macOS NSWindow zoom / toggleFullScreen / miniaturize
    /// - `fillPrimary`: host owns geometry; max/fs = fill compositor surface +
    ///   sync xdg state; minimize = hide host chrome → Machines (session lives);
    ///   Focus reverses minimize. Used on iOS phone, tvOS, Android.
    /// - `multiSceneFillPrimary`: same fill-primary semantics, one host
    ///   window/scene per Wayland client (iPadOS / visionOS).
    /// - `stub`: watchOS mini server ignores WM requests.
    public enum HostWindowManagerPolicy: String, Sendable {
        case nativeAppKit
        case fillPrimary
        case multiSceneFillPrimary
        case stub
    }

    public static var hostWindowManagerPolicy: HostWindowManagerPolicy {
        #if os(macOS)
        return .nativeAppKit
        #elseif os(watchOS)
        return .stub
        #elseif os(visionOS)
        return .multiSceneFillPrimary
        #elseif os(iOS)
        return allowsMultiWindowScenes ? .multiSceneFillPrimary : .fillPrimary
        #elseif os(tvOS)
        return .fillPrimary
        #else
        return .fillPrimary
        #endif
    }

    /// Host cannot resize floating Wayland frames (UIKit / Android fill-primary).
    public static var hostOwnsWindowGeometry: Bool {
        switch hostWindowManagerPolicy {
        case .nativeAppKit: return false
        case .fillPrimary, .multiSceneFillPrimary, .stub: return true
        }
    }

    public static var availableMachineTypes: [MachineType] {
        MachineType.selectableCases.filter { type in
            switch type {
            case .virtualMachine: return allowsVirtualMachine
            case .container: return allowsContainer
            case .native: return true
            case .wasm, .sshWaypipe, .sshTerminal: return false
            }
        }
    }

    /// Types a user may configure. Planned VM/container backends remain
    /// selectable so a profile can be prepared and synced before its runtime
    /// bundle becomes available; forbidden targets never expose them.
    /// Only Native Shell / Virtual Machine / Container appear in the picker.
    public static var creatableMachineTypes: [MachineType] {
        MachineType.selectableCases.filter { type in
            let gate: CapabilityGate?
            switch type {
            case .virtualMachine: gate = virtualMachineGate
            case .container: gate = containerGate
            case .native: gate = nil
            case .wasm, .sshWaypipe, .sshTerminal: return false
            }
            guard let gate else { return true }
            switch gate {
            case .forbidden, .blocked: return false
            case .available, .planned: return true
            }
        }
    }

    public static func allowsMachineType(_ type: MachineType) -> Bool {
        availableMachineTypes.contains(type)
    }

    private static var rustPlatformSlug: String {
        #if os(macOS)
        "macos"
        #elseif os(iOS)
        "ios"
        #elseif os(tvOS)
        "tvos"
        #elseif os(watchOS)
        "watchos"
        #elseif os(visionOS)
        "visionos"
        #else
        "linux"
        #endif
    }

    /// C trampoline in `src/domain/c_api.rs`. SPM tests without rust keep
    /// the Swift `#if os` fallback.
    private static func rustGate(_ feature: String) -> CapabilityGate? {
        #if canImport(Darwin)
        typealias GateFn = @convention(c) (UnsafePointer<CChar>?, UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?
        typealias FreeFn = @convention(c) (UnsafeMutablePointer<CChar>?) -> Void
        guard
            let gateSym = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "wawona_capability_gate"),
            let freeSym = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "wawona_domain_string_free")
        else {
            return nil
        }
        let gate = unsafeBitCast(gateSym, to: GateFn.self)
        let free = unsafeBitCast(freeSym, to: FreeFn.self)
        return rustPlatformSlug.withCString { cPlatform in
            feature.withCString { cFeature in
                guard let raw = gate(cPlatform, cFeature) else { return nil }
                defer { free(raw) }
                switch String(cString: raw) {
                case "available":
                    return .available
                case "planned":
                    let flag: String
                    switch feature {
                    case "vm", "virtual_machine": flag = "WWN_VMS"
                    case "container": flag = "WWN_CONTAINERS"
                    case "desktop": flag = "WWN_DESKTOP_REPLACEMENT"
                    case "swinging_bridge": flag = "WWN_SWINGING_BRIDGE"
                    case "gpu", "gpu_stack": flag = "WWN_TVOS_GPU"
                    default: flag = "WWN_\(feature.uppercased())"
                    }
                    return .planned(flag: flag)
                case "blocked":
                    return .blocked(reason: "rust \(feature)")
                case "forbidden":
                    return .forbidden(reason: "rust \(feature) forbidden on \(rustPlatformSlug)")
                default:
                    return nil
                }
            }
        }
        #else
        return nil
        #endif
    }
}
