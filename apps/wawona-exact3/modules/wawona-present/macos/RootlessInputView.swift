#if os(macOS)
import AppKit

/// Forwards AppKit pointer and key events into the rootless Wayland seat.
/// The plain content view used to drop both, so GTK never saw a click or a key.
final class WWNRootlessInputView: NSView {
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        window?.acceptsMouseMovedEvents = true
        allowedTouchTypes = [.direct]
    }

    // Indirect trackpad contacts already produce AppKit pointer events.
    private var contacts: [AnyHashable: Int32] = [:]
    private var nextContact: Int32 = 0
    private func forwardTouches(_ event: NSEvent, phase: NSTouch.Phase) {
        guard let host = window as? WWNRootlessMetalWindow else { return }
        for touch in event.touches(matching: phase, in: self) where touch.type == .direct {
            guard let key = touch.identity as? AnyHashable else { continue }
            if phase == .began {
                nextContact &+= 1
                contacts[key] = nextContact
            }
            guard let id = contacts[key] else { continue }
            let point = touch.location(in: self)
            let y = bounds.height - point.y
            let time = stamp(event)
            withCore { core in
                if phase == .began { touchDown(core, host.surfaceId, id, point.x, y, time) }
                else if phase == .moved { touchMotion(core, host.surfaceId, id, point.x, y, time) }
                else { touchUp(core, host.surfaceId, id, time) }
            }
            if phase == .ended || phase == .cancelled { contacts.removeValue(forKey: key) }
        }
    }
    override func touchesBegan(with event: NSEvent) { forwardTouches(event, phase: .began) }
    override func touchesMoved(with event: NSEvent) { forwardTouches(event, phase: .moved) }
    override func touchesEnded(with event: NSEvent) { forwardTouches(event, phase: .ended) }
    override func touchesCancelled(with event: NSEvent) {
        if let host = window as? WWNRootlessMetalWindow {
            for id in contacts.values { withCore { touchUp($0, host.surfaceId, id, stamp(event)) } }
        }
        contacts.removeAll()
    }

    override func mouseDown(with event: NSEvent) {
        guard let host = window as? WWNRootlessMetalWindow else { return }
        window?.makeFirstResponder(self)
        host.noteLiveMouseDown(event)
        sendPointer(event, button: 0x110, pressed: true)
        // GTK answers move/resize on the socket after the button. The 60 Hz
        // timer does not run inside this call, so poll until the reply lands.
        // Do not pull later mouse events here. That steals the stream
        // performWindowDrag needs, and it eats double-click zoom.
        pumpGesture(host)
        if event.clickCount >= 2, inTitlebar(event) {
            host.toggleZoomFromTitlebar()
        }
    }
    override func mouseUp(with event: NSEvent) {
        (window as? WWNRootlessMetalWindow)?.clearLiveMouseDown()
        sendPointer(event, button: 0x110, pressed: false)
        RootlessPresentRouter.shared.drainHostEvents?()
    }
    override func rightMouseDown(with event: NSEvent) { sendPointer(event, button: 0x111, pressed: true) }
    override func rightMouseUp(with event: NSEvent) { sendPointer(event, button: 0x111, pressed: false) }
    override func mouseMoved(with event: NSEvent) { sendMotion(event) }
    override func mouseDragged(with event: NSEvent) {
        guard let host = window as? WWNRootlessMetalWindow else { return }
        if host.dragResize(with: event) || host.beginMoveFromLivePress() { return }
        sendMotion(event)
        pumpGesture(host)
        if event.clickCount >= 2 { return }
        if host.beginMoveFromLivePress() { return }
    }

    /// Give the client a slice to answer `xdg_toplevel.move` / `resize`.
    private func pumpGesture(_ host: WWNRootlessMetalWindow) {
        let end = Date().addingTimeInterval(0.05)
        while Date() < end {
            RootlessPresentRouter.shared.drainHostEvents?()
            if host.gestureArmed { return }
            RunLoop.current.run(mode: .common, before: Date(timeIntervalSinceNow: 0.005))
        }
    }

    private func inTitlebar(_ event: NSEvent) -> Bool {
        let p = convert(event.locationInWindow, from: nil)
        let fromTop = bounds.height - p.y
        return fromTop >= 0 && fromTop < 46 && p.x < bounds.width - 108
    }

    override func keyDown(with event: NSEvent) { sendKey(event, pressed: true) }
    override func keyUp(with event: NSEvent) { sendKey(event, pressed: false) }
    func forwardKey(_ event: NSEvent, pressed: Bool) { sendKey(event, pressed: pressed) }
    override func flagsChanged(with event: NSEvent) {
        let mac = physicalKeyCode(event)
        guard let code = evdev(fromMac: mac) else { return }
        let down: UInt32 = modifierIsDown(mac, event.modifierFlags) ? 1 : 0
        withCore { WWNCoreInjectKey($0, code, down, stamp(event)) }
    }

    private func sendMotion(_ event: NSEvent) {
        guard let win = window as? WWNRootlessMetalWindow else { return }
        let (x, y) = surfacePoint(event)
        let t = stamp(event)
        withCore { WWNCoreInjectPointerMotion($0, win.surfaceId, x, y, t) }
    }

    private func sendPointer(_ event: NSEvent, button: UInt32, pressed: Bool) {
        window?.makeFirstResponder(self)
        guard let win = window as? WWNRootlessMetalWindow else { return }
        let (x, y) = surfacePoint(event)
        let t = stamp(event)
        let state: UInt32 = pressed ? 1 : 0
        withCore { core in
            WWNCoreInjectPointerMotion(core, win.surfaceId, x, y, t)
            WWNCoreInjectPointerButton(core, win.surfaceId, button, state, t)
        }
    }

    private func sendKey(_ event: NSEvent, pressed: Bool) {
        // Position only. The seat keymap, filled from the host layout, decides
        // the character. Guessing an evdev code from the character sends
        // punctuation as the A key when `NSEvent.keyCode` reads as 0.
        let mac = physicalKeyCode(event)
        guard let code = evdev(fromMac: mac) else { return }
        if pressed && !event.isARepeat {
            let ch = event.charactersIgnoringModifiers ?? ""
            let line = "key mac=\(mac) evdev=\(code) ch=\(ch)\n"
            FileHandle.standardError.write(Data(line.utf8))
        }
        let state: UInt32 = pressed ? 1 : 0
        let t = stamp(event)
        let textInput = withCoreFlag { WWNCoreTextInputIsEnabled($0) != 0 } ?? false
        // When the client has enabled text-input, the host string is the
        // insertion. Also sending the key inserts a second character.
        if pressed, textInput, let text = hostText(event) {
            text.withCString { ptr in
                withCore { WWNCoreTextInputCommit($0, ptr) }
            }
            return
        }
        if pressed {
            pressEditingControl(event, code: code, time: t)
        }
        withCore { WWNCoreInjectKey($0, code, state, t) }
        if !pressed {
            releaseEditingControl(time: t)
        }
    }

    /// GTK accelerators are Control chords. Command stays Super for every
    /// other key. These editing keys also carry Control until the key comes
    /// up, then Control is released so it cannot stick.
    private var editingControlDown = false

    private func pressEditingControl(_ event: NSEvent, code: UInt32, time: UInt32) {
        let editing: Set<UInt32> = [30, 44, 45, 46, 47]
        let command = event.modifierFlags.contains(.command)
        let already = event.modifierFlags.contains(.control)
        guard command, !already, editing.contains(code), !editingControlDown else { return }
        editingControlDown = true
        withCore { WWNCoreInjectKey($0, 29, 1, time) }
    }

    private func releaseEditingControl(time: UInt32) {
        guard editingControlDown else { return }
        editingControlDown = false
        withCore { WWNCoreInjectKey($0, 29, 0, time) }
    }

    /// Printable host text. Command and Control stay key events. Backspace,
    /// Return, and Tab stay key events.
    private func hostText(_ event: NSEvent) -> String? {
        let flags = event.modifierFlags.intersection([.command, .control])
        if !flags.isEmpty { return nil }
        guard let raw = event.characters, !raw.isEmpty else { return nil }
        if raw.unicodeScalars.contains(where: { $0.value < 0x20 || $0.value == 0x7f }) {
            return nil
        }
        return raw
    }

    private func withCore(_ body: (UnsafeMutableRawPointer) -> Void) {
        _ = WWNPresentSessionBox.session.withCurrent(body)
    }

    private func withCoreFlag(_ body: (UnsafeMutableRawPointer) -> Bool) -> Bool? {
        WWNPresentSessionBox.session.withCurrent(body)
    }

    /// AppKit origin is the bottom-left. Wayland surface origin is the top-left.
    private func surfacePoint(_ event: NSEvent) -> (Double, Double) {
        let p = convert(event.locationInWindow, from: nil)
        let y = Double(bounds.height - p.y)
        return (Double(p.x), y)
    }

    private func stamp(_ event: NSEvent) -> UInt32 {
        UInt32(event.timestamp * 1000)
    }
}

