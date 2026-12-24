//! D3D11 GPU present and GDI CPU SHM present.
//!
//! GPU path: upload the Wayland buffer, draw a textured quad, flip the swap chain.
//! CPU path: `StretchDIBits` of the same BGRA SHM. A window can use either.

use std::mem::size_of;

use windows::core::s;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0,
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_WRITE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_WRITE_DISCARD, D3D11_SAMPLER_DESC,
    D3D11_BOX, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT,
    ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState,
    ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_ERROR_DEVICE_REMOVED,
    DXGI_ERROR_DEVICE_RESET, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIFactory2, IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::frame::ShmFrame;

const SHADER: &str = r#"
Texture2D tex : register(t0);
SamplerState samp : register(s0);
struct VSOut { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
VSOut vs_main(uint id : SV_VertexID) {
    float2 p[4] = { float2(-1.0, 1.0), float2(1.0, 1.0), float2(-1.0, -1.0), float2(1.0, -1.0) };
    float2 u[4] = { float2(0.0, 0.0), float2(1.0, 0.0), float2(0.0, 1.0), float2(1.0, 1.0) };
    VSOut o;
    o.pos = float4(p[id], 0.0, 1.0);
    o.uv = u[id];
    return o;
}
float4 ps_main(VSOut i) : SV_Target { return tex.Sample(samp, i.uv); }
"#;

#[derive(Clone, Copy)]
pub enum PresentKind {
    Gpu { warp: bool },
    Cpu,
}

impl PresentKind {
    pub fn label(&self) -> &'static str {
        match self {
            PresentKind::Gpu { warp: false } => "d3d11-hardware",
            PresentKind::Gpu { warp: true } => "d3d11-warp",
            PresentKind::Cpu => "gdi-shm",
        }
    }
}

pub struct GpuDevice {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    factory: IDXGIFactory2,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    pub warp: bool,
}

impl GpuDevice {
    pub fn open() -> windows::core::Result<Self> {
        match Self::open_driver(D3D_DRIVER_TYPE_HARDWARE, false) {
            Ok(device) => Ok(device),
            Err(err) => {
                eprintln!("wawona-windows-host: hardware D3D11 unavailable ({err}); using WARP");
                Self::open_driver(D3D_DRIVER_TYPE_WARP, true)
            }
        }
    }

    fn open_driver(
        driver: windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE,
        warp: bool,
    ) -> windows::core::Result<Self> {
        // SAFETY: D3D11CreateDevice writes into the out-params we pass, and the returned COM objects are owned by GpuDevice.
        unsafe {
            let mut device = None;
            let mut context = None;
            let mut level = D3D_FEATURE_LEVEL_11_0;
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut level),
                Some(&mut context),
            )?;
            let device = device.ok_or_else(windows::core::Error::from_thread)?;
            let context = context.ok_or_else(windows::core::Error::from_thread)?;
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let (vs, ps) = compile_shaders(&device)?;
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
            let sampler = sampler.ok_or_else(windows::core::Error::from_thread)?;
            Ok(Self {
                device,
                context,
                factory,
                vs,
                ps,
                sampler,
                warp,
            })
        }
    }

    pub fn window(&self, hwnd: HWND, width: u32, height: u32) -> windows::core::Result<GpuWindow> {
        GpuWindow::new(self, hwnd, width.max(1), height.max(1))
    }

    pub fn device_removed(&self) -> bool {
        // SAFETY: the device is owned by this GpuDevice.
        unsafe { self.device.GetDeviceRemovedReason().is_err() }
    }
}

pub fn is_device_lost(err: &windows::core::Error) -> bool {
    err.code() == DXGI_ERROR_DEVICE_REMOVED || err.code() == DXGI_ERROR_DEVICE_RESET
}

pub struct GpuWindow {
    swap: IDXGISwapChain1,
    width: u32,
    height: u32,
    texture: Option<ID3D11Texture2D>,
    tex_width: u32,
    tex_height: u32,
}

