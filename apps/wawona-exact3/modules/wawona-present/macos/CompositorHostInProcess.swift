#if os(macOS)
import AppKit
import Foundation
import IOSurface
import Metal
import QuartzCore

/// Exact tip `WawonaCompositorHost`: accessory Wayland socket + Metal rootless drain.
/// Runs in-process when the bundle executable is `WawonaCompositorHost` (tip copies the
/// main binary beside `Wawona`). Replaces the Rust-only helper over time.
nonisolated(unsafe) private var wawonaCompositorHostLockFd: Int32 = -1

private func wawonaCompositorHostAtExit() {
    WawonaProcessLock.release(&wawonaCompositorHostLockFd)
}

enum CompositorHostInProcess {
    nonisolated(unsafe) private static var core: UnsafeMutableRawPointer?
    nonisolated(unsafe) private static var eventTimer: Timer?
    nonisolated(unsafe) private static var resizeProbeDone = false

    static func run() {
        if !Thread.isMainThread {
            DispatchQueue.main.sync { run() }
            return
        }
        MainActor.assumeIsolated { runOnMain() }
    }

    @MainActor
    private static func runOnMain() {
        guard acquireHostLock() else {
            fputs("Wawona: compositor host already running; exiting.\n", stderr)
            return
        }
        atexit(wawonaCompositorHostAtExit)

        ProcessInfo.processInfo.processName = "WawonaCompositor"
        let app = NSApplication.shared
        // Regular policy so rootless client NSWindows are visible. The
        // headless compositor is the separate Rust host binary.
        app.setActivationPolicy(.regular)
        if let dir = Self.argumentValue("--runtime-dir"), !dir.isEmpty {
            setenv("XDG_RUNTIME_DIR", dir, 1)
        }
        if CommandLine.arguments.contains("--present-trace") {
            setenv("WWN_PRESENT_TRACE", "1", 1)
            setenv("WWN_ROOTLESS_PROBE", "/tmp/wawona-graphical-present.txt", 1)
        }

        let runtimeDir = WawonaProcessLock.ensureRuntimeDirectory()
        setenv("XDG_RUNTIME_DIR", runtimeDir, 1)
        setenv("WAYLAND_DISPLAY", "wayland-0", 1)

        guard startCompositor(socket: "wayland-0") else {
            writeRuntimeState(healthy: false, error: "failed to start compositor")
            releaseHostLock()
            exit(1)
        }
        armHeadlessMetalPresenterIfNeeded()
        writeRuntimeExports(runtimeDir: runtimeDir)
        writeRuntimeState(healthy: true, error: nil)

        // Return to ExactMac main. That function installs the application
        // delegate and is the only app.run(). Taking the run loop here
        // runs before that delegate exists, so finishLaunching never
        // orders the host window and WindowServer keeps a 0x0 frame.
    }

    private static func acquireHostLock() -> Bool {
        guard let fd = WawonaProcessLock.acquire("compositor-host.lock") else { return false }
        wawonaCompositorHostLockFd = fd
        return true
    }

    private static func releaseHostLock() {
        WawonaProcessLock.release(&wawonaCompositorHostLockFd)
    }

    @MainActor static func preparePort(forceSSD: Bool) -> String? {
        let dir = WawonaProcessLock.ensureRuntimeDirectory()
        if core == nil {
            guard acquireHostLock() else { return nil }
            setenv("XDG_RUNTIME_DIR", dir, 1)
            guard startCompositor(socket: "wayland-0") else {
                stopCompositor()
                releaseHostLock()
                return nil
            }
            atexit(wawonaCompositorHostAtExit)
        }
        WWNCoreSetForceSSDForClientLaunch(core, forceSSD)
        return dir
    }

    @MainActor private static func startCompositor(socket: String) -> Bool {
        core = WWNCoreNew()
        guard let core else { return false }
        let ok = socket.withCString { WWNCoreStart(core, $0) }
        let running = ok || WWNCoreIsRunning(core)
        if running {
            WWNPresentSessionBox.session.begin(core)
            wwnAdvertiseHostOutputScale(core)
            HostKeymap.dumpAndApply(core: core)
            HostKeymap.startObserving(core: core)
            MainActor.assumeIsolated {
                RootlessPresentRouter.shared.drainHostEvents = {
                    MainActor.assumeIsolated {
                        pumpEvents()
                    }
                }
            }
            startEventPump()
        }
        return running
    }

    private static func stopCompositor() {
        eventTimer?.invalidate()
        eventTimer = nil
        WWNPresentSessionBox.session.end()
        if let core {
            _ = WWNCoreStop(core)
        }
        core = nil
    }

