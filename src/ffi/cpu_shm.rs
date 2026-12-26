//! CPU presentation copy from a real little-endian Wayland SHM commit into
//! a native RGBA8888 target. No compositor, source synthesis or scanout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shm32Format {
    Argb8888,
    Xrgb8888,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyError {
    Dimensions,
    Stride,
    Overflow,
    SourceBounds,
    DestinationBounds,
}

/// Last byte actually accessed by a row copy (excluding trailing padding).
pub fn byte_span(width: u32, height: u32, stride: usize) -> Result<usize, CopyError> {
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err(CopyError::Dimensions);
    }
    let row = (width as usize).checked_mul(4).ok_or(CopyError::Overflow)?;
    if stride < row || stride % 4 != 0 {
        return Err(CopyError::Stride);
    }
    let span = ((height - 1) as usize)
        .checked_mul(stride)
        .and_then(|n| n.checked_add(row))
        .ok_or(CopyError::Overflow)?;
    if span > isize::MAX as usize {
        return Err(CopyError::Overflow);
    }
    Ok(span)
}

/// Copy only client pixels, never untrusted source padding. Wayland alpha is
/// premultiplied for ARGB; XRGB has unused alpha and becomes fully opaque.
/// Destination stride is bytes, not ANativeWindow's pixel count.
pub fn copy_shm32_to_rgba(
    source: &[u8],
    width: u32,
    height: u32,
    source_stride: usize,
    format: Shm32Format,
    destination: &mut [u8],
    destination_stride: usize,
) -> Result<(), CopyError> {
    let source_span = byte_span(width, height, source_stride)?;
    let destination_span = byte_span(width, height, destination_stride)?;
    if source.len() < source_span {
        return Err(CopyError::SourceBounds);
    }
    if destination.len() < destination_span {
        return Err(CopyError::DestinationBounds);
    }
    let row = width as usize * 4;
    for y in 0..height as usize {
        let src = &source[y * source_stride..y * source_stride + row];
        let dst = &mut destination[y * destination_stride..y * destination_stride + row];
        for (pixel, output) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            output.copy_from_slice(&[
                pixel[2],
                pixel[1],
                pixel[0],
                if format == Shm32Format::Xrgb8888 {
                    255
                } else {
                    pixel[3]
                },
            ]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_bgra_quadrants_with_padded_native_and_client_rows() {
        let source = [
            0, 0, 255, 0, 0, 255, 0, 0, 17, 17, 17, 17, 255, 0, 0, 0, 255, 255, 255, 0,
        ];
        let mut dst = [0xAA; 24];
        copy_shm32_to_rgba(&source, 2, 2, 12, Shm32Format::Xrgb8888, &mut dst, 12).unwrap();
        assert_eq!(
            &dst[..],
            &[
                255, 0, 0, 255, 0, 255, 0, 255, 0xAA, 0xAA, 0xAA, 0xAA, 0, 0, 255, 255, 255, 255,
                255, 255, 0xAA, 0xAA, 0xAA, 0xAA
            ]
        );
    }
    #[test]
    fn argb_premultiplied_alpha_preserved() {
        let mut dst = [0; 4];
        copy_shm32_to_rgba(
            &[8, 16, 32, 64],
            1,
            1,
            4,
            Shm32Format::Argb8888,
            &mut dst,
            4,
        )
        .unwrap();
        assert_eq!(dst, [32, 16, 8, 64]);
    }
    #[test]
    fn rejects_zero_huge_stride_unaligned_and_short_buffers_without_writes() {
        let mut dst = [0xCC; 16];
        for (width, height, stride, expect) in [
            (0, 1, 4, CopyError::Dimensions),
            (16385, 1, 65540, CopyError::Dimensions),
            (2, 1, 4, CopyError::Stride),
            (1, 1, 5, CopyError::Stride),
            (1, 2, usize::MAX - 3, CopyError::Overflow),
            (2, 2, 8, CopyError::SourceBounds),
        ] {
            assert_eq!(
                copy_shm32_to_rgba(
                    &[0; 4],
                    width,
                    height,
                    stride,
                    Shm32Format::Xrgb8888,
                    &mut dst,
                    8
                ),
                Err(expect)
            );
            assert_eq!(dst, [0xCC; 16]);
        }
        assert_eq!(
            copy_shm32_to_rgba(&[0; 16], 2, 2, 8, Shm32Format::Xrgb8888, &mut dst[..7], 8),
            Err(CopyError::DestinationBounds)
        );
        assert_eq!(dst, [0xCC; 16]);
    }
}

/// Convert coordinates reported by a real native view, not its buffer
/// geometry, to the client image coordinate space.
pub fn map_view_to_client(
    x: f32,
    y: f32,
    width: i32,
    height: i32,
    client_width: u32,
    client_height: u32,
) -> Option<(f64, f64)> {
    if !x.is_finite()
        || !y.is_finite()
        || width <= 0
        || height <= 0
        || width > 16384
        || height > 16384
        || client_width == 0
        || client_height == 0
        || x < 0.0
        || y < 0.0
        || f64::from(x) >= f64::from(width)
        || f64::from(y) >= f64::from(height)
    {
        return None;
    }
    Some((
        f64::from(x) * f64::from(client_width) / f64::from(width),
        f64::from(y) * f64::from(client_height) / f64::from(height),
    ))
}

#[cfg(test)]
mod input_geometry_tests {
    use super::map_view_to_client;
    #[test]
    fn maps_actual_view_extent_not_native_buffer_geometry() {
        assert_eq!(
            map_view_to_client(250.0, 500.0, 1000, 2000, 96, 64),
            Some((24.0, 16.0))
        );
        assert_eq!(
            map_view_to_client(1500.0, 750.0, 2000, 1000, 96, 64),
            Some((72.0, 48.0))
        );
        assert!(map_view_to_client(f32::NAN, 1.0, 100, 100, 96, 64).is_none());
        assert!(map_view_to_client(100.0, 1.0, 100, 100, 96, 64).is_none());
        assert!(map_view_to_client(1.0, 1.0, 0, 100, 96, 64).is_none());
    }
}