@_silgen_name("WWNCoreInjectTouchDownForWindow")
private func touchDown(_ core: UnsafeMutableRawPointer, _ window: UInt64, _ id: Int32, _ x: Double, _ y: Double, _ time: UInt32)
@_silgen_name("WWNCoreInjectTouchMotionForWindow")
private func touchMotion(_ core: UnsafeMutableRawPointer, _ window: UInt64, _ id: Int32, _ x: Double, _ y: Double, _ time: UInt32)
@_silgen_name("WWNCoreInjectTouchUpForWindow")
private func touchUp(_ core: UnsafeMutableRawPointer, _ window: UInt64, _ id: Int32, _ time: UInt32)

/// ANSI virtual-key positions to Linux evdev. Layout stays with the host keymap.
@_silgen_name("WWNCoreTextInputIsEnabled")
private func WWNCoreTextInputIsEnabled(_ core: UnsafeMutableRawPointer?) -> Int32
@_silgen_name("WWNCoreTextInputCommit")
private func WWNCoreTextInputCommit(_ core: UnsafeMutableRawPointer?, _ text: UnsafePointer<CChar>?)
@_silgen_name("WWNCoreInjectKey")
private func WWNCoreInjectKey(
    _ core: UnsafeMutableRawPointer?, _ keycode: UInt32, _ state: UInt32, _ timeMs: UInt32)
