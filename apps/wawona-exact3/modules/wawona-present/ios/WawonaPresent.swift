// iOS/iPadOS compositor viewport for `local/wawona-present`.
// Links directly to the static `libwawona.a` Rust Wayland compositor core,
// creates a real Wayland Unix socket inside the app sandbox runtime dir,
// presents genuine CPU `wl_shm` client buffers via CoreGraphics/CALayer,
// forwards UIKit multi-touch events into the Wayland seat, and tears down
// sessions/sockets cleanly on Stop or unmount.
import CoreGraphics
import Foundation
import QuartzCore
import UIKit
import ExactAppModules

// MARK: - C ABI bindings to libwawona.a (matches Wawona/src/ffi/c_api.rs)

@_silgen_name("WWNCoreNew")
private func WWNCoreNew() -> UnsafeMutableRawPointer?

@_silgen_name("WWNCoreStart")
private func WWNCoreStart(_ core: UnsafeMutableRawPointer, _ socketName: UnsafePointer<CChar>) -> Bool

@_silgen_name("WWNCoreStop")
private func WWNCoreStop(_ core: UnsafeMutableRawPointer) -> Bool

@_silgen_name("WWNCoreFree")
private func WWNCoreFree(_ core: UnsafeMutableRawPointer)

@_silgen_name("WWNCoreIsRunning")
private func WWNCoreIsRunning(_ core: UnsafeMutableRawPointer) -> Bool

@_silgen_name("WWNCoreGetSocketPath")
private func WWNCoreGetSocketPath(_ core: UnsafeMutableRawPointer) -> UnsafeMutablePointer<CChar>?

@_silgen_name("WWNStringFree")
private func WWNStringFree(_ s: UnsafeMutablePointer<CChar>?)

@_silgen_name("WWNCoreGetClientCount")
private func WWNCoreGetClientCount(_ core: UnsafeMutableRawPointer) -> UInt32

@_silgen_name("WWNCoreDisconnectAllClients")
private func WWNCoreDisconnectAllClients(_ core: UnsafeMutableRawPointer) -> UInt32

@_silgen_name("WWNCoreProcessEvents")
private func WWNCoreProcessEvents(_ core: UnsafeMutableRawPointer) -> Bool

@_silgen_name("WWNCoreFlushClients")
private func WWNCoreFlushClients(_ core: UnsafeMutableRawPointer)

@_silgen_name("WWNCoreSetOutputSize")
private func WWNCoreSetOutputSize(_ core: UnsafeMutableRawPointer, _ width: UInt32, _ height: UInt32, _ scale: Float)

@_silgen_name("WWNCoreInjectWindowResize")
private func WWNCoreInjectWindowResize(_ core: UnsafeMutableRawPointer, _ windowId: UInt64, _ width: UInt32, _ height: UInt32)

@_silgen_name("WWNCorePopPendingBuffer")
private func WWNCorePopPendingBuffer(_ core: UnsafeMutableRawPointer) -> UnsafeMutablePointer<WWNCBufferData>?

@_silgen_name("WWNBufferDataFree")
private func WWNBufferDataFree(_ data: UnsafeMutablePointer<WWNCBufferData>?)

@_silgen_name("WWNCoreNotifyBufferConsumed")
private func WWNCoreNotifyBufferConsumed(_ core: UnsafeMutableRawPointer, _ surfaceId: UInt32, _ bufferId: UInt64, _ timestamp: UInt32)

@_silgen_name("WWNCoreNotifyDisplayed")
private func WWNCoreNotifyDisplayed(_ core: UnsafeMutableRawPointer, _ surfaceId: UInt32, _ contentSeq: UInt64, _ timestampNs: UInt64, _ refreshNs: UInt64)

@_silgen_name("WWNCoreInjectTouchDownForWindow")
private func WWNCoreInjectTouchDownForWindow(_ core: UnsafeMutableRawPointer, _ windowId: UInt64, _ id: Int32, _ x: Double, _ y: Double, _ timestampMs: UInt32)

@_silgen_name("WWNCoreInjectTouchMotionForWindow")
private func WWNCoreInjectTouchMotionForWindow(_ core: UnsafeMutableRawPointer, _ windowId: UInt64, _ id: Int32, _ x: Double, _ y: Double, _ timestampMs: UInt32)

