//! Detect whether this machine can import an external OpenGL or EGL buffer.
//!
//! D3D11 upload of `wl_shm` is not GPU buffer import. A D3D11 device created
//! with the hardware driver type is not hardware when the adapter is the
//! Microsoft Basic Render Driver. OpenGL `GDI Generic` and a missing
//! `libEGL.dll` cannot import a client GPU buffer.

use windows::core::{w, Interface};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIDevice, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::Graphics::Gdi::GetDC;
use windows::Win32::Graphics::OpenGL::{
    wglCreateContext, wglDeleteContext, wglGetProcAddress, wglMakeCurrent, ChoosePixelFormat,
    SetPixelFormat, GL_RENDERER, GL_VENDOR, GL_VERSION, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW,
    PFD_SUPPORT_OPENGL, PFD_TYPE_RGBA, PIXELFORMATDESCRIPTOR,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, CS_OWNDC, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};

const MICROSOFT_VENDOR: u32 = 0x1414;
const BASIC_RENDER_DEVICE: u32 = 0x008c;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuCapability {
    pub adapter: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub adapter_software: bool,
    pub d3d_hardware_driver: bool,
    pub gl_vendor: String,
    pub gl_renderer: String,
    pub gl_version: String,
    pub egl_loaded: bool,
    pub wgl_dx_interop: bool,
    pub external_import: bool,
    pub reason: String,
}

impl GpuCapability {
    pub fn summary(&self) -> String {
        format!(
            "gpu capability import={} adapter={} vendor=0x{:04x} device=0x{:04x} adapter_software={} d3d_hardware_driver={} gl_vendor={} gl_renderer={} gl_version={} egl={} wgl_dx_interop={} reason={}",
            u8::from(self.external_import),
            self.adapter,
            self.vendor_id,
            self.device_id,
            u8::from(self.adapter_software),
            u8::from(self.d3d_hardware_driver),
            self.gl_vendor,
            self.gl_renderer,
            self.gl_version,
            u8::from(self.egl_loaded),
            u8::from(self.wgl_dx_interop),
            self.reason
        )
    }
}

pub fn probe() -> GpuCapability {
    let d3d = probe_d3d();
    let gl = probe_opengl();
    let egl_loaded = egl_library_loads();
    classify(d3d, gl, egl_loaded)
}

fn classify(d3d: D3dIdentity, gl: GlIdentity, egl_loaded: bool) -> GpuCapability {
    let adapter_software = adapter_is_software(
        &d3d.adapter,
        d3d.vendor_id,
        d3d.device_id,
        d3d.software_flag,
    );
    let gl_software = gl_is_software(&gl.vendor, &gl.renderer, &gl.version);
    let mut reasons = Vec::new();
    if !d3d.hardware_driver {
        reasons.push("d3d11-hardware-driver-unavailable");
    }
    if adapter_software {
        reasons.push("adapter-is-software");
    }
    if gl.renderer.is_empty() {
        reasons.push("opengl-context-unavailable");
    } else if gl_software {
        reasons.push("opengl-is-software");
    }
    if !egl_loaded {
        reasons.push("libEGL-missing");
    }
    if !gl.wgl_dx_interop {
        reasons.push("wgl-dx-interop-missing");
    }
    let external_import = d3d.hardware_driver
        && !adapter_software
        && !gl.renderer.is_empty()
        && !gl_software
        && egl_loaded
        && gl.wgl_dx_interop;
    let reason = if external_import {
        "hardware-gl-egl-and-dx-interop".to_string()
    } else {
        reasons.join(",")
    };
    GpuCapability {
        adapter: d3d.adapter,
        vendor_id: d3d.vendor_id,
        device_id: d3d.device_id,
        adapter_software,
        d3d_hardware_driver: d3d.hardware_driver,
        gl_vendor: gl.vendor,
        gl_renderer: gl.renderer,
        gl_version: gl.version,
        egl_loaded,
        wgl_dx_interop: gl.wgl_dx_interop,
        external_import,
        reason,
    }
}

pub fn adapter_is_software(
    name: &str,
    vendor_id: u32,
    device_id: u32,
    software_flag: bool,
) -> bool {
    software_flag
        || name.eq_ignore_ascii_case("Microsoft Basic Render Driver")
        || (vendor_id == MICROSOFT_VENDOR && device_id == BASIC_RENDER_DEVICE)
}

pub fn gl_is_software(vendor: &str, renderer: &str, version: &str) -> bool {
    renderer.eq_ignore_ascii_case("GDI Generic")
        || (vendor.eq_ignore_ascii_case("Microsoft Corporation") && version.starts_with("1.1"))
}

struct D3dIdentity {
    adapter: String,
    vendor_id: u32,
    device_id: u32,
    software_flag: bool,
    hardware_driver: bool,
}

struct GlIdentity {
    vendor: String,
    renderer: String,
    version: String,
    wgl_dx_interop: bool,
}

fn utf16_name(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

fn probe_d3d() -> D3dIdentity {
    let fallback = D3dIdentity {
        adapter: "unavailable".into(),
        vendor_id: 0,
        device_id: 0,
        software_flag: true,
        hardware_driver: false,
    };
    unsafe {
        let mut device = None;
        let created = D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        );
        let Ok(()) = created else {
            return fallback;
        };
        let Some(device) = device else {
            return fallback;
        };
        let Ok(dxgi) = device.cast::<IDXGIDevice>() else {
            return fallback;
        };
        let Ok(adapter) = dxgi.GetAdapter() else {
            return fallback;
        };
        let Ok(desc) = adapter.GetDesc() else {
            return fallback;
        };
        let software_flag = dxgi_software_flag(&adapter);
        D3dIdentity {
            adapter: utf16_name(&desc.Description),
            vendor_id: desc.VendorId,
            device_id: desc.DeviceId,
            software_flag,
            hardware_driver: true,
        }
    }
}