@_silgen_name("WWNCoreInjectPointerMotion")
private func WWNCoreInjectPointerMotion(
    _ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ x: Double, _ y: Double, _ timeMs: UInt32)
@_silgen_name("WWNCoreInjectPointerButton")
private func WWNCoreInjectPointerButton(
    _ core: UnsafeMutableRawPointer?, _ windowId: UInt64, _ button: UInt32, _ state: UInt32, _ timeMs: UInt32)

/// Hardware position. `NSEvent.keyCode` has been observed as 0 for every key
/// in this host, which collapses punctuation onto the A key. The CGEvent
/// field is the virtual key code AppKit used to build the event.
private func physicalKeyCode(_ event: NSEvent) -> UInt16 {
    if let cg = event.cgEvent {
        let raw = cg.getIntegerValueField(.keyboardEventKeycode)
        if (0..<256).contains(raw) {
            return UInt16(raw)
        }
    }
    return event.keyCode
}

private func evdev(fromMac code: UInt16) -> UInt32? {
    switch code {
    case 0: return 30
    case 1: return 31
    case 2: return 32
    case 3: return 33
    case 4: return 35
    case 5: return 34
    case 6: return 44
    case 7: return 45
    case 8: return 46
    case 9: return 47
    case 11: return 48
    case 12: return 16
    case 13: return 17
    case 14: return 18
    case 15: return 19
    case 16: return 21
    case 17: return 20
    case 18: return 2
    case 19: return 3
    case 20: return 4
    case 21: return 5
    case 23: return 6
    case 22: return 7
    case 26: return 8
    case 28: return 9
    case 25: return 10
    case 29: return 11
    case 31: return 24
    case 32: return 22
    case 34: return 23
    case 35: return 25
    case 37: return 38
    case 38: return 36
    case 40: return 37
    case 45: return 49
    case 46: return 50
    case 36: return 28
    case 48: return 15
    case 49: return 57
    case 51: return 14
    case 53: return 1
    case 27: return 12
    case 24: return 13
    case 33: return 26
    case 30: return 27
    case 42: return 43
    case 41: return 39
    case 39: return 40
    case 50: return 41
    case 43: return 51
    case 47: return 52
    case 44: return 53
    case 56: return 42
    case 60: return 54
    case 58: return 56
    case 61: return 100
    case 59: return 29
    case 62: return 97
    case 55: return 125
    case 54: return 126
    case 57: return 58
    case 123: return 105
    case 124: return 106
    case 125: return 108
    case 126: return 103
    default: return nil
    }
}

/// Position of a modifier key. The host keymap decides which character that key produces.
private func modifierIsDown(_ mac: UInt16, _ flags: NSEvent.ModifierFlags) -> Bool {
    switch mac {
    case 56, 60: return flags.contains(.shift)
    case 59, 62: return flags.contains(.control)
    case 58, 61: return flags.contains(.option)
    case 55, 54: return flags.contains(.command)
    case 57: return flags.contains(.capsLock)
    default: return false
    }
}

#endif
