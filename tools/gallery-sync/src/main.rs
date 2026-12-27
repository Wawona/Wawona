use std::{env, path::Path};
use wawona_gallery_sync::*;

fn run(args: &[String]) -> Result<()> {
    match args {
        [command] if command == "live-read" => live::run_from_env()?,
        [command] if command == "sync-reactions" => reactions::run_from_env()?,
        [command] if command == "seen-recent" => seen::run_from_env()?,
        [command, root] if command == "check" => {
            let root = Path::new(root);
            let manifest = read_json(&root.join("manifest-v1.json"))?;
            validate_archive(root, &manifest)?;
            println!("gallery archive validated");
        }
        [command, old, new] if command == "transition" => {
            validate_transition(&read_json(Path::new(old))?, &read_json(Path::new(new))?)?;
            println!("gallery review transition validated");
        }
        [command, input, output_dir] if command == "sanitize" => {
            let (asset, png) = sanitize(&read_bounded(Path::new(input), MAX_IMAGE_BYTES)?)?;
            // output_dir must be private staging, not the public repository.
            let dest = Path::new(output_dir).join(format!("{}.png", asset.sha256));
            write_idempotent(&dest, &png, MAX_IMAGE_BYTES)?;
            println!("{}", serde_json::to_string(&asset).map_err(|_| "serialize asset")?);
        }
        [command, cfg, input, prior, output] if command == "dry-run" => {
            let config = read_json(Path::new(cfg))?;
            let fixture = read_json(Path::new(input))?;
            let inventory = scan(&config, &fixture)?;
            let previous = if prior == "-" { None } else { Some(read_json(Path::new(prior))?) };
            let report = plan(&inventory, previous.as_ref())?;
            let json = serde_json::to_vec_pretty(&inventory).map_err(|_| "serialize inventory")?;
            write_idempotent(Path::new(output), &json, MAX_JSON_BYTES)?;
            println!("{}", serde_json::to_string(&report).map_err(|_| "serialize report")?);
        }
        _ => return Err("usage: live-read (private env only) | check ARCHIVE | transition PREVIOUS NEXT | sanitize INPUT PRIVATE_DIR | dry-run CONFIG PAGES PRIOR_OR_DASH PRIVATE_OUTPUT"),
    }
    Ok(())
}

fn main() {
    if let Err(error) = run(&env::args().skip(1).collect::<Vec<_>>()) {
        // Errors are constant strings; no raw message, input path or URL.
        eprintln!("gallery-sync: {error}");
        std::process::exit(1);
    }
}
