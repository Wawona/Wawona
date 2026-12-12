//! Native dependency migration helpers (INFRA-002). Does not mutate `.deps/macosx`.
//! Candidate prefixes live beside the historical slice (e.g. `macosx-candidate-xkb`).

use crate::macho;
use crate::util::*;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const PORTS_XKB_PREFIX: &str = "/tmp/ports-xkb-1.13.2";
const NIX_XKB_MARKER: &str = "libxkbcommon-1.13.2";

/// Mach-O files that can affect the compositor host at link or run time.
fn inventory_roots(deps: &Path) -> Vec<PathBuf> {
    vec![
        deps.join("bundle/Frameworks"),
        deps.join("bundle/MacOS"),
        deps.join("store"),
    ]
}

fn dylib_install_name(path: &Path) -> Result<Option<String>> {
    let out = output(cmd("otool").arg("-D").arg(path))?;
    let id = out.lines().nth(1).map(str::trim).filter(|s| !s.is_empty());
    Ok(id.map(str::to_string))
}

fn file_sha256(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut buf = [0u8; 64 * 1024];
    let mut hasher = Sha256::new();
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn macho_candidate(path: &Path) -> bool {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if name.ends_with(".dylib") || name.ends_with(".so") {
        return true;
    }
    let s = path.to_string_lossy();
    s.contains("/MacOS/") && !name.contains('.')
}

fn walk_macho(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_macho(&path, out)?;
        } else if path.is_file()
            && !path.is_symlink()
            && macho_candidate(&path)
            && macho::is_macho(&path)
        {
            out.push(path);
        }
    }
    Ok(())
}

/// List runtime-relevant Mach-O under `.deps/macosx` with load commands and provenance hints.
pub fn inventory_macosx() -> Result<()> {
    let root = root();
    let deps = root.join(".deps/macosx");
    if !deps.is_dir() {
        bail!("missing {}; run `cargo xtask deps get macosx`", deps.display());
    }
    let mut files = Vec::new();
    for r in inventory_roots(&deps) {
        walk_macho(&r, &mut files)?;
    }
    files.sort();
    let mut rows = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
        let install = dylib_install_name(&path)?.unwrap_or_default();
        let loads = macho::store_deps(&path).unwrap_or_default();
        let arch = macho::is_macho(&path);
        let nix_id = install.starts_with("/nix/store/");
        let nix_loads = !loads.is_empty();
        let tmp_prefix = install.contains("/tmp/wawona-prefix")
            || output(cmd("otool").arg("-L").arg(&path))
                .map(|s| s.contains("/tmp/wawona-prefix"))
                .unwrap_or(false);
        if !nix_id && !nix_loads && !tmp_prefix && !install.starts_with('/') {
            continue;
        }
        let hash = file_sha256(&path).ok();
        let ports_replacement = if rel.contains("xkbcommon") || install.contains("xkbcommon") {
            "Ports /tmp/ports-xkb-1.13.2"
        } else if rel.contains("libffi") || install.contains("libffi") {
            "Ports staging libffi"
        } else if rel.contains("epoll-shim") || install.contains("epoll-shim") {
            "Ports staging epoll-shim"
        } else if rel.contains("wayland") || install.contains("wayland") {
            "Ports staging wayland"
        } else {
            "pending"
        };
        rows.push(json!({
            "artifact": rel,
            "sha256": hash,
            "install_name": install,
            "nix_store_loads": loads,
            "historical_tmp_prefix": tmp_prefix,
            "mach_o": arch,
            "ports_replacement": ports_replacement,
            "migration": if nix_id || nix_loads { "candidate_prefix_relocate" } else { "audit_only" },
        }));
    }
    let out_path = root.join(".agent-device/deps-migration-inventory-macosx.json");
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let doc = json!({
        "generated": "macosx",
        "protected_compositor_note": "Do not mutate .deps/macosx store paths mapped by PID 29371; use candidate slices.",
        "count": rows.len(),
        "artifacts": rows,
    });
    let out_display = out_path.display().to_string();
    write(&out_path, serde_json::to_string_pretty(&doc)?)?;
    println!(
        "deps inventory: wrote {out_display} ({} nix-tagged mach-o)",
        rows.len()
    );
    Ok(())
}

fn replace_dir_entry(arr: &mut [Value], marker: &str, new_path: &str) {
    for item in arr.iter_mut() {
        if let Value::String(s) = item {
            if s.contains(marker) {
                *s = new_path.to_string();
            }
        }
    }
}

