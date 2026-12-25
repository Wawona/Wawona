//! Bounded ICC RGB matrix/TRC conversion. ICC data never enters the archive.
use crate::{require, Result, MAX_IMAGE_BYTES};
use image::RgbaImage;
use moxcms::{ColorProfile, Layout, ParsingOptions, RenderingIntent, TransformOptions};
use std::collections::BTreeMap;

const MAX_PROFILE: usize = 1024 * 1024;
const MAX_TAGS: usize = 128;
const MAX_TRC: usize = 16_384;
const INVALID: &str = "invalid color profile";
const UNSUPPORTED: &str = "unsupported color profile";

fn be32(data: &[u8], offset: usize) -> Result<usize> {
    Ok(u32::from_be_bytes(
        data.get(offset..offset + 4)
            .ok_or(INVALID)?
            .try_into()
            .map_err(|_| INVALID)?,
    ) as usize)
}

// ICC v2/v4 RGB display/input matrix profiles only. Complex LUT, device
// link, HDR/CMYK/other spaces remain quarantined. Validate the entire tag
// directory before handing the bounded profile to the color engine.
fn profile(bytes: &[u8]) -> Result<ColorProfile> {
    require(bytes.len() >= 132 && bytes.len() <= MAX_PROFILE, INVALID)?;
    require(
        be32(bytes, 0)? == bytes.len() && &bytes[36..40] == b"acsp",
        INVALID,
    )?;
    require(
        matches!(bytes[8], 2 | 4)
            && matches!(&bytes[12..16], b"mntr" | b"scnr" | b"spac")
            && &bytes[16..20] == b"RGB "
            && &bytes[20..24] == b"XYZ ",
        UNSUPPORTED,
    )?;
    let count = be32(bytes, 128)?;
    require((1..=MAX_TAGS).contains(&count), INVALID)?;
    let table_end = 132 + 12 * count;
    require(table_end <= bytes.len(), INVALID)?;
    let mut tags = BTreeMap::new();
    let mut spans = Vec::new();
    for tag in bytes[132..table_end].chunks_exact(12) {
        let sig: [u8; 4] = tag[..4].try_into().map_err(|_| INVALID)?;
        let start = be32(tag, 4)?;
        let len = be32(tag, 8)?;
        let end = start.checked_add(len).ok_or(INVALID)?;
        require(
            start >= table_end && start % 4 == 0 && len >= 8 && end <= bytes.len(),
            INVALID,
        )?;
        require(tags.insert(sig, &bytes[start..end]).is_none(), INVALID)?;
        spans.push((start, end));
        // Don't silently prefer a matrix if the source advertises a different
        // color transformation; this is intentionally not a general ICC engine.
        require(
            !matches!(&sig[..3], b"A2B" | b"B2A" | b"D2B" | b"B2D")
                && !matches!(&sig, b"gamt" | b"pre0" | b"pre1" | b"pre2"),
            UNSUPPORTED,
        )?;
    }
    spans.sort_unstable();
    spans.dedup(); // ICC permits several tags to share the same exact payload.
    require(spans.windows(2).all(|w| w[0].1 <= w[1].0), INVALID)?;
    for sig in [b"rXYZ", b"gXYZ", b"bXYZ", b"wtpt"] {
        let value = tags.get(sig).ok_or(INVALID)?;
        require(value.len() == 20 && &value[..4] == b"XYZ ", INVALID)?;
    }
    for sig in [b"rTRC", b"gTRC", b"bTRC"] {
        let value = tags.get(sig).ok_or(INVALID)?;
        require(value.len() >= 12, INVALID)?;
        let expected = match &value[..4] {
            b"curv" => {
                let n = be32(value, 8)?;
                require(n <= MAX_TRC, UNSUPPORTED)?;
                12 + 2 * n
            }
            b"para" => {
                let function = u16::from_be_bytes([value[8], value[9]]) as usize;
                12 + 4 * *[1, 3, 4, 5, 7].get(function).ok_or(UNSUPPORTED)?
            }
            _ => return Err(UNSUPPORTED),
        };
        require(
            value.len() >= expected
                && value.len() <= expected.next_multiple_of(4)
                && value[expected..].iter().all(|b| *b == 0),
            INVALID,
        )?;
    }
    if let Some(cicp) = tags.get(b"cicp") {
        require(cicp.len() == 12 && &cicp[..4] == b"cicp", INVALID)?;
        // A profile with HDR or unknown transfer characteristics needs a
        // separately reviewed tone-mapping path, not simple SDR clipping.
        require(
            matches!(cicp[9], 1 | 4 | 5 | 6 | 7 | 8 | 13 | 14 | 15),
            UNSUPPORTED,
        )?;
    }
    let p = ColorProfile::new_from_slice_with_options(
        bytes,
        ParsingOptions {
            max_profile_size: MAX_PROFILE + 1,
            max_allowed_clut_size: 0,
            max_allowed_trc_size: MAX_TRC,
        },
    )
    .map_err(|_| INVALID)?;
    // Reject broken/non-invertible primaries and non-physical transfer curves.
    let r = p.red_colorant;
    let g = p.green_colorant;
    let b = p.blue_colorant;
    let determinant = r.x * (g.y * b.z - g.z * b.y) - g.x * (r.y * b.z - r.z * b.y)
        + b.x * (r.y * g.z - r.z * g.y);
    require(
        determinant.is_finite()
            && determinant.abs() > 1e-6
            && [r.x, r.y, r.z, g.x, g.y, g.z, b.x, b.y, b.z]
                .iter()
                .all(|x| x.is_finite() && x.abs() <= 4.0),
        INVALID,
    )?;
    for curve in [&p.red_trc, &p.green_trc, &p.blue_trc] {
        let evaluate = curve
            .as_ref()
            .ok_or(INVALID)?
            .make_linear_evaluator()
            .map_err(|_| INVALID)?;
        let mut last = -0.001;
        for i in 0..=1024 {
            let y = evaluate.evaluate_value(i as f32 / 1024.0);
            require(
                y.is_finite() && (-0.001..=1.001).contains(&y) && y + 1e-5 >= last,
                INVALID,
            )?;
            last = y;
        }
        require(last >= 0.95, INVALID)?;
    }
    Ok(p)
}

