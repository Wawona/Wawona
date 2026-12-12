#if os(macOS)
import AppKit
import Foundation
import IOSurface

/// Routes Smithay / bridge pool SHM into per-toplevel `WWNRootlessMetalWindow`.
@MainActor
@objc(WWNRootlessPresentRouter)
public final class RootlessPresentRouter: NSObject {
    @objc public static let shared = RootlessPresentRouter()

    private var windows: [UInt64: WWNRootlessMetalWindow] = [:]
    private var pendingTitles: [UInt64: String] = [:]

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

    @objc public var isEnabled: Bool {
        ProcessInfo.processInfo.environment["WWN_ROOTLESS_PRESENT"] != "0"
    }

    private override init() {
        super.init()
    }

    @objc(ensureWindowWithId:width:height:title:)
    public func ensureWindow(id: UInt64, width: Int, height: Int, title: String) {
        guard isEnabled else { return }
        let w = max(width, 64)
        let h = max(height, 64)
        let resolved = title.isEmpty ? (pendingTitles[id] ?? "") : title
        if let existing = windows[id] {
            // During a user drag the content view is already the requested
            // size. Snapping it back to the previous SHM buffer stretches
            // that buffer and fights the resize.
            if !existing.inLiveResize && !existing.styleMask.contains(.fullScreen) {
                let frame = NSRect(x: 0, y: 0, width: CGFloat(w), height: CGFloat(h))
                existing.setContentSize(frame.size)
            }
            if !resolved.isEmpty {
                existing.title = resolved
            }
            if !existing.isVisible {
                existing.center()
                existing.makeKeyAndOrderFront(nil)
                NSApp.activate(ignoringOtherApps: true)
            }
            return
        }
        let window = WWNRootlessMetalWindow(
            surfaceId: id,
            contentSize: NSSize(width: CGFloat(w), height: CGFloat(h))
        )
        window.title = resolved.isEmpty ? "Wawona client" : resolved
        window.isReleasedWhenClosed = false
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        windows[id] = window
    }

    @objc(closeWindowWithId:)
    public func closeWindow(id: UInt64) {
        guard let window = windows.removeValue(forKey: id) else { return }
        window.orderOut(nil)
    }

    @objc(presentShmForWindow:pixels:width:height:stride:frameSeq:bottomUp:)
    @discardableResult
    public func presentShm(
        windowId: UInt64,
        pixels: UnsafeMutablePointer<UInt8>,
        width: Int,
        height: Int,
        stride: Int,
        frameSeq: UInt64,
        bottomUp: Bool
    ) -> Bool {
        guard isEnabled, width > 0, height > 0, stride > 0 else { return false }
        ensureWindow(id: windowId, width: width, height: height, title: windows[windowId]?.title ?? "")
        guard let window = windows[windowId] else { return false }

        let rowBytes = width * 4
        let byteCount = stride * height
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
        window.presentShmBytes(data, width: width, height: height, stride: rowBytes, frameSeq: frameSeq)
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
        let body = "frame_seq=\(frameSeq)\nwindow_id=\(windowId)\nmax_seq=\(maxLastPresentedFrameSeq)\n"
        try? body.write(to: URL(fileURLWithPath: path), atomically: true, encoding: .utf8)
    }
}
#endif