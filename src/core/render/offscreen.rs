//! Offscreen CPU composition of already-committed SHM imports.
//! This is not native scanout and not a second compositor.

/// One imported SHM view. The compositor owns this copy.
/// The client keeps its pool.
#[derive(Clone, Debug)]
pub struct ImportedShm {
    pub surface_id: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pixels: Vec<u8>,
    pub format: ShmFormat,
}

/// Wayland SHM formats this blitter understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShmFormat {
    /// Opaque. The high byte is unused.
    Xrgb8888,
    /// Premultiplied BGRA.
    Argb8888,
}

/// Composed output. `native_scanout` stays false.
#[derive(Clone, Debug)]
pub struct OffscreenOutput {
    pub output_id: u64,
    pub frame_id: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pixels: Vec<u8>,
    pub native_scanout: bool,
}

fn pix_at(buf: &[u8], stride: u32, x: u32, y: u32) -> [u8; 4] {
    let i = y as usize * stride as usize + x as usize * 4;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn put_pix(buf: &mut [u8], stride: u32, x: u32, y: u32, px: [u8; 4]) {
    let i = y as usize * stride as usize + x as usize * 4;
    buf[i..i + 4].copy_from_slice(&px);
}

fn over(dst: [u8; 4], src: [u8; 4], format: ShmFormat) -> [u8; 4] {
    let a = match format {
        ShmFormat::Xrgb8888 => 255u32,
        ShmFormat::Argb8888 => u32::from(src[3]),
    };
    let inv = 255 - a;
    let mix = |s: u8, d: u8| -> u8 { (u32::from(s) + u32::from(d) * inv / 255) as u8 };
    [
        mix(src[0], dst[0]),
        mix(src[1], dst[1]),
        mix(src[2], dst[2]),
        mix(a as u8, dst[3]),
    ]
}

/// Paint `layers` back-to-front into a new buffer. Edges outside the output are clipped.
pub fn composite(
    output_id: u64,
    frame_id: u64,
    width: u32,
    height: u32,
    background: [u8; 4],
    layers: &[ImportedShm],
) -> OffscreenOutput {
    let stride = width.saturating_mul(4);
    let mut pixels = vec![0u8; stride as usize * height as usize];
    for y in 0..height {
        for x in 0..width {
            put_pix(&mut pixels, stride, x, y, background);
        }
    }
    for layer in layers {
        blit_layer(
            &mut pixels,
            stride,
            width,
            height,
            layer,
            0,
            0,
            width,
            height,
        );
    }
    OffscreenOutput {
        output_id,
        frame_id,
        width,
        height,
        stride,
        pixels,
        native_scanout: false,
    }
}

/// Repaint only the output rectangle from `layers`, back to front, over `dst`.
pub fn composite_damage(
    dst: &mut OffscreenOutput,
    layers: &[ImportedShm],
    dx: u32,
    dy: u32,
    dw: u32,
    dh: u32,
) {
    for layer in layers {
        blit_layer(
            &mut dst.pixels,
            dst.stride,
            dst.width,
            dst.height,
            layer,
            dx,
            dy,
            dw,
            dh,
        );
    }
}

fn blit_layer(
    dst: &mut [u8],
    dst_stride: u32,
    out_w: u32,
    out_h: u32,
    layer: &ImportedShm,
    dx: u32,
    dy: u32,
    dw: u32,
    dh: u32,
) {
    let x0 = dx;
    let y0 = dy;
    let x1 = dx.saturating_add(dw).min(out_w);
    let y1 = dy.saturating_add(dh).min(out_h);
    for y in y0..y1 {
        for x in x0..x1 {
            let lx = x as i32 - layer.x;
            let ly = y as i32 - layer.y;
            if lx < 0 || ly < 0 || lx >= layer.width as i32 || ly >= layer.height as i32 {
                continue;
            }
            let src = pix_at(&layer.pixels, layer.stride, lx as u32, ly as u32);
            let old = pix_at(dst, dst_stride, x, y);
            put_pix(dst, dst_stride, x, y, over(old, src, layer.format));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(format: ShmFormat, px: [u8; 4]) -> ImportedShm {
        ImportedShm {
            surface_id: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            stride: 4,
            pixels: px.to_vec(),
            format,
        }
    }

    fn out_px(format: ShmFormat, src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
        let painted = composite(1, 1, 1, 1, dst, &[layer(format, src)]);
        let i = 0;
        [
            painted.pixels[i],
            painted.pixels[i + 1],
            painted.pixels[i + 2],
            painted.pixels[i + 3],
        ]
    }

    #[test]
    fn xrgb_ignores_unused_byte() {
        let rgb = [10u8, 20, 30];
        for unused in [0u8, 128, 255] {
            let got = out_px(
                ShmFormat::Xrgb8888,
                [rgb[0], rgb[1], rgb[2], unused],
                [1, 2, 3, 255],
            );
            assert_eq!(got, [10, 20, 30, 255], "unused {unused}");
        }
    }

    #[test]
    fn argb_premultiplied_and_channels() {
        let white = [255u8, 255, 255, 255];
        assert_eq!(
            out_px(ShmFormat::Argb8888, [0, 0, 255, 255], white),
            [0, 0, 255, 255]
        );
        assert_eq!(out_px(ShmFormat::Argb8888, [0, 0, 0, 0], white), white);
        let partial = out_px(ShmFormat::Argb8888, [64, 0, 0, 128], white);
        assert_eq!(partial, [191, 127, 127, 255]);
    }
}
