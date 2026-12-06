//! Cargo-driven Mesa KosmicKrisp / MoltenVK builds (mutually exclusive).

use crate::util::root;
use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use std::fs;
use std::process::Command;
use wawona_bridge::forced_host_icd_name;

#[derive(Parser, Debug)]
pub struct Args {
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Print which ICD this Mac OS major must use.
    Status,
    /// Fetch+build KosmicKrisp from Mesa (Apple OS 26+ only).
    BuildKk {
        #[arg(long)]
        mesa_src: Option<std::path::PathBuf>,
    },
    /// Fetch+build / stage MoltenVK (Apple OS &lt; 26 only).
    BuildMvk,
}

pub fn run(args: Args) -> Result<()> {
    match args.cmd {
        Cmd::Status => status(),
        Cmd::BuildKk { mesa_src } => build_kk(mesa_src),
        Cmd::BuildMvk => build_mvk(),
    }
}

fn os_major() -> u32 {
    let out = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok();
    out.and_then(|o| {
        let s = String::from_utf8_lossy(&o.stdout);
        s.trim().split('.').next()?.parse().ok()
    })
    .unwrap_or(0)
}

fn status() -> Result<()> {
    let major = os_major();
    let icd = forced_host_icd_name(major);
    println!("os_major={major}");
    println!("forced_icd={icd}");
    println!("rule=never_link_both");
    println!("gl_path=zink_to_vulkan_to_{icd}");
    let root = root();
    let stamp = root.join(".build/gfx/icd-choice.txt");
    fs::create_dir_all(stamp.parent().unwrap())?;
    fs::write(&stamp, format!("{icd}\n"))?;
    Ok(())
}

fn build_kk(mesa_src: Option<std::path::PathBuf>) -> Result<()> {
    let major = os_major();
    if major < 26 {
        bail!("KosmicKrisp requires Apple OS 26+ (Metal 4); this host reports {major}");
    }
    let root = root();
    let out = root.join(".build/gfx/kosmickrisp");
    fs::create_dir_all(&out)?;
    let src = mesa_src.unwrap_or_else(|| root.join(".build/gfx/mesa-src"));
    if !src.exists() {
        fs::create_dir_all(&src)?;
        fs::write(
            out.join("README.md"),
            "# KosmicKrisp build\n\nClone Mesa into `.build/gfx/mesa-src` then re-run:\n\n```bash\ngit clone --depth 1 https://gitlab.freedesktop.org/mesa/mesa.git .build/gfx/mesa-src\ncargo xtask gfx build-kk\n```\n\nMeson:\n```bash\nmeson setup build-kk --buildtype=release -Dplatforms=macos -Dvulkan-drivers=kosmickrisp -Dgallium-drivers= -Dopengl=false -Dzstd=disabled --prefer-static\nninja -C build-kk\n```\n",
        )?;
        bail!("mesa sources missing at {}; wrote setup README", src.display());
    }
    let build_dir = root.join(".build/gfx/build-kk");
    let status = Command::new("meson")
        .args([
            "setup",
            build_dir.to_str().unwrap(),
            src.to_str().unwrap(),
            "--buildtype=release",
            "-Dplatforms=macos",
            "-Dvulkan-drivers=kosmickrisp",
            "-Dgallium-drivers=",
            "-Dopengl=false",
            "-Dzstd=disabled",
            "--prefer-static",
        ])
        .status();
    match status {
        Ok(s) if s.success() => {
            let n = Command::new("ninja")
                .args(["-C", build_dir.to_str().unwrap()])
                .status()?;
            if !n.success() {
                bail!("ninja kosmickrisp failed");
            }
            fs::write(out.join("BUILT"), "kosmickrisp\n")?;
            println!("KosmicKrisp build OK → {}", build_dir.display());
            Ok(())
        }
        Ok(s) => bail!("meson setup failed: {s}"),
        Err(e) => {
            fs::write(
                out.join("README.md"),
                format!("meson not available ({e}). Install meson/ninja/llvm per Mesa KosmicKrisp docs, then re-run.\n"),
            )?;
            bail!("meson not available: {e}");
        }
    }
}

fn build_mvk() -> Result<()> {
    let major = os_major();
    if major >= 26 {
        bail!("OS {major} must use KosmicKrisp only; refusing MoltenVK link");
    }
    let root = root();
    let out = root.join(".build/gfx/moltenvk");
    fs::create_dir_all(&out)?;
    fs::write(
        out.join("README.md"),
        "# MoltenVK\n\nFor Apple OS &lt; 26 only. Install via LunarG Vulkan SDK or brew, then copy ICD JSON into `.build/gfx/moltenvk/`.\n\nNever link MoltenVK into an OS 26+ artifact.\n",
    )?;
    fs::write(out.join("SELECTED"), "moltenvk\n")?;
    println!("MoltenVK staging OK → {}", out.display());
    Ok(())
}
