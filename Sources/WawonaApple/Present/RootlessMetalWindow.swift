#if os(macOS)
import AppKit
import Metal
import MetalKit
import QuartzCore
import IOSurface

/// Virland-speed rootless present: one NSWindow + CAMetalLayer per toplevel.
/// Present work runs on a per-window serial queue so the main thread stays idle.
@objc(WWNRootlessMetalWindow)
public final class WWNRootlessMetalWindow: NSWindow {
    public let surfaceId: UInt64
    private let metalLayer = CAMetalLayer()
    private let presentQueue: DispatchQueue
    private let device: MTLDevice
    private let commandQueue: MTLCommandQueue
    private var lastFrameSeq: UInt64 = 0
    private var lastConfigureSize = NSSize.zero

    /// Host compositor pointer for `WWNCore*Resize`. Set by the in-process host.
    @objc public static var resizeCore: UnsafeMutableRawPointer?

    public init(surfaceId: UInt64, contentSize: NSSize) {
        self.surfaceId = surfaceId
        guard let device = MTLCreateSystemDefaultDevice(),
              let commandQueue = device.makeCommandQueue()
        else {
            fatalError("Metal unavailable for rootless present")
        }
        self.device = device
        self.commandQueue = commandQueue
        self.presentQueue = DispatchQueue(label: "wawona.rootless.present.\(surfaceId)")

        let rect = NSRect(origin: .zero, size: contentSize)
        super.init(
            contentRect: rect,
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        title = "Wawona surface \(surfaceId)"
        isReleasedWhenClosed = false

        let view = NSView(frame: rect)
        view.wantsLayer = true
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        metalLayer.contentsScale = backingScaleFactor
        view.layer = metalLayer
        contentView = view
        // Live resize must emit xdg configure. This window is not `WWNWindow`.
        delegate = self
    }

    /// Upload ARGB8888 bytes (CPU) into the layer. Off-main present.
    @objc public func presentShmBytes(
        _ bytes: Data,
        width: Int,
        height: Int,
        stride: Int,
        frameSeq: UInt64
    ) {
        presentQueue.async { [weak self] in
            guard let self else { return }
            self.lastFrameSeq = frameSeq
            // Scale-1 SHM: one buffer pixel per AppKit point. Do not let
            // CAMetalLayer scale the last texture to a larger view.
            self.metalLayer.contentsScale = 1
            self.metalLayer.drawableSize = CGSize(width: width, height: height)
            let bounds = self.contentView?.bounds.size ?? .zero
            let mismatch = abs(bounds.width - CGFloat(width)) > 1
                || abs(bounds.height - CGFloat(height)) > 1
            self.metalLayer.contentsGravity = mismatch ? .topLeft : .resize
            guard let drawable = self.metalLayer.nextDrawable() else { return }
            let desc = MTLTextureDescriptor.texture2DDescriptor(
                pixelFormat: .bgra8Unorm,
                width: width,
                height: height,
                mipmapped: false
            )
            desc.usage = [.shaderRead, .shaderWrite]
            guard let texture = self.device.makeTexture(descriptor: desc) else { return }

            bytes.withUnsafeBytes { raw in
                guard let base = raw.baseAddress else { return }
                // Convert ARGB/BGRA row-by-row into BGRA for Metal.
                var row = [UInt8](repeating: 0, count: width * 4)
                for y in 0..<height {
                    let src = base.advanced(by: y * stride).assumingMemoryBound(to: UInt8.self)
                    for x in 0..<width {
                        let i = x * 4
                        // Input treated as BGRA little-endian from guest probe.
                        row[i] = src[i]
                        row[i + 1] = src[i + 1]
                        row[i + 2] = src[i + 2]
                        row[i + 3] = src[i + 3]
                    }
                    texture.replace(
                        region: MTLRegionMake2D(0, y, width, 1),
                        mipmapLevel: 0,
                        withBytes: row,
                        bytesPerRow: width * 4
                    )
                }
            }

            guard let cmd = self.commandQueue.makeCommandBuffer(),
                  let blit = cmd.makeBlitCommandEncoder()
            else { return }
            blit.copy(
                from: texture,
                sourceSlice: 0,
                sourceLevel: 0,
                sourceOrigin: MTLOriginMake(0, 0, 0),
                sourceSize: MTLSizeMake(width, height, 1),
                to: drawable.texture,
                destinationSlice: 0,
                destinationLevel: 0,
                destinationOrigin: MTLOriginMake(0, 0, 0)
            )
            blit.endEncoding()
            cmd.present(drawable)
            cmd.commit()
        }
    }

    /// Zero-copy path: wrap an existing IOSurface into the layer contents.
    @objc public func presentIOSurface(_ surface: IOSurfaceRef, frameSeq: UInt64) {
        presentQueue.async { [weak self] in
            guard let self else { return }
            self.lastFrameSeq = frameSeq
            DispatchQueue.main.async {
                self.metalLayer.contents = surface
            }
        }
    }

    @objc public var lastPresentedFrameSeq: UInt64 { lastFrameSeq }

    /// One-shot geometry probe. Same FFI the live-resize delegate uses.
    @objc public func applyHostConfigure(width: UInt32, height: UInt32) {
        guard let core = Self.resizeCore else { return }
        WWNCoreBeginInteractiveResize(core, surfaceId)
        WWNCoreInjectWindowResize(core, surfaceId, width, height)
        WWNCoreEndInteractiveResize(core, surfaceId, width, height)
        setContentSize(NSSize(width: CGFloat(width), height: CGFloat(height)))
        lastConfigureSize = NSSize(width: CGFloat(width), height: CGFloat(height))
    }

    private func sendConfigure(width: CGFloat, height: CGFloat, end: Bool) {
        guard let core = Self.resizeCore else { return }
        let w = UInt32(max(1, width.rounded()))
        let h = UInt32(max(1, height.rounded()))
        let size = NSSize(width: CGFloat(w), height: CGFloat(h))
        if !end, size == lastConfigureSize { return }
        lastConfigureSize = size
        if end {
            WWNCoreEndInteractiveResize(core, surfaceId, w, h)
        } else {
            WWNCoreInjectWindowResize(core, surfaceId, w, h)
        }
        if getenv("WWN_PRESENT_TRACE") != nil {
            fputs("R6 resize win=\(surfaceId) \(w)x\(h) end=\(end ? 1 : 0)\n", stderr)
        }
    }
}

extension WWNRootlessMetalWindow: NSWindowDelegate {
    public func windowWillStartLiveResize(_ notification: Notification) {
        _ = notification
        guard let core = Self.resizeCore else { return }
        WWNCoreBeginInteractiveResize(core, surfaceId)
    }

