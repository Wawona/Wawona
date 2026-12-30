//! Host pointer and keyboard events, queued from the DWM window thread
//! for the Wayland display thread, and the Win32 message translation the
//! desktop host and the embedded presenter share. Nothing here calls Win32:
//! messages arrive as their numbers, so the translation is tested on every
//! host.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostInput {
    Motion {
        surface: u64,
        x: i32,
        y: i32,
    },
    Button {
        surface: u64,
        button: u32,
        pressed: bool,
    },
    Key {
        surface: u64,
        key: u32,
        pressed: bool,
    },
    Wheel {
        surface: u64,
        delta: i32,
        horizontal: bool,
    },
    Modifiers {
        surface: u64,
        depressed: u32,
    },
    Focus {
        surface: u64,
        focused: bool,
    },
    Leave {
        surface: u64,
    },
    Close {
        surface: u64,
    },
    Resize {
        surface: u64,
        width: u32,
        height: u32,
    },
    Text {
        surface: u64,
        generation: u64,
        text: String,
        preedit: bool,
        cancel: bool,
        cursor_begin: i32,
        cursor_end: i32,
    },
    DragEnter {
        surface: u64,
        x: i32,
        y: i32,
        mimes: String,
        copy: bool,
    },
    DragMotion {
        surface: u64,
        x: i32,
        y: i32,
    },
    DragLeave {
        surface: u64,
    },
    DragDrop {
        surface: u64,
        x: i32,
        y: i32,
        data: String,
    },
}

impl HostInput {
    pub fn surface(&self) -> u64 {
        match self {
            Self::Motion { surface, .. }
            | Self::Button { surface, .. }
            | Self::Key { surface, .. }
            | Self::Wheel { surface, .. }
            | Self::Modifiers { surface, .. }
            | Self::Focus { surface, .. }
            | Self::Leave { surface }
            | Self::Close { surface }
            | Self::Resize { surface, .. }
            | Self::Text { surface, .. }
            | Self::DragEnter { surface, .. }
            | Self::DragMotion { surface, .. }
            | Self::DragLeave { surface }
            | Self::DragDrop { surface, .. } => *surface,
        }
    }
}

pub type InputQueue = Arc<Mutex<VecDeque<HostInput>>>;

pub fn queue() -> InputQueue {
    Arc::new(Mutex::new(VecDeque::new()))
}

const MAX_QUEUED_INPUT: usize = 256;

pub fn push(queue: &InputQueue, event: HostInput) -> bool {
    let Ok(mut pending) = queue.lock() else {
        return false;
    };
    if pending.len() >= MAX_QUEUED_INPUT {
        return false;
    }
    pending.push_back(event);
    true
}

pub fn take_all(queue: &InputQueue) -> Vec<HostInput> {
    take_matching(queue, |_| true)
}

pub fn take_matching(
    queue: &InputQueue,
    mut keep: impl FnMut(&HostInput) -> bool,
) -> Vec<HostInput> {
    let Ok(mut pending) = queue.lock() else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    let mut rest = VecDeque::new();
    while let Some(event) = pending.pop_front() {
        if keep(&event) {
            taken.push(event);
        } else {
            rest.push_back(event);
        }
    }
    *pending = rest;
    taken
}

/// Linux evdev pointer buttons the hosts send.
pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;
pub const BTN_SIDE: u32 = 0x113;
pub const BTN_EXTRA: u32 = 0x114;

const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_XBUTTONUP: u32 = 0x020C;

/// The evdev button and pressed state of a Win32 mouse button message.
/// `wparam` is read only for WM_XBUTTON*, whose high word names the button.
pub fn mouse_button(msg: u32, wparam: usize) -> Option<(u32, bool)> {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP => Some((BTN_LEFT, msg == WM_LBUTTONDOWN)),
        WM_RBUTTONDOWN | WM_RBUTTONUP => Some((BTN_RIGHT, msg == WM_RBUTTONDOWN)),
        WM_MBUTTONDOWN | WM_MBUTTONUP => Some((BTN_MIDDLE, msg == WM_MBUTTONDOWN)),
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            let button = match (wparam >> 16) & 0xffff {
                1 => BTN_SIDE,
                2 => BTN_EXTRA,
                _ => return None,
            };
            Some((button, msg == WM_XBUTTONDOWN))
        }
        _ => None,
    }
}

/// Whether a mouse message's MK_* state still holds any button down.
pub fn any_button_held(wparam: usize) -> bool {
    // MK_LBUTTON | MK_RBUTTON | MK_MBUTTON | MK_XBUTTON1 | MK_XBUTTON2
    wparam & (0x0001 | 0x0002 | 0x0010 | 0x0020 | 0x0040) != 0
}

