//! Fail-closed North Star evidence verification. No host capability is inferred.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path},
};

type Result<T> = std::result::Result<T, String>;
const POLICY: &str = "docs/compliance/north-star-policy.json";
const EVIDENCE: &str = "docs/compliance/north-star-evidence.json";
const PIN_FIELDS: &[&str] = &["wawona_sha", "exact_sha", "device", "os", "arch", "sdk"];
const REQUIRED_GATES: &[&str] = &[
    "contract",
    "native_host_build",
    "product_build",
    "launch",
    "native_interaction",
    "native_visual_review",
    "platform_conventions",
    "native_ui_components",
    "native_ux_workflows",
    "exact_demo_matrix",
    "real_client_pixels",
    "native_window_lifecycle",
    "input_and_accessibility",
    "graphics_cpu",
    "graphics_gpu",
    "protocol_advertisement",
    "protocol_behavior",
    "security_and_distribution",
    "performance",
    "reproducible_release",
    "cross_target_regression",
];

fn read_json(root: &Path, name: &str) -> Result<Value> {
    let bytes = fs::read(root.join(name)).map_err(|e| format!("{name}: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{name}: {e}"))
}

fn require(ok: bool, why: impl Into<String>) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(why.into())
    }
}

fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("missing/empty {key}"))
}

fn set(v: &Value) -> Result<BTreeSet<&str>> {
    let arr = v.as_array().ok_or("expected array")?;
    let mut out = BTreeSet::new();
    for s in arr {
        let id = s
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("expected nonempty string")?;
        require(out.insert(id), format!("duplicate {id}"))?;
    }
    Ok(out)
}

fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn pins(v: &Value) -> Result<()> {
    for k in PIN_FIELDS {
        let s = string(v, k)?;
        if k.ends_with("_sha") {
            require(hex(s, 40), format!("{k} must be a full commit SHA"))?;
        }
    }
    Ok(())
}

fn catalog(text: &str) -> Result<BTreeMap<&str, &str>> {
    let mut result = BTreeMap::new();
    for row in text.lines().filter(|r| r.starts_with("| `")) {
        let mut columns = row.split('|').skip(1);
        let name = columns
            .next()
            .ok_or("missing protocol name")?
            .trim()
            .trim_matches('`');
        let version = columns.next().ok_or("missing protocol version")?.trim();
        require(
            !name.is_empty() && !version.is_empty(),
            "empty protocol catalog field",
        )?;
        require(
            result.insert(name, version).is_none(),
            format!("duplicate catalog protocol {name}"),
        )?;
    }
    require(!result.is_empty(), "empty protocol registry")?;
    Ok(result)
}

fn artifact(root: &Path, v: &Value) -> Result<()> {
    let rel = Path::new(string(v, "path")?);
    require(
        rel.starts_with("docs/evidence")
            && rel.components().all(|c| matches!(c, Component::Normal(_))),
        "artifact must be a relative file under docs/evidence without traversal",
    )?;
    let expected = string(v, "sha256")?;
    require(hex(expected, 64), "artifact SHA-256 must be lowercase hex")?;
    let base = root
        .join("docs/evidence")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    require(
        base.starts_with(root.canonicalize().map_err(|e| e.to_string())?),
        "evidence directory escaped repository",
    )?;
    let path = root
        .join(rel)
        .canonicalize()
        .map_err(|e| format!("{}: {e}", rel.display()))?;
    require(
        path.starts_with(base),
        "artifact escaped docs/evidence through symlink",
    )?;
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", rel.display()))?;
    require(!bytes.is_empty(), "empty evidence artifact")?;
    require(
        format!("{:x}", Sha256::digest(&bytes)) == expected,
        format!("artifact digest mismatch: {}", rel.display()),
    )
}

fn immutable_source(url: &str) -> bool {
    let Some(path) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() < 4 || parts[0].is_empty() || parts[1].is_empty() {
        return false;
    }
    match parts[2] {
        "commit" | "blob" => hex(parts[3], 40),
        "actions" => {
            parts.len() >= 5
                && parts[3] == "runs"
                && !parts[4].is_empty()
                && parts[4].bytes().all(|b| b.is_ascii_digit())
        }
        _ => false,
    }
}

