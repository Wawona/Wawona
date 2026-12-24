//! Windows clipboard bridge for the Smithay host.
//!
//! The listener window owns clipboard writes. Updates arrive through
//! `WM_CLIPBOARDUPDATE`. The host does not open the clipboard on every frame.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;

use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardOwner, GetClipboardSequenceNumber, OpenClipboard, RemoveClipboardFormatListener,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, HWND_MESSAGE, WINDOW_EX_STYLE,
    WNDCLASSW, WS_OVERLAPPED,
};

const WM_CLIPBOARDUPDATE: u32 = 0x031D;
const MAX_CLIPBOARD_BYTES: usize = 8 * 1024 * 1024;

static LISTENER: AtomicIsize = AtomicIsize::new(0);
static UPDATE_PENDING: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<BridgeState> = Mutex::new(BridgeState::new());

#[derive(Clone)]
struct PendingWrite {
    text: String,
    sequence: u32,
}

struct BridgeState {
    started: bool,
    seen_sequence: u32,
    pending_write: Option<PendingWrite>,
    offer_on_focus: bool,
    was_focused: bool,
}

impl BridgeState {
    const fn new() -> Self {
        Self {
            started: false,
            seen_sequence: 0,
            pending_write: None,
            offer_on_focus: false,
            was_focused: false,
        }
    }
}

pub fn start() {
    if listener_hwnd().is_some() {
        return;
    }
    // SAFETY: the listener window is created on the host UI thread before the message loop.
    unsafe {
        if create_listener().is_err() {
            eprintln!("[wawona-windows-host] clipboard listener unavailable");
            return;
        }
    }
    if let Ok(mut state) = STATE.lock() {
        state.started = true;
        state.seen_sequence = unsafe { GetClipboardSequenceNumber() };
        state.offer_on_focus = false;
        state.pending_write = None;
    }
}

pub fn stop() {
    let hwnd = listener_hwnd();
    if let Some(hwnd) = hwnd {
        // SAFETY: this window was created by start() on this thread.
        unsafe {
            let _ = RemoveClipboardFormatListener(hwnd);
            let _ = DestroyWindow(hwnd);
        }
    }
    LISTENER.store(0, Ordering::SeqCst);
    UPDATE_PENDING.store(false, Ordering::SeqCst);
}

pub fn sync(core: &wawona::WawonaCore, client_focused: bool) {
    let Some(hwnd) = listener_hwnd() else {
        return;
    };
    let Ok(mut state) = STATE.lock() else {
        return;
    };
    if !state.started {
        return;
    }

    if let Some(text) = core.poll_clipboard_text() {
        if text_within_bound(&text) {
            state.pending_write = Some(PendingWrite {
                text,
                sequence: unsafe { GetClipboardSequenceNumber() },
            });
        }
    }

    // A newer external selection wins over a client copy that is still waiting
    // for the clipboard, including after focus or ownership changed.
    if let Some(pending) = state.pending_write.as_ref() {
        let sequence = unsafe { GetClipboardSequenceNumber() };
        if sequence != pending.sequence && !owner_is(hwnd) {
            state.pending_write = None;
        }
    }

    let gained_focus = client_focused && !state.was_focused;
    state.was_focused = client_focused;
    let notified = UPDATE_PENDING.swap(false, Ordering::SeqCst);
    let external_changed = notified || state.offer_on_focus || gained_focus;

    if external_changed {
        let sequence = unsafe { GetClipboardSequenceNumber() };
        if !owner_is(hwnd) && client_focused && sequence != state.seen_sequence {
            state.pending_write = None;
        }
    }

    if client_focused {
        if let Some(pending) = state.pending_write.clone() {
            match write_text(hwnd, &pending.text) {
                WriteResult::Written => {
                    state.pending_write = None;
                    state.seen_sequence = unsafe { GetClipboardSequenceNumber() };
                    state.offer_on_focus = false;
                }
                WriteResult::Busy => {}
                WriteResult::Failed => {
                    eprintln!("[wawona-windows-host] clipboard write failed");
                    state.pending_write = None;
                }
            }
        }
    }

    if !external_changed {
        return;
    }
    let sequence = unsafe { GetClipboardSequenceNumber() };
    if owner_is(hwnd) {
        state.seen_sequence = sequence;
        state.offer_on_focus = false;
        return;
    }
    if !client_focused {
        state.offer_on_focus = true;
        return;
    }
    if sequence == state.seen_sequence && !gained_focus && !state.offer_on_focus {
        return;
    }
    match read_text(hwnd) {
        ReadResult::Text(text) => {
            state.seen_sequence = sequence;
            state.offer_on_focus = false;
            drop(state);
            core.set_clipboard_text(text);
        }
        ReadResult::Unsupported => {
            state.seen_sequence = sequence;
            state.offer_on_focus = false;
            drop(state);
            core.clear_clipboard_text();
        }
        ReadResult::Busy => {
            UPDATE_PENDING.store(true, Ordering::SeqCst);
        }
    }
}

fn text_within_bound(text: &str) -> bool {
    let bytes = text
        .encode_utf16()
        .count()
        .saturating_add(1)
        .saturating_mul(2);
    bytes > 0 && bytes <= MAX_CLIPBOARD_BYTES
}

fn listener_hwnd() -> Option<HWND> {
    let raw = LISTENER.load(Ordering::SeqCst);
    if raw == 0 {
        None
    } else {
        Some(HWND(raw as *mut _))
    }
}

