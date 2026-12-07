#if os(macOS) || os(iOS) || os(tvOS) || os(visionOS)
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import Foundation
import SwiftUI
import WawonaModel

/// SwiftUI bridge over the shared ObjC settings inventory (`WWNPreferences`
/// `buildSections`). Reads and writes the exact `NSUserDefaults` keys the
/// AppKit settings window used, so the unified SwiftUI window and the iOS
/// settings UI stay in sync on one source of truth.
///
/// Write semantics mirror `WWNPreferencesContent act:` (switch/popup commit,
/// auth-method integer storage, section rebuilds, iCloud routing).
/// Not `@MainActor`: iOS/tvOS/visionOS construct this from an ObjC trampoline.
final class WWNSettingsValueModel: ObservableObject {
    static let shared = WWNSettingsValueModel()

    /// Snapshot of `WWNPreferences.sections`. Rebuilt when a change invalidates
    /// the section layout (SSH auth method, virtual cursor).
    @Published private(set) var sections: [WWNPreferencesSection] = []

    /// One-shot notice after a Settings action (Generate Key, etc.).
    @Published private(set) var actionNoticeTitle: String = "Settings"
    @Published private(set) var actionNoticeMessage: String?

    /// Present Toolbar Keys customize sheet (iOS / tvOS / visionOS).
    @Published var presentToolbarKeysSettings: Bool = false

    private let defaults = UserDefaults.standard
    private let globalSnapshotKey = "wawona.globalSettingsSnapshot.v1"
    private var observers: [NSObjectProtocol] = []
    /// UIKit may synchronously send defaults notifications while SwiftUI is
    /// reconciling a control's binding. Coalesce redraw requests onto the next
    /// main-loop turn so a setting write never publishes during a view update.
    private var objectChangeQueued = false
    private var commitQueued = false
    private var sectionReloadQueued = false

    /// Keys whose change rebuilds `WWNPreferences.sections` (matching the
    /// AppKit `act:` behavior).
    private let sectionRebuildKeys: Set<String> = [
        "SSHAuthMethod",
        "WaypipeSSHAuthMethod",
        kWWNPrefsRenderMacOSPointer,
    ]

    init() {
        reloadSections()
        seedGlobalSnapshotIfNeeded()
        observers = [
            NotificationCenter.default.addObserver(
                forName: UserDefaults.didChangeNotification,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                self?.queueObjectChange()
            },
            NotificationCenter.default.addObserver(
                forName: .wawonaPreferencesDidSave,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                self?.queueObjectChange()
            },
            NotificationCenter.default.addObserver(
                forName: .WWNMachineProfilesChanged,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                self?.queueCommit(rebuild: true)
            },
        ]
    }

    func reloadSections() {
        sections = WWNPreferences.sharedPreferences.sections
    }

    // MARK: - Item accessors (KVC: ObjC items are declared nonnull but some
    // rows are built with nil key/desc, which would trap on direct access).

    func itemTitle(_ item: WWNSettingItem) -> String {
        item.value(forKey: "title") as? String ?? ""
    }

    func itemDescription(_ item: WWNSettingItem) -> String {
        item.value(forKey: "desc") as? String ?? ""
    }

    func itemKey(_ item: WWNSettingItem) -> String {
        item.value(forKey: "key") as? String ?? ""
    }

    private func options(_ item: WWNSettingItem) -> [String] {
        item.value(forKey: "options") as? [String] ?? []
    }

    private func optionValues(_ item: WWNSettingItem) -> [String] {
        item.value(forKey: "optionValues") as? [String] ?? []
    }

    private func itemDefault(_ item: WWNSettingItem) -> Any? {
        item.value(forKey: "defaultValue")
    }

    private func isAuthMethodKey(_ key: String) -> Bool {
        key == "SSHAuthMethod" || key == "WaypipeSSHAuthMethod"
    }

    // MARK: - Value reads

    func stringValue(for item: WWNSettingItem) -> String {
        let key = itemKey(item)
        if !key.isEmpty, let stored = defaults.object(forKey: key) {
            if let string = stored as? String {
                return string
            }
            if let number = stored as? NSNumber {
                return number.stringValue
            }
        }
        if let def = itemDefault(item) {
            return String(describing: def)
        }
        return ""
    }

    func boolValue(for item: WWNSettingItem) -> Bool {
        let key = itemKey(item)
        if defaults.object(forKey: key) != nil {
            return defaults.bool(forKey: key)
        }
        return (itemDefault(item) as? NSNumber)?.boolValue ?? false
    }