@_silgen_name("WWNCoreInjectTouchUpForWindow")
private func WWNCoreInjectTouchUpForWindow(_ core: UnsafeMutableRawPointer, _ windowId: UInt64, _ id: Int32, _ timestampMs: UInt32)

@_silgen_name("WWNCoreInjectTouchCancel")
private func WWNCoreInjectTouchCancel(_ core: UnsafeMutableRawPointer)

@_silgen_name("WWNCoreInject_touch_frame")
private func WWNCoreInjectTouchFrame(_ core: UnsafeMutableRawPointer)

/// Exact mirror of `#[repr(C)] pub struct CBufferData` in `src/ffi/c_api.rs`.
private struct WWNCBufferData {
    var windowId: UInt64
    var surfaceId: UInt32
    var _pad0: UInt32
    var bufferId: UInt64
    var width: UInt32
    var height: UInt32
    var stride: UInt32
    var format: UInt32
    var pixels: UnsafeMutablePointer<UInt8>?
    var size: Int
    var capacity: Int
    var iosurfaceId: UInt32
    var cpuYFlip: UInt8
    var _padPresent0: UInt8
    var _padPresent1: UInt8
    var _padPresent2: UInt8
    var topOriginRowReverse: UInt8
    var _padScale0: UInt8
    var _padScale1: UInt8
    var _padScale2: UInt8
    var bufferScale: UInt32
    var contentSeq: UInt64
}

@MainActor
final class WawonaPresentModule: ExactModule {
    override class var views: [String: ExactNativeFactory] {
        let factory = LocalWawonaPresent_WaylandPresent.factory { _, events in
            WawonaPresentIosInstance(events: events)
        }
        return [
            "wayland-present": factory,
            "local-s14-wawona-present-wayland-present": factory,
        ]
    }
}

@MainActor
private final class WawonaPresentSurfaceView: UIView {
    var onLayoutChanged: ((CGSize, CGFloat) -> Void)?
    var onTouchesBegan: ((Set<UITouch>, UIEvent?) -> Void)?
    var onTouchesMoved: ((Set<UITouch>, UIEvent?) -> Void)?
    var onTouchesEnded: ((Set<UITouch>, UIEvent?) -> Void)?
    var onTouchesCancelled: ((Set<UITouch>, UIEvent?) -> Void)?
    var onWillMoveToSuperview: ((UIView?) -> Void)?

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = window?.screen.scale ?? UIScreen.main.scale
        onLayoutChanged?(bounds.size, max(scale, 1.0))
    }

    override func willMove(toSuperview newSuperview: UIView?) {
        super.willMove(toSuperview: newSuperview)
        onWillMoveToSuperview?(newSuperview)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        onTouchesBegan?(touches, event)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        onTouchesMoved?(touches, event)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        onTouchesEnded?(touches, event)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        onTouchesCancelled?(touches, event)
    }
}

@MainActor
private final class WawonaPresentIosInstance: LocalWawonaPresent_WaylandPresent {
    private let container = WawonaPresentSurfaceView()
    private let frameLayer = CALayer()
    private let overlayStack = UIStackView()
    private let badge = UILabel()
    private let titleLabel = UILabel()
    private let detailLabel = UILabel()
    private let metaLabel = UILabel()

    private var core: UnsafeMutableRawPointer?
    private var displayLink: CADisplayLink?
    private var activeMachineId: String = ""
    private var activeSocketPath: String?
    private var activeWindowId: UInt64 = 0
    private var activeTouchIds: [ObjectIdentifier: Int32] = [:]
    private var nextTouchId: Int32 = 0
    private var lastOutputWidth: UInt32 = 0
    private var lastOutputHeight: UInt32 = 0
    private var framesPresented: UInt64 = 0
    private var buffersReleased: UInt64 = 0
    private var touchEventsSent: UInt64 = 0
    private var lastClientCount: UInt32 = 0
    private var currentTouchMode: String = "multi-touch"
    private var currentEndpointHint: String = ""

    override var view: UIView { container }

