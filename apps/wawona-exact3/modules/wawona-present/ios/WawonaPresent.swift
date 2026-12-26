// iOS/iPadOS compositor viewport for `local/wawona-present`.
// Links directly to the static `libwawona.a` Rust Wayland compositor core,
// creates a unique owned private Wayland Unix socket directory (serialized
// around XDG_RUNTIME_DIR), validates and presents genuine CPU `wl_shm` client
// buffers via CoreGraphics/CALayer, maps multi-touch events inside the
// aspect-fit destination rectangle with per-contact window ownership, and
// cleans up only resources owned by this session on Stop, disconnect,
// backgrounding, or unmount.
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

private struct ActiveTouch {
    let id: Int32
    let windowId: UInt64
}

private enum WawonaRuntimeEnv {
    static let startLock = NSLock()
    static let maxDim: Int = 8192
    static let maxBytes: Int = 128 * 1024 * 1024
    static let maxBuffersPerTick: Int = 4
    static let traceEnabled: Bool = (getenv("WWN_IOS_TRACE") != nil)

    /// Creates a unique, private (0700) directory that fits inside the 103-byte AF_UNIX sun_path limit.
    static func makeOwnedRuntimeDirectory(socketName: String) -> URL? {
        let preferredBase = FileManager.default.temporaryDirectory
        let preferredTemplate = preferredBase.appendingPathComponent("wwn-XXXXXX").path
        let candidateTemplate: String
        if preferredTemplate.utf8.count + 1 + socketName.utf8.count <= 100 {
            candidateTemplate = preferredTemplate
        } else {
            candidateTemplate = "/tmp/wwnXXXXXX"
        }
        var bytes = Array(candidateTemplate.utf8CString)
        let created = bytes.withUnsafeMutableBufferPointer { buf -> String? in
            guard let ptr = buf.baseAddress, mkdtemp(ptr) != nil else { return nil }
            return String(cString: ptr)
        }
        guard let dir = created else { return nil }
        let url = URL(fileURLWithPath: dir, isDirectory: true)
        try? FileManager.default.setAttributes([.posixPermissions: NSNumber(value: 0o700)], ofItemAtPath: url.path)
        return url
    }

