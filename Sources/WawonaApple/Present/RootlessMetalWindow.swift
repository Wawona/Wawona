#if os(macOS)
import AppKit
import Metal
import QuartzCore
import IOSurface

@objc(WWNRootlessMetalWindow)
public final class WWNRootlessMetalWindow: NSWindow {
    public let surfaceId: UInt64
    public let scheduler = WWNPresentScheduler()
    private let metalLayer = CAMetalLayer()
    private let presentQueue: DispatchQueue
    private let device: MTLDevice
    private let commandQueue: MTLCommandQueue
    private var quadPipeline: MTLRenderPipelineState?
    private var pipelineError: String?
    private var reusableTexture: MTLTexture?
    private var textureInFlight = false
    private var displayedFrameSeq: UInt64 = 0
    private var waylandSurface: UInt32 = 0
    private var diagTimer: DispatchSourceTimer?
    private var lastConfigure = CGSize.zero
    public override var canBecomeKey: Bool { true }
    public override var canBecomeMain: Bool { true }

    public func applyCommittedChrome(serverSide: Bool) {
        styleMask = serverSide ? [.titled, .closable, .miniaturizable, .resizable] : [.borderless, .resizable]
        isOpaque = serverSide
        backgroundColor = serverSide ? .windowBackgroundColor : .clear
        hasShadow = serverSide
        metalLayer.isOpaque = serverSide
    }

    public init(surfaceId: UInt64, contentSize: NSSize) {
        self.surfaceId = surfaceId
        guard let device = MTLCreateSystemDefaultDevice(),
              let commandQueue = device.makeCommandQueue()
        else { fatalError("Metal unavailable for rootless present") }
        self.device = device
        self.commandQueue = commandQueue
        self.presentQueue = DispatchQueue(label: "wawona.rootless.present.\(surfaceId)")
        let rect = NSRect(origin: .zero, size: contentSize)
        super.init(
            contentRect: rect, styleMask: [.borderless, .resizable],
            backing: .buffered, defer: false
        )
        applyCommittedChrome(serverSide: false)
        isReleasedWhenClosed = false
        let view = NSView(frame: rect)
        view.wantsLayer = true
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        metalLayer.contentsScale = backingScaleFactor
        metalLayer.contentsGravity = .topLeft; metalLayer.allowsNextDrawableTimeout = true
        view.layer = metalLayer
        contentView = view
        delegate = self
        preparePipeline()
        scheduler.noteNativeGeometry(
            width: Double(contentSize.width), height: Double(contentSize.height),
            backingScale: Double(backingScaleFactor)
        )
        startDiagnostics()
    }
    @objc public func bindWaylandSurface(_ id: UInt32) { waylandSurface = id }

    @discardableResult
    @objc public func presentShmBytes(
        _ bytes: Data, width: Int, height: Int, stride: Int, format: UInt32,
        bufferScale: Int, frameSeq: UInt64
    ) -> Bool {
        if Thread.isMainThread { observeNativeGeometry(configure: false) }
        switch scheduler.submit(
            bytes: bytes, width: width, height: height, stride: stride,
            format: format, bufferScale: bufferScale, contentSeq: frameSeq
        ) {
        case .failure:
            return false
        case .success:
            kick()
            return true
        }
    }

    @objc public func presentIOSurface(_ surface: IOSurfaceRef, frameSeq: UInt64) {
        scheduler.claimIOSurface()
        presentQueue.async { [weak self] in
            DispatchQueue.main.async {
                self?.metalLayer.contents = surface
            }
        }
    }

    @objc public var lastPresentedFrameSeq: UInt64 { displayedFrameSeq }

    @objc public func applyHostConfigure(width: UInt32, height: UInt32) {
        guard !scheduler.closed else { return }
        WWNPresentSessionBox.session.withCurrent { core in
            WWNCoreBeginInteractiveResize(core, surfaceId)
            WWNCoreInjectWindowResize(core, surfaceId, width, height)
            WWNCoreEndInteractiveResize(core, surfaceId, width, height)
        }
        setContentSize(NSSize(width: CGFloat(width), height: CGFloat(height)))
        observeNativeGeometry(configure: false)
    }

