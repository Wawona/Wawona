use image::{codecs::png::PngEncoder, ImageEncoder};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use wawona_gallery_sync::*;

const T0: &str = "2026-01-01T00:00:00Z";
const T1: &str = "2026-02-01T00:00:00Z";
const T2: &str = "2026-03-01T00:00:00Z";

fn cfg() -> Config {
    Config {
        scope: Scope {
            guild_id: "100".into(),
            channel_id: "200".into(),
        },
        source_salt: "a".repeat(64),
    }
}

fn att(id: &str) -> Attachment {
    Attachment {
        id: id.into(),
        url: format!(
            "https://cdn.discordapp.com/attachments/200/{id}/demo.png?token=synthetic-private"
        ),
        filename: "demo.png".into(),
        content_type: "image/png".into(),
        size: 31,
    }
}

fn msg(id: &str, attachments: Vec<Attachment>) -> Message {
    Message {
        id: id.into(),
        channel_id: "200".into(),
        posted_at: T0.into(),
        edited_at: None,
        attachments,
    }
}

fn reply(before: Option<&str>, messages: Vec<Message>) -> Reply {
    Reply {
        before: before.map(str::to_owned),
        status: 200,
        retry_after_ms: None,
        messages,
    }
}

fn fixture(replies: Vec<Reply>) -> Scan {
    Scan {
        scope: cfg().scope,
        attachment_access_verified: true,
        replies,
    }
}

fn complete_scan() -> Scan {
    fixture(vec![
        reply(None, vec![msg("500", vec![att("700")]), msg("400", vec![])]),
        reply(Some("400"), vec![msg("300", vec![att("600")])]),
        reply(Some("300"), vec![]),
    ])
}

#[test]
fn complete_scan_idempotent_and_opaque() {
    let inv = scan(&cfg(), &complete_scan()).unwrap();
    assert_eq!(inv.entries.len(), 2);
    assert_eq!(plan(&inv, None).unwrap().added, 2);
    assert_eq!(plan(&inv, Some(&inv)).unwrap().unchanged, 2);
    let data = serde_json::to_string(&inv).unwrap();
    assert!(
        !data.contains("synthetic-private")
            && !data.contains("demo.png")
            && !data.contains("cdn.discordapp")
    );
    let mut rotated = complete_scan();
    rotated.replies[0].messages[0].attachments[0]
        .url
        .push_str("&renewed=1");
    assert_eq!(
        plan(&scan(&cfg(), &rotated).unwrap(), Some(&inv))
            .unwrap()
            .unchanged,
        2
    );
}

#[test]
fn edit_and_absence_are_review_candidates() {
    let old = scan(&cfg(), &complete_scan()).unwrap();
    let mut changed = complete_scan();
    changed.replies[0].messages[0].edited_at = Some(T1.into());
    changed.replies[1].messages[0].attachments.clear();
    let plan = plan(&scan(&cfg(), &changed).unwrap(), Some(&old)).unwrap();
    assert_eq!(plan.changed_metadata, 1);
    assert_eq!(plan.absent_requires_review, 1);
    assert_eq!(plan.added, 0);
}

#[test]
fn wrong_scope_permission_and_partial_never_reconcile() {
    let mut partial = complete_scan();
    partial.replies.pop();
    assert!(scan(&cfg(), &partial).is_err());
    partial.replies.push(Reply {
        before: Some("300".into()),
        status: 403,
        retry_after_ms: None,
        messages: vec![],
    });
    assert!(scan(&cfg(), &partial).is_err());
    let mut wrong = complete_scan();
    wrong.scope.guild_id = "999".into();
    assert!(scan(&cfg(), &wrong).is_err());
    let mut wrong = complete_scan();
    wrong.replies[1].messages[0].channel_id = "999".into();
    assert!(scan(&cfg(), &wrong).is_err());
    let mut denied = complete_scan();
    denied.attachment_access_verified = false;
    assert!(scan(&cfg(), &denied).is_err());
}

