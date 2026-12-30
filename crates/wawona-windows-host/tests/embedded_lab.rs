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
use std::time::{Duration, Instant};
use wawona_windows_host::embed::{Area, Embedded, Present, Retirement, Session, Unavailable};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, TranslateMessage, MSG,
    PM_REMOVE, WINDOW_EX_STYLE, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows_core::w;

const DISPLAY: &str = "wayland-embed-lab";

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

/// The embedder's own message loop. The presenter adds none.
fn pump_until(timeout: Duration, done: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        let mut msg = MSG::default();
        // SAFETY: standard message pump on the thread that owns the windows.
        unsafe {
            while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
        }
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    done()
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
        .spawn()
        .unwrap_or_else(|err| panic!("lab client: {err}"))
}

fn area(x: i32, y: i32, width: u32, height: u32) -> Area {
    Area::new(x, y, width, height).unwrap_or_else(|err| panic!("{err}"))
}

#[test]
#[ignore = "lab: native Windows desktop session"]
fn embedded_presenter_lifecycle_on_windows() {
    if std::env::var_os("WAWONA_XKB_DATAROOT").is_none() {
        let xkb = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../third_party/xkb");
        std::env::set_var("WAWONA_XKB_DATAROOT", xkb);
    }
    let runtime = std::env::temp_dir().join(format!("wawona-embed-lab-{}", std::process::id()));

    // Refusals before anything is created.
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

    // A real Wayland client draws into the embedded area.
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
    let _ = lab.wait();

    // The slot was released: a new presenter opens, and dropping it closes it.
    let parent = top_level();
    let again = Embedded::open(parent, area(0, 0, 200, 100), session(&runtime))
        .unwrap_or_else(|err| panic!("reopen: {err}"));
    drop(again);
    // SAFETY: the parent belongs to this thread.
    unsafe {
        let _ = DestroyWindow(parent);
    }
    let _ = std::fs::remove_dir_all(&runtime);
}
