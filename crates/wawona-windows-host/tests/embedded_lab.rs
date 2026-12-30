//! Native Windows lab test for the embedded presenter. It is ignored by
//! default: it needs an interactive desktop, opens real windows, starts a
//! Smithay core and runs the lab Wayland client. Run it on Windows with
//!
//!   cargo test -p wawona-windows-host --test embedded_lab -- --ignored --nocapture --test-threads=1
//!
//! A cross-build of this file is not runtime proof.
#![cfg(windows)]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wawona_windows_host::embed::{Area, Embedded, Present, Retirement, Session, Unavailable};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, SendMessageW,
    SetForegroundWindow, TranslateMessage, MSG, PM_REMOVE, WINDOW_EX_STYLE, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WS_CLIPCHILDREN,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows_core::w;

const DISPLAY: &str = "wayland-embed-lab";
/// What the lab client copies on KEY_C (WAWONA_CLIENT_CLIPBOARD).
const CLIENT_COPY: &str = "wawona-lab-copy";

fn top_level() -> HWND {
    // SAFETY: a stock STATIC top-level window owned by the test thread.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Wawona embedded lab"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
            100,
            100,
            640,
            480,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap_or_else(|err| panic!("parent window: {err}"))
}

/// How long the embedder's queue may stay non-empty, or one wait may run
/// past its limit. A presenter that keeps the queue full starves the
/// embedder's input and paint (posted messages come first); a window
/// procedure that blocks stalls the embedder. On a615a66c the presenter's
/// per-frame wakes kept this queue full for minutes at a time.
const QUEUE_BUSY_LIMIT: Duration = Duration::from_secs(2);

/// The embedder's own message loop. The presenter adds none. It checks its
/// condition and deadline after every message, and fails the lab if the
/// queue never empties or a message blocks.
fn pump_until(timeout: Duration, done: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    loop {
        let busy_since = Instant::now();
        let mut msg = MSG::default();
        // SAFETY: standard message pump on the thread that owns the windows.
        unsafe {
            while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
                let busy = busy_since.elapsed();
                assert!(
                    busy < QUEUE_BUSY_LIMIT,
                    "the queue stayed non-empty or a message blocked for {busy:?} in phase {} (last message {:#x})",
                    phase_name(),
                    msg.message
                );
                if started.elapsed() >= timeout || done() {
                    break;
                }
            }
        }
        if done() {
            return true;
        }
        if started.elapsed() >= timeout {
            let over = started.elapsed().saturating_sub(timeout);
            assert!(
                over < QUEUE_BUSY_LIMIT,
                "a {timeout:?} wait overran by {over:?} in phase {}",
                phase_name()
            );
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The phase the lab is in, printed when it starts and read by the watchdog.
static PHASE: Mutex<(&'static str, Option<Instant>)> = Mutex::new(("start", None));
/// Set when the test body returns, so the watchdog stops.
static FINISHED: AtomicBool = AtomicBool::new(false);
/// The whole lab ends inside this, well before the job's 60 minute timeout.
/// On a615a66c the first presenter alone took about 11.5 minutes on the
/// Windows runner, with multi-minute gaps between steps, so the limit is
/// generous.
const LAB_LIMIT: Duration = Duration::from_mins(45);
/// One phase ends inside this. The longest gap between logged steps on
/// a615a66c before the IME phase was under 5 minutes; the IME phase then
/// sat about 23 minutes before its click was processed.
const PHASE_LIMIT: Duration = Duration::from_mins(10);

fn phase(name: &'static str) {
    eprintln!("lab phase: {name}");
    if let Ok(mut current) = PHASE.lock() {
        *current = (name, Some(Instant::now()));
    }
}

fn phase_name() -> &'static str {
    PHASE.lock().map_or("unknown", |current| current.0)
}

fn start_watchdog() {
    let started = Instant::now();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if FINISHED.load(Ordering::SeqCst) {
            return;
        }
        let (name, since) = match PHASE.lock() {
            Ok(current) => *current,
            Err(_) => ("unknown", None),
        };
        let phase_age = since.map_or(Duration::ZERO, |t| t.elapsed());
        if started.elapsed() > LAB_LIMIT || phase_age > PHASE_LIMIT {
            eprintln!(
                "lab watchdog: stuck in phase {} for {:.0} s (lab running {:.0} s); aborting",
                name,
                phase_age.as_secs_f64(),
                started.elapsed().as_secs_f64()
            );
            std::process::exit(101);
        }
    });
}

