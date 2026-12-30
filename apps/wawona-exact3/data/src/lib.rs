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

fn load_catalog_from_path(path: &std::path::Path) -> Result<Catalog, DataError> {
    let bytes = std::fs::read(path).map_err(|e| DataError::BadArguments(e.to_string()))?;
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(DataError::BadArguments(
            "catalog file is empty; refusing to silently reseed".into(),
        ));
    }
    let mut c: Catalog = serde_json::from_slice(&bytes)
        .or_else(|_| Catalog::from_v2_bytes(&bytes))
        .map_err(|e| DataError::BadArguments(e.to_string()))?;
    c.project();
    Ok(c)
}

fn with_profiles(
    source: &mut Wawona,
    write: bool,
    f: impl FnOnce(&mut Catalog) -> Result<Value, DataError>,
) -> Result<Value, DataError> {
    if source.profiles.is_none() {
        source.profiles = Some(match catalog_path() {
            Some(path) if path.exists() => load_catalog_from_path(&path)?,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_corrupt_and_empty_catalog_files_without_reseeding() {
        let dir = std::env::temp_dir().join(format!("wawona_028_corrupt_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        let corrupt = dir.join("corrupt.json");
        std::fs::write(&corrupt, b"{broken").unwrap();
        assert!(load_catalog_from_path(&corrupt).is_err());
        assert_eq!(std::fs::read(&corrupt).unwrap(), b"{broken");

        let empty = dir.join("empty.json");
        std::fs::write(&empty, b"   \n\t").unwrap();
        assert!(load_catalog_from_path(&empty).is_err());
        assert_eq!(std::fs::read(&empty).unwrap(), b"   \n\t");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_existing_v3_and_migrates_archived_v2_from_disk() {
        let dir = std::env::temp_dir().join(format!("wawona_028_load_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        let v2_path = dir.join("v2.json");
        let v2 = r#"{
            "version": 1,
            "profiles": [
                {"id": "apple-container", "name": "Apple · Container", "subtitle": "bridge", "kind": "REMOTE", "scope": "CONTAINER", "summary": "Test ✓", "icon": "symbol:shippingbox", "thumbnail": "assets/thumbs/vm.png", "running": true, "pinned": true, "tag": "Local"}
            ],
            "tags": [{"id": "tag-1", "name": "Local", "color": "Gray"}],
            "nextTag": 1
        }"#;
        std::fs::write(&v2_path, v2).unwrap();
        let migrated = load_catalog_from_path(&v2_path).expect("v2 loads and migrates");
        assert_eq!(migrated.rows.len(), 1);
        assert!(!migrated.rows[0].running);
        assert_eq!(migrated.rows[0].name, "Apple · Container");

        let v3_path = dir.join("v3.json");
        let v3_bytes = serde_json::to_vec(&migrated).unwrap();
        std::fs::write(&v3_path, &v3_bytes).unwrap();
        let reloaded = load_catalog_from_path(&v3_path).expect("v3 reloads unchanged");
        assert_eq!(reloaded.rows.len(), 1);
        assert_eq!(reloaded.rows[0].id, "apple-container");
        assert_eq!(reloaded.rows[0].scope, "CONTAINER");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
