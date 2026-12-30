//! Native dependency migration helpers (INFRA-002). Does not mutate `.deps/macosx`.
//! Candidate prefixes live beside the historical slice (e.g. `macosx-candidate-xkb`).

use crate::macho;
use crate::util::*;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
struct CandidateManifest {
    candidate: Vec<CandidateSpec>,
}

#[derive(Debug, Deserialize)]
struct CandidateSpec {
    id: String,
    output: String,
    #[serde(default)]
    ports_prefix: Option<String>,
    #[serde(default)]
    ports_staging: bool,
    dylibs: Vec<String>,
    #[serde(default)]
    unversioned_dylib: Option<String>,
    #[serde(default)]
    share_trees: Vec<String>,
    #[serde(default)]
    copy_include: bool,
    slice_markers: Vec<String>,
    #[serde(default)]
    install_id: Option<String>,
    #[serde(default)]
    rewrite_install_names: Option<bool>,
}

fn manifest_path() -> PathBuf {
    root().join("deps/candidate-manifest.toml")
}

fn load_manifest() -> Result<CandidateManifest> {
    let p = manifest_path();
    let raw = read(&p).with_context(|| format!("read {}", p.display()))?;
    toml::from_str(&raw).context("parse deps/candidate-manifest.toml")
}

fn spec_by_id(id: &str) -> Result<CandidateSpec> {
    let m = load_manifest()?;
    m.candidate
        .into_iter()
        .find(|c| c.id == id)
        .with_context(|| format!("unknown candidate id {id} (see deps/candidate-manifest.toml)"))
}

fn ports_staging_lib() -> PathBuf {
    root().join("../Ports/staging/lib")
}

fn nix_store_pname(path: &str) -> Option<String> {
    let needle = "/nix/store/";
    if let Some((_, rest)) = path.split_once(needle) {
        let after_hash = rest.split_once('-')?.1;
        return Some(after_hash.split('/').next()?.to_string());
    }
    // Inventory records the package name without a store prefix.
    let first = path.split('/').next()?;
    if first.is_empty() || path.starts_with('@') || path.starts_with('.') || !path.contains('/') {
        return None;
    }
    Some(first.to_string())
}

fn without_store_prefix(path: &str) -> String {
    let mut out = path.to_string();
    while let Some(at) = out.find("/nix/store/") {
        let rest = &out[at + "/nix/store/".len()..];
        let Some(dash) = rest.find('-') else { break };
        let hash = &rest[..dash];
        if hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            out.replace_range(at..at + "/nix/store/".len() + dash + 1, "");
        } else {
            break;
        }
    }
    out
}

/// Group inventory artifacts into authoritative Nix store packages (INFRA-002b).
pub fn migration_graph_macosx() -> Result<()> {
    let inv_path = root().join(".agent-device/deps-migration-inventory-macosx.json");
    if !inv_path.is_file() {
        bail!(
            "missing {}; run `cargo xtask deps inventory-macosx` first",
            inv_path.display()
        );
    }
    let doc: Value = serde_json::from_str(&read(&inv_path)?)?;
    let artifacts = doc
        .get("artifacts")
        .and_then(Value::as_array)
        .context("inventory artifacts array")?;
    let mut packages: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut replacement: BTreeMap<String, String> = BTreeMap::new();
    for row in artifacts {
        let artifact = row.get("artifact").and_then(Value::as_str).unwrap_or("");
        let install = row.get("install_name").and_then(Value::as_str).unwrap_or("");
        let ports = row
            .get("ports_replacement")
            .and_then(Value::as_str)
            .unwrap_or("pending");
        let mut keys = BTreeSet::new();
        if let Some(p) = nix_store_pname(install) {
            keys.insert(p);
        }
        if let Some(loads) = row.get("nix_store_loads").and_then(Value::as_array) {
            for load in loads {
                if let Some(s) = load.as_str() {
                    if let Some(p) = nix_store_pname(s) {
                        keys.insert(p);
                    }
                }
            }
        }
        for key in keys {
            packages.entry(key.clone()).or_default().insert(artifact.to_string());
            replacement.entry(key).or_insert_with(|| ports.to_string());
        }
    }
    let nodes: Vec<Value> = packages
        .iter()
        .map(|(pkg, arts)| {
            json!({
                "package": pkg,
                "artifact_count": arts.len(),
                "ports_replacement": replacement.get(pkg).cloned().unwrap_or_else(|| "pending".into()),
                "artifacts": arts.iter().collect::<Vec<_>>(),
            })
        })
        .collect();
    let authoritative = nodes
        .iter()
        .filter(|n| n.get("ports_replacement").and_then(Value::as_str) != Some("pending"))
        .count();
    let out_path = root().join(".agent-device/deps-migration-graph-macosx.json");
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let graph = json!({
        "generated": "macosx",
        "inventory_count": artifacts.len(),
        "authoritative_package_count": packages.len(),
        "packages_with_ports_replacement": authoritative,
        "note": "Group by Nix store pname-version; do not mutate .deps/macosx while PID 29371 maps it.",
        "packages": nodes,
    });
    write(&out_path, serde_json::to_string_pretty(&graph)?)?;
    println!(
        "deps migration-graph: wrote {} ({} packages from {} artifacts)",
        out_path.display(),
        packages.len(),
        artifacts.len()
    );
    Ok(())
}

