//! The Win32 side: one WS_CHILD | WS_CLIPSIBLINGS presenter window inside the
//! embedder's parent, drawn with the host's existing D3D11 and GDI present
//! code. It is created on the parent's thread and serviced by the parent's
//! existing message loop; there is no second loop. The compositor core runs
//! on its own thread (see core.rs) and wakes this window with one registered
//! message per batch of frames.

use super::core::{CoreThread, Waker};
use super::model::{
    next_generation, sort, Area, Change, Delivery, Lifecycle, Present, Retirement, Scale, Session,
    Slot, Unavailable,
};
use crate::frame::ShmFrame;
use crate::present::{is_device_lost, present_cpu, GpuDevice, GpuWindow, PresentKind};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsWindow, RegisterClassW, RegisterWindowMessageW, SetWindowLongPtrW, SetWindowPos,
    GWLP_USERDATA, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, WINDOW_EX_STYLE,
    WM_DESTROY, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
};
use windows_core::w;

/// One embedded compositor per process (see Unavailable::Busy).
static SLOT: Slot = Slot::new();
/// Serializes the process environment the core reads (XDG_RUNTIME_DIR, xkb)
/// and remembers the runtime this module set, so a restart may repoint it.
static ENVIRONMENT: Mutex<Option<PathBuf>> = Mutex::new(None);
static CLASS: OnceLock<bool> = OnceLock::new();
static WAKE: OnceLock<u32> = OnceLock::new();

/// What the presenter has done, for the embedder and the lab test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub presented: u64,
    pub superseded: u64,
    pub late: u64,
    pub last_size: Option<(u32, u32)>,
    pub backend: Option<&'static str>,
}

/// State shared by the Embedded handle and the window procedure. Both live on
/// the parent's UI thread, so Rc and RefCell are enough; every borrow is
/// short and never spans a call that can re-enter the window procedure.
struct Shared {
    hwnd: Cell<isize>,
    life: RefCell<Lifecycle>,
    frames: RefCell<Option<Receiver<Delivery<ShmFrame>>>>,
    waker: RefCell<Option<Waker>>,
    gpu: RefCell<Option<GpuDevice>>,
    target: RefCell<Option<GpuWindow>>,
    last: RefCell<Option<ShmFrame>>,
    stats: Cell<Stats>,
    /// Set when the window is gone, so the core is told to stop even if the
    /// embedder never calls close.
    core_stop: RefCell<Option<Box<dyn Fn()>>>,
}

/// A Wawona compositor presented inside an embedder's window.
///
/// Not Send: it must be used and dropped on the thread that opened it, the
/// thread that owns the parent window. Drop closes it.
pub struct Embedded {
    shared: Rc<Shared>,
    core: Option<CoreThread>,
    session: Session,
    scale: Scale,
    area: Area,
    wake_message: u32,
}

impl Embedded {
    /// Create the presenter in parent at area and start the session's core.
    pub fn open(parent: HWND, area: Area, session: Session) -> Result<Self, Unavailable> {
        let scale = session.check()?;
        check_parent(parent)?;
        let slot = SLOT.claim()?;
        prepare_environment(&session)?;
        let wake_message = wake_message()?;
        let hwnd = create_child(parent, area)?;
        let shared = Rc::new(Shared {
            hwnd: Cell::new(hwnd.0 as isize),
            life: RefCell::new(Lifecycle::new(next_generation())),
            frames: RefCell::new(None),
            waker: RefCell::new(None),
            gpu: RefCell::new(None),
            target: RefCell::new(None),
            last: RefCell::new(None),
            stats: Cell::new(Stats::default()),
            core_stop: RefCell::new(None),
        });
        attach(hwnd, &shared);
        let mut embedded = Self {
            shared,
            core: None,
            session: session.clone(),
            scale,
            area,
            wake_message,
        };
        // From here a failure closes the half-open presenter: Drop destroys the child.
        embedded.open_presenter(session.present)?;
        embedded.start_core(slot)?;
        Ok(embedded)
    }

    /// Move or resize the presenter. The shown toplevel is configured to the
    /// area's logical size; an empty area hides it.
    pub fn place(&mut self, area: Area) -> Result<(), Unavailable> {
        self.shared.life.borrow().check()?;
        let hwnd = self.live_hwnd()?;
        set_area(hwnd, area);
        self.area = area;
        if let Some(core) = self.core.as_ref() {
            let (width, height) = area.logical(self.scale);
            core.place(width, height, self.scale);
        }
        Ok(())
    }