#[test]
fn replay_cursor_and_rate_limit_are_checked() {
    let mut retry = complete_scan();
    retry.replies.insert(
        1,
        Reply {
            before: Some("400".into()),
            status: 429,
            retry_after_ms: Some(3500),
            messages: vec![],
        },
    );
    assert!(scan(&cfg(), &retry).is_ok());
    retry.replies[1].retry_after_ms = None;
    assert!(scan(&cfg(), &retry).is_err());
    let mut wrong = complete_scan();
    wrong.replies[1].messages[0].id = "500".into();
    assert!(scan(&cfg(), &wrong).is_err());
    let mut duplicate = complete_scan();
    duplicate.replies[0].messages[0]
        .attachments
        .push(att("700"));
    assert!(scan(&cfg(), &duplicate).is_err());
    let mut incomplete = complete_scan();
    for _ in 0..4 {
        incomplete.replies.insert(
            1,
            Reply {
                before: Some("400".into()),
                status: 429,
                retry_after_ms: Some(1000),
                messages: vec![],
            },
        );
    }
    assert!(scan(&cfg(), &incomplete).is_err());
}

#[test]
fn unsafe_attachments_quarantine_without_discarding_valid_rows() {
    let mut data = complete_scan();
    let mut bad = att("701");
    bad.url = "https://cdn.discordapp.com.evil.test/attachments/200/701/demo.png".into();
    let mut wrong_chan = att("702");
    wrong_chan.url = "https://cdn.discordapp.com/attachments/999/702/demo.png".into();
    let mut encoded = att("703");
    encoded.url = "https://cdn.discordapp.com/attachments/200/703/evil%2f.png".into();
    let mut oversize = att("704");
    oversize.size = MAX_IMAGE_BYTES + 1;
    let mut video = att("705");
    video.content_type = "video/mp4".into();
    let mut credentials = att("706");
    credentials.url =
        "https://alice:password@cdn.discordapp.com/attachments/200/706/demo.png".into();
    data.replies[0].messages[0].attachments.extend([
        bad,
        wrong_chan,
        encoded,
        oversize,
        video,
        credentials,
    ]);
    let p = plan(&scan(&cfg(), &data).unwrap(), None).unwrap();
    assert_eq!(p.scanned, 8);
    assert_eq!(p.admitted_metadata, 2);
    assert_eq!(p.quarantined_metadata, 6);
}

fn fixture_png() -> Vec<u8> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &[255, 0, 0, 255, 0, 20, 255, 200],
            2,
            1,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    png
}

// Add a valid ancillary chunk to ensure pixel-identical assets deduplicate
// after stripping metadata. Local synthetic string only.
fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = !0u32;
    for b in kind.iter().chain(data) {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
    out
}

#[test]
fn actual_png_reencoding_deduplicates_and_removes_metadata() {
    let png = fixture_png();
    let mut annotated = png.clone();
    let pos = annotated.len() - 12;
    annotated.splice(
        pos..pos,
        chunk(b"tEXt", b"Comment\0synthetic-private-comment"),
    );
    let (one, first) = sanitize(&png).unwrap();
    let (two, second) = sanitize(&annotated).unwrap();
    assert_eq!(one, two);
    assert_eq!(first, second);
    assert!(!second.windows(7).any(|v| v == b"Comment"));
    assert_eq!(one.width, 2);
    assert_eq!(one.height, 1);
    assert_eq!(one.sha256, digest(&second));
    assert_eq!(sanitize(&second).unwrap().1, second);
}

#[test]
fn reject_corrupt_animated_excess_trailing_and_non_images() {
    let mut png = fixture_png();
    assert!(sanitize(b"<svg></svg>").is_err());
    assert!(sanitize(&png[..20]).is_err());
    png.push(0);
    assert!(sanitize(&png).is_err());
    let mut animated = fixture_png();
    animated.splice(33..33, chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]));
    assert!(sanitize(&animated).is_err());
    assert!(sanitize(&vec![0; MAX_IMAGE_BYTES + 1]).is_err());
}

