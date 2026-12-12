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
    private var quadPipeline: MTLRenderPipelineState?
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
        let readGeo = {
            let bounds = self.contentView?.bounds.size ?? CGSize(width: width, height: height)
            return (bounds, max(self.backingScaleFactor, 1))
        }
        let geo: (CGSize, CGFloat) = Thread.isMainThread ? readGeo() : DispatchQueue.main.sync(execute: readGeo)
        presentQueue.async { [weak self] in
            guard let self else { return }
            self.lastFrameSeq = frameSeq
            // Drawable matches the native view. The client texture is a
            // separate image. Uniform backing scale only. Never stretch
            // the last buffer to the new view.
            let scale = geo.1
            let drawableW = max(1, Int((geo.0.width * scale).rounded()))
            let drawableH = max(1, Int((geo.0.height * scale).rounded()))
            // Natural size of this buffer on the native backing. A smaller
            // view clips it. A larger view leaves the extra pixels clear.
            // Fitting the texture to the view is the stretch.
            let destW = max(1, Int((CGFloat(width) * scale).rounded()))
            let destH = max(1, Int((CGFloat(height) * scale).rounded()))
            self.metalLayer.contentsScale = scale
            self.metalLayer.drawableSize = CGSize(width: drawableW, height: drawableH)
            self.metalLayer.contentsGravity = .resize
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

            guard let pipeline = self.ensureQuadPipeline(),
                  let cmd = self.commandQueue.makeCommandBuffer(),
                  let enc = cmd.makeRenderCommandEncoder(descriptor: {
                    let pass = MTLRenderPassDescriptor()
                    pass.colorAttachments[0].texture = drawable.texture
                    pass.colorAttachments[0].loadAction = .clear
                    pass.colorAttachments[0].storeAction = .store
                    pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
                    return pass
                  }())
            else { return }
            enc.setRenderPipelineState(pipeline)
            // Drawable (0,0) is the top. Place the client image there at
            // backing scale, clipped to the view. Leftover pixels stay clear.
            enc.setViewport(MTLViewport(
                originX: 0,
                originY: 0,
                width: Double(destW),
                height: Double(destH),
                znear: 0,
                zfar: 1
            ))
            enc.setFragmentTexture(texture, index: 0)
            enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
            enc.endEncoding()
            cmd.present(drawable)
            cmd.commit()
        }
    }

    private func ensureQuadPipeline() -> MTLRenderPipelineState? {
        if let quadPipeline { return quadPipeline }
        let source = """
        #include <metal_stdlib>
        using namespace metal;
        struct VOut { float4 pos [[position]]; float2 uv; };
        vertex VOut wwn_present_vertex(uint id [[vertex_id]]) {
            float2 p[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
            float2 uv[3] = { float2(0.0, 1.0), float2(2.0, 1.0), float2(0.0, -1.0) };
            VOut out;
            out.pos = float4(p[id], 0.0, 1.0);
            out.uv = uv[id];
            return out;
        }
        fragment float4 wwn_present_fragment(VOut in [[stage_in]], texture2d<float> tex [[texture(0)]]) {
            constexpr sampler smp(filter::nearest, address::clamp_to_edge);
            return tex.sample(smp, in.uv);
        }
        """
        guard let library = try? device.makeLibrary(source: source, options: nil),
              let vertex = library.makeFunction(name: "wwn_present_vertex"),
              let fragment = library.makeFunction(name: "wwn_present_fragment")
        else { return nil }
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = vertex
        desc.fragmentFunction = fragment
        desc.colorAttachments[0].pixelFormat = metalLayer.pixelFormat
        guard let pipeline = try? device.makeRenderPipelineState(descriptor: desc) else { return nil }
        quadPipeline = pipeline
        return pipeline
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
            let line = "R6 resize win=\(surfaceId) \(w)x\(h) end=\(end ? 1 : 0) live=\(inLiveResize ? 1 : 0)\n"
            if let data = line.data(using: .utf8) {
                let url = URL(fileURLWithPath: "/tmp/wawona-live-resize.txt")
                if FileManager.default.fileExists(atPath: url.path),
                   let handle = try? FileHandle(forWritingTo: url) {
                    handle.seekToEndOfFile()
                    handle.write(data)
                    try? handle.close()
                } else {
                    try? data.write(to: url)
                }
            }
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
