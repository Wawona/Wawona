//! Portable XKB data resource for the native Android core. No system
//! xkeyboard-config is assumed on a handset. Exact's resource inventory binds
//! the staged AAR bytes and final compiled raw resource to the provider plan.
use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::{write::GzEncoder, Compression};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Component, Path},
};

const URL: &str = "https://archive.ubuntu.com/ubuntu/pool/main/x/xkeyboard-config/xkb-data_2.41-2ubuntu1_all.deb";
const SOURCE_SHA256: &str = "5f0a5188398b606d723f1bed48ee38c11eaeb98357ab29a3bf33c451056815d1";
const VERSION: &str = "2.41-2ubuntu1";
const MAX_DEB: usize = 1_000_000;
const MAX_TAR: usize = 8 * 1024 * 1024;
const MAX_FILES: usize = 512;

fn sha(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

fn verified_data_member(deb: &[u8]) -> Result<&[u8]> {
    if deb.len() > MAX_DEB || sha(deb) != SOURCE_SHA256 || !deb.starts_with(b"!<arch>\n") {
        bail!("Android XKB package is not the pinned Ubuntu archive");
    }
    let mut offset = 8;
    let mut data = None;
    let mut names = std::collections::BTreeSet::new();
    while offset < deb.len() {
        let header = deb.get(offset..offset+60).context("truncated ar header")?;
        if &header[58..60] != b"`\n" { bail!("malformed ar header"); }
        let name = std::str::from_utf8(&header[..16])?.trim().trim_end_matches('/');
        let len: usize = std::str::from_utf8(&header[48..58])?.trim().parse()?;
        offset += 60;
        let end = offset.checked_add(len).context("ar member overflow")?;
        let member = deb.get(offset..end).context("truncated ar member")?;
        if !names.insert(name) { bail!("duplicate ar member"); }
        match name {
            "debian-binary" if member == b"2.0\n" => {}
            "control.tar.zst" => {}
            "data.tar.zst" => data = Some(member),
            _ => bail!("unexpected ar member {name}"),
        }
        offset = end + len % 2;
    }
    if offset != deb.len() || names.len() != 3 { bail!("incomplete ar directory"); }
    data.context("missing pinned XKB data.tar.zst")
}

fn safe_relative(path: &Path) -> bool {
    path.components().all(|part| match part {
        Component::Normal(name) => name.to_str().is_some_and(|s| !s.is_empty() && !s.starts_with('.')
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))),
        _ => false,
    }) && !path.as_os_str().is_empty()
}

