//! Native Win32 windows, one per Wayland toplevel, with DWM chrome.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, EnumDisplaySettingsW, GetMonitorInfoW, InvalidateRect,
    MonitorFromPoint, MonitorFromWindow, ScreenToClient, DEVMODEW, ENUM_CURRENT_SETTINGS, HMONITOR,
    MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos, GetSystemMetrics, GetWindowRect,
    LoadCursorW, PeekMessageW, RegisterClassW, SendMessageW, SetCursor, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWL_EXSTYLE, GWL_STYLE, HCURSOR,
    HTCAPTION, HWND_TOP, ICONINFO, IDC_APPSTARTING, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM,
    IDC_NO, IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_WAIT, MSG,
    PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SPI_GETKEYBOARDDELAY, SPI_GETKEYBOARDSPEED,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST,
    WM_NCLBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS, WM_SIZE,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_IME_STARTCOMPOSITION: u32 = 0x010D;
const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
const WM_IME_COMPOSITION: u32 = 0x010F;
const WM_IME_CHAR: u32 = 0x0286;
const WM_CHAR: u32 = 0x0102;
const WM_ACTIVATE: u32 = 0x0006;
const WM_CANCELMODE: u32 = 0x001F;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WA_INACTIVE: u32 = 0;

use crate::decoration::{self, HostDecorationPolicy};
use crate::frame::{HostEvent, ShmFrame};
use crate::input::{self, HostInput, InputQueue};
use crate::present::{present_cpu, present_layered, GpuDevice, GpuWindow, PresentKind};
use wawona::DecorationMode;

static LAST_CPU: OnceLock<Mutex<HashMap<isize, ShmFrame>>> = OnceLock::new();
static OPEN_WINDOWS: AtomicUsize = AtomicUsize::new(0);
static INPUT: OnceLock<InputQueue> = OnceLock::new();
static DRAG_CORE: OnceLock<std::sync::Arc<wawona::WawonaCore>> = OnceLock::new();
static LAST_DROP_OK: AtomicBool = AtomicBool::new(false);
static HWND_SURFACE: OnceLock<Mutex<HashMap<isize, SurfaceHit>>> = OnceLock::new();
static HWND_CURSOR: OnceLock<Mutex<HashMap<isize, u32>>> = OnceLock::new();
static HWND_CSD: OnceLock<Mutex<HashMap<isize, bool>>> = OnceLock::new();
static SIZE_SYNC: AtomicUsize = AtomicUsize::new(0);
static EXTERNAL_RESIZE: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
static PRESS_SURFACE: AtomicU64 = AtomicU64::new(0);
static CSD_RESIZE: OnceLock<Mutex<Option<CsdResize>>> = OnceLock::new();
static CSD_GEOMETRY: OnceLock<Mutex<HashMap<u64, CsdGeometry>>> = OnceLock::new();

#[derive(Clone, Copy)]
struct CsdResize {
    hwnd: isize,
    surface: u64,
    edge: wawona::ResizeEdge,
    origin_x: i32,
    origin_y: i32,
    start: RECT,
    geom_w: i32,
    geom_h: i32,
    scale: f32,
    limits: (i32, i32, i32, i32),
}

#[derive(Clone, Copy)]
struct CsdGeometry {
    geom_w: i32,
    geom_h: i32,
    buffer_w: u32,
    buffer_h: u32,
    limits: (i32, i32, i32, i32),
}

#[derive(Clone, Copy)]
struct SurfaceHit {
    surface: u64,
    width: u32,
    height: u32,
    scale: f32,
    popup: bool,
}

#[derive(Clone, Copy)]
struct PopupPlace {
    parent_id: u64,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

fn hwnd_surface() -> &'static Mutex<HashMap<isize, SurfaceHit>> {
    HWND_SURFACE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn surface_id(hwnd: HWND) -> Option<u64> {
    surface_hit(hwnd).map(|hit| hit.surface)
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
    scale: f32,
    monitor: String,
    decoration: DecorationMode,
}

#[derive(Clone, Debug)]
pub struct HostOutput {
    pub name: String,
    pub logical_width: u32,
    pub logical_height: u32,
    pub physical_width: u32,
    pub physical_height: u32,
    pub scale: f32,
    pub refresh_mhz: u32,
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
    popups: HashMap<u64, PopupPlace>,
    /// Mode from the last decoration event. Applied to the HWND on the next commit.
    pending_decoration: HashMap<u64, DecorationMode>,
    decoration_policy: HostDecorationPolicy,
    clients: HashMap<u32, crate::session_identity::ClientIdentity>,
    window_owner: HashMap<u64, u64>,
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
            popups: HashMap::new(),
            pending_decoration: HashMap::new(),
            decoration_policy: HostDecorationPolicy::from_env(),
            clients: HashMap::new(),
            window_owner: HashMap::new(),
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
        self.present_frame(frame, false)
    }

    fn committed_decoration(&self, id: u64) -> DecorationMode {
        if !self.smithay_windows {
            return DecorationMode::ServerSide;
        }
        self.pending_decoration
            .get(&id)
            .copied()
            .unwrap_or_else(|| decoration::initial_mode(self.decoration_policy))
    }

