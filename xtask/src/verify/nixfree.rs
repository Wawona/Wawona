//! Nix-free product gates (Cargo/xtask authority).
//!
//! Distinguishes:
//! - The Rust `nix` crate (Unix APIs): allowed product dependency.
//! - NixPKGS / flake / `/nix/store` as a build authority: forbidden in product
//!   paths. Migration still keeps `flake.nix` and `dependencies/**/*.nix` until
//!   slices are fully GHCR + cargo; those trees are inventoried, not deleted here.

use super::{Check, Opts};
use crate::util::{cmd, output, read};
use anyhow::Result;
use regex::Regex;

/// Paths that may still mention Nix while the org migrates (CI floors, recipes).
fn allow_nix_mention(rel: &str) -> bool {
    rel == "flake.nix"
        || rel == "flake.lock"
        || rel.starts_with("dependencies/")
        || rel.starts_with("docs/")
        || rel.ends_with(".md")
        || rel.contains("nix-repo-floor")
        || rel.contains("nix.yml")
        || rel.ends_with(".nix")
        || rel.starts_with("xtask/src/verify/nixfree.rs")
        || rel.starts_with(".afk/")
        // Legacy optional container lab (peel to cargo xtask or deleted paths).
        || rel.contains("macos-container")
        || rel.starts_with("scripts/carplay/")
}

/// Product / host / CI entry surfaces that must not bake `/nix/store` or shell out to Nix.
fn product_surface(rel: &str) -> bool {
    rel.starts_with("Sources/")
        || rel.starts_with("Darwin/")
        || rel.starts_with("src/")
        || rel.starts_with("android/")
        || rel.starts_with("xtask/")
        || rel.starts_with("fastlane/")
        || rel.starts_with(".github/workflows/")
        || rel.starts_with("scripts/")
        || rel.ends_with(".xcconfig")
        || rel.ends_with(".pbxproj")
        || rel.ends_with(".kts")
        || rel.ends_with(".gradle")
}

/// Forbid absolute `/nix/store` paths in product surfaces (stale Xcode/Gradle glue).
pub fn no_nix_store(c: &mut Check, _: &Opts) -> Result<String> {
    let tracked =
        output(cmd("git").current_dir(&c.root).args(["ls-files", "--cached", "--others", "--exclude-standard"]))?;
    let store = Regex::new(r"/nix/store/[a-z0-9]{32}-")?;
    let mut scanned = 0usize;
    for rel in tracked.lines() {
        if !product_surface(rel) || allow_nix_mention(rel) || !c.root.join(rel).is_file() {
            continue;
        }
        let Ok(text) = read(c.root.join(rel)) else { continue };
        scanned += 1;
        for (i, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with('#') || code.starts_with("//") || code.starts_with("///") {
                continue;
            }
            if store.is_match(line) {
                c.fail(format!(
                    "{rel}:{}: /nix/store path in product surface (use .deps/ GHCR slices or platform SDK)",
                    i + 1
                ));
            }
        }
    }
    Ok(format!("{scanned} product files scanned for /nix/store"))
}

/// Forbid `nix develop` / `nix build` / `nix-shell` as the required entry for product tools.
pub fn no_nix_shell_entry(c: &mut Check, _: &Opts) -> Result<String> {
    let tracked =
        output(cmd("git").current_dir(&c.root).args(["ls-files", "--cached", "--others", "--exclude-standard"]))?;
    let call = Regex::new(r"(^|[^\w.-])(nix\s+(develop|build|shell|run)|nix-shell|nix-build)([^\w-]|$)")?;
    let mut scanned = 0usize;
    for rel in tracked.lines() {
        if allow_nix_mention(rel) || !c.root.join(rel).is_file() {
            continue;
        }
        // Product shell entry only. Prose (AGENTS.md, docs) updated in the same
        // migration as deleting flake; do not fail the gate on documentation yet.
        if !(rel.starts_with("scripts/") || rel.starts_with("fastlane/")) {
            continue;
        }
        let Ok(text) = read(c.root.join(rel)) else { continue };
        scanned += 1;
        for (i, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with('#') && !rel.ends_with(".sh") {
                continue;
            }
            if call.is_match(line) {
                c.fail(format!(
                    "{rel}:{}: Nix entrypoint in product script; use cargo xtask / rustup instead: {}",
                    i + 1,
                    code
                ));
            }
        }
    }
    Ok(format!("{scanned} scripts/fastlane files scanned for nix develop|build|shell"))
}
