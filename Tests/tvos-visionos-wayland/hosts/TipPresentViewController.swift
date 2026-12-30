import UIKit
import Metal
import QuartzCore
import ObjectiveC

@_silgen_name("wwn_tip_create")
func wwn_tip_create(_ socket: UnsafePointer<CChar>?, _ w: UInt32, _ h: UInt32) -> UnsafeMutableRawPointer?
@_silgen_name("wwn_tip_dispatch")
func wwn_tip_dispatch(_ handle: UnsafeMutableRawPointer?) -> Int32
@_silgen_name("wwn_tip_set_output_size")
func wwn_tip_set_output_size(_ handle: UnsafeMutableRawPointer?, _ w: UInt32, _ h: UInt32)
@_silgen_name("wwn_tip_copy_frame")
func wwn_tip_copy_frame(_ handle: UnsafeMutableRawPointer?, _ out: UnsafeMutablePointer<WwnTipFrameC>) -> Int32
@_silgen_name("wwn_tip_destroy")
func wwn_tip_destroy(_ handle: UnsafeMutableRawPointer?)
@_silgen_name("wwn_tip_inject_test_pattern")
func wwn_tip_inject_test_pattern(_ handle: UnsafeMutableRawPointer?, _ w: UInt32, _ h: UInt32) -> Int32
@_silgen_name("wwn_tip_start_demo_client")
func wwn_tip_start_demo_client(_ handle: UnsafeMutableRawPointer?) -> Int32

struct WwnTipFrameC {
    var width: UInt32 = 0
    var height: UInt32 = 0
    var stride: UInt32 = 0
    var generation: UInt64 = 0
    var pixels: UnsafePointer<UInt8>? = nil
    var size: Int = 0
}

/// Full-screen Metal present of tip compositor SHM frames.
final class TipPresentViewController: UIViewController {
    private var tip: UnsafeMutableRawPointer?
    private var metalLayer = CAMetalLayer()
    private var device: MTLDevice?
    private var commandQueue: MTLCommandQueue?
    private var pump: CADisplayLink?
    private var lastGeneration: UInt64 = 0
    private let status = UILabel()

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        device = MTLCreateSystemDefaultDevice()
        commandQueue = device?.makeCommandQueue()
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = false
        metalLayer.isOpaque = true
        view.layer.addSublayer(metalLayer)

        status.textColor = .white
        status.font = .monospacedSystemFont(ofSize: 14, weight: .regular)
        status.textAlignment = .center
        status.numberOfLines = 0
        status.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(status)
        NSLayoutConstraint.activate([
            status.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 24),
            status.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -24),
            status.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -24),
        ])

        // Darwin sun_path is 104 bytes. Container tmp paths are too long for
        // named AF_UNIX binds on tvOS/visionOS Simulator, so use a short /tmp dir.
        let runtime = URL(fileURLWithPath: "/tmp/wwn-tip-\(getpid())", isDirectory: true)
        try? FileManager.default.createDirectory(at: runtime, withIntermediateDirectories: true)
        setenv("XDG_RUNTIME_DIR", runtime.path, 1)
        tip = "wayland-0".withCString { wwn_tip_create($0, 1280, 720) }
        if tip == nil {
            // Still prove Metal present even if the named socket bind is refused.
            status.text = "tip socket bind failed; injecting host-side pattern only"
            tip = "wayland-fallback".withCString { wwn_tip_create($0, 1280, 720) }
        }
        if tip == nil {
            status.text = "tip compositor failed to start"
            return
        }
        // Prefer real client pixels (magenta-X SHM). Fall back to host checker
        // only if the listening socket is missing.
        if wwn_tip_start_demo_client(tip) != 0 {
            status.text = "tip compositor up. demo SHM client starting (magenta-X)."
        } else {
            _ = wwn_tip_inject_test_pattern(tip, 320, 240)
            status.text = "tip socket client unavailable; host checker fallback."
        }
        status.accessibilityIdentifier = "wwn.tip.status"

        #if os(tvOS)
        let bridge = TvOSTipPressBridge(host: self)
        // Retain via associated layer userInfo-ish: keep on VC
        objc_setAssociatedObject(self, &TvOSTipPressBridge.assocKey, bridge, .OBJC_ASSOCIATION_RETAIN)
        #endif
        #if os(visionOS)
        VisionOSTipPointerBridge.attach(to: view)
        #endif
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        metalLayer.frame = view.bounds
        let scale = view.contentScaleFactor > 0 ? view.contentScaleFactor : 2
        metalLayer.contentsScale = scale
        let w = max(Int(view.bounds.width * scale), 1)
        let h = max(Int(view.bounds.height * scale), 1)
        metalLayer.drawableSize = CGSize(width: w, height: h)
        wwn_tip_set_output_size(tip, UInt32(w), UInt32(h))
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        pump = link
        presentLatest()
    }

    deinit {
        pump?.invalidate()
        wwn_tip_destroy(tip)
        tip = nil
    }

    @objc private func tick() {
        _ = wwn_tip_dispatch(tip)
        presentLatest()
    }

    private func presentLatest() {
        var frame = WwnTipFrameC()
        guard wwn_tip_copy_frame(tip, &frame) != 0,
              let pixels = frame.pixels,
              frame.width > 0,
              frame.height > 0 else { return }
        if frame.generation == lastGeneration { return }
        lastGeneration = frame.generation
        blitBGRA(pixels: pixels, width: Int(frame.width), height: Int(frame.height), stride: Int(frame.stride))
        status.text = "present gen=\(frame.generation) \(frame.width)x\(frame.height)"
    }

    private func blitBGRA(pixels: UnsafePointer<UInt8>, width: Int, height: Int, stride: Int) {
        guard let device, let queue = commandQueue, let drawable = metalLayer.nextDrawable() else { return }
        let desc = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .bgra8Unorm,
            width: width,
            height: height,
            mipmapped: false
        )
        desc.usage = [.shaderRead]
        guard let texture = device.makeTexture(descriptor: desc) else { return }
        let region = MTLRegionMake2D(0, 0, width, height)
        texture.replace(region: region, mipmapLevel: 0, withBytes: pixels, bytesPerRow: stride)

        guard let cb = queue.makeCommandBuffer(),
              let blit = cb.makeBlitCommandEncoder() else { return }
        let dst = drawable.texture
        let w = min(width, dst.width)
        let h = min(height, dst.height)
        blit.copy(
            from: texture,
            sourceSlice: 0,
            sourceLevel: 0,
            sourceOrigin: MTLOriginMake(0, 0, 0),
            sourceSize: MTLSizeMake(w, h, 1),
            to: dst,
            destinationSlice: 0,
            destinationLevel: 0,
            destinationOrigin: MTLOriginMake(0, 0, 0)
        )
        blit.endEncoding()
        cb.present(drawable)
        cb.commit()
    }

    #if os(tvOS)
    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        if let bridge = objc_getAssociatedObject(self, &TvOSTipPressBridge.assocKey) as? TvOSTipPressBridge {
            bridge.handle(presses, began: true)
        }
        super.pressesBegan(presses, with: event)
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        if let bridge = objc_getAssociatedObject(self, &TvOSTipPressBridge.assocKey) as? TvOSTipPressBridge {
            bridge.handle(presses, began: false)
        }
        super.pressesEnded(presses, with: event)
    }
    #endif
}

