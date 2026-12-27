//! Build-local migration diagnostics: preserve historical raw load names.
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(super) fn diagnostic_paths(repo: &Path) -> (PathBuf, PathBuf) {
    // Host-specific observations contain raw install/load names; they are
    // generated build evidence, not source or portable artifact metadata.
    let dir = repo.join("target/deps-migration/macosx");
    (dir.join("inventory.json"), dir.join("graph.json"))
}

fn nix_store_pname(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/nix/store/")?;
    let (hash, after_hash) = rest.split_once('-')?;
    if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
        return None;
    }
    let name = after_hash.split('/').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

pub(super) fn migration_graph(raw: &str) -> Result<Value> {
    let doc: Value = serde_json::from_str(raw)?;
    let artifacts = doc.get("artifacts").and_then(Value::as_array).context("inventory artifacts array")?;
    let mut packages: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut replacement: BTreeMap<String, String> = BTreeMap::new();
    for row in artifacts {
        let artifact = row
            .get("artifact")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .context("inventory artifact path")?;
        let install = row.get("install_name").and_then(Value::as_str).unwrap_or("");
        let ports = row.get("ports_replacement").and_then(Value::as_str).unwrap_or("pending");
        let mut keys = BTreeSet::new();
        if let Some(p) = nix_store_pname(install) {
            keys.insert(p);
        }
        if let Some(loads) = row.get("nix_store_loads").and_then(Value::as_array) {
            for load in loads {
                if let Some(s) = load.as_str() {
                    if let Some(p) = nix_store_pname(s) {
                        keys.insert(p);
                    }
                }
            }
        }
        for key in keys {
            packages.entry(key.clone()).or_default().insert(artifact.to_string());
            replacement.entry(key).or_insert_with(|| ports.to_string());
        }
    }
    let nodes: Vec<Value> = packages
        .iter()
        .map(|(pkg, arts)| {
            json!({
                "package": pkg,
                "artifact_count": arts.len(),
                "ports_replacement": replacement.get(pkg).cloned().unwrap_or_else(|| "pending".into()),
                "artifacts": arts.iter().collect::<Vec<_>>(),
            })
        })
        .collect();
    let authoritative =
        nodes.iter().filter(|n| n.get("ports_replacement").and_then(Value::as_str) != Some("pending")).count();
    Ok(json!({
        "generated": "macosx",
        "inventory_count": artifacts.len(),
        "authoritative_package_count": packages.len(),
        "packages_with_ports_replacement": authoritative,
        "note": "Historical install/load-name inspection; never mutate a running slice.",
        "packages": nodes,
    }))
}

#[cfg(test)]
mod migration_graph_tests {
    use super::{diagnostic_paths, migration_graph, nix_store_pname};
    use serde_json::json;
    use std::path::Path;

    #[test]
    fn diagnostic_paths_share_the_ignored_build_tree() {
        let root = Path::new("/checkout");
        let (inventory, graph) = diagnostic_paths(root);
        assert_eq!(inventory, root.join("target/deps-migration/macosx/inventory.json"));
        assert_eq!(graph, root.join("target/deps-migration/macosx/graph.json"));
    }

    #[test]
    fn raw_historical_install_and_load_names_group_without_mutating_evidence() {
        let first = format!("/nix/store/{}-lib-alpha-1/lib/a.dylib", "a".repeat(32));
        let another = format!("/nix/store/{}-lib-beta-2/lib/b.dylib", "b".repeat(32));
        let raw = json!({"artifacts": [
            {"artifact":"a.dylib","install_name":first,"nix_store_loads":[first,another],
                "ports_replacement":"Ports staging"},
            {"artifact":"b.dylib","install_name":"@rpath/b.dylib","nix_store_loads":[another]},
            {"artifact":"c.dylib","install_name":"/usr/lib/libSystem.B.dylib","nix_store_loads":[]}
        ]})
        .to_string();
        let graph = migration_graph(&raw).unwrap();
        assert_eq!(graph["inventory_count"], 3);
        assert_eq!(graph["authoritative_package_count"], 2);
        assert_eq!(graph["packages"][0]["package"], "lib-alpha-1");
        assert_eq!(graph["packages"][0]["artifact_count"], 1);
        assert_eq!(graph["packages"][1]["package"], "lib-beta-2");
        assert_eq!(graph["packages"][1]["artifact_count"], 2);
        assert_eq!(graph["packages"][1]["artifacts"], json!(["a.dylib", "b.dylib"]));
        assert_eq!(graph["packages_with_ports_replacement"], 2);
        assert!(raw.contains(&first) && raw.contains(&another));
    }

    #[test]
    fn invalid_inventory_and_non_store_paths_are_not_authoritative() {
        for raw in ["not json", "{}", r#"{"artifacts":{}}"#, r#"{"artifacts":[{}]}"#] {
            assert!(migration_graph(raw).is_err(), "{raw}");
        }
        assert!(nix_store_pname("/nix/store/short-invalid/lib/x").is_none());
        assert!(nix_store_pname("/usr/lib/libSystem.B.dylib").is_none());
        assert!(nix_store_pname("lib-alpha-1/lib/a.dylib").is_none());
        assert!(nix_store_pname(&format!("/nix/store/{}-/lib/x", "a".repeat(32))).is_none());
    }
}