/// Convert before encoding, using row-sized scratch space and retaining alpha.
/// Non-profiled images keep their existing canonical pixel digest.
pub fn convert_rgb_to_srgb(rgba: &mut RgbaImage, bytes: &[u8]) -> Result<()> {
    let src = profile(bytes)?;
    let dst = ColorProfile::new_srgb();
    let transform = src
        .create_transform_8bit(
            Layout::Rgba,
            &dst,
            Layout::Rgba,
            TransformOptions {
                rendering_intent: RenderingIntent::RelativeColorimetric,
                allow_use_cicp_transfer: false,
                prefer_fixed_point: false,
                ..Default::default()
            },
        )
        .map_err(|_| "color conversion failed")?;
    let stride = rgba.width() as usize * 4;
    let mut row = vec![0u8; stride];
    for pixels in rgba.as_mut().chunks_exact_mut(stride) {
        transform
            .transform(pixels, &mut row)
            .map_err(|_| "color conversion failed")?;
        for (old, new) in pixels.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
            old[..3].copy_from_slice(&new[..3]); // alpha is not color.
        }
    }
    Ok(())
}

// JPEG ICC APP2 sequence must be complete and unambiguous. A decoder may
// silently omit malformed ICC metadata, so track marker presence separately.
pub fn jpeg_icc_expected(raw: &[u8]) -> Result<bool> {
    let mut cursor = 2usize; // SOI already identified by image::guess_format
    let mut total = 0usize;
    let mut count = 0u8;
    let mut seen = [false; 256];
    while cursor < raw.len() {
        require(raw[cursor] == 0xff, "invalid image header")?;
        while raw.get(cursor) == Some(&0xff) {
            cursor += 1;
        }
        let marker = *raw.get(cursor).ok_or("invalid image header")?;
        cursor += 1;
        if matches!(marker, 0xda | 0xd9) {
            break;
        }
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        let header = raw.get(cursor..cursor + 2).ok_or("invalid image header")?;
        let len =
            u16::from_be_bytes(header.try_into().map_err(|_| "invalid image header")?) as usize;
        require(
            len >= 2 && cursor + len <= raw.len() && cursor + len <= MAX_IMAGE_BYTES,
            "invalid image header",
        )?;
        let payload = &raw[cursor + 2..cursor + len];
        if marker == 0xe2 && payload.starts_with(b"ICC_PROFILE") {
            require(
                payload.starts_with(b"ICC_PROFILE\0") && payload.len() > 14,
                INVALID,
            )?;
            let index = payload[12];
            let n = payload[13];
            require(
                n > 0
                    && index > 0
                    && index <= n
                    && (count == 0 || count == n)
                    && !seen[index as usize],
                INVALID,
            )?;
            count = n;
            seen[index as usize] = true;
            total = total.checked_add(payload.len() - 14).ok_or(INVALID)?;
            require(total <= MAX_PROFILE, INVALID)?;
        }
        cursor += len;
    }
    require(count == 0 || (1..=count).all(|i| seen[i as usize]), INVALID)?;
    Ok(count != 0)
}
