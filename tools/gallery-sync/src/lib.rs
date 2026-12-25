//! Gallery admission, sanitization and bounded opt-in read-only ingestion.
mod color;
pub mod live;
pub mod reactions;
use chrono::DateTime;
use image::{
    codecs::png::PngEncoder, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};
use url::Url;

pub type Result<T> = std::result::Result<T, &'static str>;
pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 32 * 1024 * 1024;
pub const MAX_DIM: u32 = 8192;
pub const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

fn require(ok: bool, error: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(error)
    }
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn opaque(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| hex(h, 64))
}

fn safe_text(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.trim() == s
        && !s.chars().any(char::is_control)
        // Do not promote raw URLs or HTML. Render the text escaped at the site.
        && !s.contains(['<', '>', '\\']) && !s.contains("://")
}

fn date(s: &str) -> Result<DateTime<chrono::FixedOffset>> {
    require(s.ends_with('Z'), "timestamp must be UTC RFC3339")?;
    DateTime::parse_from_rfc3339(s).map_err(|_| "invalid timestamp")
}

fn dimensions(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= MAX_DIM
        && height <= MAX_DIM
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub path: String,
    pub sha256: String,
    pub bytes: usize,
    pub width: u32,
    pub height: u32,
    pub mime: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub entries: Vec<Entry>,
    pub tombstones: Vec<Tombstone>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    pub asset: Asset,
    pub title: String,
    pub description: String,
    pub alt: String,
    pub platforms: Vec<String>,
    pub devices: Vec<String>,
    pub features: Vec<String>,
    pub status: String,
    pub revision: u64,
    pub metadata_modified_at: String,
    pub reviewed_at: String,
    pub privacy: String,
    pub sources: Vec<Source>,
    pub evidence: Vec<Evidence>,
}

fn required_option<'de, D, T>(deserializer: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub source_key: String,
    pub posted_at: String,
    pub imported_at: String,
    #[serde(deserialize_with = "required_option")]
    pub created_at: Option<String>,
    #[serde(deserialize_with = "required_option")]
    pub source_modified_at: Option<String>,
    pub permission: String,
    pub consent_ref: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub repo: String,
    pub commit: String,
    pub path: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tombstone {
    pub id: String,
    pub removed_at: String,
    pub revision: u64,
    pub reason: String,
}

fn safe_evidence_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
}

fn clean_labels(labels: &[String]) -> bool {
    let unique: BTreeSet<_> = labels.iter().collect();
    labels.len() <= 32 && unique.len() == labels.len() && labels.iter().all(|s| safe_text(s, 80))
}

