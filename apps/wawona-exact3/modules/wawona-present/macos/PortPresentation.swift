#if os(macOS)
import AppKit
import SwiftUI
import ExactAppModules
import AVFoundation
import Security
import ServiceManagement

// Resolve Auto when opening, so changes to Settings and full screen take effect.
func portPresentationMode(
    _ mode: String, preference: NSWindow.UserTabbingPreference, fullScreen: Bool
) -> String {
    guard mode == "auto" else { return mode }
    return preference == .always || (preference == .inFullScreen && fullScreen) ? "tab" : "window"
}

/// Session lifetime belongs to the client, independent of Contract route remounts.
@MainActor final class PortSession: NSObject {
    static let shared = PortSession()
    weak var surface: NSWindow?
    weak var controls: PortControls?
    var child: Process?
    var appearance: NSKeyValueObservation?
    var appearancePipe: Pipe?
    func sendAppearance() {
        let dark = NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        try? appearancePipe?.fileHandleForWriting.write(contentsOf: Data([dark ? 68 : 76]))
    }
    var running: Bool { child?.isRunning == true }

    @objc func merge() {
        guard let owner = controls?.window, let surface else { return }
        RootlessPresentRouter.shared.join(surface, to: owner)
        controls?.refresh()
    }

    @objc func stop() {
        if running { child?.terminate() }
    }

    @objc func start() {
        guard let controls, let owner = controls.window else { return }
        if running {
            surface?.makeKeyAndOrderFront(nil)
            return
        }
        var mode = portPresentationMode(
            controls.behavior, preference: NSWindow.userTabbingPreference,
            fullScreen: owner.styleMask.contains(.fullScreen))
        if mode == "ask" {
            let alert = NSAlert()
            alert.messageText = "Open GTK Hello"
            alert.addButton(withTitle: "New Window")
            alert.addButton(withTitle: "New Tab")
            alert.addButton(withTitle: "Cancel")
            switch alert.runModal() {
            case .alertFirstButtonReturn: mode = "window"
            case .alertSecondButtonReturn: mode = "tab"
            default: return
            }
        }
        let client = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/gtk-shm-hello")
        guard FileManager.default.isExecutableFile(atPath: client.path) else {
            controls.note.stringValue = "GTK Hello is missing from this build."
            return
        }
        guard let dir = CompositorHostInProcess.preparePort(forceSSD: controls.ssd) else {
            controls.note.stringValue = "Wayland socket unavailable."
            return
        }
        let process = Process()
        process.executableURL = client
        var env = ProcessInfo.processInfo.environment
        let defaults = UserDefaults.standard
        for (key, value) in defaults.dictionary(forKey: "PortEnvironment") ?? [:] {
            env[key] = value as? String
        }
        switch controls.graphics == "inherit" ? defaults.string(forKey: "PortGL") : controls.graphics {
        case "ANGLE":
            env["ANGLE_DEFAULT_PLATFORM"] = "metal"
            env.removeValue(forKey: "MESA_LOADER_DRIVER_OVERRIDE")
        default:
            env["MESA_LOADER_DRIVER_OVERRIDE"] = "zink"
        }
        env.removeValue(forKey: "GTK_THEME")
        env["WAWONA_APPEARANCE_PIPE"] = "1"
        let pipe = Pipe()
        process.standardInput = pipe
        WWNPresentSessionBox.retinaOverride = controls.retina
        WWNPresentSessionBox.session.withCurrent { core in
            wwnAdvertiseHostOutputScale(core)
            setSeatMode(core, controls.seat)
            setEmulation(core, controls.emulate)
        }
        env["WAYLAND_DISPLAY"] = "wayland-0"
        env["XDG_RUNTIME_DIR"] = dir
        env["GDK_BACKEND"] = "wayland"
        env["GSK_RENDERER"] = "cairo"
        if controls.ssd { env["GTK_CSD"] = "0" }
        process.environment = env
        let tab = mode == "tab"
        RootlessPresentRouter.shared.didOpenToplevel = { [weak self, weak owner] window in
            guard let self else { return }
            RootlessPresentRouter.shared.didOpenToplevel = nil
            self.surface = window
            if tab, let owner {
                RootlessPresentRouter.shared.join(window, to: owner)
            }
            self.controls?.refresh()
        }
        process.terminationHandler = { finished in
            DispatchQueue.main.async {
                let session = PortSession.shared
                guard session.child === finished else { return }
                RootlessPresentRouter.shared.didOpenToplevel = nil
                WWNPresentSessionBox.retinaOverride = nil
                session.appearance = nil
                session.appearancePipe = nil
                session.child = nil
                session.surface = nil
                session.controls?.refresh()
                if finished.terminationStatus != 0 && finished.terminationReason == .exit {
                    session.controls?.note.stringValue = "GTK exited (\(finished.terminationStatus))."
                }
            }
        }
        do {
            try process.run()
            child = process
            appearancePipe = pipe
            sendAppearance()
            appearance = NSApp.observe(\.effectiveAppearance, options: [.new]) { _, _ in
                DispatchQueue.main.async { PortSession.shared.sendAppearance() }
            }
            controls.refresh()
        } catch {
            RootlessPresentRouter.shared.didOpenToplevel = nil
            WWNPresentSessionBox.retinaOverride = nil
            controls.note.stringValue = error.localizedDescription
        }
    }
}

