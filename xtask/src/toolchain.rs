//! `toolchain.toml`: the SDK pins every build path agrees on.

use crate::util::{read, root};
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Toolchain {
    pub android: Android,
    pub appimagetool: AppImageTool,
    pub wlcs: Wlcs,
    #[serde(default)]
    pub wlcs_preview: Option<WlcsPreview>,
}

/// The pinned WLCS release tarball.
#[derive(Deserialize)]
pub struct Wlcs {
    pub version: String,
    pub sha256: String,
}

/// Immutable upstream WLCS development snapshot, never a floating branch.
#[derive(Deserialize)]
pub struct WlcsPreview {
    pub revision: String,
    pub sha256: String,
}

/// The pinned appimagetool release; `sha256` is keyed by Linux arch.
#[derive(Deserialize)]
pub struct AppImageTool {
    pub version: String,
    pub sha256: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct Android {
    pub compile_sdk: u32,
    pub target_sdk: u32,
    pub build_tools: String,
    pub ndk: String,
}

pub fn load() -> Result<Toolchain> {
    let p = root().join("toolchain.toml");
    toml::from_str(&read(&p)?).with_context(|| p.display().to_string())
}
