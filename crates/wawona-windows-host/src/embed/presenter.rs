//! The Win32 side: one WS_CHILD | WS_CLIPSIBLINGS presenter window inside the
//! embedder's parent, drawn with the host's existing D3D11 and GDI present
//! code. It is created on the parent's thread and serviced by the parent's
//! existing message loop; there is no second loop. The compositor core runs
//! on its own thread (see core.rs) and wakes this window with one registered
//! message per batch of frames.
//!
//! Pointer and keyboard messages are translated with the desktop host's code
//! ([crate::input]), stamped with the generation and the shown toplevel, and
//! queued for the compositor thread, which applies the rules in
//! [super::input]. Keyboard, Tab and system-key policy: see
//! [super::input::dialog_code] and [super::input::host_system_key]. Focus
//! moves to the presenter only on a click; capture is held from the first
//! button press to the last release.
//!
//! IME: the desktop host's IMM code ([crate::ime]) on the presenter's own
//! input context. Composition is queued with the other input, keys the IME
//! takes are not sent (see [super::input::KeyGate]), and the focused
//! client's text field opens IME and places its candidate window.
//!
//! Clipboard: the desktop host's bridge ([crate::clipboard]). Its listener
//! window is created here on the UI thread when the presenter opens and
//! destroyed when it is released; the compositor thread syncs it with the
//! view's keyboard focus. One presenter per process means one bridge.

use super::core::{CoreThread, Waker};
use super::input::{
    click_focuses, dialog_code, host_system_key, Cancel, Composition, Input, InputStats, KeyGate,
    Pending, Stamped, TextField,
};
use super::model::{
    next_generation, sort, Area, Change, Delivery, Lifecycle, Message, Present, Retirement, Scale,
    Session, Slot, Unavailable,
};
use crate::frame::ShmFrame;
use crate::input::HostInput;
use crate::input::{
    alt_context, any_button_held, is_key_repeat, logical_extent, mouse_button, packed_point,
    scale_point, scan_key, wheel_delta,
};
use crate::present::{is_device_lost, present_cpu, GpuDevice, GpuWindow, PresentKind};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, ScreenToClient, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::Ime::{
    ImmAssociateContext, ImmCreateContext, ImmDestroyContext, ImmSetOpenStatus, HIMC,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetAncestor, GetClientRect, GetCursorPos,
    GetForegroundWindow, GetParent, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindow,
    IsWindowVisible, RegisterClassW, RegisterWindowMessageW, SetWindowLongPtrW, SetWindowPos,
    GA_ROOT, GWLP_USERDATA, MSG, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW,
    WINDOW_EX_STYLE, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CHAR, WM_DESTROY, WM_ERASEBKGND,
    WM_GETDLGCODE, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY,
    WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETFOCUS, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP,
    WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
};
use windows_core::w;

/// One embedded compositor per process (see Unavailable::Busy).
static SLOT: Slot = Slot::new();
/// Serializes the process environment the core reads (XDG_RUNTIME_DIR, xkb)
/// and remembers the runtime this module set, so a restart may repoint it.
static ENVIRONMENT: Mutex<Option<PathBuf>> = Mutex::new(None);
static CLASS: OnceLock<bool> = OnceLock::new();
static WAKE: OnceLock<u32> = OnceLock::new();
/// TrackMouseEvent's leave notification (not in the windows crate's constants).
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_IME_STARTCOMPOSITION: u32 = 0x010D;
const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
const WM_IME_COMPOSITION: u32 = 0x010F;
const WM_IME_CHAR: u32 = 0x0286;

/// What the presenter has done, for the embedder and the lab test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub presented: u64,
    pub superseded: u64,
    pub late: u64,
    pub last_size: Option<(u32, u32)>,
    pub backend: Option<&'static str>,
    pub input: InputStats,
    /// The text field last applied to the presenter's IME context.
    pub text_field: TextField,
}