fn proof(root: &Path, v: &Value) -> Result<()> {
    pins(v)?;
    for k in ["command", "expected", "observed", "source_url"] {
        string(v, k)?;
    }
    require(
        immutable_source(string(v, "source_url")?),
        "source_url must identify an immutable GitHub commit/blob or Actions run",
    )?;
    require(
        v["exit_code"].as_i64() == Some(0),
        "claimed proof must have successful exit_code",
    )?;
    let artifacts = v["artifacts"].as_array().ok_or("missing proof artifacts")?;
    require(
        !artifacts.is_empty(),
        "claimed proof requires at least one artifact",
    )?;
    for a in artifacts {
        artifact(root, a)?;
    }
    Ok(())
}

/// Compare a hash-checked, machine-readable live registry capture to concrete evidence.
fn registry_receipt(root: &Path, claim: &Value, protocols: &BTreeMap<&str, &str>) -> Result<Value> {
    let receipt = &claim["registry_receipt"];
    artifact(root, receipt)?;
    let v = read_json(root, string(receipt, "path")?)?;
    for k in PIN_FIELDS.iter().copied().chain(["target", "profile"]) {
        require(
            v[k] == claim[k],
            format!("registry receipt {k} differs from claim"),
        )?;
    }
    let advertised = v["advertised"]
        .as_object()
        .ok_or("registry receipt missing advertised interface map")?;
    for (name, version) in advertised {
        let max = protocols
            .get(name.as_str())
            .ok_or_else(|| format!("unexpected advertised protocol {name}"))?
            .parse::<u64>()
            .map_err(|_| format!("unversioned catalog interface advertised: {name}"))?;
        let version = version
            .as_u64()
            .ok_or("registry advertisement version must be positive integer")?;
        require(
            version > 0 && version <= max,
            format!("{name}: unsupported advertised version {version}"),
        )?;
    }
    Ok(v)
}

const EXPERIENCE_GATES: &[&str] = &[
    "platform_conventions",
    "native_ui_components",
    "native_ux_workflows",
];

fn experience_review(claim: &Value) -> Result<()> {
    let review = &claim["design_review"];
    require(
        review["independent"].as_bool() == Some(true),
        "design review must be independent",
    )?;
    string(review, "reviewer")?;
    string(review, "guideline_snapshot")?;
    let refs = set(&review["references"])?;
    require(
        !refs.is_empty() && refs.iter().all(|url| url.starts_with("https://")),
        "design review requires platform reference URLs",
    )?;
    require(
        matches!(review["score"].as_u64(), Some(90..=100)),
        "design review score must be 90 through 100",
    )
}

fn demo_receipt(root: &Path, claim: &Value) -> Result<()> {
    let receipt = &claim["demo_receipt"];
    artifact(root, receipt)?;
    let v = read_json(root, string(receipt, "path")?)?;
    for k in PIN_FIELDS.iter().copied().chain(["target", "profile"]) {
        require(v[k] == claim[k], format!("demo receipt {k} differs from claim"))?;
    }
    require(
        immutable_source(string(&v, "catalog_source_url")?),
        "demo catalog source must be immutable",
    )?;
    string(&v, "discovery_command")?;
    let catalog = set(&v["catalog"])?;
    require(!catalog.is_empty(), "empty Exact demo catalog")?;
    let results = v["results"].as_object().ok_or("missing demo results")?;
    require(
        results.keys().map(String::as_str).collect::<BTreeSet<_>>() == catalog,
        "demo results do not cover the complete declared catalog",
    )?;
    for (id, result) in results {
        string(result, "command")?;
        string(result, "observed")?;
        artifact(root, &result["artifact"])?;
        match string(result, "status")? {
            "verified" => {
                require(result["exit_code"].as_i64() == Some(0), format!("{id}: demo failed"))?;
                match string(result, "visual_evidence")? {
                    "capture" => artifact(root, &result["capture"])?,
                    "nonvisual" => { string(result, "reason")?; }
                    _ => return Err(format!("{id}: missing visual evidence")),
                }
            }
            "unavailable" => {
                require(string(result, "limitation_source")?.starts_with("https://"), format!("{id}: missing limitation source"))?;
                require(result["negative_test_verified"].as_bool() == Some(true), format!("{id}: missing negative test"))?;
            }
            _ => return Err(format!("{id}: demo not verified")),
        }
    }
    Ok(())
}

