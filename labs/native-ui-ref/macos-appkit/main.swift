import AppKit

// Minimal independent AppKit reference lab for side-by-side comparison with
// Exact 3 macOS host rendering using identical Wawona fixture strings.
// Usage: native-ref-appkit [settings-display|machines] [--out <path.png>]

struct MachineFixture {
    let name: String
    let subtitle: String
    let symbol: String
    let status: String
}

let fixtures: [MachineFixture] = [
    MachineFixture(name: "Apple Container", subtitle: "Apple Container · bridge", symbol: "shippingbox", status: "Local"),
    MachineFixture(name: "Desktop Linux", subtitle: "pairing helper · bridge", symbol: "desktopcomputer", status: "Unknown"),
    MachineFixture(name: "Travel laptop", subtitle: "wawona-bridge · socket", symbol: "laptopcomputer", status: "Unknown"),
    MachineFixture(name: "Lab box", subtitle: "ssh · bridge advanced", symbol: "link", status: "Unknown"),
]

final class ReferenceAppDelegate: NSObject, NSApplicationDelegate {
    var window: NSWindow!
    let mode: String
    let outPath: String?

    init(mode: String, outPath: String?) {
        self.mode = mode
        self.outPath = outPath
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let size = NSSize(width: 900, height: 640)
        window = NSWindow(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = mode == "machines" ? "Wawona (AppKit Ref)" : "Display (AppKit Ref)"
        window.appearance = NSAppearance(named: .aqua)
        window.center()

        if mode == "machines" {
            window.contentView = buildMachinesView(size: size)
        } else {
            window.contentView = buildSettingsDisplayView(size: size)
        }

        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)

        if let outPath {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) {
                self.captureWindow(to: outPath)
                NSApp.terminate(nil)
            }
        }
    }

    private func buildSettingsDisplayView(size: NSSize) -> NSView {
        let root = NSView(frame: NSRect(origin: .zero, size: size))
        root.wantsLayer = true

        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false
        stack.edgeInsets = NSEdgeInsets(top: 52, left: 24, bottom: 24, right: 24)
        root.addSubview(stack)

        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            stack.topAnchor.constraint(equalTo: root.topAnchor),
        ])

        let header = NSTextField(labelWithString: "Display")
        header.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        header.textColor = .secondaryLabelColor
        stack.addArrangedSubview(header)

        let group = NSBox()
        group.boxType = .custom
        group.cornerRadius = 10
        group.borderColor = .separatorColor
        group.borderWidth = 1
        group.fillColor = .controlBackgroundColor
        group.contentViewMargins = NSSize(width: 0, height: 0)
        group.translatesAutoresizingMaskIntoConstraints = false
        stack.addArrangedSubview(group)
        group.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -48).isActive = true

        let rowsStack = NSStackView()
        rowsStack.orientation = .vertical
        rowsStack.alignment = .leading
        rowsStack.spacing = 0
        rowsStack.translatesAutoresizingMaskIntoConstraints = false
        group.addSubview(rowsStack)
        NSLayoutConstraint.activate([
            rowsStack.leadingAnchor.constraint(equalTo: group.leadingAnchor),
            rowsStack.trailingAnchor.constraint(equalTo: group.trailingAnchor),
            rowsStack.topAnchor.constraint(equalTo: group.topAnchor),
            rowsStack.bottomAnchor.constraint(equalTo: group.bottomAnchor),
        ])

        let rows: [(String, NSView)] = [
            ("Color Operations / HDR", makeSwitch(on: true)),
            ("Default Start Behavior", makePopup(["New Window", "New Tab", "Ask"], selected: 2)),
            ("Force Server-Side Decorations", makeSwitch(on: false)),
            ("Respect Safe Area", makeSwitch(on: true)),
            ("Display Backend", makePopup(["Auto", "Wayland", "DRM"], selected: 0)),
            ("Nested Compositors", makeSwitch(on: true)),
            ("Multiple Clients", makeSwitch(on: true)),
        ]

        for (idx, (title, control)) in rows.enumerated() {
            let row = NSView()
            row.translatesAutoresizingMaskIntoConstraints = false
            let label = NSTextField(labelWithString: title)
            label.font = NSFont.systemFont(ofSize: 13, weight: .regular)
            label.textColor = .labelColor
            label.translatesAutoresizingMaskIntoConstraints = false
            control.translatesAutoresizingMaskIntoConstraints = false
            row.addSubview(label)
            row.addSubview(control)
            NSLayoutConstraint.activate([
                row.heightAnchor.constraint(equalToConstant: 44),
                label.leadingAnchor.constraint(equalTo: row.leadingAnchor, constant: 16),
                label.centerYAnchor.constraint(equalTo: row.centerYAnchor),
                control.trailingAnchor.constraint(equalTo: row.trailingAnchor, constant: -16),
                control.centerYAnchor.constraint(equalTo: row.centerYAnchor),
            ])
            rowsStack.addArrangedSubview(row)
            row.widthAnchor.constraint(equalTo: rowsStack.widthAnchor).isActive = true

            if idx < rows.count - 1 {
                let sep = NSBox()
                sep.boxType = .separator
                sep.translatesAutoresizingMaskIntoConstraints = false
                rowsStack.addArrangedSubview(sep)
                sep.widthAnchor.constraint(equalTo: rowsStack.widthAnchor, constant: -32).isActive = true
            }
        }

        let footer = NSTextField(wrappingLabelWithString: "Display Backend chooses how a nested compositor presents.")
        footer.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        footer.textColor = .secondaryLabelColor
        footer.maximumNumberOfLines = 0
        stack.addArrangedSubview(footer)

        return root
    }

    private func buildMachinesView(size: NSSize) -> NSView {
        let split = NSSplitView()
        split.isVertical = true
        split.dividerStyle = .thin
        split.frame = NSRect(origin: .zero, size: size)
        split.autoresizingMask = [.width, .height]

        let sidebar = NSVisualEffectView()
        sidebar.material = .sidebar
        sidebar.blendingMode = .behindWindow
        let sbStack = NSStackView()
        sbStack.orientation = .vertical
        sbStack.alignment = .leading
        sbStack.spacing = 8
        sbStack.edgeInsets = NSEdgeInsets(top: 48, left: 12, bottom: 12, right: 12)
        sbStack.translatesAutoresizingMaskIntoConstraints = false
        sidebar.addSubview(sbStack)
        NSLayoutConstraint.activate([
            sbStack.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor),
            sbStack.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor),
            sbStack.topAnchor.constraint(equalTo: sidebar.topAnchor),
        ])

        let sbTitle = NSTextField(labelWithString: "Machines")
        sbTitle.font = NSFont.systemFont(ofSize: 11, weight: .semibold)
        sbTitle.textColor = .secondaryLabelColor
        sbStack.addArrangedSubview(sbTitle)

        for (i, m) in fixtures.enumerated() {
            let item = NSView()
            item.wantsLayer = true
            if i == 0 {
                item.layer?.backgroundColor = NSColor.controlAccentColor.withAlphaComponent(0.18).cgColor
                item.layer?.cornerRadius = 6
            }
            item.translatesAutoresizingMaskIntoConstraints = false
            let icon = NSImageView(image: NSImage(systemSymbolName: m.symbol, accessibilityDescription: m.name) ?? NSImage())
            icon.contentTintColor = i == 0 ? .controlAccentColor : .secondaryLabelColor
            icon.translatesAutoresizingMaskIntoConstraints = false
            let title = NSTextField(labelWithString: m.name)
            title.font = NSFont.systemFont(ofSize: 13, weight: i == 0 ? .semibold : .regular)
            title.translatesAutoresizingMaskIntoConstraints = false
            let sub = NSTextField(labelWithString: m.status)
            sub.font = NSFont.systemFont(ofSize: 11)
            sub.textColor = .secondaryLabelColor
            sub.translatesAutoresizingMaskIntoConstraints = false
            item.addSubview(icon)
            item.addSubview(title)
            item.addSubview(sub)
            NSLayoutConstraint.activate([
                item.heightAnchor.constraint(equalToConstant: 40),
                icon.leadingAnchor.constraint(equalTo: item.leadingAnchor, constant: 8),
                icon.centerYAnchor.constraint(equalTo: item.centerYAnchor),
                icon.widthAnchor.constraint(equalToConstant: 18),
                icon.heightAnchor.constraint(equalToConstant: 18),
                title.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: 8),
                title.centerYAnchor.constraint(equalTo: item.centerYAnchor),
                sub.trailingAnchor.constraint(equalTo: item.trailingAnchor, constant: -8),
                sub.centerYAnchor.constraint(equalTo: item.centerYAnchor),
            ])
            sbStack.addArrangedSubview(item)
            item.widthAnchor.constraint(equalTo: sbStack.widthAnchor, constant: -24).isActive = true
        }

        let detail = NSView()
        detail.wantsLayer = true
        let dStack = NSStackView()
        dStack.orientation = .vertical
        dStack.alignment = .leading
        dStack.spacing = 12
        dStack.edgeInsets = NSEdgeInsets(top: 52, left: 28, bottom: 24, right: 28)
        dStack.translatesAutoresizingMaskIntoConstraints = false
        detail.addSubview(dStack)
        NSLayoutConstraint.activate([
            dStack.leadingAnchor.constraint(equalTo: detail.leadingAnchor),
            dStack.trailingAnchor.constraint(equalTo: detail.trailingAnchor),
            dStack.topAnchor.constraint(equalTo: detail.topAnchor),
        ])
        let h = NSTextField(labelWithString: fixtures[0].name)
        h.font = NSFont.systemFont(ofSize: 22, weight: .bold)
        let desc = NSTextField(wrappingLabelWithString: "Linux Wayland apps in Apple Container. Guest agent publishes the bridge socket; host presents toplevels.")
        desc.font = NSFont.systemFont(ofSize: 13)
        desc.textColor = .secondaryLabelColor
        let cta = NSButton(title: "Start Bridge", target: nil, action: nil)
        cta.bezelStyle = .rounded
        cta.keyEquivalent = "\r"
        dStack.addArrangedSubview(h)
        dStack.addArrangedSubview(desc)
        dStack.addArrangedSubview(cta)

        split.addArrangedSubview(sidebar)
        split.addArrangedSubview(detail)
        split.setPosition(260, ofDividerAt: 0)
        return split
    }

    private func makeSwitch(on: Bool) -> NSSwitch {
        let s = NSSwitch()
        s.state = on ? .on : .off
        return s
    }

    private func makePopup(_ items: [String], selected: Int) -> NSPopUpButton {
        let p = NSPopUpButton()
        p.addItems(withTitles: items)
        p.selectItem(at: selected)
        return p
    }

    private func captureWindow(to path: String) {
        window.displayIfNeeded()
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        proc.arguments = ["-x", "-l", "\(window.windowNumber)", path]
        try? proc.run()
        proc.waitUntilExit()
    }
}

let args = CommandLine.arguments
let mode = args.count > 1 && !args[1].hasPrefix("--") ? args[1] : "settings-display"
var outPath: String? = nil
if let idx = args.firstIndex(of: "--out"), idx + 1 < args.count {
    outPath = args[idx + 1]
}
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = ReferenceAppDelegate(mode: mode, outPath: outPath)
app.delegate = delegate
app.run()