    override init(events: ExactNativeEvents) {
        precondition(MemoryLayout<WWNCBufferData>.offset(of: \.size) == 48, "CBufferData.size offset mismatch")
        precondition(MemoryLayout<WWNCBufferData>.offset(of: \.bufferScale) == 76, "CBufferData.bufferScale offset mismatch")
        precondition(MemoryLayout<WWNCBufferData>.offset(of: \.contentSeq) == 80, "CBufferData.contentSeq offset mismatch")
        super.init(events: events)

        container.backgroundColor = UIColor(red: 0.043, green: 0.051, blue: 0.071, alpha: 1.0)
        container.isMultipleTouchEnabled = true
        container.isUserInteractionEnabled = true
        container.accessibilityIdentifier = "wwn.compositor.surface"

        frameLayer.contentsGravity = .resizeAspect
        frameLayer.magnificationFilter = .nearest
        frameLayer.backgroundColor = UIColor.clear.cgColor
        container.layer.addSublayer(frameLayer)

        badge.text = "  Not Mounted  "
        badge.font = .preferredFont(forTextStyle: .caption1)
        badge.textColor = UIColor(white: 0.85, alpha: 1.0)
        badge.backgroundColor = UIColor(red: 0.16, green: 0.18, blue: 0.22, alpha: 1.0)
        badge.layer.cornerRadius = 12
        badge.layer.masksToBounds = true
        badge.adjustsFontForContentSizeCategory = true

        titleLabel.font = .preferredFont(forTextStyle: .headline)
        titleLabel.textColor = .white
        titleLabel.textAlignment = .center
        titleLabel.adjustsFontForContentSizeCategory = true

        detailLabel.font = .preferredFont(forTextStyle: .footnote)
        detailLabel.textColor = UIColor(white: 0.72, alpha: 1.0)
        detailLabel.textAlignment = .center
        detailLabel.numberOfLines = 0
        detailLabel.adjustsFontForContentSizeCategory = true

        metaLabel.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        metaLabel.textColor = UIColor(white: 0.56, alpha: 1.0)
        metaLabel.textAlignment = .center
        metaLabel.numberOfLines = 0

        overlayStack.axis = .vertical
        overlayStack.alignment = .center
        overlayStack.spacing = 10
        overlayStack.isUserInteractionEnabled = false
        overlayStack.translatesAutoresizingMaskIntoConstraints = false
        [badge, titleLabel, detailLabel, metaLabel].forEach { overlayStack.addArrangedSubview($0) }
        container.addSubview(overlayStack)
        NSLayoutConstraint.activate([
            overlayStack.leadingAnchor.constraint(greaterThanOrEqualTo: container.leadingAnchor, constant: 24),
            overlayStack.trailingAnchor.constraint(lessThanOrEqualTo: container.trailingAnchor, constant: -24),
            overlayStack.centerXAnchor.constraint(equalTo: container.centerXAnchor),
            overlayStack.centerYAnchor.constraint(equalTo: container.centerYAnchor),
        ])

        container.onLayoutChanged = { [weak self] size, scale in
            self?.handleLayout(size: size, scale: scale)
        }
        container.onTouchesBegan = { [weak self] touches, _ in
            self?.handleTouchesBegan(touches)
        }
        container.onTouchesMoved = { [weak self] touches, _ in
            self?.handleTouchesMoved(touches)
        }
        container.onTouchesEnded = { [weak self] touches, _ in
            self?.handleTouchesEnded(touches)
        }
        container.onTouchesCancelled = { [weak self] _, _ in
            self?.handleTouchesCancelled()
        }
        container.onWillMoveToSuperview = { [weak self] newSuperview in
            if newSuperview == nil {
                self?.stopCompositor(reason: "unmount")
            }
        }
    }

    deinit {
        MainActor.assumeIsolated {
            stopCompositor(reason: "deinit")
        }
    }

    override func update(_ props: Props) throws {
        let rawId = props.machineId.trimmingCharacters(in: .whitespacesAndNewlines)
        let sessionKey = rawId.isEmpty ? "default" : rawId
        let socket = props.infoSocket ?? ""
        let host = props.host ?? ""
        currentTouchMode = props.touch ?? "multi-touch"
        currentEndpointHint = !socket.isEmpty ? socket : (!host.isEmpty ? host : "")

        titleLabel.text = rawId.isEmpty ? "Wayland Session" : rawId

        if activeMachineId != sessionKey || core == nil {
            stopCompositor(reason: "session-switch")
            activeMachineId = sessionKey
            startCompositor(sessionKey: sessionKey)
        }
        refreshMeta()
    }