    private static func startEventPump() {
        guard eventTimer == nil else { return }
        let timer = Timer(timeInterval: 1.0 / 60.0, repeats: true) { _ in
            MainActor.assumeIsolated {
                pumpEvents()
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        eventTimer = timer
    }

    @MainActor
    private static func pumpEvents() {
        guard let core else { return }
        _ = WWNCoreProcessEvents(core)
        if !resizeProbeDone, let spec = argumentValue("--resize-probe") {
            let parts = spec.split(separator: "x")
            if parts.count == 2, let w = Int(parts[0]), let h = Int(parts[1]),
               RootlessPresentRouter.shared.applyHostConfigureToFirst(width: w, height: h) {
                resizeProbeDone = true
                fputs("R6 probe configure \(w)x\(h)\n", stderr)
            }
        }
        RootlessPresentRouter.shared.restoreDetachedChrome()
        drainWindowTitles(core: core)
        drainBridgePending(core: core)
    }

    @MainActor
    private static func armHeadlessMetalPresenterIfNeeded() {
        guard RootlessPresentRouter.shared.isEnabled else { return }
        // IlandPresenter drains via bridge pop; headless layer keeps Metal alive for tests.
        guard let device = MTLCreateSystemDefaultDevice() else { return }
        let layer = CAMetalLayer()
        layer.device = device
        layer.pixelFormat = .bgra8Unorm
        layer.drawableSize = CGSize(width: 1, height: 1)
        _ = layer
    }

    @MainActor
    private static func drainWindowTitles(core: UnsafeMutableRawPointer) {
        while let raw = WWNCorePopWindowEvent(core) {
            let eventType = raw.load(as: UInt64.self)
            let windowId = raw.advanced(by: 8).load(as: UInt64.self)
            if eventType == 4 {
                let parent = raw.advanced(by: 40).load(as: UInt64.self)
                let x = raw.advanced(by: 48).load(as: Int32.self)
                let y = raw.advanced(by: 52).load(as: Int32.self)
                RootlessPresentRouter.shared.notePopup(id: windowId, parent: parent, x: x, y: y)
            } else if eventType == 5 {
                let x = raw.advanced(by: 48).load(as: Int32.self)
                let y = raw.advanced(by: 52).load(as: Int32.self)
                RootlessPresentRouter.shared.notePopupReposition(id: windowId, x: x, y: y)
            } else if eventType == 6 {
                RootlessPresentRouter.shared.clientBeginMove(id: windowId)
            } else if eventType == 7 {
                let edges = raw.advanced(by: 59).load(as: UInt8.self)
                RootlessPresentRouter.shared.clientBeginResize(id: windowId, edges: edges)
            } else if eventType == 1 {
                RootlessPresentRouter.shared.closeWindow(id: windowId)
            } else if eventType == 9 {
                RootlessPresentRouter.shared.clientMinimize(id: windowId)
            } else if eventType == 10 {
                RootlessPresentRouter.shared.clientZoom(id: windowId, on: true)
            } else if eventType == 11 {
                RootlessPresentRouter.shared.clientZoom(id: windowId, on: false)
            } else if eventType == 18 {
                let minW = raw.advanced(by: 32).load(as: UInt32.self)
                let minH = raw.advanced(by: 36).load(as: UInt32.self)
                let maxW = raw.advanced(by: 48).load(as: Int32.self)
                let maxH = raw.advanced(by: 52).load(as: Int32.self)
                RootlessPresentRouter.shared.noteConstraints(
                    id: windowId,
                    minW: minW,
                    minH: minH,
                    maxW: maxW,
                    maxH: maxH
                )
            } else if eventType == 0 || eventType == 8 {
                let mode = raw.advanced(by: 56).load(as: UInt8.self)
                RootlessPresentRouter.shared.applyCommittedChrome(windowId: windowId, serverSide: mode == 1)
                if eventType == 0 {
                    WWNCoreSetWindowHostSceneIndependent(core, windowId, true)
                }
            }
            let titlePtr = raw.advanced(by: 24).load(as: UnsafeMutablePointer<CChar>?.self)
            if let titlePtr {
                RootlessPresentRouter.shared.noteTitle(id: windowId, title: String(cString: titlePtr))
            }
            WWNWindowEventFree(raw)
        }
    }

    private static func argumentValue(_ flag: String) -> String? {
        let args = CommandLine.arguments
        guard let i = args.firstIndex(of: flag), i + 1 < args.count else { return nil }
        return args[i + 1]
    }

    /// In-process frames live on `WWNCorePopPendingBuffer`. The bridge pop
    /// is a different queue, fed by `/tmp/wawona-bridge.sock`. Draining only
    /// that queue drops every local SHM commit.
    @MainActor
    private static func drainBridgePending(core: UnsafeMutableRawPointer) {
        guard RootlessPresentRouter.shared.isEnabled else { return }
        while let raw = WWNCorePopPendingBuffer(core) {
            defer { WWNBufferDataFree(raw) }
            _ = presentRawBuffer(raw, core: core)
        }
        while let raw = WWNBridgePopPendingBuffer() {
            defer { WWNBufferDataFree(raw) }
            _ = presentRawBuffer(raw, core: core)
        }
    }

    @MainActor
    private static func presentRawBuffer(
        _ raw: UnsafeMutableRawPointer,
        core: UnsafeMutableRawPointer
    ) -> Bool {
        let base = UnsafeRawPointer(raw)
        let windowId = base.load(fromByteOffset: CBufferDataLayout.windowId, as: UInt64.self)
        let surfaceId = base.load(fromByteOffset: CBufferDataLayout.surfaceId, as: UInt32.self)
        let bufferId = base.load(fromByteOffset: CBufferDataLayout.bufferId, as: UInt64.self)
        let width = Int(base.load(fromByteOffset: CBufferDataLayout.width, as: UInt32.self))
        let height = Int(base.load(fromByteOffset: CBufferDataLayout.height, as: UInt32.self))
        let stride = Int(base.load(fromByteOffset: CBufferDataLayout.stride, as: UInt32.self))
        let format = base.load(fromByteOffset: CBufferDataLayout.format, as: UInt32.self)
        let bufferScale = Int(base.load(fromByteOffset: CBufferDataLayout.bufferScale, as: UInt32.self))
        let iosurfaceId = base.load(fromByteOffset: CBufferDataLayout.iosurfaceId, as: UInt32.self)
        let yFlip = base.load(fromByteOffset: CBufferDataLayout.cpuYFlip, as: UInt8.self) != 0
        let topOrigin = base.load(fromByteOffset: CBufferDataLayout.topOriginRowReverse, as: UInt8.self) != 0
        let readableBytes = Int(base.load(fromByteOffset: CBufferDataLayout.byteSize, as: UInt.self))
        let contentSeq = base.load(fromByteOffset: CBufferDataLayout.contentSeq, as: UInt64.self)
        let pixels = base.load(
            fromByteOffset: CBufferDataLayout.pixels,
            as: UnsafeMutablePointer<UInt8>?.self
        )

        guard RootlessPresentRouter.shared.isEnabled, windowId != 0 else {
            if ProcessInfo.processInfo.environment["WWN_PRESENT_TRACE"] == "1" {
                fputs("present: drop window=\(windowId) \(width)x\(height)\n", stderr)
            }
            return false
        }

        let ok: Bool
        if iosurfaceId != 0, let surface = IOSurfaceLookup(IOSurfaceID(iosurfaceId)) {
            ok = RootlessPresentRouter.shared.presentIOSurface(
                windowId: windowId,
                surface: surface,
                frameSeq: contentSeq == 0 ? bufferId : contentSeq
            )
        } else if let pixels, width > 0, height > 0, stride > 0 {
            ok = RootlessPresentRouter.shared.presentShm(
                windowId: windowId,
                pixels: pixels,
                width: width,
                height: height,
                stride: stride,
                frameSeq: contentSeq == 0 ? bufferId : contentSeq,
                format: format,
                bufferScale: max(bufferScale, 1),
                waylandSurface: surfaceId,
                // CAMetalLayer shows texture row 0 at the top, which is wl_shm
                // row 0. top_origin_row_reverse is for CGImage samplers. Applying
                // it here inverts the window.
                bottomUp: false,
                readableBytes: readableBytes
            )
        } else {
            ok = false
        }
        if ok {
            WWNCoreNotifyBufferConsumed(core, surfaceId, bufferId, WWNCoreGetTimestampMs(core))
        }
        if ProcessInfo.processInfo.environment["WWN_PRESENT_TRACE"] == "1" {
            fputs(
                "present: window=\(windowId) buffer=\(bufferId) \(width)x\(height) ok=\(ok)\n",
                stderr
            )
        }
        return ok
    }

    private static func writeRuntimeExports(runtimeDir: String) {
        let body = """
        #!/bin/sh
        export XDG_RUNTIME_DIR="\(runtimeDir)"
        export WAYLAND_DISPLAY="wayland-0"
        """
        let path = (runtimeDir as NSString).appendingPathComponent("wawona-env.sh")
        try? body.write(toFile: path, atomically: true, encoding: .utf8)
        chmod(path, 0o700)
    }

    private static func writeRuntimeState(healthy: Bool, error: String?) {
        let dir = WawonaProcessLock.ensureRuntimeDirectory()
        var state: [String: Any] = [
            "healthy": healthy,
            "pid": Int(getpid()),
            "mode": "compositor-host-swift",
            "xdgRuntimeDir": dir,
            "waylandDisplay": "wayland-0",
            "socketPath": (dir as NSString).appendingPathComponent("wayland-0"),
            "startedAt": Date().timeIntervalSince1970,
        ]
        if let error, !error.isEmpty {
            state["lastError"] = error
        }
        let path = (dir as NSString).appendingPathComponent("wawona-runtime-state.plist")
        (state as NSDictionary).write(toFile: path, atomically: true)
    }
}

/// Runs when this module loads. Exact only compiles Swift files the contract
/// reaches, so the separate argv file never linked. `--compositor-host` starts
/// the Wayland socket inside this process.
@_used
private let wawonaCompositorHostLaunch: Void = {
    let name = Bundle.main.executableURL?.lastPathComponent ?? ""
    let flagged = CommandLine.arguments.contains("--compositor-host")
    if name == "WawonaCompositorHost" || flagged {
        CompositorHostInProcess.run()
    }
}()

private enum CBufferDataLayout {
    static let windowId = 0
    static let surfaceId = 8
    static let bufferId = 16
    static let width = 24
    static let height = 28
    static let stride = 32
    static let format = 36
    static let pixels = 40
    /// `CBufferData.size`. Authoritative readable byte count. Not stride * height.
    static let byteSize = 48
    static let iosurfaceId = 64
    static let cpuYFlip = 68
    static let topOriginRowReverse = 72
    static let bufferScale = 76
    /// `CBufferData.content_seq`. Rust `offset_of` asserts 80.
    static let contentSeq = 80
}

@_silgen_name("WWNCoreNew")
private func WWNCoreNew() -> UnsafeMutableRawPointer?
@_silgen_name("WWNCoreSetForceSSDForClientLaunch")
private func WWNCoreSetForceSSDForClientLaunch(_ core: UnsafeMutableRawPointer?, _ enabled: Bool)

@_silgen_name("WWNCoreStart")
private func WWNCoreStart(_ core: UnsafeMutableRawPointer?, _ socket: UnsafePointer<CChar>?) -> Bool
@_silgen_name("WWNCoreStop")
private func WWNCoreStop(_ core: UnsafeMutableRawPointer?) -> Bool
@_silgen_name("WWNCoreIsRunning")
private func WWNCoreIsRunning(_ core: UnsafeMutableRawPointer?) -> Bool
@_silgen_name("WWNCoreProcessEvents")
private func WWNCoreProcessEvents(_ core: UnsafeMutableRawPointer?) -> Bool
@_silgen_name("WWNBridgePopPendingBuffer")
private func WWNBridgePopPendingBuffer() -> UnsafeMutableRawPointer?
@_silgen_name("WWNCorePopPendingBuffer")
private func WWNCorePopPendingBuffer(_ core: UnsafeMutableRawPointer?) -> UnsafeMutableRawPointer?
@_silgen_name("WWNCorePopWindowEvent")
private func WWNCorePopWindowEvent(_ core: UnsafeMutableRawPointer?) -> UnsafeMutableRawPointer?
@_silgen_name("WWNWindowEventFree")
private func WWNWindowEventFree(_ event: UnsafeMutableRawPointer?)
@_silgen_name("WWNBufferDataFree")
private func WWNBufferDataFree(_ data: UnsafeMutableRawPointer?)
@_silgen_name("WWNCoreNotifyBufferConsumed")
private func WWNCoreNotifyBufferConsumed(
    _ core: UnsafeMutableRawPointer?, _ surfaceId: UInt32, _ bufferId: UInt64, _ timestamp: UInt32
)
@_silgen_name("WWNCoreGetTimestampMs")
private func WWNCoreGetTimestampMs(_ core: UnsafeMutableRawPointer?) -> UInt32
@_silgen_name("WWNCoreSetWindowHostSceneIndependent")
private func WWNCoreSetWindowHostSceneIndependent(
    _ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ independent: Bool)

private final class HostDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldHandleReopen(
        _ sender: NSApplication,
        hasVisibleWindows flag: Bool
    ) -> Bool {
        _ = sender
        _ = flag
        NSApp.setActivationPolicy(.accessory)
        return false
    }
}
#endif