fn reviewed_manifest(asset: &Asset) -> Value {
    json!({
      "schema_version":1,
      "entries":[{
        "id":format!("sha256:{}",asset.sha256), "asset":asset,
        "title":"Synthetic test scene","description":"Fixture, not platform proof.","alt":"Red and blue pixels",
        "platforms":[],"devices":[],"features":[],"status":"unknown","revision":1,
        "metadata_modified_at":T1,"reviewed_at":T1,"privacy":"approved",
        "sources":[{"source_key":format!("sha256:{}", "a".repeat(64)),"posted_at":T0,
          "imported_at":T0,"created_at":null,"source_modified_at":null,"permission":"owner",
          "consent_ref":format!("sha256:{}", "b".repeat(64))}],"evidence":[]
      }],"tombstones":[]
    })
}

fn parse(value: Value) -> Manifest {
    serde_json::from_value(value).unwrap()
}

#[test]
fn rejects_unreviewed_source_or_private_fields_and_unsupported_current_claim() {
    let asset = sanitize(&fixture_png()).unwrap().0;
    let base = reviewed_manifest(&asset);
    assert!(validate_metadata(&parse(base.clone())).is_ok());
    let mut no_review = base.clone();
    no_review["entries"][0]["privacy"] = json!("pending");
    assert!(validate_metadata(&parse(no_review)).is_err());
    let mut no_consent = base.clone();
    no_consent["entries"][0]["sources"][0]["permission"] = json!("unknown");
    assert!(validate_metadata(&parse(no_consent)).is_err());
    let mut raw = base.clone();
    raw["entries"][0]["sources"][0]["url"] = json!("https://cdn.discordapp.com/private");
    assert!(serde_json::from_value::<Manifest>(raw).is_err());
    let mut missing = base.clone();
    missing["entries"][0]["sources"][0]
        .as_object_mut()
        .unwrap()
        .remove("created_at");
    assert!(serde_json::from_value::<Manifest>(missing).is_err());
    let mut unsupported = base.clone();
    unsupported["entries"][0]["status"] = json!("current");
    assert!(validate_metadata(&parse(unsupported)).is_err());
    let mut traversal = base.clone();
    traversal["entries"][0]["asset"]["path"] = json!("../private.png");
    assert!(validate_metadata(&parse(traversal)).is_err());
    let mut future = base;
    future["entries"][0]["sources"][0]["source_modified_at"] = json!(T2);
    assert!(validate_metadata(&parse(future)).is_err());
}

#[test]
fn review_revisions_and_tombstones_prevent_silent_removals() {
    let asset = sanitize(&fixture_png()).unwrap().0;
    let original = reviewed_manifest(&asset);
    let previous = parse(original.clone());
    let empty = json!({"schema_version":1,"entries":[],"tombstones":[]});
    assert!(validate_transition(&previous, &parse(empty.clone())).is_err());
    let mut removal = empty;
    removal["tombstones"] = json!([{"id":format!("sha256:{}", asset.sha256),
        "removed_at":T2,"revision":2,"reason":"consent-withdrawn"}]);
    let removed = parse(removal.clone());
    assert!(validate_transition(&previous, &removed).is_ok());
    assert!(validate_transition(&removed, &previous).is_err());
    assert!(validate_transition(&removed, &removed).is_ok());
    let mut changed = original;
    changed["entries"][0]["title"] = json!("Changed title");
    assert!(validate_transition(&previous, &parse(changed.clone())).is_err());
    changed["entries"][0]["revision"] = json!(2);
    changed["entries"][0]["reviewed_at"] = json!(T2);
    changed["entries"][0]["metadata_modified_at"] = json!(T2);
    assert!(validate_transition(&previous, &parse(changed)).is_ok());
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "wawona-gallery-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn archive_verifies_bytes_inventory_and_no_overwrite() {
    let root = Scratch::new();
    let (asset, png) = sanitize(&fixture_png()).unwrap();
    let manifest = parse(reviewed_manifest(&asset));
    fs::create_dir(root.0.join("assets")).unwrap();
    let file = root.0.join(&asset.path);
    write_new(&file, &png).unwrap();
    assert!(write_new(&file, b"bad").is_err());
    assert!(validate_archive(&root.0, &manifest).is_ok());
    let extra = root.0.join("assets/private.jpg");
    write_new(&extra, b"not approved").unwrap();
    assert!(validate_archive(&root.0, &manifest).is_err());
    fs::remove_file(extra).unwrap();
    fs::write(&file, b"corrupt").unwrap();
    assert!(validate_archive(&root.0, &manifest).is_err());
}

