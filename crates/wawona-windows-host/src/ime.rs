//! Win32 IMM composition for the focused Wayland text-input surface.
//!
//! State is per HWND. A focus or enable generation stamps every text event so a
//! late IME message cannot commit into a different client.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    ImmAssociateContextEx, ImmGetCompositionStringW, ImmGetContext, ImmGetOpenStatus, ImmNotifyIME,
    ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow, ImmSetOpenStatus,
    CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, GCS_COMPSTR,
    GCS_CURSORPOS, GCS_RESULTSTR, HIMC, IACE_DEFAULT, IME_COMPOSITION_STRING, NI_COMPOSITIONSTR,
};

use crate::input::HostInput;

const VK_PROCESSKEY: u32 = 0xE5;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
const VK_LSHIFT: u32 = 0xA0;
const VK_RSHIFT: u32 = 0xA1;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;
const MAX_IME_BYTES: i32 = 64 * 1024;

#[derive(Default)]
struct WindowIme {
    surface: u64,
    generation: u64,
    composing: bool,
    pending_result: Vec<u16>,
    high_surrogate: Option<u16>,
    consumed: HashSet<u32>,
    process_key: bool,
    enabled: bool,
    hidden: bool,
    open_applied: Option<bool>,
    cursor: (i32, i32, i32, i32),
    placed: Option<(i32, i32, i32, i32)>,
}

struct Focus {
    hwnd: isize,
    surface: u64,
    generation: u64,
}

struct ImeState {
    windows: HashMap<isize, WindowIme>,
    focus: Option<Focus>,
    next_generation: u64,
}

fn state() -> &'static Mutex<ImeState> {
    static STATE: OnceLock<Mutex<ImeState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(ImeState {
            windows: HashMap::new(),
            focus: None,
            next_generation: 1,
        })
    })
}

