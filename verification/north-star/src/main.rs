use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let root = PathBuf::from(args.next().unwrap_or_else(|| ".".into()));
    let release = match args.next().as_deref() {
        None => None,
        Some("--release") => match args.next() {
            Some(v) if args.next().is_none() => Some(v),
            _ => {
                eprintln!("usage: north-star <repo-root> [--release <target>]");
                return ExitCode::FAILURE;
            }
        },
        _ => {
            eprintln!("usage: north-star <repo-root> [--release <target>]");
            return ExitCode::FAILURE;
        }
    };
    match wawona_north_star::validate(&root, release.as_deref()) {
        Ok(summary) => {
            println!("NORTH_STAR: OK ({summary})");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("NORTH_STAR: FAILED: {error}");
            ExitCode::FAILURE
        }
    }
}