@MainActor final class PortControls: NSStackView {
    private var previousCommand = ""
    func configure(_ props:[String:String]){
            self.graphics = props["graphics"] ?? "inherit"
            self.retina = props["scale-mode"].flatMap { Bool($0) }
            self.seat = props["touch"] == "touchpad" ? 2 : props["touch"] == "single" ? 1 : 0
            self.emulate = props["emulate"] == "true"
            self.behavior = props["info-mode"] ?? props["client-key"] ?? "window"
            self.ssd = props["force-ssd"] == "true"
            self.isHidden = (props["selection"] ?? props["machine-id"]) != "ports-gtk"
            let command = props["port-command"] ?? ""
            if command != previousCommand {
                previousCommand = command
                self.pending = command
                self.consume()
            }
            self.refresh()
    }
    var graphics = "inherit"
    var retina: Bool?
    var behavior = "window"
    var ssd = false
    var seat: UInt32 = 0
    var emulate = true
    var pending = ""
    func consume() {
        guard window != nil, !pending.isEmpty else { return }
        let command = pending
        pending = ""
        DispatchQueue.main.async { [weak self] in
            guard let self, self.window != nil else { return }
            PortSession.shared.controls = self
            if command == "start" { PortSession.shared.start() }
            if command == "stop" { PortSession.shared.stop() }
        }
    }
    let launch = NSButton(title: "Start", target: PortSession.shared, action: #selector(PortSession.start))
    let merge = NSButton(title: "Move to Tab", target: PortSession.shared, action: #selector(PortSession.merge))
    let stop = NSButton(title: "Stop", target: PortSession.shared, action: #selector(PortSession.stop))
    let note = NSTextField(labelWithString: "")
    override init(frame: NSRect) {
        super.init(frame: frame)
        orientation = .horizontal
        alignment = .centerY
        launch.bezelStyle = .push
        if #available(macOS 26.0, *) { launch.borderShape = .capsule }
        launch.bezelColor = .systemBlue
        launch.controlSize = .large
        stop.bezelStyle = .push
        merge.bezelStyle = .push
        if #available(macOS 26.0, *) {
            stop.borderShape = .capsule
            merge.borderShape = .capsule
        }
        note.textColor = .secondaryLabelColor
        [launch, stop, merge, note, NSView()].forEach { addArrangedSubview($0) }
    }
    required init?(coder: NSCoder) { nil }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self)
        if let window {
            NotificationCenter.default.addObserver(self, selector: #selector(refresh), name: NSWindow.didBecomeKeyNotification, object: window)
        }
        if window != nil { PortSession.shared.controls = self; refresh(); consume() }
    }
    @objc func refresh() {
        let session = PortSession.shared
        launch.title = session.running ? "Focus" : "Start"
        launch.image = NSImage(systemSymbolName: session.running ? "macwindow" : "play.fill", accessibilityDescription:nil)
        stop.image = NSImage(systemSymbolName:"stop.fill", accessibilityDescription:nil)
        merge.image = NSImage(systemSymbolName:"macwindow.on.rectangle", accessibilityDescription:nil)
        for button in [launch, stop, merge] { button.imagePosition = .imageLeading }
        launch.isEnabled = !session.running || session.surface != nil
        merge.isHidden = session.surface == nil || (session.surface?.tabbedWindows?.count ?? 0) > 1
        stop.isHidden = !session.running
        note.stringValue = session.running ? (session.surface == nil ? "Starting…" : "Running") : "Stopped"
    }
}

final class PortPresentation: ExactNativeInstance {
    private let controls = MainActor.assumeIsolated { PortControls(frame: .zero) }
    override var view: ExactNativeView { controls }
    override func setProps(_ props: [String: String]) throws {
        MainActor.assumeIsolated {
            controls.configure(props)
        }
    }
}

@_silgen_name("WWNCoreSetHostSeatMode")
private func setSeatMode(_ core: UnsafeMutableRawPointer, _ mode: UInt32)
@_silgen_name("WWNCoreSetTouchPointerEmulation")
private func setEmulation(_ core: UnsafeMutableRawPointer, _ enabled: Bool)

final class HostSettingsPresentation: ExactNativeInstance {
    private let panel = MainActor.assumeIsolated { HostSettingsPanel(frame: .zero) }
    override var view: ExactNativeView { panel }
    override func setProps(_ props: [String: String]) throws {
        MainActor.assumeIsolated { panel.configure(props) }
    }
}

@MainActor final class HostSettingsPanel: NSStackView {
    private static var status: NSStatusItem?
    private var props = [String: String]()
    private let defaults = UserDefaults.standard
    private let editor = NSTextView()
@MainActor private final class NativeSwitchTintModel: ObservableObject {
    @Published var on = false
    @Published var tint = Color.accentColor
}

private struct NativeTintedSwitch: View {
    @ObservedObject var model: NativeSwitchTintModel
    var flip: (Bool) -> Void
    var body: some View {
        Toggle("", isOn: Binding(get: { model.on }, set: { model.on = $0; flip($0) }))
            .labelsHidden()
            .toggleStyle(.switch)
            .tint(model.tint)
    }
}

final class TintedNativeNSSwitch: NSSwitch {
    private let model = NativeSwitchTintModel()
    private var host: NSHostingView<NativeTintedSwitch>?
    private var writing = false

