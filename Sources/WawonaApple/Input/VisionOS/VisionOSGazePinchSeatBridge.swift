#if os(visionOS)
import Foundation
import UIKit

/// Maps visionOS indirect pointer (gaze) + pinch/tap into Wayland seat injects.
/// New visionOS-only file. Shared present hosts stay additive consumers.
@objc(WWNVisionOSGazePinchSeatBridge)
public final class VisionOSGazePinchSeatBridge: NSObject {
    @objc public static let shared = VisionOSGazePinchSeatBridge()

    private let buttonLeft: UInt32 = 0x110
    private weak var boundsView: UIView?
    private var lastPoint = CGPoint.zero

    @objc(attachToView:)
    public func attach(to view: UIView) {
        boundsView = view
        lastPoint = CGPoint(x: view.bounds.midX, y: view.bounds.midY)
        if #available(visionOS 1.0, *) {
            let hover = UIHoverGestureRecognizer(target: self, action: #selector(onHover(_:)))
            view.addGestureRecognizer(hover)
        }
        let tap = UITapGestureRecognizer(target: self, action: #selector(onTap(_:)))
        view.addGestureRecognizer(tap)
    }

    @objc private func onHover(_ gesture: UIHoverGestureRecognizer) {
        guard let view = boundsView else { return }
        let point = gesture.location(in: view)
        lastPoint = point
        let t = timestampMs()
        SeatForwarder.injectPointerMotion(
            core: WWNCompositorBridge.sharedBridge.core,
            windowId: 0,
            timeMs: t,
            x: Double(point.x),
            y: Double(point.y)
        )
    }

    @objc private func onTap(_ gesture: UITapGestureRecognizer) {
        guard gesture.state == .ended, let view = boundsView else { return }
        let point = gesture.location(in: view)
        lastPoint = point
        let t = timestampMs()
        let core = WWNCompositorBridge.sharedBridge.core
        SeatForwarder.injectPointerMotion(
            core: core,
            windowId: 0,
            timeMs: t,
            x: Double(point.x),
            y: Double(point.y)
        )
        SeatForwarder.injectPointerButton(
            core: core,
            windowId: 0,
            timeMs: t,
            button: buttonLeft,
            pressed: true
        )
        SeatForwarder.injectPointerButton(
            core: core,
            windowId: 0,
            timeMs: t &+ 16,
            button: buttonLeft,
            pressed: false
        )
    }

    private func timestampMs() -> UInt32 {
        UInt32((ProcessInfo.processInfo.systemUptime * 1000).rounded())
    }
}
#endif
