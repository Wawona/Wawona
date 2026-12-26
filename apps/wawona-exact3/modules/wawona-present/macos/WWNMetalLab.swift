#if os(macOS)
import AppKit
@preconcurrency import Metal
import QuartzCore

enum WWNMetalLab {
    @MainActor
    static func start(_ mode: String) {
        DispatchQueue.main.async {
            switch mode {
            case "b", "d3": renderProbe(tag: "d3", readable: false, marker: 1, exitAfter: true)
            case "d4": renderProbe(tag: "d4", readable: true, marker: 1, exitAfter: true)
            case "span2": renderProbe(tag: "span2", readable: true, marker: 2, exitAfter: true)
            case "c": controlC()
            case "d": controlD()
            default:
                fputs("WWN_METAL_CONTROL unknown \(mode)\n", stderr)
            }
        }
    }

    /// Runs on the current main turn. Used before `startCompositor` returns.
    @MainActor
    static func runImmediate(_ mode: String) {
        switch mode {
        case "d1": renderProbe(tag: "d1", readable: false, marker: 1, exitAfter: true)
        case "d2": renderProbe(tag: "d2", readable: true, marker: 1, exitAfter: true)
        case "span": renderProbe(tag: "span1", readable: true, marker: 1, exitAfter: false)
        default:
            fputs("WWN_METAL_CONTROL immediate unknown \(mode)\n", stderr)
        }
    }

