//! One copied Wayland SHM frame, ready for a native window.

#[derive(Clone, Debug)]
pub enum HostEvent {
    Frame(ShmFrame),
    Closed { surface_id: u64 },
    Activate { surface_id: u64 },
    Cursor { surface_id: u64, shape: u32 },
}

#[derive(Clone, Debug)]
pub struct ShmFrame {
    pub surface_id: u64,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub frame_seq: u64,
    /// Little-endian BGRA, row 0 at the top. Same layout as `wl_shm` ARGB8888.
    pub pixels: Vec<u8>,
    /// Window-local damage in physical pixels. Empty means the presenter decides.
    pub damage: Vec<(u32, u32, u32, u32)>,
}

impl ShmFrame {
    pub fn byte_len(&self) -> usize {
        self.pixels.len()
    }

    /// Top-left pixel as a little-endian u32. Demo frames store `frame_seq` here.
    pub fn corner_seq(&self) -> Option<u32> {
        let px = self.pixels.get(..4)?;
        Some(u32::from_le_bytes([px[0], px[1], px[2], px[3]]))
    }
}

/// Pack a demo frame. The moving bar and the corner pixel both advance with `seq`.
pub fn paint_demo(surface_id: u64, seq: u64, width: u32, height: u32) -> ShmFrame {
    let stride = width.saturating_mul(4);
    let mut pixels = vec![0u8; stride as usize * height as usize];
    let bar = ((seq * 4) as u32) % width.max(1);
    for y in 0..height {
        for x in 0..width {
            let i = (y * stride + x * 4) as usize;
            let hue = ((x + y + seq as u32) & 0xff) as u8;
            let on_bar = x.abs_diff(bar) < 8;
            let (b, g, r) = if surface_id == 1 {
                if on_bar {
                    (0xff, 0xff, 0xff)
                } else {
                    (0x30, hue, 0xa0)
                }
            } else if on_bar {
                (0x20, 0xc0, 0xff)
            } else if ((x / 32) + (y / 32)) % 2 == 0 {
                (0x28, 0x28, 0x2c)
            } else {
                (0x48, 0x48, 0x50)
            };
            pixels[i] = b;
            pixels[i + 1] = g;
            pixels[i + 2] = r;
            pixels[i + 3] = 0xff;
        }
    }
    // Freshness probe: the first pixel is the frame number, not a color.
    let mark = (seq as u32).to_le_bytes();
    if pixels.len() >= 4 {
        pixels[..4].copy_from_slice(&mark);
    }
    ShmFrame {
        surface_id,
        title: if surface_id == 1 {
            "Wayland GPU".into()
        } else {
            "Wayland CPU SHM".into()
        },
        width,
        height,
        stride,
        frame_seq: seq,
        pixels,
        damage: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_pixel_is_the_frame_number() {
        let frame = paint_demo(1, 42, 32, 16);
        assert_eq!(frame.corner_seq(), Some(42));
        assert_eq!(frame.pixels.len(), 32 * 16 * 4);
    }
}