pub fn validate_metadata(manifest: &Manifest) -> Result<()> {
    require(manifest.schema_version == 1, "unsupported gallery schema")?;
    let mut ids = BTreeSet::new();
    let mut sources = BTreeSet::new();
    for e in &manifest.entries {
        let a = &e.asset;
        require(
            hex(&a.sha256, 64) && e.id == format!("sha256:{}", a.sha256),
            "invalid asset identity",
        )?;
        require(ids.insert(&e.id), "duplicate asset identity")?;
        require(
            a.path == format!("assets/{}.png", a.sha256)
                && a.mime == "image/png"
                && dimensions(a.width, a.height)
                && a.bytes > 0
                && a.bytes <= MAX_IMAGE_BYTES,
            "invalid canonical asset",
        )?;
        require(
            safe_text(&e.title, 160) && safe_text(&e.description, 1000) && safe_text(&e.alt, 300),
            "invalid editorial text",
        )?;
        require(
            clean_labels(&e.platforms) && clean_labels(&e.devices) && clean_labels(&e.features),
            "invalid labels",
        )?;
        require(
            matches!(e.status.as_str(), "historical" | "current" | "unknown"),
            "invalid evidence status",
        )?;
        require(
            e.privacy == "approved" && e.revision > 0 && !e.sources.is_empty(),
            "missing explicit review",
        )?;
        let reviewed = date(&e.reviewed_at)?;
        require(
            date(&e.metadata_modified_at)? <= reviewed,
            "metadata changed after review",
        )?;
        for s in &e.sources {
            require(
                opaque(&s.source_key) && sources.insert(&s.source_key),
                "invalid or duplicate source key",
            )?;
            require(
                matches!(s.permission.as_str(), "owner" | "contributor-granted")
                    && opaque(&s.consent_ref),
                "missing publication permission",
            )?;
            let posted = date(&s.posted_at)?;
            require(
                date(&s.imported_at)? >= posted && date(&s.imported_at)? <= reviewed,
                "invalid import chronology",
            )?;
            if let Some(t) = &s.created_at {
                require(date(t)? <= posted, "invalid creation chronology")?;
            }
            if let Some(t) = &s.source_modified_at {
                let modified = date(t)?;
                require(
                    modified >= posted && modified <= reviewed,
                    "source changed after review",
                )?;
            }
        }
        for ev in &e.evidence {
            require(
                matches!(ev.repo.as_str(), "Wawona/Wawona" | "Wawona/exact")
                    && hex(&ev.commit, 40)
                    && safe_evidence_path(&ev.path),
                "invalid immutable evidence reference",
            )?;
        }
        require(
            e.status != "current" || !e.evidence.is_empty(),
            "current claim lacks evidence",
        )?;
    }
    for t in &manifest.tombstones {
        require(
            opaque(&t.id) && ids.insert(&t.id) && t.revision > 0,
            "duplicate tombstone or active removed identity",
        )?;
        date(&t.removed_at)?;
        require(
            matches!(
                t.reason.as_str(),
                "consent-withdrawn" | "source-removed" | "privacy" | "superseded"
            ),
            "invalid removal reason",
        )?;
    }
    Ok(())
}

/// Review history is explicit: no automatic dropping of records or tombstones.
pub fn validate_transition(previous: &Manifest, next: &Manifest) -> Result<()> {
    validate_metadata(previous)?;
    validate_metadata(next)?;
    let active: BTreeMap<_, _> = next.entries.iter().map(|e| (&e.id, e)).collect();
    let removed: BTreeMap<_, _> = next.tombstones.iter().map(|t| (&t.id, t)).collect();
    for old in &previous.entries {
        if let Some(new) = active.get(&old.id) {
            let old_json = serde_json::to_vec(old).map_err(|_| "serialize review")?;
            let new_json = serde_json::to_vec(new).map_err(|_| "serialize review")?;
            require(
                new.revision >= old.revision
                    && (old_json == new_json || new.revision > old.revision),
                "changed entry must increment revision",
            )?;
            require(
                date(&new.reviewed_at)? >= date(&old.reviewed_at)?,
                "review timestamp went backward",
            )?;
        } else {
            let removal = removed
                .get(&old.id)
                .ok_or("entry disappeared without explicit tombstone")?;
            require(
                removal.revision > old.revision
                    && date(&removal.removed_at)? >= date(&old.reviewed_at)?,
                "invalid removal revision",
            )?;
        }
    }
    for old in &previous.tombstones {
        let new = removed
            .get(&old.id)
            .ok_or("removed identity must remain tombstoned")?;
        require(
            serde_json::to_vec(old).map_err(|_| "serialize removal")?
                == serde_json::to_vec(new).map_err(|_| "serialize removal")?,
            "existing tombstone changed",
        )?;
    }
    Ok(())
}

fn plain_file(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path).map_err(|_| "file missing")?;
    require(
        metadata.file_type().is_file() && !metadata.file_type().is_symlink(),
        "not a regular file",
    )
}

pub fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    plain_file(path)?;
    let f = fs::File::open(path).map_err(|_| "cannot open file")?;
    let mut result = Vec::new();
    f.take((limit + 1) as u64)
        .read_to_end(&mut result)
        .map_err(|_| "cannot read file")?;
    require(result.len() <= limit, "file exceeds byte limit")?;
    Ok(result)
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_slice(&read_bounded(path, MAX_JSON_BYTES)?).map_err(|_| "invalid JSON input")
}