    public func shutdownPresent() {
        scheduler.close()
        diagTimer?.cancel()
        diagTimer = nil
    }

    private func observeNativeGeometry(configure: Bool) {
        guard let view = contentView, !scheduler.closed else { return }
        let size = view.bounds.size
        scheduler.noteNativeGeometry(
            width: Double(size.width), height: Double(size.height),
            backingScale: Double(max(backingScaleFactor, 1))
        )
        if configure { sendConfigure(width: size.width, height: size.height, end: false) }
        kick()
    }

    private func sendConfigure(width: CGFloat, height: CGFloat, end: Bool) {
        guard !scheduler.closed else { return }
        let w = UInt32(max(1, width.rounded()))
        let h = UInt32(max(1, height.rounded()))
        let size = CGSize(width: CGFloat(w), height: CGFloat(h))
        if !end, size == lastConfigure { return }
        lastConfigure = size
        WWNPresentSessionBox.session.withCurrent { core in
            if end {
                WWNCoreEndInteractiveResize(core, surfaceId, w, h)
            } else {
                WWNCoreInjectWindowResize(core, surfaceId, w, h)
            }
        }
    }

    private func kick() {
        guard scheduler.requestDrain() else { return }
        presentQueue.async { [weak self] in self?.drain() }
    }

    private func drain() {
        guard !scheduler.closed else { return }
        scheduler.clearRetry()
        guard let job = scheduler.begin() else { return }
        switch job {
        case .upload(let frame, let bytes):
            scheduler.runUploadBarrier()
            guard let texture = upload(frame, bytes) else {
                if scheduler.finishBusy() { drain() }
                return
            }
            scheduler.commitUpload(frame)
            reusableTexture = texture
            encode(texture, contentSeq: frame.contentSeq)
        case .redraw:
            guard let texture = reusableTexture else {
                if scheduler.finishBusy() { drain() }
                return
            }
            encode(texture, contentSeq: nil)
        }
    }