    func popupOptions(for item: WWNSettingItem) -> [String] {
        options(item)
    }

    /// Selected index for a popup row: stored integer for auth-method keys,
    /// otherwise the stored optionValue / option title.
    func popupIndex(for item: WWNSettingItem) -> Int {
        let opts = options(item)
        guard !opts.isEmpty else { return 0 }
        let key = itemKey(item)
        if isAuthMethodKey(key) {
            let idx = defaults.integer(forKey: key)
            return idx >= 0 && idx < opts.count ? idx : 0
        }
        let stored = stringValue(for: item)
        let vals = optionValues(item)
        if !vals.isEmpty {
            if let i = vals.firstIndex(of: stored) { return i }
            if let i = opts.firstIndex(of: stored) { return i }
        } else if let i = opts.firstIndex(of: stored) {
            return i
        }
        if let def = itemDefault(item) as? String, let i = opts.firstIndex(of: def) {
            return i
        }
        return 0
    }

    /// True when a password row has a stored value (button shows "Change…").
    func hasPassword(for item: WWNSettingItem) -> Bool {
        !passwordValue(for: item).isEmpty
    }

    /// Current password / passphrase for an editor page.
    func passwordValue(for item: WWNSettingItem) -> String {
        let prefs = WWNPreferencesManager.sharedManager()
        switch itemKey(item) {
        case "WaypipeSSHPassword", "SSHPassword":
            let waypipe = prefs.waypipeSSHPassword()
            let ssh = prefs.sshPassword()
            return waypipe.isEmpty ? ssh : waypipe
        case "WaypipeSSHKeyPassphrase", "SSHKeyPassphrase":
            let waypipe = prefs.waypipeSSHKeyPassphrase()
            let ssh = prefs.sshKeyPassphrase()
            return waypipe.isEmpty ? ssh : waypipe
        default:
            return ""
        }
    }

    func clearActionNotice() {
        actionNoticeMessage = nil
    }

    /// Run a Settings button row. Prefer `actionBlock` when set; else known keys.
    func performButtonAction(for item: WWNSettingItem) {
        if let block = item.actionBlock {
            block()
            return
        }
        switch itemKey(item) {
        case "SSHGenerateKey":
            generateSSHKey()
        case "ToolbarKeysCustomize":
            #if os(iOS) || os(tvOS) || os(visionOS)
            presentToolbarKeysSettings = true
            #else
            presentActionNotice(
                title: "Toolbar Keys",
                message: "Customize Toolbar Keys on iPhone, iPad, or Android."
            )
            #endif
        case "CopyRecentLogs":
            WWNDiagnosticReport.copyRecentLogs(machineOnly: false)
        case "CopyMachineLogs":
            WWNDiagnosticReport.copyRecentLogs(machineOnly: true)
        default:
            break
        }
    }

    private func generateSSHKey() {
        let keyType = defaults.string(forKey: "SSHKeyType") ?? "ed25519"
        let passphrase = WWNPreferencesManager.sharedManager().sshKeyPassphrase()
        do {
            let path = try WWNSSHKeygen.generateKeyType(keyType, passphrase: passphrase)
            let prefs = WWNPreferencesManager.sharedManager()
            prefs.setSshKeyPath(path)
            prefs.setSshAuthMethod(1)
            defaults.set(path, forKey: "SSHKeyPath")
            defaults.set(path, forKey: "WaypipeSSHKeyPath")
            recordGlobalValue(path, forKey: "SSHKeyPath")
            commit(rebuild: true)
            presentActionNotice(
                title: "SSH Key Generated",
                message: "Private key saved to:\n\(path)\n\nPublic key: \(path).pub"
            )
        } catch {
            presentActionNotice(
                title: "Could Not Generate Key",
                message: error.localizedDescription
            )
        }
    }

    private func presentActionNotice(title: String, message: String) {
        if !Thread.isMainThread {
            DispatchQueue.main.async { [weak self] in
                self?.presentActionNotice(title: title, message: message)
            }
            return
        }
        actionNoticeTitle = title
        actionNoticeMessage = message
    }

    // MARK: - Value writes (mirror `act:`)

    func setString(_ value: String, for item: WWNSettingItem) {
        let key = itemKey(item)
        guard !key.isEmpty else { return }
        defaults.set(value, forKey: key)
        recordGlobalValue(value, forKey: key)
        commit(rebuild: false)
    }