    // MARK: - Compositor Lifecycle

    private func sanitizedSocketStem(_ value: String) -> String {
        let mapped = value.lowercased().map { ch -> Character in
            ch.isLetter || ch.isNumber || ch == "-" ? ch : "-"
        }
        let stem = String(mapped).prefix(20)
        return stem.isEmpty ? "wayland-0" : "wwn-\(stem)"
    }

    private func startCompositor(sessionKey: String) {
        let stem = sanitizedSocketStem(sessionKey)
        let preferredDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("wwn-\(stem)", isDirectory: true)
        let socketName = "wayland-0"
        // macOS/iOS AF_UNIX sun_path max is 103 bytes (+ NUL). Simulator container paths exceed that.
        let runtimeDir: URL
        if preferredDir.appendingPathComponent(socketName).path.utf8.count <= 100 {
            runtimeDir = preferredDir
        } else {
            runtimeDir = URL(fileURLWithPath: "/tmp/wwn-\(stem.prefix(8))", isDirectory: true)
        }
        do {
            try FileManager.default.createDirectory(at: runtimeDir, withIntermediateDirectories: true, attributes: [
                .posixPermissions: NSNumber(value: 0o700),
            ])
        } catch {
            badge.text = "  Error  "
            detailLabel.text = "Failed to create XDG_RUNTIME_DIR: \(error.localizedDescription)"
            return
        }
        setenv("XDG_RUNTIME_DIR", runtimeDir.path, 1)
        if getenv("WAWONA_XKB_DATAROOT") == nil, let res = Bundle.main.resourceURL {
            for rel in ["xkb", "share/X11/xkb"] {
                let candidate = res.appendingPathComponent(rel, isDirectory: true)
                if FileManager.default.fileExists(atPath: candidate.path) {
                    setenv("WAWONA_XKB_DATAROOT", candidate.path, 1)
                    break
                }
            }
        }

        guard let created = WWNCoreNew() else {
            badge.text = "  Error  "
            detailLabel.text = "WWNCoreNew returned null."
            return
        }

        let started = socketName.withCString { WWNCoreStart(created, $0) }
        guard started || WWNCoreIsRunning(created) else {
            WWNCoreFree(created)
            badge.text = "  Error  "
            detailLabel.text = "WWNCoreStart failed for socket \(socketName)."
            return
        }

        core = created
        if let cPath = WWNCoreGetSocketPath(created) {
            activeSocketPath = String(cString: cPath)
            WWNStringFree(cPath)
        } else {
            activeSocketPath = runtimeDir.appendingPathComponent(socketName).path
        }

        // Write active socket path so external simulator tooling can attach a real wl_shm client.
        if let path = activeSocketPath {
            let marker = FileManager.default.temporaryDirectory.appendingPathComponent("wawona-active-socket.txt")
            try? path.write(to: marker, atomically: true, encoding: .utf8)
        }

        let scale = container.window?.screen.scale ?? UIScreen.main.scale
        handleLayout(size: container.bounds.size, scale: max(scale, 1.0))

        badge.text = "  Listening  "
        badge.backgroundColor = UIColor(red: 0.08, green: 0.34, blue: 0.22, alpha: 1.0)
        detailLabel.text = "Wayland compositor running. Connect a wl_shm client to the sandbox socket."
        overlayStack.isHidden = false

        let link = CADisplayLink(target: self, selector: #selector(pumpTick))
        link.add(to: .main, forMode: .common)
        displayLink = link

        logEvent("START session=\(sessionKey) socket=\(activeSocketPath ?? "unknown")")
        refreshMeta()
    }

    private func stopCompositor(reason: String) {
        displayLink?.invalidate()
        displayLink = nil
        if let c = core {
            let disconnected = WWNCoreDisconnectAllClients(c)
            let stopped = WWNCoreStop(c)
            WWNCoreFree(c)
            core = nil
            logEvent("STOP reason=\(reason) disconnected=\(disconnected) stopped=\(stopped) frames=\(framesPresented) released=\(buffersReleased) touches=\(touchEventsSent)")
        }
        if let path = activeSocketPath {
            try? FileManager.default.removeItem(atPath: path)
            try? FileManager.default.removeItem(atPath: path + ".lock")
            activeSocketPath = nil
        }
        activeWindowId = 0
        activeTouchIds.removeAll()
        lastClientCount = 0
        frameLayer.contents = nil
        overlayStack.isHidden = false
        badge.text = "  Not Mounted  "
        badge.backgroundColor = UIColor(red: 0.16, green: 0.18, blue: 0.22, alpha: 1.0)
        refreshMeta()
    }

    // MARK: - Output Resize

    private func handleLayout(size: CGSize, scale: CGFloat) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        frameLayer.frame = container.bounds
        CATransaction.commit()

        guard let c = core, size.width >= 1, size.height >= 1 else { return }
        let pxW = UInt32(max(1, Int((size.width * scale).rounded())))
        let pxH = UInt32(max(1, Int((size.height * scale).rounded())))
        if pxW == lastOutputWidth && pxH == lastOutputHeight { return }
        lastOutputWidth = pxW
        lastOutputHeight = pxH
        WWNCoreSetOutputSize(c, pxW, pxH, Float(scale))
        if activeWindowId != 0 {
            WWNCoreInjectWindowResize(c, activeWindowId, UInt32(size.width.rounded()), UInt32(size.height.rounded()))
        }
        logEvent("RESIZE px=\(pxW)x\(pxH) scale=\(scale) windowId=\(activeWindowId)")
    }