/// Signed wheel delta of WM_MOUSEWHEEL or WM_MOUSEHWHEEL (120 per notch).
pub fn wheel_delta(wparam: usize) -> i32 {
    i32::from(((wparam >> 16) & 0xffff) as u16 as i16)
}

/// The signed client coordinates packed in a mouse message's lparam.
pub fn packed_point(lparam: isize) -> (i32, i32) {
    let raw = lparam as usize;
    (
        i32::from((raw & 0xffff) as u16 as i16),
        i32::from(((raw >> 16) & 0xffff) as u16 as i16),
    )
}

/// Map a point in a client area of `client` physical pixels onto a surface of
/// `extent` logical pixels, clamped inside it.
pub fn scale_point(raw: (i32, i32), client: (i32, i32), extent: (u32, u32)) -> (i32, i32) {
    let side = |raw: i32, client: i32, extent: u32| {
        let extent = i32::try_from(extent).unwrap_or(i32::MAX);
        (raw.saturating_mul(extent) / client.max(1)).clamp(0, extent.saturating_sub(1).max(0))
    };
    (
        side(raw.0, client.0, extent.0),
        side(raw.1, client.1, extent.1),
    )
}

/// Logical size of a physical extent at a window scale below 1 treated as 1.
pub fn logical_extent(physical: u32, scale: f32) -> u32 {
    let scale = if scale < 1.0 { 1.0 } else { scale };
    ((physical as f32) / scale).round().max(1.0) as u32
}

/// Bit 30 of a key message's lparam: the key was already down. Wayland
/// clients repeat from wl_keyboard.repeat_info, so a repeat is not a press.
pub fn is_key_repeat(lparam: isize) -> bool {
    (lparam as usize) & (1 << 30) != 0
}

/// Bit 29 of a key message's lparam: Alt was down.
pub fn alt_context(lparam: isize) -> bool {
    (lparam as usize) & (1 << 29) != 0
}

/// The evdev key for a Windows virtual key on a US layout. The desktop host
/// sends exactly this.
pub fn evdev_key(vk: u32) -> Option<u32> {
    Some(match vk {
        0x1B => 1,
        0x31..=0x39 => 2 + (vk - 0x31),
        0x30 => 11,
        0xBD => 12,
        0xBB => 13,
        0x08 => 14,
        0x09 => 15,
        0x51 => 16,
        0x57 => 17,
        0x45 => 18,
        0x52 => 19,
        0x54 => 20,
        0x59 => 21,
        0x55 => 22,
        0x49 => 23,
        0x4F => 24,
        0x50 => 25,
        0xDB => 26,
        0xDD => 27,
        0x0D => 28,
        0x11 | 0xA2 | 0xA3 => 29,
        0x41 => 30,
        0x53 => 31,
        0x44 => 32,
        0x46 => 33,
        0x47 => 34,
        0x48 => 35,
        0x4A => 36,
        0x4B => 37,
        0x4C => 38,
        0xBA => 39,
        0xDE => 40,
        0xC0 => 41,
        0x10 | 0xA0 => 42,
        0xDC => 43,
        0x5A => 44,
        0x58 => 45,
        0x43 => 46,
        0x56 => 47,
        0x42 => 48,
        0x4E => 49,
        0x4D => 50,
        0xBC => 51,
        0xBE => 52,
        0xBF => 53,
        0xA1 => 54,
        0x6A => 55,
        0x12 | 0xA4 | 0xA5 => 56,
        0x20 => 57,
        0x14 => 58,
        0x70..=0x79 => 59 + (vk - 0x70),
        0x90 => 69,
        0x91 => 70,
        0x5B => 125,
        0x5C => 126,
        0x5D => 127,
        0x26 => 103,
        0x25 => 105,
        0x27 => 106,
        0x28 => 108,
        0x24 => 102,
        0x23 => 107,
        0x21 => 104,
        0x22 => 109,
        0x2D => 110,
        0x2E => 111,
        0x7A => 87,
        0x7B => 88,
        _ => return None,
    })
}