/// Assemble `.deps/<output>` from declarative manifest entry `id`.
pub fn candidate_assemble(id: &str) -> Result<()> {
    let spec = spec_by_id(id)?;
    let root = root();
    let (staging_lib, staging_include): (PathBuf, Option<PathBuf>) = if spec.ports_staging {
        let lib = ports_staging_lib();
        if !lib.is_dir() {
            bail!("Ports staging missing at {}; build Ports wayland first", lib.display());
        }
        let inc = lib.parent().unwrap().join("include");
        (lib, inc.is_dir().then_some(inc))
    } else {
        let prefix = spec
            .ports_prefix
            .as_deref()
            .context("ports_prefix required when ports_staging is false")?;
        let lib = Path::new(prefix).join("lib");
        if !lib.is_dir() {
            bail!("Ports prefix missing at {prefix}");
        }
        let inc = Path::new(prefix).join("include");
        (lib, inc.is_dir().then_some(inc))
    };
    let prefix_for_roots = if spec.ports_staging {
        ports_staging_lib().parent().unwrap().display().to_string()
    } else {
        spec.ports_prefix.clone().unwrap()
    };

    let base_slice = root.join(".deps/macosx/slice.json");
    let base_raw = read(&base_slice).with_context(|| format!("read {}", base_slice.display()))?;
    let mut slice: Value = serde_json::from_str(&base_raw)?;

    let candidate = root.join(".deps").join(&spec.output);
    let lib_dir = candidate.join("lib");
    std::fs::create_dir_all(&lib_dir)?;

    let rewrite = spec.rewrite_install_names.unwrap_or(spec.ports_staging);
    for name in &spec.dylibs {
        let src = staging_lib.join(name);
        if !src.is_file() {
            bail!("missing dylib {}", src.display());
        }
        let dst = lib_dir.join(name);
        std::fs::copy(&src, &dst)?;
        crate::xcode::make_writable(&dst)?;
        if rewrite {
            if let Some(id_name) = &spec.install_id {
                if name == spec.dylibs.first().map(String::as_str).unwrap_or("") {
                    run(cmd("install_name_tool").arg("-id").arg(id_name).arg(&dst))?;
                }
            } else {
                let id = format!("@rpath/{name}");
                run(cmd("install_name_tool").arg("-id").arg(&id).arg(&dst))?;
            }
            retarget_sibling_loads(&dst, &staging_lib)?;
            retarget_rpath(&dst, &staging_lib)?;
        }
    }
    if let Some(link) = &spec.unversioned_dylib {
        let dst = lib_dir.join(link);
        if dst.exists() {
            std::fs::remove_file(&dst)?;
        }
        let versioned = spec.dylibs.first().context("dylibs empty")?;
        let src_link = staging_lib.join(link);
        if src_link.is_file() {
            std::fs::copy(&src_link, &dst)?;
            crate::xcode::make_writable(&dst)?;
            if rewrite {
                run(cmd("install_name_tool")
                    .arg("-id")
                    .arg(format!("@rpath/{link}"))
                    .arg(&dst))?;
            }
        } else {
            std::os::unix::fs::symlink(versioned, &dst)?;
        }
    }

    for tree in &spec.share_trees {
        let src = if spec.ports_staging {
            ports_staging_lib().parent().unwrap().join(tree)
        } else {
            Path::new(spec.ports_prefix.as_ref().unwrap()).join(tree)
        };
        if !src.exists() {
            bail!("missing share tree {}", src.display());
        }
        let dst_parent = candidate.join(tree).parent().unwrap().to_path_buf();
        if dst_parent.exists() {
            let _ = std::fs::remove_dir_all(&dst_parent);
        }
        std::fs::create_dir_all(&dst_parent)?;
        run(cmd("cp").arg("-R").arg(&src).arg(&dst_parent))?;
    }

    if spec.copy_include {
        let inc = staging_include
            .context("copy_include set but the Ports include tree is missing")?
            .canonicalize()
            .context("canonicalize Ports include tree")?;
        if !inc.is_dir() {
            bail!("Ports include tree is not a directory: {}", inc.display());
        }
        let include_dst = candidate.join("include");
        if include_dst.exists() {
            match std::fs::remove_dir_all(&include_dst) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(err).context(format!("remove {}", include_dst.display()));
                }
            }
        }
        copy_tree(&inc, &include_dst)?;
    }

    close_with_exact(&lib_dir, &format!("{prefix_for_roots}:{}", lib_dir.parent().unwrap().display()))?;

    for marker in &spec.slice_markers {
        if let Some(lib_dirs) = slice.get_mut("lib_dirs").and_then(Value::as_array_mut) {
            replace_dir_entry(lib_dirs, marker, &lib_dir.display().to_string());
        }
        if let Some(inc_dirs) = slice.get_mut("include_dirs").and_then(Value::as_array_mut) {
            let inc = candidate.join("include");
            if inc.is_dir() {
                replace_dir_entry(inc_dirs, marker, &inc.display().to_string());
            }
        }
        if let Some(pc) = slice.get_mut("pkgconfig_dirs").and_then(Value::as_array_mut) {
            let pc_dir = candidate.join("include/pkgconfig");
            if pc_dir.is_dir() {
                replace_dir_entry(pc, marker, &pc_dir.display().to_string());
            }
        }
    }

    write(candidate.join("slice.json"), serde_json::to_string_pretty(&slice)?)?;
    write(
        candidate.join("provenance.json"),
        serde_json::to_string_pretty(&json!({
            "candidate_id": spec.id,
            "manifest": manifest_path().display().to_string(),
            "dylibs": spec.dylibs,
            "historical_slice": base_slice.display().to_string(),
        }))?,
    )?;

    let source_lib = source_lib_dir(&spec)?;
    for name in &spec.dylibs {
        verify_candidate_dylib(&lib_dir.join(name), Some(source_lib.as_path()))?;
    }
    verify_candidate_prefix(&candidate)?;

    println!(
        "deps candidate {id}: {} (WAWONA_SLICE_JSON={})",
        candidate.display(),
        candidate.join("slice.json").display()
    );
    Ok(())
}