    private func upload(_ frame: WWNSurfaceState, _ bytes: Data) -> MTLTexture? {
        if let reusableTexture, !textureInFlight,
           reusableTexture.width == frame.bufferWidth,
           reusableTexture.height == frame.bufferHeight {
            replace(reusableTexture, bytes, frame)
            return reusableTexture
        }
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm, width: frame.bufferWidth,
            height: frame.bufferHeight, mipmapped: false
        )
        desc.usage = [.shaderRead]
        guard let texture = device.makeTexture(descriptor: desc) else { return nil }
        replace(texture, bytes, frame)
        return texture
    }

    private func replace(_ texture: MTLTexture, _ bytes: Data, _ frame: WWNSurfaceState) {
        bytes.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            texture.replace(
                region: MTLRegionMake2D(0, 0, frame.bufferWidth, frame.bufferHeight),
                mipmapLevel: 0, withBytes: base, bytesPerRow: frame.stride
            )
        }
    }

    private func preparePipeline() {
        let source = """
        #include <metal_stdlib>
        using namespace metal;
        struct VOut { float4 pos [[position]]; };
        vertex VOut wwn_present_vertex(uint id [[vertex_id]]) {
            float2 p[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
            VOut out;
            out.pos = float4(p[id], 0.0, 1.0);
            return out;
        }
        fragment float4 wwn_present_fragment(
            VOut in [[stage_in]],
            constant float2 &dest [[buffer(0)]],
            texture2d<float> tex [[texture(0)]]
        ) {
            float2 pix = in.pos.xy;
            if (pix.x >= dest.x || pix.y >= dest.y) { return float4(0.0); }
            constexpr sampler smp(filter::nearest, address::clamp_to_edge);
            return tex.sample(smp, pix / dest);
        }
        """
        do {
            let library = try device.makeLibrary(source: source, options: nil)
            guard let vertex = library.makeFunction(name: "wwn_present_vertex"),
                  let fragment = library.makeFunction(name: "wwn_present_fragment")
            else {
                pipelineError = "present shader function missing"
                return
            }
            let desc = MTLRenderPipelineDescriptor()
            desc.vertexFunction = vertex
            desc.fragmentFunction = fragment
            desc.colorAttachments[0].pixelFormat = metalLayer.pixelFormat
            quadPipeline = try device.makeRenderPipelineState(descriptor: desc)
        } catch {
            pipelineError = String(describing: error)
        }
    }

    private func encode(_ texture: MTLTexture, contentSeq owned: UInt64?) {
        guard scheduler.mode != .ioSurface else {
            if scheduler.finishBusy() { drain() }
            return
        }
        guard let pipeline = quadPipeline else {
            pipelineError = pipelineError ?? "pipeline unavailable"
            if scheduler.finishBusy() { drain() }
            return
        }
        let snap = scheduler.snapshot()
        if metalLayer.contentsScale != CGFloat(scheduler.native.backingScale) {
            metalLayer.contentsScale = CGFloat(scheduler.native.backingScale)
        }
        let drawableSize = CGSize(width: snap.drawableWidth, height: snap.drawableHeight)
        if metalLayer.drawableSize != drawableSize {
            metalLayer.drawableSize = drawableSize
        }
        scheduler.noteAcquire()
        guard let drawable = metalLayer.nextDrawable() else {
            if let token = scheduler.failAcquire() {
                presentQueue.asyncAfter(deadline: .now() + .milliseconds(16)) { [weak self] in
                    guard let self, self.scheduler.retryStillValid(token) else { return }
                    self.drain()
                }
            }
            return
        }
        guard let cmd = commandQueue.makeCommandBuffer() else {
            if scheduler.finishBusy() { drain() }
            return
        }
        var dest = SIMD2<Float>(Float(snap.destWidth), Float(snap.destHeight))
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = drawable.texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].storeAction = .store
        pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
        guard let enc = cmd.makeRenderCommandEncoder(descriptor: pass) else {
            if scheduler.finishBusy() { drain() }
            return
        }
        enc.setRenderPipelineState(pipeline)
        enc.setViewport(MTLViewport(
            originX: 0, originY: 0,
            width: Double(snap.drawableWidth), height: Double(snap.drawableHeight),
            znear: 0, zfar: 1
        ))
        enc.setFragmentBytes(&dest, length: MemoryLayout<SIMD2<Float>>.size, index: 0)
        enc.setFragmentTexture(texture, index: 0)
        enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        enc.endEncoding()
        textureInFlight = true
        let seq = owned ?? snap.contentSeq
        let submitted = snap
        cmd.addCompletedHandler { [weak self] buffer in
            guard let self else { return }
            self.textureInFlight = false
            let ok = buffer.status == .completed
            self.scheduler.noteCompleted(ok: ok, snap: submitted)
            self.presentQueue.async {
                if self.scheduler.finishBusy() { self.drain() }
            }
        }
        let generation = WWNPresentSessionBox.session.currentGeneration()
        let surface = waylandSurface
        drawable.addPresentedHandler { [weak self] drawable in
            guard let self else { return }
            let presented = drawable.presentedTime
            if wwnPresentationConfirmed(presented) {
                self.displayedFrameSeq = seq
                self.scheduler.noteDisplayed(snap: submitted, ms: 0)
                WWNPresentSessionBox.notifyDisplayed(surface: surface, generation: generation, presentedSeconds: presented, contentSeq: seq)
            } else { WWNPresentSessionBox.notifyFramePaced(surface: surface, generation: generation, contentSeq: seq) }
        }
        cmd.present(drawable)
        cmd.commit()
        scheduler.noteSubmitted(submitted)
    }

    private func startDiagnostics() {
        writeDiag(reason: "init")
        let trace = getenv("WWN_PRESENT_TRACE") != nil || CommandLine.arguments.contains("--present-trace")
        guard trace else { return }
        let timer = DispatchSource.makeTimerSource(queue: presentQueue)
        timer.schedule(deadline: .now() + .seconds(1), repeating: .seconds(1))
        timer.setEventHandler { [weak self] in self?.writeDiag(reason: "tick") }
        diagTimer = timer
        timer.resume()
    }

    private func writeDiag(reason: String) {
        let path = "/tmp/wawona-present-\(getpid())-\(surfaceId).txt"
        let snap = scheduler.snapshot()
        let now = DispatchTime.now().uptimeNanoseconds / 1_000_000
        let since = scheduler.lastDisplayedMs == 0 ? -1 : Int64(now) - Int64(scheduler.lastDisplayedMs)
        let line = """
        reason=\(reason) pid=\(getpid()) win=\(surfaceId) mode=\(scheduler.mode) \
        geo=\(scheduler.native.generation) surf=\(scheduler.surface?.generation ?? 0) \
        recv=\(scheduler.received) up=\(scheduler.uploaded) sched=\(scheduler.scheduled) \
        super=\(scheduler.superseded) acq=\(scheduler.acquireAttempts) \
        acqFail=\(scheduler.acquireFailures) submit=\(scheduler.submitted) \
        ok=\(scheduler.completedOK) err=\(scheduler.completedError) shown=\(scheduler.displayed) \
        dest=\(snap.destWidth)x\(snap.destHeight) draw=\(snap.drawableWidth)x\(snap.drawableHeight) \
        sinceMs=\(since) pipeline=\(pipelineError ?? "ok")
        """
        do {
            try (line + "\n").write(toFile: path, atomically: true, encoding: .utf8)
        } catch {
            fputs("present diag \(path): \(error)\n", stderr)
        }
    }
}
extension WWNRootlessMetalWindow: NSWindowDelegate {
    public func windowWillStartLiveResize(_: Notification) {
        guard !scheduler.closed else { return }
        WWNPresentSessionBox.session.withCurrent { WWNCoreBeginInteractiveResize($0, surfaceId) }
    }
    public func windowDidResize(_: Notification) {
        observeNativeGeometry(configure: true)
    }
    public func windowDidEndLiveResize(_: Notification) {
        guard let view = contentView else { return }
        observeNativeGeometry(configure: false)
        sendConfigure(width: view.bounds.width, height: view.bounds.height, end: true)
    }
    public func windowDidEnterFullScreen(_: Notification) {
        applyFullscreen(true)
    }
    public func windowDidExitFullScreen(_: Notification) {
        applyFullscreen(false)
    }
    public func windowDidChangeBackingProperties(_: Notification) {
        observeNativeGeometry(configure: false)
    }
    public func windowDidChangeScreen(_: Notification) {
        observeNativeGeometry(configure: false)
    }
    public func windowDidMiniaturize(_: Notification) {
        scheduler.setHidden(true)
    }
    public func windowDidDeminiaturize(_: Notification) {
        scheduler.setHidden(false)
        observeNativeGeometry(configure: false)
    }
    public func windowWillClose(_: Notification) {
        shutdownPresent()
    }

    private func applyFullscreen(_ on: Bool) {
        guard let view = contentView, !scheduler.closed else { return }
        let size = view.bounds.size
        observeNativeGeometry(configure: false)
        let w = UInt32(max(1, size.width.rounded()))
        let h = UInt32(max(1, size.height.rounded()))
        WWNPresentSessionBox.session.withCurrent { WWNCoreApplyHostWindowFullscreen($0, surfaceId, on, w, h) }
    }
}

@_silgen_name("WWNCoreBeginInteractiveResize") private func WWNCoreBeginInteractiveResize(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64)
@_silgen_name("WWNCoreInjectWindowResize") private func WWNCoreInjectWindowResize(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ width: UInt32, _ height: UInt32)
@_silgen_name("WWNCoreEndInteractiveResize") private func WWNCoreEndInteractiveResize(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ width: UInt32, _ height: UInt32)
@_silgen_name("WWNCoreApplyHostWindowFullscreen") private func WWNCoreApplyHostWindowFullscreen(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ fullscreen: Bool, _ width: UInt32, _ height: UInt32)
#endif