fn owner_is(hwnd: HWND) -> bool {
    // SAFETY: GetClipboardOwner does not open the clipboard.
    unsafe { GetClipboardOwner().ok() == Some(hwnd) }
}

enum WriteResult {
    Written,
    Busy,
    Failed,
}

enum ReadResult {
    Text(String),
    Unsupported,
    Busy,
}

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: this guard is created only after OpenClipboard succeeds.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct GlobalMem(HGLOBAL);

impl GlobalMem {
    fn release(mut self) -> HGLOBAL {
        let handle = self.0;
        self.0 = HGLOBAL(std::ptr::null_mut());
        handle
    }
}

struct GlobalLockGuard(HGLOBAL);

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        // SAFETY: this guard is created only after GlobalLock succeeds.
        unsafe {
            let _ = GlobalUnlock(self.0);
        }
    }
}

impl Drop for GlobalMem {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            // SAFETY: this allocation has not been transferred to the clipboard.
            unsafe {
                let _ = GlobalFree(Some(self.0));
            }
        }
    }
}

fn write_text(hwnd: HWND, text: &str) -> WriteResult {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len().saturating_mul(2);
    if bytes == 0 || bytes > MAX_CLIPBOARD_BYTES {
        return WriteResult::Failed;
    }
    // SAFETY: allocation, lock, and copy stay within the allocated UTF-16 buffer.
    let memory = unsafe {
        let Ok(handle) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            return WriteResult::Failed;
        };
        let memory = GlobalMem(handle);
        let ptr = GlobalLock(handle) as *mut u16;
        if ptr.is_null() {
            return WriteResult::Failed;
        }
        let _lock = GlobalLockGuard(handle);
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        drop(_lock);
        memory
    };

    // SAFETY: the clipboard is closed by ClipboardGuard on every path.
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return WriteResult::Busy;
        }
        let _guard = ClipboardGuard;
        if EmptyClipboard().is_err() {
            return WriteResult::Failed;
        }
        let handle = memory.release();
        match SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(handle.0))) {
            Ok(_) => WriteResult::Written,
            Err(_) => {
                let _ = GlobalFree(Some(handle));
                WriteResult::Failed
            }
        }
    }
}

fn read_text(hwnd: HWND) -> ReadResult {
    // SAFETY: the clipboard is closed by ClipboardGuard, and the data handle stays owned by the system.
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return ReadResult::Busy;
        }
        let _guard = ClipboardGuard;
        let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) else {
            return ReadResult::Unsupported;
        };
        let global = HGLOBAL(handle.0);
        let size = GlobalSize(global);
        if size < 2 || size > MAX_CLIPBOARD_BYTES || size % 2 != 0 {
            return ReadResult::Unsupported;
        }
        let ptr = GlobalLock(global) as *const u16;
        if ptr.is_null() {
            return ReadResult::Unsupported;
        }
        let _lock = GlobalLockGuard(global);
        let units = size / 2;
        let slice = std::slice::from_raw_parts(ptr, units);
        let text = decode_utf16_units(slice);
        drop(_lock);
        match text {
            Some(text) => ReadResult::Text(text),
            None => ReadResult::Unsupported,
        }
    }
}

fn decode_utf16_units(units: &[u16]) -> Option<String> {
    let end = units.iter().position(|unit| *unit == 0)?;
    String::from_utf16(&units[..end]).ok()
}

unsafe fn create_listener() -> windows::core::Result<()> {
    let instance = GetModuleHandleW(None)?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(listener_proc),
        hInstance: instance.into(),
        lpszClassName: w!("WawonaClipboardListener"),
        ..Default::default()
    };
    let _ = RegisterClassW(&class);
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE::default(),
        w!("WawonaClipboardListener"),
        w!("Wawona clipboard"),
        WS_OVERLAPPED,
        0,
        0,
        0,
        0,
        Some(HWND_MESSAGE),
        None,
        Some(instance.into()),
        None,
    )?;
    if let Err(err) = AddClipboardFormatListener(hwnd) {
        let _ = DestroyWindow(hwnd);
        return Err(err);
    }
    LISTENER.store(hwnd.0 as isize, Ordering::SeqCst);
    Ok(())
}

unsafe extern "system" fn listener_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        UPDATE_PENDING.store(true, Ordering::SeqCst);
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::decode_utf16_units;

    #[test]
    fn decode_requires_nul_inside_allocation() {
        assert_eq!(decode_utf16_units(&[b'A' as u16, b'B' as u16]), None);
        assert_eq!(
            decode_utf16_units(&[b'A' as u16, 0, b'Z' as u16]),
            Some("A".into())
        );
    }

    #[test]
    fn decode_rejects_unpaired_surrogate() {
        assert_eq!(decode_utf16_units(&[0xD800, 0]), None);
    }

    #[test]
    fn decode_keeps_unicode() {
        let mut units: Vec<u16> = "cafe\u{0301}".encode_utf16().collect();
        units.push(0);
        assert_eq!(decode_utf16_units(&units).as_deref(), Some("cafe\u{0301}"));
    }

    #[test]
    fn pending_text_stays_inside_the_clipboard_bound() {
        assert!(super::text_within_bound("fixture"));
        let huge = "a".repeat(super::MAX_CLIPBOARD_BYTES);
        assert!(!super::text_within_bound(&huge));
    }
}
