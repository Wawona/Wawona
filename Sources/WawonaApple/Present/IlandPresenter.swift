#if canImport(Metal) && !os(watchOS)
import Foundation
import IOSurface
import Metal
import QuartzCore

private var activeIlandPresenter: IlandPresenterObjC?

@_silgen_name("WWNCorePopPendingBuffer")
private func WWNCorePopPendingBuffer(_ core: UnsafeMutableRawPointer?) -> UnsafeMutableRawPointer?

@_silgen_name("WWNBufferDataFree")
private func WWNBufferDataFree(_ data: UnsafeMutableRawPointer?)

@_silgen_name("WWNCoreNotifyFramePresented")
private func WWNCoreNotifyFramePresented(
    _ core: UnsafeMutableRawPointer?,
    _ surfaceId: UInt32,
    _ bufferId: UInt64,
    _ timestamp: UInt32
)

@_silgen_name("WWNCoreGetTimestampMs")
private func WWNCoreGetTimestampMs(_ core: UnsafeMutableRawPointer?) -> UInt32

@_silgen_name("WWNCoreFlushClients")
private func WWNCoreFlushClientsDrain(_ core: UnsafeMutableRawPointer?)

@_silgen_name("WWNBridgePopPendingBuffer")
private func WWNBridgePopPendingBuffer() -> UnsafeMutableRawPointer?

/// Field offsets for Rust `#[repr(C)] CBufferData` (64-bit).
private enum CBufferDataLayout {
    static let windowId = 0
    static let surfaceId = 8
    static let bufferId = 16
    static let width = 24
    static let height = 28
    static let stride = 32
    static let pixels = 40
    static let iosurfaceId = 64
    static let cpuYFlip = 68
}

/// Drain Wayland SHM / IOSurface pending buffers into the host Metal layer.
/// Android does this in `android_jni.c`. Apple lost the ObjC `WWNView` loop.
private enum CompositorShmPresent {
    /// Held after `nextDrawable` fail. Retry next vsync; do not ack yet.
    /// Ack-without-blit left weston-simple-shm / waypipe on a frozen last frame
    /// while the client kept running (drawable pool exhausted by the old
    /// drain-all loop).
    private static var heldRaw: UnsafeMutableRawPointer?

    static func discardHeld() {
        if let held = heldRaw {
            heldRaw = nil
            WWNBufferDataFree(held)
        }
    }

    static func drainBridgePending(core: UnsafeMutableRawPointer?) {
        #if os(macOS)
        guard RootlessPresentRouter.shared.isEnabled, let core else { return }
        guard let raw = WWNBridgePopPendingBuffer() else { return }
        defer { WWNBufferDataFree(raw) }
        _ = presentRawBuffer(raw, core: core, engine: nil)
        #endif
    }

    static func drain(core: UnsafeMutableRawPointer?, engine: IlandPresentEngine) {
        guard let core else { return }
        #if os(macOS)
        if RootlessPresentRouter.shared.isEnabled {
            drainBridgePending(core: core)
        }
        #endif
        // Late-mounted session surface starts at drawableSize 0. Popping now
        // would free SHM without a successful present and stall waypipe clients.
        let drawable = engine.layer.drawableSize
        let rootless = RootlessPresentRouter.shared.isEnabled
        guard rootless || (drawable.width >= 1 && drawable.height >= 1) else {
            // One-shot: proves blank session when Metal never got a real layout.
            struct Once { static var logged = false }
            if !Once.logged {
                Once.logged = true
                NSLog(
                    "WWNShmPresent: skip drain drawable=%.0fx%.0f (await layout)",
                    drawable.width,
                    drawable.height
                )
            }
            return
        }

        // One successful present per pump tick (≈ vsync). Extra pending buffers
        // stay in Rust until the next tick so CAMetalLayer drawables are not
        // exhausted inside a single drain.
        let raw: UnsafeMutableRawPointer
        if let held = heldRaw {
            heldRaw = nil
            raw = held
        } else if let popped = WWNCorePopPendingBuffer(core) {
            raw = popped
        } else {
            return
        }

        if presentRawBuffer(raw, core: core, engine: engine) {
            WWNBufferDataFree(raw)
            WWNCoreFlushClientsDrain(core)
        } else {
            // Keep the buffer for the next tick. Do not frame_done: the client
            // must wait until Metal actually blits (avoids frozen last frame).
            heldRaw = raw
            struct Once { static var logged = false }
            if !Once.logged {
                Once.logged = true
                let sid = UnsafeRawPointer(raw).load(
                    fromByteOffset: CBufferDataLayout.surfaceId, as: UInt32.self)
                NSLog(
                    "WWNShmPresent: present failed; holding buffer surf=%u for retry",
                    sid
                )
            }
        }
    }

