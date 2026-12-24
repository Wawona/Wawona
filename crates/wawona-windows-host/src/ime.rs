//! Win32 IMM composition for the focused Wayland text-input surface.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    ImmAssociateContextEx, ImmGetCompositionStringW, ImmGetContext, ImmGetOpenStatus, ImmNotifyIME,
    ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow, ImmSetOpenStatus,
    CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, GCS_COMPSTR,
    GCS_CURSORPOS, GCS_RESULTSTR, HIMC, IACE_DEFAULT, NI_COMPOSITIONSTR,
};

use crate::input::HostInput;

const VK_PROCESSKEY: u32 = 0xE5;

static COMPOSING: AtomicBool = AtomicBool::new(false);
static COMMITTED: AtomicBool = AtomicBool::new(false);
static CONSUMED: AtomicBool = AtomicBool::new(false);
static LAST_CURSOR_X: AtomicI32 = AtomicI32::new(i32::MIN);
static LAST_CURSOR_Y: AtomicI32 = AtomicI32::new(i32::MIN);

pub fn composing() -> bool {
    COMPOSING.load(Ordering::SeqCst)
}

pub fn consumed_key(released: bool) -> bool {
    let consumed = CONSUMED.load(Ordering::SeqCst) || composing();
    if released {
        CONSUMED.store(false, Ordering::SeqCst);
    }
    consumed
}

fn note_ime() {
    CONSUMED.store(true, Ordering::SeqCst);
}

pub fn process_key(vk: u32) -> bool {
    vk == VK_PROCESSKEY
}

pub fn attach(hwnd: HWND) {
    // SAFETY: hwnd belongs to this UI thread. Default IME context is process-owned.
    unsafe {
        let _ = ImmAssociateContextEx(hwnd, HIMC::default(), IACE_DEFAULT);
        let himc = ImmGetContext(hwnd);
        eprintln!(
            "[wawona-windows-host] ime attach hwnd={} himc={}",
            hwnd.0 as isize, himc.0 as isize
        );
        if !himc.is_invalid() {
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
}

pub fn start() {
    COMPOSING.store(true, Ordering::SeqCst);
    COMMITTED.store(false, Ordering::SeqCst);
    note_ime();
}

pub fn composition(hwnd: HWND, lparam: LPARAM) -> Option<HostInput> {
    let surface = crate::desktop::surface_id(hwnd)?;
    let flags = lparam.0 as u32;
    let commit = flags & GCS_RESULTSTR.0 != 0;
    let preedit = flags & GCS_COMPSTR.0 != 0;
    note_ime();
    if commit {
        let text = composition_string(hwnd, GCS_RESULTSTR).unwrap_or_default();
        COMPOSING.store(false, Ordering::SeqCst);
        COMMITTED.store(true, Ordering::SeqCst);
        if text.is_empty() {
            log_ime("cancel", "");
            return Some(HostInput::Text {
                surface,
                text: String::new(),
                preedit: false,
                cancel: true,
                cursor_begin: 0,
                cursor_end: 0,
            });
        }
        log_ime("commit", &text);
        return Some(HostInput::Text {
            surface,
            text,
            preedit: false,
            cancel: false,
            cursor_begin: 0,
            cursor_end: 0,
        });
    }
    if preedit {
        let text = composition_string(hwnd, GCS_COMPSTR).unwrap_or_default();
        let cursor = composition_cursor(hwnd, &text);
        COMPOSING.store(!text.is_empty(), Ordering::SeqCst);
        log_ime("preedit", &text);
        return Some(HostInput::Text {
            surface,
            text,
            preedit: true,
            cancel: false,
            cursor_begin: cursor,
            cursor_end: cursor,
        });
    }
    None
}

pub fn end(hwnd: HWND) -> Option<HostInput> {
    let surface = crate::desktop::surface_id(hwnd)?;
    note_ime();
    let was_composing = COMPOSING.swap(false, Ordering::SeqCst);
    let committed = COMMITTED.swap(false, Ordering::SeqCst);
    if was_composing && !committed {
        log_ime("cancel", "");
        return Some(HostInput::Text {
            surface,
            text: String::new(),
            preedit: false,
            cancel: true,
            cursor_begin: 0,
            cursor_end: 0,
        });
    }
    if committed {
        return Some(HostInput::Text {
            surface,
            text: String::new(),
            preedit: true,
            cancel: false,
            cursor_begin: 0,
            cursor_end: 0,
        });
    }
    None
}

pub fn cancel(hwnd: HWND) -> Option<HostInput> {
    let surface = crate::desktop::surface_id(hwnd)?;
    // SAFETY: hwnd belongs to this process. The IME context is released before return.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if !himc.is_invalid() {
            let _ = ImmNotifyIME(himc, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
    note_ime();
    let was_composing = COMPOSING.swap(false, Ordering::SeqCst);
    COMMITTED.store(false, Ordering::SeqCst);
    if was_composing {
        log_ime("cancel", "");
        Some(HostInput::Text {
            surface,
            text: String::new(),
            preedit: false,
            cancel: true,
            cursor_begin: 0,
            cursor_end: 0,
        })
    } else {
        None
    }
}

pub fn take_char_commit(hwnd: HWND, unit: u16) -> Option<HostInput> {
    note_ime();
    if COMMITTED.swap(false, Ordering::SeqCst) {
        return None;
    }
    let surface = crate::desktop::surface_id(hwnd)?;
    let text = String::from_utf16_lossy(&[unit]);
    if text.is_empty() || text.chars().all(char::is_control) {
        return None;
    }
    COMPOSING.store(false, Ordering::SeqCst);
    log_ime("commit", &text);
    Some(HostInput::Text {
        surface,
        text,
        preedit: false,
        cancel: false,
        cursor_begin: 0,
        cursor_end: 0,
    })
}

pub fn sync_focus(hwnd: HWND, enabled: bool, hidden: bool, cursor: (i32, i32, i32, i32)) {
    // SAFETY: hwnd belongs to this process. The IME context is released before return.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return;
        }
        let want_open = enabled && !hidden;
        if ImmGetOpenStatus(himc).as_bool() != want_open {
            let _ = ImmSetOpenStatus(himc, want_open);
        }
        if want_open {
            let (x, y, w, h) = cursor;
            if LAST_CURSOR_X.swap(x, Ordering::SeqCst) != x
                || LAST_CURSOR_Y.swap(y, Ordering::SeqCst) != y
            {
                eprintln!("[wawona-windows-host] ime cursor rect={x},{y},{w},{h}");
            }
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

fn composition_string(
    hwnd: HWND,
    kind: windows::Win32::UI::Input::Ime::IME_COMPOSITION_STRING,
) -> Option<String> {
    // SAFETY: hwnd belongs to this process. The IME context is released before return.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return None;
        }
        let bytes = ImmGetCompositionStringW(himc, kind, None, 0);
        let text = if bytes > 0 {
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
            let _ =
                ImmGetCompositionStringW(himc, kind, Some(buf.as_mut_ptr().cast()), bytes as u32);
            String::from_utf16_lossy(&buf)
        } else {
            String::new()
        };
        let _ = ImmReleaseContext(hwnd, himc);
        Some(text)
    }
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
    String::from_utf16_lossy(&wide[..take]).len() as i32
}

fn log_ime(kind: &str, text: &str) {
    let codes: Vec<String> = text
        .chars()
        .map(|ch| format!("U+{:04X}", ch as u32))
        .collect();
    eprintln!(
        "[wawona-windows-host] ime {kind} chars={} codes={}",
        text.chars().count(),
        codes.join(",")
    );
}