/// The toplevel the presenter last drew, in the generation that drew it, and
/// its logical size, which pointer coordinates are mapped onto.
#[derive(Clone, Copy, Debug)]
struct Shown {
    generation: u64,
    toplevel: u64,
    extent: (u32, u32),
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
    /// Input for the compositor thread. One queue for the presenter's life:
    /// each generation's router drops what another generation stamped.
    input: Arc<Mutex<Pending>>,
    shown: Cell<Option<Shown>>,
    scale: Cell<f32>,
    /// A TrackMouseEvent leave request is outstanding.
    hovering: Cell<bool>,
    /// Key presses forwarded to the compositor thread, so a key an IME takes
    /// is neither sent nor left held.
    keys: RefCell<KeyGate>,
    /// The presenter's own IME input context (0 if none could be made).
    himc: Cell<isize>,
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
            input: Arc::new(Mutex::new(Pending::default())),
            shown: Cell::new(None),
            scale: Cell::new(scale.factor()),
            hovering: Cell::new(false),
            keys: RefCell::new(KeyGate::default()),
            himc: Cell::new(0),
        });
        attach(hwnd, &shared);
        attach_ime(hwnd, &shared);
        let mut embedded = Self {
            shared,
            core: None,
            session: session.clone(),
            scale,
            area,
            wake_message,
        };
        // From here a failure closes the half-open presenter: Drop destroys
        // the child and stops the clipboard listener.
        // The listener is a message-only window on this thread, serviced by
        // the parent's loop; the compositor thread syncs it (see core.rs).
        crate::clipboard::start();
        embedded.open_presenter(session.present)?;
        embedded.start_core(slot)?;
        Ok(embedded)
    }

    /// Move or resize the presenter. The shown toplevel is configured to the
    /// area's logical size; an empty area hides it.
    pub fn place(&mut self, area: Area) -> Result<(), Unavailable> {
        self.shared.life.borrow().check()?;
        let hwnd = self.live_hwnd()?;
        if area.is_empty() {
            withdraw(hwnd, &self.shared);
        }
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
                self.shared.scale.set(scale.factor());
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
        // Nothing of the new compositor is shown yet: input waits for its first frame.
        self.shared.shown.set(None);
        self.shared.hovering.set(false);
        self.shared.scale.set(scale.factor());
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
        let mut stats = self.shared.stats.get();
        if let Ok(pending) = self.shared.input.lock() {
            stats.input = pending.stats();
        }
        stats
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
            self.shared.input.clone(),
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

/// Register the presenter with the desktop host's IME state and give it its
/// own input context, so opening or closing IME for the Wayland client never
/// changes the embedder's other controls, which share the thread's default
/// context. The context starts closed: a client's text-input enable opens it
/// (see [apply_field]), so keys reach the client raw until then.
fn attach_ime(hwnd: HWND, shared: &Shared) {
    crate::ime::attach(hwnd);
    // SAFETY: hwnd is our window on this thread; the context is destroyed in
    // detach_ime after it is disassociated.
    unsafe {
        let himc = ImmCreateContext();
        if himc.is_invalid() {
            return;
        }
        let _ = ImmAssociateContext(hwnd, himc);
        let _ = ImmSetOpenStatus(himc, false);
        shared.himc.set(himc.0 as isize);
    }
}

/// Cancel any composition and give the context back. From WM_DESTROY.
fn detach_ime(hwnd: HWND, shared: &Shared) {
    let _ = crate::ime::cancel(hwnd);
    crate::ime::forget(hwnd);
    let himc = shared.himc.replace(0);
    if himc != 0 {
        // SAFETY: the context was made by attach_ime and is no longer associated.
        unsafe {
            let _ = ImmAssociateContext(hwnd, HIMC::default());
            let _ = ImmDestroyContext(HIMC(himc as *mut core::ffi::c_void));
        }
    }
}

/// Apply the focused client's text field, as the compositor thread last
/// published it, to the presenter's input context: open or close IME on the
/// client's enable edge and place the candidate window at its cursor.
/// focused: the presenter has Win32 focus (GetFocus can still name it while
/// WM_KILLFOCUS runs, so the window procedure passes it).
fn apply_field(hwnd: HWND, shared: &Shared, focused: bool) {
    let field = shared
        .input
        .lock()
        .map_or_else(|_| TextField::default(), |pending| pending.field())
        .for_window(focused);
    let mut stats = shared.stats.get();
    stats.text_field = field;
    shared.stats.set(stats);
    crate::ime::sync_focus(
        hwnd,
        field.enabled,
        field.hidden,
        field.cursor,
        shared.scale.get(),
        field.origin,
    );
}

/// Drop the GPU objects and the frame receiver, and stop the clipboard
/// listener. Idempotent. Runs on the UI thread, which owns the listener.
fn release(shared: &Shared) {
    crate::clipboard::stop();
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

/// Drain one wake's batch, present its newest frame, and apply the text field.
/// The compositor thread sends its next frame only after this reports the
/// batch's frames taken, once the newest is drawn (see [super::model::Pacer]).
fn drain(hwnd: HWND, shared: &Shared) {
    if let Some(waker) = shared.waker.borrow().as_ref() {
        waker.rearm();
    }
    // SAFETY: GetFocus reads this thread's focus window.
    let focused = unsafe { GetFocus() } == hwnd;
    apply_field(hwnd, shared, focused);
    let deliveries: Vec<_> = match shared.frames.try_borrow() {
        Ok(frames) => frames
            .as_ref()
            .map_or_else(Vec::new, |rx| rx.try_iter().collect()),
        Err(_) => return,
    };
    let taken = deliveries
        .iter()
        .filter(|delivery| matches!(delivery.message, Message::Frame(_)))
        .count() as u64;
    present_batch(hwnd, shared, deliveries);
    if let Ok(waker) = shared.waker.try_borrow() {
        if let Some(waker) = waker.as_ref() {
            waker.took(taken);
        }
    }
}

fn present_batch(hwnd: HWND, shared: &Shared, deliveries: Vec<Delivery<ShmFrame>>) {
    let batch = match shared.life.try_borrow() {
        Ok(life) => sort(&life, deliveries),
        Err(_) => return,
    };
    let mut stats = shared.stats.get();
    stats.superseded += batch.superseded;
    stats.late += batch.late;
    shared.stats.set(stats);
    if let Some(frame) = batch.frame {
        if let Ok(life) = shared.life.try_borrow() {
            let scale = shared.scale.get();
            shared.shown.set(Some(Shown {
                generation: life.generation(),
                toplevel: frame.surface_id,
                extent: (
                    logical_extent(frame.width, scale),
                    logical_extent(frame.height, scale),
                ),
            }));
        }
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

/// Queue an IME text event from the desktop host's IME code.
fn push_text(shared: &Shared, event: HostInput) {
    if let HostInput::Text {
        text,
        preedit,
        cancel,
        cursor_begin,
        cursor_end,
        ..
    } = event
    {
        push(
            shared,
            Input::Text(Composition {
                text,
                preedit,
                cancel,
                cursor_begin,
                cursor_end,
            }),
        );
    }
}

/// Queue one input event, stamped with the live generation and the toplevel
/// this presenter last drew in it. A retired presenter queues nothing.
fn push(shared: &Shared, input: Input) {
    let generation = match shared.life.try_borrow() {
        Ok(life) if life.retirement().is_none() => life.generation(),
        _ => return,
    };
    let toplevel = shared
        .shown
        .get()
        .filter(|shown| shown.generation == generation)
        .map_or(0, |shown| shown.toplevel);
    if let Ok(mut pending) = shared.input.lock() {
        pending.push(Stamped {
            generation,
            toplevel,
            input,
        });
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: hwnd is our window, on its thread.
    unsafe {
        let _ = GetClientRect(hwnd, &raw mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn inside(hwnd: HWND, point: POINT) -> bool {
    let (width, height) = client_size(hwnd);
    (0..width).contains(&point.x) && (0..height).contains(&point.y)
}

/// A client point in physical pixels, in the shown toplevel's logical pixels.
fn surface_point(hwnd: HWND, shared: &Shared, raw: (i32, i32)) -> Option<(i32, i32)> {
    let shown = shared.shown.get()?;
    Some(scale_point(raw, client_size(hwnd), shown.extent))
}

/// # Safety
/// Called from the window procedure with our live hwnd.
unsafe fn pointer(hwnd: HWND, shared: &Shared, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    if !shared.hovering.replace(true) {
        crate::desktop::track_mouse(hwnd);
    }
    if let Some((x, y)) = surface_point(hwnd, shared, packed_point(lparam.0)) {
        push(shared, Input::Motion { x, y });
    }
    let Some((button, pressed)) = mouse_button(msg, wparam.0) else {
        return;
    };
    if pressed {
        // Keep the pointer until the last release, even outside the child.
        if GetCapture() != hwnd {
            SetCapture(hwnd);
        }
        let live = shared
            .life
            .try_borrow()
            .is_ok_and(|life| life.retirement().is_none());
        let foreground = GetForegroundWindow() == GetAncestor(hwnd, GA_ROOT);
        if click_focuses(
            live,
            IsWindowVisible(hwnd).as_bool(),
            GetFocus() == hwnd,
            foreground,
        ) {
            // WM_SETFOCUS runs now, so the focus is queued before the press.
            let _ = SetFocus(Some(hwnd));
        }
        push(shared, Input::Button { button, pressed });
        return;
    }
    push(shared, Input::Button { button, pressed });
    if any_button_held(wparam.0) {
        return;
    }
    if GetCapture() == hwnd {
        let _ = ReleaseCapture();
    }
    let mut cursor = POINT::default();
    if GetCursorPos(&raw mut cursor).is_ok()
        && ScreenToClient(hwnd, &raw mut cursor).as_bool()
        && !inside(hwnd, cursor)
    {
        shared.hovering.set(false);
        push(shared, Input::Leave);
    }
}

/// Take a wheel message when the cursor is over the shown surface. Wheel
/// lparam is in screen coordinates.
///
/// # Safety
/// Called from the window procedure with our live hwnd.
unsafe fn wheel(
    hwnd: HWND,
    shared: &Shared,
    horizontal: bool,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    let (x, y) = packed_point(lparam.0);
    let mut point = POINT { x, y };
    if !ScreenToClient(hwnd, &raw mut point).as_bool() || !inside(hwnd, point) {
        return false;
    }
    let Some((x, y)) = surface_point(hwnd, shared, (point.x, point.y)) else {
        return false;
    };
    push(shared, Input::Motion { x, y });
    push(
        shared,
        Input::Wheel {
            delta: wheel_delta(wparam.0),
            horizontal,
        },
    );
    true
}

/// ime_took: the desktop host's IME code took this key ([crate::ime::route_key]).
fn key(shared: &Shared, msg: u32, vk: u32, lparam: LPARAM, ime_took: bool) {
    let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    // Clients repeat from wl_keyboard.repeat_info.
    if pressed && is_key_repeat(lparam.0) {
        return;
    }
    push(
        shared,
        Input::Modifiers {
            depressed: crate::desktop::modifier_mask(),
        },
    );
    if let Some(key) = scan_key(vk, lparam.0) {
        let forward = shared
            .keys
            .try_borrow_mut()
            .is_ok_and(|mut gate| gate.pass(key, pressed, ime_took));
        if forward {
            push(shared, Input::Key { key, pressed });
        }
    }
}

/// Before an empty area hides the presenter: give back the focus and capture
/// it holds, and have the client release everything.
fn withdraw(hwnd: HWND, shared: &Shared) {
    // SAFETY: hwnd is our live child, on its thread. Focus goes back to the
    // parent only when the presenter has it, so nothing else loses focus.
    unsafe {
        if GetFocus() == hwnd {
            if let Ok(parent) = GetParent(hwnd) {
                let _ = SetFocus(Some(parent));
            }
        }
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
    }
    shared.hovering.set(false);
    push(shared, Input::Cancel(Cancel::Hidden));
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
                    detach_ime(hwnd, shared);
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
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
            | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_XBUTTONDOWN | WM_XBUTTONUP => {
                with_shared(hwnd, |shared| pointer(hwnd, shared, msg, wparam, lparam));
                // WM_XBUTTON* are processed when the window returns TRUE.
                let x = msg == WM_XBUTTONDOWN || msg == WM_XBUTTONUP;
                return LRESULT(isize::from(x));
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut taken = false;
                with_shared(hwnd, |shared| {
                    taken = wheel(hwnd, shared, msg == WM_MOUSEHWHEEL, wparam, lparam);
                });
                if taken {
                    return LRESULT(0);
                }
                // Not over a shown surface: DefWindowProc hands it to the parent.
            }
            WM_MOUSELEAVE => {
                with_shared(hwnd, |shared| {
                    shared.hovering.set(false);
                    push(shared, Input::Leave);
                });
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => {
                // lparam is the window gaining capture. Our own ReleaseCapture
                // after the last button release lands here with nothing held.
                if lparam.0 != hwnd.0 as isize {
                    with_shared(hwnd, |shared| push(shared, Input::Cancel(Cancel::Capture)));
                }
                return LRESULT(0);
            }
            WM_CANCELMODE => {
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                with_shared(hwnd, |shared| push(shared, Input::Cancel(Cancel::Capture)));
            }
            WM_SETFOCUS => {
                let result = DefWindowProcW(hwnd, msg, wparam, lparam);
                with_shared(hwnd, |shared| {
                    // Composition is stamped for the toplevel shown now; the
                    // router keeps it from reaching another one.
                    let shown = shared.shown.get().map_or(0, |shown| shown.toplevel);
                    crate::ime::focus(hwnd, shown);
                    push(shared, Input::Focus { focused: true });
                    push(
                        shared,
                        Input::Modifiers {
                            depressed: crate::desktop::modifier_mask(),
                        },
                    );
                    apply_field(hwnd, shared, true);
                });
                return result;
            }
            WM_KILLFOCUS => {
                // Let the IME commit or cancel first, as the desktop host does;
                // the cancel goes ahead of the focus loss.
                let result = DefWindowProcW(hwnd, msg, wparam, lparam);
                with_shared(hwnd, |shared| {
                    if let Some(event) = crate::ime::blur(hwnd) {
                        push_text(shared, event);
                    }
                    push(shared, Input::Focus { focused: false });
                    if let Ok(mut gate) = shared.keys.try_borrow_mut() {
                        gate.clear();
                    }
                    apply_field(hwnd, shared, false);
                });
                return result;
            }
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
                let vk = wparam.0 as u32;
                let system = msg == WM_SYSKEYDOWN || msg == WM_SYSKEYUP;
                if !(system && host_system_key(vk, alt_context(lparam.0))) {
                    // The IME saw the key in the embedder's TranslateMessage.
                    // A key it takes keeps the default path, so Escape, Enter
                    // and Backspace can cancel or commit, and is not sent.
                    let released = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                    let ime_took = crate::ime::route_key(hwnd, vk, released);
                    with_shared(hwnd, |shared| key(shared, msg, vk, lparam, ime_took));
                    if ime_took {
                        return DefWindowProcW(hwnd, msg, wparam, lparam);
                    }
                    return LRESULT(0);
                }
                // Alt+F4 and Alt+Space stay the host window's.
            }
            WM_IME_STARTCOMPOSITION => crate::ime::start(hwnd),
            WM_IME_COMPOSITION => {
                let events = crate::ime::composition(hwnd, lparam);
                with_shared(hwnd, |shared| {
                    for event in events {
                        push_text(shared, event);
                    }
                });
            }
            WM_IME_ENDCOMPOSITION => {
                if let Some(event) = crate::ime::end(hwnd) {
                    with_shared(hwnd, |shared| push_text(shared, event));
                }
            }
            // Without composition, text reaches the client as keys and its
            // own keymap: ime::on_char takes only IME characters and the
            // result of a composition (which it also keeps from repeating).
            // A consumed WM_SYSCHAR keeps Alt chords from opening the host's
            // menu; Alt+Space still opens the window menu.
            WM_IME_CHAR | WM_CHAR => {
                if let Some(event) = crate::ime::on_char(hwnd, msg == WM_IME_CHAR, wparam.0 as u16)
                {
                    with_shared(hwnd, |shared| push_text(shared, event));
                }
                return LRESULT(0);
            }
            WM_SYSCHAR if wparam.0 != 0x20 => return LRESULT(0),
            WM_GETDLGCODE => {
                let asked = (lparam.0 as *const MSG).as_ref();
                let tab_with_ctrl = asked.is_some_and(|m| {
                    m.message == WM_KEYDOWN
                        && m.wParam.0 == 0x09
                        && GetKeyState(i32::from(VK_CONTROL.0)) < 0
                });
                return LRESULT(dialog_code(tab_with_ctrl) as isize);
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