pub fn attach(hwnd: HWND) {
    // SAFETY: hwnd belongs to this UI thread. Default IME context is process-owned.
    unsafe {
        let _ = ImmAssociateContextEx(hwnd, HIMC::default(), IACE_DEFAULT);
        let himc = ImmGetContext(hwnd);
        eprintln!(
            "[wawona-windows-host] ime attach hwnd={} himc_ok={}",
            hwnd.0 as isize,
            !himc.is_invalid()
        );
        if !himc.is_invalid() {
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
    if let Ok(mut state) = state().lock() {
        state.windows.entry(hwnd.0 as isize).or_default();
    }
}

pub fn focus(hwnd: HWND, surface: u64) {
    let Ok(mut state) = state().lock() else {
        return;
    };
    if state
        .focus
        .as_ref()
        .is_some_and(|focus| focus.hwnd == hwnd.0 as isize && focus.surface == surface)
    {
        return;
    }
    state.next_generation = state.next_generation.wrapping_add(1).max(1);
    let generation = state.next_generation;
    let window = state.windows.entry(hwnd.0 as isize).or_default();
    window.surface = surface;
    window.generation = generation;
    window.composing = false;
    window.pending_result.clear();
    window.consumed.clear();
    window.process_key = false;
    window.high_surrogate = None;
    state.focus = Some(Focus {
        hwnd: hwnd.0 as isize,
        surface,
        generation,
    });
}

pub fn blur(hwnd: HWND) -> Option<HostInput> {
    let event = cancel_locked(hwnd);
    if let Ok(mut state) = state().lock() {
        state.next_generation = state.next_generation.wrapping_add(1).max(1);
        if state
            .focus
            .as_ref()
            .is_some_and(|focus| focus.hwnd == hwnd.0 as isize)
        {
            state.focus = None;
        }
        let generation = state.next_generation;
        if let Some(window) = state.windows.get_mut(&(hwnd.0 as isize)) {
            window.generation = generation;
            window.consumed.clear();
            window.process_key = false;
            window.high_surrogate = None;
            window.pending_result.clear();
            window.composing = false;
        }
    }
    event
}

pub fn forget(hwnd: HWND) {
    if let Ok(mut state) = state().lock() {
        state.windows.remove(&(hwnd.0 as isize));
        if state
            .focus
            .as_ref()
            .is_some_and(|focus| focus.hwnd == hwnd.0 as isize)
        {
            state.focus = None;
        }
        state.next_generation = state.next_generation.wrapping_add(1).max(1);
    }
}

pub fn accepts(surface: u64, generation: u64) -> bool {
    let Ok(state) = state().lock() else {
        return false;
    };
    state.focus.as_ref().is_some_and(|focus| {
        focus.surface == surface && focus.generation == generation && generation != 0
    })
}

pub fn start(hwnd: HWND) {
    with_window(hwnd, |window| {
        window.composing = true;
        window.pending_result.clear();
    });
}

pub fn composition(hwnd: HWND, lparam: LPARAM) -> Vec<HostInput> {
    let Some((surface, generation)) = active_target(hwnd) else {
        return Vec::new();
    };
    let flags = lparam.0 as u32;
    let mut events = Vec::new();
    if flags & GCS_RESULTSTR.0 != 0 {
        match composition_string(hwnd, GCS_RESULTSTR) {
            Some(text) if text.is_empty() => {
                with_window(hwnd, |window| {
                    window.composing = false;
                    window.pending_result.clear();
                });
                log_meta("cancel", 0);
                events.push(text_event(
                    surface,
                    generation,
                    String::new(),
                    false,
                    true,
                    0,
                    0,
                ));
            }
            Some(text) => {
                let units: Vec<u16> = text.encode_utf16().collect();
                with_window(hwnd, |window| {
                    window.composing = false;
                    window.pending_result = units;
                });
                log_meta("commit", text.chars().count());
                events.push(text_event(surface, generation, text, false, false, 0, 0));
            }
            None => {}
        }
    }
    if flags & GCS_COMPSTR.0 != 0 {
        match composition_string(hwnd, GCS_COMPSTR) {
            Some(text) if text.is_empty() => {
                with_window(hwnd, |window| window.composing = false);
                log_meta("preedit", 0);
                events.push(text_event(
                    surface,
                    generation,
                    String::new(),
                    true,
                    false,
                    0,
                    0,
                ));
            }
            Some(text) => {
                let cursor = composition_cursor(hwnd, &text);
                with_window(hwnd, |window| window.composing = true);
                log_meta("preedit", text.chars().count());
                events.push(text_event(
                    surface, generation, text, true, false, cursor, cursor,
                ));
            }
            None => {}
        }
    }
    events
}

pub fn end(hwnd: HWND) -> Option<HostInput> {
    let (surface, generation) = active_target(hwnd)?;
    let mut cancel = false;
    with_window(hwnd, |window| {
        if window.composing && window.pending_result.is_empty() {
            cancel = true;
        }
        window.composing = false;
    });
    if cancel {
        log_meta("cancel", 0);
        Some(text_event(
            surface,
            generation,
            String::new(),
            false,
            true,
            0,
            0,
        ))
    } else {
        Some(text_event(
            surface,
            generation,
            String::new(),
            true,
            false,
            0,
            0,
        ))
    }
}

pub fn cancel(hwnd: HWND) -> Option<HostInput> {
    cancel_locked(hwnd)
}

fn cancel_locked(hwnd: HWND) -> Option<HostInput> {
    let surface = crate::desktop::surface_id(hwnd).or_else(|| attached_surface(hwnd))?;
    let generation = window_generation(hwnd);
    // SAFETY: hwnd belongs to this process. The IME context is released before return.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if !himc.is_invalid() {
            let _ = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
    let mut was_composing = false;
    with_window(hwnd, |window| {
        was_composing = window.composing || !window.pending_result.is_empty();
        window.composing = false;
        window.pending_result.clear();
        window.high_surrogate = None;
    });
    if was_composing {
        log_meta("cancel", 0);
        Some(text_event(
            surface,
            generation,
            String::new(),
            false,
            true,
            0,
            0,
        ))
    } else {
        None
    }
}

/// Route a native key. Returns true when the key was consumed by the IME and
/// must not be sent as a Wayland key. Releases follow the matching press.
pub fn route_key(hwnd: HWND, vk: u32, released: bool) -> bool {
    if is_global_shortcut(vk) {
        return false;
    }
    let Ok(mut state) = state().lock() else {
        return false;
    };
    let Some(window) = state.windows.get_mut(&(hwnd.0 as isize)) else {
        return false;
    };
    if released {
        if window.consumed.remove(&vk) {
            return true;
        }
        // IME reports the press as VK_PROCESSKEY and the release as the real key.
        if window.process_key && !is_modifier(vk) {
            window.process_key = false;
            return true;
        }
        return false;
    }
    if vk == VK_PROCESSKEY {
        window.process_key = true;
        window.consumed.insert(vk);
        return true;
    }
    let consume = window.composing && !is_modifier(vk);
    if consume {
        window.consumed.insert(vk);
    }
    consume
}

pub fn on_char(hwnd: HWND, ime_char: bool, unit: u16) -> Option<HostInput> {
    let (surface, generation) = active_target(hwnd)?;
    let mut emit = None;
    with_window(hwnd, |window| {
        if !window.enabled || window.hidden {
            window.high_surrogate = None;
            return;
        }
        if !window.pending_result.is_empty() {
            if window.pending_result.first() == Some(&unit) {
                window.pending_result.remove(0);
            } else {
                // A mismatched unit ends the suppression window rather than
                // swallowing a later unrelated character.
                window.pending_result.clear();
            }
            return;
        }
        if !(ime_char || window.composing) {
            return;
        }
        if let Some(text) = take_utf16(window, unit) {
            window.composing = false;
            log_meta("commit", text.chars().count());
            emit = Some(text_event(surface, generation, text, false, false, 0, 0));
        }
    });
    emit
}

pub fn sync_focus(
    hwnd: HWND,
    enabled: bool,
    hidden: bool,
    cursor: (i32, i32, i32, i32),
    scale: f32,
    origin: (i32, i32),
) {
    let scale = if scale < 1.0 { 1.0 } else { scale };
    let placed = client_cursor(cursor, scale, origin);
    let mut apply_open = None;
    let mut apply_place = false;
    with_window(hwnd, |window| {
        let edge = window.enabled != enabled || window.hidden != hidden;
        window.enabled = enabled;
        window.hidden = hidden;
        window.cursor = placed;
        if edge {
            // Honor a later user IME toggle. Only the enable edge opens IME.
            apply_open = Some(enabled && !hidden);
            window.open_applied = apply_open;
        }
        if enabled && !hidden && window.placed != Some(placed) {
            apply_place = true;
            window.placed = Some(placed);
        }
    });
    if apply_open.is_none() && !apply_place {
        return;
    }
    // SAFETY: hwnd belongs to this process. The IME context is released before return.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return;
        }
        if let Some(open) = apply_open {
            if ImmGetOpenStatus(himc).as_bool() != open {
                let _ = ImmSetOpenStatus(himc, open);
            }
        }
        if apply_place {
            let (x, y, _w, h) = placed;
            let form = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: POINT { x, y: y + h.max(0) },
                rcArea: RECT::default(),
            };
            let _ = ImmSetCompositionWindow(himc, &form);
            let candidate = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_CANDIDATEPOS,
                ptCurrentPos: POINT { x, y: y + h.max(0) },
                rcArea: RECT::default(),
            };
            let _ = ImmSetCandidateWindow(himc, &candidate);
        }
        let _ = ImmReleaseContext(hwnd, himc);
    }
}