    /// Apply a new session. Another display or runtime starts a new core
    /// generation; frames still in flight from the old one are dropped.
    pub fn update(&mut self, session: Session) -> Result<(), Unavailable> {
        self.shared.life.borrow().check()?;
        let scale = session.check()?;
        match self.session.change(&session) {
            Change::None => Ok(()),
            Change::Scale => {
                self.scale = scale;
                self.session = session;
                self.place(self.area)
            }
            Change::Presenter => {
                self.open_presenter(session.present)?;
                self.scale = scale;
                self.session = session;
                Ok(())
            }
            Change::Restart => {
                if let Some(mut old) = self.core.take() {
                    old.stop();
                }
                // The old core is gone. Any failure from here retires the
                // presenter with its reason; it never stays up without a core.
                let restarted = self.restart(session, scale);
                if let Err(why) = &restarted {
                    self.shared
                        .life
                        .borrow_mut()
                        .retire(Retirement::CoreStopped(why.to_string()));
                }
                restarted
            }
        }
    }

    fn restart(&mut self, session: Session, scale: Scale) -> Result<(), Unavailable> {
        // The old core thread freed the slot when it ended.
        let slot = SLOT.claim()?;
        prepare_environment(&session)?;
        self.shared.life.borrow_mut().restart(next_generation())?;
        if session.present != self.session.present {
            self.open_presenter(session.present)?;
        }
        self.scale = scale;
        self.session = session;
        self.start_core(slot)
    }

    /// The presenter's child window, while it exists.
    pub fn hwnd(&self) -> Option<isize> {
        Some(self.shared.hwnd.get()).filter(|hwnd| *hwnd != 0)
    }

    pub fn retirement(&self) -> Option<Retirement> {
        self.shared.life.borrow().retirement().cloned()
    }