    static func withEnvVar(_ name: String, value: String?, _ body: () -> Void) {
        let prev = getenv(name).map { String(cString: $0) }
        if let value {
            setenv(name, value, 1)
        } else {
            unsetenv(name)
        }
        defer {
            if let prev {
                setenv(name, prev, 1)
            } else {
                unsetenv(name)
            }
        }
        body()
    }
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
    private var sessionGeneration: UInt64 = 0
    private var displayLink: CADisplayLink?
    private var bgObserver: NSObjectProtocol?
    private var activeMachineId: String = ""
    private var ownedRuntimeDir: URL?
    private var activeSocketPath: String?
    private var activeWindowId: UInt64 = 0
    private var activeSurfaceId: UInt32 = 0
    private var lastBufferPixelSize: CGSize = .zero
    private var lastBufferScale: UInt32 = 1
    private var activeTouches: [ObjectIdentifier: ActiveTouch] = [:]
    private var nextTouchId: Int32 = 0
    private var maxConcurrentContacts: Int = 0
    private var lastOutputWidth: UInt32 = 0
    private var lastOutputHeight: UInt32 = 0
    private var framesPresented: UInt64 = 0
    private var buffersReleased: UInt64 = 0
    private var buffersDroppedInvalid: UInt64 = 0
    private var touchEventsSent: UInt64 = 0
    private var touchesRejectedOutside: UInt64 = 0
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
            self?.cancelAllActiveTouches(reason: "uikit-cancel")
        }
        container.onWillMoveToSuperview = { [weak self] newSuperview in
            if newSuperview == nil {
                self?.stopCompositor(reason: "unmount")
            }
        }
        bgObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.cancelAllActiveTouches(reason: "background")
            }
        }
    }

    deinit {
        MainActor.assumeIsolated {
            if let obs = bgObserver {
                NotificationCenter.default.removeObserver(obs)
                bgObserver = nil
            }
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

    private func resetSessionState() {
        activeWindowId = 0
        activeSurfaceId = 0
        lastBufferPixelSize = .zero
        lastBufferScale = 1
        activeTouches.removeAll()
        nextTouchId = 0
        maxConcurrentContacts = 0
        lastOutputWidth = 0
        lastOutputHeight = 0
        framesPresented = 0
        buffersReleased = 0
        buffersDroppedInvalid = 0
        touchEventsSent = 0
        touchesRejectedOutside = 0
        lastClientCount = 0
    }

    private func startCompositor(sessionKey: String) {
        sessionGeneration &+= 1
        resetSessionState()
        let socketName = "wayland-0"
        guard let runtimeDir = WawonaRuntimeEnv.makeOwnedRuntimeDirectory(socketName: socketName) else {
            badge.text = "  Error  "
            detailLabel.text = "Failed to allocate private XDG_RUNTIME_DIR."
            return
        }
        ownedRuntimeDir = runtimeDir

        var xkbRoot: String?
        if let res = Bundle.main.resourceURL {
            for rel in ["xkb", "share/X11/xkb"] {
                let candidate = res.appendingPathComponent(rel, isDirectory: true)
                if FileManager.default.fileExists(atPath: candidate.path) {
                    xkbRoot = candidate.path
                    break
                }
            }
        }

        var created: UnsafeMutableRawPointer?
        var started = false
        WawonaRuntimeEnv.startLock.lock()
        WawonaRuntimeEnv.withEnvVar("XDG_RUNTIME_DIR", value: runtimeDir.path) {
            WawonaRuntimeEnv.withEnvVar("WAWONA_XKB_DATAROOT", value: xkbRoot) {
                guard let c = WWNCoreNew() else { return }
                let ok = socketName.withCString { WWNCoreStart(c, $0) }
                if ok || WWNCoreIsRunning(c) {
                    created = c
                    started = true
                } else {
                    WWNCoreFree(c)
                }
            }
        }
        WawonaRuntimeEnv.startLock.unlock()

        guard started, let corePtr = created else {
            cleanupOwnedRuntimeDir()
            badge.text = "  Error  "
            detailLabel.text = "WWNCoreStart failed for socket \(socketName)."
            logEvent("START_FAILED session=\(sessionKey)")
            return
        }

        core = corePtr
        if let cPath = WWNCoreGetSocketPath(corePtr) {
            activeSocketPath = String(cString: cPath)
            WWNStringFree(cPath)
        } else {
            activeSocketPath = runtimeDir.appendingPathComponent(socketName).path
        }

        if let path = activeSocketPath {
            let marker = FileManager.default.temporaryDirectory.appendingPathComponent("wawona-active-socket.txt")
            try? path.write(to: marker, atomically: true, encoding: .utf8)
        }

        let scale = container.window?.screen.scale ?? UIScreen.main.scale
        handleLayout(size: container.bounds.size, scale: max(scale, 1.0))

        badge.text = "  Listening  "
        badge.backgroundColor = UIColor(red: 0.08, green: 0.34, blue: 0.22, alpha: 1.0)
        detailLabel.text = "Wayland compositor running. Connect a wl_shm client to the private session socket."
        overlayStack.isHidden = false

        let link = CADisplayLink(target: self, selector: #selector(pumpTick))
        link.add(to: .main, forMode: .common)
        displayLink = link

        logEvent("START session=\(sessionKey) socket=\(activeSocketPath ?? "unknown")")
        refreshMeta()
    }

    private func cleanupOwnedRuntimeDir() {
        guard let dir = ownedRuntimeDir else { return }
        // Only remove socket/lock files strictly inside the directory this instance created.
        if let path = activeSocketPath, path.hasPrefix(dir.path + "/") {
            let marker = FileManager.default.temporaryDirectory.appendingPathComponent("wawona-active-socket.txt")
            if let recorded = try? String(contentsOf: marker, encoding: .utf8)
                .trimmingCharacters(in: .whitespacesAndNewlines),
               recorded == path {
                try? FileManager.default.removeItem(at: marker)
            }
            try? FileManager.default.removeItem(atPath: path)
            try? FileManager.default.removeItem(atPath: path + ".lock")
        }
        try? FileManager.default.removeItem(at: dir)
        ownedRuntimeDir = nil
        activeSocketPath = nil
    }

    private func stopCompositor(reason: String) {
        sessionGeneration &+= 1
        displayLink?.invalidate()
        displayLink = nil
        if let c = core {
            cancelAllActiveTouches(reason: reason)
            let disconnected = WWNCoreDisconnectAllClients(c)
            let stopped = WWNCoreStop(c)
            WWNCoreFree(c)
            core = nil
            logEvent("STOP reason=\(reason) disconnected=\(disconnected) stopped=\(stopped) frames=\(framesPresented) released=\(buffersReleased) invalid=\(buffersDroppedInvalid) touches=\(touchEventsSent) rejected_outside=\(touchesRejectedOutside) max_contacts=\(maxConcurrentContacts)")
        }
        cleanupOwnedRuntimeDir()
        resetSessionState()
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
        let pxW = UInt32(max(1, min(WawonaRuntimeEnv.maxDim, Int((size.width * scale).rounded()))))
        let pxH = UInt32(max(1, min(WawonaRuntimeEnv.maxDim, Int((size.height * scale).rounded()))))
        if pxW == lastOutputWidth && pxH == lastOutputHeight { return }
        lastOutputWidth = pxW
        lastOutputHeight = pxH
        WWNCoreSetOutputSize(c, pxW, pxH, Float(scale))
        if activeWindowId != 0 {
            WWNCoreInjectWindowResize(c, activeWindowId, UInt32(size.width.rounded()), UInt32(size.height.rounded()))
        }
        logEvent("RESIZE px=\(pxW)x\(pxH) scale=\(scale) windowId=\(activeWindowId)")
    }

    // MARK: - Event Pump & Bounded wl_shm Presentation

    @objc private func pumpTick() {
        guard let c = core else { return }
        _ = WWNCoreProcessEvents(c)

        let clients = WWNCoreGetClientCount(c)
        if clients != lastClientCount {
            let prev = lastClientCount
            lastClientCount = clients
            logEvent("CLIENTS prev=\(prev) now=\(clients)")
            if clients == 0 && prev > 0 {
                cancelAllActiveTouches(reason: "disconnect")
                activeWindowId = 0
                lastBufferPixelSize = .zero
                frameLayer.contents = nil
                overlayStack.isHidden = false
                badge.text = "  Listening  "
                badge.backgroundColor = UIColor(red: 0.08, green: 0.34, blue: 0.22, alpha: 1.0)
                detailLabel.text = "Client disconnected. Compositor still listening on private session socket."
            }
            refreshMeta()
        }

        // Bounded drain: process at most maxBuffersPerTick queued buffers per frame.
        // Keep activeSurfaceId pinned so a queued buffer from a different surface
        // never silently replaces the active target's pixels or touch geometry.
        var drained: [UnsafeMutablePointer<WWNCBufferData>] = []
        while drained.count < WawonaRuntimeEnv.maxBuffersPerTick, let ptr = WWNCorePopPendingBuffer(c) {
            drained.append(ptr)
        }
        if !drained.isEmpty {
            let nowMs = self.nowMs()
            let targetSurface = activeSurfaceId != 0 ? activeSurfaceId : drained.last!.pointee.surfaceId
            var latestForTargetIdx: Int?
            for (idx, ptr) in drained.enumerated() where ptr.pointee.surfaceId == targetSurface {
                latestForTargetIdx = idx
            }
            for (idx, ptr) in drained.enumerated() {
                if idx == latestForTargetIdx {
                    presentBuffer(core: c, data: ptr)
                } else {
                    let buf = ptr.pointee
                    WWNCoreNotifyBufferConsumed(c, buf.surfaceId, buf.bufferId, nowMs)
                    buffersReleased += 1
                }
                WWNBufferDataFree(ptr)
            }
        }
        WWNCoreFlushClients(c)
    }

    private func presentBuffer(core c: UnsafeMutableRawPointer, data ptr: UnsafeMutablePointer<WWNCBufferData>) {
        let buf = ptr.pointee
        let w = Int(buf.width)
        let h = Int(buf.height)
        let stride = Int(buf.stride)
        let nowNs = DispatchTime.now().uptimeNanoseconds
        let nowMs = UInt32(truncatingIfNeeded: nowNs / 1_000_000)

        defer {
            WWNCoreNotifyBufferConsumed(c, buf.surfaceId, buf.bufferId, nowMs)
            buffersReleased += 1
        }

        // Strict validation: dimensions, stride, format, and overflow-safe byte size.
        guard let pixels = buf.pixels,
              w > 0, w <= WawonaRuntimeEnv.maxDim,
              h > 0, h <= WawonaRuntimeEnv.maxDim,
              (buf.format == 0 || buf.format == 1),
              stride >= w * 4, stride <= WawonaRuntimeEnv.maxDim * 4 else {
            buffersDroppedInvalid += 1
            return
        }
        let (byteCount, overflow) = stride.multipliedReportingOverflow(by: h)
        guard !overflow, byteCount > 0, byteCount <= WawonaRuntimeEnv.maxBytes, buf.size >= byteCount else {
            buffersDroppedInvalid += 1
            return
        }

        let copied: Data
        if buf.topOriginRowReverse != 0 {
            var flipped = Data(count: byteCount)
            flipped.withUnsafeMutableBytes { dst in
                guard let dstBase = dst.baseAddress?.assumingMemoryBound(to: UInt8.self) else { return }
                for row in 0..<h {
                    let srcRow = pixels.advanced(by: (h - 1 - row) * stride)
                    dstBase.advanced(by: row * stride).update(from: srcRow, count: stride)
                }
            }
            copied = flipped
        } else {
            copied = Data(bytes: pixels, count: byteCount)
        }

        let alphaInfo: CGImageAlphaInfo = (buf.format == 1) ? .noneSkipFirst : .premultipliedFirst
        let bitmapInfo = CGBitmapInfo(rawValue: alphaInfo.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        guard let provider = CGDataProvider(data: copied as CFData),
              let image = CGImage(
                  width: w,
                  height: h,
                  bitsPerComponent: 8,
                  bitsPerPixel: 32,
                  bytesPerRow: stride,
                  space: CGColorSpaceCreateDeviceRGB(),
                  bitmapInfo: bitmapInfo,
                  provider: provider,
                  decode: nil,
                  shouldInterpolate: false,
                  intent: .defaultIntent
              ) else {
            buffersDroppedInvalid += 1
            return
        }

        activeWindowId = buf.windowId
        activeSurfaceId = buf.surfaceId
        lastBufferPixelSize = CGSize(width: w, height: h)
        lastBufferScale = max(1, buf.bufferScale)

        let surfaceId = buf.surfaceId
        let contentSeq = buf.contentSeq
        let expectedGen = sessionGeneration
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        // Report layer commit completion (not hardware scanout; refresh_ns = 0).
        // Reject stale callbacks from prior sessions even if core pointers are reused.
        CATransaction.setCompletionBlock { [weak self] in
            MainActor.assumeIsolated {
                guard let self,
                      self.sessionGeneration == expectedGen,
                      self.activeSurfaceId == surfaceId,
                      let liveCore = self.core else { return }
                let commitNs = DispatchTime.now().uptimeNanoseconds
                WWNCoreNotifyDisplayed(liveCore, surfaceId, contentSeq, commitNs, 0)
            }
        }
        frameLayer.contents = image
        CATransaction.commit()

        overlayStack.isHidden = true
        framesPresented += 1

        if framesPresented <= 5 || WawonaRuntimeEnv.traceEnabled {
            let b = copied[0], g = copied[1], r = copied[2]
            logEvent("FRAME #\(framesPresented) win=\(buf.windowId) surf=\(buf.surfaceId) buf=\(buf.bufferId) seq=\(buf.contentSeq) size=\(w)x\(h) scale=\(lastBufferScale) rgb=(\(r),\(g),\(b)) released=\(buffersReleased)")
        }
        refreshMeta()
    }

    // MARK: - Aspect-Fit Touch Coordinate Mapping & Per-Contact Ownership

    private func aspectFitRect(contentSize: CGSize, in bounds: CGRect) -> CGRect? {
        guard contentSize.width > 0, contentSize.height > 0,
              bounds.width > 0, bounds.height > 0 else { return nil }
        let ratio = min(bounds.width / contentSize.width, bounds.height / contentSize.height)
        let w = contentSize.width * ratio
        let h = contentSize.height * ratio
        return CGRect(
            x: bounds.minX + (bounds.width - w) * 0.5,
            y: bounds.minY + (bounds.height - h) * 0.5,
            width: w,
            height: h
        )
    }

    /// Maps a UIKit point strictly within the aspect-fit destination rect to logical window coordinates.
    /// Returns nil for touches in the letterbox or outside the active client surface.
    private func mapPointToSurface(_ pt: CGPoint) -> (Double, Double)? {
        guard let dest = aspectFitRect(contentSize: lastBufferPixelSize, in: container.bounds),
              dest.contains(pt) else { return nil }
        let nx = (pt.x - dest.minX) / dest.width
        let ny = (pt.y - dest.minY) / dest.height
        let logicalW = Double(lastBufferPixelSize.width) / Double(max(1, lastBufferScale))
        let logicalH = Double(lastBufferPixelSize.height) / Double(max(1, lastBufferScale))
        return (nx * logicalW, ny * logicalH)
    }

    private func nowMs() -> UInt32 {
        UInt32(truncatingIfNeeded: DispatchTime.now().uptimeNanoseconds / 1_000_000)
    }

    private func handleTouchesBegan(_ touches: Set<UITouch>) {
        guard let c = core, activeWindowId != 0 else { return }
        let ts = nowMs()
        var emitted = false
        for t in touches {
            guard let (x, y) = mapPointToSurface(t.location(in: container)) else {
                touchesRejectedOutside += 1
                continue
            }
            let key = ObjectIdentifier(t)
            let id = nextTouchId
            nextTouchId &+= 1
            activeTouches[key] = ActiveTouch(id: id, windowId: activeWindowId)
            if activeTouches.count > maxConcurrentContacts {
                maxConcurrentContacts = activeTouches.count
            }
            WWNCoreInjectTouchDownForWindow(c, activeWindowId, id, x, y, ts)
            touchEventsSent += 1
            emitted = true
            logEvent("TOUCH_DOWN id=\(id) x=\(Int(x)) y=\(Int(y)) win=\(activeWindowId) active=\(activeTouches.count)")
        }
        if emitted {
            WWNCoreInjectTouchFrame(c)
            WWNCoreFlushClients(c)
        }
    }

    private func handleTouchesMoved(_ touches: Set<UITouch>) {
        guard let c = core else { return }
        let ts = nowMs()
        var emitted = false
        for t in touches {
            guard let contact = activeTouches[ObjectIdentifier(t)],
                  let (x, y) = mapPointToSurface(t.location(in: container)) else { continue }
            WWNCoreInjectTouchMotionForWindow(c, contact.windowId, contact.id, x, y, ts)
            touchEventsSent += 1
            emitted = true
        }
        if emitted {
            WWNCoreInjectTouchFrame(c)
            WWNCoreFlushClients(c)
        }
    }

    private func handleTouchesEnded(_ touches: Set<UITouch>) {
        guard let c = core else { return }
        let ts = nowMs()
        var emitted = false
        for t in touches {
            guard let contact = activeTouches.removeValue(forKey: ObjectIdentifier(t)) else { continue }
            WWNCoreInjectTouchUpForWindow(c, contact.windowId, contact.id, ts)
            touchEventsSent += 1
            emitted = true
            logEvent("TOUCH_UP id=\(contact.id) win=\(contact.windowId)")
        }
        if emitted {
            WWNCoreInjectTouchFrame(c)
            WWNCoreFlushClients(c)
        }
    }

    private func cancelAllActiveTouches(reason: String) {
        guard let c = core, !activeTouches.isEmpty else {
            activeTouches.removeAll()
            return
        }
        let count = activeTouches.count
        activeTouches.removeAll()
        WWNCoreInjectTouchCancel(c)
        WWNCoreInjectTouchFrame(c)
        WWNCoreFlushClients(c)
        logEvent("TOUCH_CANCEL reason=\(reason) count=\(count)")
    }

    private func refreshMeta() {
        let sock = activeSocketPath ?? (currentEndpointHint.isEmpty ? "no socket" : currentEndpointHint)
        metaLabel.text = "session=\(activeMachineId.isEmpty ? "default" : activeMachineId) · clients=\(lastClientCount) · frames=\(framesPresented) · released=\(buffersReleased) · touch=\(currentTouchMode)\n\(sock)"
    }

    private func logEvent(_ line: String) {
        fputs("WWN_IOS_PRESENT: \(line)\n", stderr)
    }
}
