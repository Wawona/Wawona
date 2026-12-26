//! Portable dependency bootstrap, independent of the native-product xtask CLI.
use anyhow::{Context, Result};
use clap::Parser;
use std::path::Path;

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    args: xtask::source_patches::SourcePatchArgs,
}

fn main() -> Result<()> {
    let args = Cli::parse().args;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().context("workspace parent")?;
    let receipt = xtask::source_patches::materialize(root, &args)?;
    println!("{}", serde_json::to_string_pretty(&receipt)?);
    Ok(())
}