    // MARK: - Event Pump & Real wl_shm Presentation

    @objc private func pumpTick() {
        guard let c = core else { return }
        _ = WWNCoreProcessEvents(c)

        let clients = WWNCoreGetClientCount(c)
        if clients != lastClientCount {
            let prev = lastClientCount
            lastClientCount = clients
            logEvent("CLIENTS prev=\(prev) now=\(clients)")
            if clients == 0 && prev > 0 {
                activeWindowId = 0
                frameLayer.contents = nil
                overlayStack.isHidden = false
                badge.text = "  Listening  "
                badge.backgroundColor = UIColor(red: 0.08, green: 0.34, blue: 0.22, alpha: 1.0)
                detailLabel.text = "Client disconnected. Compositor still listening on sandbox socket."
            }
            refreshMeta()
        }

        while let ptr = WWNCorePopPendingBuffer(c) {
            presentBuffer(core: c, data: ptr)
            WWNBufferDataFree(ptr)
        }
        WWNCoreFlushClients(c)
    }

    private func presentBuffer(core c: UnsafeMutableRawPointer, data ptr: UnsafeMutablePointer<WWNCBufferData>) {
        let buf = ptr.pointee
        activeWindowId = buf.windowId
        let w = Int(buf.width)
        let h = Int(buf.height)
        let stride = Int(buf.stride)
        let nowNs = DispatchTime.now().uptimeNanoseconds
        let nowMs = UInt32(truncatingIfNeeded: nowNs / 1_000_000)

        defer {
            WWNCoreNotifyBufferConsumed(c, buf.surfaceId, buf.bufferId, nowMs)
            buffersReleased += 1
        }

        guard let pixels = buf.pixels, w > 0, h > 0, stride >= w * 4, buf.size >= stride * h else {
            return
        }

        let copied: Data
        if buf.topOriginRowReverse != 0 {
            var flipped = Data(count: stride * h)
            flipped.withUnsafeMutableBytes { dst in
                guard let dstBase = dst.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
                for row in 0..<h {
                    let srcRow = pixels.advanced(by: (h - 1 - row) * stride)
                    dstBase.advanced(by: row * stride).update(from: srcRow, count: stride)
                }
            }
            copied = flipped
        } else {
            copied = Data(bytes: pixels, count: stride * h)
        }

        let alphaInfo: CGImageAlphaInfo = (buf.format == 1) ? .noneSkipFirst : .premultipliedFirst
        let bitmapInfo = CGBitmapInfo(rawValue: alphaInfo.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        let colorSpace = CGColorSpaceCreateDeviceRGB()

        guard let provider = CGDataProvider(data: copied as CFData),
              let image = CGImage(
                  width: w,
                  height: h,
                  bitsPerComponent: 8,
                  bitsPerPixel: 32,
                  bytesPerRow: stride,
                  space: colorSpace,
                  bitmapInfo: bitmapInfo,
                  provider: provider,
                  decode: nil,
                  shouldInterpolate: false,
                  intent: .defaultIntent
              ) else {
            return
        }

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        frameLayer.contents = image
        CATransaction.commit()

        overlayStack.isHidden = true
        framesPresented += 1
        WWNCoreNotifyDisplayed(c, buf.surfaceId, buf.contentSeq, nowNs, 0)

        let b = copied[0]
        let g = copied[1]
        let r = copied[2]
        logEvent("FRAME #\(framesPresented) win=\(buf.windowId) surf=\(buf.surfaceId) buf=\(buf.bufferId) seq=\(buf.contentSeq) size=\(w)x\(h) rgb=(\(r),\(g),\(b)) released=\(buffersReleased)")
        refreshMeta()
    }

    // MARK: - Native UIKit Multi-Touch -> Wayland Seat

    private func touchCoords(for touch: UITouch) -> (Double, Double) {
        let pt = touch.location(in: container)
        let x = max(0.0, Double(pt.x))
        let y = max(0.0, Double(pt.y))
        return (x, y)
    }

    private func nowMs() -> UInt32 {
        UInt32(truncatingIfNeeded: DispatchTime.now().uptimeNanoseconds / 1_000_000)
    }

    private func handleTouchesBegan(_ touches: Set<UITouch>) {
        guard let c = core else { return }
        let ts = nowMs()
        for t in touches {
            let key = ObjectIdentifier(t)
            let id = nextTouchId
            nextTouchId &+= 1
            activeTouchIds[key] = id
            let (x, y) = touchCoords(for: t)
            WWNCoreInjectTouchDownForWindow(c, activeWindowId, id, x, y, ts)
            touchEventsSent += 1
            logEvent("TOUCH_DOWN id=\(id) x=\(Int(x)) y=\(Int(y)) win=\(activeWindowId)")
        }
        WWNCoreInjectTouchFrame(c)
        WWNCoreFlushClients(c)
    }

    private func handleTouchesMoved(_ touches: Set<UITouch>) {
        guard let c = core else { return }
        let ts = nowMs()
        for t in touches {
            guard let id = activeTouchIds[ObjectIdentifier(t)] else { continue }
            let (x, y) = touchCoords(for: t)
            WWNCoreInjectTouchMotionForWindow(c, activeWindowId, id, x, y, ts)
            touchEventsSent += 1
        }
        WWNCoreInjectTouchFrame(c)
        WWNCoreFlushClients(c)
    }

    private func handleTouchesEnded(_ touches: Set<UITouch>) {
        guard let c = core else { return }
        let ts = nowMs()
        for t in touches {
            let key = ObjectIdentifier(t)
            guard let id = activeTouchIds.removeValue(forKey: key) else { continue }
            WWNCoreInjectTouchUpForWindow(c, activeWindowId, id, ts)
            touchEventsSent += 1
            logEvent("TOUCH_UP id=\(id) win=\(activeWindowId)")
        }
        WWNCoreInjectTouchFrame(c)
        WWNCoreFlushClients(c)
    }

    private func handleTouchesCancelled() {
        guard let c = core else { return }
        activeTouchIds.removeAll()
        WWNCoreInjectTouchCancel(c)
        WWNCoreInjectTouchFrame(c)
        WWNCoreFlushClients(c)
        logEvent("TOUCH_CANCEL")
    }

    private func refreshMeta() {
        let sock = activeSocketPath ?? (currentEndpointHint.isEmpty ? "no socket" : currentEndpointHint)
        metaLabel.text = "session=\(activeMachineId.isEmpty ? "default" : activeMachineId) · clients=\(lastClientCount) · frames=\(framesPresented) · released=\(buffersReleased) · touch=\(currentTouchMode)\n\(sock)"
    }

    private func logEvent(_ line: String) {
        fputs("WWN_IOS_PRESENT: \(line)\n", stderr)
    }
}
