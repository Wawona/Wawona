// Contract bake roster for `wayland-present` (Present surface / wwn.compositor.surface).
// Full Metal + libwawona wiring lives in the Wawona tip; this file satisfies
// `contract build` module discovery on the slim Exact apps/wawona tree.
import Foundation
#if os(macOS)
import AppKit
#else
import UIKit
#endif

let exactModule: ExactModule.Type = {
    #if os(macOS)
    wawonaLaunchCompositorHostIfRequested()
    #endif
    return WawonaPresentModule.self
}()

#if os(macOS)
func wawonaLaunchCompositorHostIfRequested() {
    let name = Bundle.main.executableURL?.lastPathComponent ?? ""
    let flagged = CommandLine.arguments.contains("--compositor-host")
    if name == "WawonaCompositorHost" || flagged {
        CompositorHostInProcess.run()
        exit(0)
    }
}
#endif

final class WawonaPresentModule: ExactModule {
    override class var views: [String: ExactNativeFactory] {
        [
            "wayland-present": ExactNativeFactory(reuse: true, firstFrame: true) { props, events in
                let surface = WaylandPresentStub(events: events)
                try surface.setProps(props)
                return surface
            },
        ]
    }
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
