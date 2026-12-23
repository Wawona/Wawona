//! Native Win32 windows, one per Wayland toplevel, with DWM chrome.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_LWIN, VK_MENU,
    VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetSystemMetrics, LoadCursorW, PeekMessageW, RegisterClassW, SetCursor,
    SetForegroundWindow, SetWindowTextW, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    CW_USEDEFAULT, HCURSOR, IDC_APPSTARTING, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM, IDC_NO,
    IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_WAIT, MSG, PM_REMOVE,
    SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS, WM_SIZE,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::frame::{HostEvent, ShmFrame};
use crate::input::{self, HostInput, InputQueue};
use crate::present::{present_cpu, GpuDevice, GpuWindow, PresentKind};

static LAST_CPU: OnceLock<Mutex<HashMap<isize, ShmFrame>>> = OnceLock::new();
static OPEN_WINDOWS: AtomicUsize = AtomicUsize::new(0);
static INPUT: OnceLock<InputQueue> = OnceLock::new();
static HWND_SURFACE: OnceLock<Mutex<HashMap<isize, SurfaceHit>>> = OnceLock::new();
static HWND_CURSOR: OnceLock<Mutex<HashMap<isize, u32>>> = OnceLock::new();

#[derive(Clone, Copy)]
struct SurfaceHit {
    surface: u64,
    width: u32,
    height: u32,
}

fn hwnd_surface() -> &'static Mutex<HashMap<isize, SurfaceHit>> {
    HWND_SURFACE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn hwnd_cursor() -> &'static Mutex<HashMap<isize, u32>> {
    HWND_CURSOR.get_or_init(|| Mutex::new(HashMap::new()))
}

fn last_cpu() -> &'static Mutex<HashMap<isize, ShmFrame>> {
    LAST_CPU.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_cpu(hwnd: HWND, frame: &ShmFrame) {
    if let Ok(mut map) = last_cpu().lock() {
        map.insert(hwnd.0 as isize, frame.clone());
    }
}

fn forget_cpu(hwnd: HWND) {
    if let Ok(mut map) = last_cpu().lock() {
        map.remove(&(hwnd.0 as isize));
    }
}

struct HostWindow {
    hwnd: HWND,
    gpu: Option<GpuWindow>,
    last: Option<ShmFrame>,
    kind: PresentKind,
    presented: u64,
}

pub struct Desktop {
    gpu: Option<GpuDevice>,
    windows: HashMap<u64, HostWindow>,
    prefer_cpu: bool,
    force_cpu: bool,
    probe: Option<std::path::PathBuf>,
    capture: Option<std::path::PathBuf>,
    last_seq: u64,
    smithay_windows: bool,
    keyboard_focus: Option<u64>,
}

impl Desktop {
    pub fn new(
        mode: &str,
        probe: Option<std::path::PathBuf>,
        capture: Option<std::path::PathBuf>,
        input: InputQueue,
    ) -> Self {
        let _ = INPUT.set(input);
        let force_cpu = mode == "cpu";
        let gpu = if force_cpu {
            None
        } else {
            match GpuDevice::open() {
                Ok(device) => {
                    eprintln!(
                        "[wawona-windows-host] D3D11 {} ready",
                        if device.warp { "WARP" } else { "hardware" }
                    );
                    Some(device)
                }
                Err(err) => {
                    eprintln!("[wawona-windows-host] D3D11 failed ({err}); CPU SHM present only");
                    None
                }
            }
        };
        Self {
            gpu,
            windows: HashMap::new(),
            prefer_cpu: mode == "cpu",
            force_cpu,
            probe,
            capture,
            last_seq: 0,
            smithay_windows: false,
            keyboard_focus: None,
        }
    }

