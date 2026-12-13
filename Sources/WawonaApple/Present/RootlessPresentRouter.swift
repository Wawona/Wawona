#if os(macOS)
import AppKit
import Darwin
import Foundation
import IOSurface

/// Session lives outside the main-actor router so the presented handler can use it.
enum WWNPresentSessionBox {
    static let session = WWNRootlessSession()

    static func notifyDisplayed(
        surface: UInt32, generation: UInt64, presentedSeconds: CFTimeInterval, contentSeq: UInt64
    ) {
        guard surface != 0, contentSeq != 0, wwnPresentationConfirmed(presentedSeconds) else { return }
        let ns = UInt64(presentedSeconds * 1_000_000_000)
        guard ns > 0 else { return }
        _ = session.withCore(generation: generation) { core in
            WWNCoreNotifyDisplayed(core, surface, contentSeq, ns, 0)
        }
    }

    static func notifyFramePaced(surface: UInt32, generation: UInt64, contentSeq: UInt64) {
        guard surface != 0 else { return }
        var ts = timespec()
        guard clock_gettime(CLOCK_MONOTONIC, &ts) == 0 else { return }
        let ms64 = UInt64(ts.tv_sec) * 1000 + UInt64(ts.tv_nsec) / 1_000_000
        let ms = ms64 > UInt64(UInt32.max) ? UInt32.max : UInt32(ms64)
        guard ms > 0 else { return }
        _ = session.withCore(generation: generation) { core in
            WWNCoreNotifyFramePaced(core, surface, ms)
            if contentSeq != 0 { WWNCoreDiscardContent(core, surface, contentSeq) }
        }
    }
}

/// Routes Smithay / bridge pool SHM into per-toplevel `WWNRootlessMetalWindow`.
@MainActor
@objc(WWNRootlessPresentRouter)
public final class RootlessPresentRouter: NSObject {
    @objc public static let shared = RootlessPresentRouter()

    private var windows: [UInt64: WWNRootlessMetalWindow] = [:]
    private var pendingTitles: [UInt64: String] = [:]
    private var pendingServerSide: [UInt64: Bool] = [:]
    @discardableResult
    public func applyHostConfigureToFirst(width: Int, height: Int) -> Bool {
        guard let window = windows.values.first else { return false }
        window.applyHostConfigure(width: UInt32(width), height: UInt32(height))
        return true
    }

    public func noteTitle(id: UInt64, title: String) {
        guard !title.isEmpty else { return }
        pendingTitles[id] = title
        windows[id]?.title = title
    }

    public func applyCommittedChrome(windowId: UInt64, serverSide: Bool) {
        pendingServerSide[windowId] = serverSide
        windows[windowId]?.applyCommittedChrome(serverSide: serverSide)
    }

    @objc public var isEnabled: Bool {
        ProcessInfo.processInfo.environment["WWN_ROOTLESS_PRESENT"] != "0"
    }

    private override init() {
        super.init()
    }

    @objc(ensureWindowWithId:width:height:title:)
    public func ensureWindow(id: UInt64, width: Int, height: Int, title: String) {
        guard isEnabled else { return }
        guard width > 0, height > 0 else { return }
        let w = width
        let h = height
        let resolved = title.isEmpty ? (pendingTitles[id] ?? "") : title
        if let existing = windows[id] {
            // The user owns the native frame after the window exists.
            // A later SHM buffer must not call setContentSize.
            if !resolved.isEmpty {
                existing.title = resolved
            }
            if existing.isMiniaturized || existing.isVisible { return }
            existing.center()
            existing.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
            return
        }
        let window = WWNRootlessMetalWindow(
            surfaceId: id,
            contentSize: NSSize(width: CGFloat(w), height: CGFloat(h))
        )
        window.title = resolved.isEmpty ? "Wawona client" : resolved
        if let serverSide = pendingServerSide[id] {
            window.applyCommittedChrome(serverSide: serverSide)
        }
        window.isReleasedWhenClosed = false
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        windows[id] = window
    }

    @objc(closeWindowWithId:)
    public func closeWindow(id: UInt64) {
        guard let window = windows.removeValue(forKey: id) else { return }
        window.shutdownPresent()
        window.orderOut(nil)
    }