    pub fn stats(&self) -> Stats {
        self.shared.stats.get()
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Stop the core, release the GPU objects and destroy the child.
    /// Idempotent; also safe after the parent destroyed the child.
    pub fn close(&mut self) {
        self.shared.life.borrow_mut().retire(Retirement::Closed);
        if let Some(mut core) = self.core.take() {
            core.stop();
        }
        if let Some(hwnd) = self.hwnd() {
            // SAFETY: the window is ours and still alive (WM_NCDESTROY clears hwnd).
            // No borrow of Shared is held across this call.
            unsafe {
                let _ = DestroyWindow(HWND(hwnd as *mut core::ffi::c_void));
            }
        }
        release(&self.shared);
    }

    fn live_hwnd(&self) -> Result<HWND, Unavailable> {
        self.hwnd()
            .map(|hwnd| HWND(hwnd as *mut core::ffi::c_void))
            .ok_or(Unavailable::Retired(Retirement::ParentDestroyed))
    }

    /// Replace the present path. DXGI allows one swap chain per window, so the
    /// old one is released first; until a new GPU target exists, frames go
    /// through GDI, which needs no setup.
    fn open_presenter(&mut self, present: Present) -> Result<(), Unavailable> {
        let hwnd = self.live_hwnd()?;
        self.shared.target.borrow_mut().take();
        self.shared.gpu.borrow_mut().take();
        self.set_backend(PresentKind::Cpu);
        let device = match present {
            Present::Cpu => None,
            Present::Auto => GpuDevice::open().ok(),
            Present::Gpu => {
                Some(GpuDevice::open().map_err(|err| Unavailable::Gpu(err.to_string()))?)
            }
        };
        let target = match device.as_ref() {
            Some(device) => match device.window(hwnd, self.area.width, self.area.height) {
                Ok(target) => Some(target),
                Err(err) if present == Present::Gpu => {
                    return Err(Unavailable::Gpu(err.to_string()))
                }
                Err(_) => None,
            },
            None => None,
        };
        let kind = match (&device, &target) {
            (Some(device), Some(_)) => PresentKind::Gpu { warp: device.warp },
            _ => PresentKind::Cpu,
        };
        *self.shared.target.borrow_mut() = target;
        *self.shared.gpu.borrow_mut() = device.filter(|_| matches!(kind, PresentKind::Gpu { .. }));
        self.set_backend(kind);
        Ok(())
    }

    fn set_backend(&self, kind: PresentKind) {
        let mut stats = self.shared.stats.get();
        stats.backend = Some(kind.label());
        self.shared.stats.set(stats);
    }

    fn start_core(
        &mut self,
        slot: crate::embed::model::SlotGuard<'static>,
    ) -> Result<(), Unavailable> {
        let hwnd = self.live_hwnd()?;
        let waker = Waker::new(hwnd.0 as isize, self.wake_message);
        let (tx, rx) = mpsc::channel();
        let generation = self.shared.life.borrow().generation();
        let core = CoreThread::spawn(
            &self.session,
            self.scale,
            self.area.logical(self.scale),
            generation,
            slot,
            tx,
            waker.clone(),
        )?;
        *self.shared.frames.borrow_mut() = Some(rx);
        *self.shared.waker.borrow_mut() = Some(waker);
        *self.shared.core_stop.borrow_mut() = Some(Box::new(core.stop_signal()));
        self.core = Some(core);
        Ok(())
    }
}

impl Drop for Embedded {
    fn drop(&mut self) {
        self.close();
    }
}

fn check_parent(parent: HWND) -> Result<(), Unavailable> {
    // SAFETY: IsWindow and GetWindowThreadProcessId only read the handle table.
    unsafe {
        if !IsWindow(Some(parent)).as_bool() {
            return Err(Unavailable::Parent);
        }
        let mut pid = 0u32;
        let thread = GetWindowThreadProcessId(parent, Some(&raw mut pid));
        if pid != GetCurrentProcessId() {
            return Err(Unavailable::Parent);
        }
        if thread != GetCurrentThreadId() {
            return Err(Unavailable::ForeignThread);
        }
    }
    Ok(())
}

/// The core reads XDG_RUNTIME_DIR and the xkb root from the process, as the
/// desktop host sets them in main. Refuse rather than repoint a runtime
/// another part of the process already uses.
fn prepare_environment(session: &Session) -> Result<(), Unavailable> {
    let mut ours = ENVIRONMENT
        .lock()
        .map_err(|_| Unavailable::Runtime("environment lock poisoned".into()))?;
    if let Some(current) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        if current != session.runtime && ours.as_ref() != Some(&current) {
            return Err(Unavailable::RuntimeConflict);
        }
    }
    std::fs::create_dir_all(&session.runtime)
        .map_err(|err| Unavailable::Runtime(err.to_string()))?;
    let xkb = crate::runtime::find_xkb_root().ok_or(Unavailable::Xkb)?;
    std::env::set_var("XDG_RUNTIME_DIR", &session.runtime);
    std::env::set_var("WAWONA_XKB_DATAROOT", &xkb);
    wawona::core::input::xkb::publish_xkb_config_root(&xkb);
    *ours = Some(session.runtime.clone());
    Ok(())
}

fn wake_message() -> Result<u32, Unavailable> {
    let message = *WAKE.get_or_init(|| {
        // SAFETY: the name is a static wide string.
        unsafe { RegisterWindowMessageW(w!("Wawona.EmbeddedPresenter.Wake")) }
    });
    if message == 0 {
        return Err(Unavailable::Window("RegisterWindowMessageW failed".into()));
    }
    Ok(message)
}

fn create_child(parent: HWND, area: Area) -> Result<HWND, Unavailable> {
    // SAFETY: class registration and window creation run on the parent's thread.
    unsafe {
        let instance =
            GetModuleHandleW(None).map_err(|err| Unavailable::Window(err.to_string()))?;
        let registered = *CLASS.get_or_init(|| {
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: w!("WawonaEmbeddedPresenter"),
                ..Default::default()
            };
            RegisterClassW(&raw const class) != 0
        });
        if !registered {
            return Err(Unavailable::Window("RegisterClassW failed".into()));
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("WawonaEmbeddedPresenter"),
            w!("Wawona"),
            WS_CHILD | WS_CLIPSIBLINGS,
            area.x,
            area.y,
            area.width as i32,
            area.height as i32,
            Some(parent),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|err| Unavailable::Window(err.to_string()))?;
        set_area(hwnd, area);
        Ok(hwnd)
    }
}

fn set_area(hwnd: HWND, area: Area) {
    let show = if area.is_empty() {
        SWP_HIDEWINDOW
    } else {
        SWP_SHOWWINDOW
    };
    // SAFETY: hwnd is our live child, and this runs on its thread.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            area.x,
            area.y,
            area.width as i32,
            area.height as i32,
            SWP_NOZORDER | SWP_NOACTIVATE | show,
        );
    }
}