fn dxgi_software_flag(adapter: &IDXGIAdapter) -> bool {
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return false;
        };
        let Ok(want) = adapter.GetDesc() else {
            return false;
        };
        let mut index = 0u32;
        while let Ok(candidate) = factory.EnumAdapters1(index) {
            if let Ok(desc) = candidate.GetDesc1() {
                if desc.VendorId == want.VendorId
                    && desc.DeviceId == want.DeviceId
                    && desc.Description == want.Description
                {
                    return (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
                }
            }
            index += 1;
        }
        false
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn probe_opengl() -> GlIdentity {
    let missing = GlIdentity {
        vendor: String::new(),
        renderer: String::new(),
        version: String::new(),
        wgl_dx_interop: false,
    };
    unsafe {
        let class = WNDCLASSW {
            style: CS_OWNDC,
            lpfnWndProc: Some(wndproc),
            lpszClassName: w!("WawonaGpuCapability"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(hwnd) = CreateWindowExW(
            Default::default(),
            w!("WawonaGpuCapability"),
            w!("gpu-capability"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            32,
            32,
            None,
            None,
            None,
            None,
        ) else {
            return missing;
        };
        let hdc = GetDC(Some(hwnd));
        let want = PIXELFORMATDESCRIPTOR {
            nSize: std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u16,
            nVersion: 1,
            dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            iPixelType: PFD_TYPE_RGBA,
            cColorBits: 32,
            cDepthBits: 24,
            ..Default::default()
        };
        let format = ChoosePixelFormat(hdc, &want);
        if format == 0 || SetPixelFormat(hdc, format, &want).is_err() {
            let _ = DestroyWindow(hwnd);
            return missing;
        }
        let Ok(context) = wglCreateContext(hdc) else {
            let _ = DestroyWindow(hwnd);
            return missing;
        };
        if wglMakeCurrent(hdc, context).is_err() {
            let _ = wglDeleteContext(context);
            let _ = DestroyWindow(hwnd);
            return missing;
        }
        let identity = GlIdentity {
            vendor: gl_string(GL_VENDOR),
            renderer: gl_string(GL_RENDERER),
            version: gl_string(GL_VERSION),
            wgl_dx_interop: wglGetProcAddress(windows::core::s!("wglDXOpenDeviceNV")).is_some()
                && wglGetProcAddress(windows::core::s!("wglDXRegisterObjectNV")).is_some()
                && wglGetProcAddress(windows::core::s!("wglDXLockObjectsNV")).is_some(),
        };
        let _ = wglMakeCurrent(hdc, Default::default());
        let _ = wglDeleteContext(context);
        let _ = DestroyWindow(hwnd);
        identity
    }
}

fn gl_string(name: u32) -> String {
    unsafe {
        let ptr = windows::Win32::Graphics::OpenGL::glGetString(name);
        if ptr.is_null() {
            return String::new();
        }
        std::ffi::CStr::from_ptr(ptr as *const i8)
            .to_string_lossy()
            .into_owned()
    }
}

fn egl_library_loads() -> bool {
    // Only the process DLL search path counts. A private copy beside another
    // application is not a system EGL driver.
    unsafe { LoadLibraryW(w!("libEGL.dll")).is_ok() }
}

#[cfg(test)]
mod tests {
    use super::{adapter_is_software, classify, gl_is_software, probe, D3dIdentity, GlIdentity};

    #[test]
    fn basic_render_is_software_even_without_the_dxgi_flag() {
        assert!(adapter_is_software(
            "Microsoft Basic Render Driver",
            0x1414,
            0x008c,
            false
        ));
        assert!(!adapter_is_software(
            "Example Hardware Adapter",
            0x10de,
            0x1234,
            false
        ));
    }

    #[test]
    fn gdi_generic_is_software_opengl() {
        assert!(gl_is_software(
            "Microsoft Corporation",
            "GDI Generic",
            "1.1.0"
        ));
        assert!(!gl_is_software(
            "NVIDIA Corporation",
            "Example GPU",
            "4.6.0"
        ));
    }

    #[test]
    fn import_stays_closed_without_egl_or_hardware_gl() {
        let capability = classify(
            D3dIdentity {
                adapter: "Microsoft Basic Render Driver".into(),
                vendor_id: 0x1414,
                device_id: 0x008c,
                software_flag: false,
                hardware_driver: true,
            },
            GlIdentity {
                vendor: "Microsoft Corporation".into(),
                renderer: "GDI Generic".into(),
                version: "1.1.0".into(),
                wgl_dx_interop: false,
            },
            false,
        );
        assert!(!capability.external_import);
        assert!(capability.reason.contains("adapter-is-software"));
        assert!(capability.reason.contains("opengl-is-software"));
        assert!(capability.reason.contains("libEGL-missing"));
        assert!(capability.reason.contains("wgl-dx-interop-missing"));
    }

    #[test]
    fn live_probe_does_not_call_software_rendering_an_import_path() {
        let capability = probe();
        if capability.adapter_software
            || capability.gl_renderer.is_empty()
            || gl_is_software(
                &capability.gl_vendor,
                &capability.gl_renderer,
                &capability.gl_version,
            )
            || !capability.egl_loaded
            || !capability.wgl_dx_interop
        {
            assert!(!capability.external_import);
            assert!(!capability.reason.is_empty());
        }
        assert!(capability.summary().contains("gpu capability import="));
    }
}