// APNG contains multiple frames. Do not silently turn animation into evidence.
fn static_png(data: &[u8]) -> Result<bool> {
    let mut offset = 8usize;
    let mut icc = false;
    while offset < data.len() {
        let header = data.get(offset..offset + 8).ok_or("truncated PNG chunk")?;
        let len =
            u32::from_be_bytes(header[..4].try_into().map_err(|_| "invalid PNG header")?) as usize;
        let end = offset
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or("PNG chunk overflow")?;
        require(end <= data.len(), "truncated PNG payload")?;
        require(
            &header[4..] != b"acTL" && &header[4..] != b"fcTL" && &header[4..] != b"fdAT",
            "animated PNG requires separate review",
        )?;
        if &header[4..] == b"iCCP" {
            require(!icc, "invalid color profile")?;
            icc = true;
        }
        if &header[4..] == b"IEND" {
            require(
                len == 0 && end == data.len(),
                "unexpected bytes after PNG end",
            )?;
            return Ok(icc);
        }
        offset = end;
    }
    Err("PNG end missing")
}

/// Decode a bounded PNG/JPEG, apply orientation and encode only RGBA8 pixels
/// into fresh PNG. Bounded RGB matrix/TRC ICC profiles are converted to sRGB;
/// other profiles and high bit depths remain quarantined.
pub fn sanitize(raw: &[u8]) -> Result<(Asset, Vec<u8>)> {
    let (asset, bytes, _) = sanitize_with_color(raw)?;
    Ok((asset, bytes))
}

fn sanitize_with_color(raw: &[u8]) -> Result<(Asset, Vec<u8>, bool)> {
    require(
        !raw.is_empty() && raw.len() <= MAX_IMAGE_BYTES,
        "image byte limit",
    )?;
    let format = image::guess_format(raw).map_err(|_| "unrecognized image format")?;
    require(
        matches!(format, ImageFormat::Png | ImageFormat::Jpeg),
        "unsupported image format",
    )?;
    let icc_expected = if format == ImageFormat::Png {
        static_png(raw)?
    } else {
        color::jpeg_icc_expected(raw)?
    };
    let mut reader = ImageReader::with_format(Cursor::new(raw), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIM);
    limits.max_image_height = Some(MAX_DIM);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| "invalid image header")?;
    let (w, h) = decoder.dimensions();
    require(dimensions(w, h), "image pixel limit")?;
    require(
        matches!(
            decoder.color_type(),
            image::ColorType::L8
                | image::ColorType::La8
                | image::ColorType::Rgb8
                | image::ColorType::Rgba8
        ),
        "unsupported image depth",
    )?;
    let icc = decoder.icc_profile().map_err(|_| "invalid color profile")?;
    require(icc.is_some() == icc_expected, "invalid color profile")?;
    require(
        icc.is_none()
            || matches!(
                decoder.color_type(),
                image::ColorType::Rgb8 | image::ColorType::Rgba8
            ),
        "unsupported color profile",
    )?;
    let orientation = decoder.orientation().map_err(|_| "invalid orientation")?;
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(|_| "image decode failed")?;
    img.apply_orientation(orientation);
    let mut rgba = img.into_rgba8();
    if let Some(profile) = icc {
        color::convert_rgb_to_srgb(&mut rgba, &profile)?;
    }
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "PNG encode failed")?;
    require(png.len() <= MAX_IMAGE_BYTES, "sanitized byte limit")?;
    let sha256 = digest(&png);
    Ok((
        Asset {
            path: format!("assets/{sha256}.png"),
            sha256,
            bytes: png.len(),
            width: rgba.width(),
            height: rgba.height(),
            mime: "image/png".into(),
        },
        png,
        icc_expected,
    ))
}

