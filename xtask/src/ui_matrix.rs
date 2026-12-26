//! Pure-Rust multi-platform UI evidence harness (`cargo xtask ui-matrix`).
//!
//! Replaces Python capture tooling so `cargo xtask verify no-python` passes.
//! Discovers tools and simulators dynamically, owns and cleans up only the
//! child processes it spawns, verifies macOS dynamic library closure, and
//! writes an evidence `manifest.json` (commit, target, OS/arch, artifact
//! SHA-256, command, exit code) plus an HTML contact sheet.

use anyhow::{Context, Result};
use clap::Args as ClapArgs;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(ClapArgs, Debug)]
pub struct Args {
    /// Output directory for `manifest.json`, `index.html`, and captures (default: unique dir in temp).
    #[arg(long)]
    out: Option<PathBuf>,
    /// Path to built static Web directory (optional).
    #[arg(long)]
    web_dir: Option<PathBuf>,
    /// Path to built Android APK (optional).
    #[arg(long)]
    android_apk: Option<PathBuf>,
    /// Path to built macOS `.app` bundle (optional).
    #[arg(long)]
    macos_app: Option<PathBuf>,
    /// Verify macOS dynamic library closure and reject unresolved or duplicate basenames.
    #[arg(long)]
    verify_macos_closure: bool,
    /// Optional Android `apksim` profile (`phone`, `wear`, `tablet`).
    #[arg(long, default_value = "phone")]
    android_profile: String,
    /// Capture booted iOS/iPadOS simulator screenshots (discovered dynamically via `simctl`).
    #[arg(long)]
    capture_ios_sim: bool,
}

#[derive(Serialize)]
struct EvidenceManifest {
    schema: &'static str,
    git_commit: String,
    host_os: &'static str,
    host_arch: &'static str,
    generated_at_unix: u64,
    out_dir: String,
    targets: Vec<TargetEvidence>,
}

#[derive(Serialize)]
pub struct TargetEvidence {
    target: String,
    artifact_path: Option<String>,
    artifact_sha256: Option<String>,
    device_or_env: String,
    command: String,
    exit_code: Option<i32>,
    status: &'static str,
    screenshots: Vec<String>,
    notes: Vec<String>,
}

struct OwnedChild(Child);

impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn main(args: Args) -> Result<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let out_dir =
        args.out.unwrap_or_else(|| std::env::temp_dir().join(format!("wawona-ui-matrix-{}-{now}", std::process::id())));
    fs::create_dir_all(&out_dir).with_context(|| format!("create {}", out_dir.display()))?;

    let git_commit = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let mut targets = Vec::new();

    if let Some(web_dir) = args.web_dir.as_deref() {
        targets.push(record_web_artifact(web_dir));
    }
    if let Some(apk) = args.android_apk.as_deref() {
        targets.push(capture_android_apk(apk, &args.android_profile, &out_dir));
    }
    if let Some(app) = args.macos_app.as_deref() {
        targets.push(verify_macos_app(app, args.verify_macos_closure));
    }
    if args.capture_ios_sim {
        targets.extend(capture_booted_simulators(&out_dir));
    }

    let manifest = EvidenceManifest {
        schema: "wawona.ui-matrix.v2",
        git_commit,
        host_os: std::env::consts::OS,
        host_arch: std::env::consts::ARCH,
        generated_at_unix: now,
        out_dir: out_dir.display().to_string(),
        targets,
    };

    let manifest_path = out_dir.join("manifest.json");
    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;

    let html_path = out_dir.join("index.html");
    fs::write(&html_path, render_contact_sheet(&manifest))?;

    println!("manifest: {}", manifest_path.display());
    println!("sheet:    {}", html_path.display());
    Ok(())
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let digest = h.finalize();
    Some(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn sha256_dir_index(dir: &Path) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    let index = dir.join("index.html");
    if index.is_file() {
        sha256_file(&index)
    } else {
        None
    }
}

fn record_web_artifact(web_dir: &Path) -> TargetEvidence {
    let ok = web_dir.join("index.html").is_file();
    let mut notes = Vec::new();
    if !ok {
        notes.push("missing index.html in web artifact directory".to_string());
    }
    TargetEvidence {
        target: "web".to_string(),
        artifact_path: Some(web_dir.display().to_string()),
        artifact_sha256: sha256_dir_index(web_dir),
        device_or_env: format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
        command: format!("verify-web-dir {}", web_dir.display()),
        exit_code: Some(if ok { 0 } else { 1 }),
        status: if ok { "artifact-verified" } else { "fail" },
        screenshots: Vec::new(),
        notes,
    }
}