    fn present_frame(&mut self, frame: ShmFrame, rebuilt: bool) -> windows::core::Result<()> {
        let id = frame.surface_id;
        let mode = self.committed_decoration(id);
        if !self.windows.contains_key(&id) {
            let use_cpu = self.force_cpu
                || (self.prefer_cpu && id != 1)
                || (!self.smithay_windows && id == 2 && self.gpu.is_none());
            let kind = if use_cpu
                || self.gpu.is_none()
                || (self.smithay_windows && mode == DecorationMode::ClientSide)
            {
                // CSD keeps the layered SHM path so shadow alpha survives.
                PresentKind::Cpu
            } else if !self.smithay_windows && id == 2 {
                // Second demo toplevel proves the CPU SHM path beside the GPU window.
                PresentKind::Cpu
            } else {
                PresentKind::Gpu {
                    warp: self.gpu.as_ref().map(|g| g.warp).unwrap_or(true),
                }
            };
            let popup = self.popups.get(&id).copied();
            let owner = popup.and_then(|place| self.windows.get(&place.parent_id).map(|w| w.hwnd));
            if popup.is_some() && owner.is_none() {
                return Ok(());
            }
            // SAFETY: the window class is registered and this runs on the UI thread.
            let hwnd = unsafe { create_window(&frame, &kind, owner, mode)? };
            if let (Some(place), Some(parent)) = (popup, owner) {
                // SAFETY: both windows belong to this process.
                unsafe {
                    place_popup(hwnd, parent, place);
                }
            }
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
                "[wawona-windows-host] window surface={} {}x{} backend={} decoration={}",
                id,
                frame.width,
                frame.height,
                kind.label(),
                decoration::mode_label(mode)
            );
            // SAFETY: hwnd is the window just created for this surface.
            unsafe {
                set_window_title(hwnd, &frame.title, kind.label());
            }
            let monitor = monitor_for_window(hwnd);
            if popup.is_none() {
                crate::drop::register(hwnd, id);
            }
            IDENTITY_DIRTY.store(true, Ordering::SeqCst);
            self.windows.insert(
                id,
                HostWindow {
                    hwnd,
                    gpu,
                    last: None,
                    kind,
                    presented: 0,
                    scale: monitor.scale,
                    monitor: monitor.name,
                    decoration: mode,
                },
            );
        } else if self
            .windows
            .get(&id)
            .is_some_and(|window| window.decoration != mode)
            && !self.popups.contains_key(&id)
        {
            self.apply_committed_decoration(id, mode, frame.width, frame.height)?;
        }
        self.sync_client_size(id, frame.width, frame.height);
        let popup_parent = self.popups.get(&id).and_then(|place| {
            self.windows
                .get(&place.parent_id)
                .map(|parent| (parent.hwnd, *place))
        });
        let presented_now = {
            let gpu_device = self.gpu.as_ref();
            let Some(window) = self.windows.get_mut(&id) else {
                return Ok(());
            };
            let csd = window.decoration == DecorationMode::ClientSide && self.smithay_windows;
            let gpu_result = if csd {
                None
            } else if let (Some(device), Some(gpu_window)) = (gpu_device, window.gpu.as_mut()) {
                Some(gpu_window.present(device, &frame))
            } else {
                None
            };
            let lost = gpu_result
                .as_ref()
                .and_then(|result| result.as_ref().err())
                .is_some_and(crate::present::is_device_lost)
                || gpu_device.is_some_and(GpuDevice::device_removed);
            let ok = match gpu_result {
                Some(Ok(())) => true,
                Some(Err(_)) if lost => false,
                _ if csd && !frame.pixels.is_empty() => {
                    present_layered(window.hwnd, &frame).is_ok()
                }
                _ => present_cpu(window.hwnd, &frame).is_ok(),
            };
            if !ok && !lost {
                let fallback = if csd && !frame.pixels.is_empty() {
                    present_layered(window.hwnd, &frame)
                } else {
                    present_cpu(window.hwnd, &frame)
                };
                if fallback.is_err() {
                    return Err(windows::core::Error::from_thread());
                }
                window.kind = PresentKind::Cpu;
                window.gpu = None;
            }
            if lost {
                None
            } else {
                window.presented += 1;
                window.last = Some(frame.clone());
                if let Some((parent, place)) = popup_parent {
                    // SAFETY: both windows belong to this process.
                    unsafe {
                        place_popup(window.hwnd, parent, place);
                    }
                }
                // SAFETY: hwnd belongs to this process and stays valid while the surface is mapped.
                unsafe {
                    set_window_title(window.hwnd, &frame.title, window.kind.label());
                }
                if let Ok(mut map) = hwnd_surface().lock() {
                    map.insert(
                        window.hwnd.0 as isize,
                        SurfaceHit {
                            surface: id,
                            width: logical_extent(frame.width, window.scale),
                            height: logical_extent(frame.height, window.scale),
                            scale: window.scale,
                            popup: self.popups.contains_key(&id),
                        },
                    );
                }
                if window.gpu.is_none() || csd {
                    remember_cpu(window.hwnd, &frame);
                }
                // SAFETY: hwnd belongs to this process and stays valid while the surface is mapped.
                unsafe {
                    let _ = InvalidateRect(Some(window.hwnd), None, false);
                }
                Some((window.kind.label(), window.presented))
            }
        };
        let Some((kind_label, presented)) = presented_now else {
            if rebuilt {
                return Err(windows::core::Error::from_thread());
            }
            self.rebuild_gpu();
            return self.present_frame(frame, true);
        };
        if frame.frame_seq > self.last_seq {
            self.last_seq = frame.frame_seq;
            self.write_probe(&frame, kind_label, presented);
        }
        if presented >= 1 {
            self.write_capture(&frame);
        }
        Ok(())
    }

    fn present_mapped_identity(
        &mut self,
        core: &wawona::WawonaCore,
        window_id: u64,
        nodes: &[wawona::RenderNode],
        title: &str,
        seq: u64,
        scale: f32,
        scene_damage: &[wawona::Rect],
    ) -> windows::core::Result<Option<Vec<SceneLayer>>> {
        if nodes.len() != 1
            || self.capture.is_some()
            || self.gpu.is_none()
            || self.force_cpu
            || self.committed_decoration(window_id) == DecorationMode::ClientSide
        {
            return Ok(None);
        }
        let node = &nodes[0];
        let identity = node.content_rect.x == 0.0
            && node.content_rect.y == 0.0
            && (node.content_rect.w - 1.0).abs() < f32::EPSILON
            && (node.content_rect.h - 1.0).abs() < f32::EPSILON;
        if !identity || node.x != node.anchor_output_x || node.y != node.anchor_output_y {
            return Ok(None);
        }
        let prepared = core.with_surface_shm(node.surface_id, |map| {
            let direct = !map.force_opaque
                && matches!(
                    map.format,
                    wawona::BufferFormat::Argb8888 | wawona::BufferFormat::Bgra8888
                );
            let layer = layer_from_node(node, &map, scale);
            if !direct || layer.dest_w != map.width || layer.dest_h != map.height {
                return None;
            }
            Some((
                map.width,
                map.height,
                map.stride,
                map.surface_id,
                map.buffer_id,
                window_damage(
                    scene_damage,
                    node.anchor_output_x,
                    node.anchor_output_y,
                    scale,
                    map.width,
                    map.height,
                ),
            ))
        });
        let Some(Some((width, height, stride, surface_id, buffer_id, damage))) = prepared else {
            return Ok(None);
        };
        if !self.windows.contains_key(&window_id) {
            let stub = ShmFrame {
                surface_id: window_id,
                title: title.to_string(),
                width,
                height,
                stride,
                frame_seq: seq,
                pixels: Vec::new(),
                damage: Vec::new(),
            };
            self.present_frame(stub, false)?;
        }
        let gpu_device = self.gpu.as_ref();
        let Some(window) = self.windows.get_mut(&window_id) else {
            return Ok(None);
        };
        let Some(device) = gpu_device else {
            return Ok(None);
        };
        let Some(gpu_window) = window.gpu.as_mut() else {
            return Ok(None);
        };
        let uploaded = core.with_surface_shm(surface_id, |map| {
            gpu_window.present_pixels(
                device, map.width, map.height, map.stride, map.pixels, &damage,
            )
        });
        match uploaded {
            Some(Ok(())) => {}
            Some(Err(err)) if crate::present::is_device_lost(&err) || device.device_removed() => {
                return Ok(None);
            }
            Some(Err(err)) => return Err(err),
            None => return Ok(None),
        }
        window.presented += 1;
        window.last = Some(ShmFrame {
            surface_id: window_id,
            title: title.to_string(),
            width,
            height,
            stride,
            frame_seq: seq,
            pixels: Vec::new(),
            damage: Vec::new(),
        });
        if let Ok(mut map) = hwnd_surface().lock() {
            map.insert(
                window.hwnd.0 as isize,
                SurfaceHit {
                    surface: window_id,
                    width: logical_extent(width, window.scale),
                    height: logical_extent(height, window.scale),
                    scale: window.scale,
                    popup: self.popups.contains_key(&window_id),
                },
            );
        }
        // SAFETY: hwnd belongs to this process and stays valid while the surface is mapped.
        unsafe {
            set_window_title(window.hwnd, title, window.kind.label());
            let _ = InvalidateRect(Some(window.hwnd), None, false);
        }
        Ok(Some(vec![(surface_id, buffer_id)]))
    }

    fn apply_committed_decoration(
        &mut self,
        id: u64,
        mode: DecorationMode,
        width: u32,
        height: u32,
    ) -> windows::core::Result<()> {
        let Some(window) = self.windows.get_mut(&id) else {
            return Ok(());
        };
        let hwnd = window.hwnd;
        // Mark CSD before the style change. SetWindowPos sends WM_SIZE
        // synchronously, and that message must not become a host resize.
        if let Ok(mut map) = hwnd_csd().lock() {
            map.insert(hwnd.0 as isize, mode == DecorationMode::ClientSide);
        }
        // SAFETY: hwnd belongs to this process and the UI thread owns the style change.
        unsafe {
            SIZE_SYNC.store(1, Ordering::SeqCst);
            let styled = apply_decoration_style(hwnd, mode, width, height);
            SIZE_SYNC.store(0, Ordering::SeqCst);
            styled?;
        }
        window.decoration = mode;
        window.gpu = None;
        if mode == DecorationMode::ServerSide && !self.force_cpu && !self.prefer_cpu {
            window.gpu = self
                .gpu
                .as_ref()
                .and_then(|device| device.window(hwnd, width, height).ok());
            window.kind = if window.gpu.is_some() {
                PresentKind::Gpu {
                    warp: self.gpu.as_ref().map(|device| device.warp).unwrap_or(true),
                }
            } else {
                PresentKind::Cpu
            };
        } else {
            window.kind = PresentKind::Cpu;
        }
        eprintln!(
            "[wawona-windows-host] decoration surface={} committed {}",
            id,
            decoration::mode_label(mode)
        );
        Ok(())
    }

    fn sync_ime(&self, core: &wawona::WawonaCore) {
        let Some(id) = self.keyboard_focus else {
            return;
        };
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let enabled = core.text_input_is_enabled();
        let (_hint, purpose) = core.text_input_get_content_type();
        let hidden = purpose == 8 || purpose == 9;
        let cursor = core.text_input_get_cursor_rect();
        let origin = if hwnd_is_csd(window.hwnd) {
            core.window_geometry_origin(wawona::WindowId::new(id))
        } else {
            (0, 0)
        };
        crate::ime::sync_focus(window.hwnd, enabled, hidden, cursor, window.scale, origin);
    }

    fn sync_client_size(&self, id: u64, width: u32, height: u32) {
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        if self.popups.contains_key(&id) || width == 0 || height == 0 {
            return;
        }
        // SAFETY: hwnd belongs to this process.
        unsafe {
            let mut client = RECT::default();
            let _ = GetClientRect(window.hwnd, &mut client);
            let client_w = (client.right - client.left).max(0) as u32;
            let client_h = (client.bottom - client.top).max(0) as u32;
            if client_w == width && client_h == height {
                clear_external_resize(id);
                return;
            }
            // A gate or user resize changes the HWND before the client commits
            // the matching buffer. Snapping back to the previous buffer makes
            // WM_SIZE report the old size and the resize is lost.
            if external_resize_pending(id, window.last.as_ref(), width, height) {
                return;
            }
            SIZE_SYNC.store(1, Ordering::SeqCst);
            let _ = resize_hwnd_client(window.hwnd, window.decoration, width, height);
            SIZE_SYNC.store(0, Ordering::SeqCst);
        }
    }

    fn activate_surface(&self, surface_id: u64) {
        let Some(window) = self.windows.get(&surface_id) else {
            return;
        };
        // SAFETY: hwnd belongs to this process.
        unsafe {
            let _ = SetForegroundWindow(window.hwnd);
            let _ = SetWindowPos(
                window.hwnd,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
    }

    fn show_window(
        &self,
        surface_id: u64,
        command: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD,
    ) {
        let Some(window) = self.windows.get(&surface_id) else {
            return;
        };
        // SAFETY: hwnd belongs to this process.
        unsafe {
            let _ = ShowWindow(window.hwnd, command);
        }
        IDENTITY_DIRTY.store(true, Ordering::SeqCst);
    }

    fn begin_csd_move(&self, surface_id: u64) {
        let Some(window) = self.windows.get(&surface_id) else {
            return;
        };
        if window.decoration != DecorationMode::ClientSide {
            return;
        }
        // SAFETY: the client requested a move from a button serial the compositor already accepted.
        unsafe {
            let _ = ReleaseCapture();
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            let packed = ((point.y as u32) << 16) | (point.x as u32 & 0xffff);
            let _ = SendMessageW(
                window.hwnd,
                WM_NCLBUTTONDOWN,
                Some(WPARAM(HTCAPTION as usize)),
                Some(LPARAM(packed as isize)),
            );
        }
    }

    fn begin_csd_resize(&self, surface_id: u64, edge: wawona::ResizeEdge) {
        let Some(window) = self.windows.get(&surface_id) else {
            return;
        };
        if window.decoration != DecorationMode::ClientSide {
            return;
        }
        // The resize request can arrive after the button is already up. Starting
        // a grab then leaves the window following later mouse motion.
        if PRESS_SURFACE.load(Ordering::SeqCst) != surface_id {
            return;
        }
        // SAFETY: cursor and window rect are read on the UI thread.
        unsafe {
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            let mut start = RECT::default();
            let _ = GetWindowRect(window.hwnd, &mut start);
            let geometry = csd_geometry()
                .lock()
                .ok()
                .and_then(|map| map.get(&surface_id).copied());
            let Some(geometry) = geometry else {
                return;
            };
            if let Ok(mut drag) = csd_resize().lock() {
                *drag = Some(CsdResize {
                    hwnd: window.hwnd.0 as isize,
                    surface: surface_id,
                    edge,
                    origin_x: point.x,
                    origin_y: point.y,
                    start,
                    geom_w: geometry.geom_w,
                    geom_h: geometry.geom_h,
                    scale: window.scale,
                    limits: geometry.limits,
                });
            }
            let _ = SetCapture(window.hwnd);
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
        let _ = DRAG_CORE.set(core.clone());
        crate::drop::bind_core(core.clone());
        crate::clipboard::start();
        let mut titles = HashMap::<u64, String>::new();
        let mut seq = 0u64;
        let stats = std::env::var_os("WWN_IDENTITY_STATS").is_some();
        let mut frame_us = Vec::new();
        let session = crate::session_identity::session_dir();
        let close_inbox = session
            .as_ref()
            .map(|dir| crate::session_identity::CloseInbox::start(dir));
        if let Some(dir) = session.as_ref() {
            crate::session_identity::start(dir);
        }
        IDENTITY_DIRTY.store(session.is_some(), Ordering::SeqCst);
        loop {
            let frame_started = Instant::now();
            if !pump_messages() {
                break;
            }
            if machine_stop_requested() {
                eprintln!("[wawona-windows-host] machine stop requested");
                break;
            }
            let _ = core.dispatch_events(8);
            self.sync_window_outputs(&core);
            for event in core.poll_client_events() {
                match event {
                    wawona::ClientEvent::Connected { client_id, pid } => {
                        self.clients.insert(
                            client_id.id,
                            crate::session_identity::ClientIdentity {
                                peer_pid: pid,
                                peer_created: crate::session_identity::peer_created(pid),
                            },
                        );
                    }
                    wawona::ClientEvent::Disconnected { client_id } => {
                        self.clients.remove(&client_id.id);
                    }
                }
                IDENTITY_DIRTY.store(true, Ordering::SeqCst);
            }
            if let Some(inbox) = close_inbox.as_ref() {
                for window_id in inbox.drain() {
                    if self.window_owner.contains_key(&window_id) {
                        let _ = core.request_window_close(wawona::WindowId::new(window_id));
                    } else {
                        eprintln!(
                            "[wawona-windows-host] close request ignored for unowned window {window_id}"
                        );
                    }
                }
            }
            for event in core.poll_window_events() {
                match event {
                    wawona::WindowEvent::Created { window_id, config } => {
                        titles.insert(window_id.id, config.title);
                        self.window_owner
                            .insert(window_id.id, config.owner_client_internal_id);
                        IDENTITY_DIRTY.store(true, Ordering::SeqCst);
                        self.pending_decoration
                            .insert(window_id.id, config.decoration_mode);
                        eprintln!(
                            "[wawona-windows-host] decoration surface={} created {}",
                            window_id.id,
                            decoration::mode_label(config.decoration_mode)
                        );
                    }
                    wawona::WindowEvent::DecorationModeChanged { window_id, mode } => {
                        // HWND chrome follows the next committed buffer, after the client acks.
                        self.pending_decoration.insert(window_id.id, mode);
                        eprintln!(
                            "[wawona-windows-host] decoration surface={} pending {}",
                            window_id.id,
                            decoration::mode_label(mode)
                        );
                    }
                    wawona::WindowEvent::MoveRequested { window_id, .. } => {
                        self.begin_csd_move(window_id.id);
                    }
                    wawona::WindowEvent::ResizeRequested {
                        window_id, edge, ..
                    } => {
                        self.begin_csd_resize(window_id.id, edge);
                    }
                    wawona::WindowEvent::MinimizeRequested { window_id } => {
                        self.show_window(window_id.id, SW_MINIMIZE);
                    }
                    wawona::WindowEvent::MaximizeRequested { window_id } => {
                        self.show_window(window_id.id, SW_MAXIMIZE);
                    }
                    wawona::WindowEvent::UnmaximizeRequested { window_id } => {
                        self.show_window(window_id.id, SW_RESTORE);
                    }
                    wawona::WindowEvent::TitleChanged { window_id, title } => {
                        titles.insert(window_id.id, title);
                    }
                    wawona::WindowEvent::PopupCreated {
                        window_id,
                        parent_id,
                        x,
                        y,
                        width,
                        height,
                    } => {
                        titles.entry(window_id.id).or_insert_with(|| "Popup".into());
                        self.popups.insert(
                            window_id.id,
                            PopupPlace {
                                parent_id: parent_id.id,
                                x,
                                y,
                                width,
                                height,
                            },
                        );
                    }
                    wawona::WindowEvent::PopupRepositioned {
                        window_id,
                        x,
                        y,
                        width,
                        height,
                    } => {
                        if let Some(place) = self.popups.get_mut(&window_id.id) {
                            place.x = x;
                            place.y = y;
                            place.width = width;
                            place.height = height;
                        }
                    }
                    wawona::WindowEvent::Destroyed { window_id } => {
                        titles.remove(&window_id.id);
                        self.popups.remove(&window_id.id);
                        self.pending_decoration.remove(&window_id.id);
                        self.window_owner.remove(&window_id.id);
                        self.close_surface(window_id.id);
                        IDENTITY_DIRTY.store(true, Ordering::SeqCst);
                    }
                    wawona::WindowEvent::Activated { window_id } => {
                        self.activate_surface(window_id.id);
                    }
                    wawona::WindowEvent::Deactivated { window_id } => {
                        core.set_window_activated(window_id, false, true);
                    }
                    _ => {}
                }
            }
            let pending = core.take_pending_commits();
            let scene = core.get_render_scene();
            let scene_damage = scene.damage.clone();
            let mut presented = HashMap::<u64, Vec<(wawona::SurfaceId, wawona::BufferId)>>::new();
            let mut order = Vec::new();
            let mut groups: HashMap<u64, Vec<wawona::RenderNode>> = HashMap::new();
            for node in scene.nodes {
                if node.window_id.id == 0 {
                    continue;
                }
                if !groups.contains_key(&node.window_id.id) {
                    order.push(node.window_id.id);
                }
                groups.entry(node.window_id.id).or_default().push(node);
            }
            for window_id in order {
                let Some(nodes) = groups.get(&window_id) else {
                    continue;
                };
                seq = seq.saturating_add(1);
                let title = titles
                    .get(&window_id)
                    .cloned()
                    .unwrap_or_else(|| "Wayland".into());
                let scale = self
                    .windows
                    .get(&window_id)
                    .map(|window| window.scale)
                    .unwrap_or_else(|| primary_output().scale);
                match self.present_mapped_identity(
                    &core,
                    window_id,
                    nodes,
                    &title,
                    seq,
                    scale,
                    &scene_damage,
                ) {
                    Ok(Some(surfaces)) => {
                        presented.insert(window_id, surfaces);
                        continue;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        eprintln!("[wawona-windows-host] present: {err}");
                        continue;
                    }
                }
                match composite_window(&core, window_id, nodes, title, seq, scale, &scene_damage) {
                    Ok(Some((frame, surfaces))) => {
                        remember_csd_geometry(&core, frame.surface_id, frame.width, frame.height);
                        if let Err(err) = self.present(frame) {
                            eprintln!("[wawona-windows-host] present: {err}");
                        } else {
                            presented.insert(window_id, surfaces);
                        }
                    }
                    Ok(None) => {}
                    Err(reason) => {
                        eprintln!(
                            "[wawona-windows-host] dropped scene window={window_id}: {reason}"
                        );
                    }
                }
            }
            for buf in &pending {
                if presented.contains_key(&buf.window_id.id) {
                    continue;
                }
                if groups.contains_key(&buf.window_id.id) {
                    continue;
                }
                seq = seq.saturating_add(1);
                let title = titles
                    .get(&buf.window_id.id)
                    .cloned()
                    .unwrap_or_else(|| "Wayland".into());
                match mapped_frame(&core, buf.surface_id, title, seq) {
                    Ok(frame) => {
                        if let Err(err) = self.present(frame) {
                            eprintln!("[wawona-windows-host] present: {err}");
                        } else {
                            presented
                                .entry(buf.window_id.id)
                                .or_default()
                                .push((buf.surface_id, buf.buffer_id));
                        }
                    }
                    Err(reason) => {
                        eprintln!(
                            "[wawona-windows-host] dropped buffer surface={} id={}: {reason}",
                            buf.surface_id.id, buf.buffer_id.id
                        );
                    }
                }
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u32)
                .unwrap_or(0);
            let mut released = Vec::new();
            for buf in pending {
                core.notify_buffer_consumed(buf.surface_id, Some(buf.buffer_id), stamp);
                if presented.values().any(|surfaces| {
                    surfaces
                        .iter()
                        .any(|(surface, _)| surface.id == buf.surface_id.id)
                }) {
                    core.notify_frame_paced(buf.surface_id, stamp);
                }
                released.push(buf.surface_id.id);
            }
            for surfaces in presented.values() {
                for (surface_id, buffer_id) in surfaces {
                    if !released.contains(&surface_id.id) {
                        core.notify_buffer_consumed(*surface_id, Some(*buffer_id), stamp);
                    }
                    core.notify_frame_paced(*surface_id, stamp);
                }
            }
            deliver_input(&core, &input, &mut self.keyboard_focus);
            self.sync_ime(&core);
            sync_client_cursor(&core);
            crate::clipboard::sync(&core, self.keyboard_focus.is_some());
            if IDENTITY_DIRTY.swap(false, Ordering::SeqCst) {
                if let Some(dir) = session.as_ref() {
                    let hwnds = self
                        .windows
                        .iter()
                        .map(|(id, window)| (*id, window.hwnd))
                        .collect();
                    crate::session_identity::publish(
                        dir,
                        &self.clients,
                        &self.window_owner,
                        &hwnds,
                    );
                }
            }
            if stats {
                frame_us.push(frame_started.elapsed().as_micros() as u64);
            }
            wait_for_host_work(None);
        }
        if let Some(inbox) = close_inbox.as_ref() {
            inbox.stop();
        }
        if stats && !frame_us.is_empty() {
            frame_us.sort_unstable();
            let idx = ((frame_us.len() - 1) as f64 * 0.99).round() as usize;
            eprintln!(
                "[wawona-windows-host] identity frames={} p99_us={} writes={}",
                frame_us.len(),
                frame_us[idx],
                crate::session_identity::write_count()
            );
        }
        crate::session_identity::stop();
        crate::clipboard::stop();
        Ok(())
    }

    fn rebuild_gpu(&mut self) {
        eprintln!("[wawona-windows-host] D3D11 device lost; rebuilding");
        self.gpu = GpuDevice::open().ok();
        let frames: Vec<(u64, HWND, u32, u32)> = self
            .windows
            .iter()
            .map(|(id, window)| {
                let (width, height) = window
                    .last
                    .as_ref()
                    .map(|frame| (frame.width, frame.height))
                    .unwrap_or((1, 1));
                (*id, window.hwnd, width, height)
            })
            .collect();
        for (id, hwnd, width, height) in frames {
            let gpu = self
                .gpu
                .as_ref()
                .and_then(|device| device.window(hwnd, width, height).ok());
            if let Some(window) = self.windows.get_mut(&id) {
                if gpu.is_some() {
                    window.kind = PresentKind::Gpu {
                        warp: self.gpu.as_ref().map(|device| device.warp).unwrap_or(true),
                    };
                }
                window.gpu = gpu;
            }
        }
    }

    fn sync_window_outputs(&mut self, core: &wawona::WawonaCore) {
        let primary = primary_output();
        let mut updates = Vec::new();
        for (window_id, window) in &self.windows {
            let monitor = monitor_for_window(window.hwnd);
            if monitor.name != window.monitor || (monitor.scale - window.scale).abs() > 0.01 {
                updates.push((*window_id, monitor));
            }
        }
        for (window_id, monitor) in updates {
            if let Some(window) = self.windows.get_mut(&window_id) {
                window.scale = monitor.scale;
                window.monitor = monitor.name.clone();
            }
            if monitor.name == primary.name {
                core.set_output_size(monitor.logical_width, monitor.logical_height, monitor.scale);
                core.set_output_details(&monitor.name, monitor.refresh_mhz);
            }
            core.set_output_geometry_for_window(
                wawona::WindowId::new(window_id),
                monitor.logical_width,
                monitor.logical_height,
                monitor.scale,
            );
        }
    }

    fn close_surface(&mut self, surface_id: u64) {
        self.popups.remove(&surface_id);
        let Some(window) = self.windows.remove(&surface_id) else {
            return;
        };
        IDENTITY_DIRTY.store(true, Ordering::SeqCst);
        clear_external_resize(surface_id);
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

unsafe fn create_window(
    frame: &ShmFrame,
    kind: &PresentKind,
    owner: Option<HWND>,
    mode: DecorationMode,
) -> windows::core::Result<HWND> {
    let title = format!("Wawona: {} ({})", frame.title, kind.label());
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let popup = owner.is_some();
    let csd = !popup && mode == DecorationMode::ClientSide;
    let style = if popup || csd {
        WS_POPUP | WS_VISIBLE
    } else {
        WS_OVERLAPPEDWINDOW | WS_VISIBLE
    };
    let ex_style = if popup {
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
    } else if csd {
        WS_EX_LAYERED | WS_EX_APPWINDOW
    } else {
        WINDOW_EX_STYLE::default()
    };
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: frame.width.max(1) as i32,
        bottom: frame.height.max(1) as i32,
    };
    if !popup && !csd {
        let _ = AdjustWindowRectEx(
            &mut rect,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE::default(),
        );
    }
    let hwnd = CreateWindowExW(
        ex_style,
        w!("WawonaWaylandPresent"),
        PCWSTR(wide.as_ptr()),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        (rect.right - rect.left).max(1),
        (rect.bottom - rect.top).max(1),
        owner,
        None,
        Some(GetModuleHandleW(None)?.into()),
        None,
    )?;
    apply_dwm(hwnd);
    crate::ime::attach(hwnd);
    if let Ok(mut map) = hwnd_csd().lock() {
        map.insert(hwnd.0 as isize, csd);
    }
    OPEN_WINDOWS.fetch_add(1, Ordering::SeqCst);
    let _ = ShowWindow(hwnd, SW_SHOW);
    Ok(hwnd)
}

fn hwnd_csd() -> &'static Mutex<HashMap<isize, bool>> {
    HWND_CSD.get_or_init(|| Mutex::new(HashMap::new()))
}

fn csd_resize() -> &'static Mutex<Option<CsdResize>> {
    CSD_RESIZE.get_or_init(|| Mutex::new(None))
}

fn csd_geometry() -> &'static Mutex<HashMap<u64, CsdGeometry>> {
    CSD_GEOMETRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remember_csd_geometry(core: &wawona::WawonaCore, surface: u64, buffer_w: u32, buffer_h: u32) {
    let Some((_, _, geom_w, geom_h)) =
        core.window_committed_geometry(wawona::WindowId::new(surface))
    else {
        return;
    };
    if geom_w <= 0 || geom_h <= 0 || buffer_w == 0 || buffer_h == 0 {
        return;
    }
    // Keep the last commit whose buffer still contains the geometry. A
    // transient buffer that matches the configure size would erase the inset
    // and make the next drag grow the shadow again.
    let inset_w = buffer_w as i32 - geom_w;
    let inset_h = buffer_h as i32 - geom_h;
    if let Ok(mut map) = csd_geometry().lock() {
        if inset_w == 0 && inset_h == 0 {
            if let Some(previous) = map.get(&surface) {
                if previous.buffer_w as i32 - previous.geom_w != 0
                    || previous.buffer_h as i32 - previous.geom_h != 0
                {
                    if let Some(previous) = map.get_mut(&surface) {
                        previous.limits = core.window_size_limits(wawona::WindowId::new(surface));
                    }
                    return;
                }
            }
        }
        map.insert(
            surface,
            CsdGeometry {
                geom_w,
                geom_h,
                buffer_w,
                buffer_h,
                limits: core.window_size_limits(wawona::WindowId::new(surface)),
            },
        );
    }
}

unsafe fn apply_decoration_style(
    hwnd: HWND,
    mode: DecorationMode,
    width: u32,
    height: u32,
) -> windows::core::Result<()> {
    let csd = mode == DecorationMode::ClientSide;
    let style = if csd {
        (WS_POPUP | WS_VISIBLE).0 as isize
    } else {
        (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0 as isize
    };
    let ex_style = if csd {
        (WS_EX_LAYERED | WS_EX_APPWINDOW).0 as isize
    } else {
        0
    };
    SetWindowLongPtrW(hwnd, GWL_STYLE, style);
    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style);
    let _ = SetWindowPos(
        hwnd,
        None,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
    resize_hwnd_client(hwnd, mode, width, height)
}

unsafe fn resize_hwnd_client(
    hwnd: HWND,
    mode: DecorationMode,
    width: u32,
    height: u32,
) -> windows::core::Result<()> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: width.max(1) as i32,
        bottom: height.max(1) as i32,
    };
    if mode == DecorationMode::ServerSide {
        let _ = AdjustWindowRectEx(
            &mut rect,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE::default(),
        );
    }
    let mut current = RECT::default();
    let _ = GetWindowRect(hwnd, &mut current);
    SetWindowPos(
        hwnd,
        None,
        current.left,
        current.top,
        (rect.right - rect.left).max(1),
        (rect.bottom - rect.top).max(1),
        SWP_NOZORDER | SWP_NOACTIVATE,
    )
}