fn extract_database(deb: &[u8]) -> Result<BTreeMap<String, String>> {
    let member = verified_data_member(deb)?;
    let decoder = zstd::stream::read::Decoder::new(Cursor::new(member))?;
    let mut bytes = Vec::new();
    decoder.take((MAX_TAR + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_TAR { bail!("XKB tar exceeds bound"); }
    let mut archive = tar::Archive::new(Cursor::new(bytes));
    let mut files = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    let mut total = 0;
    for entry in archive.entries()? {
        let entry = entry?;
        let full = entry.path()?.into_owned();
        let full = full.strip_prefix(".").unwrap_or(&full);
        let relative = if full == Path::new("usr/share/doc/xkb-data/copyright") {
            Path::new("LICENSE.txt")
        } else if let Ok(relative) = full.strip_prefix("usr/share/X11/xkb") {
            if entry.header().entry_type().is_dir() { continue; }
            relative
        } else { continue; };
        if !safe_relative(relative) {
            bail!("unsafe XKB archive path {}", relative.display());
        }
        let name = relative.to_str().context("non-UTF8 XKB path")?.replace('\\', "/");
        if entry.header().entry_type().is_symlink() {
            let target = entry.link_name()?.context("missing XKB alias target")?.into_owned();
            if !safe_relative(&target) || target.components().count() != 1 {
                bail!("unsafe XKB alias");
            }
            let actual = relative.parent().unwrap_or_else(|| Path::new("")).join(target);
            if aliases.insert(name, actual.to_str().context("non-UTF8 alias")?.replace('\\', "/")).is_some() {
                bail!("duplicate XKB alias");
            }
        } else if entry.header().entry_type().is_file() {
            let mut body = Vec::new();
            entry.take((MAX_TAR + 1) as u64).read_to_end(&mut body)?;
            total += body.len();
            if total > MAX_TAR { bail!("XKB payload exceeds bound"); }
            if files.insert(name, String::from_utf8(body)?).is_some() {
                bail!("duplicate XKB file");
            }
        } else { bail!("unsupported XKB entry type"); }
        if files.len() + aliases.len() > MAX_FILES { bail!("too many XKB files"); }
    }
    for (name, target) in aliases {
        let value = files.get(&target).context("missing XKB alias target")?.clone();
        total += value.len();
        if total > MAX_TAR || files.insert(name, value).is_some() {
            bail!("XKB alias exceeds bound or duplicates a file");
        }
    }
    if !files.get("rules/evdev").is_some_and(|s| s.lines().any(|l| l.starts_with('!')))
        || !files.contains_key("LICENSE.txt")
        || !["symbols/", "keycodes/", "types/"].iter().all(|prefix| files.keys().any(|p| p.starts_with(*prefix))) {
        bail!("incomplete real XKB data tree");
    }
    Ok(files)
}

pub(crate) fn build_aar(deb: &[u8]) -> Result<Vec<u8>> {
    let files = extract_database(deb)?;
    let payload = serde_json::to_vec(&files)?;
    if payload.len() > MAX_TAR { bail!("XKB JSON exceeds bound"); }
    let mut gzip = GzEncoder::new(Vec::new(), Compression::best());
    gzip.write_all(&payload)?;
    let archive = serde_json::to_vec(&serde_json::json!({
        "version": VERSION,
        "source_sha256": SOURCE_SHA256,
        "payload_sha256": sha(&payload),
        "entries": files.len(),
        "payload_gzip_base64": STANDARD.encode(gzip.finish()?),
    }))?;
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    writer.start_file("AndroidManifest.xml", options)?;
    writer.write_all(b"<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\" package=\"exact.local.wawona_present.xkbdata\"><application /></manifest>")?;
    writer.start_file("res/raw/wawona_xkb_archive.json", options)?;
    writer.write_all(&archive)?;
    Ok(writer.finish()?.into_inner())
}

/// Called by the existing Android packaging stage under its source lock.
pub(crate) fn stage(root: &Path, module_android: &Path) -> Result<()> {
    let cache = root.join(".deps/downloads");
    fs::create_dir_all(&cache)?;
    let package = cache.join("xkb-data_2.41-2ubuntu1_all.deb");
    if !package.is_file() {
        let mut body = ureq::get(URL).call()?.into_body();
        let mut bytes = Vec::new();
        body.as_reader().take((MAX_DEB + 1) as u64).read_to_end(&mut bytes)?;
        verified_data_member(&bytes)?;
        let temp = package.with_extension("part");
        fs::write(&temp, &bytes)?;
        fs::rename(temp, &package)?;
    }
    let deb = fs::read(&package)?;
    let aar = build_aar(&deb)?;
    fs::write(module_android.join("wawona-xkb-data.aar"), &aar)?;
    println!("Android XKB data: {VERSION}; source_sha256={SOURCE_SHA256}; aar_sha256={}",sha(&aar));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn android_xkb_rejects_traversal_and_unpinned_archive() {
        assert!(!safe_relative(Path::new("../etc/passwd")));
        assert!(!safe_relative(Path::new("/absolute")));
        assert!(!safe_relative(Path::new("rules/.private")));
        assert!(safe_relative(Path::new("rules/evdev")));
        assert!(build_aar(b"!<arch>\n").is_err());
    }
    #[test]
    #[ignore = "requires the checksum-pinned real Ubuntu data package"]
    fn android_xkb_real_pinned_archive_roundtrip() {
        let path = std::env::var_os("WAWONA_XKB_TEST_DEB").expect("set actual pinned package path");
        let bytes = fs::read(path).unwrap();
        let data = extract_database(&bytes).unwrap();
        assert!(data.len() > 250);
        assert_eq!(data["rules/base"], data["rules/xorg"]);
        assert!(data["LICENSE.txt"].len() > 1000);
        let first = build_aar(&bytes).unwrap();
        assert_eq!(first, build_aar(&bytes).unwrap());
        eprintln!("XKB actual files={} raw AAR bytes={} sha256={}", data.len(), first.len(),sha(&first));
    }
}
