//! Archive a built slice (`cargo xtask deps get <sdk> --build`) as a
//! deterministic `.tar.zst`: sorted entries, zero mtimes and owners. The
//! slice is already relocatable (`@SLICE@` in slice.json, `${pcfiledir}` in
//! `.pc` files); absolute links or paths outside the slice fail closed.

use crate::util::*;
use anyhow::{bail, Context, Result};
use std::path::Path;

pub fn pack(sdk: &str, from: &Path, out: &Path) -> Result<()> {
    let from = std::fs::canonicalize(from).with_context(|| format!("canonicalize {}", from.display()))?;
    if !from.join("slice.json").is_file() {
        bail!("{} is not a slice (no slice.json)", from.display());
    }
    for e in walkdir::WalkDir::new(&from).into_iter().filter_map(|e| e.ok()) {
        if e.file_type().is_symlink() && std::fs::read_link(e.path())?.is_absolute() {
            bail!("{}: absolute link; slices must be self-contained", e.path().display());
        }
        let n = e.file_name().to_string_lossy();
        if e.file_type().is_file() && (n == "slice.json" || n.ends_with(".pc") || n.ends_with(".xcconfig")) {
            let s = read(e.path())?;
            if let Some(line) = s.lines().find(|l| l.contains(from.to_string_lossy().as_ref())) {
                bail!("{}: names the build directory: {line}", e.path().display());
            }
        }
    }
    archive(&from, out)?;
    eprintln!("{sdk}: {}", out.display());
    Ok(())
}

fn archive(stage: &Path, out: &Path) -> Result<()> {
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    let f = std::fs::File::create(out)?;
    let mut z = zstd::Encoder::new(f, 19)?;
    z.long_distance_matching(true)?;
    let mut t = tar::Builder::new(z);
    t.follow_symlinks(false);
    let mut entries: Vec<_> = walkdir::WalkDir::new(stage)
        .min_depth(1)
        .sort_by_file_name()
        .into_iter()
        .collect::<std::result::Result<_, _>>()?;
    entries.sort_by(|a, b| a.path().cmp(b.path()));
    for e in entries {
        let rel = e.path().strip_prefix(stage)?;
        if rel.file_name().is_some_and(|n| n == ".recipe" || n == ".sha256") {
            continue;
        }
        let meta = std::fs::symlink_metadata(e.path())?;
        let mut h = tar::Header::new_gnu();
        h.set_mtime(0);
        h.set_uid(0);
        h.set_gid(0);
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        if meta.file_type().is_symlink() {
            h.set_entry_type(tar::EntryType::Symlink);
            h.set_size(0);
            h.set_mode(0o777);
            t.append_link(&mut h, rel, std::fs::read_link(e.path())?)?;
        } else if meta.is_dir() {
            h.set_entry_type(tar::EntryType::Directory);
            h.set_size(0);
            h.set_mode(0o755);
            t.append_data(&mut h, rel, std::io::empty())?;
        } else {
            h.set_entry_type(tar::EntryType::Regular);
            h.set_size(meta.len());
            h.set_mode(if mode & 0o111 != 0 { 0o755 } else { 0o644 });
            t.append_data(&mut h, rel, std::fs::File::open(e.path())?)?;
        }
    }
    t.into_inner()?.finish()?;
    Ok(())
}