    public func windowDidResize(_ notification: Notification) {
        _ = notification
        guard inLiveResize, let view = contentView else { return }
        let size = view.bounds.size
        sendConfigure(width: size.width, height: size.height, end: false)
    }

    public func windowDidEndLiveResize(_ notification: Notification) {
        _ = notification
        guard let view = contentView else { return }
        let size = view.bounds.size
        sendConfigure(width: size.width, height: size.height, end: true)
    }

    public func windowDidEnterFullScreen(_ notification: Notification) {
        _ = notification
        guard let core = Self.resizeCore, let view = contentView else { return }
        let size = view.bounds.size
        WWNCoreApplyHostWindowFullscreen(
            core, surfaceId, true,
            UInt32(max(1, size.width.rounded())),
            UInt32(max(1, size.height.rounded()))
        )
    }

    public func windowDidExitFullScreen(_ notification: Notification) {
        _ = notification
        guard let core = Self.resizeCore, let view = contentView else { return }
        let size = view.bounds.size
        WWNCoreApplyHostWindowFullscreen(
            core, surfaceId, false,
            UInt32(max(1, size.width.rounded())),
            UInt32(max(1, size.height.rounded()))
        )
    }
}

@_silgen_name("WWNCoreBeginInteractiveResize")
private func WWNCoreBeginInteractiveResize(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64)
@_silgen_name("WWNCoreInjectWindowResize")
private func WWNCoreInjectWindowResize(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ width: UInt32, _ height: UInt32)
@_silgen_name("WWNCoreEndInteractiveResize")
private func WWNCoreEndInteractiveResize(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ width: UInt32, _ height: UInt32)
@_silgen_name("WWNCoreApplyHostWindowFullscreen")
private func WWNCoreApplyHostWindowFullscreen(
    _ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ fullscreen: Bool, _ width: UInt32, _ height: UInt32
)
#endif