/// Relocate Ports libxkbcommon into `.deps/macosx-candidate-xkb` and emit overlay `slice.json`.
pub fn candidate_xkb() -> Result<()> {
    let root = root();
    let ports_lib = Path::new(PORTS_XKB_PREFIX).join("lib");
    let src_dylib = ports_lib.join("libxkbcommon.0.dylib");
    if !src_dylib.is_file() {
        bail!(
            "Ports xkb prefix missing at {PORTS_XKB_PREFIX} (build Ports libxkbcommon-1.13.2)"
        );
    }
    let got = file_sha256(&src_dylib)?;
    let base_slice = root.join(".deps/macosx/slice.json");
    let base_raw = read(&base_slice).with_context(|| format!("read {}", base_slice.display()))?;
    let mut slice: Value = serde_json::from_str(&base_raw)?;

    let candidate = root.join(".deps/macosx-candidate-xkb");
    let lib_dir = candidate.join("lib");
    let share_xkb = candidate.join("share/X11/xkb");
    std::fs::create_dir_all(&lib_dir)?;
    if share_xkb.exists() {
        std::fs::remove_dir_all(&share_xkb.parent().unwrap())?;
    }
    std::fs::create_dir_all(share_xkb.parent().unwrap())?;
    run(cmd("cp").arg("-R").arg(format!("{PORTS_XKB_PREFIX}/share/X11/xkb")).arg(share_xkb.parent().unwrap()))?;

    let dst_dylib = lib_dir.join("libxkbcommon.0.dylib");
    std::fs::copy(&src_dylib, &dst_dylib)?;
    crate::xcode::make_writable(&dst_dylib)?;
    run(cmd("install_name_tool")
        .arg("-id")
        .arg("@rpath/libxkbcommon.0.dylib")
        .arg(&dst_dylib))?;
    let link_name = lib_dir.join("libxkbcommon.dylib");
    if link_name.exists() {
        std::fs::remove_file(&link_name)?;
    }
    let unversioned = ports_lib.join("libxkbcommon.dylib");
    if unversioned.is_file() {
        std::fs::copy(&unversioned, &link_name)?;
        crate::xcode::make_writable(&link_name)?;
        run(cmd("install_name_tool")
            .arg("-id")
            .arg("@rpath/libxkbcommon.dylib")
            .arg(&link_name))?;
    } else {
        std::os::unix::fs::symlink("libxkbcommon.0.dylib", &link_name)?;
    }

    let include_src = Path::new(PORTS_XKB_PREFIX).join("include");
    let include_dst = candidate.join("include");
    if include_dst.exists() {
        std::fs::remove_dir_all(&include_dst)?;
    }
    run(cmd("cp").arg("-R").arg(&include_src).arg(&include_dst))?;

    close_with_exact(&lib_dir)?;

    if let Some(lib_dirs) = slice.get_mut("lib_dirs").and_then(Value::as_array_mut) {
        replace_dir_entry(lib_dirs, NIX_XKB_MARKER, &lib_dir.display().to_string());
    }
    if let Some(inc_dirs) = slice.get_mut("include_dirs").and_then(Value::as_array_mut) {
        replace_dir_entry(
            inc_dirs,
            "16n9smcl4c6ws8qgng0f97hmr40mxdhz-libxkbcommon-1.13.2-dev",
            &include_dst.display().to_string(),
        );
    }
    if let Some(pc) = slice.get_mut("pkgconfig_dirs").and_then(Value::as_array_mut) {
        replace_dir_entry(pc, NIX_XKB_MARKER, &include_dst.join("pkgconfig").display().to_string());
    }

    write(
        candidate.join("slice.json"),
        serde_json::to_string_pretty(&slice)?,
    )?;
    write(
        candidate.join("provenance.json"),
        serde_json::to_string_pretty(&json!({
            "libxkbcommon_dylib_sha256": got,
            "ports_prefix": PORTS_XKB_PREFIX,
            "xkeyboard_config": share_xkb.display().to_string(),
            "install_name_after": "@rpath/libxkbcommon.0.dylib",
            "historical_slice": base_slice.display().to_string(),
        }))?,
    )?;

    verify_candidate_dylib(&dst_dylib)?;
    println!(
        "deps candidate-xkb: {} (use WAWONA_SLICE_JSON={} for links)",
        candidate.display(),
        candidate.join("slice.json").display()
    );
    Ok(())
}

fn close_with_exact(lib_dir: &Path) -> Result<()> {
    let exact_root = std::env::var("EXACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root().join("../exact"));
    let script = exact_root.join("host/apple/close-closure.mjs");
    if !script.is_file() {
        eprintln!(
            "deps candidate-xkb: skip Exact close (missing {}); install_name_tool id only",
            script.display()
        );
        return Ok(());
    }
    let roots = format!("{}:{}", PORTS_XKB_PREFIX, lib_dir.parent().unwrap().display());
    let status = cmd("bun")
        .arg(&script)
        .args(["close", lib_dir.to_str().unwrap()])
        .env("EXACT_DYLIB_ROOTS", roots)
        .status()?;
    if !status.success() {
        bail!("Exact close-closure failed for {}", lib_dir.display());
    }
    Ok(())
}

fn verify_candidate_dylib(dylib: &Path) -> Result<()> {
    let id = dylib_install_name(dylib)?.unwrap_or_default();
    if id.starts_with("/nix/store/") || id.starts_with("/tmp/ports-xkb") {
        bail!("candidate dylib still has historical install name: {id}");
    }
    if macho::store_deps(dylib)?.iter().any(|p| p.starts_with("/nix/store/")) {
        bail!("candidate dylib still loads /nix/store");
    }
    println!("deps candidate-xkb: install_name {id}");
    Ok(())
}

/// Negative control: refuse duplicate basenames with conflicting install identities in one prefix.
pub fn verify_candidate_prefix(prefix: &Path) -> Result<()> {
    let lib = prefix.join("lib");
    let mut by_base: BTreeMap<String, String> = BTreeMap::new();
    for entry in std::fs::read_dir(&lib)? {
        let path = entry?.path();
        if !macho::is_macho(&path) {
            continue;
        }
        let base = path.file_name().unwrap().to_string_lossy().into_owned();
        let id = dylib_install_name(&path)?.unwrap_or_default();
        if let Some(prev) = by_base.insert(base.clone(), id.clone()) {
            if prev != id {
                bail!("duplicate identity for {base}: {prev} vs {id}");
            }
        }
    }
    Ok(())
}