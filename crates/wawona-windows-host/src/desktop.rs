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
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    LoadCursorW, PeekMessageW, PostQuitMessage, RegisterClassW,
    ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, IDC_ARROW,
    MSG, PM_REMOVE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_PAINT, WM_SIZE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE,
};

use crate::frame::ShmFrame;
use crate::present::{present_cpu, GpuDevice, GpuWindow, PresentKind};

static LAST_CPU: OnceLock<Mutex<HashMap<isize, ShmFrame>>> = OnceLock::new();
static OPEN_WINDOWS: AtomicUsize = AtomicUsize::new(0);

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
}

impl Desktop {
    pub fn new(mode: &str, probe: Option<std::path::PathBuf>, capture: Option<std::path::PathBuf>) -> Self {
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
        }
    }

    pub fn run(&mut self, frames: Receiver<ShmFrame>) -> windows::core::Result<()> {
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
            while let Ok(frame) = frames.try_recv() {
                got = true;
                if let Err(err) = self.present(frame) {
                    eprintln!("[wawona-windows-host] present: {err}");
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
            let use_cpu = self.force_cpu || (self.prefer_cpu && id != 1) || id == 2 && self.gpu.is_none();
            let kind = if use_cpu || self.gpu.is_none() {
                PresentKind::Cpu
            } else if id == 2 {
                // Second toplevel proves the CPU SHM path beside the GPU window.
                PresentKind::Cpu
            } else {
                PresentKind::Gpu {
                    warp: self.gpu.as_ref().map(|g| g.warp).unwrap_or(true),
                }
            };
            // SAFETY: the window class is registered and this runs on the UI thread.
            let hwnd = unsafe { create_window(&frame, &kind)? };
            let gpu = if matches!(kind, PresentKind::Gpu { .. }) {
                self.gpu.as_ref().and_then(|device| device.window(hwnd, frame.width, frame.height).ok())
            } else {
                None
            };
            let kind = if gpu.is_some() { kind } else { PresentKind::Cpu };
            eprintln!(
                "[wawona-windows-host] window surface={} {}x{} backend={}",
                id,
                frame.width,
                frame.height,
                kind.label()
            );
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
    let hwnd = CreateWindowExW(
        Default::default(),
        w!("WawonaWaylandPresent"),
        PCWSTR(wide.as_ptr()),
        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        frame.width as i32 + 16,
        frame.height as i32 + 40,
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
            if let Ok(map) = last_cpu().lock() {
                if let Some(frame) = map.get(&(hwnd.0 as isize)) {
                    let _ = present_cpu(hwnd, frame);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            forget_cpu(hwnd);
            if OPEN_WINDOWS.fetch_sub(1, Ordering::SeqCst) <= 1 {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}