#[cfg(unix)]
#[test]
fn archive_refuses_symlink() {
    let root = Scratch::new();
    let (asset, png) = sanitize(&fixture_png()).unwrap();
    let manifest = parse(reviewed_manifest(&asset));
    fs::create_dir(root.0.join("assets")).unwrap();
    let actual = root.0.join("other.png");
    fs::write(&actual, png).unwrap();
    std::os::unix::fs::symlink(actual, root.0.join(&asset.path)).unwrap();
    assert!(validate_archive(&root.0, &manifest).is_err());
}

#[test]
fn valid_encoded_names_and_idempotent_private_output() {
    let mut data = complete_scan();
    data.replies[0].messages[0].attachments[0].filename = "Demo screenshot.png".into();
    data.replies[0].messages[0].attachments[0].url =
        "https://cdn.discordapp.com/attachments/200/700/Demo%20screenshot.png".into();
    assert_eq!(
        plan(&scan(&cfg(), &data).unwrap(), None)
            .unwrap()
            .admitted_metadata,
        2
    );
    let root = Scratch::new();
    let path = root.0.join("stage.png");
    write_idempotent(&path, b"fixture", 64).unwrap();
    write_idempotent(&path, b"fixture", 64).unwrap();
    assert!(write_idempotent(&path, b"changed", 64).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"fixture");
}

// moxcms 0.8.2 writer aligns matrix tags, but some variable-length
// text tags are not padded. Produce conformant synthetic test profiles.
fn aligned_profile(profile: moxcms::ColorProfile) -> Vec<u8> {
    let data = profile.encode().unwrap();
    let n = u32::from_be_bytes(data[128..132].try_into().unwrap()) as usize;
    let mut out = data[..132 + 12 * n].to_vec();
    for i in 0..n {
        let d = 132 + 12 * i;
        let from = u32::from_be_bytes(data[d + 4..d + 8].try_into().unwrap()) as usize;
        let len = u32::from_be_bytes(data[d + 8..d + 12].try_into().unwrap()) as usize;
        out.resize(out.len().next_multiple_of(4), 0);
        let new = out.len() as u32;
        out[d + 4..d + 8].copy_from_slice(&new.to_be_bytes());
        out.extend_from_slice(&data[from..from + len]);
    }
    out.resize(out.len().next_multiple_of(4), 0);
    let size = out.len() as u32;
    out[..4].copy_from_slice(&size.to_be_bytes());
    out
}

fn png_with_profile(profile: Vec<u8>, pixels: &[u8]) -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = PngEncoder::new(&mut png);
    encoder.set_icc_profile(profile).unwrap();
    encoder
        .write_image(
            pixels,
            (pixels.len() / 4) as u32,
            1,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    png
}

