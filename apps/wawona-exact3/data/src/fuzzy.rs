//! Machines fuzzy search (product `MachineFuzzySearch` + MatchName highlight).
//!
//! Contract `fn` is nonrecursive, so score / match-parts live in the data
//! source. Filter + highlighter must match SwiftUI Machines parity.

use super::Value;

use crate::profiles::ChromeMachine;

/// fzf-style score; `None` when the pattern is not a subsequence.
pub(crate) fn fzf_score(pattern: &str, candidate: &str) -> Option<i32> {
    if pattern.is_empty() {
        return Some(0);
    }
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let c: Vec<char> = candidate.to_lowercase().chars().collect();
    if p.len() > c.len() {
        return None;
    }

    let mut score = 0i32;
    let mut pi = 0usize;
    let mut ci = 0usize;
    let mut last_match: isize = -1;

    while pi < p.len() && ci < c.len() {
        if p[pi] == c[ci] {
            score += 8;
            if last_match >= 0 {
                let gap = ci as isize - last_match - 1;
                if gap == 0 {
                    score += 14;
                } else {
                    score -= gap.min(10) as i32;
                }
            }
            if ci == 0 {
                score += 10;
            } else {
                let prev = c[ci - 1];
                if matches!(prev, ' ' | '_' | '-' | '/' | '.' | ':') {
                    score += 9;
                }
            }
            last_match = ci as isize;
            pi += 1;
        }
        ci += 1;
    }
    if pi == p.len() {
        Some(score)
    } else {
        None
    }
}

/// Fuzzy corpus: name + tags first, then application/command (subtitle),
/// kind/scope/summary. Matches product `searchableText(for:)` (name, tags,
/// launch command / client when name/tags alone would miss).
fn searchable_text(m: &ChromeMachine) -> String {
    format!(
        "{} {} {} {} {} {}",
        m.name, m.tag, m.subtitle, m.kind, m.scope, m.summary
    )
    .to_lowercase()
}

fn query_terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

/// Score one machine against all whitespace terms; `None` if any term misses.
pub(crate) fn machine_score(m: &ChromeMachine, query: &str) -> Option<i32> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Some(0);
    }
    let hay = searchable_text(m);
    let mut total = 0i32;
    for term in query_terms(trimmed) {
        total += fzf_score(&term, &hay)?;
    }
    Some(total)
}

/// `machineSearchHits(query)` → `SearchHit[]` `{ id, score }` best-first.
pub(crate) fn search_hits(profiles: &[ChromeMachine], query: &str) -> Value {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Value::list(vec![]);
    }
    let mut scored: Vec<(&ChromeMachine, i32)> = profiles
        .iter()
        .filter_map(|m| machine_score(m, trimmed).map(|s| (m, s)))
        .collect();
    scored.sort_by(|a, b| {
        b.1.cmp(&a.1).then_with(|| {
            a.0.name
                .to_lowercase()
                .cmp(&b.0.name.to_lowercase())
        })
    });
    Value::list(
        scored
            .into_iter()
            .map(|(m, score)| {
                let fields = [
                    ("Tag", &m.tag),
                    (if m.kind == "PORT" { "Command" } else { "Connection" }, &m.subtitle),
                    ("Notes", &m.summary), ("Location", &m.scope), ("Type", &m.kind)
                ];
                let context = fields.iter().find(|(_, value)| value.to_lowercase().contains(&trimmed.to_lowercase()))
                    .map(|(label, value)| format!("{label}: {value}"))
                    .unwrap_or_else(|| m.subtitle.clone());
                Value::record(vec![Value::str(&m.id), Value::Number(score as f64), Value::str(&context), m.to_value()])
            })
            .collect(),
    )
}

/// Needle = query lowercased with whitespace stripped (Swift MatchName).
fn highlight_needle(query: &str) -> Vec<char> {
    query
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Per-character highlight walk for one display name.
pub(crate) fn match_name_parts(name: &str, query: &str) -> Value {
    let needle = highlight_needle(query.trim());
    let mut parts = Vec::new();
    let mut needle_index = 0usize;
    for (i, ch) in name.chars().enumerate() {
        let mut hit = false;
        if needle_index < needle.len() {
            let lower: String = ch.to_lowercase().collect();
            if lower.chars().next() == Some(needle[needle_index]) {
                hit = true;
                needle_index += 1;
            }
        }
        let mut buf = String::new();
        buf.push(ch);
        parts.push(Value::record(vec![
            Value::Number(i as f64),
            Value::str(&buf),
            Value::Bool(hit),
        ]));
    }
    Value::list(parts)
}

/// `matchNameHighlights(query)` → `NameHighlight[]` `{ id, parts }` for every profile.
pub(crate) fn name_highlights(profiles: &[ChromeMachine], query: &str) -> Value {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Value::list(vec![]);
    }
    Value::list(
        profiles
            .iter()
            .map(|m| {
                Value::record(vec![
                    Value::str(&m.id),
                    match_name_parts(&m.name, trimmed),
                ])
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fzf_matches_subsequence() {
        assert!(fzf_score("trm", "term").is_some());
        assert!(fzf_score("trm", "native shell").is_none());
        assert!(fzf_score("nat", "Native Shell").is_some());
        assert!(fzf_score("gpu", "vkcube gpu").is_some());
        assert!(fzf_score("contain", "gtk container apple").is_some());
    }

    #[test]
    fn highlight_marks_fuzzy_chars() {
        let Value::List(parts) = match_name_parts("Term", "trm") else {
            panic!("list");
        };
        assert_eq!(parts.len(), 4);
        let hit = |p: &Value| match p {
            Value::Record(fields) => fields.get(2) == Some(&Value::Bool(true)),
            _ => false,
        };
        assert!(hit(&parts[0]));
        assert!(!hit(&parts[1]));
        assert!(hit(&parts[2]));
        assert!(hit(&parts[3]));
    }
}