impl GpuWindow {
    fn new(gpu: &GpuDevice, hwnd: HWND, width: u32, height: u32) -> windows::core::Result<Self> {
        // SAFETY: hwnd is a live window created by this process, and the factory/device belong to this GpuDevice.
        unsafe {
            let desc = swap_desc(width, height);
            let swap = gpu
                .factory
                .CreateSwapChainForHwnd(&gpu.device, hwnd, &desc, None, None)?;
            let _ = gpu.factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
            Ok(Self {
                swap,
                width,
                height,
                texture: None,
                tex_width: 0,
                tex_height: 0,
            })
        }
    }

    pub fn present(&mut self, gpu: &GpuDevice, frame: &ShmFrame) -> windows::core::Result<()> {
        self.present_pixels(
            gpu,
            frame.width,
            frame.height,
            frame.stride,
            &frame.pixels,
            &frame.damage,
        )
    }

    pub fn present_pixels(
        &mut self,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
        stride: u32,
        pixels: &[u8],
        damage: &[(u32, u32, u32, u32)],
    ) -> windows::core::Result<()> {
        if width != self.width || height != self.height {
            // SAFETY: the swap chain is owned by this window and is not mapped while we resize.
            unsafe {
                self.swap.ResizeBuffers(
                    0,
                    width.max(1),
                    height.max(1),
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
            }
            self.width = width.max(1);
            self.height = height.max(1);
        }
        // SAFETY: the device, context, and swap chain are live COM objects owned by this presenter.
        unsafe {
            let back: ID3D11Texture2D = self.swap.GetBuffer(0)?;
            let mut rtv: Option<ID3D11RenderTargetView> = None;
            gpu.device.CreateRenderTargetView(&back, None, Some(&mut rtv))?;
            let rtv = rtv.ok_or_else(windows::core::Error::from_thread)?;
            let texture = self.upload_damage(gpu, width, height, stride, pixels, damage)?;
            let mut srv: Option<ID3D11ShaderResourceView> = None;
            gpu.device.CreateShaderResourceView(&texture, None, Some(&mut srv))?;
            let srv = srv.ok_or_else(windows::core::Error::from_thread)?;
            gpu.context.OMSetRenderTargets(Some(&[Some(rtv)]), None);
            gpu.context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.width as f32,
                Height: self.height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            gpu.context.VSSetShader(&gpu.vs, None);
            gpu.context.PSSetShader(&gpu.ps, None);
            gpu.context.PSSetShaderResources(0, Some(&[Some(srv)]));
            gpu.context.PSSetSamplers(0, Some(&[Some(gpu.sampler.clone())]));
            gpu.context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            gpu.context.Draw(4, 0);
            self.swap.Present(1, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }

    fn upload_damage(
        &mut self,
        gpu: &GpuDevice,
        width: u32,
        height: u32,
        stride: u32,
        pixels: &[u8],
        damage: &[(u32, u32, u32, u32)],
    ) -> windows::core::Result<ID3D11Texture2D> {
        if self.texture.is_none() || self.tex_width != width || self.tex_height != height {
            let texture = create_default_texture(&gpu.device, width, height)?;
            update_rect(&gpu.context, &texture, width, height, stride, pixels, 0, 0, width, height);
            self.texture = Some(texture.clone());
            self.tex_width = width;
            self.tex_height = height;
            return Ok(texture);
        }
        let texture = self
            .texture
            .clone()
            .ok_or_else(windows::core::Error::from_thread)?;
        if !damage.is_empty() {
            for &(x, y, w, h) in damage {
                update_rect(
                    &gpu.context,
                    &texture,
                    width,
                    height,
                    stride,
                    pixels,
                    x,
                    y,
                    w,
                    h,
                );
            }
            return Ok(texture);
        }
        update_rect(&gpu.context, &texture, width, height, stride, pixels, 0, 0, width, height);
        Ok(texture)
    }
}

fn create_default_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> windows::core::Result<ID3D11Texture2D> {
    // SAFETY: CreateTexture2D writes an owned texture for this device.
    unsafe {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width.max(1),
            Height: height.max(1),
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        texture.ok_or_else(windows::core::Error::from_thread)
    }
}

fn update_rect(
    context: &ID3D11DeviceContext,
    texture: &ID3D11Texture2D,
    frame_width: u32,
    frame_height: u32,
    stride: u32,
    pixels: &[u8],
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) {
    if width == 0 || height == 0 {
        return;
    }
    let src_off = (y * stride + x * 4) as usize;
    if src_off >= pixels.len() {
        return;
    }
    let boxed = D3D11_BOX {
        left: x,
        top: y,
        front: 0,
        right: x.saturating_add(width).min(frame_width),
        bottom: y.saturating_add(height).min(frame_height),
        back: 1,
    };
    // SAFETY: the source slice stays alive for the UpdateSubresource call, and the box is inside the texture.
    unsafe {
        context.UpdateSubresource(
            texture,
            0,
            Some(&boxed),
            pixels.as_ptr().add(src_off).cast(),
            stride,
            0,
        );
    }
}

fn dirty_rects(prev: &ShmFrame, next: &ShmFrame) -> Vec<(u32, u32, u32, u32)> {
    if prev.pixels == next.pixels && prev.stride == next.stride {
        return Vec::new();
    }
    let mut rects = Vec::new();
    let mut y = 0;
    while y < next.height {
        let mut dirty = false;
        let row = (y * next.stride) as usize;
        let prev_row = (y * prev.stride) as usize;
        let width_bytes = (next.width * 4) as usize;
        if row + width_bytes <= next.pixels.len() && prev_row + width_bytes <= prev.pixels.len() {
            dirty = next.pixels[row..row + width_bytes] != prev.pixels[prev_row..prev_row + width_bytes];
        } else {
            dirty = true;
        }
        if !dirty {
            y += 1;
            continue;
        }
        let start = y;
        y += 1;
        while y < next.height {
            let row = (y * next.stride) as usize;
            let prev_row = (y * prev.stride) as usize;
            let width_bytes = (next.width * 4) as usize;
            let same = row + width_bytes <= next.pixels.len()
                && prev_row + width_bytes <= prev.pixels.len()
                && next.pixels[row..row + width_bytes] == prev.pixels[prev_row..prev_row + width_bytes];
            if same {
                break;
            }
            y += 1;
        }
        rects.push((0, start, next.width, y - start));
    }
    rects
}

fn swap_desc(width: u32, height: u32) -> DXGI_SWAP_CHAIN_DESC1 {
    DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        Scaling: DXGI_SCALING_STRETCH,
        ..Default::default()
    }
}

fn compile_shaders(
    device: &ID3D11Device,
) -> windows::core::Result<(ID3D11VertexShader, ID3D11PixelShader)> {
    // SAFETY: D3DCompile and Create*Shader read the shader bytes and write owned COM blobs.
    unsafe {
        let src = SHADER.as_bytes();
        let mut vs_blob = None;
        D3DCompile(
            src.as_ptr().cast(),
            src.len(),
            None,
            None,
            None,
            s!("vs_main"),
            s!("vs_4_0"),
            0,
            0,
            &mut vs_blob,
            None,
        )?;
        let vs_blob = vs_blob.ok_or_else(windows::core::Error::from_thread)?;
        let vs_bytes = std::slice::from_raw_parts(vs_blob.GetBufferPointer().cast(), vs_blob.GetBufferSize());
        let mut vs = None;
        device.CreateVertexShader(vs_bytes, None, Some(&mut vs))?;
        let vs = vs.ok_or_else(windows::core::Error::from_thread)?;

        let mut ps_blob = None;
        D3DCompile(
            src.as_ptr().cast(),
            src.len(),
            None,
            None,
            None,
            s!("ps_main"),
            s!("ps_4_0"),
            0,
            0,
            &mut ps_blob,
            None,
        )?;
        let ps_blob = ps_blob.ok_or_else(windows::core::Error::from_thread)?;
        let ps_bytes = std::slice::from_raw_parts(ps_blob.GetBufferPointer().cast(), ps_blob.GetBufferSize());
        let mut ps = None;
        device.CreatePixelShader(ps_bytes, None, Some(&mut ps))?;
        let ps = ps.ok_or_else(windows::core::Error::from_thread)?;
        Ok((vs, ps))
    }
}

fn upload(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    frame: &ShmFrame,
) -> windows::core::Result<ID3D11Texture2D> {
    // SAFETY: Map returns a writable pointer covering RowPitch * height bytes, and frame rows fit that stride.
    unsafe {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: frame.width.max(1),
            Height: frame.height.max(1),
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
        };
        let mut texture = None;
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture = texture.ok_or_else(windows::core::Error::from_thread)?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&texture, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        let dst_stride = mapped.RowPitch as usize;
        let src_stride = frame.stride as usize;
        let rows = frame.height as usize;
        let src = frame.pixels.as_ptr();
        let dst = mapped.pData.cast::<u8>();
        for y in 0..rows {
            let src_off = y.saturating_mul(src_stride);
            if src_off >= frame.pixels.len() {
                break;
            }
            let copy = src_stride
                .min(dst_stride)
                .min(frame.pixels.len() - src_off);
            std::ptr::copy_nonoverlapping(src.add(src_off), dst.add(y * dst_stride), copy);
        }
        context.Unmap(&texture, 0);
        Ok(texture)
    }
}

/// Client-side present. The HWND is layered so transparent shadow pixels stay
/// transparent and the desktop shows through. Pixels are treated as
/// premultiplied BGRA, matching `wl_shm` ARGB8888.
pub fn present_layered(hwnd: HWND, frame: &ShmFrame) -> windows::core::Result<()> {
    if frame.width == 0 || frame.height == 0 || frame.pixels.is_empty() {
        return Ok(());
    }
    // SAFETY: hwnd is a live layered window. The DIB is selected only for the UpdateLayeredWindow call.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let memory = CreateCompatibleDC(Some(screen));
        if memory.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return Err(windows::core::Error::from_thread());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: frame.width as i32,
                biHeight: -(frame.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let bitmap = match bitmap {
            Ok(bitmap) if !bits.is_null() => bitmap,
            _ => {
                let _ = DeleteDC(memory);
                let _ = ReleaseDC(None, screen);
                return Err(windows::core::Error::from_thread());
            }
        };
        let stride = frame.width as usize * 4;
        let dst = std::slice::from_raw_parts_mut(bits.cast::<u8>(), stride * frame.height as usize);
        for y in 0..frame.height as usize {
            let src_off = y.saturating_mul(frame.stride as usize);
            let dst_off = y.saturating_mul(stride);
            if src_off >= frame.pixels.len() {
                break;
            }
            let copy = stride.min(frame.pixels.len() - src_off);
            dst[dst_off..dst_off + copy].copy_from_slice(&frame.pixels[src_off..src_off + copy]);
        }
        let previous = SelectObject(memory, bitmap.into());
        let size = windows::Win32::Foundation::SIZE {
            cx: frame.width as i32,
            cy: frame.height as i32,
        };
        let source = windows::Win32::Foundation::POINT { x: 0, y: 0 };
        let blend = windows::Win32::Graphics::Gdi::BLENDFUNCTION {
            BlendOp: windows::Win32::Graphics::Gdi::AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: windows::Win32::Graphics::Gdi::AC_SRC_ALPHA as u8,
        };
        let updated = UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&size),
            Some(memory),
            Some(&source),
            windows::Win32::Foundation::COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = SelectObject(memory, previous);
        let _ = DeleteObject(HBITMAP(bitmap.0).into());
        let _ = DeleteDC(memory);
        let _ = ReleaseDC(None, screen);
        updated
    }
}

/// CPU SHM present. GDI copies the Wayland buffer into the window DC.
pub fn present_cpu(hwnd: HWND, frame: &ShmFrame) -> windows::core::Result<()> {
    // SAFETY: hwnd is a live window, GetDC/ReleaseDC are paired, and StretchDIBits reads frame.pixels.
    unsafe {
        let dc = GetDC(Some(hwnd));
        if dc.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: frame.width as i32,
                biHeight: -(frame.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut client = windows::Win32::Foundation::RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
        let dest_w = (client.right - client.left).max(1);
        let dest_h = (client.bottom - client.top).max(1);
        let drawn = StretchDIBits(
            dc,
            0,
            0,
            dest_w,
            dest_h,
            0,
            0,
            frame.width as i32,
            frame.height as i32,
            Some(frame.pixels.as_ptr().cast()),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        let _ = ReleaseDC(Some(hwnd), dc);
        if drawn == 0 {
            return Err(windows::core::Error::from_thread());
        }
        Ok(())
    }
}
