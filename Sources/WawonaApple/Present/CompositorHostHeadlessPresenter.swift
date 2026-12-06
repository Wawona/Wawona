#if os(macOS)
import Metal
import QuartzCore

/// Arms a minimal IlandPresenter for `--compositor-host` so the 60 Hz event pump
/// can drain SHM / bridge buffers into rootless Metal windows.
@MainActor
enum CompositorHostHeadlessPresenter {
    private static var presenter: IlandPresenterObjC?

    static func armIfNeeded() {
        guard presenter == nil else { return }
        guard RootlessPresentRouter.shared.isEnabled else { return }
        guard let device = MTLCreateSystemDefaultDevice() else {
            NSLog("CompositorHostHeadlessPresenter: Metal unavailable")
            return
        }
        let layer = CAMetalLayer()
        layer.device = device
        layer.pixelFormat = .bgra8Unorm
        layer.drawableSize = CGSize(width: 1, height: 1)
        guard let p = IlandPresenterObjC(layer: layer, device: device) else {
            NSLog("CompositorHostHeadlessPresenter: IlandPresenter init failed")
            return
        }
        presenter = p
        NSLog("CompositorHostHeadlessPresenter: armed for rootless drain")
    }
}
#endif