/// Wait for a killed or exited child, pumping messages meanwhile, for at most
/// `timeout`. A child that does not exit is reported and left behind rather
/// than hanging the lab.
fn wait_child(child: &mut Child, what: &str, timeout: Duration) {
    let child = std::cell::RefCell::new(child);
    let done = pump_until(timeout, || {
        matches!(child.borrow_mut().try_wait(), Ok(Some(_)))
    });
    if !done {
        eprintln!("lab: {what} did not exit within {timeout:?}");
        let _ = child.borrow_mut().kill();
    }
}

fn session(runtime: &std::path::Path) -> Session {
    Session {
        display: DISPLAY.into(),
        runtime: runtime.to_path_buf(),
        present: Present::Auto,
        dpi: 96,
    }
}

fn client(runtime: &std::path::Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_wawona-wayland-client"))
        .env("XDG_RUNTIME_DIR", runtime)
        .env("WAYLAND_DISPLAY", DISPLAY)
        .env("WAWONA_CLIENT_STATUS", status_path(runtime))
        .env("WAWONA_CLIENT_CLIPBOARD", CLIENT_COPY)
        .spawn()
        .unwrap_or_else(|err| panic!("lab client: {err}"))
}

fn status_path(runtime: &std::path::Path) -> PathBuf {
    runtime.join("lab-client-status.txt")
}

/// A field of the lab client's status file (pointer=, key=, ...).
fn status(runtime: &std::path::Path, field: &str) -> Option<u32> {
    let body = std::fs::read_to_string(status_path(runtime)).ok()?;
    body.lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix('='))
        .and_then(|value| value.parse().ok())
}

/// A text field of the lab client's status file (pasted=).
fn status_text(runtime: &std::path::Path, field: &str) -> Option<String> {
    let body = std::fs::read_to_string(status_path(runtime)).ok()?;
    body.lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix('='))
        .map(str::to_string)
}

/// Put text on the Windows clipboard, owned by owner. False while another
/// window has the clipboard open; the caller retries.
fn set_clipboard(owner: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the copy stays inside the allocation, the clipboard is closed on
    // every path after it opened, and the system owns the memory once
    // SetClipboardData succeeds.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else {
            return false;
        };
        let ptr = GlobalLock(memory).cast::<u16>();
        if ptr.is_null() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(memory);
        if OpenClipboard(Some(owner)).is_err() {
            let _ = GlobalFree(Some(memory));
            return false;
        }
        let set = EmptyClipboard().is_ok()
            && SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0))).is_ok();
        let _ = CloseClipboard();
        if !set {
            let _ = GlobalFree(Some(memory));
        }
        set
    }
}

/// The Windows clipboard's text, or None while it is busy or holds no text.
fn clipboard_text(owner: HWND) -> Option<String> {
    // SAFETY: the clipboard is closed before return, and the read stays inside
    // the global allocation the system owns.
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return None;
        }
        let text = GetClipboardData(CF_UNICODETEXT.0.into())
            .ok()
            .and_then(|handle| {
                let global = HGLOBAL(handle.0);
                let units = GlobalSize(global) / 2;
                let ptr = GlobalLock(global).cast::<u16>().cast_const();
                if ptr.is_null() {
                    return None;
                }
                let wide = std::slice::from_raw_parts(ptr, units);
                let end = wide.iter().position(|unit| *unit == 0).unwrap_or(units);
                let text = String::from_utf16(&wide[..end]).ok();
                let _ = GlobalUnlock(global);
                text
            });
        let _ = CloseClipboard();
        text
    }
}

fn send(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) {
    // SAFETY: hwnd is the presenter child, on this thread.
    unsafe {
        SendMessageW(hwnd, msg, Some(WPARAM(wparam)), Some(LPARAM(lparam)));
    }
}

fn point(x: i32, y: i32) -> isize {
    ((y as u16 as isize) << 16) | (x as u16 as isize)
}

/// A key message lparam: repeat count 1, set-1 scan code, and for a release
/// the previous-state and transition bits.
fn key_lparam(scan: u32, release: bool) -> isize {
    let up = if release { (1u32 << 30) | (1 << 31) } else { 0 };
    ((scan << 16) | up | 0x1) as i32 as isize
}

fn focus() -> isize {
    // SAFETY: GetFocus reads this thread's focus window.
    unsafe { GetFocus().0 as isize }
}

fn capture() -> isize {
    // SAFETY: GetCapture reads this thread's capture window.
    unsafe { GetCapture().0 as isize }
}