    pub fn run(&mut self, frames: Receiver<HostEvent>) -> windows::core::Result<()> {
        // SAFETY: process-wide DPI and class registration run on the UI thread before any window.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            register_class()?;
        }
        let mut last_idle = Instant::now();
        loop {
            if !pump_messages() {
                break;
            }
            let mut got = false;
            while let Ok(event) = frames.try_recv() {
                got = true;
                match event {
                    HostEvent::Frame(frame) => {
                        if let Err(err) = self.present(frame) {
                            eprintln!("[wawona-windows-host] present: {err}");
                        }
                    }
                    HostEvent::Closed { surface_id } => self.close_surface(surface_id),
                    HostEvent::Activate { surface_id } => self.activate_surface(surface_id),
                    HostEvent::Cursor { surface_id, shape } => self.set_cursor(surface_id, shape),
                }
            }
            if !got {
                if last_idle.elapsed() > Duration::from_millis(4) {
                    std::thread::sleep(Duration::from_millis(2));
                    last_idle = Instant::now();
                }
            } else {
                last_idle = Instant::now();
            }
        }
        Ok(())
    }

    fn present(&mut self, frame: ShmFrame) -> windows::core::Result<()> {
        let id = frame.surface_id;
        if !self.windows.contains_key(&id) {
            let use_cpu = self.force_cpu
                || (self.prefer_cpu && id != 1)
                || (!self.smithay_windows && id == 2 && self.gpu.is_none());
            let kind = if use_cpu || self.gpu.is_none() {
                PresentKind::Cpu
            } else if !self.smithay_windows && id == 2 {
                // Second demo toplevel proves the CPU SHM path beside the GPU window.
                PresentKind::Cpu
            } else {
                PresentKind::Gpu {
                    warp: self.gpu.as_ref().map(|g| g.warp).unwrap_or(true),
                }
            };
            // SAFETY: the window class is registered and this runs on the UI thread.
            let hwnd = unsafe { create_window(&frame, &kind)? };
            let gpu = if matches!(kind, PresentKind::Gpu { .. }) {
                self.gpu
                    .as_ref()
                    .and_then(|device| device.window(hwnd, frame.width, frame.height).ok())
            } else {
                None
            };
            let kind = if gpu.is_some() {
                kind
            } else {
                PresentKind::Cpu
            };
            eprintln!(
                "[wawona-windows-host] window surface={} {}x{} backend={}",
                id,
                frame.width,
                frame.height,
                kind.label()
            );
            // SAFETY: hwnd is the window just created for this surface.
            unsafe {
                set_window_title(hwnd, &frame.title, kind.label());
            }
            self.windows.insert(
                id,
                HostWindow {
                    hwnd,
                    gpu,
                    last: None,
                    kind,
                    presented: 0,
                },
            );
        }
        let (kind_label, presented) = {
            let gpu_device = self.gpu.as_ref();
            let Some(window) = self.windows.get_mut(&id) else {
                return Ok(());
            };
            let ok = if let (Some(device), Some(gpu_window)) = (gpu_device, window.gpu.as_mut()) {
                gpu_window.present(device, &frame).is_ok()
            } else {
                present_cpu(window.hwnd, &frame).is_ok()
            };
            if !ok {
                if present_cpu(window.hwnd, &frame).is_err() {
                    return Err(windows::core::Error::from_thread());
                }
                window.kind = PresentKind::Cpu;
                window.gpu = None;
            }
            window.presented += 1;
            window.last = Some(frame.clone());
            // SAFETY: hwnd belongs to this process and stays valid while the surface is mapped.
            unsafe {
                set_window_title(window.hwnd, &frame.title, window.kind.label());
            }
            if let Ok(mut map) = hwnd_surface().lock() {
                map.insert(
                    window.hwnd.0 as isize,
                    SurfaceHit {
                        surface: id,
                        width: frame.width,
                        height: frame.height,
                    },
                );
            }
            if window.gpu.is_none() {
                remember_cpu(window.hwnd, &frame);
            }
            // SAFETY: hwnd belongs to this process and stays valid while the surface is mapped.
            unsafe {
                let _ = InvalidateRect(Some(window.hwnd), None, false);
            }
            (window.kind.label(), window.presented)
        };
        if frame.frame_seq > self.last_seq {
            self.last_seq = frame.frame_seq;
            self.write_probe(&frame, kind_label, presented);
        }
        if presented == 1 {
            self.write_capture(&frame);
        }
        Ok(())
    }

    fn activate_surface(&self, surface_id: u64) {
        let Some(window) = self.windows.get(&surface_id) else {
            return;
        };
        // SAFETY: hwnd belongs to this process.
        unsafe {
            let _ = SetForegroundWindow(window.hwnd);
        }
    }

    fn set_cursor(&self, surface_id: u64, shape: u32) {
        let Some(window) = self.windows.get(&surface_id) else {
            return;
        };
        if let Ok(mut map) = hwnd_cursor().lock() {
            map.insert(window.hwnd.0 as isize, shape);
        }
        // SAFETY: the cursor is a shared system cursor and the window is on this thread.
        unsafe {
            let _ = SetCursor(Some(load_shape_cursor(shape)));
        }
    }

    /// Drive the Smithay core and present every committed SHM buffer.
    pub fn run_core(
        &mut self,
        core: std::sync::Arc<wawona::WawonaCore>,
        input: InputQueue,
    ) -> windows::core::Result<()> {
        // SAFETY: process-wide DPI and class registration run on the UI thread before any window.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            register_class()?;
        }
        self.smithay_windows = true;
        let mut titles = HashMap::<u64, String>::new();
        let mut seq = 0u64;
        loop {
            if !pump_messages() {
                break;
            }
            let _ = core.dispatch_events(8);
            for event in core.poll_window_events() {
                match event {
                    wawona::WindowEvent::Created { window_id, config } => {
                        titles.insert(window_id.id, config.title);
                    }
                    wawona::WindowEvent::TitleChanged { window_id, title } => {
                        titles.insert(window_id.id, title);
                    }
                    wawona::WindowEvent::Destroyed { window_id } => {
                        titles.remove(&window_id.id);
                        self.close_surface(window_id.id);
                    }
                    _ => {}
                }
            }
            while let Some(buf) = core.pop_pending_buffer() {
                seq = seq.saturating_add(1);
                let title = titles
                    .get(&buf.window_id.id)
                    .cloned()
                    .unwrap_or_else(|| "Wayland".into());
                match shm_frame(&buf, title, seq) {
                    Ok(frame) => {
                        if let Err(err) = self.present(frame) {
                            eprintln!("[wawona-windows-host] present: {err}");
                        }
                    }
                    Err(reason) => {
                        eprintln!(
                            "[wawona-windows-host] dropped buffer surface={} id={}: {reason}",
                            buf.surface_id.id, buf.buffer.id.id
                        );
                    }
                }
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u32)
                    .unwrap_or(0);
                core.notify_buffer_consumed(buf.surface_id, Some(buf.buffer.id), stamp);
                core.notify_frame_paced(buf.surface_id, stamp);
            }
            deliver_input(&core, &input, &mut self.keyboard_focus);
            sync_clipboard(&core);
            wait_for_host_work();
        }
        Ok(())
    }

    fn close_surface(&mut self, surface_id: u64) {
        let Some(window) = self.windows.remove(&surface_id) else {
            return;
        };
        // SAFETY: hwnd belongs to this process. DestroyWindow posts WM_DESTROY.
        unsafe {
            let _ = DestroyWindow(window.hwnd);
        }
    }

    fn write_probe(&self, frame: &ShmFrame, backend: &str, presented: u64) {
        let Some(path) = &self.probe else { return };
        let body = format!(
            "frame_seq={}\nmax_seq={}\nbackend={}\npresented={}\nsurface={}\ncorner={}\n",
            frame.frame_seq,
            frame.frame_seq,
            backend,
            presented,
            frame.surface_id,
            frame.corner_seq().unwrap_or(0)
        );
        let _ = std::fs::write(path, body);
    }

    fn write_capture(&self, frame: &ShmFrame) {
        let Some(dir) = &self.capture else { return };
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join(format!("shm-surface-{}.ppm", frame.surface_id));
        if let Err(err) = write_ppm(&path, frame) {
            eprintln!("[wawona-windows-host] capture: {err}");
        } else {
            eprintln!("[wawona-windows-host] capture {}", path.display());
        }
    }
}