/// The window keeps one strong reference to Shared until WM_NCDESTROY.
fn attach(hwnd: HWND, shared: &Rc<Shared>) {
    let raw = Rc::into_raw(shared.clone());
    // SAFETY: hwnd is our window; WM_NCDESTROY takes the reference back exactly once.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
    }
}

/// Drop the GPU objects and the frame receiver. Idempotent.
fn release(shared: &Shared) {
    if let Some(waker) = shared.waker.borrow_mut().take() {
        waker.detach();
    }
    if let Some(stop) = shared.core_stop.borrow_mut().take() {
        stop();
    }
    shared.frames.borrow_mut().take();
    shared.target.borrow_mut().take();
    shared.gpu.borrow_mut().take();
    shared.last.borrow_mut().take();
}

/// Drain one wake's batch and present its newest frame.
fn drain(hwnd: HWND, shared: &Shared) {
    if let Some(waker) = shared.waker.borrow().as_ref() {
        waker.rearm();
    }
    let deliveries: Vec<_> = match shared.frames.try_borrow() {
        Ok(frames) => frames
            .as_ref()
            .map_or_else(Vec::new, |rx| rx.try_iter().collect()),
        Err(_) => return,
    };
    let batch = match shared.life.try_borrow() {
        Ok(life) => sort(&life, deliveries),
        Err(_) => return,
    };
    let mut stats = shared.stats.get();
    stats.superseded += batch.superseded;
    stats.late += batch.late;
    shared.stats.set(stats);
    if let Some(frame) = batch.frame {
        draw(hwnd, shared, &frame);
        if let Ok(mut last) = shared.last.try_borrow_mut() {
            *last = Some(frame);
        }
    }
    if let Some(why) = batch.stopped {
        if let Ok(mut life) = shared.life.try_borrow_mut() {
            life.retire(Retirement::CoreStopped(why));
        }
    }
}

fn draw(hwnd: HWND, shared: &Shared, frame: &ShmFrame) {
    let (Ok(gpu), Ok(mut target)) = (shared.gpu.try_borrow(), shared.target.try_borrow_mut())
    else {
        return;
    };
    let result = match (gpu.as_ref(), target.as_mut()) {
        (Some(gpu), Some(target)) => target.present(gpu, frame),
        _ => present_cpu(hwnd, frame),
    };
    let mut stats = shared.stats.get();
    match result {
        Ok(()) => {
            stats.presented += 1;
            stats.last_size = Some((frame.width, frame.height));
        }
        Err(err) => {
            eprintln!("[wawona-embed] present: {err}");
            if is_device_lost(&err) {
                // Fall back to GDI; the embedder can ask for the GPU again with update.
                drop(gpu);
                drop(target);
                shared.target.borrow_mut().take();
                shared.gpu.borrow_mut().take();
                stats.backend = Some(PresentKind::Cpu.label());
            }
        }
    }
    shared.stats.set(stats);
}

/// Run f with the window's Shared, if it still has one.
///
/// # Safety
/// GWLP_USERDATA is 0 or a pointer from attach, reclaimed only in
/// WM_NCDESTROY, which cannot run while f runs: f never destroys a window.
unsafe fn with_shared(hwnd: HWND, f: impl FnOnce(&Shared)) {
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Shared;
    if let Some(shared) = raw.as_ref() {
        f(shared);
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: called by Windows on the window's thread with a valid hwnd.
    unsafe {
        let wake = wake_message().unwrap_or(0);
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &raw mut paint);
                with_shared(hwnd, |shared| {
                    let last = shared.last.try_borrow().ok().and_then(|last| last.clone());
                    if let Some(frame) = last {
                        draw(hwnd, shared, &frame);
                    }
                });
                let _ = EndPaint(hwnd, &raw const paint);
                return LRESULT(0);
            }
            WM_DESTROY => {
                with_shared(hwnd, |shared| {
                    if let Ok(mut life) = shared.life.try_borrow_mut() {
                        // First reason wins: after close() this stays Closed.
                        life.retire(Retirement::ParentDestroyed);
                    }
                    release(shared);
                });
            }
            WM_NCDESTROY => {
                let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Shared;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                if !raw.is_null() {
                    let shared = Rc::from_raw(raw);
                    shared.hwnd.set(0);
                }
            }
            _ if msg == wake && wake != 0 => {
                with_shared(hwnd, |shared| drain(hwnd, shared));
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}