    func applyTint(_ color: NSColor?) {
        guard let color else {
            host?.removeFromSuperview()
            host = nil
            needsDisplay = true
            return
        }
        model.tint = Color(nsColor: color)
        model.on = state == .on
        let face = NativeTintedSwitch(model: model) { [weak self] on in
            guard let self, self.isEnabled else { return }
            let next: NSControl.StateValue = on ? .on : .off
            guard self.state != next else { return }
            self.writing = true
            self.state = next
            self.writing = false
            self.sendAction(self.action, to: self.target)
        }
        if let host {
            host.rootView = face
        } else {
            let view = NSHostingView(rootView: face)
            view.translatesAutoresizingMaskIntoConstraints = false
            view.setAccessibilityElement(false)
            addSubview(view)
            NSLayoutConstraint.activate([
                view.centerXAnchor.constraint(equalTo: centerXAnchor),
                view.centerYAnchor.constraint(equalTo: centerYAnchor),
            ])
            host = view
        }
        needsDisplay = true
    }

    override var state: NSControl.StateValue {
        didSet {
            if !writing, model.on != (state == .on) { model.on = state == .on }
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        if host == nil { super.draw(dirtyRect) }
    }

    override func mouseDown(with event: NSEvent) {
        if host == nil { super.mouseDown(with: event) }
    }
}
    private var endpoints = [NSButton]()
    private func row(_ label: String, _ control: NSView) {
        let title = NSTextField(labelWithString: label)
        title.lineBreakMode = .byTruncatingTail
        let line = NSStackView(views: [title, NSView(), control])
        line.alignment = .centerY
        line.orientation = .horizontal
        addArrangedSubview(line)
        line.widthAnchor.constraint(equalTo: widthAnchor, constant: -32).isActive = true
        line.heightAnchor.constraint(equalToConstant: 27).isActive = true
    }
    private var login: NSSwitch?
    private func toggle(_ on: Bool, _ action: Selector, tint: NSColor? = nil) -> NSSwitch {
        let control = TintedNativeNSSwitch()
        control.state = on ? .on : .off
        control.target = self
        control.action = action
        control.applyTint(tint)
        return control
    }
    func configure(_ next: [String: String]) {
        let key = next["machine-id"] ?? ""
        let same = key == props["machine-id"] && next["auth"] == props["auth"]
        props = next
        if same { return }
        arrangedSubviews.forEach { $0.removeFromSuperview() }
        endpoints = []
        orientation = .vertical
        alignment = .leading
        distribution = .gravityAreas
        edgeInsets = NSEdgeInsets(top: 8, left: 16, bottom: 8, right: 16)
        spacing = 5
        switch key {
        case "settings-about":
            let info = Bundle.main.infoDictionary ?? [:]
            row("Wawona", NSTextField(labelWithString: info["CFBundleShortVersionString"] as? String ?? "Development"))
            row("Wayland compositor", NSTextField(labelWithString: "Smithay · AppKit · Metal"))
        case "settings-dependencies":
            let dir = Bundle.main.executableURL!.deletingLastPathComponent()
            let libraries = ((try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? [])
                .filter { $0.hasSuffix(".dylib") }.sorted()
            row("Bundled libraries", NSTextField(labelWithString: String(libraries.count)))
            textArea(libraries.joined(separator: "\n"), height: 150, editable: false)
        case "settings-graphics":
            let drivers = NSPopUpButton()
            drivers.addItems(withTitles: ["Zink", "ANGLE"])
            drivers.selectItem(withTitle: defaults.string(forKey: "PortGL") ?? "Zink")
            drivers.target = self
            drivers.action = #selector(setDriver)
            row("OpenGL preference", drivers)
            row("HiDPI / Retina", toggle(!defaults.bool(forKey: "DisableRetina"), #selector(retina), tint: .systemRed))
        case "settings-environment":
            let values = defaults.dictionary(forKey: "PortEnvironment") as? [String:String] ?? [:]
            textArea(values.keys.sorted().map { $0 + "=" + values[$0]! }.joined(separator: "\n"), height: 126, editable: true)
            row("One NAME=value per line", NSButton(title: "Save", target: self, action: #selector(saveEnvironment)))
        case "settings-ssh":
            let password = props["auth"] != "public-key"
            row(password ? "Password" : "Private key", NSButton(title: password ? "Set in Keychain…" : "Choose File…", target: self, action: #selector(credential)))
        case "settings-privacy":
            for name in ["Screen Recording", "Accessibility", "Microphone", "Camera"] {
                let button = NSButton(title: "Manage…", target: self, action: #selector(manage))
                button.tag = endpoints.count
                endpoints.append(button)
                row(name, button)
            }
            if #available(macOS 13, *) {
                let control = toggle(false, #selector(setLogin))
                login = control
                row("Open at Login", control)
                row("Login Items and Background Agents", NSButton(title: "Manage…", target: self, action: #selector(agents)))
            }
            row("Show in Menu Bar", toggle(Self.status != nil, #selector(tray)))
            refresh()
        default: break
        }
    }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self)
        if window != nil {
            NotificationCenter.default.addObserver(self, selector: #selector(refresh), name: NSApplication.didBecomeActiveNotification, object: nil)
        }
    }
    @objc private func refresh() {
        guard endpoints.count == 4 else { return }
        let grants = [CGPreflightScreenCaptureAccess(), AXIsProcessTrusted(),
                      AVCaptureDevice.authorizationStatus(for: .audio) == .authorized,
                      AVCaptureDevice.authorizationStatus(for: .video) == .authorized]
        for button in endpoints { button.title = grants[button.tag] ? "Allowed · Manage…" : "Review…" }
        if #available(macOS 13, *) { login?.state = SMAppService.mainApp.status == .enabled ? .on : .off }
    }
    @objc private func manage(_ button: NSButton) {
        let page = ["ScreenCapture", "Accessibility", "Microphone", "Camera"][button.tag]
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_" + page) {
            NSWorkspace.shared.open(url)
        }
    }
    @available(macOS 13, *)
    @objc private func agents() { SMAppService.openSystemSettingsLoginItems() }
    @available(macOS 13, *)
    @objc private func setLogin(_ sender: NSSwitch) {
        do {
            if sender.state == .on { try SMAppService.mainApp.register() }
            else { try SMAppService.mainApp.unregister() }
            if SMAppService.mainApp.status == .requiresApproval { agents() }
        } catch { NSApp.presentError(error) }
        refresh()
    }
    @objc private func tray(_ sender: NSSwitch) {
        defaults.set(sender.state == .on, forKey: "ShowStatus")
        Self.installStatus()
    }
    static func installStatus() {
        if let status { NSStatusBar.system.removeStatusItem(status); self.status = nil }
        guard UserDefaults.standard.bool(forKey: "ShowStatus") else { return }
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        item.button?.image = NSImage(systemSymbolName: "macwindow", accessibilityDescription: "Wawona")
        let menu = NSMenu()
        menu.addItem(withTitle: "Show Wawona", action: #selector(NSApplication.unhide(_:)), keyEquivalent: "").target = NSApp
        menu.addItem(withTitle: "Quit Wawona", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q").target = NSApp
        item.menu = menu
        status = item
    }
    @objc private func setDriver(_ control: NSPopUpButton) { defaults.set(control.titleOfSelectedItem, forKey: "PortGL") }
    @objc private func retina(_ control: NSSwitch) {
        defaults.set(control.state != .on, forKey: "DisableRetina")
        WWNPresentSessionBox.session.withCurrent { wwnAdvertiseHostOutputScale($0) }
    }
    private func textArea(_ value: String, height: CGFloat, editable: Bool) {
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.borderType = .bezelBorder
        editor.isRichText = false
        editor.isEditable = editable
        editor.isAutomaticQuoteSubstitutionEnabled = false
        editor.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        editor.autoresizingMask = [.width]
        editor.isVerticallyResizable = true
        editor.textContainerInset = NSSize(width: 8, height: 6)
        editor.string = value
        scroll.documentView = editor
        addArrangedSubview(scroll)
        scroll.widthAnchor.constraint(equalTo: widthAnchor, constant: -32).isActive = true
        scroll.heightAnchor.constraint(equalToConstant: height).isActive = true
    }
    private func message(_ title: String) {
        let alert = NSAlert()
        alert.messageText = title
        alert.runModal()
    }
    @objc private func saveEnvironment() {
        var result = [String:String]()
        for line in editor.string.split(separator: "\n") {
            let parts = line.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
            let name = String(parts[0])
            guard parts.count == 2, name.range(of: "^[A-Za-z_][A-Za-z0-9_]*$", options: .regularExpression) != nil,
                  !name.hasPrefix("DYLD_"), !name.hasPrefix("WAWONA_"),
                  !["GDK_BACKEND","GTK_CSD","GTK_THEME","GSK_RENDERER","WAYLAND_DISPLAY","XDG_RUNTIME_DIR"].contains(name),
                  result[name] == nil else { message("Check for invalid, reserved or duplicate variable names."); return }
            result[name] = String(parts[1])
        }
        defaults.set(result, forKey: "PortEnvironment")
        message("Saved for the next local launch.")
    }
    @objc private func credential() {
        guard let host = props["host"], !host.isEmpty, let user = props["user"], !user.isEmpty else {
            message("Enter an SSH host and user first."); return
        }
        let account = user + "@" + host + ":" + ((props["port"] ?? "").isEmpty ? "22" : props["port"]!)
        if props["auth"] == "public-key" {
            let panel = NSOpenPanel()
            panel.canChooseDirectories = false
            if panel.runModal() == .OK, let url = panel.url {
                defaults.set(url.path, forKey: "Identity." + account)
                message("Selected " + url.lastPathComponent)
            }
            return
        }
        let alert = NSAlert()
        alert.messageText = "SSH password for " + account
        let field = NSSecureTextField(frame: NSRect(x: 0, y: 0, width: 280, height: 24))
        alert.accessoryView = field
        alert.addButton(withTitle: "Save")
        alert.addButton(withTitle: "Cancel")
        alert.window.initialFirstResponder = field
        guard alert.runModal() == .alertFirstButtonReturn, !field.stringValue.isEmpty else { return }
        let query: [String:Any] = [kSecClass as String:kSecClassGenericPassword,
            kSecAttrService as String:"io.wawona.ssh", kSecAttrAccount as String:account]
        let change = [kSecValueData as String:Data(field.stringValue.utf8)]
        var status = SecItemUpdate(query as CFDictionary, change as CFDictionary)
        if status == errSecItemNotFound {
            status = SecItemAdd(query.merging(change) { _, new in new } as CFDictionary, nil)
        }
        if status != errSecSuccess { message("Keychain could not save the password (\(status)).") }
    }
}
#endif