/// Verify every on-disk file and exact canonical encoding; reject extras.
pub fn validate_archive(root: &Path, manifest: &Manifest) -> Result<()> {
    validate_metadata(manifest)?;
    let root_metadata = fs::symlink_metadata(root).map_err(|_| "archive root missing")?;
    require(
        root_metadata.file_type().is_dir() && !root_metadata.file_type().is_symlink(),
        "unsafe archive root",
    )?;
    let dir = root.join("assets");
    let expected: BTreeSet<_> = manifest
        .entries
        .iter()
        .map(|e| PathBuf::from(&e.asset.path))
        .collect();
    let metadata = match fs::symlink_metadata(&dir) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && expected.is_empty() => return Ok(()),
        Err(_) => return Err("asset directory missing"),
    };
    require(
        metadata.file_type().is_dir() && !metadata.file_type().is_symlink(),
        "unsafe asset directory",
    )?;
    let mut actual = BTreeSet::new();
    for file in fs::read_dir(&dir).map_err(|_| "cannot read asset directory")? {
        let file = file.map_err(|_| "asset directory entry unreadable")?;
        plain_file(&file.path())?;
        actual.insert(Path::new("assets").join(file.file_name()));
    }
    require(
        actual == expected,
        "asset inventory does not match manifest",
    )?;
    for e in &manifest.entries {
        let bytes = read_bounded(&root.join(&e.asset.path), MAX_IMAGE_BYTES)?;
        let (asset, canonical) = sanitize(&bytes)?;
        require(
            asset == e.asset && bytes == canonical,
            "asset digest, shape or canonical encoding mismatch",
        )?;
    }
    Ok(())
}