    @MainActor
    private static func renderProbe(tag: String, readable: Bool, marker: Int, exitAfter: Bool) {
        let size = NSSize(width: 320, height: 180)
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.borderless, .resizable],
            backing: .buffered,
            defer: false
        )
        window.title = "MetalControlB"
        window.isOpaque = false
        window.backgroundColor = .clear
        let view = NSView(frame: NSRect(origin: .zero, size: size))
        view.wantsLayer = true
        let device = MTLCreateSystemDefaultDevice()!
        let layer = CAMetalLayer()
        layer.device = device
        layer.pixelFormat = .bgra8Unorm
        layer.framebufferOnly = !readable
        layer.isOpaque = false
        layer.contentsScale = window.backingScaleFactor
        layer.allowsNextDrawableTimeout = true
        view.layer = layer
        window.contentView = view
        window.center()
        window.makeKeyAndOrderFront(nil)
        let scale = window.backingScaleFactor
        layer.drawableSize = CGSize(width: 320 * scale, height: 180 * scale)
        let gray = marker == 2 ? "float4(0.8, 0.0, 0.8, 1.0)" : "float4(0.13, 0.13, 0.13, 1.0)"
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
            return \(gray);
        }
        """
        let lib = try! device.makeLibrary(source: src, options: nil)
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = lib.makeFunction(name: "v")
        desc.fragmentFunction = lib.makeFunction(name: "f")
        desc.colorAttachments[0].pixelFormat = .bgra8Unorm
        let pipeline = try! device.makeRenderPipelineState(descriptor: desc)
        let queue = device.makeCommandQueue()!
        guard let drawable = layer.nextDrawable(), let cmd = queue.makeCommandBuffer() else {
            fputs("PROBE \(tag) acquireFail\n", stderr)
            exit(2)
        }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = drawable.texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].storeAction = .store
        pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
        let enc = cmd.makeRenderCommandEncoder(descriptor: pass)!
        enc.setRenderPipelineState(pipeline)
        enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        enc.endEncoding()
        var readback = "unsupported"
        let copyDesc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm, width: drawable.texture.width, height: drawable.texture.height, mipmapped: false)
        copyDesc.usage = [.shaderRead]
        copyDesc.storageMode = .shared
        if readable, let copy = device.makeTexture(descriptor: copyDesc), let blit = cmd.makeBlitCommandEncoder() {
            blit.copy(from: drawable.texture, sourceSlice: 0, sourceLevel: 0,
                      sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
                      sourceSize: MTLSize(width: drawable.texture.width, height: drawable.texture.height, depth: 1),
                      to: copy, destinationSlice: 0, destinationLevel: 0,
                      destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0))
            blit.endEncoding()
            cmd.addCompletedHandler { _ in
                var px = [UInt8](repeating: 0, count: 4)
                func at(_ x: Int, _ y: Int) -> String {
                    copy.getBytes(&px, bytesPerRow: 4, from: MTLRegionMake2D(x, y, 1, 1), mipmapLevel: 0)
                    return "\(x),\(y)=b\(px[0])g\(px[1])r\(px[2])a\(px[3])"
                }
                fputs("PROBE \(tag) readback \(at(4, 4)) \(at(Int(copy.width) - 4, Int(copy.height) - 4)) \(at(copy.width / 2, copy.height / 2))\n", stderr)
                fflush(stderr)
            }
            readback = "blit"
        }
        fputs("PROBE \(tag) pid=\(getpid()) wid=\(window.windowNumber) layer=\(Unmanaged.passUnretained(layer).toOpaque()) drawable=\(drawable.drawableID) tex=\(drawable.texture.width)x\(drawable.texture.height) fbOnly=\(layer.framebufferOnly) load=clear store=store format=bgra8 marker=\(marker) readback=\(readback) frame=\(window.frame.size) content=\(window.contentLayoutRect.size) view=\(view.bounds.size) layerBounds=\(layer.bounds.size)\n", stderr)
        cmd.addCompletedHandler { b in
            fputs("PROBE \(tag) gpu=\(b.status.rawValue) err=\(String(describing: b.error))\n", stderr)
            fflush(stderr)
        }
        cmd.present(drawable)
        cmd.commit()
        let finish = {
            fputs("PROBE \(tag) later frame=\(window.frame.size) content=\(window.contentLayoutRect.size) sameLayer=\(window.contentView?.layer === layer)\n", stderr)
            capture(window, name: tag, exitAfter: exitAfter)
        }
        if exitAfter {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.0, execute: finish)
        } else {
            RunLoop.main.run(until: Date().addingTimeInterval(0.8))
            finish()
        }
    }

    @MainActor
    private static func controlC() {
        let window = WWNRootlessMetalWindow(surfaceId: 1, contentSize: NSSize(width: 320, height: 180))
        window.title = "MetalControlC"
        window.center()
        window.makeKeyAndOrderFront(nil)
        window.labRenderAsymmetricGPU()
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) {
            capture(window, name: "c", exitAfter: true)
        }
    }

    @MainActor
    private static func controlD() {
        let window = WWNRootlessMetalWindow(surfaceId: 2, contentSize: NSSize(width: 320, height: 180))
        window.title = "MetalControlD"
        window.center()
        window.makeKeyAndOrderFront(nil)
        var pixels = [UInt8](repeating: 0, count: 320 * 180 * 4)
        for y in 0..<180 {
            for x in 0..<320 {
                let i = (y * 320 + x) * 4
                if x < 40 && y < 40 {
                    pixels[i] = 0; pixels[i + 1] = 0; pixels[i + 2] = 255; pixels[i + 3] = 255
                } else if x >= 280 && y >= 140 {
                    pixels[i] = 255; pixels[i + 1] = 0; pixels[i + 2] = 0; pixels[i + 3] = 255
                } else if y > 80 && y < 100 {
                    pixels[i] = 0; pixels[i + 1] = 255; pixels[i + 2] = 0; pixels[i + 3] = 255
                } else {
                    pixels[i] = 33; pixels[i + 1] = 33; pixels[i + 2] = 33; pixels[i + 3] = 255
                }
            }
        }
        let data = Data(pixels)
        let ok = window.presentShmBytes(data, width: 320, height: 180, stride: 1280, format: 0, bufferScale: 1, frameSeq: 1)
        fputs("CONTROL_D pid=\(getpid()) wid=\(window.windowNumber) upload=\(ok)\n", stderr)
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
            capture(window, name: "d", exitAfter: true)
        }
    }

    @MainActor
    private static func capture(_ window: NSWindow, name: String, exitAfter: Bool) {
        let path = "/tmp/wawona-probe-\(name).png"
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        task.arguments = ["-l", "\(window.windowNumber)", "-o", path]
        try? task.run()
        task.waitUntilExit()
        fputs("PROBE \(name) capture=\(task.terminationStatus) path=\(path) wid=\(window.windowNumber)\n", stderr)
        fflush(stderr)
        if exitAfter { exit(0) }
    }
}
#endif