    func integerValue(for item: WWNSettingItem) -> Int {
        let spec = numberSpec(for: item)
        let parsed = Int(stringValue(for: item)) ?? spec.defaultValue
        return min(max(parsed, spec.range.lowerBound), spec.range.upperBound)
    }

    func setInteger(_ value: Int, for item: WWNSettingItem) {
        let key = itemKey(item)
        guard !key.isEmpty else { return }
        let spec = numberSpec(for: item)
        let clamped = min(max(value, spec.range.lowerBound), spec.range.upperBound)
        if key == "SSHPort" {
            WWNPreferencesManager.sharedManager().setSshPort(clamped)
        } else {
            defaults.set(clamped, forKey: key)
        }
        recordGlobalValue(clamped, forKey: key)
        commit(rebuild: false)
    }

    func setNumberText(_ text: String, for item: WWNSettingItem) {
        let spec = numberSpec(for: item)
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty && spec.allowsEmpty {
            defaults.removeObject(forKey: itemKey(item))
            recordGlobalValue("", forKey: itemKey(item))
            commit(rebuild: false)
            return
        }
        setInteger(Int(trimmed) ?? spec.defaultValue, for: item)
    }

    func setBool(_ value: Bool, for item: WWNSettingItem) {
        let key = itemKey(item)
        guard !key.isEmpty else { return }
        #if (os(iOS) || os(macOS) || os(visionOS)) && !os(tvOS) && !os(watchOS)
        if key == WWNRootfsICloudSyncPreferenceKey {
            // iCloud sync is routed through the rootfs provider (it can fail).
            // ObjC `NSError **` imports as `throws` in Swift. tvOS/watchOS: no Drive.
            do {
                try WWNRootfsProvider.setICloudSyncEnabled(value)
            } catch {
                #if os(macOS)
                let alert = NSAlert()
                alert.messageText = "iCloud Sync Failed"
                alert.informativeText = error.localizedDescription
                alert.runModal()
                #endif
            }
            commit(rebuild: false)
            return
        }
        #endif
        defaults.set(value, forKey: key)
        recordGlobalValue(value, forKey: key)
        if key == "ForceServerSideDecorations" {
            // Live compositor reaction (same notification WawonaPreferences
            // save() posts for the SwiftUI machine settings).
            NotificationCenter.default.post(
                name: Notification.Name("WWNForceSSDChangedNotification"),
                object: nil
            )
        }
        syncToolbarHostOptionsIfNeeded(key: key)
        commit(rebuild: sectionRebuildKeys.contains(key))
    }

    func setPopupIndex(_ index: Int, for item: WWNSettingItem) {
        let key = itemKey(item)
        guard !key.isEmpty else { return }
        let opts = options(item)
        guard index >= 0 && index < opts.count else { return }
        if isAuthMethodKey(key) {
            defaults.set(index, forKey: key)
            recordGlobalValue(index, forKey: key)
        } else {
            let vals = optionValues(item)
            let value = vals.isEmpty ? opts[index] : vals[index]
            defaults.set(value, forKey: key)
            recordGlobalValue(value, forKey: key)
        }
        syncToolbarHostOptionsIfNeeded(key: key)
        commit(rebuild: sectionRebuildKeys.contains(key))
    }

    /// Push Global Settings toolbar prefs into `KeyboardToolbarManager`.
    private func syncToolbarHostOptionsIfNeeded(key: String) {
        // ToolbarKeys UIKit views ship on iOS/iPadOS only (their haptics,
        // ultraThinMaterial and UIScreen are unavailable on tvOS/visionOS).
        #if os(iOS)
        let toolbarKeys: Set<String> = [
            kWWNPrefsPersistentToolbar,
            kWWNPrefsShowToolbarWithHardwareKeyboard,
            kWWNPrefsToolbarThemeAware,
            kWWNPrefsToolbarChromeStyle,
            kWWNPrefsToolbarArrowJoystickMode,
        ]
        guard toolbarKeys.contains(key) else { return }
        // KeyboardToolbarManager is @MainActor; this model is not (ObjC trampoline).
        DispatchQueue.main.async {
            KeyboardToolbarManager.shared.reloadHostOptionsFromDefaults()
        }
        #endif
    }

