//! Native Linux backend: the same Wawona core and canonical Cargo cache,
//! using the actual host SDK rather than retired source slices.
use super::{Args, host_triple};
use crate::{slices::Slice, util::*};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::Stdio,
    time::Instant,
};

pub(super) fn build(args: Args, slice: &Slice, root: &Path) -> Result<()> {
    if !cfg!(target_os = "linux") {
        bail!("Linux backend requires a native Linux host");
    }
    let triple = host_triple()?;
    if !triple.contains("-linux-") {
        bail!("Rust host {triple} is not a Linux target");
    }
    let profile = args.profile.unwrap_or_else(|| "dev".into());
    let out = args.out.unwrap_or_else(|| root.join(".build/backend/linux"));
    fs::create_dir_all(out.join("lib"))?;
    let out = out.canonicalize()?;
    let sdk = output(cmd("pkg-config").args(["--modversion", "xkbcommon"]))
        .context("install the native libxkbcommon development SDK")?;
    let linker = root.join("xtask/scripts/linux-linker.sh");
    let trace = out.join("link-trace.tsv");
    fs::write(&trace, "output\tlink_ms\texit\n")?;
    super::terminal_abi::ensure(root)?;
    let target = root.join("target");
    let upper = triple.replace('-', "_").to_uppercase();
    eprintln!("linux backend: triple={triple} profile={profile} xkbcommon={sdk}");
    let started = Instant::now();
    let mut command = cmd("cargo");
    command
        .current_dir(root)
        .env(format!("CARGO_TARGET_{upper}_LINKER"), linker)
        .env("WAWONA_LINUX_LINK_TRACE", &trace)
        .args(["build", "--locked", "--lib", "--target", &triple, "--profile", &profile])
        .args(["--no-default-features", "--features", &slice.features.join(" ")])
        .arg("--target-dir")
        .arg(&target)
        .arg("--message-format=json-render-diagnostics")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    eprintln!("+ {}", render(&command));
    let mut child = command.spawn().context("Linux core Cargo build")?;
    let mut fresh = 0;
    let mut rebuilt = 0;
    let mut core = None;
    for line in BufReader::new(child.stdout.take().context("Cargo stdout")?).lines() {
        let line = line?;
        let Ok(event) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        if event["reason"] != "compiler-artifact" { continue }
        if let Some(hit) = event["fresh"].as_bool() {
            if hit { fresh += 1; } else { rebuilt += 1; }
            if event["target"]["name"] == "wawona" {
                core = Some(hit);
            }
        }
    }
    let status = child.wait()?;
    if !status.success() {
        bail!("Linux core Cargo build exited with {status}");
    }
    let elapsed = started.elapsed().as_millis();
    let core = core.context("Cargo omitted the real Wawona library artifact")?;
    let built = target.join(&triple).join(if profile == "dev" { "debug" } else { &profile });
    let stage_start = Instant::now();
    let mut copied = 0;
    for name in ["libwawona.a", "libwawona.so"] {
        if stage_changed(&built.join(name), &out.join("lib").join(name))? {
            copied += 1;
        }
    }
    let receipt = serde_json::json!({
        "target": triple,
        "profile": profile,
        "features": slice.features,
        "xkbcommon": sdk,
        "cargo_compile_link_ms": elapsed,
        "compiler_artifacts_fresh": fresh,
        "compiler_artifacts_rebuilt": rebuilt,
        "core_fresh": core,
        "package_copy_ms": stage_start.elapsed().as_millis(),
        "artifacts_copied": copied,
    });
    fs::write(out.join("build-receipt.json"), serde_json::to_vec_pretty(&receipt)?)?;
    eprintln!("{receipt}");
    Ok(())
}

fn digest(path: &Path) -> Result<[u8; 32]> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let count = file.read(&mut buf)?;
        if count == 0 { break }
        hash.update(&buf[..count]);
    }
    Ok(hash.finalize().into())
}

fn stage_changed(source: &Path, dest: &Path) -> Result<bool> {
    let source_meta = fs::metadata(source).with_context(|| format!("missing real core artifact {}", source.display()))?;
    if let Ok(meta) = fs::symlink_metadata(dest) {
        if !meta.file_type().is_file() { bail!("refuse nonregular staged core {}", dest.display()) }
        if meta.len() == source_meta.len() && digest(source)? == digest(dest)? {
            return Ok(false);
        }
    }
    let pending = dest.with_extension(format!("pending-{}", std::process::id()));
    let mut input = fs::File::open(source)?;
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&pending)?;
    let result = (|| -> Result<()> {
        std::io::copy(&mut input, &mut output)?;
        output.sync_all()?;
        fs::rename(&pending, dest)?;
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&pending); }
    result?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_stage_unchanged_core_preserves_mtime() {
        let dir = std::env::temp_dir().join(format!(
            "wawona-stage-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let src = dir.join("src");
        let dst = dir.join("dst");
        fs::write(&src, "one").unwrap();
        assert!(stage_changed(&src, &dst).unwrap());
        let stamp = fs::metadata(&dst).unwrap().modified().unwrap();
        assert!(!stage_changed(&src, &dst).unwrap());
        assert_eq!(fs::metadata(&dst).unwrap().modified().unwrap(), stamp);
        fs::write(&src, "two").unwrap();
        assert!(stage_changed(&src, &dst).unwrap());
        assert_eq!(fs::read(&dst).unwrap(), b"two");
        fs::remove_dir_all(dir).unwrap();
    }
}
