use super::{profiles, ChromeMachine, DataError, Value};
use std::collections::BTreeMap;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Tag {
    id: String,
    name: String,
    color: String,
}

#[derive(Clone, serde::Serialize, serde::Deserialize, Default)]
pub(super) struct Catalog {
    pub rows: Vec<ChromeMachine>,
    tags: Vec<Tag>,
    links: BTreeMap<String, Vec<String>>,
    next: u64,
}

#[derive(serde::Deserialize)]
struct Exact2Catalog {
    version: u64,
    profiles: Vec<ChromeMachine>,
    #[serde(default)]
    tags: Vec<Tag>,
    #[serde(default, rename = "nextTag")]
    next_tag: u64,
}

fn error(s: &str) -> DataError {
    DataError::BadArguments(s.into())
}

impl Catalog {
    pub fn legacy(rows: Vec<ChromeMachine>) -> Self {
        let mut c = Self {
            rows,
            ..Self::default()
        };
        for i in 0..c.rows.len() {
            let name = c.rows[i].tag.trim().to_owned();
            if !name.is_empty() {
                let color = ["Blue", "Green", "Orange", "Purple", "Red", "Yellow", "Gray"]
                    [c.tags.len() % 7];
                let id = c.ensure(&name, color);
                c.links.insert(c.rows[i].id.clone(), vec![id]);
            }
        }
        c
    }

