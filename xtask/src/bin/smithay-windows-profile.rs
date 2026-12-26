//! Compose the common and Windows portability source layers before product build.
use anyhow::{Context, Result};
use clap::Parser;
use std::path::Path;

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    args: xtask::windows_smithay_profile::WindowsProfileArgs,
}

fn main() -> Result<()> {
    let args = Cli::parse().args;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().context("workspace parent")?;
    let receipt = xtask::windows_smithay_profile::materialize(root, &args)?;
    println!("{}", serde_json::to_string_pretty(&receipt)?);
    Ok(())
}