fn find_in_path(bin: &str) -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("ANDROID_CLI_BIN") {
        let p = PathBuf::from(explicit);
        if bin == "android" && p.is_file() {
            return Some(p);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn capture_android_apk(apk: &Path, profile: &str, out_dir: &Path) -> TargetEvidence {
    let sha = sha256_file(apk);
    let Some(android_bin) = find_in_path("android") else {
        return TargetEvidence {
            target: format!("android:{profile}"),
            artifact_path: Some(apk.display().to_string()),
            artifact_sha256: sha,
            device_or_env: "apksim (not in PATH)".to_string(),
            command: "which android".to_string(),
            exit_code: None,
            status: "blocked",
            screenshots: Vec::new(),
            notes: vec!["android CLI not found in PATH or ANDROID_CLI_BIN".to_string()],
        };
    };
    let inst = format!("wawona-xtask-{profile}-{}", std::process::id());
    let mut cmd = Command::new(&android_bin);
    cmd.env("ANDROID_CLI_APKSIM", "1")
        .args([
            "apksim",
            "--",
            &apk.display().to_string(),
            "--profile",
            profile,
            "--headless",
            "--audio",
            "null",
            "--fresh",
            "--instance",
            &inst,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let child = match cmd.spawn() {
        Ok(c) => OwnedChild(c),
        Err(e) => {
            return TargetEvidence {
                target: format!("android:{profile}"),
                artifact_path: Some(apk.display().to_string()),
                artifact_sha256: sha,
                device_or_env: format!("apksim:{profile}"),
                command: format!("{} apksim -- {} --profile {profile}", android_bin.display(), apk.display()),
                exit_code: Some(1),
                status: "fail",
                screenshots: Vec::new(),
                notes: vec![format!("spawn failed: {e}")],
            };
        }
    };

    let mut screenshots = Vec::new();
    let mut notes = Vec::new();
    let mut code = Some(1);
    let png_path = out_dir.join(format!("android_{profile}_machines.png"));
    for _ in 0..40 {
        let out = Command::new(&android_bin)
            .env("ANDROID_CLI_APKSIM", "1")
            .args(["apksim", "--", "ctl", &inst, "screenshot"])
            .output();
        if let Ok(o) = out {
            if o.status.success() && o.stdout.starts_with(b"\x89PNG") {
                std::thread::sleep(Duration::from_millis(1500));
                let final_bytes = Command::new(&android_bin)
                    .env("ANDROID_CLI_APKSIM", "1")
                    .args(["apksim", "--", "ctl", &inst, "screenshot"])
                    .output()
                    .ok()
                    .filter(|r| r.status.success() && r.stdout.starts_with(b"\x89PNG"))
                    .map(|r| r.stdout)
                    .unwrap_or(o.stdout);
                if fs::write(&png_path, final_bytes).is_ok() {
                    screenshots.push(png_path.display().to_string());
                    code = Some(0);
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if screenshots.is_empty() {
        notes.push("timed out waiting for first apksim PNG frame".to_string());
    }
    drop(child);

    TargetEvidence {
        target: format!("android:{profile}"),
        artifact_path: Some(apk.display().to_string()),
        artifact_sha256: sha,
        device_or_env: format!("apksim:{profile}"),
        command: format!("android apksim -- {} --profile {profile} --headless", apk.display()),
        exit_code: code,
        status: if screenshots.is_empty() { "fail" } else { "captured" },
        screenshots,
        notes,
    }
}

/// Verify macOS `.app` bundle signature, dynamic library closure, and basename uniqueness.
pub fn verify_macos_app(app: &Path, strict_closure: bool) -> TargetEvidence {
    let mut notes = Vec::new();
    let mut status = "verified";
    let mut exit_code = 0;

    let exec_dir = app.join("Contents/MacOS");
    let exec_path = fs::read_dir(&exec_dir)
        .ok()
        .and_then(|mut it| it.find_map(|e| e.ok().map(|x| x.path()).filter(|p| p.is_file())));
    let Some(exec_path) = exec_path else {
        return TargetEvidence {
            target: "macos".to_string(),
            artifact_path: Some(app.display().to_string()),
            artifact_sha256: None,
            device_or_env: format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
            command: format!("verify-macos {}", app.display()),
            exit_code: Some(1),
            status: "fail",
            screenshots: Vec::new(),
            notes: vec!["no executable found under Contents/MacOS".to_string()],
        };
    };

    let sha = sha256_file(&exec_path);

    let sig = Command::new("codesign").args(["--verify", "--deep", "--strict"]).arg(app).output();
    match sig {
        Ok(o) if o.status.success() => notes.push("codesign --verify --deep --strict: OK".to_string()),
        Ok(o) => {
            exit_code = 1;
            status = "fail";
            notes.push(format!("codesign invalid: {}", String::from_utf8_lossy(&o.stderr).trim()));
        }
        Err(e) => notes.push(format!("codesign unavailable: {e}")),
    }

    if strict_closure {
        let mut seen_basenames = BTreeSet::new();
        let fw_dir = app.join("Contents/Frameworks");
        let mut binaries = vec![exec_path.clone()];
        if fw_dir.is_dir() {
            for entry in walkdir::WalkDir::new(&fw_dir).into_iter().flatten() {
                let p = entry.path();
                if !entry.file_type().is_symlink() && p.is_file() {
                    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
                    if ext == "dylib" || p.parent().and_then(|x| x.file_name()).and_then(|s| s.to_str()) == Some("A") {
                        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                            if !seen_basenames.insert(name.to_string()) {
                                exit_code = 1;
                                status = "fail";
                                notes.push(format!("duplicate bundled library basename: {name}"));
                            }
                        }
                        binaries.push(p.to_path_buf());
                    }
                }
            }
        }
        for bin in binaries {
            if let Ok(o) = Command::new("otool").arg("-L").arg(&bin).output() {
                if o.status.success() {
                    for line in String::from_utf8_lossy(&o.stdout).lines().skip(1) {
                        let dep = line.split_whitespace().next().unwrap_or("");
                        if dep.starts_with("/System/")
                            || dep.starts_with("/usr/lib/")
                            || dep.starts_with("@executable_path/")
                            || dep.starts_with("@loader_path/")
                            || dep.is_empty()
                        {
                            continue;
                        }
                        if let Some(rel) = dep.strip_prefix("@rpath/") {
                            let candidate = fw_dir.join(rel);
                            if !candidate.exists() {
                                exit_code = 1;
                                status = "fail";
                                notes.push(format!("unresolved @rpath dylib in {}: {dep}", bin.display()));
                            }
                            continue;
                        }
                        if !Path::new(dep).exists() {
                            exit_code = 1;
                            status = "fail";
                            notes.push(format!("unresolved dylib in {}: {dep}", bin.display()));
                        } else {
                            notes.push(format!("non-relocatable external dylib in {}: {dep}", bin.display()));
                            status = "fail";
                            exit_code = 1;
                        }
                    }
                }
            }
        }
    }

    TargetEvidence {
        target: "macos".to_string(),
        artifact_path: Some(app.display().to_string()),
        artifact_sha256: sha,
        device_or_env: format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
        command: format!("codesign --verify + otool -L closure {}", app.display()),
        exit_code: Some(exit_code),
        status,
        screenshots: Vec::new(),
        notes,
    }
}

fn capture_booted_simulators(out_dir: &Path) -> Vec<TargetEvidence> {
    let Ok(out) = Command::new("xcrun").args(["simctl", "list", "devices", "booted", "-j"]).output() else {
        return vec![TargetEvidence {
            target: "ios-sim".to_string(),
            artifact_path: None,
            artifact_sha256: None,
            device_or_env: "xcrun simctl unavailable".to_string(),
            command: "xcrun simctl list devices booted -j".to_string(),
            exit_code: None,
            status: "blocked",
            screenshots: Vec::new(),
            notes: vec!["xcrun simctl not available".to_string()],
        }];
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return Vec::new();
    };
    let mut results = Vec::new();
    if let Some(devices_map) = json.get("devices").and_then(|v| v.as_object()) {
        for (runtime, list) in devices_map {
            let Some(arr) = list.as_array() else { continue };
            for dev in arr {
                let Some(udid) = dev.get("udid").and_then(|v| v.as_str()) else { continue };
                let name = dev.get("name").and_then(|v| v.as_str()).unwrap_or("sim");
                let slug: String = name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
                    .collect();
                let png = out_dir.join(format!("sim_{slug}.png"));
                let r = Command::new("xcrun").args(["simctl", "io", udid, "screenshot"]).arg(&png).output();
                let ok = r.as_ref().is_ok_and(|o| o.status.success() && png.is_file());
                results.push(TargetEvidence {
                    target: format!("sim:{slug}"),
                    artifact_path: ok.then(|| png.display().to_string()),
                    artifact_sha256: ok.then(|| sha256_file(&png)).flatten(),
                    device_or_env: format!("{name} ({runtime})"),
                    command: format!("xcrun simctl io {udid} screenshot"),
                    exit_code: r.ok().and_then(|o| o.status.code()),
                    status: if ok { "captured" } else { "fail" },
                    screenshots: if ok { vec![png.display().to_string()] } else { Vec::new() },
                    notes: Vec::new(),
                });
            }
        }
    }
    results
}

fn render_contact_sheet(manifest: &EvidenceManifest) -> String {
    let mut rows = String::new();
    for t in &manifest.targets {
        let imgs: String = t
            .screenshots
            .iter()
            .map(|p| format!("<img src=\"file://{p}\" style=\"max-width:320px;border:1px solid #444;margin:4px\" />"))
            .collect();
        let notes = t.notes.join("; ");
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td><code>{}</code></td><td>{}</td><td>{}</td></tr>\n",
            t.target,
            t.status,
            t.device_or_env,
            t.artifact_sha256.as_deref().unwrap_or("-").chars().take(16).collect::<String>(),
            notes,
            imgs
        ));
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Wawona UI Matrix</title>\
        <style>body{{font-family:system-ui,sans-serif;background:#111;color:#eee;padding:16px}}\
        table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #333;padding:8px;vertical-align:top}}</style>\
        </head><body><h1>Wawona UI Matrix ({})</h1>\
        <p>Host: {}/{} | Generated: {}</p>\
        <table><thead><tr><th>Target</th><th>Status</th><th>Env</th><th>SHA-256</th><th>Notes</th><th>Captures</th></tr></thead>\
        <tbody>{rows}</tbody></table></body></html>",
        manifest.git_commit, manifest.host_os, manifest.host_arch, manifest.generated_at_unix
    )
}
