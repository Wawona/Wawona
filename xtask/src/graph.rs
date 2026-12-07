//! Repository graphs. `ledger` builds G1: one record per tracked file,
//! classified by the ordered rules in `.agent-device/graph/ledger-rules.toml`
//! and cross-referenced against every tracked text file.

use crate::util::{output, root};
use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Write the G1 file ledger (default .build/graph/g1-ledger.json).
    Ledger {
        /// Fail when a tracked file matches no rule or a rule matches nothing.
        #[arg(long)]
        check: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

pub fn main(c: Cmd) -> Result<()> {
    match c {
        Cmd::Ledger { check, out } => ledger(check, out),
    }
}

#[derive(Deserialize, Default, Clone, Serialize)]
struct Required {
    #[serde(default)]
    checkout: bool,
    #[serde(default)]
    build: bool,
    #[serde(default)]
    test: bool,
    #[serde(default)]
    release: bool,
}

#[derive(Deserialize)]
struct Rule {
    glob: String,
    kind: String,
    owner: String,
    provenance: String,
    #[serde(default)]
    generator: Option<String>,
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default)]
    required: Required,
    /// `keep`, `delete`, `untrack`, `move`, `lfs`, or `auto` (keep when the
    /// file has a consumer, otherwise `candidate-delete`).
    verdict: String,
    evidence: String,
}

#[derive(Deserialize)]
struct Rules {
    rule: Vec<Rule>,
}

#[derive(Serialize)]
struct Record<'a> {
    path: &'a str,
    bytes: u64,
    kind: &'a str,
    owner_subsystem: &'a str,
    provenance: &'a str,
    consumers: Vec<&'a str>,
    consumer_count: usize,
    generator: Option<&'a str>,
    targets: &'a [String],
    required_for: &'a Required,
    verdict: String,
    evidence: &'a str,
    rule: usize,
}