/// Copy candidate prefix to an isolated dir and refuse /nix/store loads (negative control).
pub fn candidate_reloc_verify(id: &str) -> Result<()> {
    let spec = spec_by_id(id)?;
    let src = root().join(".deps").join(&spec.output);
    if !src.is_dir() {
        bail!("run `cargo xtask deps candidate {id}` first");
    }
    let dst = std::env::temp_dir().join(format!("wawona-candidate-reloc-{}", spec.id));
    if dst.exists() {
        std::fs::remove_dir_all(&dst)?;
    }
    run(cmd("cp").arg("-R").arg(&src).arg(&dst))?;
    let lib = dst.join("lib");
    for entry in std::fs::read_dir(&lib)? {
        let path = entry?.path();
        if !macho::is_macho(&path) {
            continue;
        }
        verify_candidate_dylib(&path, Some(source_lib_dir(&spec)?.as_path()))?;
        let loads = output(cmd("otool").arg("-L").arg(&path))?;
        if loads.contains("/nix/store/") {
            bail!("relocated {} still references /nix/store", path.display());
        }
        if loads.contains("/tmp/ports-") && spec.id != "xkbcommon" {
            eprintln!(
                "deps reloc-verify: note {} still mentions /tmp/ports (transitive id; audit)",
                path.file_name().unwrap().to_string_lossy()
            );
        }
    }
    reject_staging_install_name(&spec, &lib)?;
    reject_wrong_arch()?;
    reject_duplicate_identity(&lib)?;
    reject_missing_dependency(&lib)?;
    reject_escaping_rpath(&lib)?;
    println!(
        "deps reloc-verify {id}: INSTALL_NAMES_REWRITTEN under {}",
        dst.display()
    );
    Ok(())
}

