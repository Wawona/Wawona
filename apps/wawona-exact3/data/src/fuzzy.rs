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

fn split_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| c.is_whitespace() || matches!(c, '_' | '/' | '.' | ',' | ':' | '·' | '-'))
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn tight_subsequence_score(pattern: &str, word: &str) -> Option<i32> {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let w: Vec<char> = word.to_lowercase().chars().collect();
    if p.len() < 2 || p.len() > w.len() {
        return None;
    }
    let mut pi = 0usize;
    let mut wi = 0usize;
    let mut last: isize = -1;
    let mut score = 0i32;
    while pi < p.len() && wi < w.len() {
        if p[pi] == w[wi] {
            if last >= 0 {
                let gap = wi as isize - last - 1;
                if gap > 2 {
                    return None;
                }
                score += if gap == 0 { 14 } else { -(gap as i32) * 2 };
            } else if wi == 0 {
                score += 10;
            }
            score += 8;
            last = wi as isize;
            pi += 1;
        }
        wi += 1;
    }
    (pi == p.len()).then_some(score.min(200))
}

fn score_field(term: &str, raw: &str, weight: i32, allow_fuzzy: bool) -> Option<i32> {
    let value = raw.trim().to_lowercase();
    if value.is_empty() {
        return None;
    }
    if value == term {
        return Some(weight + 1000);
    }
    let words = split_words(&value);
    if words.iter().any(|w| w.starts_with(term)) {
        return Some(weight + 500);
    }
    if value.contains(term) {
        return Some(weight + 250);
    }
    if !allow_fuzzy {
        return None;
    }
    let mut best = words
        .iter()
        .filter_map(|w| tight_subsequence_score(term, w))
        .max();
    if best.is_none() {
        let compact: String = words.concat();
        if compact.chars().count() <= 24 {
            best = tight_subsequence_score(term, &compact);
        }
    }
    best.map(|s| weight + s)
}

fn query_terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

/// Score one machine against all whitespace terms using per-field matching
/// (no cross-field subsequence spanning).
pub(crate) fn machine_score(m: &ChromeMachine, query: &str) -> Option<i32> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Some(0);
    }
    let fields: [(&str, i32, bool); 6] = [
        (&m.name, 400, true),
        (&m.tag, 260, true),
        (&m.subtitle, 200, false),
        (&m.kind, 120, false),
        (&m.scope, 120, false),
        (&m.summary, 60, false),
    ];
    let mut total = 0i32;
    for term in query_terms(trimmed) {
        let best = fields
            .iter()
            .filter_map(|(value, weight, allow_fuzzy)| score_field(&term, value, *weight, *allow_fuzzy))
            .max()?;
        total += best;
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
    fn lab_matches_only_lab_box_not_cross_field_subsequences() {
        let mk = |id, name, subtitle, scope, summary, tag| ChromeMachine {
            id: id.into(),
            name: name.into(),
            subtitle: subtitle.into(),
            kind: "REMOTE".into(),
            scope: scope.into(),
            summary: summary.into(),
            icon: "".into(),
            thumbnail: "".into(),
            running: false,
            pinned: false,
            tag: tag.into(),
        };
        let apple = mk(
            "apple-container",
            "Apple Container",
            "Apple Container · bridge",
            "CONTAINER",
            "Linux Wayland apps in Apple Container. Guest agent publishes the bridge socket; host presents toplevels.",
            "Local",
        );
        let desk = mk(
            "desk",
            "Desktop Linux",
            "pairing helper · bridge",
            "HELPER",
            "Trusted Linux desktop runs the pairing helper. Wayland guests stream over Wawona bridge.",
            "Home",
        );
        let laptop = mk(
            "laptop",
            "Travel laptop",
            "wawona-bridge · socket",
            "BRIDGE",
            "Direct bridge control socket on a remote host you already paired.",
            "Work",
        );
        let lab = mk(
            "lab",
            "Lab box",
            "ssh · bridge advanced",
            "SSH",
            "Advanced: SSH reachability then bridge tunnel. Power users only.",
            "Remote",
        );

        assert!(machine_score(&lab, "Lab").is_some());
        assert!(machine_score(&lab, "lAb").is_some());
        assert!(machine_score(&apple, "Lab").is_none());
        assert!(machine_score(&desk, "Lab").is_none());
        assert!(machine_score(&laptop, "Lab").is_none());
        assert!(machine_score(&lab, "zzzznotfound").is_none());
        assert!(machine_score(&lab, "ssh").is_some());
        assert!(machine_score(&laptop, "work").is_some());
        assert!(machine_score(&desk, "dsk").is_some());
        assert!(machine_score(&desk, "trusted").is_some());
    }

    #[test]
    fn exact_word_and_substring_outrank_fuzzy() {
        let mk = |id: &str, name: &str| ChromeMachine {
            id: id.into(),
            name: name.into(),
            subtitle: "".into(),
            kind: "REMOTE".into(),
            scope: "BRIDGE".into(),
            summary: "".into(),
            icon: "".into(),
            thumbnail: "".into(),
            running: false,
            pinned: false,
            tag: "".into(),
        };
        let exact = machine_score(&mk("a", "lab"), "lab").unwrap();
        let word = machine_score(&mk("b", "Lab box"), "lab").unwrap();
        let sub = machine_score(&mk("c", "prelabbox"), "lab").unwrap();
        let fuzzy = machine_score(&mk("d", "l_a_b"), "lab").unwrap();
        assert!(exact > word && word > sub && sub > fuzzy);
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