unsafe fn place_popup(hwnd: HWND, parent: HWND, place: PopupPlace) {
    let mut origin = windows::Win32::Foundation::POINT { x: 0, y: 0 };
    let _ = ClientToScreen(parent, &mut origin);
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOP),
        origin.x + place.x,
        origin.y + place.y,
        place.width.max(1) as i32,
        place.height.max(1) as i32,
        SWP_NOACTIVATE,
    );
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

fn machine_stop_requested() -> bool {
    let Some(path) = std::env::var_os("WWN_MACHINE_STOP") else {
        return false;
    };
    std::path::Path::new(&path).exists()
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
        WM_NCHITTEST => {
            if hwnd_is_csd(hwnd) {
                if csd_shadow_pixel(hwnd, lparam) {
                    return LRESULT(-1); // HTTRANSPARENT
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Ok(map) = last_cpu().lock() {
                if let Some(frame) = map.get(&(hwnd.0 as isize)) {
                    if hwnd_is_csd(hwnd) {
                        let _ = present_layered(hwnd, frame);
                    } else {
                        let _ = present_cpu(hwnd, frame);
                    }
                }
            }
            let _ = hdc;
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = lparam.0 as *const RECT;
            if !suggested.is_null() {
                // SAFETY: WM_DPICHANGED passes a suggested window rect in lparam.
                let rect = unsafe { *suggested };
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            if let Some(mut hit) = surface_hit(hwnd) {
                let monitor = monitor_for_window(hwnd);
                hit.scale = monitor.scale;
                if let Ok(mut map) = hwnd_surface().lock() {
                    map.insert(hwnd.0 as isize, hit);
                }
            }
            LRESULT(0)
        }
        0x0046 => {
            // WM_WINDOWPOSCHANGING. Record an external size change before the
            // next present can snap the HWND back to the previous buffer.
            note_external_resize(hwnd, lparam);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SIZE => {
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let width = (rect.right - rect.left).max(0) as u32;
            let height = (rect.bottom - rect.top).max(0) as u32;
            // CSD client area is the full buffer, including shadows. The xdg
            // configure size is the window geometry, which the client owns.
            // Forwarding the buffer size would grow the shadow inset on every map.
            if width > 0
                && height > 0
                && SIZE_SYNC.load(Ordering::SeqCst) == 0
                && !hwnd_is_csd(hwnd)
            {
                if let Some(hit) = surface_hit(hwnd) {
                    if !hit.popup {
                        emit(HostInput::Resize {
                            surface: hit.surface,
                            width: logical_extent(width, hit.scale),
                            height: logical_extent(height, hit.scale),
                        });
                    }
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
            if msg == WM_LBUTTONDOWN {
                if let Some(hit) = surface_hit(hwnd) {
                    PRESS_SURFACE.store(hit.surface, Ordering::SeqCst);
                }
            }
            if msg == WM_MOUSEMOVE && drive_csd_resize(hwnd, lparam) {
                return LRESULT(0);
            }
            if msg == WM_LBUTTONUP {
                PRESS_SURFACE.store(0, Ordering::SeqCst);
                end_csd_resize();
            }
            pointer_message(hwnd, msg, lparam);
            LRESULT(0)
        }
        WM_CANCELMODE => {
            cancel_csd_press(hwnd);
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            // SetCapture itself sends this message. Cancel only when this
            // window no longer owns the capture.
            let lost = unsafe { GetCapture() } != hwnd;
            if lost {
                cancel_csd_press(hwnd);
            }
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
        WM_ACTIVATE => {
            if let Some(hit) = surface_hit(hwnd) {
                let active = (wparam.0 as u32 & 0xffff) != WA_INACTIVE;
                if !active {
                    cancel_csd_press(hwnd);
                }
                emit(HostInput::Focus {
                    surface: hit.surface,
                    focused: active,
                });
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            if msg == WM_KILLFOCUS {
                cancel_csd_press(hwnd);
            }
            // Let the IME see focus loss so it can commit or cancel first.
            let result = DefWindowProcW(hwnd, msg, wparam, lparam);
            if let Some(hit) = surface_hit(hwnd) {
                if msg == WM_SETFOCUS {
                    crate::ime::focus(hwnd, hit.surface);
                } else if let Some(event) = crate::ime::blur(hwnd) {
                    emit(event);
                }
                emit(HostInput::Focus {
                    surface: hit.surface,
                    focused: msg == WM_SETFOCUS,
                });
                emit(HostInput::Modifiers {
                    surface: hit.surface,
                    depressed: modifier_mask(),
                });
            }
            result
        }
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
            // IME already saw the key in TranslateMessage. Keep the default
            // path so Escape, Enter, and Backspace can cancel or commit, but
            // do not also send that IME key as a Wayland key.
            let released = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            if crate::ime::route_key(hwnd, wparam.0 as u32, released) {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            key_message(hwnd, msg, wparam, lparam);
            LRESULT(0)
        }
        WM_IME_STARTCOMPOSITION => {
            crate::ime::start(hwnd);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_IME_COMPOSITION => {
            for event in crate::ime::composition(hwnd, lparam) {
                emit(event);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_IME_ENDCOMPOSITION => {
            if let Some(event) = crate::ime::end(hwnd) {
                emit(event);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_IME_CHAR | WM_CHAR => {
            if let Some(event) = crate::ime::on_char(hwnd, msg == WM_IME_CHAR, wparam.0 as u16) {
                emit(event);
            }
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
        0x0018 => {
            // WM_SHOWWINDOW. Mapped state is part of the identity snapshot.
            IDENTITY_DIRTY.store(true, Ordering::SeqCst);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            crate::drop::revoke(hwnd);
            if let Some(event) = crate::ime::cancel(hwnd) {
                emit(event);
            }
            crate::ime::forget(hwnd);
            if let Ok(mut map) = hwnd_surface().lock() {
                map.remove(&(hwnd.0 as isize));
            }
            forget_cpu(hwnd);
            if let Ok(mut map) = hwnd_cursor().lock() {
                map.remove(&(hwnd.0 as isize));
            }
            if let Ok(mut map) = hwnd_csd().lock() {
                map.remove(&(hwnd.0 as isize));
            }
            // The compositor stays up after the last client window closes so a
            // later Wayland client can open a new DWM window.
            let _ = OPEN_WINDOWS.fetch_sub(1, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if let Some(cursor) = client_cursor() {
                // SAFETY: the cursor was created by this process from the client surface.
                unsafe {
                    let _ = SetCursor(Some(cursor));
                }
                return LRESULT(1);
            }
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

fn external_resizes() -> &'static Mutex<HashSet<u64>> {
    EXTERNAL_RESIZE.get_or_init(|| Mutex::new(HashSet::new()))
}

fn clear_external_resize(surface_id: u64) {
    if let Ok(mut pending) = external_resizes().lock() {
        pending.remove(&surface_id);
    }
}

fn external_resize_pending(
    surface_id: u64,
    last: Option<&ShmFrame>,
    width: u32,
    height: u32,
) -> bool {
    let Ok(mut pending) = external_resizes().lock() else {
        return false;
    };
    if !pending.contains(&surface_id) {
        return false;
    }
    let buffer_changed = last.is_some_and(|frame| frame.width != width || frame.height != height);
    if buffer_changed {
        pending.remove(&surface_id);
        return false;
    }
    true
}

fn note_external_resize(hwnd: HWND, lparam: LPARAM) {
    if SIZE_SYNC.load(Ordering::SeqCst) != 0 || hwnd_is_csd(hwnd) {
        return;
    }
    #[repr(C)]
    struct WindowPos {
        hwnd: HWND,
        insert_after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    }
    let pos = lparam.0 as *const WindowPos;
    if pos.is_null() {
        return;
    }
    // SAFETY: WM_WINDOWPOSCHANGING passes a WINDOWPOS in lparam.
    let pos = unsafe { &*pos };
    const SWP_NOSIZE: u32 = 0x0001;
    if pos.flags & SWP_NOSIZE != 0 {
        return;
    }
    let mut rect = RECT::default();
    // SAFETY: hwnd is the window whose position is changing.
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return;
    }
    if pos.cx == rect.right - rect.left && pos.cy == rect.bottom - rect.top {
        return;
    }
    let Some(hit) = surface_hit(hwnd) else {
        return;
    };
    if hit.popup {
        return;
    }
    if let Ok(mut pending) = external_resizes().lock() {
        pending.insert(hit.surface);
    }
}

fn hwnd_is_csd(hwnd: HWND) -> bool {
    hwnd_csd()
        .lock()
        .ok()
        .and_then(|map| map.get(&(hwnd.0 as isize)).copied())
        .unwrap_or(false)
}

fn csd_shadow_pixel(hwnd: HWND, lparam: LPARAM) -> bool {
    let screen_x = (lparam.0 as u32 & 0xffff) as i16 as i32;
    let screen_y = ((lparam.0 as u32 >> 16) & 0xffff) as i16 as i32;
    let mut origin = POINT {
        x: screen_x,
        y: screen_y,
    };
    // SAFETY: hwnd is the window receiving the hit test.
    unsafe {
        let _ = ScreenToClient(hwnd, &mut origin);
    }
    let Ok(map) = last_cpu().lock() else {
        return false;
    };
    let Some(frame) = map.get(&(hwnd.0 as isize)) else {
        return false;
    };
    if origin.x < 0
        || origin.y < 0
        || origin.x >= frame.width as i32
        || origin.y >= frame.height as i32
    {
        return true;
    }
    let index = ((origin.y as u32 * frame.stride) + (origin.x as u32 * 4) + 3) as usize;
    frame.pixels.get(index).copied().unwrap_or(255) == 0
}

fn drive_csd_resize(hwnd: HWND, lparam: LPARAM) -> bool {
    let drag = csd_resize().lock().ok().and_then(|guard| *guard);
    let Some(drag) = drag else {
        return false;
    };
    if drag.hwnd != hwnd.0 as isize {
        return false;
    }
    if PRESS_SURFACE.load(Ordering::SeqCst) != drag.surface {
        end_csd_resize();
        return false;
    }
    // SAFETY: cursor position is read on the UI thread that owns the drag.
    unsafe {
        let mut point = POINT {
            x: (lparam.0 as u32 & 0xffff) as i16 as i32,
            y: ((lparam.0 as u32 >> 16) & 0xffff) as i16 as i32,
        };
        let _ = ClientToScreen(hwnd, &mut point);
        let dx = point.x - drag.origin_x;
        let dy = point.y - drag.origin_y;
        let mut left = drag.start.left;
        let mut top = drag.start.top;
        let mut right = drag.start.right;
        let mut bottom = drag.start.bottom;
        match drag.edge {
            wawona::ResizeEdge::Left
            | wawona::ResizeEdge::TopLeft
            | wawona::ResizeEdge::BottomLeft => {
                left += dx;
            }
            wawona::ResizeEdge::Right
            | wawona::ResizeEdge::TopRight
            | wawona::ResizeEdge::BottomRight => {
                right += dx;
            }
            _ => {}
        }
        match drag.edge {
            wawona::ResizeEdge::Top
            | wawona::ResizeEdge::TopLeft
            | wawona::ResizeEdge::TopRight => {
                top += dy;
            }
            wawona::ResizeEdge::Bottom
            | wawona::ResizeEdge::BottomLeft
            | wawona::ResizeEdge::BottomRight => {
                bottom += dy;
            }
            _ => {}
        }
        let width = (right - left).max(1);
        let height = (bottom - top).max(1);
        let start_w = (drag.start.right - drag.start.left).max(1);
        let start_h = (drag.start.bottom - drag.start.top).max(1);
        let mut content_w = drag.geom_w
            + (logical_extent(width as u32, drag.scale) as i32
                - logical_extent(start_w as u32, drag.scale) as i32);
        let mut content_h = drag.geom_h
            + (logical_extent(height as u32, drag.scale) as i32
                - logical_extent(start_h as u32, drag.scale) as i32);
        let (min_w, min_h, max_w, max_h) = drag.limits;
        if min_w > 0 {
            content_w = content_w.max(min_w);
        }
        if min_h > 0 {
            content_h = content_h.max(min_h);
        }
        if max_w > 0 {
            content_w = content_w.min(max_w);
        }
        if max_h > 0 {
            content_h = content_h.min(max_h);
        }
        content_w = content_w.max(1);
        content_h = content_h.max(1);
        // Keep the undragged edge fixed after the committed min/max clamp.
        let hwnd_w = start_w + (content_w - drag.geom_w);
        let hwnd_h = start_h + (content_h - drag.geom_h);
        match drag.edge {
            wawona::ResizeEdge::Left
            | wawona::ResizeEdge::TopLeft
            | wawona::ResizeEdge::BottomLeft => {
                left = drag.start.right - hwnd_w;
            }
            _ => {
                right = drag.start.left + hwnd_w;
                left = drag.start.left;
            }
        }
        match drag.edge {
            wawona::ResizeEdge::Top
            | wawona::ResizeEdge::TopLeft
            | wawona::ResizeEdge::TopRight => {
                top = drag.start.bottom - hwnd_h;
            }
            _ => {
                bottom = drag.start.top + hwnd_h;
                top = drag.start.top;
            }
        }
        // The HWND delta applies to the committed geometry. The shadow inset
        // stays whatever the last stable commit established.
        emit(HostInput::Resize {
            surface: drag.surface,
            width: content_w as u32,
            height: content_h as u32,
        });
        let _ = SetWindowPos(
            hwnd,
            None,
            left,
            top,
            hwnd_w.max(1),
            hwnd_h.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    true
}

fn end_csd_resize() {
    if let Ok(mut drag) = csd_resize().lock() {
        *drag = None;
    }
    // SAFETY: capture is released on the UI thread that took it.
    unsafe {
        let _ = ReleaseCapture();
    }
}

fn cancel_csd_press(hwnd: HWND) {
    let Some(hit) = surface_hit(hwnd) else {
        return;
    };
    let owns_drag = csd_resize()
        .lock()
        .ok()
        .and_then(|drag| *drag)
        .is_some_and(|drag| drag.hwnd == hwnd.0 as isize);
    let owns_press = PRESS_SURFACE.load(Ordering::SeqCst) == hit.surface;
    if !owns_drag && !owns_press {
        return;
    }
    if owns_drag {
        if let Ok(mut drag) = csd_resize().lock() {
            *drag = None;
        }
    }
    if owns_press {
        PRESS_SURFACE.store(0, Ordering::SeqCst);
        emit(HostInput::Button {
            surface: hit.surface,
            button: 0x110,
            pressed: false,
        });
    }
}

fn surface_hit(hwnd: HWND) -> Option<SurfaceHit> {
    hwnd_surface().lock().ok()?.get(&(hwnd.0 as isize)).copied()
}

fn hwnd_for_surface(surface: u64) -> Option<HWND> {
    let map = hwnd_surface().lock().ok()?;
    map.iter()
        .find(|(_, hit)| hit.surface == surface && !hit.popup)
        .map(|(hwnd, _)| HWND(*hwnd as *mut _))
}

fn emit(event: HostInput) {
    if let Some(queue) = INPUT.get() {
        input::push(queue, event);
    }
}

pub(crate) fn input_queue() -> Option<input::InputQueue> {
    INPUT.get().cloned()
}

/// OLE callbacks block the host loop, so drag events are applied here.
pub(crate) fn flush_drag_queue() {
    let Some(core) = DRAG_CORE.get() else {
        return;
    };
    let Some(queue) = INPUT.get() else {
        return;
    };
    let events = input::take_matching(queue, |event| {
        matches!(
            event,
            HostInput::DragEnter { .. }
                | HostInput::DragMotion { .. }
                | HostInput::DragLeave { .. }
                | HostInput::DragDrop { .. }
        )
    });
    for event in events {
        let window = wawona::WindowId::new(event.surface());
        match event {
            HostInput::DragEnter {
                x, y, mimes, copy, ..
            } => {
                if !copy {
                    continue;
                }
                let (sx, sy) = buffer_pointer(core, window, x, y);
                core.set_window_activated(window, true, false);
                core.inject_drag_enter_action(window, sx, sy, mimes, copy);
                core.inject_drag_motion(window, sx, sy);
            }
            HostInput::DragMotion { x, y, .. } => {
                let (sx, sy) = buffer_pointer(core, window, x, y);
                core.inject_drag_motion(window, sx, sy);
            }
            HostInput::DragLeave { .. } => {
                core.inject_drag_leave(window);
            }
            HostInput::DragDrop { x, y, data, .. } => {
                let (sx, sy) = buffer_pointer(core, window, x, y);
                core.inject_drag_motion(window, sx, sy);
                LAST_DROP_OK.store(core.inject_drag_drop(window, data), Ordering::SeqCst);
            }
            _ => {}
        }
    }
}

pub(crate) fn last_drop_ok() -> bool {
    LAST_DROP_OK.load(Ordering::SeqCst)
}

pub(crate) fn drop_point(hwnd: HWND, raw_x: i32, raw_y: i32) -> Option<(i32, i32)> {
    let hit = surface_hit(hwnd)?;
    if hit.popup {
        return None;
    }
    let mut rect = RECT::default();
    // SAFETY: hwnd is the window that received the OLE drop callback.
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    let client_w = (rect.right - rect.left).max(1);
    let client_h = (rect.bottom - rect.top).max(1);
    if raw_x < 0 || raw_y < 0 || raw_x >= client_w || raw_y >= client_h {
        return None;
    }
    let x = raw_x.saturating_mul(hit.width as i32) / client_w;
    let y = raw_y.saturating_mul(hit.height as i32) / client_h;
    Some((
        x.clamp(0, hit.width.saturating_sub(1) as i32),
        y.clamp(0, hit.height.saturating_sub(1) as i32),
    ))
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

fn key_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    let Some(hit) = surface_hit(hwnd) else {
        return;
    };
    let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    // Bit 30 is set when the key was already down. Wayland clients repeat from
    // wl_keyboard.repeat_info, so a repeated WM_KEYDOWN is not a new press.
    if pressed && (lparam.0 as u32 & (1 << 30)) != 0 {
        return;
    }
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
        pressed,
    });
}

pub fn keyboard_repeat() -> (i32, i32) {
    let mut delay = 1u32;
    let mut speed = 31u32;
    // SAFETY: the out integers are written by SystemParametersInfoW.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETKEYBOARDDELAY,
            0,
            Some((&mut delay as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let _ = SystemParametersInfoW(
            SPI_GETKEYBOARDSPEED,
            0,
            Some((&mut speed as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    let delay_ms = 250i32.saturating_mul(delay.saturating_add(1) as i32);
    let rate = 2i32.saturating_add((speed.min(31) as i32 * 28) / 31);
    (rate, delay_ms)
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

fn mapped_frame(
    core: &wawona::WawonaCore,
    surface_id: wawona::SurfaceId,
    title: String,
    seq: u64,
) -> Result<ShmFrame, &'static str> {
    core.with_surface_shm(surface_id, |map| frame_from_map(&map, title, seq))
        .unwrap_or(Err("surface has no mapped shm buffer"))
}

fn frame_from_map(
    map: &wawona::ShmMap<'_>,
    title: String,
    seq: u64,
) -> Result<ShmFrame, &'static str> {
    let row = map.width.saturating_mul(4);
    if map.width == 0 || map.height == 0 || map.stride < row {
        return Err("shm stride is shorter than the surface width");
    }
    let needed = (map.stride as usize).saturating_mul(map.height as usize);
    if map.pixels.len() < needed {
        return Err("shm buffer is shorter than stride times height");
    }
    let direct = !map.force_opaque
        && matches!(
            map.format,
            wawona::BufferFormat::Argb8888 | wawona::BufferFormat::Bgra8888
        );
    let pixels = if direct {
        map.pixels[..needed].to_vec()
    } else {
        let mut out = map.pixels[..needed].to_vec();
        convert_pixels(&mut out, map);
        out
    };
    Ok(ShmFrame {
        surface_id: map.window_id.id,
        title,
        width: map.width,
        height: map.height,
        stride: map.stride,
        frame_seq: seq,
        pixels,
        damage: Vec::new(),
    })
}

fn convert_pixels(pixels: &mut [u8], map: &wawona::ShmMap<'_>) {
    let swap_rb = matches!(
        map.format,
        wawona::BufferFormat::Rgba8888
            | wawona::BufferFormat::Rgbx8888
            | wawona::BufferFormat::Abgr8888
            | wawona::BufferFormat::Xbgr8888
    );
    if swap_rb {
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
    }
    if map.force_opaque
        || matches!(
            map.format,
            wawona::BufferFormat::Xrgb8888
                | wawona::BufferFormat::Xbgr8888
                | wawona::BufferFormat::Rgbx8888
                | wawona::BufferFormat::Bgrx8888
        )
    {
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
}

pub(crate) type SceneLayer = (wawona::SurfaceId, wawona::BufferId);

struct ScaledLayer {
    crop: wawona::ContentRect,
    dest_x: i32,
    dest_y: i32,
    dest_w: u32,
    dest_h: u32,
    surface_id: wawona::SurfaceId,
    buffer_id: wawona::BufferId,
    anchor_x: i32,
    anchor_y: i32,
}

pub(crate) fn composite_window(
    core: &wawona::WawonaCore,
    window_id: u64,
    nodes: &[wawona::RenderNode],
    title: String,
    seq: u64,
    window_scale: f32,
    scene_damage: &[wawona::Rect],
) -> Result<Option<(ShmFrame, Vec<SceneLayer>)>, &'static str> {
    let scale = if window_scale < 1.0 {
        1.0
    } else {
        window_scale
    };
    if let Some(direct) = direct_window(core, window_id, nodes, &title, seq, scale, scene_damage)? {
        return Ok(Some(direct));
    }
    let mut layers = Vec::new();
    let mut root_size = None;
    for node in nodes {
        let Some(layer) =
            core.with_surface_shm(node.surface_id, |map| layer_from_node(node, &map, scale))
        else {
            continue;
        };
        if node.x == node.anchor_output_x && node.y == node.anchor_output_y {
            root_size = Some((layer.dest_w, layer.dest_h));
        }
        layers.push(layer);
    }
    let Some(root) = layers.first() else {
        return Ok(None);
    };
    let (width, height) = root_size.unwrap_or((root.dest_w, root.dest_h));
    let stride = width.saturating_mul(4);
    let mut pixels = vec![0u8; stride as usize * height as usize];
    let mut surfaces = Vec::new();
    for layer in &layers {
        let drawn = core.with_surface_shm(layer.surface_id, |map| {
            blit_scaled(&mut pixels, width, height, stride, layer, &map);
        });
        if drawn.is_none() {
            return Err("surface has no mapped shm buffer");
        }
        surfaces.push((layer.surface_id, layer.buffer_id));
    }
    let damage = window_damage(
        scene_damage,
        root.anchor_x,
        root.anchor_y,
        scale,
        width,
        height,
    );
    Ok(Some((
        ShmFrame {
            surface_id: window_id,
            title,
            width,
            height,
            stride,
            frame_seq: seq,
            pixels,
            damage,
        },
        surfaces,
    )))
}

fn direct_window(
    core: &wawona::WawonaCore,
    window_id: u64,
    nodes: &[wawona::RenderNode],
    title: &str,
    seq: u64,
    scale: f32,
    scene_damage: &[wawona::Rect],
) -> Result<Option<(ShmFrame, Vec<SceneLayer>)>, &'static str> {
    if nodes.len() != 1 {
        return Ok(None);
    }
    let node = &nodes[0];
    let identity = node.content_rect.x == 0.0
        && node.content_rect.y == 0.0
        && (node.content_rect.w - 1.0).abs() < f32::EPSILON
        && (node.content_rect.h - 1.0).abs() < f32::EPSILON;
    if !identity || node.x != node.anchor_output_x || node.y != node.anchor_output_y {
        return Ok(None);
    }
    core.with_surface_shm(node.surface_id, |map| {
        let layer = layer_from_node(node, &map, scale);
        if layer.dest_w != map.width || layer.dest_h != map.height {
            return Ok(None);
        }
        let mut frame = frame_from_map(&map, title.to_string(), seq)?;
        frame.surface_id = window_id;
        frame.damage = window_damage(
            scene_damage,
            node.anchor_output_x,
            node.anchor_output_y,
            scale,
            frame.width,
            frame.height,
        );
        Ok(Some((frame, vec![(map.surface_id, map.buffer_id)])))
    })
    .unwrap_or(Ok(None))
}

fn layer_from_node(node: &wawona::RenderNode, map: &wawona::ShmMap<'_>, scale: f32) -> ScaledLayer {
    let buffer_scale = map.buffer_scale.max(1) as f32;
    let logical_w = if node.width > 0 {
        node.width
    } else {
        ((map.width as f32) / buffer_scale).round().max(1.0) as u32
    };
    let logical_h = if node.height > 0 {
        node.height
    } else {
        ((map.height as f32) / buffer_scale).round().max(1.0) as u32
    };
    ScaledLayer {
        crop: node.content_rect,
        dest_x: (((node.x - node.anchor_output_x) as f32) * scale).round() as i32,
        dest_y: (((node.y - node.anchor_output_y) as f32) * scale).round() as i32,
        dest_w: ((logical_w as f32) * scale).round().max(1.0) as u32,
        dest_h: ((logical_h as f32) * scale).round().max(1.0) as u32,
        surface_id: map.surface_id,
        buffer_id: map.buffer_id,
        anchor_x: node.anchor_output_x,
        anchor_y: node.anchor_output_y,
    }
}

fn window_damage(
    scene_damage: &[wawona::Rect],
    anchor_x: i32,
    anchor_y: i32,
    scale: f32,
    width: u32,
    height: u32,
) -> Vec<(u32, u32, u32, u32)> {
    let mut damage = Vec::new();
    for rect in scene_damage {
        let x = (((rect.x - anchor_x) as f32) * scale).floor() as i32;
        let y = (((rect.y - anchor_y) as f32) * scale).floor() as i32;
        let w = ((rect.width as f32) * scale).ceil() as i32;
        let h = ((rect.height as f32) * scale).ceil() as i32;
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = (x + w).clamp(0, width as i32) as u32;
        let y1 = (y + h).clamp(0, height as i32) as u32;
        if x1 > x0 && y1 > y0 {
            damage.push((x0, y0, x1 - x0, y1 - y0));
        }
    }
    damage
}

fn blit_scaled(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    dst_stride: u32,
    layer: &ScaledLayer,
    map: &wawona::ShmMap<'_>,
) {
    let crop = layer.crop;
    let src_x0 = (crop.x.clamp(0.0, 1.0) * map.width as f32).floor() as u32;
    let src_y0 = (crop.y.clamp(0.0, 1.0) * map.height as f32).floor() as u32;
    let src_w = ((crop.w.clamp(0.0, 1.0) * map.width as f32).round() as u32).max(1);
    let src_h = ((crop.h.clamp(0.0, 1.0) * map.height as f32).round() as u32).max(1);
    let swap_rb = matches!(
        map.format,
        wawona::BufferFormat::Rgba8888
            | wawona::BufferFormat::Rgbx8888
            | wawona::BufferFormat::Abgr8888
            | wawona::BufferFormat::Xbgr8888
    );
    let opaque = map.force_opaque
        || matches!(
            map.format,
            wawona::BufferFormat::Xrgb8888
                | wawona::BufferFormat::Xbgr8888
                | wawona::BufferFormat::Rgbx8888
                | wawona::BufferFormat::Bgrx8888
        );
    for y in 0..layer.dest_h {
        let dy = layer.dest_y + y as i32;
        if dy < 0 || dy >= dst_h as i32 {
            continue;
        }
        let sy = src_y0 + (y.saturating_mul(src_h) / layer.dest_h.max(1));
        if sy >= map.height {
            continue;
        }
        for x in 0..layer.dest_w {
            let dx = layer.dest_x + x as i32;
            if dx < 0 || dx >= dst_w as i32 {
                continue;
            }
            let sx = src_x0 + (x.saturating_mul(src_w) / layer.dest_w.max(1));
            if sx >= map.width {
                continue;
            }
            let si = (sy * map.stride + sx * 4) as usize;
            let di = (dy as u32 * dst_stride + dx as u32 * 4) as usize;
            if si + 3 >= map.pixels.len() || di + 3 >= dst.len() {
                continue;
            }
            let mut pixel = [
                map.pixels[si],
                map.pixels[si + 1],
                map.pixels[si + 2],
                map.pixels[si + 3],
            ];
            if swap_rb {
                pixel.swap(0, 2);
            }
            if opaque {
                pixel[3] = 255;
            }
            let alpha = pixel[3] as u32;
            if alpha == 0 {
                continue;
            }
            if alpha == 255 {
                dst[di..di + 4].copy_from_slice(&pixel);
                continue;
            }
            for channel in 0..3 {
                let src_c = pixel[channel] as u32;
                let dst_c = dst[di + channel] as u32;
                dst[di + channel] = ((src_c * alpha + dst_c * (255 - alpha)) / 255) as u8;
            }
            dst[di + 3] = 255;
        }
    }
}

fn buffer_pointer(
    core: &wawona::WawonaCore,
    window: wawona::WindowId,
    x: i32,
    y: i32,
) -> (f64, f64) {
    let csd = core
        .get_window_info(window)
        .is_some_and(|info| info.decoration_mode == wawona::DecorationMode::ClientSide);
    if !csd {
        return (f64::from(x), f64::from(y));
    }
    // CSD presentation keeps the full buffer. Pointer injection expects
    // content-local coordinates, and the core adds the geometry origin back.
    let (gx, gy) = core.window_geometry_origin(window);
    (f64::from(x - gx), f64::from(y - gy))
}

fn logical_extent(physical: u32, scale: f32) -> u32 {
    let scale = if scale < 1.0 { 1.0 } else { scale };
    ((physical as f32) / scale).round().max(1.0) as u32
}

fn deliver_input(core: &wawona::WawonaCore, input: &InputQueue, keyboard_focus: &mut Option<u64>) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u32);
    for event in input::take_all(input) {
        let window = wawona::WindowId::new(event.surface());
        match event {
            HostInput::Motion { x, y, .. } => {
                let (sx, sy) = buffer_pointer(core, window, x, y);
                core.inject_pointer_enter(window, sx, sy, now);
                core.inject_pointer_motion(window, sx, sy, now);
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
                core.set_window_activated(window, focused, true);
                if focused {
                    if *keyboard_focus != Some(window.id) {
                        core.inject_keyboard_enter(window, Vec::new());
                        *keyboard_focus = Some(window.id);
                    }
                    // SETFOCUS can arrive before the first present records the
                    // HWND. Bind IME focus here so composition is not dropped.
                    if let Some(hwnd) = hwnd_for_surface(window.id) {
                        crate::ime::focus(hwnd, window.id);
                    }
                    // Pointer enter uses the motion that accompanies the click.
                    // Entering at 0,0 would replace that position with the
                    // window-geometry origin before the button is delivered.
                } else {
                    if let Some(hwnd) = hwnd_for_surface(window.id) {
                        if let Some(HostInput::Text { cancel: true, .. }) = crate::ime::blur(hwnd) {
                            if core.text_input_is_enabled() {
                                core.text_input_preedit_string("", 0, 0);
                            }
                        }
                    }
                    core.inject_keyboard_leave(window);
                    core.inject_pointer_leave(window, now);
                    if *keyboard_focus == Some(window.id) {
                        *keyboard_focus = None;
                    }
                }
            }
            HostInput::Leave { .. } => core.inject_pointer_leave(window, now),
            HostInput::Resize { width, height, .. } => {
                core.resize_window(window, width, height);
            }
            HostInput::Close { .. } => {
                let _ = core.request_window_close(window);
            }
            HostInput::Text {
                surface,
                generation,
                text,
                preedit,
                cancel,
                cursor_begin,
                cursor_end,
            } => {
                let focused = *keyboard_focus == Some(surface);
                let current = crate::ime::accepts(surface, generation);
                // A cancel may arrive after blur bumped the generation. It may
                // clear the surface that just lost focus, never a different one.
                let cancel_ok =
                    cancel && (*keyboard_focus == Some(surface) || keyboard_focus.is_none());
                if (current && focused || cancel_ok) && core.text_input_is_enabled() {
                    if cancel {
                        core.text_input_preedit_string("", 0, 0);
                    } else if preedit {
                        core.text_input_preedit_string(&text, cursor_begin, cursor_end);
                    } else if !text.is_empty() {
                        core.text_input_commit_string(&text);
                        core.text_input_preedit_string("", 0, 0);
                    }
                }
            }
            HostInput::Modifiers { depressed, .. } => {
                core.inject_modifiers(wawona::KeyboardModifiers {
                    mods_depressed: depressed,
                    mods_latched: 0,
                    mods_locked: 0,
                    group: 0,
                });
            }
            HostInput::DragEnter {
                x, y, mimes, copy, ..
            } => {
                if !copy {
                    continue;
                }
                let (sx, sy) = buffer_pointer(core, window, x, y);
                core.set_window_activated(window, true, false);
                core.inject_drag_enter_action(window, sx, sy, mimes, copy);
                core.inject_drag_motion(window, sx, sy);
                continue;
            }
            HostInput::DragMotion { x, y, .. } => {
                let (sx, sy) = buffer_pointer(core, window, x, y);
                core.inject_drag_motion(window, sx, sy);
                continue;
            }
            HostInput::DragLeave { .. } => {
                core.inject_drag_leave(window);
                continue;
            }
            HostInput::DragDrop { x, y, data, .. } => {
                let (sx, sy) = buffer_pointer(core, window, x, y);
                core.inject_drag_motion(window, sx, sy);
                LAST_DROP_OK.store(core.inject_drag_drop(window, data), Ordering::SeqCst);
                continue;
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

pub fn primary_output() -> HostOutput {
    // SAFETY: the primary monitor handle is queried from the current desktop.
    unsafe {
        let monitor = windows::Win32::Graphics::Gdi::MonitorFromPoint(
            windows::Win32::Foundation::POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTONEAREST,
        );
        output_from_monitor(monitor)
    }
}

fn monitor_for_window(hwnd: HWND) -> HostOutput {
    // SAFETY: hwnd belongs to this process.
    unsafe { output_from_monitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) }
}

fn output_from_monitor(monitor: HMONITOR) -> HostOutput {
    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: size_of::<MONITORINFOEXW>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: info is a live MONITORINFOEXW and monitor came from the window manager.
    let ok = unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) };
    let (physical_width, physical_height, name) = if ok.as_bool() {
        let rect = info.monitorInfo.rcMonitor;
        let width = (rect.right - rect.left).max(1) as u32;
        let height = (rect.bottom - rect.top).max(1) as u32;
        let name = String::from_utf16_lossy(
            &info
                .szDevice
                .iter()
                .copied()
                .take_while(|ch| *ch != 0)
                .collect::<Vec<_>>(),
        );
        (width, height, name)
    } else {
        // SAFETY: GetSystemMetrics reads the primary display size for this session.
        unsafe {
            (
                GetSystemMetrics(SM_CXSCREEN).max(1) as u32,
                GetSystemMetrics(SM_CYSCREEN).max(1) as u32,
                "DISPLAY".into(),
            )
        }
    };
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    // SAFETY: dpi outputs are stack integers written by GetDpiForMonitor.
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    let scale = (dpi_x.max(96) as f32 / 96.0).max(1.0);
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let device: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: device is a nul-terminated monitor name and mode is a live DEVMODEW.
    let refresh_hz = unsafe {
        if EnumDisplaySettingsW(
            windows::core::PCWSTR(device.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
        .as_bool()
            && mode.dmDisplayFrequency > 1
        {
            mode.dmDisplayFrequency
        } else {
            60
        }
    };
    HostOutput {
        logical_width: logical_extent(physical_width, scale),
        logical_height: logical_extent(physical_height, scale),
        physical_width,
        physical_height,
        scale,
        refresh_mhz: refresh_hz.saturating_mul(1000),
        name,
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

fn wait_for_host_work(change: Option<windows::Win32::Foundation::HANDLE>) {
    // SAFETY: this runs on the window thread and only waits for queued messages
    // or a session-directory change notification.
    unsafe {
        let handles = change.map(|handle| [handle]);
        let _ = windows::Win32::UI::WindowsAndMessaging::MsgWaitForMultipleObjects(
            handles.as_ref().map(|handles| handles.as_slice()),
            false,
            8,
            windows::Win32::UI::WindowsAndMessaging::QS_ALLINPUT,
        );
    }
}

static IDENTITY_DIRTY: AtomicBool = AtomicBool::new(false);

static CLIENT_CURSOR: AtomicUsize = AtomicUsize::new(0);
static CLIENT_CURSOR_KEY: AtomicUsize = AtomicUsize::new(0);

fn client_cursor() -> Option<HCURSOR> {
    let raw = CLIENT_CURSOR.load(Ordering::SeqCst);
    if raw == 0 {
        None
    } else {
        Some(HCURSOR(raw as *mut c_void))
    }
}

fn sync_client_cursor(core: &wawona::WawonaCore) {
    let info = core.get_cursor_render_info();
    if !info.has_cursor || info.surface_id == 0 {
        CLIENT_CURSOR.store(0, Ordering::SeqCst);
        return;
    }
    let key = ((info.surface_id as usize) << 32) ^ info.buffer_id as usize;
    if CLIENT_CURSOR_KEY.load(Ordering::SeqCst) == key && CLIENT_CURSOR.load(Ordering::SeqCst) != 0
    {
        return;
    }
    let Some(cursor) = core.with_surface_shm(wawona::SurfaceId::new(info.surface_id), |map| {
        cursor_from_map(&map, info.hotspot_x as i32, info.hotspot_y as i32)
    }) else {
        return;
    };
    let Some(cursor) = cursor else {
        return;
    };
    let previous = CLIENT_CURSOR.swap(cursor.0 as usize, Ordering::SeqCst);
    CLIENT_CURSOR_KEY.store(key, Ordering::SeqCst);
    if previous != 0 && previous != cursor.0 as usize {
        // SAFETY: the previous cursor was created by this process and is no longer current.
        unsafe {
            let _ = DestroyIcon(windows::Win32::UI::WindowsAndMessaging::HICON(
                previous as *mut c_void,
            ));
        }
    }
}

fn cursor_from_map(map: &wawona::ShmMap<'_>, hotspot_x: i32, hotspot_y: i32) -> Option<HCURSOR> {
    if map.width == 0 || map.height == 0 || map.width > 256 || map.height > 256 {
        return None;
    }
    // SAFETY: the DIB and mask are created here and released after CreateIconIndirect copies them.
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: map.width as i32,
                biHeight: -(map.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(color.into());
            return None;
        }
        let dst = std::slice::from_raw_parts_mut(
            bits.cast::<u8>(),
            (map.width * map.height * 4) as usize,
        );
        for y in 0..map.height {
            for x in 0..map.width {
                let si = (y * map.stride + x * 4) as usize;
                let di = ((y * map.width + x) * 4) as usize;
                if si + 3 >= map.pixels.len() || di + 3 >= dst.len() {
                    continue;
                }
                dst[di] = map.pixels[si];
                dst[di + 1] = map.pixels[si + 1];
                dst[di + 2] = map.pixels[si + 2];
                dst[di + 3] = if map.force_opaque {
                    255
                } else {
                    map.pixels[si + 3]
                };
            }
        }
        let mask: HBITMAP = CreateBitmap(map.width as i32, map.height as i32, 1, 1, None);
        let icon = ICONINFO {
            fIcon: false.into(),
            xHotspot: hotspot_x.max(0) as u32,
            yHotspot: hotspot_y.max(0) as u32,
            hbmMask: mask,
            hbmColor: color,
        };
        let cursor = CreateIconIndirect(&icon).ok();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        cursor.map(|icon| HCURSOR(icon.0))
    }
}

#[cfg(test)]
mod layout_tests {
    use super::evdev_key;

    #[test]
    fn us_layout_letters_and_return_map_to_evdev() {
        assert_eq!(evdev_key(0x41), Some(30));
        assert_eq!(evdev_key(0x53), Some(31));
        assert_eq!(evdev_key(0x0D), Some(28));
        assert_eq!(evdev_key(0x1B), Some(1));
        assert_eq!(evdev_key(0x10), Some(42));
    }
}