fn reject_staging_install_name(spec: &CandidateSpec, lib: &Path) -> Result<()> {
    let sample = lib.join("libffi.8.dylib");
    if !sample.is_file() {
        println!(
            "deps reloc-verify {}: NEGATIVE staging-install-name skipped (no libffi)",
            spec.id
        );
        return Ok(());
    }
    let bad_dir = std::env::temp_dir().join(format!("wawona-candidate-bad-{}", spec.id));
    std::fs::create_dir_all(&bad_dir)?;
    let bad = bad_dir.join("libffi.8.dylib");
    std::fs::copy(&sample, &bad)?;
    crate::xcode::make_writable(&bad)?;
    let staging_id = source_lib_dir(spec)?.join("libffi.8.dylib");
    run(cmd("install_name_tool").arg("-id").arg(&staging_id).arg(&bad))?;
    match verify_candidate_dylib(&bad, Some(source_lib_dir(spec)?.as_path())) {
        Err(_) => {
            println!(
                "deps reloc-verify {}: NEGATIVE staging-install-name rejected",
                spec.id
            );
            Ok(())
        }
        Ok(()) => bail!("negative control accepted a staging install name"),
    }
}

fn expect_reason(result: Result<()>, needle: &str, label: &str) -> Result<()> {
    match result {
        Err(err) if err.to_string().contains(needle) => {
            println!("deps reloc-verify: NEGATIVE {label} rejected ({needle})");
            Ok(())
        }
        Err(err) => bail!("NEGATIVE {label} failed for the wrong reason: {err}"),
        Ok(()) => bail!("NEGATIVE {label} was accepted"),
    }
}

fn reject_wrong_arch() -> Result<()> {
    let dir = std::env::temp_dir().join("wawona-candidate-bad-arch");
    std::fs::create_dir_all(&dir)?;
    let src = dir.join("empty.c");
    std::fs::write(&src, "void wawona_bad_arch(void) {}\n")?;
    let dst = dir.join("libbadarch.dylib");
    run(cmd("clang").args(["-arch", "x86_64", "-dynamiclib", "-o"]).arg(&dst).arg(&src))?;
    expect_reason(verify_candidate_dylib(&dst, None), "wrong architecture", "wrong-arch")
}

fn reject_duplicate_identity(lib: &Path) -> Result<()> {
    let dir = std::env::temp_dir().join("wawona-candidate-bad-dup");
    let _ = std::fs::remove_dir_all(&dir);
    let lib_dir = dir.join("lib");
    std::fs::create_dir_all(&lib_dir)?;
    let a = lib_dir.join("libffi.8.dylib");
    let b = lib_dir.join("libffi.compat.dylib");
    std::fs::copy(lib.join("libffi.8.dylib"), &a)?;
    std::fs::copy(lib.join("libffi.8.dylib"), &b)?;
    crate::xcode::make_writable(&b)?;
    run(cmd("install_name_tool").arg("-id").arg("/tmp/elsewhere/libffi.8.dylib").arg(&b))?;
    expect_reason(verify_candidate_prefix(&dir), "duplicate identity", "duplicate-identity")
}