    func setPassword(_ password: String, for item: WWNSettingItem) {
        // Same WWNPreferencesManager setters the AppKit password dialog used.
        // (The manager exposes getter/setter method pairs, not @properties.)
        let prefs = WWNPreferencesManager.sharedManager()
        switch itemKey(item) {
        case "WaypipeSSHPassword":
            prefs.setWaypipeSSHPassword(password)
        case "WaypipeSSHKeyPassphrase":
            prefs.setWaypipeSSHKeyPassphrase(password)
        case "SSHPassword":
            prefs.setSshPassword(password)
        case "SSHKeyPassphrase":
            prefs.setSshKeyPassphrase(password)
        default:
            break
        }
        recordGlobalValue(password, forKey: itemKey(item))
        commit(rebuild: false)
    }

    /// Keep every reader in sync after a defaults write: refresh the Swift
    /// `WawonaPreferences` in-memory model (per-machine editors read it) and
    /// post the same notifications the AppKit window posted.
    private func commit(rebuild: Bool) {
        queueCommit(rebuild: rebuild)
    }

    private func queueObjectChange() {
        if !Thread.isMainThread {
            DispatchQueue.main.async { [weak self] in self?.queueObjectChange() }
            return
        }
        guard !objectChangeQueued else { return }
        objectChangeQueued = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.objectChangeQueued = false
            self.objectWillChange.send()
        }
    }

    private func queueCommit(rebuild: Bool) {
        if !Thread.isMainThread {
            DispatchQueue.main.async { [weak self] in self?.queueCommit(rebuild: rebuild) }
            return
        }
        sectionReloadQueued = sectionReloadQueued || rebuild
        guard !commitQueued else { return }
        commitQueued = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.commitQueued = false
            let shouldReloadSections = self.sectionReloadQueued
            self.sectionReloadQueued = false

            if shouldReloadSections {
                WWNPreferences.sharedPreferences.rebuildSections()
                self.reloadSections()
            }
            WawonaPreferences.shared.load()
            NotificationCenter.default.post(
                name: Notification.Name("WWNPreferencesChanged"),
                object: nil
            )
            NotificationCenter.default.post(name: .wawonaPreferencesDidSave, object: nil)
            self.queueObjectChange()
        }
    }

    private func recordGlobalValue(_ value: Any, forKey key: String) {
        var snapshot = defaults.dictionary(forKey: globalSnapshotKey) ?? [:]
        snapshot[key] = value
        defaults.set(snapshot, forKey: globalSnapshotKey)
    }

    private func seedGlobalSnapshotIfNeeded() {
        guard defaults.dictionary(forKey: globalSnapshotKey) == nil else { return }
        var snapshot: [String: Any] = [:]
        for section in sections {
            for item in section.items {
                let key = itemKey(item)
                guard !key.isEmpty else { continue }
                if let stored = defaults.object(forKey: key) {
                    snapshot[key] = stored
                } else if let defaultValue = itemDefault(item) {
                    snapshot[key] = defaultValue
                }
            }
        }
        defaults.set(snapshot, forKey: globalSnapshotKey)
    }

    // MARK: - Row helpers

    func placeholder(for item: WWNSettingItem) -> String? {
        let key = itemKey(item)
        if key == "WaypipeRemoteCommand" { return "e.g. foot (on the guest)" }
        if key.contains("Host") { return "Remote host address" }
        if key.contains("User") { return "SSH username" }
        if key.contains("Path") { return "Enter path..." }
        return nil
    }

    struct NumberSpec {
        let range: ClosedRange<Int>
        let defaultValue: Int
        let allowsEmpty: Bool
        let step: Int
        let promptText: String
    }

    func numberSpec(for item: WWNSettingItem) -> NumberSpec {
        switch itemKey(item) {
        case "SSHPort":
            return NumberSpec(
                range: 1...65535,
                defaultValue: 22,
                allowsEmpty: false,
                step: 1,
                promptText: "22"
            )
        case "MachineVMVsockPort", "ContainerVsockPort":
            return NumberSpec(
                range: 1...65535,
                defaultValue: 1024,
                allowsEmpty: false,
                step: 1,
                promptText: "1024"
            )
        case "WaylandDisplayNumber":
            return NumberSpec(
                range: 0...255,
                defaultValue: 0,
                allowsEmpty: false,
                step: 1,
                promptText: "0"
            )
        case "WaypipeCompressLevel":
            return NumberSpec(
                range: 1...22,
                defaultValue: 7,
                allowsEmpty: false,
                step: 1,
                promptText: "7"
            )
        case "WaypipeThreads":
            return NumberSpec(
                range: 0...64,
                defaultValue: 0,
                allowsEmpty: false,
                step: 1,
                promptText: "Auto (0)"
            )
        case "WaypipeVideoBpf":
            return NumberSpec(
                range: 1_000...100_000,
                defaultValue: 5_000,
                allowsEmpty: true,
                step: 1_000,
                promptText: "Auto (5000)"
            )
        default:
            return NumberSpec(
                range: 0...65_535,
                defaultValue: 0,
                allowsEmpty: false,
                step: 1,
                promptText: "0"
            )
        }
    }

    func textPrompt(for item: WWNSettingItem) -> String {
        switch itemKey(item) {
        case "SSHHost": return "e.g. 192.168.1.100 or host.local"
        case "SSHUser": return "e.g. user or root"
        case "SSHKeyPath", "WaypipeSSHKeyPath": return "e.g. ~/.ssh/id_ed25519"
        case "SSHKeyPassphrase", "WaypipeSSHKeyPassphrase": return "Passphrase"
        case "WaypipeTitlePrefix": return "e.g. Remote:"
        case "WaypipeSecCtx": return "e.g. default"
        case "RemoteCommand", "SSHCommand": return "e.g. foot (on the guest)"
        default: return ""
        }
    }

    func actionPresentation(for item: WWNSettingItem) -> (title: String, systemImage: String) {
        switch itemKey(item) {
        case "EnvironmentManage": return ("Open", "list.bullet.rectangle")
        case "RootfsResetDotfiles": return ("Reset", "arrow.counterclockwise")
        case "RootfsReinstallSystem": return ("Reset", "arrow.counterclockwise")
        case "RootfsImportFile": return ("Import", "square.and.arrow.down")
        case "ToolbarKeysCustomize": return ("Customize", "keyboard")
        case "WatchCompanionSend": return ("Choose File", "applewatch.and.arrow.forward")
        case "DesktopReplacementSipHowTo": return ("Learn More", "info.circle")
        case "DesktopReplacementTakeOver": return ("Replace Now", "rectangle.inset.filled")
        case "WaypipePreview": return ("Preview", "terminal")
        case "SSHPingHost": return ("Ping", "network")
        case "SSHTestConnection": return ("Test", "checkmark.shield")
        case "SSHGenerateKey": return ("Generate", "key")
        case "SSHImportGPGKey": return ("Import", "square.and.arrow.down")
        case "CopyRecentLogs": return ("Copy Logs", "doc.on.doc")
        case "CopyMachineLogs": return ("Copy", "doc.on.doc")
        case "ReportGitHubIssue": return ("Report", "ladybug")
        default: return ("Run", "play")
        }
    }

    func linkPresentation(for item: WWNSettingItem) -> (title: String, systemImage: String) {
        let configured = item.value(forKey: "buttonTitle") as? String
        return (configured?.isEmpty == false ? configured! : "Open", "arrow.up.right.square")
    }

    func copyValueToPasteboard(_ item: WWNSettingItem) {
        let value = stringValue(for: item)
        #if os(macOS)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(value, forType: .string)
        #elseif !os(tvOS)
        UIPasteboard.general.string = value
        #endif
    }

    // MARK: - Bindings

    func boolBinding(for item: WWNSettingItem) -> Binding<Bool> {
        Binding(
            get: { [weak self] in self?.boolValue(for: item) ?? false },
            set: { [weak self] newValue in
                DispatchQueue.main.async {
                    self?.setBool(newValue, for: item)
                }
            }
        )
    }

    func stringBinding(for item: WWNSettingItem) -> Binding<String> {
        Binding(
            get: { [weak self] in self?.stringValue(for: item) ?? "" },
            set: { [weak self] newValue in
                DispatchQueue.main.async {
                    self?.setString(newValue, for: item)
                }
            }
        )
    }

    func integerBinding(for item: WWNSettingItem) -> Binding<Int> {
        Binding(
            get: { [weak self] in self?.integerValue(for: item) ?? 0 },
            set: { [weak self] newValue in self?.setInteger(newValue, for: item) }
        )
    }

    func popupBinding(for item: WWNSettingItem) -> Binding<Int> {
        Binding(
            get: { [weak self] in self?.popupIndex(for: item) ?? 0 },
            set: { [weak self] newIndex in
                DispatchQueue.main.async {
                    self?.setPopupIndex(newIndex, for: item)
                }
            }
        )
    }
}
#endif