    @discardableResult
    private static func presentRawBuffer(
        _ raw: UnsafeMutableRawPointer,
        core: UnsafeMutableRawPointer,
        engine: IlandPresentEngine?
    ) -> Bool {
        let base = UnsafeRawPointer(raw)
        let windowId = base.load(fromByteOffset: CBufferDataLayout.windowId, as: UInt64.self)
        let surfaceId = base.load(fromByteOffset: CBufferDataLayout.surfaceId, as: UInt32.self)
        let bufferId = base.load(fromByteOffset: CBufferDataLayout.bufferId, as: UInt64.self)
        let width = Int(base.load(fromByteOffset: CBufferDataLayout.width, as: UInt32.self))
        let height = Int(base.load(fromByteOffset: CBufferDataLayout.height, as: UInt32.self))
        let stride = Int(base.load(fromByteOffset: CBufferDataLayout.stride, as: UInt32.self))
        let iosurfaceId = base.load(fromByteOffset: CBufferDataLayout.iosurfaceId, as: UInt32.self)
        let yFlip = base.load(fromByteOffset: CBufferDataLayout.cpuYFlip, as: UInt8.self) != 0
        let pixels = base.load(
            fromByteOffset: CBufferDataLayout.pixels, as: UnsafeMutablePointer<UInt8>?.self)

        #if os(macOS)
        let useRootless = RootlessPresentRouter.shared.isEnabled && windowId != 0
        if useRootless {
            let ok: Bool
            if iosurfaceId != 0, let surface = IOSurfaceLookup(IOSurfaceID(iosurfaceId)) {
                ok = RootlessPresentRouter.shared.presentIOSurface(
                    windowId: windowId,
                    surface: surface,
                    frameSeq: bufferId
                )
            } else if let pixels, width > 0, height > 0, stride > 0 {
                ok = RootlessPresentRouter.shared.presentShm(
                    windowId: windowId,
                    pixels: pixels,
                    width: width,
                    height: height,
                    stride: stride,
                    frameSeq: bufferId,
                    bottomUp: yFlip
                )
            } else {
                ok = false
            }
            if ok {
                WWNCoreNotifyFramePresented(
                    core, surfaceId, bufferId, WWNCoreGetTimestampMs(core))
            }
            return ok
        }
        #endif

        guard let engine else { return false }
        var ok = false
        if iosurfaceId != 0, let surface = IOSurfaceLookup(IOSurfaceID(iosurfaceId)) {
            ok = engine.presentCompositorIOSurface(
                surface,
                bottomUpRows: yFlip,
                normalizedContentRect: CGRect(x: 0, y: 0, width: 1, height: 1)
            )
        } else if let pixels, width > 0, height > 0, stride > 0 {
            ok = engine.presentBGRAPixels(
                width: width,
                height: height,
                stride: stride,
                pixels: pixels,
                bottomUp: yFlip
            )
        }
        if ok {
            WWNCoreNotifyFramePresented(core, surfaceId, bufferId, WWNCoreGetTimestampMs(core))
        }
        return ok
    }
}

extension IlandPresenterObjC {
    /// Used by the compositor event pump to drain SHM frames.
    @objc public static func activePresenterForDrain() -> IlandPresenterObjC? {
        activeIlandPresenter
    }
}

private func ilandPresentTrampoline(
    crtcID: UInt32,
    framebufferID: UInt32,
    surface: IOSurface?,
    flags: UInt32,
    user: UnsafeMutableRawPointer?
) {
    _ = flags
    _ = user
    autoreleasepool {
        guard let presenter = activeIlandPresenter, let surface else {
            IlandDrmBindings.completePageFlip(crtcID, framebufferID)
            return
        }
        presenter.engine?.presentIOSurface(surface, crtcID: crtcID, framebufferID: framebufferID)
    }
}

@objc(WWNIlandPresenter)
public final class IlandPresenterObjC: NSObject {
    fileprivate var engine: IlandPresentEngine?
    private var clientThread: pthread_t?
    private var clientThreadStarted = false
    private var clientWidth = 1280
    private var clientHeight = 720
    private var clientId: String?

