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
    var suppressHostConfigure = false
    /// The AppKit press that is still down. `xdg_toplevel.move` must drag
    /// with this event. A synthesized mouse-down does not begin a drag.
    private var liveMouseDown: NSEvent?
    private var moveArmed = false
    private var resizeEdges: UInt8 = 0
    private var resizeStartFrame = NSRect.zero
    private var resizeStartMouse = NSPoint.zero
    private var pinPresentedFrame = false
    private var resizeAnchor: NSRect?
    private var contentPin = SIMD2<Float>(0, 0)
    private var maximized = false
    private var restoreFrame: NSRect?
    public override var canBecomeKey: Bool { true }
    public override var canBecomeMain: Bool { true }

    public override func keyDown(with event: NSEvent) {
        (contentView as? WWNRootlessInputView)?.forwardKey(event, pressed: true)
    }

    public override func keyUp(with event: NSEvent) {
        (contentView as? WWNRootlessInputView)?.forwardKey(event, pressed: false)
    }

    public func applyCommittedChrome(serverSide: Bool) {
        // CSD stays borderless. A titled window makes WindowServer clip every
        // corner to the same macOS radius and replaces the client's shape.
        styleMask = serverSide
            ? [.titled, .closable, .miniaturizable, .resizable]
            : [.borderless, .miniaturizable, .resizable]
        titlebarAppearsTransparent = !serverSide
        titleVisibility = serverSide ? .visible : .hidden
        titlebarSeparatorStyle = serverSide ? .automatic : .none
        isMovableByWindowBackground = false
        if !serverSide {
            standardWindowButton(.closeButton)?.isHidden = true
            standardWindowButton(.miniaturizeButton)?.isHidden = true
            standardWindowButton(.zoomButton)?.isHidden = true
            metalLayer.cornerRadius = 0
            metalLayer.masksToBounds = false
            metalLayer.maskedCorners = []
        }
        if parent == nil {
            isExcludedFromWindowsMenu = false
            collectionBehavior = [.managed, .participatesInCycle]
        }
        isOpaque = serverSide
        backgroundColor = serverSide ? .windowBackgroundColor : .clear
        hasShadow = serverSide
        metalLayer.isOpaque = serverSide
        installNativeConstraints()
    }

    private var clientMin = NSSize.zero
    private var clientMax = NSSize.zero
    private var shadowInset = NSSize.zero
    private var constraintsSuspended = false

    /// `min` and `max` are committed XDG window-geometry sizes. Zero on an
    /// axis means that axis is unconstrained. `shadow` is the surface extent
    /// outside that geometry (client shadows). Native chrome stays outside
    /// `contentMinSize` because AppKit adds it via `frameRect`.
    public func applyClientConstraints(min: NSSize, max: NSSize, shadow: NSSize) {
        clientMin = min
        clientMax = max
        shadowInset = shadow
        installNativeConstraints()
    }

    private func installNativeConstraints() {
        let open = CGFloat(10_000_000)
        if constraintsSuspended {
            contentMinSize = .zero
            contentMaxSize = NSSize(width: open, height: open)
            return
        }
        func limited(_ value: CGFloat, inset: CGFloat, absent: CGFloat) -> CGFloat {
            value <= 0 ? absent : value + inset
        }
        let minSize = NSSize(
            width: limited(clientMin.width, inset: shadowInset.width, absent: 0),
            height: limited(clientMin.height, inset: shadowInset.height, absent: 0)
        )
        let maxSize = NSSize(
            width: limited(clientMax.width, inset: shadowInset.width, absent: open),
            height: limited(clientMax.height, inset: shadowInset.height, absent: open)
        )
        contentMinSize = minSize
        contentMaxSize = NSSize(
            width: max(maxSize.width, minSize.width),
            height: max(maxSize.height, minSize.height)
        )
        guard !inLiveResize, let view = contentView else { return }
        var size = view.bounds.size
        var changed = false
        if minSize.width > 0, size.width + 0.5 < minSize.width {
            size.width = minSize.width
            changed = true
        }
        if minSize.height > 0, size.height + 0.5 < minSize.height {
            size.height = minSize.height
            changed = true
        }
        if clientMax.width > 0, size.width > maxSize.width + 0.5 {
            size.width = maxSize.width
            changed = true
        }
        if clientMax.height > 0, size.height > maxSize.height + 0.5 {
            size.height = maxSize.height
            changed = true
        }
        if changed {
            setContentSize(size)
        }
    }

    public func windowWillEnterFullScreen(_: Notification) {
        constraintsSuspended = true
        installNativeConstraints()
    }

    public override func contentRect(forFrameRect frameRect: NSRect) -> NSRect {
        styleMask.contains(.fullSizeContentView) ? frameRect : super.contentRect(forFrameRect: frameRect)
    }

    public override func frameRect(forContentRect contentRect: NSRect) -> NSRect {
        styleMask.contains(.fullSizeContentView) ? contentRect : super.frameRect(forContentRect: contentRect)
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
            contentRect: rect, styleMask: [.borderless],
            backing: .buffered, defer: false
        )
        applyCommittedChrome(serverSide: false)
        isReleasedWhenClosed = false
        let view = WWNRootlessInputView(frame: rect)
        view.wantsLayer = true
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = true
        metalLayer.contentsScale = backingScaleFactor
        metalLayer.contentsGravity = .topLeft
        metalLayer.allowsNextDrawableTimeout = true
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

    public func noteLiveMouseDown(_ event: NSEvent) {
        if event.type == .leftMouseDown {
            moveArmed = false
            liveMouseDown = event
            moveOrigin = frame.origin
            pressLocation = convertPoint(toScreen: event.locationInWindow)
        }
    }

    public func clearLiveMouseDown() {
        if resizeEdges != 0, let view = contentView {
            sendConfigure(width: view.bounds.width, height: view.bounds.height, end: true)
        }
        liveMouseDown = nil
        moveArmed = false
        resizeEdges = 0
    }

    public var gestureArmed: Bool { moveArmed || resizeEdges != 0 }

    public func toggleZoomFromTitlebar() {
        zoom(nil)
    }

    private var moveOrigin = NSPoint.zero
    private var pressLocation = NSPoint.zero

    public func armMoveFromProtocol() {
        guard liveMouseDown != nil, resizeEdges == 0 else { return }
        moveArmed = true
    }

    // GTK requests the move asynchronously. Keep the pointer stream intact
    // through mouseUp, including the release sent back to the Wayland seat.
    @discardableResult
    public func beginMoveFromLivePress() -> Bool {
        guard moveArmed, liveMouseDown != nil, !styleMask.contains(.fullScreen),
              NSEvent.pressedMouseButtons & 1 != 0 else { return false }
        let point = NSEvent.mouseLocation
        setFrameOrigin(NSPoint(x: moveOrigin.x + point.x - pressLocation.x,
                               y: moveOrigin.y + point.y - pressLocation.y))
        return true
    }

    /// GTK chose the edge. Track the press that is still down.
    public func armResizeFromProtocol(edges: UInt8) {
        guard edges != 0, liveMouseDown?.type == .leftMouseDown else { return }
        guard NSEvent.pressedMouseButtons & 1 != 0 else { return }
        resizeEdges = edges
        resizeStartFrame = frame
        resizeStartMouse = NSEvent.mouseLocation
        WWNPresentSessionBox.session.withCurrent { WWNCoreBeginInteractiveResize($0, surfaceId) }
    }

    /// Resize from the armed edge using screen coordinates, so the GTK frame
    /// follows the same edges as the window.
    @discardableResult
    public func dragResize(with event: NSEvent) -> Bool {
        guard resizeEdges != 0 else { return false }
        _ = event
        let mouse = NSEvent.mouseLocation
        let dx = mouse.x - resizeStartMouse.x
        let dy = mouse.y - resizeStartMouse.y
        var next = resizeStartFrame
        if resizeEdges & 4 != 0 {
            next.origin.x += dx
            next.size.width -= dx
        }
        if resizeEdges & 8 != 0 {
            next.size.width += dx
        }
        if resizeEdges & 2 != 0 {
            next.origin.y += dy
            next.size.height -= dy
        }
        if resizeEdges & 1 != 0 {
            next.size.height += dy
        }
        if next.size.width < 80 { next.size.width = 80 }
        if next.size.height < 40 { next.size.height = 40 }
        setFrame(next, display: true)
        return true
    }

    /// Idempotent Wayland maximize. AppKit `zoom` toggles, so call it only
    /// when the requested state differs from `isZoomed`. The standard frame
    /// comes from `windowWillUseStandardFrame`.
    public func applyMaximized(_ on: Bool) {
        if on == isZoomed {
            maximized = on
            return
        }
        zoom(nil)
    }

    /// A resize of a zoomed window leaves maximized. Do not snap back to the
    /// saved frame. GTK must see the same unmaximize, or it configures the
    /// screen size again and the drag fights that configure.
    public func leaveMaximizedForResize() {
        guard maximized else { return }
        maximized = false
        restoreFrame = nil
        publishMaximized(false)
    }

    private func publishMaximized(_ on: Bool) {
        let size = contentView?.bounds.size ?? frame.size
        let w = UInt32(max(1, size.width.rounded()))
        let h = UInt32(max(1, size.height.rounded()))
        WWNPresentSessionBox.session.withCurrent {
            WWNCoreApplyHostWindowMaximized($0, surfaceId, on, w, h)
        }
    }

    /// Laboratory only. Draws one asymmetric triangle into this window's existing layer.
    public func labRenderAsymmetricGPU() {
        let src = """
        #include <metal_stdlib>
        using namespace metal;
        struct V { float4 p [[position]]; };
        vertex V v(uint id [[vertex_id]]) {
            float2 q[3] = {float2(-1,-1), float2(3,-1), float2(-1,3)};
            V o; o.p = float4(q[id], 0, 1); return o;
        }
        fragment float4 f(V in [[stage_in]]) {
            float2 p = in.p.xy;
            if (p.x < 40.0 && p.y < 40.0) return float4(0,0,1,1);
            if (p.x > 600.0 && p.y > 300.0) return float4(1,0,0,1);
            if (p.y > 160.0 && p.y < 200.0) return float4(0,1,0,1);
            return float4(0.13, 0.13, 0.13, 1);
        }
        """
        guard let lib = try? device.makeLibrary(source: src, options: nil),
              let vert = lib.makeFunction(name: "v"),
              let frag = lib.makeFunction(name: "f")
        else { return }
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = vert
        desc.fragmentFunction = frag
        desc.colorAttachments[0].pixelFormat = layerPixelFormat
        guard let pipeline = try? device.makeRenderPipelineState(descriptor: desc) else { return }
        let scale = backingScaleFactor
        metalLayer.drawableSize = CGSize(width: frame.width * scale, height: frame.height * scale)
        guard let drawable = metalLayer.nextDrawable(), let cmd = commandQueue.makeCommandBuffer() else { return }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = drawable.texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].storeAction = .store
        pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
        guard let enc = cmd.makeRenderCommandEncoder(descriptor: pass) else { return }
        enc.setRenderPipelineState(pipeline)
        enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        enc.endEncoding()
        let tex = drawable.texture
        fputs("CONTROL_C pid=\(getpid()) wid=\(windowNumber) draw=\(tex.width)x\(tex.height) layer=\(Unmanaged.passUnretained(metalLayer).toOpaque())\n", stderr)
        drawable.addPresentedHandler { d in
            fputs("CONTROL_C presentedTime=\(d.presentedTime) id=\(d.drawableID)\n", stderr)
        }
        cmd.addCompletedHandler { b in
            fputs("CONTROL_C gpu=\(b.status.rawValue) err=\(String(describing: b.error))\n", stderr)
        }
        cmd.present(drawable)
        cmd.commit()
    }

    private var layerPixelFormat: MTLPixelFormat { metalLayer.pixelFormat }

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

    private static func bottomUpStorage(_ surface: IOSurfaceRef) -> Bool {
        guard let value = IOSurfaceCopyValue(surface, "WWNBottomUp" as CFString) else {
            return false
        }
        return CFEqual(value, kCFBooleanTrue)
    }

    private struct SendableIOSurface: @unchecked Sendable {
        let value: IOSurfaceRef
    }

    @objc public func presentIOSurface(_ surface: IOSurfaceRef, frameSeq: UInt64) {
        let surfaceBox = SendableIOSurface(value: surface)
        scheduler.claimIOSurface()
        presentQueue.async { [weak self] in
            DispatchQueue.main.async {
                guard let self else { return }
                let surface = surfaceBox.value
                let bottomUp = Self.bottomUpStorage(surface)
                self.metalLayer.transform = bottomUp
                    ? CATransform3DMakeScale(1, -1, 1)
                    : CATransform3DIdentity
                self.metalLayer.contents = surface
                NSLog(
                    "wawona present iosurface %dx%d bottomUp=%d seq=%llu",
                    IOSurfaceGetWidth(surface),
                    IOSurfaceGetHeight(surface),
                    bottomUp ? 1 : 0,
                    frameSeq
                )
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

    /// Buffer extent is a rendering resource. It does not set the native
    /// content size. Shadow-only margin changes must not move the window.
    public func adoptBufferExtent(width: Int, height: Int) {
        _ = (width, height)
    }

    /// Move the content view to the committed GTK frame. A matching buffer
    /// retires the resize pin even while zoomed. A stale buffer must not
    /// pull a live-resize or maximized frame back.
    public func alignToClientFrame(width: Int, height: Int) {
        guard width > 0, height > 0 else { return }
        let size = contentView?.bounds.size ?? .zero
        if abs(size.width - CGFloat(width)) < 2, abs(size.height - CGFloat(height)) < 2 {
            pinPresentedFrame = false
            if !inLiveResize { resizeAnchor = nil }
            refreshContentPin()
            return
        }
        guard !inLiveResize, !maximized else { return }
        suppressHostConfigure = true
        setContentSize(NSSize(width: CGFloat(width), height: CGFloat(height)))
        suppressHostConfigure = false
        observeNativeGeometry(configure: false)
        pinPresentedFrame = false
        resizeAnchor = nil
        refreshContentPin()
    }

    private func refreshContentPin() {
        var pin = SIMD2<Float>(0, 0)
        if (pinPresentedFrame || inLiveResize), let anchor = resizeAnchor {
            let scale = CGFloat(max(backingScaleFactor, 1))
            pin.x = Float((anchor.minX - frame.minX) * scale)
            pin.y = Float((frame.maxY - anchor.maxY) * scale)
        }
        contentPin = pin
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
            constant float2 &origin [[buffer(1)]],
            texture2d<float> tex [[texture(0)]]
        ) {
            float2 local = in.pos.xy - origin;
            if (local.x < 0.0 || local.y < 0.0 || local.x >= dest.x || local.y >= dest.y) {
                return float4(0.0);
            }
            constexpr sampler smp(filter::nearest, address::clamp_to_edge);
            return tex.sample(smp, local / dest);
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
        // The committed buffer is drawn 1:1. Mapping it onto the window
        // drawable stretches circles and text while GTK is still late.
        // A buffer that already matches the window is placed at the origin.
        // A stale buffer stays at its own pixel size, pinned to the
        // stationary corner, until that buffer arrives.
        var dest = SIMD2<Float>(Float(snap.destWidth), Float(snap.destHeight))
        let caughtUp = abs(snap.destWidth - snap.drawableWidth) <= 2
            && abs(snap.destHeight - snap.drawableHeight) <= 2
        var origin = caughtUp ? SIMD2<Float>(0, 0) : contentPin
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
        enc.setFragmentBytes(&origin, length: MemoryLayout<SIMD2<Float>>.size, index: 1)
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
            } else {
                WWNPresentSessionBox.notifyFramePaced(surface: surface, generation: generation)
            }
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
        leaveMaximizedForResize()
        resizeAnchor = frame
        pinPresentedFrame = true
        refreshContentPin()
        WWNPresentSessionBox.session.withCurrent { WWNCoreBeginInteractiveResize($0, surfaceId) }
    }
    public func windowWillUseStandardFrame(_ window: NSWindow, defaultFrame newFrame: NSRect) -> NSRect {
        window.screen?.visibleFrame ?? newFrame
    }

    public override func zoom(_ sender: Any?) {
        super.zoom(sender)
        maximized = isZoomed
        publishMaximized(maximized)
    }

    public func windowDidResize(_: Notification) {
        refreshContentPin()
        observeNativeGeometry(configure: !suppressHostConfigure && !isMiniaturized)
    }
    public func windowDidBecomeKey(_: Notification) {
        if let view = contentView {
            makeFirstResponder(view)
        }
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
        constraintsSuspended = false
        installNativeConstraints()
        applyFullscreen(false)
    }
    public func windowDidChangeBackingProperties(_: Notification) {
        observeNativeGeometry(configure: false)
    }
    public func windowDidChangeScreen(_: Notification) {
        observeNativeGeometry(configure: false)
        WWNPresentSessionBox.session.withCurrent { wwnAdvertiseHostOutputScale($0) }
    }
    public func windowWillMiniaturize(_: Notification) {
        // The dock animation shrinks the frame. GTK must keep its real size.
        suppressHostConfigure = true
    }
    public func windowDidMiniaturize(_: Notification) {
        scheduler.setHidden(true)
    }
    public func windowDidDeminiaturize(_: Notification) {
        suppressHostConfigure = false
        scheduler.setHidden(false)
        observeNativeGeometry(configure: true)
    }
    public func windowWillClose(_: Notification) {
        WWNPresentSessionBox.session.withCurrent { core in
            _ = requestClientClose(core, surfaceId)
        }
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
@_silgen_name("WWNCoreApplyHostWindowMaximized") private func WWNCoreApplyHostWindowMaximized(_ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ maximized: Bool, _ width: UInt32, _ height: UInt32)
@_silgen_name("WWNCoreRequestWindowClose")
private func requestClientClose(_ core: UnsafeMutableRawPointer?, _ id: UInt64) -> Bool

#endif
