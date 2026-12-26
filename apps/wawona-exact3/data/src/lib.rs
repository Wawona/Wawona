//! Wawona Exact chrome data source. Machines catalog + fuzzy search for
//! Contract resources (`machineProfiles`, `machineSearchHits`, …).

#![deny(missing_docs)]

mod catalog;
mod fuzzy;
mod profiles;
use catalog::Catalog;

use exact_data_seam::{DataError, DataSource, Value};

use profiles::ChromeMachine;

/// The app's data source (seeded Machines catalog).
#[derive(Default)]
pub struct Wawona {
    profiles: Option<Catalog>,
}

// Build scripts also query this source. Only a running macOS bundle may
// read the user's catalog, so a bake never embeds personal profiles.
fn catalog_path() -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "macos")
        || !std::env::current_exe()
            .ok()?
            .ends_with("Contents/MacOS/Wawona")
    {
        return None;
    }
    Some(
        std::path::PathBuf::from(std::env::var_os("HOME")?)
            .join("Library/Application Support/com.aspauldingcode.wawona.exact/machines.json"),
    )
}

fn with_profiles(
    source: &mut Wawona,
    write: bool,
    f: impl FnOnce(&mut Catalog) -> Result<Value, DataError>,
) -> Result<Value, DataError> {
    if source.profiles.is_none() {
        source.profiles = Some(match catalog_path() {
            Some(path) if path.exists() => {
                let bytes =
                    std::fs::read(path).map_err(|e| DataError::BadArguments(e.to_string()))?;
                let mut c: Catalog = serde_json::from_slice(&bytes)
                    .or_else(|_| serde_json::from_slice(&bytes).map(Catalog::legacy))
                    .map_err(|e| DataError::BadArguments(e.to_string()))?;
                c.project();
                c
            }
            _ => Catalog::legacy(profiles::seed()),
        });
    }
    let rows = source.profiles.as_mut().expect("profiles seeded");
    if !write {
        return f(rows);
    }
    let mut updated = rows.clone();
    let result = f(&mut updated)?;
    if let Some(path) = catalog_path() {
        let save = || -> std::io::Result<()> {
            std::fs::create_dir_all(path.parent().unwrap())?;
            let temp = path.with_extension(format!("{}.tmp", std::process::id()));
            let mut options = std::fs::OpenOptions::new();
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let file = options.write(true).create_new(true).open(&temp)?;
            let outcome = serde_json::to_writer(&file, &updated)
                .map_err(std::io::Error::other)
                .and_then(|_| file.sync_all())
                .and_then(|_| std::fs::rename(&temp, path));
            if outcome.is_err() {
                let _ = std::fs::remove_file(temp);
            }
            outcome
        };
        save().map_err(|e| DataError::BadArguments(e.to_string()))?;
    }
    *rows = updated;
    Ok(result)
}

impl DataSource for Wawona {
    fn app_id(&self) -> &str {
        "com.aspauldingcode.wawona.exact"
    }

    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        match source {
            "checkProfile" => profiles::validate(args),
            "machineProfiles" => with_profiles(self, false, |p| Ok(profiles::list_value(&p.rows))),
            "machineSearchHits" => {
                let query = args.first().and_then(Value::as_str).unwrap_or("");
                with_profiles(self, false, |p| Ok(fuzzy::search_hits(&p.rows, query)))
            }
            "matchNameHighlights" => {
                let query = args.first().and_then(Value::as_str).unwrap_or("");
                with_profiles(self, false, |p| Ok(fuzzy::name_highlights(&p.rows, query)))
            }
            "sidebarSnapshot" => with_profiles(self, false, |p| p.sidebar(args)),
            "organize" => with_profiles(self, true, |p| p.organize(args)),
            "machineTags" => with_profiles(self, false, |p| Ok(p.values())),
            "machineProfilePut" | "machineProfileDelete" | "machineProfilePatch" | "tagChange" => {
                with_profiles(self, true, |p| p.change(source, args))
            }
            other => Err(DataError::UnknownSource(other.into())),
        }
    }
}