fn write_ppm(path: &std::path::Path, frame: &ShmFrame) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{} {}\n255\n", frame.width, frame.height)?;
    for y in 0..frame.height as usize {
        let row = y * frame.stride as usize;
        for x in 0..frame.width as usize {
            let i = row + x * 4;
            if i + 2 >= frame.pixels.len() {
                break;
            }
            file.write_all(&[frame.pixels[i + 2], frame.pixels[i + 1], frame.pixels[i]])?;
        }
    }
    Ok(())
}

unsafe fn register_class() -> windows::core::Result<()> {
    let instance = GetModuleHandleW(None)?;
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wndproc),
        hInstance: instance.into(),
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        lpszClassName: w!("WawonaWaylandPresent"),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(windows::core::Error::from_thread());
    }
    Ok(())
}

unsafe fn create_window(frame: &ShmFrame, kind: &PresentKind) -> windows::core::Result<HWND> {
    let title = format!("Wawona: {} ({})", frame.title, kind.label());
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: frame.width.max(1) as i32,
        bottom: frame.height.max(1) as i32,
    };
    let _ = AdjustWindowRectEx(
        &mut rect,
        WS_OVERLAPPEDWINDOW,
        false,
        WINDOW_EX_STYLE::default(),
    );
    let hwnd = CreateWindowExW(
        Default::default(),
        w!("WawonaWaylandPresent"),
        PCWSTR(wide.as_ptr()),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        (rect.right - rect.left).max(1),
        (rect.bottom - rect.top).max(1),
        None,
        None,
        Some(GetModuleHandleW(None)?.into()),
        None,
    )?;
    apply_dwm(hwnd);
    OPEN_WINDOWS.fetch_add(1, Ordering::SeqCst);
    let _ = ShowWindow(hwnd, SW_SHOW);
    Ok(hwnd)
}

