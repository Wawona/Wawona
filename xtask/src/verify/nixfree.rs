//! Wawona builds with Rust tooling only (`cargo xtask`): no Nix files, no
//! flake, no Nix commands, no `/nix/store` paths.
//!
//! The Rust `nix` crate (Unix APIs) is a normal product dependency and is
//! not what these checks look for.

use super::{Check, Opts};
use crate::util::{cmd, output, read};
use anyhow::Result;
use regex::Regex;

/// Files that may name Nix: the verify gates that forbid it, and prose
/// (history and migration notes).
fn allow_nix_mention(rel: &str) -> bool {
    rel.starts_with("xtask/src/verify/") || rel.ends_with(".md") || rel.starts_with(".afk/")
}

fn tracked(c: &Check) -> Result<Vec<String>> {
    let out =
        output(cmd("git").current_dir(&c.root).args(["ls-files", "--cached", "--others", "--exclude-standard"]))?;
    Ok(out.lines().filter(|rel| c.root.join(rel).is_file()).map(Into::into).collect())
}

fn is_comment(rel: &str, code: &str) -> bool {
    code.starts_with("//") || (code.starts_with('#') && !rel.ends_with(".sh") && !rel.ends_with(".yml"))
}

/// No `.nix` recipe, `flake.nix`, `flake.lock`, `.envrc` `use flake`, or
/// Nix CI action.
pub fn no_nix_files(c: &mut Check, _: &Opts) -> Result<String> {
    let files = tracked(c)?;
    for rel in &files {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if rel.ends_with(".nix") || name == "flake.lock" || name == "flake.nix" {
            c.fail(format!("{rel}: Nix file; Wawona builds with cargo xtask"));
        }
        if rel.starts_with(".github/actions/setup-nix") {
            c.fail(format!("{rel}: Nix CI action; use .github/actions/setup-xtask"));
        }
    }
    if let Ok(envrc) = read(c.root.join(".envrc")) {
        if envrc.lines().any(|l| l.trim_start().starts_with("use flake")) {
            c.fail(".envrc: `use flake`; the dev shell is rustup + cargo xtask");
        }
    }
    Ok(format!("{} files, none Nix", files.len()))
}

/// Forbid absolute `/nix/store` paths anywhere but prose.
pub fn no_nix_store(c: &mut Check, _: &Opts) -> Result<String> {
    let store = Regex::new(r"/nix/store/[a-z0-9]{32}-")?;
    let mut scanned = 0usize;
    for rel in tracked(c)? {
        if allow_nix_mention(&rel) {
            continue;
        }
        let Ok(text) = read(c.root.join(&rel)) else { continue };
        scanned += 1;
        for (i, line) in text.lines().enumerate() {
            if !is_comment(&rel, line.trim_start()) && store.is_match(line) {
                c.fail(format!("{rel}:{}: /nix/store path (use .deps/ slices or the platform SDK)", i + 1));
            }
        }
    }
    Ok(format!("{scanned} files scanned for /nix/store"))
}

/// Forbid Nix commands (`nix build|develop|run|shell|eval|flake|profile`,
/// `nix-shell`, `nix-build`, `nix-instantiate`, `nix-env`) in code,
/// scripts, and CI.
pub fn no_nix_shell_entry(c: &mut Check, _: &Opts) -> Result<String> {
    let call = Regex::new(
        r#"(^|[^\w.-])(nix\s+(develop|build|shell|run|eval|flake|profile|store|copy|path-info)|nix-shell|nix-build|nix-instantiate|nix-env|"nix"\s*\))([^\w-]|$)"#,
    )?;
    let mut scanned = 0usize;
    for rel in tracked(c)? {
        if allow_nix_mention(&rel) {
            continue;
        }
        let Ok(text) = read(c.root.join(&rel)) else { continue };
        scanned += 1;
        for (i, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if !is_comment(&rel, code) && call.is_match(line) {
                c.fail(format!("{rel}:{}: Nix command; use cargo xtask / rustup instead: {code}", i + 1));
            }
        }
    }
    Ok(format!("{scanned} files scanned for Nix commands"))
}