fn glob_regex(g: &str) -> Result<Regex> {
    let mut re = String::from("^");
    let mut it = g.chars().peekable();
    let mut brace = false;
    while let Some(c) = it.next() {
        match c {
            '{' => {
                brace = true;
                re.push_str("(?:");
            }
            ',' if brace => re.push('|'),
            '}' if brace => {
                brace = false;
                re.push(')');
            }
            '*' if it.peek() == Some(&'*') => {
                it.next();
                if it.peek() == Some(&'/') {
                    it.next();
                    re.push_str("(?:.*/)?");
                } else {
                    re.push_str(".*");
                }
            }
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Regex::new(&re).with_context(|| format!("glob {g}"))
}

fn tracked() -> Result<Vec<String>> {
    let out = output(Command::new("git").current_dir(root()).args(["ls-files", "-z"]))?;
    Ok(out.split('\0').filter(|s| !s.is_empty()).map(str::to_owned).collect())
}

/// Maps every path-like token (and each of its `/` suffixes) to the tracked
/// text files that mention it.
fn mention_index(files: &[String]) -> HashMap<String, HashSet<usize>> {
    let tok = Regex::new(r"[A-Za-z0-9_.@+-]+(?:/[A-Za-z0-9_.@+-]+)*").unwrap();
    let mut idx: HashMap<String, HashSet<usize>> = HashMap::new();
    for (i, f) in files.iter().enumerate() {
        let Ok(bytes) = std::fs::read(root().join(f)) else { continue };
        if bytes.len() > 4 << 20 || bytes.iter().take(8192).any(|b| *b == 0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for m in tok.find_iter(&text) {
            let t = m.as_str().trim_matches('.');
            let mut s = t;
            loop {
                if s.len() >= 3 {
                    idx.entry(s.to_owned()).or_default().insert(i);
                }
                match s.find('/') {
                    Some(p) => s = &s[p + 1..],
                    None => break,
                }
            }
        }
    }
    idx
}

fn consumers(path: &str, me: usize, idx: &HashMap<String, HashSet<usize>>, files: &[String]) -> HashSet<usize> {
    let files_text = |i: usize| std::fs::read_to_string(root().join(&files[i])).ok();
    let mut keys = vec![path.to_owned()];
    if let Some((dir, base)) = path.rsplit_once('/') {
        if base.len() >= 6 && base.contains('.') {
            keys.push(base.to_owned());
        }
        // A directory reference ("src/stubs/") counts for the files inside it.
        keys.push(dir.to_owned());
        if let Some(stem) = base.rsplit_once('.').map(|(s, _)| s) {
            if stem.len() >= 6 {
                keys.push(stem.to_owned());
            }
        }
    }
    let mut out = HashSet::new();
    let text = || std::fs::read_to_string(root().join(path)).unwrap_or_default();
    if let Some(stem) = path.strip_suffix(".rs").and_then(|p| p.rsplit('/').next()) {
        // Rust reaches a file through `mod <stem>` in its parent module.
        let stem = if stem == "mod" { path.rsplit('/').nth(1).unwrap_or(stem) } else { stem };
        let decl = Regex::new(&format!(r"\bmod\s+{}\s*[;{{]", regex::escape(stem))).unwrap();
        if let Some(s) = idx.get(stem) {
            out.extend(s.iter().copied().filter(|i| *i != me));
        }
        out.retain(|i| files_text(*i).is_some_and(|t| decl.is_match(&t)));
    } else if path.ends_with(".swift") {
        // Synchronized folders compile every Swift file; it is live when a
        // type or function it declares is named elsewhere.
        let decl = Regex::new(r"(?m)^\s*(?:public |internal |final |@\w+ )*(?:class|struct|enum|protocol|actor|func|extension|typealias)\s+([A-Za-z_]\w{3,})").unwrap();
        for c in decl.captures_iter(&text()) {
            if let Some(s) = idx.get(&c[1]) {
                out.extend(s.iter().copied().filter(|i| *i != me));
            }
        }
    }
    for k in keys {
        if let Some(s) = idx.get(&k) {
            out.extend(s.iter().copied().filter(|i| *i != me));
        }
    }
    out
}

fn ledger(check: bool, out: Option<PathBuf>) -> Result<()> {
    let rules_path = root().join(".agent-device/graph/ledger-rules.toml");
    let rules: Rules = toml::from_str(&std::fs::read_to_string(&rules_path)?)
        .with_context(|| rules_path.display().to_string())?;
    let res = rules.rule.iter().map(|r| glob_regex(&r.glob)).collect::<Result<Vec<_>>>()?;
    let files = tracked()?;
    let idx = mention_index(&files);

    let mut hits = vec![0usize; rules.rule.len()];
    let mut uncovered = Vec::new();
    let mut records = Vec::new();
    let mut verdicts: BTreeMap<String, usize> = BTreeMap::new();
    for (i, f) in files.iter().enumerate() {
        let Some(ri) = res.iter().position(|re| re.is_match(f)) else {
            uncovered.push(f.as_str());
            continue;
        };
        hits[ri] += 1;
        let r = &rules.rule[ri];
        let cons = consumers(f, i, &idx, &files);
        let mut cv: Vec<&str> = cons.iter().map(|c| files[*c].as_str()).collect();
        cv.sort_unstable();
        let verdict = match r.verdict.as_str() {
            "auto" if cons.is_empty() => "candidate-delete".to_owned(),
            "auto" => "keep".to_owned(),
            v => v.to_owned(),
        };
        *verdicts.entry(verdict.clone()).or_default() += 1;
        let bytes = std::fs::symlink_metadata(root().join(f)).map(|m| m.len()).unwrap_or(0);
        records.push(Record {
            path: f,
            bytes,
            kind: &r.kind,
            owner_subsystem: &r.owner,
            provenance: &r.provenance,
            consumer_count: cv.len(),
            consumers: cv.into_iter().take(12).collect(),
            generator: r.generator.as_deref(),
            targets: &r.targets,
            required_for: &r.required,
            verdict,
            evidence: &r.evidence,
            rule: ri,
        });
    }
    let stale: Vec<&str> = rules.rule.iter().zip(&hits).filter(|(_, h)| **h == 0).map(|(r, _)| r.glob.as_str()).collect();
    let head = output(Command::new("git").current_dir(root()).args(["rev-parse", "HEAD"]))?;
    let observed_at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let doc = serde_json::json!({
        "schema": "wawona.graph.g1-ledger/1",
        "source": "git ls-files + .agent-device/graph/ledger-rules.toml",
        "observed_at": observed_at,
        "git_head": head,
        "confidence": "rule-classified; consumers are textual mentions",
        "tracked": files.len(),
        "covered": records.len(),
        "verdicts": verdicts,
        "uncovered": uncovered,
        "stale_rules": stale,
        "files": records,
    });
    let out = out.unwrap_or_else(|| root().join(".build/graph/g1-ledger.json"));
    std::fs::create_dir_all(out.parent().unwrap())?;
    std::fs::write(&out, serde_json::to_vec_pretty(&doc)?)?;
    println!("ledger: {} tracked, {} covered -> {}", files.len(), records.len(), out.display());
    for (v, n) in &verdicts {
        println!("  {v:18} {n}");
    }
    if check {
        if !uncovered.is_empty() {
            bail!("{} tracked files match no rule (first: {})", uncovered.len(), uncovered[0]);
        }
        if !stale.is_empty() {
            bail!("rules match nothing: {}", stale.join(", "));
        }
    }
    Ok(())
}
