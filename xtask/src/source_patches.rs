//! Portable, pinned Smithay source-patch bootstrap.
//!
//! This candidate does not edit Cargo.toml or Cargo.lock. Once the shared
//! patch stack is admitted, the existing xtask source bootstrap can call it
//! before root Cargo resolves the canonical local path.
use anyhow::{bail, ensure, Context, Result};
use clap::Args;
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const VERSION: &str = "0.7.0";
const ARCHIVE: &str = "740cea6927892bc182d5bf70c8f79806c8bc9f68f2fb96e55a30be171b63af98";
const PATCH: &str = "5ecbdf27f08f22f0f8de6723ed40edc79672b16cfdbbdc4979cf526ef83eac6e";
const BEFORE: &str = "c17ba2285e98f7b71bf411086e6355e2939120215d63a88ec1317941399a68f7";
const AFTER: &str = "c11deb982f3794775c03170e04650d04a500d3ddba78db2d588f88e61cd7f1b5";
const TOUCH: &str = "src/input/touch/mod.rs";
const UPSTREAM: &str = "https://static.crates.io/crates/smithay/smithay-0.7.0.crate";
const MAX_ARCHIVE: u64 = 8 * 1024 * 1024;
const MAX_TREE: u64 = 16 * 1024 * 1024;
const MAX_FILES: usize = 1024;
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Args, Debug)]
pub struct SourcePatchArgs {
    /// Dependency profile. Only the stock 0.7.0 common-cancel profile is admitted.
    #[arg(value_parser = ["smithay"])]
    pub dependency: String,
    /// Exact immutable registry archive. If omitted, use the verified local cache.
    #[arg(long)]
    pub archive: Option<PathBuf>,
    /// Allow fetching a missing archive from the pinned registry URL.
    #[arg(long)]
    pub fetch: bool,
    /// Candidate materialization directory. Existing contents are verified, not overwritten.
    #[arg(long)]
    pub destination: Option<PathBuf>,
    /// Verify an existing tree without creating files.
    #[arg(long, conflicts_with = "fetch")]
    pub check: bool,
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn bounded(reader: impl Read, max: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(max + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= max, "source byte budget exceeded");
    Ok(bytes)
}
fn verified_archive(path: &Path) -> Result<Vec<u8>> {
    let bytes = bounded(fs::File::open(path).with_context(|| format!("open {}", path.display()))?, MAX_ARCHIVE)?;
    ensure!(sha(&bytes) == ARCHIVE, "Smithay archive sha256 mismatch");
    Ok(bytes)
}

fn read_archive(root: &Path, a: &SourcePatchArgs) -> Result<Vec<u8>> {
    if let Some(path) = &a.archive {
        return verified_archive(path);
    }
    let cache = root.join(".deps/cache/source").join(format!("smithay-{VERSION}-{ARCHIVE}.crate"));
    if cache.exists() {
        return verified_archive(&cache);
    }
    ensure!(a.fetch && !a.check, "verified archive absent; supply --archive or explicitly --fetch");
    let response = ureq::get(UPSTREAM).config().timeout_global(Some(std::time::Duration::from_secs(60))).build().call().context("fetch pinned Smithay registry archive")?;
    let bytes = bounded(response.into_body().into_reader(), MAX_ARCHIVE)?;
    ensure!(sha(&bytes) == ARCHIVE, "downloaded Smithay archive sha256 mismatch");
    let parent = cache.parent().context("cache parent")?;
    fs::create_dir_all(parent)?;
    let stage = staging(parent, "smithay-cache")?;
    let result = (|| -> Result<()> {
        let tmp = stage.join("archive");
        fs::write(&tmp, &bytes)?;
        if cache.exists() {
            verified_archive(&cache)?;
        } else {
            // Both writers, if racing, have verified the same bytes. Windows
            // may refuse replacing the just-created target; verify that file.
            if let Err(e) = fs::rename(&tmp, &cache) {
                if !cache.exists() { return Err(e.into()); }
                verified_archive(&cache)?;
            }
        }
        Ok(())
    })();
    fs::remove_dir_all(&stage)?;
    result?;
    Ok(bytes)
}

type Files = BTreeMap<String, Vec<u8>>;
fn source_files(bytes: &[u8]) -> Result<Files> {
    let mut ar = tar::Archive::new(GzDecoder::new(Cursor::new(bytes)));
    let root_name = format!("smithay-{VERSION}");
    let mut files = Files::new();
    let mut seen = BTreeSet::new();
    let mut total = 0u64;
    for item in ar.entries()? {
        let mut item = item?;
        let path = item.path()?.into_owned();
        let mut parts = path.components();
        ensure!(parts.next() == Some(Component::Normal(root_name.as_ref())), "archive root mismatch");
        let mut relative = Vec::new();
        for part in parts {
            match part {
                Component::Normal(s) => {
                    let name = s.to_str().context("archive path is not UTF-8")?;
                    // Reject separators, drive prefixes, and case-ambiguous paths
                    // before crossing filesystems.
                    ensure!(name.is_ascii() && !name.contains(['\\', ':']) && !name.ends_with(['.', ' ']), "unsafe source path");
                    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
                    ensure!(!matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") &&
                            !(stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit()),
                            "Windows-reserved source path");
                    relative.push(name);
                }
                _ => bail!("unsafe archive path"),
            }
        }
        let name = relative.join("/");
        let ty = item.header().entry_type();
        ensure!(ty.is_file() || ty.is_dir(), "archive symlink/special entry refused");
        if name.is_empty() {
            ensure!(ty.is_dir(), "archive root is not directory");
            continue;
        }
        ensure!(seen.insert(name.to_ascii_lowercase()), "duplicate/case-colliding archive path");
        ensure!(seen.len() <= MAX_FILES, "archive entry limit");
        if ty.is_dir() { continue; }
        let content = bounded(&mut item, MAX_TREE - total)?;
        total += content.len() as u64;
        ensure!(files.insert(name, content).is_none(), "duplicate archive file");
    }
    ensure!(files.contains_key("LICENSE.txt") && files.contains_key("Cargo.toml"), "missing upstream license or manifest");
    Ok(files)
}

fn apply_patch(files: &mut Files, patch: &[u8]) -> Result<()> {
    ensure!(sha(patch) == PATCH, "unrecognized common cancel patch");
    let raw = files.get_mut(TOUCH).context("missing upstream touch source")?;
    ensure!(sha(raw) == BEFORE, "upstream touch source hash mismatch");
    let mut lines = std::str::from_utf8(patch)?.lines();
    ensure!(lines.next() == Some("--- a/src/input/touch/mod.rs") &&
            lines.next() == Some("+++ b/src/input/touch/mod.rs") &&
            lines.next().is_some_and(|s| s.starts_with("@@ ") && s.ends_with(" @@")),
            "unexpected checked patch header");
    let (mut before, mut after) = (String::new(), String::new());
    for line in lines {
        let (prefix, text) = line.split_at_checked(1).context("invalid patch line")?;
        match prefix {
            " " => { before.push_str(text); before.push('\n'); after.push_str(text); after.push('\n'); }
            "-" => { before.push_str(text); before.push('\n'); }
            "+" => { after.push_str(text); after.push('\n'); }
            _ => bail!("unsupported checked patch hunk"),
        }
    }
    let source = std::str::from_utf8(raw)?;
    ensure!(source.matches(&before).count() == 1, "patch context missing or ambiguous");
    let corrected = source.replacen(&before, &after, 1).into_bytes();
    ensure!(sha(&corrected) == AFTER, "patched touch source hash mismatch");
    *raw = corrected;
    Ok(())
}

fn dirs(files: &Files) -> BTreeSet<String> {
    let mut dirs = BTreeSet::new();
    for name in files.keys() {
        for (i, _) in name.match_indices('/') { dirs.insert(name[..i].into()); }
    }
    dirs
}
fn stage_tree(stage: &Path, root: &Path, files: &Files) -> Result<()> {
    for (name, bytes) in files {
        let path = stage.join(name);
        fs::create_dir_all(path.parent().context("source file parent")?)?;
        fs::write(path, bytes)?;
    }
    verify(stage, files)?;
    if root.exists() {
        verify(root, files)?;
    } else if let Err(e) = fs::rename(stage, root) {
        if !root.exists() { return Err(e.into()); }
        // A competing materialization may have finished first.
        verify(root, files)?;
    }
    Ok(())
}

fn verify(root: &Path, files: &Files) -> Result<()> {
    ensure!(fs::symlink_metadata(root)?.file_type().is_dir(), "destination is not an actual directory");
    let expected_dirs = dirs(files);
    let mut observed_files = BTreeSet::new();
    let mut observed_dirs = BTreeSet::new();
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path.strip_prefix(root)?;
            let name = relative.components().map(|p| p.as_os_str().to_str().context("non-UTF8 tree path"))
                .collect::<Result<Vec<_>>>()?.join("/");
            let ty = entry.file_type()?;
            if ty.is_dir() {
                ensure!(expected_dirs.contains(&name), "unexpected cached source directory: {name}");
                observed_dirs.insert(name);
                pending.push(path);
            } else if ty.is_file() {
                let expected = files.get(&name).with_context(|| format!("unexpected cached source file: {name}"))?;
                let actual = bounded(fs::File::open(path)?, expected.len() as u64)?;
                ensure!(&actual == expected, "cached source content mismatch: {name}");
                observed_files.insert(name);
            } else { bail!("cached tree contains symlink/special entry: {name}"); }
        }
    }
    ensure!(observed_files.len() == files.len() && observed_dirs == expected_dirs, "cached source tree incomplete");
    Ok(())
}
fn staging(parent: &Path, label: &str) -> Result<PathBuf> {
    for _ in 0..32 {
        let dir = parent.join(format!(".{label}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("cannot allocate unique source staging directory")
}

fn validate_root_lock(root: &Path) -> Result<String> {
    let lock = fs::read(root.join("Cargo.lock"))?;
    let parsed: toml::Value = toml::from_str(std::str::from_utf8(&lock)?)?;
    let packages = parsed.get("package").and_then(toml::Value::as_array).context("root Cargo.lock package list")?;
    let smithay: Vec<_> = packages.iter().filter(|p| p.get("name").and_then(toml::Value::as_str) == Some("smithay")).collect();
    ensure!(smithay.len() == 1, "unrecognized Smithay lock profile");
    let pkg = smithay[0];
    ensure!(pkg.get("version").and_then(toml::Value::as_str) == Some(VERSION) &&
            pkg.get("source").and_then(toml::Value::as_str) == Some("registry+https://github.com/rust-lang/crates.io-index") &&
            pkg.get("checksum").and_then(toml::Value::as_str) == Some(ARCHIVE),
            "common-cancel candidate requires stock Smithay lock; do not overwrite a platform patch stack");
    Ok(sha(&lock))
}

pub fn materialize(root: &Path, a: &SourcePatchArgs) -> Result<Value> {
    ensure!(a.dependency == "smithay", "unknown source patch profile");
    let root_lock_sha = validate_root_lock(root)?;
    let patch = fs::read(root.join("third_party/smithay-touch-cancel.patch"))?;
    let archive = read_archive(root, a)?;
    let mut files = source_files(&archive)?;
    apply_patch(&mut files, &patch)?;
    let output = a.destination.clone().unwrap_or_else(|| root.join(".deps/src/smithay-0.7.0"));
    let exists = match fs::symlink_metadata(&output) {
        Ok(_) => true, Err(e) if e.kind() == std::io::ErrorKind::NotFound => false, Err(e) => return Err(e.into()),
    };
    if exists {
        verify(&output, &files)?;
    } else {
        ensure!(!a.check, "source tree not materialized");
        let parent = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let stage = staging(parent, "smithay-source")?;
        let result = stage_tree(&stage, &output, &files);
        if stage.exists() { fs::remove_dir_all(&stage)?; }
        result?;
    }
    // Stable full content identity independent of archive ordering, mtimes,
    // absolute paths, OS or directory creation order.
    let mut identity = Sha256::new();
    let mut manifest = BTreeMap::new();
    for (path, content) in &files {
        let hash = sha(content);
        identity.update((path.len() as u64).to_le_bytes());
        identity.update(path.as_bytes());
        identity.update(hash.as_bytes());
        manifest.insert(path, hash);
    }
    let bootstrap_sha = sha(include_bytes!("source_patches.rs"));
    let key = sha(format!("wwn-source-bootstrap-v1\0smithay\0{VERSION}\0{ARCHIVE}\0{PATCH}\0{bootstrap_sha}").as_bytes());
    ensure!(validate_root_lock(root)? == root_lock_sha, "root lock changed during source materialization");
    Ok(json!({"schema":"wwn-source-bootstrap-v1","source":"registry-smithay-0.7.0-common-cancel",
        "archive_sha256":ARCHIVE,"patch_sha256":PATCH,"original_touch_sha256":BEFORE,
        "patched_touch_sha256":AFTER,"bootstrap_source_sha256":bootstrap_sha,"source_key":key,"tree_sha256":format!("{:x}",identity.finalize()),
        "file_count":files.len(),"license":"MIT","cache_hit":exists,"files":manifest,
        "cargo_root_lock_sha256":root_lock_sha,"cargo_root_lock_modified":false}))
}
