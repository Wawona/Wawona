#if os(tvOS)
import Foundation
import UIKit

/// Maps tvOS `UIPress` (Siri Remote / focus) into Wayland seat injects.
/// Lives in a tvOS-only file so shared `CompositorHostView` stays untouched.
@objc(WWNTvOSPressSeatBridge)
public final class TvOSPressSeatBridge: NSObject {
    @objc public static let shared = TvOSPressSeatBridge()

    private var pointer = CGPoint(x: 960, y: 540)
    private let buttonLeft: UInt32 = 0x110
    private weak var boundsView: UIView?

    @objc(attachToView:)
    public func attach(to view: UIView) {
        boundsView = view
        pointer = CGPoint(x: view.bounds.midX, y: view.bounds.midY)
    }

    @objc(handlePressesBegan:)
    public func handlePressesBegan(_ presses: Set<UIPress>) {
        for press in presses {
            guard let type = press.type as UIPress.PressType? else { continue }
            switch type {
            case .select:
                injectButton(pressed: true)
            case .upArrow:
                nudge(dx: 0, dy: -24)
            case .downArrow:
                nudge(dx: 0, dy: 24)
            case .leftArrow:
                nudge(dx: -24, dy: 0)
            case .rightArrow:
                nudge(dx: 24, dy: 0)
            case .menu:
                injectKey(evdev: 1, pressed: true) // Escape
            case .playPause:
                // Deferred: map to XF86AudioPlay when product seat owns media keys.
                break
            default:
                break
            }
        }
    }

    @objc(handlePressesEnded:)
    public func handlePressesEnded(_ presses: Set<UIPress>) {
        for press in presses {
            guard let type = press.type as UIPress.PressType? else { continue }
            switch type {
            case .select:
                injectButton(pressed: false)
            case .menu:
                injectKey(evdev: 1, pressed: false)
            default:
                break
            }
        }
    }

    private func clampPointer() {
        guard let view = boundsView else { return }
        let w = max(view.bounds.width - 1, 0)
        let h = max(view.bounds.height - 1, 0)
        pointer.x = min(max(pointer.x, 0), w)
        pointer.y = min(max(pointer.y, 0), h)
    }

    private func nudge(dx: CGFloat, dy: CGFloat) {
        pointer.x += dx
        pointer.y += dy
        clampPointer()
        let t = timestampMs()
        let core = WWNCompositorBridge.sharedBridge.core
        SeatForwarder.injectPointerMotion(
            core: core,
            windowId: 0,
            timeMs: t,
            x: Double(pointer.x),
            y: Double(pointer.y)
        )
    }

    private func injectButton(pressed: Bool) {
        let t = timestampMs()
        let core = WWNCompositorBridge.sharedBridge.core
        SeatForwarder.injectPointerMotion(
            core: core,
            windowId: 0,
            timeMs: t,
            x: Double(pointer.x),
            y: Double(pointer.y)
        )
        SeatForwarder.injectPointerButton(
            core: core,
            windowId: 0,
            timeMs: t,
            button: buttonLeft,
            pressed: pressed
        )
    }

    private func injectKey(evdev: UInt32, pressed: Bool) {
        let t = timestampMs()
        SeatForwarder.injectKey(
            core: WWNCompositorBridge.sharedBridge.core,
            timeMs: t,
            keycode: evdev,
            pressed: pressed
        )
    }

    private func timestampMs() -> UInt32 {
        UInt32((ProcessInfo.processInfo.systemUptime * 1000).rounded())
    }
}
#endif