#[test]
fn color_managed_srgb_and_display_p3_pixels_match_independent_reference() {
    // Reference samples use the CSS Color 4 linear Display P3 -> XYZ D65 ->
    // linear sRGB matrices, with sRGB transfer functions and gamut clipping.
    // https://www.w3.org/TR/css-color-4/#color-conversion-code
    let pixels = [
        128, 64, 32, 255, 30, 130, 180, 200, 200, 130, 100, 111, 118, 118, 118, 0, 255, 64, 0, 88,
    ];
    let expected = [
        138, 59, 21, 255, 0, 132, 185, 200, 212, 126, 94, 111, 118, 118, 118, 0, 255, 28, 0, 88,
    ];
    for (profile, want) in [
        (moxcms::ColorProfile::new_srgb(), pixels),
        (moxcms::ColorProfile::new_display_p3(), expected),
    ] {
        let raw = png_with_profile(aligned_profile(profile), &pixels);
        let (asset, canonical) = sanitize(&raw).unwrap();
        let actual = image::load_from_memory(&canonical)
            .unwrap()
            .into_rgba8()
            .into_raw();
        for (i, (actual, expected)) in actual.iter().zip(want).enumerate() {
            assert!(
                actual.abs_diff(expected) <= if i % 4 == 3 { 0 } else { 2 },
                "channel {i}: {actual} vs {expected}"
            );
        }
        assert_eq!(asset.sha256, digest(&canonical));
        assert!(!canonical.windows(4).any(|v| v == b"iCCP"));
        assert_eq!(sanitize(&canonical).unwrap().1, canonical);
    }
}

#[test]
fn color_managed_jpeg_matches_reference_and_omits_profile() {
    use image::codecs::jpeg::JpegEncoder;
    let mut raw = Vec::new();
    let patch = [128, 64, 32].repeat(64);
    let mut encoder = JpegEncoder::new_with_quality(&mut raw, 100);
    encoder
        .set_icc_profile(aligned_profile(moxcms::ColorProfile::new_display_p3()))
        .unwrap();
    encoder
        .write_image(&patch, 8, 8, image::ExtendedColorType::Rgb8)
        .unwrap();
    let (_, canonical) = sanitize(&raw).unwrap();
    let actual = image::load_from_memory(&canonical).unwrap().into_rgba8();
    for p in actual.pixels() {
        for (a, b) in p.0.iter().zip([138, 59, 21, 255]) {
            assert!(a.abs_diff(b) <= 3, "JPEG conversion: {a} vs {b}");
        }
    }
    assert!(!canonical.windows(4).any(|v| v == b"iCCP"));
    // Break the embedded sequence index; decoder must not treat missing ICC as unprofiled.
    let pos = raw.windows(12).position(|v| v == b"ICC_PROFILE\0").unwrap();
    raw[pos + 12] = 0;
    assert_eq!(sanitize(&raw).unwrap_err(), "invalid color profile");
}

#[test]
fn rejects_malformed_oversized_unsupported_and_conflicting_icc_profiles() {
    let p = aligned_profile(moxcms::ColorProfile::new_display_p3());
    let pixels = [128, 64, 32, 255];
    let fail = |v| sanitize(&png_with_profile(v, &pixels)).unwrap_err();
    let mut bad = p.clone();
    bad[36..40].copy_from_slice(b"oops");
    assert_eq!(fail(bad), "invalid color profile");
    let mut bad = p.clone();
    bad[0..4].copy_from_slice(&132u32.to_be_bytes());
    assert_eq!(fail(bad), "invalid color profile");
    let mut bad = p.clone();
    bad[136..140].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(fail(bad), "invalid color profile");
    let mut bad = p.clone();
    bad[16..20].copy_from_slice(b"CMYK");
    assert_eq!(fail(bad), "unsupported color profile");
    let mut bad = p.clone();
    bad[132..136].copy_from_slice(b"A2B0");
    assert_eq!(fail(bad), "unsupported color profile");
    assert_eq!(fail(vec![0; 1024 * 1024 + 1]), "invalid color profile");
    let mut malformed_png = fixture_png();
    malformed_png.splice(33..33, chunk(b"iCCP", b"bad\0\0not-zlib"));
    assert!(sanitize(&malformed_png).is_err());
}