/// The evdev key for a key message, refined with the scan code in lparam.
/// Shift, Ctrl and Alt arrive as generic virtual keys; the scan code and the
/// extended bit tell left from right. Numeric-keypad and the ISO 102nd key
/// have no virtual-key entry above, so their set-1 scan code (equal to the
/// evdev code for these keys) is used. VK_PROCESSKEY (an IME took the key)
/// and VK_PACKET (injected text) have no entry, so they never become keys.
pub fn scan_key(vk: u32, lparam: isize) -> Option<u32> {
    let raw = lparam as usize;
    let scan = u32::try_from((raw >> 16) & 0xff).unwrap_or(0);
    let extended = raw & (1 << 24) != 0;
    match vk {
        0x10 => Some(if scan == 0x36 { 54 } else { 42 }),
        0x11 => Some(if extended { 97 } else { 29 }),
        0x12 => Some(if extended { 100 } else { 56 }),
        0x60..=0x6F | 0xE2 if !extended && (1..=88).contains(&scan) => Some(scan),
        _ => evdev_key(vk),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_lparam(scan: u32, extended: bool) -> isize {
        ((scan << 16) | if extended { 1 << 24 } else { 0 } | 0x1) as isize
    }

    #[test]
    fn us_layout_letters_and_return_map_to_evdev() {
        assert_eq!(evdev_key(0x41), Some(30));
        assert_eq!(evdev_key(0x53), Some(31));
        assert_eq!(evdev_key(0x0D), Some(28));
        assert_eq!(evdev_key(0x1B), Some(1));
        assert_eq!(evdev_key(0x10), Some(42));
    }

    #[test]
    fn scan_codes_split_left_and_right_modifiers_and_keep_the_rest() {
        assert_eq!(scan_key(0x10, key_lparam(0x2A, false)), Some(42));
        assert_eq!(scan_key(0x10, key_lparam(0x36, false)), Some(54));
        assert_eq!(scan_key(0x11, key_lparam(0x1D, false)), Some(29));
        assert_eq!(scan_key(0x11, key_lparam(0x1D, true)), Some(97));
        assert_eq!(scan_key(0x12, key_lparam(0x38, false)), Some(56));
        assert_eq!(scan_key(0x12, key_lparam(0x38, true)), Some(100));
        // Numpad 7 (VK_NUMPAD7, scan 0x47) is KEY_KP7; no VK entry exists.
        assert_eq!(evdev_key(0x67), None);
        assert_eq!(scan_key(0x67, key_lparam(0x47, false)), Some(71));
        // Everything else is exactly the desktop mapping.
        for vk in 0..=0xFF_u32 {
            if !matches!(vk, 0x10 | 0x11 | 0x12 | 0x60..=0x6F | 0xE2 | 0xE5 | 0xE7) {
                assert_eq!(
                    scan_key(vk, key_lparam(0x1E, false)),
                    evdev_key(vk),
                    "vk {vk:#x}"
                );
            }
        }
    }

    #[test]
    fn keys_an_ime_or_injected_text_took_are_not_keys() {
        assert_eq!(scan_key(0xE5, key_lparam(0x1E, false)), None);
        assert_eq!(scan_key(0xE7, key_lparam(0, false)), None);
    }

    #[test]
    fn key_lparam_flags() {
        assert!(is_key_repeat(1 << 30));
        assert!(!is_key_repeat(key_lparam(0x1E, false)));
        assert!(alt_context(1 << 29));
        assert!(!alt_context(0));
    }

    #[test]
    fn mouse_buttons_include_side_buttons() {
        assert_eq!(mouse_button(WM_LBUTTONDOWN, 0), Some((BTN_LEFT, true)));
        assert_eq!(mouse_button(WM_LBUTTONUP, 0), Some((BTN_LEFT, false)));
        assert_eq!(mouse_button(WM_RBUTTONDOWN, 0), Some((BTN_RIGHT, true)));
        assert_eq!(mouse_button(WM_MBUTTONUP, 0), Some((BTN_MIDDLE, false)));
        assert_eq!(
            mouse_button(WM_XBUTTONDOWN, 1 << 16),
            Some((BTN_SIDE, true))
        );
        assert_eq!(
            mouse_button(WM_XBUTTONUP, 2 << 16),
            Some((BTN_EXTRA, false))
        );
        assert_eq!(mouse_button(WM_XBUTTONUP, 3 << 16), None);
        assert_eq!(mouse_button(0x0200, 0), None);
        assert!(any_button_held(0x0001));
        assert!(any_button_held(0x0040));
        assert!(!any_button_held(0x0004 | 0x0008));
    }

    #[test]
    fn wheel_and_point_words_are_signed() {
        assert_eq!(wheel_delta(120 << 16), 120);
        assert_eq!(wheel_delta(0xFF88 << 16), -120);
        assert_eq!(packed_point(0xFFFF_0005), (5, -1));
        assert_eq!(packed_point((20 << 16) | 0xA), (10, 20));
    }

    #[test]
    fn physical_points_map_to_logical_and_clamp() {
        // 1.5x: a 300x150 physical client shows a 200x100 logical surface.
        assert_eq!(scale_point((150, 75), (300, 150), (200, 100)), (100, 50));
        assert_eq!(scale_point((299, 149), (300, 150), (200, 100)), (199, 99));
        // Captured motion outside the client clamps to the edge.
        assert_eq!(scale_point((-40, 900), (300, 150), (200, 100)), (0, 99));
        assert_eq!(scale_point((5, 5), (0, 0), (0, 0)), (0, 0));
        assert_eq!(logical_extent(300, 1.5), 200);
        assert_eq!(logical_extent(300, 0.5), 300);
        assert_eq!(logical_extent(0, 2.0), 1);
    }
}
