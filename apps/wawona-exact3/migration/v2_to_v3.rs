//! Versioned Exact 2 (`app:/data/machines.json`, version 1) to Exact 3
//! (`state catalogState`, schemaVersion 3) catalog migration.
//!
//! Zero external dependencies so it compiles and tests standalone with `rustc`.
//! Never mutates source files in place; writes atomically via temp file + rename.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

pub const APP_ID: &str = "com.aspauldingcode.wawona.exact";
pub const V2_VERSION: u64 = 1;
pub const V3_SCHEMA_VERSION: u64 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineProfile {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub kind: String,
    pub scope: String,
    pub summary: String,
    pub icon: String,
    pub thumbnail: String,
    pub running: bool,
    pub pinned: bool,
    pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineTag {
    pub id: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkEntry {
    pub id: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogV3 {
    pub app_id: String,
    pub schema_version: u64,
    pub profiles: Vec<MachineProfile>,
    pub tags: Vec<MachineTag>,
    pub links: Vec<LinkEntry>,
    pub next_tag: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationError {
    MissingSource(String),
    CorruptInput(String),
    UnsupportedVersion(u64),
    Io(String),
}

impl From<io::Error> for MigrationError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// Minimal strict JSON validation + field extraction (no silent fallback on corrupt data).
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self { s: input.as_bytes(), i: 0 }
    }
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn next(&mut self) -> Result<u8, MigrationError> {
        let b = self.peek().ok_or_else(|| MigrationError::CorruptInput("unexpected EOF".into()))?;
        self.i += 1;
        Ok(b)
    }
    fn expect(&mut self, ch: u8) -> Result<(), MigrationError> {
        let b = self.next()?;
        if b != ch {
            return Err(MigrationError::CorruptInput(format!("expected '{}' got '{}'", ch as char, b as char)));
        }
        Ok(())
    }
    fn parse(&mut self) -> Result<Json, MigrationError> {
        self.ws();
        let v = match self.peek().ok_or_else(|| MigrationError::CorruptInput("empty input".into()))? {
            b'{' => self.obj(),
            b'[' => self.arr(),
            b'"' => Ok(Json::Str(self.str()?)),
            b't' => { self.lit(b"true")?; Ok(Json::Bool(true)) }
            b'f' => { self.lit(b"false")?; Ok(Json::Bool(false)) }
            b'n' => { self.lit(b"null")?; Ok(Json::Null) }
            b'-' | b'0'..=b'9' => self.num(),
            other => Err(MigrationError::CorruptInput(format!("unexpected byte '{}'", other as char))),
        }?;
        self.ws();
        Ok(v)
    }
    fn lit(&mut self, word: &[u8]) -> Result<(), MigrationError> {
        for &w in word {
            self.expect(w)?;
        }
        Ok(())
    }
    fn str(&mut self) -> Result<String, MigrationError> {
        self.expect(b'"')?;
        let mut bytes: Vec<u8> = Vec::new();
        loop {
            let b = self.next()?;
            match b {
                b'"' => {
                    return String::from_utf8(bytes)
                        .map_err(|_| MigrationError::CorruptInput("invalid utf-8 in string".into()));
                }
                b'\\' => {
                    let esc = self.next()?;
                    match esc {
                        b'"' => bytes.push(b'"'),
                        b'\\' => bytes.push(b'\\'),
                        b'/' => bytes.push(b'/'),
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'u' => {
                            let mut code = 0u32;
                            for _ in 0..4 {
                                let d = self.next()?;
                                let v = (d as char).to_digit(16)
                                    .ok_or_else(|| MigrationError::CorruptInput("bad unicode escape".into()))?;
                                code = (code << 4) | v;
                            }
                            let c = char::from_u32(code)
                                .ok_or_else(|| MigrationError::CorruptInput("invalid scalar".into()))?;
                            let mut buf = [0u8; 4];
                            bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return Err(MigrationError::CorruptInput("invalid escape".into())),
                    }
                }
                c => bytes.push(c),
            }
        }
    }
    fn num(&mut self) -> Result<Json, MigrationError> {
        let start = self.i;
        if self.peek() == Some(b'-') { self.i += 1; }
        while self.i < self.s.len() && self.s[self.i].is_ascii_digit() { self.i += 1; }
        if self.peek() == Some(b'.') {
            self.i += 1;
            while self.i < self.s.len() && self.s[self.i].is_ascii_digit() { self.i += 1; }
        }
        let raw = std::str::from_utf8(&self.s[start..self.i])
            .map_err(|_| MigrationError::CorruptInput("bad number".into()))?;
        let n = raw.parse::<f64>()
            .map_err(|_| MigrationError::CorruptInput("invalid number".into()))?;
        Ok(Json::Num(n))
    }
    fn arr(&mut self) -> Result<Json, MigrationError> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.ws();
        if self.peek() == Some(b']') { self.i += 1; return Ok(Json::Arr(items)); }
        loop {
            items.push(self.parse()?);
            self.ws();
            match self.next()? {
                b',' => continue,
                b']' => return Ok(Json::Arr(items)),
                _ => return Err(MigrationError::CorruptInput("expected ',' or ']'".into())),
            }
        }
    }
    fn obj(&mut self) -> Result<Json, MigrationError> {
        self.expect(b'{')?;
        let mut map = BTreeMap::new();
        self.ws();
        if self.peek() == Some(b'}') { self.i += 1; return Ok(Json::Obj(map)); }
        loop {
            self.ws();
            let k = self.str()?;
            self.ws();
            self.expect(b':')?;
            let v = self.parse()?;
            map.insert(k, v);
            self.ws();
            match self.next()? {
                b',' => continue,
                b'}' => return Ok(Json::Obj(map)),
                _ => return Err(MigrationError::CorruptInput("expected ',' or '}'".into())),
            }
        }
    }
}

fn get_str(obj: &BTreeMap<String, Json>, key: &str) -> String {
    match obj.get(key) {
        Some(Json::Str(s)) => s.clone(),
        _ => String::new(),
    }
}

fn get_bool(obj: &BTreeMap<String, Json>, key: &str) -> bool {
    matches!(obj.get(key), Some(Json::Bool(true)))
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn migrate_json(raw: &str) -> Result<CatalogV3, MigrationError> {
    let mut parser = Parser::new(raw);
    let root = parser.parse()?;
    if parser.i != parser.s.len() {
        return Err(MigrationError::CorruptInput("trailing content after JSON".into()));
    }
    let obj = match root {
        Json::Obj(m) => m,
        _ => return Err(MigrationError::CorruptInput("root must be object".into())),
    };

    // Idempotent: accept either Exact 2 `version: 1` or already-migrated Exact 3 `schemaVersion: 3`.
    let is_v3 = match obj.get("schemaVersion") {
        Some(Json::Num(n)) if *n as u64 == V3_SCHEMA_VERSION => true,
        Some(Json::Num(n)) => return Err(MigrationError::UnsupportedVersion(*n as u64)),
        _ => false,
    };
    if !is_v3 {
        match obj.get("version") {
            Some(Json::Num(n)) if *n as u64 == V2_VERSION => {}
            Some(Json::Num(n)) => return Err(MigrationError::UnsupportedVersion(*n as u64)),
            _ => return Err(MigrationError::CorruptInput("missing version field".into())),
        }
    }

    let raw_profiles = match obj.get("profiles") {
        Some(Json::Arr(a)) => a,
        _ => return Err(MigrationError::CorruptInput("profiles must be array".into())),
    };
    let mut profiles = Vec::with_capacity(raw_profiles.len());
    for item in raw_profiles {
        let p = match item {
            Json::Obj(m) => m,
            _ => return Err(MigrationError::CorruptInput("profile entry must be object".into())),
        };
        let id = get_str(p, "id");
        let name = get_str(p, "name");
        if id.is_empty() || name.is_empty() {
            return Err(MigrationError::CorruptInput("profile missing id or name".into()));
        }
        profiles.push(MachineProfile {
            id,
            name,
            subtitle: get_str(p, "subtitle"),
            kind: {
                let k = get_str(p, "kind");
                if k.is_empty() { "REMOTE".into() } else { k }
            },
            scope: get_str(p, "scope"),
            summary: get_str(p, "summary"),
            icon: get_str(p, "icon"),
            thumbnail: get_str(p, "thumbnail"),
            running: get_bool(p, "running"),
            pinned: get_bool(p, "pinned"),
            tag: get_str(p, "tag"),
        });
    }

    let mut tags = Vec::new();
    let mut next_tag = match obj.get("nextTag") {
        Some(Json::Num(n)) if *n >= 0.0 => *n as u64,
        _ => 0,
    };
    let mut seen_tag_ids = BTreeSet::new();
    if let Some(Json::Arr(raw_tags)) = obj.get("tags") {
        for item in raw_tags {
            let t = match item {
                Json::Obj(m) => m,
                _ => return Err(MigrationError::CorruptInput("tag entry must be object".into())),
            };
            let id = get_str(t, "id");
            let name = get_str(t, "name");
            let color = {
                let c = get_str(t, "color");
                if c.is_empty() { "Gray".into() } else { c }
            };
            if id.is_empty() || name.is_empty() {
                return Err(MigrationError::CorruptInput("tag missing id or name".into()));
            }
            if !seen_tag_ids.insert(id.clone()) {
                return Err(MigrationError::CorruptInput(format!("duplicate tag id {id}")));
            }
            if let Some(suffix) = id.strip_prefix("tag-") {
                if let Ok(n) = suffix.parse::<u64>() {
                    next_tag = next_tag.max(n);
                }
            }
            tags.push(MachineTag { id, name, color });
        }
    }

    // Build normalized links map from existing tags + any comma-separated profile tags.
    let mut links = Vec::new();
    for p in &profiles {
        let mut tag_ids = Vec::new();
        for raw_name in p.tag.split(',') {
            let name = raw_name.trim();
            if name.is_empty() { continue; }
            let existing = tags.iter().find(|t| t.name.eq_ignore_ascii_case(name)).map(|t| t.id.clone());
            let tid = if let Some(id) = existing {
                id
            } else {
                next_tag += 1;
                let id = format!("tag-{next_tag}");
                tags.push(MachineTag { id: id.clone(), name: name.into(), color: "Gray".into() });
                id
            };
            if !tag_ids.contains(&tid) {
                tag_ids.push(tid);
            }
        }
        links.push(LinkEntry { id: p.id.clone(), tags: tag_ids });
    }

    Ok(CatalogV3 {
        app_id: APP_ID.into(),
        schema_version: V3_SCHEMA_VERSION,
        profiles,
        tags,
        links,
        next_tag,
    })
}

pub fn serialize_v3(c: &CatalogV3) -> String {
    let mut out = String::new();
    out.push('{');
    out.push_str(&format!("\"appId\":{},\"schemaVersion\":{},\"profiles\":[", json_escape(&c.app_id), c.schema_version));
    for (i, p) in c.profiles.iter().enumerate() {
        if i > 0 { out.push(','); }
        out.push_str(&format!(
            "{{\"id\":{},\"name\":{},\"subtitle\":{},\"kind\":{},\"scope\":{},\"summary\":{},\"icon\":{},\"thumbnail\":{},\"running\":{},\"pinned\":{},\"tag\":{}}}",
            json_escape(&p.id), json_escape(&p.name), json_escape(&p.subtitle),
            json_escape(&p.kind), json_escape(&p.scope), json_escape(&p.summary),
            json_escape(&p.icon), json_escape(&p.thumbnail), p.running, p.pinned, json_escape(&p.tag),
        ));
    }
    out.push_str("],\"tags\":[");
    for (i, t) in c.tags.iter().enumerate() {
        if i > 0 { out.push(','); }
        out.push_str(&format!(
            "{{\"id\":{},\"name\":{},\"color\":{}}}",
            json_escape(&t.id), json_escape(&t.name), json_escape(&t.color),
        ));
    }
    out.push_str("],\"links\":[");
    for (i, l) in c.links.iter().enumerate() {
        if i > 0 { out.push(','); }
        let tids: Vec<String> = l.tags.iter().map(|t| json_escape(t)).collect();
        out.push_str(&format!("{{\"id\":{},\"tags\":[{}]}}", json_escape(&l.id), tids.join(",")));
    }
    out.push_str(&format!("],\"nextTag\":{}}}", c.next_tag));
    out
}

/// Migrates `src` to `dst` atomically. On error, `dst` is never modified or truncated.
pub fn migrate_file(src: &Path, dst: &Path) -> Result<CatalogV3, MigrationError> {
    if !src.exists() {
        return Err(MigrationError::MissingSource(src.display().to_string()));
    }
    let raw = fs::read_to_string(src)?;
    let v3 = migrate_json(&raw)?;
    let payload = serialize_v3(&v3);
    let tmp = dst.with_extension("json.tmp");
    fs::write(&tmp, payload.as_bytes())?;
    fs::rename(&tmp, dst)?;
    Ok(v3)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXACT2_FIXTURE: &str = r#"{
        "version": 1,
        "profiles": [
            {"id": "apple-container", "name": "Apple Container", "subtitle": "Apple Container · bridge", "kind": "REMOTE", "scope": "CONTAINER", "summary": "Guest agent.", "icon": "symbol:shippingbox", "thumbnail": "assets/thumbs/vm.png", "running": false, "pinned": true, "tag": "Local, Untinted"},
            {"id": "desk", "name": "Desktop Linux", "subtitle": "pairing helper · bridge", "kind": "REMOTE", "scope": "HELPER", "summary": "Trusted desktop.", "icon": "symbol:desktopcomputer", "thumbnail": "assets/thumbs/native.png", "running": false, "pinned": false, "tag": "Home"}
        ],
        "tags": [
            {"id": "tag-1", "name": "Local", "color": "Blue"},
            {"id": "tag-2", "name": "Home", "color": "Green"},
            {"id": "tag-3", "name": "Untinted", "color": "Gray"}
        ],
        "nextTag": 3
    }"#;

    #[test]
    fn migrates_exact2_fixture_preserving_profiles_tags_and_links() {
        let v3 = migrate_json(EXACT2_FIXTURE).expect("migration succeeds");
        assert_eq!(v3.app_id, APP_ID);
        assert_eq!(v3.schema_version, V3_SCHEMA_VERSION);
        assert_eq!(v3.profiles.len(), 2);
        assert_eq!(v3.profiles[0].scope, "CONTAINER");
        assert_eq!(v3.tags.len(), 3);
        assert_eq!(v3.tags[2].color, "Gray");
        assert_eq!(v3.links[0].tags, vec!["tag-1", "tag-3"]);
        assert_eq!(v3.links[1].tags, vec!["tag-2"]);
        assert_eq!(v3.next_tag, 3);
    }

    #[test]
    fn migration_is_idempotent() {
        let first = migrate_json(EXACT2_FIXTURE).unwrap();
        let serialized = serialize_v3(&first);
        let second = migrate_json(&serialized).unwrap();
        assert_eq!(first, second);
        assert_eq!(serialized, serialize_v3(&second));
    }

    #[test]
    fn rejects_corrupt_json_without_overwriting_target() {
        let dir = std::env::temp_dir().join("wawona_mig_corrupt_test");
        let _ = fs::create_dir_all(&dir);
        let src = dir.join("bad.json");
        let dst = dir.join("target.json");
        fs::write(&src, "{not valid json").unwrap();
        fs::write(&dst, "SENTINEL_KEEP").unwrap();
        let err = migrate_file(&src, &dst).unwrap_err();
        assert!(matches!(err, MigrationError::CorruptInput(_)));
        assert_eq!(fs::read_to_string(&dst).unwrap(), "SENTINEL_KEEP");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn handles_missing_source_explicitly() {
        let dir = std::env::temp_dir().join("wawona_mig_missing_test");
        let _ = fs::create_dir_all(&dir);
        let src = dir.join("does_not_exist.json");
        let dst = dir.join("target.json");
        let err = migrate_file(&src, &dst).unwrap_err();
        assert!(matches!(err, MigrationError::MissingSource(_)));
        assert!(!dst.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unsupported_schema_version() {
        let err = migrate_json(r#"{"version": 99, "profiles": []}"#).unwrap_err();
        assert_eq!(err, MigrationError::UnsupportedVersion(99));
    }
}