fn reject_missing_dependency(lib: &Path) -> Result<()> {
    let dir = std::env::temp_dir().join("wawona-candidate-bad-missing");
    std::fs::create_dir_all(&dir)?;
    for name in ["libwayland-client.0.dylib", "libffi.8.dylib", "libepoll-shim.0.dylib"] {
        std::fs::copy(lib.join(name), dir.join(name))?;
    }
    let dst = dir.join("libwayland-client.0.dylib");
    crate::xcode::make_writable(&dst)?;
    run(cmd("install_name_tool")
        .args(["-change", "@rpath/libffi.8.dylib", "@rpath/libmissing.dylib"])
        .arg(&dst))?;
    expect_reason(verify_candidate_dylib(&dst, None), "missing dependency", "missing-dep")
}

fn reject_escaping_rpath(lib: &Path) -> Result<()> {
    let dir = std::env::temp_dir().join("wawona-candidate-bad-rpath");
    std::fs::create_dir_all(&dir)?;
    let dst = dir.join("libffi.8.dylib");
    std::fs::copy(lib.join("libffi.8.dylib"), &dst)?;
    crate::xcode::make_writable(&dst)?;
    run(cmd("install_name_tool")
        .args(["-add_rpath", "/Users/8amps/Wawona/Ports/staging/lib"])
        .arg(&dst))?;
    expect_reason(verify_candidate_dylib(&dst, None), "escaping rpath", "escaping-rpath")
}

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
        let raw_install = dylib_install_name(&path)?.unwrap_or_default();
        let install = without_store_prefix(&raw_install);
        let loads: Vec<String> = macho::store_deps(&path)
            .unwrap_or_default()
            .into_iter()
            .map(|load| without_store_prefix(&load))
            .collect();
        let arch = macho::is_macho(&path);
        let nix_id = raw_install.contains("/nix/store/");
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
    candidate_assemble("xkbcommon")
}

/// Same search as `exact/scripts/exact.mjs`. Not `PATH`, and not a Nix store path.
fn resolve_bun() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("BUN") {
        let path = PathBuf::from(explicit);
        if path.is_file() && !path.starts_with("/nix/store") {
            return Some(path);
        }
    }
    let home = std::env::var_os("HOME")?;
    for rel in [".bun/bin/bun", ".bun-1.4.2/bin/bun"] {
        let path = PathBuf::from(&home).join(rel);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn close_with_exact(lib_dir: &Path, dylib_roots: &str) -> Result<()> {
    let exact_root = std::env::var("EXACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root().join("../exact"));
    let script = exact_root.join("host/apple/close-closure.mjs");
    if !script.is_file() {
        eprintln!(
            "deps candidate: BLOCKED_MISSING_TOOL {}",
            script.display()
        );
        bail!("BLOCKED_MISSING_TOOL {}", script.display());
    }
    let bun = resolve_bun();
    let Some(bun) = bun else {
        eprintln!("deps candidate: BLOCKED_MISSING_TOOL bun");
        bail!("BLOCKED_MISSING_TOOL bun");
    };
    let status = cmd(&bun)
        .arg(&script)
        .args(["close", lib_dir.to_str().unwrap()])
        .env("EXACT_DYLIB_ROOTS", dylib_roots)
        .status()
        .with_context(|| format!("spawn {}", bun.display()))?;
    if !status.success() {
        bail!("Exact close-closure failed for {}", lib_dir.display());
    }
    Ok(())
}

fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst).with_context(|| format!("mkdir {}", dst.display()))?;
    for entry in std::fs::read_dir(src).with_context(|| format!("read {}", src.display()))? {
        let entry = entry.with_context(|| format!("dirent in {}", src.display()))?;
        let to = dst.join(entry.file_name());
        let ty = match entry.file_type() {
            Ok(ty) => ty,
            Err(err) => bail!("stat {}: {err}", entry.path().display()),
        };
        if ty.is_symlink() {
            let target = std::fs::read_link(entry.path())
                .with_context(|| format!("readlink {}", entry.path().display()))?;
            std::os::unix::fs::symlink(&target, &to)
                .with_context(|| format!("symlink {} -> {}", to.display(), target.display()))?;
        } else if ty.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to).map_err(|err| {
                anyhow::anyhow!(
                    "copy {} -> {}: {err}",
                    entry.path().display(),
                    to.display()
                )
            })?;
        }
    }
    Ok(())
}

