//! Ship channel orchestration (docs + checklist). Actual uploads stay Fastlane/gh.

use crate::util::root;
use anyhow::{bail, Result};
use clap::Subcommand;
use std::fs;

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Print the multi-channel ship matrix.
    Matrix,
    /// Write/refresh downloads manifest consumed by wawona.io/downloads/.
    DownloadsManifest {
        #[arg(long)]
        version: Option<String>,
    },
    /// Checklist before tagging v*.
    Preflight,
}

pub fn main(c: Cmd) -> Result<()> {
    match c {
        Cmd::Matrix => matrix(),
        Cmd::DownloadsManifest { version } => downloads_manifest(version),
        Cmd::Preflight => preflight(),
    }
}

fn matrix() -> Result<()> {
    println!(
        r#"Wawona ship channels (multi-platform)

| Channel | Artifact | Trigger | Notes |
|---|---|---|---|
| GitHub Release | Wawona-{{calver}}-{{platform}}-{{arch}}.{{ext}} | tag v* (Ship: GitHub assets) | macOS DMG, iOS IPA, Android APK, Linux AppImage, web bundle |
| App Store Connect / TestFlight | store IPA + build | Ship: beta after Gate: products on master | iOS/iPadOS/tvOS/visionOS/watch; Exact store min OS |
| Play Store | AAB/APK | Ship: beta | Play Mode A |
| wawona.io/download/ | links + checksums | cargo xtask ship downloads-manifest | `/downloads/` alias; mirrors GitHub Release |
| repo.wawona.io jailbreak | tipa + rootless/rootful deb | package tipa/deb lanes | iOS 13.0 through latest (27). Not ASC |
| Web | Exact web host | GitHub Release / pages | planned product |

Hard: never put Mode B/JIT/jailbreak into ASC/Play artifacts.
"#
    );
    Ok(())
}

fn downloads_manifest(version: Option<String>) -> Result<()> {
    let root = root();
    let ver = version
        .or_else(|| fs::read_to_string(root.join("VERSION")).ok().map(|s| s.trim().to_string()))
        .unwrap_or_else(|| "0.0.0".into());
    // Canonical public URL is /download/ (also /downloads/ via alias on the site).
    let site = root.join("../wawona.io/content/download");
    let docs = root.join("docs/ship");
    fs::create_dir_all(&docs)?;
    let manifest = format!(
        "# Wawona downloads manifest\n\nversion={ver}\n\
         github=https://github.com/Wawona/Wawona/releases\n\
         site=https://wawona.io/download/\n\
         jailbreak_repo=https://repo.wawona.io/\n\
         store_asc_min_os=17.0\n\
         jailbreak_min_os=13.0\n\
         jailbreak_max_os=27\n\
         macos=Wawona-{ver}-macOS-arm64.dmg\n\
         ios_ipa=Wawona-{ver}-iOS-arm64.ipa\n\
         ios_tipa=Wawona-{ver}-iOS-arm64.tipa\n\
         ios_deb_rootless=Wawona-{ver}-iOS-arm64-rootless.deb\n\
         ios_deb_rootful=Wawona-{ver}-iOS-arm64-rootful.deb\n\
         android_apk=Wawona-{ver}-Android-arm64.apk\n\
         linux_arm64=Wawona-{ver}-Linux-arm64.AppImage\n\
         linux_x86_64=Wawona-{ver}-Linux-x86_64.AppImage\n"
    );
    fs::write(docs.join("downloads-manifest.txt"), &manifest)?;
    if site.is_dir() {
        let stamp = site.join("VERSION.ship");
        fs::write(stamp, format!("{ver}\n"))?;
        println!("stamped wawona.io/content/download/VERSION.ship = {ver}");
    } else {
        println!("wawona.io download dir missing; wrote docs/ship/downloads-manifest.txt only");
    }
    println!("wrote {}", docs.join("downloads-manifest.txt").display());
    Ok(())
}

fn preflight() -> Result<()> {
    let root = root();
    let mut bad = false;
    for p in [
        "docs/agent-rules/wawona-host-wayland.md",
        "docs/agent-rules/wawona-release-assets.md",
        "crates/wawona-bridge/Cargo.toml",
    ] {
        if !root.join(p).exists() {
            eprintln!("missing {p}");
            bad = true;
        }
    }
    let gates = root.join(".build/gates");
    if !gates.join("bridge.txt").exists() {
        eprintln!("run: cargo xtask gate bridge");
        bad = true;
    }
    if bad {
        bail!("ship preflight failed");
    }
    println!("ship preflight OK");
    Ok(())
}
