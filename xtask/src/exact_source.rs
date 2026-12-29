//! Immutable Exact 3 product/framework admission shared by CI and the macOS tip.
//! A host-only branch with no product handoff cannot claim a product build.

use crate::util::{cmd, output, read, root, run};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::Path;

const HANDOFF: &str = "exact3-integration.toml";
const PRODUCT: &str = "apps/wawona-exact3";
const EXACT_REPO: &str = "https://github.com/Wawona/exact.git";

#[derive(Deserialize)]
struct Handoff {
    framework: Framework,
    product_handoff: Product,
}
#[derive(Deserialize)]
struct Framework {
    repo: String,
    pinned_commit: String,
}
#[derive(Deserialize)]
struct Product {
    path: String,
    contract: String,
    manifest: String,
    native_module: String,
}

pub(crate) struct ExactSource {
    pub pin: String,
    pub product_tree: String,
    pub product_head: String,
}

fn parse(raw: &str) -> Result<Handoff> {
    let h: Handoff = toml::from_str(raw).context("parse Exact 3 integration manifest")?;
    if h.framework.repo != EXACT_REPO {
        bail!("framework repository is not the Wawona Exact fork");
    }
    let pin = &h.framework.pinned_commit;
    if pin.len() != 40 || !pin.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        bail!("Exact framework pin must be a full, lowercase immutable commit SHA");
    }
    if h.product_handoff.path != PRODUCT
        || h.product_handoff.contract != format!("{PRODUCT}/app.contract")
        || h.product_handoff.manifest != format!("{PRODUCT}/app.json")
        || h.product_handoff.native_module != format!("{PRODUCT}/modules/wawona-present")
    {
        bail!("manifest does not identify the canonical Wawona Exact 3 product and native module");
    }
    Ok(h)
}

impl ExactSource {
    pub(crate) fn present(root: &Path) -> bool {
        root.join(HANDOFF).is_file()
    }

    pub(crate) fn load(root: &Path) -> Result<Self> {
        let path = root.join(HANDOFF);
        let raw = read(&path).context("Exact 3 product handoff is absent: integrate the committed product and pinned framework first; do not fetch moving Exact master or use Exact 2")?;
        let h = parse(&raw)?;
        let canonical_root = root.canonicalize()?;
        for rel in [
            HANDOFF,
            &h.product_handoff.contract,
            &h.product_handoff.manifest,
            &format!("{}/module.contract", h.product_handoff.native_module),
        ] {
            let file = root.join(rel);
            if !file.is_file() || !file.canonicalize()?.starts_with(&canonical_root) {
                bail!("missing or external Exact source: {}", file.display());
            }
            run(cmd("git")
                .current_dir(root)
                .args(["ls-files", "--error-unmatch", "--", rel])
                .stdout(std::process::Stdio::null()))?;
        }
        run(cmd("git").current_dir(root).args(["diff", "--quiet", "HEAD", "--"]))
            .context("tracked Wawona product/core source is dirty")?;
        let product_head = output(cmd("git").current_dir(root).args(["rev-parse", "HEAD"]))?;
        let tree_spec = format!("{product_head}:{PRODUCT}");
        let product_tree = output(cmd("git").current_dir(root).args(["rev-parse", &tree_spec]))?;
        // Inspect the immutable tree, not ignored worktree output directories.
        // Git-tracked links could escape the staged product and silently
        // substitute a workstation source, so refuse them before archiving.
        let listing = output(cmd("git").current_dir(root).args(["ls-tree", "-r", &product_tree]))?;
        if listing.lines().any(|line| line.starts_with("120000 ") || line.starts_with("160000 ")) {
            bail!("Exact product tree contains symlinks or external submodules");
        }
        let untracked =
            output(cmd("git").current_dir(root).args(["ls-files", "--others", "--exclude-standard", "--", PRODUCT]))?;
        if !untracked.is_empty() {
            bail!("untracked Exact product source: {untracked}");
        }
        Ok(Self { pin: h.framework.pinned_commit, product_tree, product_head })
    }

