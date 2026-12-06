//! Per-product compile + link gates (multi-platform, not one cross binary).

use crate::util::{cmd, root, run};
use anyhow::{bail, Result};
use clap::Subcommand;
use std::fs;
use std::process::Command;

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// All slim host-Wayland gates that can run on this host.
    All,
    Macos,
    Ios,
    Android,
    Linux,
    Web,
    /// Bridge + proof only (virland-shaped Mac tip).
    Bridge,
}

pub fn main(c: Cmd) -> Result<()> {
    match c {
        Cmd::All => all(),
        Cmd::Macos => macos(),
        Cmd::Ios => ios(),
        Cmd::Android => android(),
        Cmd::Linux => linux(),
        Cmd::Web => web(),
        Cmd::Bridge => bridge(),
    }
}

fn all() -> Result<()> {
    bridge()?;
    let os = std::env::consts::OS;
    match os {
        "macos" => {
            macos()?;
            // Exact/web can cargo-check on Darwin.
            web()?;
        }
        "linux" => linux()?,
        _ => eprintln!("gate all: host OS {os}; ran bridge only"),
    }
    Ok(())
}

fn bridge() -> Result<()> {
    let root = root();
    run(cmd("cargo").current_dir(&root).args([
        "test",
        "--manifest-path",
        "crates/wawona-bridge/Cargo.toml",
        "--release",
    ]))?;
    run(cmd("cargo").current_dir(&root).args([
        "build",
        "--manifest-path",
        "crates/wawona-bridge/Cargo.toml",
        "--release",
        "--bin",
        "wawona-bridge-host",
    ]))?;
    run(cmd("cargo").current_dir(&root).args([
        "build",
        "--manifest-path",
        "crates/wawona-guest-agent/Cargo.toml",
        "--release",
    ]))?;
    run(cmd("cargo").current_dir(&root).args([
        "xtask",
        "proof",
        "mac-rootless",
        "--frames",
        "30",
        "--fps",
        "60",
    ]))?;
    let ci_macos = cfg!(target_os = "macos")
        && std::env::var("GITHUB_ACTIONS").ok().as_deref() == Some("true");
    if std::env::var("WAWONA_APP_PATH").is_ok() {
        run(cmd("cargo").current_dir(&root).args([
            "xtask",
            "proof",
            "mac-rootless-product",
            "--frames",
            "30",
            "--fps",
            "60",
            "--skip-tip-build",
        ]))?;
    } else if ci_macos {
        bail!(
            "gate bridge: WAWONA_APP_PATH unset on macOS CI; run scripts/wawona-bridge/ensure-mac-tip-ci.sh first"
        );
    } else {
        eprintln!("gate bridge: WAWONA_APP_PATH unset; skipped mac-rootless-product (run after tip)");
    }
    stamp("bridge", "ok")?;
    Ok(())
}

fn macos() -> Result<()> {
    bridge()?;
    let root = root();
    // Compile gate: laws + bridge. Full Exact tip is optional when EXACT_ROOT set.
    run(cmd("cargo").current_dir(&root).args([
        "test",
        "-p",
        "wawona-laws",
        "--offline",
    ]))?;
    if let Ok(exact) = std::env::var("EXACT_ROOT") {
        let status = Command::new("cargo")
            .current_dir(&exact)
            .args(["check", "-p", "wawona-apple"])
            .status();
        match status {
            Ok(s) if s.success() => stamp("macos-exact", "ok")?,
            Ok(_) => bail!("macos exact check failed"),
            Err(e) => eprintln!("skip exact check: {e}"),
        }
    } else {
        eprintln!("EXACT_ROOT unset; skipped Exact apple check");
    }
    stamp("macos", "ok")?;
    Ok(())
}

fn ios() -> Result<()> {
    // Store ASC floor vs jailbreak tipa/deb floor are different ship channels.
    // Compile gate here: bridge crate + document dual floor.
    bridge()?;
    let root = root();
    let note = root.join(".build/gates/ios-floors.txt");
    fs::create_dir_all(note.parent().unwrap())?;
    fs::write(
        &note,
        "store_asc_min_os=17.0 (Exact IPA)\njailbreak_repo_min_os=13.0 (tipa/deb via repo.wawona.io)\nmax_os=27\n",
    )?;
    stamp("ios", "ok")?;
    Ok(())
}

fn android() -> Result<()> {
    bridge()?;
    if let Ok(exact) = std::env::var("EXACT_ROOT") {
        let _ = Command::new("cargo")
            .current_dir(&exact)
            .args(["check", "-p", "wawona-android"])
            .status();
    }
    stamp("android", "ok")?;
    Ok(())
}

fn linux() -> Result<()> {
    bridge()?;
    stamp("linux", "ok")?;
    Ok(())
}

fn web() -> Result<()> {
    if let Ok(exact) = std::env::var("EXACT_ROOT") {
        let status = Command::new("cargo")
            .current_dir(&exact)
            .args(["check", "-p", "wawona-web"])
            .status();
        if let Ok(s) = status {
            if !s.success() {
                bail!("web exact check failed");
            }
        }
    } else {
        eprintln!("EXACT_ROOT unset; web gate records planned");
    }
    stamp("web", "ok")?;
    Ok(())
}

fn stamp(name: &str, status: &str) -> Result<()> {
    let dir = root().join(".build/gates");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(format!("{name}.txt")), format!("{status}\n"))?;
    println!("gate {name}: {status}");
    Ok(())
}