fn source_lib_dir(spec: &CandidateSpec) -> Result<PathBuf> {
    if spec.ports_staging {
        Ok(ports_staging_lib())
    } else {
        let prefix = spec
            .ports_prefix
            .as_deref()
            .context("ports_prefix required")?;
        Ok(Path::new(prefix).join("lib"))
    }
}

fn retarget_rpath(dylib: &Path, from_dir: &Path) -> Result<()> {
    let dump = output(cmd("otool").arg("-l").arg(dylib))?;
    let from = from_dir.canonicalize().unwrap_or_else(|_| from_dir.to_path_buf());
    let mut previous = "";
    for line in dump.lines() {
        let line = line.trim();
        if previous == "cmd LC_RPATH" || line.starts_with("path ") {
            if let Some(path) = line.strip_prefix("path ") {
                let path = path.split(" (").next().unwrap_or(path).trim();
                if let Ok(canon) = Path::new(path).canonicalize() {
                    if canon.starts_with(&from) {
                        run(cmd("install_name_tool")
                            .arg("-rpath")
                            .arg(path)
                            .arg("@loader_path")
                            .arg(dylib))?;
                    }
                }
            }
        }
        previous = line;
    }
    Ok(())
}

fn load_is_in_dir(load: &str, source_lib: &Path) -> bool {
    let load_path = Path::new(load);
    match (source_lib.canonicalize(), load_path.canonicalize()) {
        (Ok(src), Ok(load_canon)) => load_canon.starts_with(&src),
        _ => false,
    }
}

fn retarget_sibling_loads(dylib: &Path, from_dir: &Path) -> Result<()> {
    let loads = output(cmd("otool").arg("-L").arg(dylib))?;
    for line in loads.lines().skip(1) {
        let path = line.trim().split(" (").next().unwrap_or("").trim();
        if path.is_empty() || !load_is_in_dir(path, from_dir) {
            continue;
        }
        let name = Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let new = format!("@rpath/{name}");
        run(cmd("install_name_tool")
            .arg("-change")
            .arg(path)
            .arg(&new)
            .arg(dylib))?;
    }
    Ok(())
}

fn verify_candidate_dylib(dylib: &Path, source_lib: Option<&Path>) -> Result<()> {
    let id = dylib_install_name(dylib)?.unwrap_or_default();
    if id.starts_with("/nix/store/") {
        bail!("candidate dylib still has historical install name: {id}");
    }
    if macho::store_deps(dylib)?.iter().any(|p| p.starts_with("/nix/store/")) {
        bail!("candidate dylib still loads /nix/store");
    }
    if let Some(source_lib) = source_lib {
        let loads = output(cmd("otool").arg("-L").arg(dylib))?;
        let still = loads.lines().any(|line| {
            let path = line.trim().split(" (").next().unwrap_or("").trim();
            !path.is_empty() && load_is_in_dir(path, source_lib)
        });
        if still {
            bail!(
                "relocated {} still resolves through {}",
                dylib.display(),
                source_lib.display()
            );
        }
    }
    let info = output(cmd("file").arg(dylib))?;
    if !info.contains("arm64") {
        bail!("wrong architecture: {info}");
    }
    let loads = output(cmd("otool").arg("-L").arg(dylib))?;
    for line in loads.lines().skip(1) {
        let path = line.trim().split(" (").next().unwrap_or("").trim();
        if let Some(name) = path.strip_prefix("@rpath/") {
            if !dylib.parent().unwrap().join(name).is_file() {
                bail!("missing dependency {name}");
            }
        }
    }
    let rpaths = output(cmd("otool").arg("-l").arg(dylib))?;
    if rpaths.contains("Ports/staging") || rpaths.contains("/nix/store/") {
        bail!("escaping rpath");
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
        let base = Path::new(&id)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or(base);
        if let Some(prev) = by_base.insert(base.clone(), id.clone()) {
            if prev != id {
                bail!("duplicate identity for {base}: {prev} vs {id}");
            }
        }
    }
    Ok(())
}