unsafe fn apply_dwm(hwnd: HWND) {
    let dark: i32 = 1;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const i32 as *const c_void,
        size_of::<i32>() as u32,
    );
    // DWMWCP_ROUND = 2. Server 2022 may ignore this; the call is still the Win11 chrome path.
    let corner: i32 = 2;
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner as *const i32 as *const c_void,
        size_of::<i32>() as u32,
    );
}

fn pump_messages() -> bool {
    // SAFETY: PeekMessage/DispatchMessage run on the thread that owns the windows.
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        true
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Ok(map) = last_cpu().lock() {
                if let Some(frame) = map.get(&(hwnd.0 as isize)) {
                    let _ = present_cpu(hwnd, frame);
                }
            }
            let _ = hdc;
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let width = (rect.right - rect.left).max(0) as u32;
            let height = (rect.bottom - rect.top).max(0) as u32;
            if width > 0 && height > 0 {
                if let Some(hit) = surface_hit(hwnd) {
                    emit(HostInput::Resize {
                        surface: hit.surface,
                        width,
                        height,
                    });
                }
            }
            if let Ok(map) = last_cpu().lock() {
                if let Some(frame) = map.get(&(hwnd.0 as isize)) {
                    let _ = present_cpu(hwnd, frame);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
        | WM_MBUTTONDOWN | WM_MBUTTONUP => {
            track_mouse(hwnd);
            pointer_message(hwnd, msg, lparam);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(hit) = surface_hit(hwnd) {
                emit(HostInput::Leave {
                    surface: hit.surface,
                });
            }
            LRESULT(0)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            if let Some(hit) = surface_hit(hwnd) {
                emit(HostInput::Focus {
                    surface: hit.surface,
                    focused: msg == WM_SETFOCUS,
                });
                emit(HostInput::Modifiers {
                    surface: hit.surface,
                    depressed: modifier_mask(),
                });
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
            key_message(hwnd, msg, wparam);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            wheel_message(hwnd, wparam, false);
            LRESULT(0)
        }
        WM_CLOSE => {
            if let Some(hit) = surface_hit(hwnd) {
                emit(HostInput::Close {
                    surface: hit.surface,
                });
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Ok(mut map) = hwnd_surface().lock() {
                map.remove(&(hwnd.0 as isize));
            }
            forget_cpu(hwnd);
            if let Ok(mut map) = hwnd_cursor().lock() {
                map.remove(&(hwnd.0 as isize));
            }
            // The compositor stays up after the last client window closes so a
            // later Wayland client can open a new DWM window.
            let _ = OPEN_WINDOWS.fetch_sub(1, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if let Ok(map) = hwnd_cursor().lock() {
                if let Some(shape) = map.get(&(hwnd.0 as isize)).copied() {
                    // SAFETY: system cursors stay valid for the process lifetime.
                    unsafe {
                        let _ = SetCursor(Some(load_shape_cursor(shape)));
                    }
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn surface_hit(hwnd: HWND) -> Option<SurfaceHit> {
    hwnd_surface().lock().ok()?.get(&(hwnd.0 as isize)).copied()
}

fn emit(event: HostInput) {
    if let Some(queue) = INPUT.get() {
        input::push(queue, event);
    }
}

fn client_point(hwnd: HWND, lparam: LPARAM, hit: SurfaceHit) -> (i32, i32) {
    let raw_x = (lparam.0 as u32 & 0xffff) as i16 as i32;
    let raw_y = ((lparam.0 as u32 >> 16) & 0xffff) as i16 as i32;
    let mut rect = RECT::default();
    // SAFETY: hwnd is the window that received the pointer message.
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    let client_w = (rect.right - rect.left).max(1);
    let client_h = (rect.bottom - rect.top).max(1);
    let x = raw_x.saturating_mul(hit.width as i32) / client_w;
    let y = raw_y.saturating_mul(hit.height as i32) / client_h;
    (
        x.clamp(0, hit.width.saturating_sub(1) as i32),
        y.clamp(0, hit.height.saturating_sub(1) as i32),
    )
}

fn pointer_message(hwnd: HWND, msg: u32, lparam: LPARAM) {
    let Some(hit) = surface_hit(hwnd) else { return };
    let (x, y) = client_point(hwnd, lparam, hit);
    emit(HostInput::Motion {
        surface: hit.surface,
        x,
        y,
    });
    let button = match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP => Some((0x110, msg == WM_LBUTTONDOWN)),
        WM_RBUTTONDOWN | WM_RBUTTONUP => Some((0x111, msg == WM_RBUTTONDOWN)),
        WM_MBUTTONDOWN | WM_MBUTTONUP => Some((0x112, msg == WM_MBUTTONDOWN)),
        _ => None,
    };
    if let Some((button, pressed)) = button {
        if pressed {
            emit(HostInput::Focus {
                surface: hit.surface,
                focused: true,
            });
        }
        emit(HostInput::Button {
            surface: hit.surface,
            button,
            pressed,
        });
    }
}

fn key_message(hwnd: HWND, msg: u32, wparam: WPARAM) {
    let Some(hit) = surface_hit(hwnd) else {
        return;
    };
    emit(HostInput::Focus {
        surface: hit.surface,
        focused: true,
    });
    emit(HostInput::Modifiers {
        surface: hit.surface,
        depressed: modifier_mask(),
    });
    let Some(key) = evdev_key(wparam.0 as u32) else {
        return;
    };
    emit(HostInput::Key {
        surface: hit.surface,
        key,
        pressed: msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN,
    });
}

fn track_mouse(hwnd: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: hwnd is the window that received the pointer message.
    unsafe {
        let _ = TrackMouseEvent(&mut track);
    }
}

fn modifier_mask() -> u32 {
    // SAFETY: GetKeyState reads the calling thread's keyboard state.
    unsafe {
        let mut mask = 0u32;
        if GetKeyState(VK_SHIFT.0 as i32) < 0 {
            mask |= 1;
        }
        if GetKeyState(VK_CONTROL.0 as i32) < 0 {
            mask |= 4;
        }
        if GetKeyState(VK_MENU.0 as i32) < 0 {
            mask |= 8;
        }
        if GetKeyState(VK_LWIN.0 as i32) < 0 || GetKeyState(VK_RWIN.0 as i32) < 0 {
            mask |= 64;
        }
        mask
    }
}

unsafe fn set_window_title(hwnd: HWND, title: &str, backend: &str) {
    let text = format!("Wawona: {title} ({backend})");
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = SetWindowTextW(hwnd, PCWSTR(wide.as_ptr()));
}

unsafe fn load_shape_cursor(shape: u32) -> HCURSOR {
    let id = match shape {
        4 | 16 | 17 => IDC_HAND,
        5 => IDC_APPSTARTING,
        6 => IDC_WAIT,
        8 => IDC_CROSS,
        9 | 10 => IDC_IBEAM,
        13 | 32 => IDC_SIZEALL,
        14 | 15 => IDC_NO,
        18 | 25 | 26 | 30 => IDC_SIZEWE,
        19 | 22 | 27 | 31 => IDC_SIZENS,
        20 | 24 | 29 => IDC_SIZENESW,
        21 | 23 | 28 => IDC_SIZENWSE,
        _ => IDC_ARROW,
    };
    LoadCursorW(None, id).unwrap_or_default()
}

fn evdev_key(vk: u32) -> Option<u32> {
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

fn shm_frame(buf: &wawona::WindowBuffer, title: String, seq: u64) -> Result<ShmFrame, &'static str> {
    let wawona::BufferData::Shm {
        pixels,
        width,
        height,
        format,
        stride,
    } = &buf.buffer.data
    else {
        return Err("buffer is not wl_shm");
    };
    let row = width.saturating_mul(4);
    if *width == 0 || *height == 0 || *stride < row {
        return Err("shm stride is shorter than the surface width");
    }
    let needed = (*stride as usize).saturating_mul(*height as usize);
    if pixels.len() < needed {
        return Err("shm buffer is shorter than stride times height");
    }
    let mut out = pixels.clone();
    let swap_rb = matches!(
        format,
        wawona::BufferFormat::Rgba8888
            | wawona::BufferFormat::Rgbx8888
            | wawona::BufferFormat::Abgr8888
            | wawona::BufferFormat::Xbgr8888
    );
    if swap_rb {
        for px in out.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
    }
    // XRGB and BGRX store an unused byte where the swap chain expects alpha.
    // A zero there makes the window transparent.
    let opaque = matches!(
        format,
        wawona::BufferFormat::Xrgb8888
            | wawona::BufferFormat::Xbgr8888
            | wawona::BufferFormat::Rgbx8888
            | wawona::BufferFormat::Bgrx8888
    );
    if opaque {
        for px in out.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    Ok(ShmFrame {
        surface_id: buf.window_id.id,
        title,
        width: *width,
        height: *height,
        stride: *stride,
        frame_seq: seq,
        pixels: out,
    })
}

fn deliver_input(core: &wawona::WawonaCore, input: &InputQueue, keyboard_focus: &mut Option<u64>) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u32);
    for event in input::take_all(input) {
        let window = wawona::WindowId::new(event.surface());
        match event {
            HostInput::Motion { x, y, .. } => {
                core.inject_pointer_enter(window, f64::from(x), f64::from(y), now);
                core.inject_pointer_motion(window, f64::from(x), f64::from(y), now);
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
                if *keyboard_focus != Some(window.id) {
                    core.inject_keyboard_enter(window, Vec::new());
                    *keyboard_focus = Some(window.id);
                }
                let state = if pressed {
                    wawona::KeyState::Pressed
                } else {
                    wawona::KeyState::Released
                };
                core.inject_key(key, state, now);
            }
            HostInput::Focus { focused, .. } => {
                if focused {
                    if *keyboard_focus != Some(window.id) {
                        core.inject_keyboard_enter(window, Vec::new());
                        *keyboard_focus = Some(window.id);
                    }
                    core.inject_pointer_enter(window, 0.0, 0.0, now);
                } else {
                    core.inject_keyboard_leave(window);
                    core.inject_pointer_leave(window, now);
                    if *keyboard_focus == Some(window.id) {
                        *keyboard_focus = None;
                    }
                }
            }
            HostInput::Leave { .. } => core.inject_pointer_leave(window, now),
            HostInput::Resize { width, height, .. } => core.resize_window(window, width, height),
            HostInput::Close { .. } => {
                let _ = core.request_window_close(window);
            }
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
                let axis = if horizontal {
                    wawona::PointerAxis::Horizontal
                } else {
                    wawona::PointerAxis::Vertical
                };
                // Win32 wheel delta is 120 per notch. Wayland axis is the opposite sign
                // of the usual Windows scroll direction for vertical wheels.
                let value = f64::from(-delta) / 12.0;
                let discrete = -delta / 120;
                core.inject_pointer_axis(
                    window,
                    axis,
                    value,
                    discrete,
                    wawona::AxisSource::Wheel,
                    now,
                );
            }
        }
        core.inject_pointer_frame(window);
    }
}

pub fn primary_output() -> (u32, u32, f32) {
    // SAFETY: GetSystemMetrics reads the primary display size for this session.
    unsafe {
        let width = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
        let height = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;
        (width, height, 1.0)
    }
}

fn wheel_message(hwnd: HWND, wparam: WPARAM, horizontal: bool) {
    let Some(hit) = surface_hit(hwnd) else {
        return;
    };
    let delta = ((wparam.0 >> 16) as u16) as i16 as i32;
    emit(HostInput::Wheel {
        surface: hit.surface,
        delta,
        horizontal,
    });
}

fn wait_for_host_work() {
    // SAFETY: this runs on the window thread and only waits for queued messages.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::MsgWaitForMultipleObjects(
            None,
            false,
            8,
            windows::Win32::UI::WindowsAndMessaging::QS_ALLINPUT,
        );
    }
}

fn sync_clipboard(core: &wawona::WawonaCore) {
    use std::sync::Mutex;
    static LAST: OnceLock<Mutex<String>> = OnceLock::new();
    let last = LAST.get_or_init(|| Mutex::new(String::new()));
    if let Some(text) = core.poll_clipboard_text() {
        if set_windows_clipboard(&text).is_ok() {
            if let Ok(mut slot) = last.lock() {
                *slot = text;
            }
        }
    }
    if let Some(text) = windows_clipboard_text() {
        if let Ok(mut slot) = last.lock() {
            if *slot != text {
                slot.clone_from(&text);
                core.set_clipboard_text(text);
            }
        }
    }
}

fn windows_clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    // SAFETY: clipboard open/close are paired, and the lock is released before close.
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok();
        let text = handle.and_then(|handle| {
            let global = HGLOBAL(handle.0);
            let ptr = GlobalLock(global) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 {
                len += 1;
                if len > 1_000_000 {
                    break;
                }
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(global);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

fn set_windows_clipboard(text: &str) -> windows::core::Result<()> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the allocated global is either handed to the clipboard or left owned here.
    unsafe {
        OpenClipboard(None)?;
        EmptyClipboard()?;
        let bytes = wide.len() * 2;
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
        let ptr = GlobalLock(global) as *mut u16;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(global);
        let result = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(global.0)));
        let _ = CloseClipboard();
        result.map(|_| ())
    }
}