    pub(crate) fn check_framework(&self, exact: &Path) -> Result<()> {
        let head = output(cmd("git").current_dir(exact).args(["rev-parse", "HEAD"]))?;
        if head != self.pin {
            bail!("Exact framework HEAD {head} differs from pinned {}", self.pin);
        }
        run(cmd("git").current_dir(exact).args(["diff", "--quiet", "HEAD", "--"]))
            .context("tracked Exact framework source is dirty")?;
        if !exact.join("cli/Cargo.toml").is_file() || !exact.join("host/macos/src/build.rs").is_file() {
            bail!("pinned framework is missing the Exact 3 native macOS builder");
        }
        Ok(())
    }
}

pub(crate) fn print_pin() -> Result<()> {
    let source = ExactSource::load(&root())?;
    println!("{}", source.pin);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const MANIFEST: &str = r#"
[framework]
repo = "https://github.com/Wawona/exact.git"
pinned_commit = "0123456789abcdef0123456789abcdef01234567"
[product_handoff]
path = "apps/wawona-exact3"
contract = "apps/wawona-exact3/app.contract"
manifest = "apps/wawona-exact3/app.json"
native_module = "apps/wawona-exact3/modules/wawona-present"
"#;
    #[test]
    fn rejects_short_pin_wrong_repository_and_wrong_product() {
        assert!(parse(MANIFEST).is_ok());
        for (old, new) in [
            ("0123456789abcdef0123456789abcdef01234567", "main"),
            ("https://github.com/Wawona/exact.git", "https://other.invalid/exact.git"),
            ("apps/wawona-exact3", "exact/apps/wawona"),
            ("apps/wawona-exact3/app.contract", "../other/app.contract"),
        ] {
            assert!(parse(&MANIFEST.replace(old, new)).is_err());
        }
    }
    #[test]
    fn absent_product_refuses_before_framework_or_build() {
        let root = std::env::temp_dir().join(format!("wawona-no-source-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let error = ExactSource::load(&root).err().expect("missing product must be refused");
        assert!(error.to_string().contains("Exact 3 product handoff is absent"));
        std::fs::remove_dir(root).unwrap();
    }

    /// Native build still needs its own actual package/proof gates. This
    /// acceptance test validates an explicitly supplied *real* checkout pair
    /// without requiring either repository to have landed in this base branch.
    #[test]
    #[ignore = "requires two explicitly supplied immutable actual checkouts"]
    fn admits_actual_product_and_framework_checkout_pair() {
        let product = std::path::PathBuf::from(std::env::var_os("WAWONA_EXACT_ADMISSION_PRODUCT").unwrap());
        let framework = std::path::PathBuf::from(std::env::var_os("WAWONA_EXACT_ADMISSION_FRAMEWORK").unwrap());
        let source = ExactSource::load(&product).unwrap();
        source.check_framework(&framework).unwrap();
        assert!(source.check_framework(&product).is_err(), "wrong checkout accepted");
        // Confirm the committed product tree is archiveable without an old
        // Exact apps/wawona copy or untracked product substitute.
        let archive = std::process::Command::new("git")
            .current_dir(product)
            .args(["archive", "--format=tar", &source.product_tree])
            .output()
            .unwrap();
        assert!(archive.status.success());
        let names: Vec<_> = tar::Archive::new(archive.stdout.as_slice())
            .entries()
            .unwrap()
            .map(|entry| entry.unwrap().path().unwrap().into_owned())
            .collect();
        for name in ["app.contract", "app.json", "modules/wawona-present/module.contract"] {
            assert!(names.contains(&std::path::PathBuf::from(name)), "missing {name}");
        }
        println!("admitted product={} tree={} framework={}", source.product_head, source.product_tree, source.pin);
    }
}