    @objc(initWithLayer:device:)
    public init?(layer: CAMetalLayer, device: MTLDevice?) {
        guard let engine = IlandPresentEngine(layer: layer, device: device) else { return nil }
        super.init()
        self.engine = engine
        activeIlandPresenter = self
        IlandDrmBindings.setPresentCallback(ilandPresentTrampoline, nil)
    }

    @objc
    public func invalidate() {
        CompositorShmPresent.discardHeld()
        IlandDrmBindings.setPresentCallback(nil, nil)
        if activeIlandPresenter === self {
            activeIlandPresenter = nil
        }
        engine?.invalidate()
    }

    @objc
    public func hostGeometryDidChange() {
        engine?.hostGeometryDidChange()
    }

    /// True when the layer can accept a guest frame. Does not present a clear.
    @objc(presentClearProofWithReason:)
    public func presentClearProof(reason: String) -> Bool {
        engine?.presentClearProof(reason: reason) ?? false
    }

    /// Hide the last guest frame (client gone). Avoids a frozen SHM plate.
    @objc(clearGuestPresentWithReason:)
    public func clearGuestPresent(reason: String) {
        CompositorShmPresent.discardHeld()
        engine?.clearGuestPresent(reason: reason)
    }

    @objc
    public func syncPreferredModeFromLayer() {
        engine?.syncPreferredModeFromLayer()
    }

    @objc(presentCompositorIOSurface:bottomUpRows:contentRect:)
    public func presentCompositorIOSurface(
        _ surface: IOSurface,
        bottomUpRows: Bool,
        contentRect: CGRect
    ) -> Bool {
        engine?.presentCompositorIOSurface(
            surface,
            bottomUpRows: bottomUpRows,
            normalizedContentRect: contentRect
        ) ?? false
    }

    /// Mode A StaticCpu: guest SHM pixels from `relay_copy_frame` / shm importer.
    @objc(presentBGRAPixels:width:height:stride:bottomUp:)
    public func presentBGRAPixels(
        _ pixels: UnsafeMutablePointer<UInt8>,
        width: Int32,
        height: Int32,
        stride: Int32,
        bottomUp: Bool
    ) -> Bool {
        engine?.presentBGRAPixels(
            width: Int(width),
            height: Int(height),
            stride: Int(stride),
            pixels: pixels,
            bottomUp: bottomUp
        ) ?? false
    }

    /// Cached PNG of the last successful guest present (Machines thumbnails).
    @objc public func lastThumbnailPNGData() -> Data? {
        engine?.lastThumbnailPNG
    }

    @objc(drainPendingBuffersFromCore:)
    public func drainPendingBuffers(fromCore core: UnsafeMutableRawPointer?) {
        guard let engine else { return }
        CompositorShmPresent.drain(core: core, engine: engine)
    }

    @objc(launchNestedIlandGpuClient:width:height:)
    public func launchNestedIlandGpuClient(_ clientId: String, width: Int32, height: Int32) -> Bool {
        guard let client = IlandNestedGpuClients.client(for: clientId) else { return false }
        guard IlandNestedGpuClients.entry(for: clientId) != nil else { return false }
        if clientThreadStarted {
            return self.clientId == clientId
        }
        guard IlandNestedGpuClients.prepareVirtualDrmFd() else { return false }
        self.clientId = clientId
        engine?.presentLogModule = client.logModule
        clientWidth = width > 0 ? Int(width) : 1280
        clientHeight = height > 0 ? Int(height) : 720
        var thread: pthread_t?
        let rc = pthread_create(&thread, nil, { raw in
            let presenter = Unmanaged<IlandPresenterObjC>.fromOpaque(raw).takeUnretainedValue()
            if let id = presenter.clientId {
                IlandNestedGpuClients.runClient(id: id, logModule: presenter.engine?.presentLogModule ?? "ILAND")
            }
            return nil
        }, Unmanaged.passUnretained(self).toOpaque())
        if rc != 0 {
            return false
        }
        clientThread = thread
        clientThreadStarted = true
        return true
    }

    @objc
    public func runningClientId() -> String? {
        clientThreadStarted ? clientId : nil
    }

    @objc(launchNestedKmscubeWithWidth:height:)
    public func launchNestedKmscube(width: Int32, height: Int32) -> Bool {
        launchNestedIlandGpuClient("kmscube", width: width, height: height)
    }
}
#endif
