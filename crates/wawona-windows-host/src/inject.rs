//! Seat injection shared by the desktop host and the embedded presenter.
//!
//! Both turn a [HostInput] into the same WawonaCore calls here, so pointer,
//! button, key, modifier and wheel delivery has one implementation. Focus
//! changes are split so each host can run its own IME step between the
//! activation change and the seat leave; IME text goes through
//! [text_input].

use crate::input::HostInput;

/// Milliseconds for Wayland input timestamps.
pub(crate) fn now_ms() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u32)
}

pub(crate) fn buffer_pointer(
    core: &wawona::WawonaCore,
    window: wawona::WindowId,
    x: i32,
    y: i32,
) -> (f64, f64) {
    // Pointer injection expects content-local coordinates, and the core adds
    // the geometry origin back.
    let (gx, gy) = presented_origin(core, window);
    (f64::from(x - gx), f64::from(y - gy))
}

/// Where the window's content starts in what is presented: CSD presentation
/// keeps the full buffer, so its geometry origin; otherwise 0,0.
pub(crate) fn presented_origin(core: &wawona::WawonaCore, window: wawona::WindowId) -> (i32, i32) {
    let csd = core
        .get_window_info(window)
        .is_some_and(|info| info.decoration_mode == wawona::DecorationMode::ClientSide);
    if csd {
        core.window_geometry_origin(window)
    } else {
        (0, 0)
    }
}

/// Apply one IME text event to the focused client's text-input: a cancel
/// clears the preedit, a preedit replaces it, and a commit inserts the text
/// and clears the preedit. The caller decides whether the event may reach
/// the client.
pub(crate) fn text_input(
    core: &wawona::WawonaCore,
    text: &str,
    preedit: bool,
    cancel: bool,
    cursor_begin: i32,
    cursor_end: i32,
) {
    if !core.text_input_is_enabled() {
        return;
    }
    if cancel {
        core.text_input_preedit_string("", 0, 0);
    } else if preedit {
        core.text_input_preedit_string(text, cursor_begin, cursor_end);
    } else if !text.is_empty() {
        core.text_input_commit_string(text);
        core.text_input_preedit_string("", 0, 0);
    }
}

/// Give the window keyboard focus unless it already has it.
pub(crate) fn keyboard_enter(
    core: &wawona::WawonaCore,
    window: wawona::WindowId,
    keyboard_focus: &mut Option<u64>,
) {
    if *keyboard_focus != Some(window.id) {
        core.inject_keyboard_enter(window, Vec::new());
        *keyboard_focus = Some(window.id);
    }
}

/// The seat half of a focus loss: keyboard and pointer leave the window.
pub(crate) fn focus_out(
    core: &wawona::WawonaCore,
    window: wawona::WindowId,
    now: u32,
    keyboard_focus: &mut Option<u64>,
) {
    core.inject_keyboard_leave(window);
    core.inject_pointer_leave(window, now);
    if *keyboard_focus == Some(window.id) {
        *keyboard_focus = None;
    }
}

/// Inject one pointer, button, key, modifier, leave or wheel event. Returns
/// false, having done nothing, for every other kind of event. The caller
/// sends the wl_pointer.frame.
pub(crate) fn seat(
    core: &wawona::WawonaCore,
    event: &HostInput,
    now: u32,
    keyboard_focus: &mut Option<u64>,
) -> bool {
    let window = wawona::WindowId::new(event.surface());
    match *event {
        HostInput::Motion { x, y, .. } => {
            let (sx, sy) = buffer_pointer(core, window, x, y);
            core.inject_pointer_enter(window, sx, sy, now);
            core.inject_pointer_motion(window, sx, sy, now);
        }
        HostInput::Button {
            button, pressed, ..
        } => {
            let button = match button {
                0x110 => wawona::PointerButton::Left,
                0x111 => wawona::PointerButton::Right,
                0x112 => wawona::PointerButton::Middle,
                other => wawona::PointerButton::Other(other),
            };
            let state = if pressed {
                wawona::ButtonState::Pressed
            } else {
                wawona::ButtonState::Released
            };
            core.inject_pointer_button(window, button, state, now);
        }
        HostInput::Key { key, pressed, .. } => {
            keyboard_enter(core, window, keyboard_focus);
            let state = if pressed {
                wawona::KeyState::Pressed
            } else {
                wawona::KeyState::Released
            };
            core.inject_key(key, state, now);
        }
        HostInput::Leave { .. } => core.inject_pointer_leave(window, now),
        HostInput::Modifiers { depressed, .. } => {
            core.inject_modifiers(wawona::KeyboardModifiers {
                mods_depressed: depressed,
                mods_latched: 0,
                mods_locked: 0,
                group: 0,
            });
        }
        HostInput::Wheel {
            delta, horizontal, ..
        } => {
            // Win32 wheel delta is 120 per notch. A vertical Wayland axis grows
            // downward, the opposite sign of WM_MOUSEWHEEL; WM_MOUSEHWHEEL and
            // the horizontal axis both grow to the right. (The desktop host
            // only sends vertical wheels.)
            let (axis, delta) = if horizontal {
                (wawona::PointerAxis::Horizontal, delta)
            } else {
                (wawona::PointerAxis::Vertical, -delta)
            };
            core.inject_pointer_axis(
                window,
                axis,
                f64::from(delta) / 12.0,
                delta / 120,
                wawona::AxisSource::Wheel,
                now,
            );
        }
        _ => return false,
    }
    true
}
