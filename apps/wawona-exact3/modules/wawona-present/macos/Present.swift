// Contract bake roster for `wayland-present` (Present surface / wwn.compositor.surface).
// Full Metal + libwawona wiring lives in the Wawona tip; this file satisfies
// `contract build` module discovery on the slim Exact apps/wawona tree.
import Foundation
import ExactAppModules
#if os(macOS)
import AppKit
#else
import UIKit
#endif

let exactModule: ExactModule.Type = {
    #if os(macOS)
    wawonaLaunchCompositorHostIfRequested()
    DispatchQueue.main.async { HostSettingsPanel.installStatus() }
    #endif
    return WawonaPresentModule.self
}()

#if os(macOS)
func wawonaLaunchCompositorHostIfRequested() {
    let name = Bundle.main.executableURL?.lastPathComponent ?? ""
    let flagged = CommandLine.arguments.contains("--compositor-host")
    if name == "WawonaCompositorHost" || flagged {
        CompositorHostInProcess.run()
    }
}
#endif

final class WawonaPresentModule: ExactModule {
    override class var views: [String: ExactNativeFactory] {
        let factory = ExactNativeFactory(for: WawonaPresentModule.self, firstFrame: true) { _, rawProps, events in
            let props = wawonaNormalizeProps(rawProps)
            #if os(macOS)
            if ["draft-tags","inspector"].contains(props["machine-id"] ?? "") {
                let panel = WawonaPropsAdapter(ProfilePresentation(events: events))
                try panel.setProps(rawProps)
                return panel
            }
            if props["machine-id"] == "organization" {
                let sidebar = WawonaPropsAdapter(OrganizationPresentation(events: events))
                try sidebar.setProps(rawProps)
                return sidebar
            }
            let inner: ExactNativeInstance = (props["machine-id"] ?? "").hasPrefix("settings-") ? HostSettingsPresentation(events: events) : PortPresentation(events: events)
            let surface = WawonaPropsAdapter(inner)
            #else
            let surface = WaylandPresentStub(events: events)
            #endif
            try surface.setProps(rawProps)
            return surface
        }
        return [
            "wayland-present": factory,
            "local-s14-wawona-present-wayland-present": factory,
        ]
    }
}

private let wawonaPropMap: [String: String] = [
    "machineId": "machine-id",
    "clientKey": "client-key",
    "infoScope": "info-scope",
    "infoKind": "info-kind",
    "infoSubtitle": "info-subtitle",
    "infoSummary": "info-summary",
    "infoLabels": "info-labels",
    "infoPinned": "info-pinned",
    "infoPreview": "info-preview",
    "infoLaunch": "info-launch",
    "infoBehavior": "info-behavior",
    "infoDecoration": "info-decoration",
    "infoSsd": "info-ssd",
    "infoEndpoint": "info-endpoint",
    "infoSocket": "info-socket",
    "portCommand": "port-command",
    "infoMode": "info-mode",
    "scaleMode": "scale-mode",
    "forceSsd": "force-ssd",
]

private func wawonaNormalizeProps(_ raw: [String: String]) -> [String: String] {
    var out = raw
    for (k, v) in raw {
        if let mapped = wawonaPropMap[k], out[mapped] == nil {
            out[mapped] = v
        }
    }
    return out
}

private final class WawonaPropsAdapter: ExactNativeInstance {
    private let inner: ExactNativeInstance
    init(_ inner: ExactNativeInstance) {
        self.inner = inner
        super.init(events: inner.events)
    }
    override var view: ExactNativeView { inner.view }
    override func setProps(_ props: [String: String]) throws {
        try inner.setProps(wawonaNormalizeProps(props))
    }
    override func command(_ name: String, args: [String: Any]) throws {
        try inner.command(name, args: args)
    }
    override func destroy() { inner.destroy() }
}

final class WaylandPresentStub: ExactNativeInstance {
    #if os(macOS)
    private let box = ExactNativeView(frame: .zero)
    #else
    private let box = ExactNativeView(frame: .zero)
    #endif

    override var view: ExactNativeView { box }

    override init(events: ExactNativeEvents) {
        super.init(events: events)
        #if os(macOS)
        box.wantsLayer = true
        box.layer?.backgroundColor = NSColor.quaternaryLabelColor.cgColor
        #else
        box.backgroundColor = .quaternarySystemFill
        #endif
    }

    override func setProps(_ props: [String: String]) throws {
        #if os(macOS)
        box.layer?.backgroundColor = NSColor.quaternaryLabelColor.cgColor
        #endif
        _ = props
    }
}

#if os(macOS)
final class OrganizationPresentation: ExactNativeInstance {
    private let table = MainActor.assumeIsolated { OrganizationTable(frame:.zero) }
    private let scroll = MainActor.assumeIsolated { NSScrollView() }
    override var view: ExactNativeView { scroll }
    override init(events: ExactNativeEvents) {
        super.init(events:events)
        MainActor.assumeIsolated {
            scroll.drawsBackground=false
            scroll.hasVerticalScroller=true
            scroll.autohidesScrollers=true
            scroll.horizontalScrollElasticity = .none
            scroll.documentView=table
            table.send = { events.change($0) }
            table.running = { PortSession.shared.running }
        }
    }
    override func setProps(_ props:[String:String]) throws {
        guard let json=props["snapshot"],!json.isEmpty else{return}
        let state=(try? JSONDecoder().decode(SidebarSnapshot.self,from:Data(json.utf8))) ?? SidebarSnapshot()
        MainActor.assumeIsolated {
            table.snapshot=state
            table.chosen=props["selection"] ?? ""
            table.rebuild()
        }
    }
}
#endif
