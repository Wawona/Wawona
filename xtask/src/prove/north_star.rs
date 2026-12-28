//! Fail-closed retention of accepted North Star requirements.
//! The primitive is modeled by Job.retention_admits in verification/bend/job.bend.
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn retention_admits(required: bool, unchanged: bool) -> bool {
    !required || unchanged
}

/// A candidate may add requirements, but may not delete or rewrite an accepted
/// requirement by editing its lock in the same change.
pub(super) fn retained(
    baseline: &BTreeMap<String, String>,
    candidate: &BTreeMap<String, String>,
) -> Result<(), String> {
    let violations: Vec<_> = baseline
        .iter()
        .filter(|(key, value)| !retention_admits(true, candidate.get(*key) == Some(*value)))
        .map(|(key, _)| format!("missing or changed: {key}"))
        .collect();
    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations.join("; "))
    }
}

pub(super) fn parse_lock(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut entries = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(name), Some(hash), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("invalid law-lock row: {line}"));
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("invalid SHA256 for law {name}"));
        }
        if entries.insert(name.to_owned(), hash.to_owned()).is_some() {
            return Err(format!("duplicate law {name}"));
        }
    }
    if entries.is_empty() {
        return Err("law lock is empty".into());
    }
    Ok(entries)
}

/// Record identities and alias membership, not an incidental count of hosts.
/// Existing statuses can evolve, but removing a platform or its scope fails.
pub(super) fn platforms(text: &str) -> Result<BTreeMap<String, String>, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let targets = v.get("targets").and_then(|v| v.as_array()).ok_or("missing targets")?;
    let aliases = v.get("aliases").and_then(|v| v.as_object()).ok_or("missing aliases")?;
    let mut result = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for target in targets {
        let id = target.get("id").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).ok_or("target missing id")?;
        if !ids.insert(id.to_owned()) {
            return Err(format!("duplicate target {id}"));
        }
        result.insert(format!("target:{id}"), "present".into());
    }
    let mut all = BTreeSet::new();
    for (alias, members) in aliases {
        let members = members.as_array().ok_or_else(|| format!("invalid alias {alias}"))?;
        let mut seen = BTreeSet::new();
        result.insert(format!("alias:{alias}"), "present".into());
        for member in members {
            let id = member.as_str().ok_or_else(|| format!("invalid member of {alias}"))?;
            if !seen.insert(id.to_owned()) {
                return Err(format!("duplicate {id} in {alias}"));
            }
            if alias != "SHARED_CORE" && !ids.contains(id) {
                return Err(format!("{alias} names unknown platform {id}"));
            }
            result.insert(format!("member:{alias}:{id}"), "present".into());
        }
        if alias == "ALL_TARGETS" {
            all = seen;
        }
    }
    if ids.is_empty() || ids != all {
        return Err("ALL_TARGETS does not exactly cover platform identities".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn north_star_platform_inventory_refuses_missing_and_unknown_targets() {
        let old = r#"{"targets":[{"id":"ios"},{"id":"linux"}],"aliases":{"ALL_TARGETS":["ios","linux"],"EXACT_HOSTS":["ios"],"SHARED_CORE":["rust"]}}"#;
        let dropped = r#"{"targets":[{"id":"ios"}],"aliases":{"ALL_TARGETS":["ios"],"EXACT_HOSTS":["ios"],"SHARED_CORE":["rust"]}}"#;
        let bad_alias =
            r#"{"targets":[{"id":"ios"},{"id":"linux"}],"aliases":{"ALL_TARGETS":["ios"],"EXACT_HOSTS":["windows"]}}"#;
        let old = platforms(old).unwrap();
        let new = platforms(dropped).unwrap();
        assert!(retained(&old, &new).is_err());
        assert!(platforms(bad_alias).is_err());
        assert!(retained(&old, &old).is_ok());
    }

    #[test]
    fn retention_truth_table_matches_bend_laws() {
        for (required, unchanged, expected) in
            [(false, false, true), (false, true, true), (true, false, false), (true, true, true)]
        {
            assert_eq!(retention_admits(required, unchanged), expected);
        }
    }

    #[test]
    fn adding_is_allowed_but_deleting_or_rewriting_existing_laws_fails() {
        let old = BTreeMap::from([("a".into(), "1".into()), ("b".into(), "2".into())]);
        let mut next = old.clone();
        next.insert("c".into(), "3".into());
        assert!(retained(&old, &next).is_ok());
        next.remove("a");
        assert!(retained(&old, &next).is_err());
        next.insert("a".into(), "different".into());
        assert!(retained(&old, &next).is_err());
        assert!(retained(&old, &old).is_ok());
    }

    #[test]
    fn lock_rejects_ambiguous_and_empty_inventory() {
        let hash = "a".repeat(64);
        assert!(parse_lock(&format!("a {hash}\n")).is_ok());
        assert!(parse_lock(&format!("a {hash}\na {hash}\n")).is_err());
        assert!(parse_lock("a invalid\n").is_err());
        assert!(parse_lock("# only comments\n").is_err());
    }
}