#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub guild_id: String,
    pub channel_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub scope: Scope,
    // Generated locally, never committed. Makes source identifiers opaque.
    pub source_salt: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scan {
    pub scope: Scope,
    // Explicit gate: the API adapter must verify message attachment access.
    pub attachment_access_verified: bool,
    pub replies: Vec<Reply>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub before: Option<String>,
    pub status: u16,
    pub retry_after_ms: Option<u64>,
    pub messages: Vec<Message>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub id: String,
    pub channel_id: String,
    pub posted_at: String,
    pub edited_at: Option<String>,
    pub attachments: Vec<Attachment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub content_type: String,
    pub size: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InventoryItem {
    pub fingerprint: String,
    pub admissible_metadata: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub namespace: String,
    pub entries: BTreeMap<String, InventoryItem>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub scanned: usize,
    pub admitted_metadata: usize,
    pub quarantined_metadata: usize,
    pub added: usize,
    pub changed_metadata: usize,
    pub absent_requires_review: usize,
    pub unchanged: usize,
}

fn snowflake(s: &str) -> Option<u64> {
    let v = s.parse::<u64>().ok()?;
    (v > 0 && v.to_string() == s).then_some(v)
}

fn validate_scope(config: &Config) -> Result<()> {
    require(
        snowflake(&config.scope.guild_id).is_some()
            && snowflake(&config.scope.channel_id).is_some()
            && hex(&config.source_salt, 64),
        "invalid configured scope",
    )
}

fn namespace(config: &Config) -> String {
    format!(
        "sha256:{}",
        digest(
            format!(
                "wawona-gallery-scope-v1\0{}\0{}\0{}",
                config.source_salt, config.scope.guild_id, config.scope.channel_id
            )
            .as_bytes()
        )
    )
}

fn source_key(config: &Config, message: &Message, attachment: &Attachment) -> String {
    format!(
        "sha256:{}",
        digest(format!("{}\0{}\0{}", namespace(config), message.id, attachment.id).as_bytes())
    )
}

// URL admission is not a fetch. A future live adapter must disable redirects,
// revalidate every request, bound streamed bytes and never log signed URLs.
fn decode_filename(encoded: &str) -> Option<String> {
    let bytes = encoded.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut offset = 0;
    while offset < bytes.len() {
        if bytes[offset] == b'%' {
            let hi = (*bytes.get(offset + 1)? as char).to_digit(16)? as u8;
            let lo = (*bytes.get(offset + 2)? as char).to_digit(16)? as u8;
            result.push((hi << 4) | lo);
            offset += 3;
        } else {
            result.push(bytes[offset]);
            offset += 1;
        }
    }
    let decoded = String::from_utf8(result).ok()?;
    if decoded.is_empty()
        || decoded == "."
        || decoded == ".."
        || decoded.contains(['/', '\\'])
        || decoded.chars().any(char::is_control)
    {
        return None;
    }
    Some(decoded)
}

fn safe_discord_url(scope: &Scope, attachment: &Attachment) -> bool {
    let prefix = format!(
        "https://cdn.discordapp.com/attachments/{}/{}/",
        scope.channel_id, attachment.id
    );
    let Some(raw_tail) = attachment.url.strip_prefix(&prefix) else {
        return false;
    };
    let raw_name = raw_tail.split('?').next().unwrap_or_default();
    if decode_filename(raw_name).as_deref() != Some(attachment.filename.as_str()) {
        return false;
    }
    let Ok(url) = Url::parse(&attachment.url) else {
        return false;
    };
    if url.scheme() != "https"
        || url.host_str() != Some("cdn.discordapp.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let Some(segments) = url.path_segments() else {
        return false;
    };
    let v: Vec<_> = segments.collect();
    v.len() == 4
        && v[0] == "attachments"
        && v[1] == scope.channel_id
        && v[2] == attachment.id
        && decode_filename(v[3]).as_deref() == Some(attachment.filename.as_str())
}

/// Return a complete inventory only after correctly paginated scan ends in
/// explicit empty page. Failure never implies deletion. Fixture replay only;
/// retry delays are validated, not slept here.
pub fn scan(config: &Config, scan: &Scan) -> Result<Inventory> {
    validate_scope(config)?;
    require(
        scan.scope == config.scope && scan.attachment_access_verified,
        "scope or attachment access unverified",
    )?;
    let mut before: Option<String> = None;
    let mut retries = 0;
    let mut ended = false;
    let mut entries = BTreeMap::new();
    let mut attachment_ids = BTreeSet::new();
    for reply in &scan.replies {
        require(
            !ended && before == reply.before,
            "unexpected pagination cursor",
        )?;
        match reply.status {
            429 | 500..=599 => {
                require(
                    reply.messages.is_empty() && retries < 3,
                    "retry budget exhausted",
                )?;
                if reply.status == 429 {
                    require(
                        reply.retry_after_ms.is_some_and(|v| v > 0 && v <= 600_000),
                        "invalid rate-limit retry delay",
                    )?;
                }
                retries += 1;
                continue;
            }
            401 | 403 => return Err("Discord permission refused; no reconciliation"),
            200 => {
                require(reply.retry_after_ms.is_none(), "unexpected retry delay")?;
            }
            _ => return Err("Discord inventory response failed"),
        }
        retries = 0;
        require(
            reply.messages.len() <= 100,
            "page exceeds Discord message limit",
        )?;
        if reply.messages.is_empty() {
            ended = true;
            continue;
        }
        let mut last = before.as_deref().and_then(snowflake).unwrap_or(u64::MAX);
        for m in &reply.messages {
            let id = snowflake(&m.id).ok_or("invalid message id")?;
            require(
                m.channel_id == config.scope.channel_id && id < last,
                "out of scope or unordered message",
            )?;
            last = id;
            let posted = date(&m.posted_at)?;
            if let Some(t) = &m.edited_at {
                require(date(t)? >= posted, "invalid source edit timestamp")?;
            }
            let mut attachments = BTreeSet::new();
            for a in &m.attachments {
                require(
                    snowflake(&a.id).is_some()
                        && attachments.insert(&a.id)
                        && attachment_ids.insert(&a.id),
                    "duplicate or invalid attachment id",
                )?;
                let allowed = matches!(a.content_type.as_str(), "image/png" | "image/jpeg")
                    && a.size > 0
                    && a.size <= MAX_IMAGE_BYTES
                    && safe_discord_url(&config.scope, a);
                let fingerprint = digest(
                    serde_json::to_vec(&(
                        &m.posted_at,
                        &m.edited_at,
                        &a.filename,
                        &a.content_type,
                        a.size,
                    ))
                    .map_err(|_| "serialize inventory fingerprint")?
                    .as_slice(),
                );
                let key = source_key(config, m, a);
                require(
                    entries
                        .insert(
                            key,
                            InventoryItem {
                                fingerprint,
                                admissible_metadata: allowed,
                            },
                        )
                        .is_none(),
                    "duplicate source in pages",
                )?;
            }
        }
        before = reply.messages.last().map(|m| m.id.clone());
    }
    require(ended, "incomplete scan; no reconciliation")?;
    Ok(Inventory {
        namespace: namespace(config),
        entries,
    })
}

pub fn plan(next: &Inventory, previous: Option<&Inventory>) -> Result<Plan> {
    require(opaque(&next.namespace), "invalid inventory namespace")?;
    if let Some(old) = previous {
        require(old.namespace == next.namespace, "inventory scope changed")?;
        require(
            old.entries
                .iter()
                .all(|(key, row)| opaque(key) && hex(&row.fingerprint, 64)),
            "invalid previous inventory",
        )?;
    }
    require(
        next.entries
            .iter()
            .all(|(key, row)| opaque(key) && hex(&row.fingerprint, 64)),
        "invalid current inventory",
    )?;
    let scanned = next.entries.len();
    let admitted_metadata = next
        .entries
        .values()
        .filter(|x| x.admissible_metadata)
        .count();
    let mut report = Plan {
        scanned,
        admitted_metadata,
        quarantined_metadata: scanned - admitted_metadata,
        added: 0,
        changed_metadata: 0,
        absent_requires_review: 0,
        unchanged: 0,
    };
    for (key, row) in &next.entries {
        match previous.and_then(|p| p.entries.get(key)) {
            None => report.added += 1,
            Some(old) if old == row => report.unchanged += 1,
            Some(_) => report.changed_metadata += 1,
        }
    }
    if let Some(old) = previous {
        report.absent_requires_review = old
            .entries
            .keys()
            .filter(|k| !next.entries.contains_key(*k))
            .count();
    }
    Ok(report)
}

/// Never use untrusted Discord filenames for output paths; don't overwrite.
pub fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "system clock unavailable")?
        .as_nanos();
    let temporary = parent.join(format!(".gallery-stage-{}-{nonce}", std::process::id()));
    let mut file = options
        .open(&temporary)
        .map_err(|_| "temporary output unavailable")?;
    let result = (|| {
        file.write_all(data).map_err(|_| "cannot write output")?;
        file.sync_all().map_err(|_| "cannot sync output")?;
        // An atomic same-directory link publishes complete bytes without
        // replacing an existing path. Refuse filesystems lacking this primitive.
        fs::hard_link(&temporary, path)
            .map_err(|_| "output exists or atomic publication unavailable")
    })();
    drop(file);
    let cleanup = fs::remove_file(&temporary).map_err(|_| "cannot remove temporary output");
    result.and(cleanup)
}

/// Repeated identical output is an idempotent no-op. An existing different
/// payload or symlink is never overwritten.
pub fn write_idempotent(path: &Path, data: &[u8], limit: usize) -> Result<()> {
    require(data.len() <= limit, "output exceeds byte limit")?;
    match fs::symlink_metadata(path) {
        Ok(_) => require(
            read_bounded(path, limit)? == data,
            "existing output differs",
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if write_new(path, data).is_ok() {
                Ok(())
            } else {
                require(
                    read_bounded(path, limit)? == data,
                    "existing output differs",
                )
            }
        }
        Err(_) => Err("cannot inspect output"),
    }
}