fn client_cursor(
    cursor: (i32, i32, i32, i32),
    scale: f32,
    origin: (i32, i32),
) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = cursor;
    (
        ((x + origin.0) as f32 * scale).round() as i32,
        ((y + origin.1) as f32 * scale).round() as i32,
        (w as f32 * scale).round() as i32,
        (h as f32 * scale).round() as i32,
    )
}

fn composition_string(hwnd: HWND, kind: IME_COMPOSITION_STRING) -> Option<String> {
    // SAFETY: hwnd belongs to this process. The IME context is released before return.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return None;
        }
        let bytes = ImmGetCompositionStringW(himc, kind, None, 0);
        let text = read_ime_bytes(himc, kind, bytes);
        let _ = ImmReleaseContext(hwnd, himc);
        text
    }
}

fn read_ime_bytes(himc: HIMC, kind: IME_COMPOSITION_STRING, bytes: i32) -> Option<String> {
    if bytes == 0 {
        return Some(String::new());
    }
    if bytes < 0 || bytes > MAX_IME_BYTES || bytes % 2 != 0 {
        eprintln!("[wawona-windows-host] ime read rejected bytes={bytes}");
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize) / 2];
    // SAFETY: buf is sized for the checked byte count. himc stays valid for this call.
    let wrote = unsafe {
        ImmGetCompositionStringW(himc, kind, Some(buf.as_mut_ptr().cast()), bytes as u32)
    };
    if wrote < 0 || wrote > bytes || wrote % 2 != 0 {
        eprintln!("[wawona-windows-host] ime read rejected wrote={wrote}");
        return None;
    }
    buf.truncate((wrote as usize) / 2);
    decode_utf16(&buf)
}