fn release_gates(profile: &Value, gates: &BTreeSet<&str>) -> Result<()> {
    require(
        set(&profile["release_gates"])? == *gates,
        "profile silently omitted a release gate",
    )?;
    let conditional = set(&profile["conditional_gates"])?;
    let allowed: BTreeSet<&str> = match string(profile, "release_kind")? {
        "rootless" => ["graphics_gpu"].into_iter().collect(),
        "restricted_templates" => [
            "graphics_gpu",
            "graphics_cpu",
            "real_client_pixels",
            "protocol_behavior",
        ]
        .into_iter()
        .collect(),
        _ => return Err("invalid release_kind".into()),
    };
    require(
        conditional.is_subset(&allowed),
        "mandatory gate marked conditional",
    )
}

/// Validate scope, mappings, checked artifact bytes and any proposed release profiles.
/// An empty ledger passes structure only; the optional release target fails closed.
pub fn validate(root: &Path, release: Option<&str>) -> Result<String> {
    let platforms = read_json(root, "platforms.json")?;
    let policy = read_json(root, POLICY)?;
    let evidence = read_json(root, EVIDENCE)?;
    require(
        policy["schema"] == 1 && evidence["schema"] == 1 && policy["alias"] == "ALL_TARGETS",
        "unsupported schema/alias",
    )?;
    let ids = set(&platforms["aliases"]["ALL_TARGETS"])?;
    require(!ids.is_empty(), "empty ALL_TARGETS")?;
    let mut targets = BTreeSet::new();
    for v in platforms["targets"]
        .as_array()
        .ok_or("missing platform targets")?
    {
        require(targets.insert(string(v, "id")?), "duplicate platform id")?;
    }
    require(
        ids == targets,
        "platforms.json aliases disagree with target inventory",
    )?;
    let profiles = policy["profiles"].as_object().ok_or("missing profiles")?;
    require(
        profiles.keys().map(String::as_str).collect::<BTreeSet<_>>() == ids,
        "NORTH_STAR profiles must match ALL_TARGETS exactly",
    )?;
    let gates = set(&policy["gates"])?;
    require(
        gates == REQUIRED_GATES.iter().copied().collect(),
        "required gate list drifted",
    )?;
    for (id, p) in profiles {
        for k in ["native_ui", "input", "windows", "constraints"] {
            string(p, k).map_err(|e| format!("{id}: {e}"))?;
        }
        let references = set(&p["design_references"])?;
        require(
            !references.is_empty() && references.iter().all(|url| url.starts_with("https://")),
            format!("{id}: missing or invalid platform design references"),
        )?;
        let expected = if matches!(id.as_str(), "carplay" | "android_auto") {
            "restricted_templates"
        } else {
            "rootless"
        };
        require(
            string(p, "release_kind")? == expected,
            format!("{id}: invalid release kind"),
        )?;
        release_gates(p, &gates)?;
    }
    let registry =
        fs::read_to_string(root.join("docs/protocol-status.md")).map_err(|e| e.to_string())?;
    let protocols = catalog(&registry)?;
    let claims = evidence["claims"].as_array().ok_or("missing claims")?;
    let mut index = BTreeMap::new();
    for claim in claims {
        let target = string(claim, "target")?;
        let profile = string(claim, "profile")?;
        let subject = string(claim, "subject")?;
        let status = string(claim, "status")?;
        require(ids.contains(target), format!("unknown target {target}"))?;
        require(
            matches!(
                status,
                "verified" | "unavailable" | "partial" | "blocked" | "not_run" | "unknown"
            ),
            format!("unknown status {status}"),
        )?;
        require(
            index.insert((target, profile, subject), claim).is_none(),
            format!("duplicate claim {target}/{profile}/{subject}"),
        )?;
        string(claim, "note")?;
        let (is_protocol, protocol) = match subject.strip_prefix("protocol:") {
            Some(protocol) => {
                let version = protocols
                    .get(protocol)
                    .ok_or_else(|| format!("unknown protocol {protocol}"))?;
                require(
                    string(claim, "version")? == *version,
                    format!("{protocol}: claim must match catalog version"),
                )?;
                let mapping = string(claim, "mapping")?;
                require(
                    matches!(mapping, "native" | "adapted" | "unavailable" | "unknown"),
                    "invalid protocol mapping",
                )?;
                require(
                    status != "verified" || matches!(mapping, "native" | "adapted"),
                    "verified protocol requires native/adapted mapping",
                )?;
                require(
                    (status != "unavailable") || mapping == "unavailable",
                    "unavailable protocol must have unavailable mapping",
                )?;
                (true, protocol)
            }
            None => {
                require(gates.contains(subject), format!("unknown gate {subject}"))?;
                (false, "")
            }
        };
        if EXPERIENCE_GATES.contains(&subject) {
            require(status != "unavailable", "mandatory design dimension cannot be unavailable")?;
            if status == "verified" {
                experience_review(claim).map_err(|e| format!("{target}/{profile}/{subject}: {e}"))?;
            }
        }
        if subject == "exact_demo_matrix" {
            require(status != "unavailable", "complete demo matrix cannot be unavailable")?;
            if status == "verified" {
                demo_receipt(root, claim).map_err(|e| format!("{target}/{profile}/{subject}: {e}"))?;
            }
        }
        if status == "verified" || status == "unavailable" {
            proof(root, claim).map_err(|e| format!("{target}/{profile}/{subject}: {e}"))?;
            if is_protocol {
                require(
                    claim["advertisement_verified"].as_bool() == Some(true),
                    format!("{protocol}: no live registry advertisement check"),
                )?;
                if status == "verified" {
                    require(
                        claim["behavior_verified"].as_bool() == Some(true),
                        format!("{protocol}: registry alone is not behavior proof"),
                    )?;
                }
                let registry = registry_receipt(root, claim, &protocols)?;
                let version = registry["advertised"][protocol].as_u64();
                if status == "verified" {
                    require(
                        version.is_some() && claim["tested_version"].as_u64() == version,
                        format!("{protocol}: behavior does not match live advertised version"),
                    )?;
                } else {
                    require(
                        version.is_none(),
                        format!("{protocol}: unavailable interface is advertised"),
                    )?;
                }
            } else if subject == "protocol_advertisement" && status == "verified" {
                registry_receipt(root, claim, &protocols)?;
            }
            if status == "unavailable" {
                require(
                    string(claim, "limitation_source")?.starts_with("https://"),
                    "unavailable requires a limitation source",
                )?;
                require(
                    claim["negative_test_verified"].as_bool() == Some(true),
                    "unavailable requires tested refusal/non-advertisement",
                )?;
            }
        }
    }
    let releases = evidence["release_targets"]
        .as_array()
        .ok_or("missing release_targets")?;
    let mut seen = BTreeSet::new();
    for r in releases {
        let target = string(r, "target")?;
        let profile = string(r, "profile")?;
        require(ids.contains(target), "unknown release target")?;
        require(seen.insert((target, profile)), "duplicate release profile")?;
        pins(r)?;
        let p = &profiles[target];
        let conditional = set(&p["conditional_gates"])?;
        let check = |subject: &str, may_be_unavailable: bool| -> Result<()> {
            let c = index
                .get(&(target, profile, subject))
                .ok_or_else(|| format!("{target}/{profile}: missing {subject}"))?;
            let status = string(c, "status")?;
            require(
                status == "verified" || (may_be_unavailable && status == "unavailable"),
                format!("{target}/{profile}/{subject}: release cannot use {status}"),
            )?;
            for k in PIN_FIELDS {
                require(
                    r[k] == c[k],
                    format!("{target}/{profile}/{subject}: {k} differs from release profile"),
                )?;
            }
            Ok(())
        };
        for gate in &gates {
            check(gate, conditional.contains(gate))?;
        }
        for protocol in protocols.keys() {
            let subject = format!("protocol:{protocol}");
            check(&subject, true)?;
            let gate = index[&(target, profile, "protocol_advertisement")];
            let row = index[&(target, profile, subject.as_str())];
            require(
                gate["registry_receipt"]["sha256"] == row["registry_receipt"]["sha256"],
                format!(
                    "{target}/{profile}/{protocol}: registry receipt differs from release gate"
                ),
            )?;
        }
    }
    if let Some(target) = release {
        require(
            seen.iter().any(|(id, _)| *id == target),
            format!("{target}: no verified release profile declared"),
        )?;
    }
    Ok(format!(
        "{} targets, {} interfaces, {} claims, {} release profiles; no inferred runtime support",
        ids.len(),
        protocols.len(),
        claims.len(),
        releases.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scope_and_status_primitives() {
        assert!(set(&json!(["macos", "macos"])).is_err());
        assert!(set(&json!([])).unwrap().is_empty());
        assert!(catalog("| `wl_output` | 4 |\n| `wl_output` | 4 |").is_err());
        assert!(catalog("no interfaces").is_err());
        assert!(!hex("deadbeef", 40));
        assert!(!immutable_source(
            "https://github.com/Wawona/Wawona/pull/257"
        ));
        assert!(immutable_source(
            "https://github.com/Wawona/Wawona/actions/runs/12345"
        ));
    }

    #[test]
    fn no_optional_escape_for_mandatory_gates() {
        let gates = REQUIRED_GATES.iter().copied().collect();
        let base = json!({"release_gates":REQUIRED_GATES,"conditional_gates":["graphics_gpu"],"release_kind":"rootless"});
        assert!(release_gates(&base, &gates).is_ok());
        let mut invalid = base.clone();
        invalid["conditional_gates"] = json!(["native_interaction"]);
        assert!(release_gates(&invalid, &gates).is_err());
        for &dimension in EXPERIENCE_GATES {
            let mut missing = base.clone();
            missing["release_gates"] = json!(REQUIRED_GATES
                .iter()
                .filter(|&&g| g != dimension)
                .collect::<Vec<_>>());
            assert!(release_gates(&missing, &gates).is_err());
            let mut conditional = base.clone();
            conditional["conditional_gates"] = json!([dimension]);
            assert!(release_gates(&conditional, &gates).is_err());
        }
        invalid["release_gates"] = json!(["contract"]);
        assert!(release_gates(&invalid, &gates).is_err());
    }

    #[test]
    fn repository_snapshot_and_release_denial() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(validate(&root, None).is_ok());
        // Current empty evidence ledger must never certify a release.
        let evidence = read_json(&root, EVIDENCE).unwrap();
        if evidence["release_targets"].as_array().unwrap().is_empty() {
            assert!(validate(&root, Some("macos")).is_err());
        }
    }

    struct Fixture(std::path::PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "north-star-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            fs::create_dir_all(root.join("docs/compliance")).unwrap();
            fs::create_dir_all(root.join("docs/evidence")).unwrap();
            fs::write(
                root.join("docs/protocol-status.md"),
                "| `wl_output` | 4 | x |\n",
            )
            .unwrap();
            fs::write(
                root.join("docs/evidence/fixture.txt"),
                "synthetic unit-test receipt",
            )
            .unwrap();
            let f = Self(root);
            f.write(
                "platforms.json",
                &json!({"aliases":{"ALL_TARGETS":["macos"]},"targets":[{"id":"macos"}]}),
            );
            f.write(POLICY, &json!({"schema":1,"alias":"ALL_TARGETS","gates":REQUIRED_GATES,"profiles":{"macos":{"native_ui":"fixture","design_references":["https://example.invalid/design"],"input":"fixture","windows":"fixture","constraints":"fixture","release_kind":"rootless","release_gates":REQUIRED_GATES,"conditional_gates":["graphics_gpu"]}}}));
            f
        }
        fn write(&self, path: &str, data: &Value) {
            fs::write(self.0.join(path), serde_json::to_vec(data).unwrap()).unwrap();
        }
        fn row(subject: &str) -> Value {
            let mut row = json!({"target":"macos","profile":"fixture","subject":subject,"status":"verified","note":"synthetic test only","wawona_sha":"a".repeat(40),"exact_sha":"b".repeat(40),"device":"fixture device","os":"fixture os","arch":"fixture arch","sdk":"fixture sdk","command":"test fixture","expected":"expected fixture","observed":"observed fixture","exit_code":0,"source_url":format!("https://github.com/Wawona/fixture/commit/{}", "a".repeat(40)),"artifacts":[{"path":"docs/evidence/fixture.txt","sha256":format!("{:x}",Sha256::digest(b"synthetic unit-test receipt"))} ]});
            if EXPERIENCE_GATES.contains(&subject) {
                row["design_review"] = json!({
                    "reviewer": "synthetic independent reviewer",
                    "independent": true,
                    "guideline_snapshot": "synthetic test snapshot",
                    "references": ["https://example.invalid/design"],
                    "score": 95
                });
            }
            row
        }
        fn receipt(&self, row: &mut Value, advertised: Value) {
            let mut capture = row.clone();
            capture.as_object_mut().unwrap().retain(|k, _| {
                PIN_FIELDS.contains(&k.as_str()) || matches!(k.as_str(), "target" | "profile")
            });
            capture["advertised"] = advertised;
            let bytes = serde_json::to_vec(&capture).unwrap();
            let path = format!(
                "docs/evidence/registry-{}.json",
                format!("{:x}", Sha256::digest(&bytes))
            );
            fs::write(self.0.join(&path), &bytes).unwrap();
            row["registry_receipt"] =
                json!({"path":path,"sha256":format!("{:x}",Sha256::digest(&bytes))});
            row["tested_version"] = json!(4);
        }
        fn demo_receipt(&self, row: &mut Value, results: Value) {
            let mut capture = row.clone();
            capture.as_object_mut().unwrap().retain(|k, _| {
                PIN_FIELDS.contains(&k.as_str()) || matches!(k.as_str(), "target" | "profile")
            });
            capture["catalog_source_url"] = json!(format!("https://github.com/Wawona/exact/commit/{}", "b".repeat(40)));
            capture["discovery_command"] = json!("fixture inventory");
            capture["catalog"] = json!(["hello", "controls"]);
            capture["results"] = results;
            let bytes = serde_json::to_vec(&capture).unwrap();
            let digest = format!("{:x}", Sha256::digest(&bytes));
            let path = format!("docs/evidence/demos-{digest}.json");
            fs::write(self.0.join(&path), &bytes).unwrap();
            row["demo_receipt"] = json!({"path":path,"sha256":digest});
        }
        fn demo_results() -> Value {
            let artifact = Fixture::row("fixture")["artifacts"][0].clone();
            json!({
                "hello": {"status":"verified","command":"fixture","observed":"fixture","exit_code":0,"artifact":artifact,"visual_evidence":"capture","capture":artifact},
                "controls": {"status":"verified","command":"fixture","observed":"fixture","exit_code":0,"artifact":artifact,"visual_evidence":"nonvisual","reason":"synthetic unit test"}
            })
        }
        fn evidence(&self, rows: Vec<Value>, releases: Vec<Value>) {
            self.write(
                EVIDENCE,
                &json!({"schema":1,"claims":rows,"release_targets":releases}),
            );
        }
    }

    #[test]
    fn design_dimensions_require_independent_reference_review() {
        let f = Fixture::new();
        for &subject in EXPERIENCE_GATES {
            let mut claim = Fixture::row(subject);
            f.evidence(vec![claim.clone()], vec![]);
            assert!(validate(&f.0, None).is_ok());
            claim["design_review"]["score"] = json!(89);
            f.evidence(vec![claim.clone()], vec![]);
            assert!(validate(&f.0, None).unwrap_err().contains("score"));
            claim["design_review"]["score"] = json!(95);
            claim["design_review"]["independent"] = json!(false);
            f.evidence(vec![claim.clone()], vec![]);
            assert!(validate(&f.0, None).unwrap_err().contains("independent"));
            claim["design_review"]["independent"] = json!(true);
            claim["design_review"]["references"] = json!([]);
            f.evidence(vec![claim.clone()], vec![]);
            assert!(validate(&f.0, None).unwrap_err().contains("reference URLs"));
            claim["status"] = json!("unavailable");
            f.evidence(vec![claim], vec![]);
            assert!(validate(&f.0, None).unwrap_err().contains("cannot be unavailable"));
        }
    }

    #[test]
    fn demo_matrix_rejects_missing_or_unverified_demos() {
        let f = Fixture::new();
        let mut claim = Fixture::row("exact_demo_matrix");
        let mut results = Fixture::demo_results();
        f.demo_receipt(&mut claim, results.clone());
        f.evidence(vec![claim.clone()], vec![]);
        assert!(validate(&f.0, None).is_ok());
        results.as_object_mut().unwrap().remove("controls");
        f.demo_receipt(&mut claim, results);
        f.evidence(vec![claim.clone()], vec![]);
        assert!(validate(&f.0, None).unwrap_err().contains("complete declared catalog"));
        let mut results = Fixture::demo_results();
        results["controls"]["status"] = json!("blocked");
        f.demo_receipt(&mut claim, results);
        f.evidence(vec![claim.clone()], vec![]);
        assert!(validate(&f.0, None).unwrap_err().contains("not verified"));
        let mut results = Fixture::demo_results();
        results["hello"]["capture"] = Value::Null;
        f.demo_receipt(&mut claim, results);
        f.evidence(vec![claim], vec![]);
        assert!(validate(&f.0, None).is_err());
    }

    #[test]
    fn false_protocol_green_and_artifact_tampering_fail() {
        let f = Fixture::new();
        let mut c = Fixture::row("protocol:wl_output");
        c["version"] = json!("4");
        c["mapping"] = json!("native");
        c["advertisement_verified"] = json!(true);
        f.evidence(vec![c.clone()], vec![]);
        assert!(validate(&f.0, None).unwrap_err().contains("registry alone"));
        c["behavior_verified"] = json!(true);
        f.receipt(&mut c, json!({"wl_output":4}));
        f.evidence(vec![c.clone()], vec![]);
        assert!(validate(&f.0, None).is_ok());
        f.receipt(&mut c, json!({"wl_output":5}));
        f.evidence(vec![c.clone()], vec![]);
        assert!(validate(&f.0, None)
            .unwrap_err()
            .contains("unsupported advertised version"));
        f.receipt(&mut c, json!({"wl_output":4}));
        f.evidence(vec![c.clone()], vec![]);
        fs::write(f.0.join("docs/evidence/fixture.txt"), "tampered").unwrap();
        assert!(validate(&f.0, None)
            .unwrap_err()
            .contains("digest mismatch"));
    }

    #[test]
    fn release_coverage_requires_every_gate_and_protocol_at_same_pins() {
        let f = Fixture::new();
        let mut rows: Vec<_> = REQUIRED_GATES.iter().map(|g| Fixture::row(g)).collect();
        let demo = rows.iter_mut().find(|r| r["subject"] == "exact_demo_matrix").unwrap();
        f.demo_receipt(demo, Fixture::demo_results());
        let gate = rows
            .iter_mut()
            .find(|r| r["subject"] == "protocol_advertisement")
            .unwrap();
        f.receipt(gate, json!({"wl_output":4}));
        let mut protocol = Fixture::row("protocol:wl_output");
        protocol["version"] = json!("4");
        protocol["mapping"] = json!("adapted");
        protocol["advertisement_verified"] = json!(true);
        protocol["behavior_verified"] = json!(true);
        f.receipt(&mut protocol, json!({"wl_output":4}));
        let release = Fixture::row("release");
        f.evidence(rows.clone(), vec![release.clone()]);
        assert!(validate(&f.0, Some("macos"))
            .unwrap_err()
            .contains("missing protocol"));
        rows.push(protocol);
        f.evidence(rows.clone(), vec![release.clone()]);
        assert!(validate(&f.0, Some("macos")).is_ok());
        rows.last_mut().unwrap()["exact_sha"] = json!("c".repeat(40));
        f.evidence(rows, vec![release]);
        assert!(validate(&f.0, Some("macos"))
            .unwrap_err()
            .contains("differs from claim"));
    }

    #[test]
    fn unavailable_requires_negative_check_and_scope_cannot_disappear() {
        let f = Fixture::new();
        let mut c = Fixture::row("protocol:wl_output");
        c["version"] = json!("4");
        c["mapping"] = json!("unavailable");
        c["status"] = json!("unavailable");
        c["advertisement_verified"] = json!(true);
        c["limitation_source"] = json!("https://example.invalid/limitation");
        f.receipt(&mut c, json!({}));
        f.evidence(vec![c.clone()], vec![]);
        assert!(validate(&f.0, None).unwrap_err().contains("tested refusal"));
        c["negative_test_verified"] = json!(true);
        f.evidence(vec![c.clone()], vec![]);
        assert!(validate(&f.0, None).is_ok());
        f.receipt(&mut c, json!({"wl_output":4}));
        f.evidence(vec![c], vec![]);
        assert!(validate(&f.0, None)
            .unwrap_err()
            .contains("unavailable interface is advertised"));
        f.write("platforms.json", &json!({"aliases":{"ALL_TARGETS":["macos","windows"]},"targets":[{"id":"macos"},{"id":"windows"}]}));
        assert!(validate(&f.0, None)
            .unwrap_err()
            .contains("must match ALL_TARGETS"));
    }

    #[test]
    fn artifact_validation_rejects_traversal_and_missing_bytes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let sha = "0".repeat(64);
        assert!(artifact(
            &root,
            &json!({"path":"docs/evidence/../secret", "sha256":sha})
        )
        .is_err());
        assert!(artifact(
            &root,
            &json!({"path":"docs/evidence/nonexistent", "sha256":sha})
        )
        .is_err());
    }
}
