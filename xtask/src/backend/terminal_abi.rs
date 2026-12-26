//! Immutable legacy ABI source closure shared by native backend slices.
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

// Shared source closure from verified Android #261; no retired terminal engine
// or Waypipe graph is brought back. The committed ABI symlinks still exist.
pub(super) fn ensure(root: &Path) -> Result<()> {
    const REV: &str = "607f3f12acdc910726e4d852207d034510207cd7";
    const FILES: &[(&str, &str)] = &[
        ("cell.rs", "c62b19123d2dd237751a6e486954619557e77ba007a3f35a89be15e0b1fbbb1a"),
        ("ffi_surface.rs", "81d927ee9bca068ce8cfcc5e7f652bd1670f852d605504820bb8fb567f245267"),
    ];
    let out = root.join(".deps/src/terminal/src");
    fs::create_dir_all(&out)?;
    for (file, expected) in FILES {
        let path = out.join(file);
        if path.exists() {
            if format!("{:x}", Sha256::digest(&fs::read(&path)?)) != *expected {
                bail!("{} is not pinned ABI source at Terminal {REV}", path.display());
            }
            continue;
        }
        let url = format!("https://raw.githubusercontent.com/Wawona/Terminal/{REV}/src/{file}");
        // Immutable public source can hit transient CDN 5xx. Retry only the
        // same pinned URL, never relax its content checksum or swap revisions.
        let mut attempts = 0;
        let bytes = loop {
            attempts += 1;
            match ureq::get(&url).call() {
                Ok(response) => break response.into_body().read_to_vec()?,
                Err(ureq::Error::StatusCode(code)) if (code == 429 || code >= 500) && attempts < 3 => {
                    eprintln!("Temporary Terminal ABI HTTP {code}; retry {attempts}/2");
                    std::thread::sleep(std::time::Duration::from_secs(2 * attempts));
                }
                Err(error) => return Err(error).with_context(|| format!("GET {url}")),
            }
        };
        if format!("{:x}", Sha256::digest(&bytes)) != *expected {
            bail!("ABI source checksum mismatch for {url}");
        }
        fs::write(&path, bytes)?;
    }
    Ok(())
}