    /// Strictly migrates an Exact 2 `app:/data/machines.json` (`version: 1`) payload
    /// into the Exact 3 `Catalog` using the shared `serde_json` boundary.
    /// Clears stale `running` flags, preserves Unicode/emoji and neutral `Gray` tags,
    /// and rejects unsupported versions, duplicate IDs, and corrupt input without
    /// falling back to seed data.
    pub fn from_v2_bytes(bytes: &[u8]) -> Result<Self, DataError> {
        let raw: Exact2Catalog =
            serde_json::from_slice(bytes).map_err(|e| error(&format!("corrupt v2 catalog: {e}")))?;
        if raw.version != 1 {
            return Err(error(&format!("unsupported v2 catalog version: {}", raw.version)));
        }
        let mut seen_profiles = std::collections::BTreeSet::new();
        let mut rows = Vec::with_capacity(raw.profiles.len());
        for mut p in raw.profiles {
            if p.id.trim().is_empty() || p.name.trim().is_empty() {
                return Err(error("v2 profile missing id or name"));
            }
            if !seen_profiles.insert(p.id.clone()) {
                return Err(error(&format!("duplicate v2 profile id: {}", p.id)));
            }
            // Never carry over stale runtime session state from an archived Exact 2 store.
            p.running = false;
            rows.push(p);
        }
        let mut seen_tags = std::collections::BTreeSet::new();
        let mut next = raw.next_tag;
        let mut tags = Vec::with_capacity(raw.tags.len());
        for mut t in raw.tags {
            if t.id.trim().is_empty() || t.name.trim().is_empty() {
                return Err(error("v2 tag missing id or name"));
            }
            if !seen_tags.insert(t.id.clone()) {
                return Err(error(&format!("duplicate v2 tag id: {}", t.id)));
            }
            if t.color.trim().is_empty() {
                t.color = "Gray".into();
            }
            if let Some(num) = t.id.strip_prefix("tag-").and_then(|s| s.parse::<u64>().ok()) {
                next = next.max(num);
            }
            tags.push(t);
        }
        let mut c = Self {
            rows,
            tags,
            links: BTreeMap::new(),
            next,
        };
        for i in 0..c.rows.len() {
            let pid = c.rows[i].id.clone();
            let raw_tag = c.rows[i].tag.clone();
            let mut ids = Vec::new();
            for part in raw_tag.split(',') {
                let name = part.trim();
                if name.is_empty() {
                    continue;
                }
                let id = c.ensure(name, "Gray");
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            c.links.insert(pid, ids);
        }
        c.project();
        Ok(c)
    }
    fn ensure(&mut self, name: &str, color: &str) -> String {
        if let Some(t) = self
            .tags
            .iter()
            .find(|t| t.name.to_lowercase() == name.to_lowercase())
        {
            return t.id.clone();
        }
        self.next += 1;
        let id = format!("tag-{}", self.next);
        self.tags.push(Tag {
            id: id.clone(),
            name: name.into(),
            color: color.into(),
        });
        id
    }
    pub fn sidebar(&self, args: &[Value]) -> Result<Value, DataError> {
        let arg = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or("");
        let query = arg(0);
        let filter = arg(1);
        let sorted = arg(2) == "yes";
        let color_match = |id: &str, color: &str| {
            self.tags
                .iter()
                .any(|t| t.id == id && t.color.eq_ignore_ascii_case(color))
        };
        let mut visible: Vec<_> = self
            .rows
            .iter()
            .filter(|m| {
                filter.is_empty()
                    || self.links.get(&m.id).is_some_and(|ids| {
                        ids.iter().any(|k| {
                            k == filter
                                || filter
                                    .strip_prefix("color:")
                                    .is_some_and(|c| color_match(k, c))
                        })
                    })
            })
            .filter_map(|m| {
                let ids = self.links.get(&m.id);
                let color = query.strip_prefix("color:").unwrap_or(query).trim();
                if !color.is_empty()
                    && ids.is_some_and(|keys| keys.iter().any(|k| color_match(k, color)))
                {
                    return Some((m, 0));
                }
                if let Some(name) = query.strip_prefix("tag:") {
                    return m
                        .tag
                        .split(',')
                        .any(|t| t.trim().eq_ignore_ascii_case(name.trim()))
                        .then_some((m, 0));
                }
                if query.starts_with("color:") {
                    return None;
                }
                crate::fuzzy::machine_score(m, query).map(|score| (m, score))
            })
            .collect();
        if sorted {
            visible.sort_by_cached_key(|(m, _)| {
                (
                    m.tag.is_empty(),
                    m.tag.to_lowercase(),
                    m.name.to_lowercase(),
                )
            })
        }
        if !query.is_empty() {
            visible.sort_by_key(|(_, s)| std::cmp::Reverse(*s))
        }
        let machines: Vec<_> = visible
            .into_iter()
            .map(|(m, _)| {
                serde_json::json!({
                    "id":m.id,"name":m.name,"icon":m.icon,"kind":m.kind,"pinned":m.pinned,
                    "tags":self.links.get(&m.id).cloned().unwrap_or_default()
                })
            })
            .collect();
        let json = serde_json::json!({"machines":machines,"tags":self.tags,"filter":filter,"sorted":sorted,"searching":!query.is_empty(),"pins":self.rows.iter().filter(|m|m.pinned).count()});
        Ok(Value::record(vec![Value::str(&json.to_string())]))
    }
    pub fn organize(&mut self, args: &[Value]) -> Result<Value, DataError> {
        let parts: Vec<_> = args
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .split('|')
            .collect();
        match parts.as_slice() {
            ["create", mid, name, color]
                if self.rows.iter().any(|m| m.id == *mid)
                    && !name.trim().is_empty()
                    && !name.contains(',') =>
            {
                let id = self.ensure(name.trim(), color);
                let ids = self.links.entry(mid.to_string()).or_default();
                if !ids.contains(&id) {
                    ids.push(id)
                }
            }
            [op @ ("assign" | "toggle"), mid, id]
                if self.rows.iter().any(|m| m.id == *mid)
                    && self.tags.iter().any(|t| t.id == *id) =>
            {
                let ids = self.links.entry(mid.to_string()).or_default();
                if !ids.iter().any(|k| k == id) {
                    ids.push(id.to_string())
                } else if *op == "toggle" {
                    ids.retain(|k| k != id)
                }
            }
            ["move", from, to] => {
                let pos = |id: &str| {
                    self.tags
                        .iter()
                        .position(|t| t.id == id)
                        .ok_or_else(|| error("Missing tag"))
                };
                let (i, j) = (pos(from)?, pos(to)?);
                let t = self.tags.remove(i);
                self.tags.insert(j, t);
            }
            ["rename", id, name, color] => {
                return self.change(
                    "tagChange",
                    &[
                        Value::str("save"),
                        Value::str(*id),
                        Value::str(*name),
                        Value::str(*color),
                    ],
                )
            }
            [op @ ("up" | "down" | "delete"), id] => {
                return self.change("tagChange", &[Value::str(*op), Value::str(*id)])
            }
            _ => return Err(error("Invalid organization action")),
        }
        self.project();
        Ok(profiles::ack("organization"))
    }
    pub fn values(&self) -> Value {
        Value::list(
            self.tags
                .iter()
                .map(|t| {
                    Value::record(vec![
                        Value::str(&t.id),
                        Value::str(&t.name),
                        Value::str(&t.color),
                    ])
                })
                .collect(),
        )
    }
    pub fn project(&mut self) {
        let index: BTreeMap<_, _> = self.tags.iter().map(|t| (&t.id, t.name.as_str())).collect();
        for m in &mut self.rows {
            m.tag = self
                .links
                .get(&m.id)
                .into_iter()
                .flatten()
                .filter_map(|k| index.get(k).copied())
                .collect::<Vec<_>>()
                .join(", ");
        }
    }
    pub fn change(&mut self, op: &str, args: &[Value]) -> Result<Value, DataError> {
        let arg = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or("").trim();
        let key = arg(0);
        match op {
            "machineProfilePut" => {
                profiles::put(&mut self.rows, args)?;
                let colors = serde_json::from_str::<BTreeMap<String, String>>(arg(11)).ok();
                let mut ids = vec![];
                for name in arg(10).split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    let color = colors
                        .as_ref()
                        .and_then(|c| c.get(name))
                        .map(String::as_str)
                        .unwrap_or(if colors.is_some() { "Blue" } else { arg(11) });
                    let id = self.ensure(name, color);
                    if !ids.contains(&id) {
                        ids.push(id)
                    }
                }
                self.links.insert(key.into(), ids);
            }
            "machineProfileDelete" => {
                profiles::delete(&mut self.rows, args)?;
                self.links.remove(key);
            }
            "machineProfilePatch" => return profiles::patch(&mut self.rows, args),
            "tagChange" => {
                let id = arg(1);
                let name = arg(2);
                let color = arg(3);
                let pos = self.tags.iter().position(|t| t.id == id);
                if key == "save" {
                    if name.is_empty()
                        || name.contains(',')
                        || self
                            .tags
                            .iter()
                            .any(|t| t.id != id && t.name.to_lowercase() == name.to_lowercase())
                    {
                        return Err(error("Choose a unique tag name"));
                    }
                    if id.is_empty() {
                        self.ensure(name, color);
                    } else if let Some(i) = pos {
                        self.tags[i].name = name.into();
                        self.tags[i].color = color.into();
                    } else {
                        return Err(error("Missing tag"));
                    }
                } else {
                    let i = pos.ok_or_else(|| error("Missing tag"))?;
                    match key {
                        "delete" => {
                            self.tags.remove(i);
                            for v in self.links.values_mut() {
                                v.retain(|k| k != id)
                            }
                        }
                        "up" => self.tags.swap(i, i.saturating_sub(1)),
                        "down" => {
                            let last = self.tags.len() - 1;
                            self.tags.swap(i, (i + 1).min(last))
                        }
                        "toggle" if self.rows.iter().any(|m| m.id == name) => {
                            let v = self.links.entry(name.into()).or_default();
                            if v.iter().any(|k| k == id) {
                                v.retain(|k| k != id)
                            } else {
                                v.push(id.into())
                            }
                        }
                        _ => return Err(error("Invalid tag action")),
                    }
                }
            }
            _ => return Err(error("Invalid catalog action")),
        }
        self.project();
        Ok(profiles::ack(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(c: &mut Catalog, command: &str) {
        c.organize(&[Value::str(command)]).unwrap();
    }
    fn view(c: &Catalog, query: &str, filter: &str) -> serde_json::Value {
        let Value::Record(fields) = c
            .sidebar(&[Value::str(query), Value::str(filter), Value::str("yes")])
            .unwrap()
        else {
            panic!()
        };
        serde_json::from_str(fields[0].as_str().unwrap()).unwrap()
    }
    #[test]
    fn draft_colors_survive_save_and_unassign() {
        let mut catalog = Catalog::default();
        let save = |c: &mut Catalog, labels: &str| {
            c.change(
                "machineProfilePut",
                &[
                    Value::str("test"),
                    Value::str("Desk"),
                    Value::str("bridge"),
                    Value::str("REMOTE"),
                    Value::str("BRIDGE"),
                    Value::str("Keep notes"),
                    Value::str("symbol:link"),
                    Value::str(""),
                    Value::Bool(false),
                    Value::Bool(false),
                    Value::str(labels),
                    Value::str(r##"{"Coral":"#EF7755","Lab":"Green"}"##),
                ],
            )
            .unwrap();
        };
        save(&mut catalog, "Coral, Lab");
        let mut catalog: Catalog =
            serde_json::from_slice(&serde_json::to_vec(&catalog).unwrap()).unwrap();
        assert_eq!(
            view(&catalog, "color:#ef7755", "")["machines"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        save(&mut catalog, "Lab");
        assert_eq!(catalog.tags.len(), 2);
        assert_eq!(catalog.rows.len(), 1);
        assert_eq!(catalog.rows[0].summary, "Keep notes");
        assert_eq!(catalog.links["test"].len(), 1);
        assert_eq!(
            view(&catalog, "color:#ef7755", "")["machines"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            view(&catalog, "green", "")["machines"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn migrate_edit_restart_remove_and_delete() {
        let mut c = Catalog::legacy(profiles::seed());
        let mid = c.rows[1].id.clone();
        let icon = c.rows[1].icon.clone();
        let first = c.rows[0].id.clone();
        let original_tag = c.rows[0].tag.clone();
        run(&mut c, &format!("create|{first}|Studio|Red"));
        run(&mut c, &format!("create|{mid}|studio|Blue"));
        let id = c.tags.last().unwrap().id.clone();
        run(&mut c, &format!("assign|{mid}|{id}"));
        assert_eq!(c.links[&mid].len(), 2);
        run(&mut c, &format!("rename|{id}|Production|Purple"));
        run(&mut c, &format!("move|{id}|tag-1"));
        assert_eq!(
            view(&c, "Production", &id)["machines"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            view(&c, "tag:production", "")["machines"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            view(&c, "color:purple", "")["machines"],
            view(&c, "", "color:Purple")["machines"]
        );
        let mut c: Catalog = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        c.project();
        assert_eq!(c.tags[0].id, id);
        assert_eq!(c.tags[0].color, "Purple");
        run(&mut c, &format!("toggle|{mid}|{id}"));
        assert_eq!(view(&c, "", &id)["machines"].as_array().unwrap().len(), 1);
        run(&mut c, &format!("delete|{id}"));
        assert!(c.links.values().all(|ids| !ids.contains(&id)));
        assert_eq!(c.rows[1].icon, icon);
        assert_eq!(c.rows[0].tag, original_tag);
        assert!(c.organize(&[Value::str("delete|missing")]).is_err());
    }
    #[test]
    fn large_catalog_sort_search_and_pin_limit() {
        let sample = profiles::seed()[0].clone();
        let mut c = Catalog::legacy(
            (0..2000)
                .rev()
                .map(|i| {
                    let mut m = sample.clone();
                    m.id = format!("m{i}");
                    m.name = format!("Machine {i:04}");
                    m.pinned = i < 6;
                    m.tag = if i % 2 == 0 { "Beta" } else { "Alpha" }.into();
                    m
                })
                .collect(),
        );
        let snap = view(&c, "", "");
        assert_eq!(snap["machines"][0]["name"], "Machine 0001");
        assert_eq!(snap["machines"].as_array().unwrap().len(), 2000);
        assert_eq!(
            view(&c, "Beta", "tag-2")["machines"]
                .as_array()
                .unwrap()
                .len(),
            1000
        );
        assert!(c
            .change(
                "machineProfilePatch",
                &[Value::str("m9"), Value::str("pinned"), Value::str("true")]
            )
            .is_err());
    }

    #[test]
    fn migrates_exact2_v1_via_serde_with_unicode_and_clears_stale_running() {
        let fixture = r#"{
            "version": 1,
            "profiles": [
                {"id": "apple-container", "name": "Apple · Container 🚀", "subtitle": "bridge · local", "kind": "REMOTE", "scope": "CONTAINER", "summary": "Emoji ok ✓", "icon": "symbol:shippingbox", "thumbnail": "assets/thumbs/vm.png", "running": true, "pinned": true, "tag": "Local, Untinted"}
            ],
            "tags": [
                {"id": "tag-1", "name": "Local", "color": "Blue"},
                {"id": "tag-2", "name": "Untinted", "color": "Gray"}
            ],
            "nextTag": 2
        }"#;
        let c = Catalog::from_v2_bytes(fixture.as_bytes()).expect("valid v2 fixture");
        assert_eq!(c.rows.len(), 1);
        assert_eq!(c.rows[0].name, "Apple · Container 🚀");
        assert_eq!(c.rows[0].summary, "Emoji ok ✓");
        assert!(!c.rows[0].running, "stale running flag must be cleared");
        assert_eq!(c.tags.len(), 2);
        assert_eq!(c.tags[1].color, "Gray");
        assert_eq!(c.links["apple-container"], vec!["tag-1", "tag-2"]);
        assert_eq!(c.next, 2);
    }

    #[test]
    fn rejects_invalid_v2_inputs_without_fallback() {
        assert!(Catalog::from_v2_bytes(b"{corrupt").is_err());
        assert!(Catalog::from_v2_bytes(br#"{"version": 2, "profiles": []}"#).is_err());
        assert!(Catalog::from_v2_bytes(
            br#"{"version": 1, "profiles": [
                {"id": "dup", "name": "A", "subtitle": "", "kind": "REMOTE", "scope": "", "summary": "", "icon": "", "thumbnail": "", "running": false, "pinned": false, "tag": ""},
                {"id": "dup", "name": "B", "subtitle": "", "kind": "REMOTE", "scope": "", "summary": "", "icon": "", "thumbnail": "", "running": false, "pinned": false, "tag": ""}
            ]}"#
        )
        .is_err());
        assert!(Catalog::from_v2_bytes(
            br#"{"version": 1, "profiles": [], "tags": [
                {"id": "tag-1", "name": "A", "color": "Blue"},
                {"id": "tag-1", "name": "B", "color": "Red"}
            ]}"#
        )
        .is_err());
    }
}