    @objc(presentShmForWindow:pixels:width:height:stride:frameSeq:format:bufferScale:waylandSurface:bottomUp:readableBytes:)
    @discardableResult
    public func presentShm(
        windowId: UInt64,
        pixels: UnsafeMutablePointer<UInt8>,
        width: Int,
        height: Int,
        stride: Int,
        frameSeq: UInt64,
        format: UInt32 = 0,
        bufferScale: Int = 1,
        waylandSurface: UInt32 = 0,
        bottomUp: Bool,
        readableBytes: Int
    ) -> Bool {
        guard isEnabled else { return false }
        guard case .success(let need) = wwnValidateShm(
            width: width, height: height, stride: stride, format: format,
            byteCount: readableBytes, maxEdge: 16384
        ) else { return false }
        let logicalW = width / max(bufferScale, 1)
        let logicalH = height / max(bufferScale, 1)
        ensureWindow(id: windowId, width: logicalW, height: logicalH, title: windows[windowId]?.title ?? "")
        guard let window = windows[windowId] else { return false }

        let rowBytes = width * 4
        let byteCount = need
        var data = Data(count: byteCount)
        data.withUnsafeMutableBytes { dst in
            guard let out = dst.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            if bottomUp {
                for y in 0..<height {
                    let srcRow = height - 1 - y
                    let src = pixels.advanced(by: srcRow * stride)
                    let dstRow = out.advanced(by: y * rowBytes)
                    for x in 0..<width {
                        let si = x * 4
                        let di = x * 4
                        dstRow[di] = src[si]
                        dstRow[di + 1] = src[si + 1]
                        dstRow[di + 2] = src[si + 2]
                        dstRow[di + 3] = src[si + 3]
                    }
                }
            } else {
                memcpy(out, pixels, byteCount)
            }
        }
        if waylandSurface != 0 { window.bindWaylandSurface(waylandSurface) }
        guard window.presentShmBytes(
            data, width: width, height: height, stride: bottomUp ? rowBytes : stride,
            format: format, bufferScale: bufferScale, frameSeq: frameSeq
        ) else { return false }
        switch window.scheduler.unshownDiscard {
        case .none:
            break
        case .oldest:
            discardUnshown(surface: waylandSurface, keepOldest: false)
        case .second:
            discardUnshown(surface: waylandSurface, keepOldest: true)
        }
        recordProofStamp(frameSeq: frameSeq, windowId: windowId)
        return true
    }

    @objc(presentIOSurfaceForWindow:surface:frameSeq:)
    @discardableResult
    public func presentIOSurface(windowId: UInt64, surface: IOSurface, frameSeq: UInt64) -> Bool {
        guard isEnabled else { return false }
        ensureWindow(
            id: windowId,
            width: surface.width,
            height: surface.height,
            title: windows[windowId]?.title ?? ""
        )
        guard let window = windows[windowId] else { return false }
        window.presentIOSurface(surface, frameSeq: frameSeq)
        recordProofStamp(frameSeq: frameSeq, windowId: windowId)
        return true
    }

    /// Highest `lastPresentedFrameSeq` across live rootless windows (proof harness).
    @objc public var maxLastPresentedFrameSeq: UInt64 {
        windows.values.map(\.lastPresentedFrameSeq).max() ?? 0
    }

    private func recordProofStamp(frameSeq: UInt64, windowId: UInt64) {
        guard let path = ProcessInfo.processInfo.environment["WWN_ROOTLESS_PROBE"] else { return }
        let shown = windows[windowId]?.lastPresentedFrameSeq ?? 0
        let body = "phase=accepted\ncontent_seq=\(frameSeq)\nwindow_id=\(windowId)\ndisplayed_seq=\(shown)\n"
        try? body.write(to: URL(fileURLWithPath: path), atomically: true, encoding: .utf8)
    }

    nonisolated public func withCore(_ body: (UnsafeMutableRawPointer) -> Void) {
        _ = WWNPresentSessionBox.session.withCurrent(body)
    }

    nonisolated public func beginSession(_ core: UnsafeMutableRawPointer?) {
        WWNPresentSessionBox.session.begin(core)
    }

    nonisolated public func endSession() {
        WWNPresentSessionBox.session.end()
    }

    nonisolated public func discardUnshown(surface: UInt32, keepOldest: Bool) {
        guard surface != 0 else { return }
        _ = WWNPresentSessionBox.session.withCurrent { core in
            WWNCoreDiscardUnshown(core, surface, keepOldest ? 1 : 0)
        }
    }

    /// `presentedSeconds` is `MTLDrawable.presentedTime`. A zero time is not evidence.
    /// `contentSeq` is the commit's content id, not a `wl_buffer` id.
    nonisolated public func notifyDisplayed(
        surface: UInt32, generation: UInt64, presentedSeconds: CFTimeInterval, contentSeq: UInt64
    ) {
        WWNPresentSessionBox.notifyDisplayed(
            surface: surface, generation: generation, presentedSeconds: presentedSeconds, contentSeq: contentSeq
        )
    }

    /// Drawable handler ran, but `presentedTime` is not scanout evidence.
    nonisolated public func notifyFramePaced(surface: UInt32, generation: UInt64, contentSeq: UInt64) {
        WWNPresentSessionBox.notifyFramePaced(surface: surface, generation: generation, contentSeq: contentSeq)
    }
}

@_silgen_name("WWNCoreDiscardUnshown")
private func WWNCoreDiscardUnshown(
    _ core: UnsafeMutableRawPointer?, _ surfaceId: UInt32, _ keepOldest: UInt8
)

@_silgen_name("WWNCoreNotifyDisplayed")
private func WWNCoreNotifyDisplayed(
    _ core: UnsafeMutableRawPointer?, _ surfaceId: UInt32, _ contentSeq: UInt64,
    _ timestampNs: UInt64, _ refreshNs: UInt64
)

@_silgen_name("WWNCoreNotifyFramePaced")
private func WWNCoreNotifyFramePaced(
    _ core: UnsafeMutableRawPointer?, _ surfaceId: UInt32, _ timestampMs: UInt32
)

@_silgen_name("WWNCoreDiscardContent")
private func WWNCoreDiscardContent(
    _ core: UnsafeMutableRawPointer?, _ surfaceId: UInt32, _ contentSeq: UInt64
)
#endif