#if os(tvOS)
final class TvOSTipPressBridge: NSObject {
    static var assocKey: UInt8 = 0
    private weak var host: TipPresentViewController?
    private var log: [String] = []

    init(host: TipPresentViewController) {
        self.host = host
    }

    func handle(_ presses: Set<UIPress>, began: Bool) {
        for press in presses {
            let name: String
            switch press.type {
            case .select: name = "select"
            case .menu: name = "menu"
            case .upArrow: name = "up"
            case .downArrow: name = "down"
            case .leftArrow: name = "left"
            case .rightArrow: name = "right"
            case .playPause: name = "playPause"
            default: name = "other"
            }
            log.append("\(began ? "down" : "up"):\(name)")
        }
        if log.count > 12 { log.removeFirst(log.count - 12) }
        host?.statusText("tvOS presses: " + log.joined(separator: " "))
    }
}

extension TipPresentViewController {
    fileprivate func statusText(_ text: String) {
        // status is private; update via accessibility for tip evidence
        if let label = view.subviews.compactMap({ $0 as? UILabel }).first {
            label.text = text
        }
    }
}
#endif

#if os(visionOS)
enum VisionOSTipPointerBridge {
    static func attach(to view: UIView) {
        let hover = UIHoverGestureRecognizer(target: HoverTarget.shared, action: #selector(HoverTarget.onHover(_:)))
        view.addGestureRecognizer(hover)
        let tap = UITapGestureRecognizer(target: HoverTarget.shared, action: #selector(HoverTarget.onTap(_:)))
        view.addGestureRecognizer(tap)
        HoverTarget.shared.view = view
    }
}

final class HoverTarget: NSObject {
    static let shared = HoverTarget()
    weak var view: UIView?
    private(set) var last = CGPoint.zero

    @objc func onHover(_ g: UIHoverGestureRecognizer) {
        guard let view else { return }
        last = g.location(in: view)
        if let label = view.subviews.compactMap({ $0 as? UILabel }).first {
            label.text = String(format: "visionOS gaze %.0f,%.0f", last.x, last.y)
        }
    }

    @objc func onTap(_ g: UITapGestureRecognizer) {
        guard let view, g.state == .ended else { return }
        last = g.location(in: view)
        if let label = view.subviews.compactMap({ $0 as? UILabel }).first {
            label.text = String(format: "visionOS pinch/tap at %.0f,%.0f", last.x, last.y)
        }
    }
}
#endif
