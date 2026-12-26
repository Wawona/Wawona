#if os(macOS)
import AppKit
import Darwin
import Foundation
import IOSurface

/// Session lives outside the main-actor router so the presented handler can use it.
/// Logical screen size plus the display backing scale. `wl_output.scale` and
/// fractional scale then ask clients for a Retina buffer.
@MainActor func wwnAdvertiseHostOutputScale(_ core: UnsafeMutableRawPointer) {
    let screen = NSScreen.main ?? NSScreen.screens.first
    let frame = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1280, height: 800)
    let scale: Float = (WWNPresentSessionBox.retinaOverride ?? !UserDefaults.standard.bool(forKey: "DisableRetina")) ? Float(max(screen?.backingScaleFactor ?? 1, 1)) : 1
    let width = UInt32(max(1, frame.width.rounded()))
    let height = UInt32(max(1, frame.height.rounded()))
    WWNCoreSetOutputSize(core, width, height, scale)
}

@_silgen_name("WWNCoreSetOutputSize")
private func WWNCoreSetOutputSize(
    _ core: UnsafeMutableRawPointer?, _ width: UInt32, _ height: UInt32, _ scale: Float)

enum WWNPresentSessionBox {
    @MainActor static var retinaOverride: Bool?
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

    static func notifyFramePaced(surface: UInt32, generation: UInt64) {
        guard surface != 0 else { return }
        var ts = timespec()
        guard clock_gettime(CLOCK_MONOTONIC, &ts) == 0 else { return }
        let ms64 = UInt64(ts.tv_sec) * 1000 + UInt64(ts.tv_nsec) / 1_000_000
        let ms = ms64 > UInt64(UInt32.max) ? UInt32.max : UInt32(ms64)
        guard ms > 0 else { return }
        _ = session.withCore(generation: generation) { core in
            WWNCoreNotifyFramePaced(core, surface, ms)
        }
    }
}

/// Routes Smithay / bridge pool SHM into per-toplevel `WWNRootlessMetalWindow`.
@MainActor
@objc(WWNRootlessPresentRouter)
public final class RootlessPresentRouter: NSObject {
    @objc public static let shared = RootlessPresentRouter()
    var wantsThumbnail: ((NSWindow) -> Bool)?
    private var lastThumbnail: TimeInterval = 0

    public var didOpenToplevel: ((NSWindow) -> Void)?
    private var windows: [UInt64: WWNRootlessMetalWindow] = [:]
    private var pendingTitles: [UInt64: String] = [:]
    private var nativeTabs = Set<UInt64>()

    // A tab needs a titled frame only for the lifetime of its group.
    public func join(_ window: NSWindow, to owner: NSWindow) {
        guard let client = window as? WWNRootlessMetalWindow,
              windows[client.surfaceId] === client, owner !== window,
              !(owner.tabbedWindows?.contains(window) ?? false) else { return }
        nativeTabs.insert(client.surfaceId)
        client.applyCommittedChrome(serverSide: true)
        client.tabbingIdentifier = owner.tabbingIdentifier
        owner.addTabbedWindow(client, ordered: .above)
        client.makeKeyAndOrderFront(nil)
    }

    public func restoreDetachedChrome() {
        guard !nativeTabs.isEmpty, NSEvent.pressedMouseButtons == 0 else { return }
        for id in nativeTabs {
            guard let window = windows[id], (window.tabbedWindows?.count ?? 0) < 2 else { continue }
            nativeTabs.remove(id)
            window.applyCommittedChrome(serverSide: pendingServerSide[id] ?? false)
        }
    }

    private var pendingServerSide: [UInt64: Bool] = [:]
    private var popupParents: [UInt64: UInt64] = [:]
    private var popupPlaces: [UInt64: PopupPlace] = [:]
    /// The compositor-host drag loop calls this so a resize request is
    /// applied before the next mouse drag, while the button is still down.
    public var drainHostEvents: (() -> Void)?