fn decode_utf16(units: &[u16]) -> Option<String> {
    let mut out = String::new();
    let mut iter = units.iter().copied();
    while let Some(unit) = iter.next() {
        if (0xD800..=0xDBFF).contains(&unit) {
            let Some(low) = iter.next() else {
                eprintln!("[wawona-windows-host] ime utf16 unpaired high surrogate");
                return None;
            };
            if !(0xDC00..=0xDFFF).contains(&low) {
                eprintln!("[wawona-windows-host] ime utf16 malformed pair");
                return None;
            }
            let scalar = 0x10000 + (((unit as u32) - 0xD800) << 10) + ((low as u32) - 0xDC00);
            out.push(char::from_u32(scalar)?);
        } else if (0xDC00..=0xDFFF).contains(&unit) {
            eprintln!("[wawona-windows-host] ime utf16 unpaired low surrogate");
            return None;
        } else if let Some(ch) = char::from_u32(unit as u32) {
            out.push(ch);
        } else {
            return None;
        }
    }
    Some(out)
}

fn take_utf16(window: &mut WindowIme, unit: u16) -> Option<String> {
    if (0xD800..=0xDBFF).contains(&unit) {
        window.high_surrogate = Some(unit);
        return None;
    }
    if (0xDC00..=0xDFFF).contains(&unit) {
        let high = window.high_surrogate.take()?;
        return decode_utf16(&[high, unit]);
    }
    window.high_surrogate = None;
    if unit < 0x20 || unit == 0x7F {
        return None;
    }
    decode_utf16(&[unit])
}

fn composition_cursor(hwnd: HWND, text: &str) -> i32 {
    // SAFETY: hwnd belongs to this process. The IME context is released before return.
    let units = unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return text.len() as i32;
        }
        let pos = ImmGetCompositionStringW(himc, GCS_CURSORPOS, None, 0);
        let _ = ImmReleaseContext(hwnd, himc);
        pos
    };
    if units < 0 {
        return text.len() as i32;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let take = (units as usize).min(wide.len());
    decode_utf16(&wide[..take])
        .map(|prefix| prefix.len() as i32)
        .unwrap_or(text.len() as i32)
}

fn active_target(hwnd: HWND) -> Option<(u64, u64)> {
    let state = state().lock().ok()?;
    let focus = state.focus.as_ref()?;
    if focus.hwnd != hwnd.0 as isize {
        return None;
    }
    Some((focus.surface, focus.generation))
}

/// The surface an attached window that is not a desktop host window (the
/// embedded presenter) was last focused for.
fn attached_surface(hwnd: HWND) -> Option<u64> {
    state()
        .lock()
        .ok()?
        .windows
        .get(&(hwnd.0 as isize))
        .map(|window| window.surface)
}

fn window_generation(hwnd: HWND) -> u64 {
    state()
        .lock()
        .ok()
        .and_then(|state| {
            state
                .windows
                .get(&(hwnd.0 as isize))
                .map(|window| window.generation)
        })
        .unwrap_or(0)
}

fn with_window(hwnd: HWND, f: impl FnOnce(&mut WindowIme)) {
    if let Ok(mut state) = state().lock() {
        let window = state.windows.entry(hwnd.0 as isize).or_default();
        f(window);
    }
}

fn text_event(
    surface: u64,
    generation: u64,
    text: String,
    preedit: bool,
    cancel: bool,
    cursor_begin: i32,
    cursor_end: i32,
) -> HostInput {
    HostInput::Text {
        surface,
        generation,
        text,
        preedit,
        cancel,
        cursor_begin,
        cursor_end,
    }
}

fn is_modifier(vk: u32) -> bool {
    matches!(
        vk,
        VK_SHIFT
            | VK_CONTROL
            | VK_MENU
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_LMENU
            | VK_RMENU
    )
}

fn is_global_shortcut(vk: u32) -> bool {
    vk == VK_LWIN || vk == VK_RWIN
}

fn log_meta(kind: &str, chars: usize) {
    eprintln!("[wawona-windows-host] ime {kind} chars={chars}");
}

#[cfg(test)]
mod tests {
    use super::{decode_utf16, take_utf16, WindowIme};

    #[test]
    fn utf16_decodes_bmp_and_surrogate_pair() {
        assert_eq!(decode_utf16(&[0x306B, 0x3042]).as_deref(), Some("にあ"));
        assert_eq!(decode_utf16(&[0xD842, 0xDFB7]).as_deref(), Some("𠮷"));
    }

    #[test]
    fn utf16_rejects_unpaired_and_malformed_surrogates() {
        assert_eq!(decode_utf16(&[0xD842]), None);
        assert_eq!(decode_utf16(&[0xDFB7]), None);
        assert_eq!(decode_utf16(&[0xD842, 0x306B]), None);
    }

    #[test]
    fn char_path_holds_high_surrogate_until_pair() {
        let mut window = WindowIme::default();
        assert_eq!(take_utf16(&mut window, 0xD842), None);
        assert_eq!(take_utf16(&mut window, 0xDFB7).as_deref(), Some("𠮷"));
    }
}