fn area(x: i32, y: i32, width: u32, height: u32) -> Area {
    Area::new(x, y, width, height).unwrap_or_else(|err| panic!("{err}"))
}

fn text_client(runtime: &std::path::Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_wawona-wayland-text-client"))
        .env("XDG_RUNTIME_DIR", runtime)
        .env("WAYLAND_DISPLAY", DISPLAY)
        .env("WWN_TEXT_STATUS", runtime.join("text-client"))
        .spawn()
        .unwrap_or_else(|err| panic!("text client: {err}"))
}

/// A field of the text client's status file (enabled=, committed=, ...).
fn text_status(runtime: &std::path::Path, field: &str) -> Option<String> {
    let body = std::fs::read_to_string(runtime.join("text-client").join("status")).ok()?;
    body.lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix('='))
        .map(str::to_string)
}

fn text_count(runtime: &std::path::Path, field: &str) -> u32 {
    text_status(runtime, field)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

const WM_IME_CHAR: u32 = 0x0286;
const WM_CHAR: u32 = 0x0102;
const VK_PROCESSKEY: usize = 0xE5;

/// IME with the text-input lab client, which enables text-input when it
/// gets keyboard focus. No IME has to be installed: the steps send the
/// messages an IME produces and check what the client sees.
fn ime_steps(parent: HWND, embedded: &Embedded, runtime: &std::path::Path) {
    let mut client = text_client(runtime);
    phase("IME: text client presents");
    assert!(
        pump_until(Duration::from_secs(20), || embedded.stats().presented > 0),
        "the text client presented nothing: {:?}",
        embedded.stats()
    );
    let child = HWND(embedded.hwnd().unwrap_or(0) as *mut core::ffi::c_void);
    // SAFETY: the parent is this thread's top-level window.
    unsafe {
        let _ = SetForegroundWindow(parent);
    }
    let _ = pump_until(Duration::from_millis(200), || false);
    send(child, WM_MOUSEMOVE, 0, point(40, 30));
    send(child, WM_LBUTTONDOWN, 0x0001, point(40, 30));
    send(child, WM_LBUTTONUP, 0, point(40, 30));
    assert_eq!(focus(), child.0 as isize, "a click focuses the presenter");
    // The client's text-input enable reaches the presenter's IME context.
    assert!(
        pump_until(Duration::from_secs(10), || embedded
            .stats()
            .text_field
            .enabled),
        "the client's text field did not reach the presenter: {:?} client enabled={:?}",
        embedded.stats().text_field,
        text_status(runtime, "enabled")
    );
    phase("IME: commit");
    send(child, WM_IME_CHAR, 0x30A2, 1);
    assert!(
        pump_until(Duration::from_secs(5), || text_status(runtime, "committed")
            .as_deref()
            == Some("\u{30a2}")),
        "the IME character was not committed: {:?}",
        text_status(runtime, "committed")
    );
    phase("IME: process key");
    // A key the IME takes (VK_PROCESSKEY, then the real key's release) is not
    // sent; the next plain key is, and a plain WM_CHAR commits nothing.
    let downs = text_count(runtime, "key_downs");
    let ups = text_count(runtime, "key_ups");
    send(child, WM_KEYDOWN, VK_PROCESSKEY, key_lparam(0x1E, false));
    send(child, WM_KEYUP, 0x41, key_lparam(0x1E, true));
    send(child, WM_KEYDOWN, 0x42, key_lparam(0x30, false));
    send(child, WM_CHAR, usize::from(b'b'), 1);
    send(child, WM_KEYUP, 0x42, key_lparam(0x30, true));
    assert!(
        pump_until(Duration::from_secs(5), || text_count(runtime, "key_ups")
            > ups),
        "the plain key did not reach the client: {:?}",
        embedded.stats().input
    );
    assert_eq!(
        text_count(runtime, "key_downs"),
        downs + 1,
        "an IME key was sent"
    );
    assert_eq!(
        text_count(runtime, "key_ups"),
        ups + 1,
        "an IME key release was sent"
    );
    assert_eq!(text_count(runtime, "last_key"), 48, "KEY_B");
    assert_eq!(
        text_status(runtime, "committed").as_deref(),
        Some("\u{30a2}"),
        "a plain character was committed as text"
    );
    phase("IME: focus loss");
    // SAFETY: the parent is this thread's window.
    unsafe {
        let _ = SetFocus(Some(parent));
    }
    assert!(
        pump_until(Duration::from_secs(5), || !embedded
            .stats()
            .text_field
            .enabled),
        "focus loss left the text field applied"
    );
    eprintln!("ime input {:?}", embedded.stats().input);
    let _ = client.kill();
    wait_child(&mut client, "the text client", Duration::from_secs(10));
}

#[test]
#[ignore = "lab: native Windows desktop session"]
fn embedded_presenter_lifecycle_on_windows() {
    start_watchdog();
    lab_body();
    FINISHED.store(true, Ordering::SeqCst);
    eprintln!("lab phase: finished");
}

fn lab_body() {
    if std::env::var_os("WAWONA_XKB_DATAROOT").is_none() {
        let xkb = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../third_party/xkb");
        std::env::set_var("WAWONA_XKB_DATAROOT", xkb);
    }
    let runtime = std::env::temp_dir().join(format!("wawona-embed-lab-{}", std::process::id()));

    phase("refusals");
    let bogus = HWND(std::ptr::dangling_mut());
    assert_eq!(
        Embedded::open(bogus, area(0, 0, 10, 10), session(&runtime)).err(),
        Some(Unavailable::Parent)
    );
    let parent = top_level();
    let raw = parent.0 as isize;
    let runtime_for_thread = runtime.clone();
    let foreign = std::thread::spawn(move || {
        let parent = HWND(raw as *mut core::ffi::c_void);
        Embedded::open(parent, area(0, 0, 10, 10), session(&runtime_for_thread)).err()
    })
    .join()
    .unwrap_or_else(|_| panic!("foreign thread panicked"));
    assert_eq!(foreign, Some(Unavailable::ForeignThread));

    // A live presenter, then a second one in the same process is Busy.
    let mut embedded = Embedded::open(parent, area(10, 10, 320, 240), session(&runtime))
        .unwrap_or_else(|err| panic!("open: {err}"));
    assert!(embedded.hwnd().is_some());
    eprintln!("backend {:?}", embedded.stats().backend);
    assert!(matches!(
        Embedded::open(parent, area(0, 0, 10, 10), session(&runtime)),
        Err(Unavailable::Busy)
    ));

    phase("client presents");
    let mut lab = client(&runtime);
    assert!(
        pump_until(Duration::from_secs(20), || embedded.stats().presented > 0),
        "no frame presented: {:?}",
        embedded.stats()
    );

    // place configures the shown toplevel to the area's logical size.
    assert!(embedded.place(area(0, 0, 400, 300)).is_ok());
    assert!(
        pump_until(Duration::from_secs(10), || embedded.stats().last_size
            == Some((400, 300))),
        "the client did not follow the area: {:?}",
        embedded.stats()
    );

    phase("pointer and keyboard input");
    let child = HWND(embedded.hwnd().unwrap_or(0) as *mut core::ffi::c_void);
    assert_ne!(focus(), child.0 as isize, "open or place stole focus");
    // SAFETY: the parent is this thread's top-level window.
    unsafe {
        let _ = SetForegroundWindow(parent);
    }
    let _ = pump_until(Duration::from_millis(200), || false);
    send(child, WM_MOUSEMOVE, 0, point(40, 30));
    send(child, WM_LBUTTONDOWN, 0x0001, point(40, 30));
    assert_eq!(capture(), child.0 as isize, "a press captures the pointer");
    assert_eq!(focus(), child.0 as isize, "a click focuses the presenter");
    send(child, WM_LBUTTONUP, 0, point(40, 30));
    assert_ne!(
        capture(),
        child.0 as isize,
        "the last release frees capture"
    );
    assert!(
        pump_until(Duration::from_secs(5), || status(&runtime, "pointer")
            .is_some_and(|n| n >= 2)),
        "pointer input did not reach the client: {:?}",
        embedded.stats().input
    );
    // 'A' (VK 0x41, scan 0x1E) reaches the client as evdev KEY_A (30).
    send(child, WM_KEYDOWN, 0x41, key_lparam(0x1E, false));
    send(child, WM_KEYUP, 0x41, key_lparam(0x1E, true));
    assert!(
        pump_until(Duration::from_secs(5), || status(&runtime, "key")
            == Some(30)),
        "key input did not reach the client: {:?}",
        embedded.stats().input
    );
    phase("clipboard");
    // Clipboard, with the presenter focused. Windows text reaches the client
    // through WM_CLIPBOARDUPDATE...
    let paste = "wawona-lab-paste \u{e9}\u{4e16}";
    assert!(
        pump_until(Duration::from_secs(5), || set_clipboard(parent, paste)),
        "the Windows clipboard stayed busy"
    );
    assert!(
        pump_until(Duration::from_secs(10), || status_text(&runtime, "pasted")
            .as_deref()
            == Some(paste)),
        "Windows clipboard text did not reach the client: {:?}",
        status_text(&runtime, "pasted")
    );
    // ...and what the client copies (KEY_C, scan 0x2E) reaches Windows.
    send(child, WM_KEYDOWN, 0x43, key_lparam(0x2E, false));
    send(child, WM_KEYUP, 0x43, key_lparam(0x2E, true));
    assert!(
        pump_until(Duration::from_secs(10), || clipboard_text(parent)
            .as_deref()
            == Some(CLIENT_COPY)),
        "the client's copy did not reach the Windows clipboard: {:?} copied={:?}",
        clipboard_text(parent),
        status(&runtime, "copied")
    );
    phase("wheel and held input release");
    let mut center = POINT { x: 40, y: 30 };
    // SAFETY: child is a live window of this thread.
    unsafe {
        let _ = ClientToScreen(child, &raw mut center);
    }
    send(child, WM_MOUSEWHEEL, 120 << 16, point(center.x, center.y));
    // A held key and button are released when focus moves away.
    send(child, WM_KEYDOWN, 0x53, key_lparam(0x1F, false));
    send(child, WM_LBUTTONDOWN, 0x0001, point(40, 30));
    assert!(
        pump_until(Duration::from_secs(5), || {
            let input = embedded.stats().input;
            input.held_keys == 1 && input.held_buttons == 1
        }),
        "held state not seen: {:?}",
        embedded.stats().input
    );
    // SAFETY: the parent is this thread's window.
    unsafe {
        let _ = SetFocus(Some(parent));
    }
    assert!(
        pump_until(Duration::from_secs(5), || {
            let input = embedded.stats().input;
            input.held_keys == 0 && input.held_buttons == 0
        }),
        "focus loss did not release: {:?}",
        embedded.stats().input
    );
    send(child, WM_KEYUP, 0x53, key_lparam(0x1F, true));
    send(child, WM_LBUTTONUP, 0, point(40, 30));
    // Hiding gives focus back and releases; showing again does not take it.
    // SAFETY: as above.
    unsafe {
        let _ = SetFocus(Some(child));
    }
    send(child, WM_KEYDOWN, 0x44, key_lparam(0x20, false));
    assert!(
        pump_until(Duration::from_secs(5), || embedded.stats().input.held_keys
            == 1),
        "held key not seen: {:?}",
        embedded.stats().input
    );
    assert!(embedded.place(area(0, 0, 0, 0)).is_ok());
    assert_ne!(focus(), child.0 as isize, "a hidden presenter kept focus");
    assert!(
        pump_until(Duration::from_secs(5), || embedded.stats().input.held_keys
            == 0),
        "hide did not release: {:?}",
        embedded.stats().input
    );
    assert!(embedded.place(area(0, 0, 400, 300)).is_ok());
    assert_ne!(focus(), child.0 as isize, "place stole focus");
    eprintln!("input {:?}", embedded.stats().input);

    phase("parent destruction and close");
    // The parent goes first: the presenter retires and refuses further use.
    // SAFETY: the parent belongs to this thread.
    unsafe {
        let _ = DestroyWindow(parent);
    }
    let _ = pump_until(Duration::from_millis(200), || false);
    assert_eq!(embedded.retirement(), Some(Retirement::ParentDestroyed));
    assert_eq!(embedded.hwnd(), None);
    assert!(matches!(
        embedded.place(area(0, 0, 10, 10)),
        Err(Unavailable::Retired(Retirement::ParentDestroyed))
    ));
    let late = embedded.stats();
    let _ = pump_until(Duration::from_millis(200), || false);
    assert_eq!(
        embedded.stats().presented,
        late.presented,
        "a frame reached a retired presenter"
    );
    embedded.close();
    embedded.close();
    drop(embedded);
    let _ = lab.kill();
    wait_child(&mut lab, "the lab client", Duration::from_secs(10));

    phase("reopen");
    // The slot was released: a new presenter opens, and dropping it closes it.
    let parent = top_level();
    let again = Embedded::open(parent, area(0, 0, 320, 240), session(&runtime))
        .unwrap_or_else(|err| panic!("reopen: {err}"));
    phase("IME text input");
    ime_steps(parent, &again, &runtime);
    phase("final close");
    drop(again);
    // SAFETY: the parent belongs to this thread.
    unsafe {
        let _ = DestroyWindow(parent);
    }
    let _ = std::fs::remove_dir_all(&runtime);
}