    private struct PopupPlace {
        var parent: UInt64
        var x: Int32
        var y: Int32
    }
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
        guard !nativeTabs.contains(windowId) else { return }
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
            if existing.isMiniaturized || existing.isVisible || existing.tabGroup != nil { return }
            if popupPlaces[id] != nil {
                attachPopup(id)
                existing.orderFront(nil)
                return
            }
            existing.center()
            existing.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
            return
        }
        let window = WWNRootlessMetalWindow(
            surfaceId: id,
            contentSize: NSSize(width: CGFloat(w), height: CGFloat(h))
        )
        let parentWindow = popupParents[id].flatMap { windows[$0] }
        window.title = resolved.isEmpty ? (parentWindow?.title ?? "") : resolved
        if let serverSide = pendingServerSide[id] {
            window.applyCommittedChrome(serverSide: serverSide)
        }
        window.isReleasedWhenClosed = false
        windows[id] = window
        if parentWindow != nil {
            attachPopup(id)
            window.orderFront(nil)
        } else {
            window.center()
            window.makeKeyAndOrderFront(nil)
            didOpenToplevel?(window)
            if (window.tabbedWindows?.count ?? 0) > 1 { nativeTabs.insert(id) }
            NSApp.activate(ignoringOtherApps: true)
        }
    }

    /// xdg_popup position is parent-relative, top-left, y down.
    public func notePopup(id: UInt64, parent: UInt64, x: Int32, y: Int32) {
        guard parent != 0 else { return }
        popupParents[id] = parent
        popupPlaces[id] = PopupPlace(parent: parent, x: x, y: y)
        attachPopup(id)
    }

    public func notePopupReposition(id: UInt64, x: Int32, y: Int32) {
        guard var place = popupPlaces[id] else { return }
        place.x = x
        place.y = y
        popupPlaces[id] = place
        attachPopup(id)
    }

    private func attachPopup(_ id: UInt64) {
        guard let place = popupPlaces[id],
              let window = windows[id],
              let parent = windows[place.parent]
        else { return }
        if window.parent !== parent {
            parent.addChildWindow(window, ordered: .above)
        }
        // A popover follows its parent. It is not its own Exposé window.
        window.collectionBehavior = [.transient, .ignoresCycle]
        window.isExcludedFromWindowsMenu = true
        let height = window.frame.height
        window.setFrameOrigin(NSPoint(
            x: parent.frame.minX + CGFloat(place.x),
            y: parent.frame.maxY - CGFloat(place.y) - height
        ))
    }

    public func clientMinimize(id: UInt64) {
        windows[id]?.miniaturize(nil)
    }

    public func clientBeginMove(id: UInt64) {
        windows[id]?.armMoveFromProtocol()
    }

    public func clientBeginResize(id: UInt64, edges: UInt8) {
        windows[id]?.armResizeFromProtocol(edges: edges)
    }

    public func clientZoom(id: UInt64, on: Bool) {
        windows[id]?.applyMaximized(on)
    }

    /// Committed XDG min/max, in window-geometry points. The native content
    /// limit adds the shadow that sits outside that geometry.
    public func noteConstraints(id: UInt64, minW: UInt32, minH: UInt32, maxW: Int32, maxH: Int32) {
        guard let window = windows[id] else { return }
        var geomX: Int32 = 0
        var geomY: Int32 = 0
        var geomW: UInt32 = 0
        var geomH: UInt32 = 0
        let haveGeom = WWNPresentSessionBox.session.withCurrent { core in
            WWNCoreCommittedWindowGeometry(core, id, &geomX, &geomY, &geomW, &geomH)
        } ?? false
        let content = window.contentRect(forFrameRect: window.frame).size
        var inset = NSSize.zero
        if haveGeom, geomW > 0, geomH > 0 {
            let right = content.width - CGFloat(geomX) - CGFloat(geomW)
            let bottom = content.height - CGFloat(geomY) - CGFloat(geomH)
            inset.width = max(0, CGFloat(geomX) + right)
            inset.height = max(0, CGFloat(geomY) + bottom)
        }
        window.applyClientConstraints(
            min: NSSize(width: CGFloat(minW), height: CGFloat(minH)),
            max: NSSize(width: CGFloat(max(0, maxW)), height: CGFloat(max(0, maxH))),
            shadow: inset
        )
    }

    @objc(closeWindowWithId:)
    public func closeWindow(id: UInt64) {
        let children = popupParents.filter { $0.value == id }.map(\.key)
        for child in children {
            closeWindow(id: child)
        }
        nativeTabs.remove(id)
        pendingServerSide.removeValue(forKey: id)
        pendingTitles.removeValue(forKey: id)
        popupPlaces.removeValue(forKey: id)
        let wasPopup = popupParents.removeValue(forKey: id) != nil
        guard let window = windows.removeValue(forKey: id) else { return }
        if wasPopup {
            WWNPresentSessionBox.session.withCurrent { core in
                _ = WWNCoreNotifyPopupDismissed(core, id)
            }
        }
        window.parent?.removeChildWindow(window)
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
        var geomX: Int32 = 0
        var geomY: Int32 = 0
        var geomW: UInt32 = 0
        var geomH: UInt32 = 0
        let haveGeom = WWNPresentSessionBox.session.withCurrent { core in
            WWNCoreCommittedWindowGeometry(core, windowId, &geomX, &geomY, &geomW, &geomH)
        } ?? false
        var scale = max(bufferScale, 1)
        // Viewport clients leave wl_surface.scale at 1. Geometry is logical,
        // so a 2x buffer is about twice the frame on both axes.
        if scale == 1, haveGeom, geomW > 8, geomH > 8 {
            let sx = Double(width) / Double(geomW)
            let sy = Double(height) / Double(geomH)
            let rx = sx.rounded()
            let ry = sy.rounded()
            if rx == ry, rx >= 2, rx <= 8, abs(sx - rx) < 0.4, abs(sy - ry) < 0.4 {
                scale = Int(rx)
            }
        }
        let logicalW = width / scale
        let logicalH = height / scale
        // xdg window geometry is logical. The SHM buffer is scale times that.
        let originX = Int(geomX) * scale
        let originY = Int(geomY) * scale
        let frameW = Int(geomW) * scale
        let frameH = Int(geomH) * scale
        let crop = haveGeom && originX >= 0 && originY >= 0 && frameW > 0 && frameH > 0
            && originX + frameW <= width && originY + frameH <= height
            && (originX != 0 || originY != 0 || frameW != width || frameH != height)
        let openW = haveGeom && geomW > 0 ? Int(geomW) : logicalW
        let openH = haveGeom && geomH > 0 ? Int(geomH) : logicalH
        ensureWindow(id: windowId, width: openW, height: openH, title: windows[windowId]?.title ?? "")
        guard let window = windows[windowId] else { return false }
        if crop {
            window.alignToClientFrame(width: Int(geomW), height: Int(geomH))
        }

        let outW = crop ? frameW : width
        let outH = crop ? frameH : height
        let rowBytes = outW * 4
        var data = Data(count: outW * outH * 4)
        data.withUnsafeMutableBytes { dst in
            guard let out = dst.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
            if crop {
                for row in 0..<frameH {
                    let srcY = bottomUp ? (height - 1 - (originY + row)) : (originY + row)
                    let src = pixels.advanced(by: srcY * stride + originX * 4)
                    memcpy(out.advanced(by: row * rowBytes), src, rowBytes)
                }
            } else if bottomUp {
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
                memcpy(out, pixels, need)
            }
        }
        if waylandSurface != 0 { window.bindWaylandSurface(waylandSurface) }
        // The AppKit frame is the full CSD surface the user sized. Do not
        // grow it to a buffer that still includes margins the configure
        // already subtracted. That growth re-enters windowDidResize.
        guard window.presentShmBytes(
            data, width: outW, height: outH, stride: rowBytes,
            format: format, bufferScale: scale, frameSeq: frameSeq
        ) else { return false }
        let now = ProcessInfo.processInfo.systemUptime
        if now - lastThumbnail > 0.4, wantsThumbnail?(window) == true,
           let provider = CGDataProvider(data: data as CFData),
           let frame = CGImage(width: outW, height: outH, bitsPerComponent: 8, bitsPerPixel: 32,
                bytesPerRow: rowBytes, space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: [.byteOrder32Little, CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue)],
                provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent) {
            lastThumbnail = now
            let image = NSImage(cgImage: frame, size: .zero)
            NotificationCenter.default.post(name: .init("WWNMachineFrame"), object: window, userInfo: ["image": image])
        }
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
    nonisolated public func notifyFramePaced(surface: UInt32, generation: UInt64) {
        WWNPresentSessionBox.notifyFramePaced(surface: surface, generation: generation)
    }
}

@_silgen_name("WWNCoreNotifyPopupDismissed")
private func WWNCoreNotifyPopupDismissed(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64) -> Bool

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

@_silgen_name("WWNCoreCommittedWindowGeometry")
private func WWNCoreCommittedWindowGeometry(
    _ core: UnsafeMutableRawPointer, _ windowId: UInt64,
    _ outX: UnsafeMutablePointer<Int32>, _ outY: UnsafeMutablePointer<Int32>,
    _ outW: UnsafeMutablePointer<UInt32>, _ outH: UnsafeMutablePointer<UInt32>
) -> Bool

@_silgen_name("WWNCoreDiscardContent")
private func WWNCoreDiscardContent(
    _ core: UnsafeMutableRawPointer?, _ surfaceId: UInt32, _ contentSeq: UInt64
)
#endif
