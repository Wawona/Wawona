//! Bounded, transport-independent local-first sync proof.
//! This is not a device pairing protocol, key store, or production catalog.
use automerge::{AutoCommit, ROOT, ReadDoc, transaction::Transactable};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_BYTES: usize = 1_048_576;
const MAX_OPS: usize = 4096;
const MAX_PARENTS: usize = 64;
const DOMAIN: &[u8] = b"Wawona sync snapshot\0v1";
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Limit,
    Storage,
    Authentication,
    Conflict,
    Deleted,
    Random,
}
type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Profile(String),
    Settings,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    System,
    Light,
    Dark,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Name(String),
    Host(String),
    Port(u16),
    Username(String),
    Pinned(bool),
    Theme(Theme),
    Tags(Vec<String>),
    ClipboardEnabled(bool),
    Deleted,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    target: Target,
    intent: Intent,
    parents: Vec<String>,
}
type Ops = BTreeMap<String, Operation>;

fn id_ok(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
pub fn new_profile_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| Error::Random)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn text_ok(s: &str, n: usize) -> bool {
    !s.is_empty() && s.len() <= n && !s.chars().any(char::is_control)
}
impl Intent {
    fn slot(&self) -> u8 {
        match self {
            Self::Name(_) => 0,
            Self::Host(_) => 1,
            Self::Port(_) => 2,
            Self::Username(_) => 3,
            Self::Pinned(_) => 4,
            Self::Theme(_) => 5,
            Self::ClipboardEnabled(_) => 6,
            Self::Deleted => 7,
            Self::Tags(_) => 8,
        }
    }
    fn valid(&self, target: &Target) -> bool {
        match (target, self) {
            (Target::Profile(id), i) if id_ok(id) => match i {
                Self::Name(v) => text_ok(v, 128),
                Self::Host(v) => {
                    text_ok(v, 253)
                        && v.bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b".:-_[]".contains(&c))
                }
                Self::Port(v) => *v > 0,
                Self::Username(v) => {
                    text_ok(v, 64)
                        && v.bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
                }
                Self::Tags(ids) => {
                    ids.len() <= 64
                        && ids.iter().all(|id| id_ok(id))
                        && ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
                }
                Self::Pinned(_) | Self::Deleted => true,
                _ => false,
            },
            (Target::Settings, Self::Theme(_) | Self::ClipboardEnabled(_)) => true,
            _ => false,
        }
    }
}
fn read_ops(doc: &AutoCommit) -> Result<Ops> {
    let mut ops = Ops::new();
    for key in doc.keys(ROOT) {
        if ops.len() >= MAX_OPS {
            return Err(Error::Limit);
        }
        if !id_ok(&key) {
            return Err(Error::Invalid);
        }
        let vals = doc.get_all(ROOT, &key).map_err(|_| Error::Storage)?;
        let json = vals
            .first()
            .ok_or(Error::Invalid)?
            .0
            .as_str()
            .ok_or(Error::Invalid)?;
        if vals.iter().any(|(value, _)| value.as_str() != Some(json)) {
            return Err(Error::Conflict);
        }
        if json.len() > 16_384 {
            return Err(Error::Limit);
        }
        let op: Operation = serde_json::from_str(json).map_err(|_| Error::Invalid)?;
        if !op.intent.valid(&op.target) {
            return Err(Error::Invalid);
        }
        if op.parents.len() > MAX_PARENTS {
            return Err(Error::Limit);
        }
        let set: BTreeSet<_> = op.parents.iter().collect();
        if set.len() != op.parents.len() || set.contains(&key) {
            return Err(Error::Invalid);
        }
        ops.insert(key, op);
    }
    // Validate references and DAG without recursive traversal.
    let mut pending: BTreeMap<&str, usize> = BTreeMap::new();
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (id, op) in &ops {
        pending.insert(id, op.parents.len());
        for parent in &op.parents {
            let prev = ops.get(parent).ok_or(Error::Invalid)?;
            if prev.target != op.target || prev.intent.slot() != op.intent.slot() {
                return Err(Error::Invalid);
            }
            children.entry(parent).or_default().push(id);
        }
    }
    let mut ready: Vec<_> = pending
        .iter()
        .filter_map(|(id, n)| (*n == 0).then_some(*id))
        .collect();
    let mut processed = 0;
    while let Some(id) = ready.pop() {
        processed += 1;
        for child in children.get(id).into_iter().flatten() {
            let n = pending.get_mut(child).ok_or(Error::Invalid)?;
            *n -= 1;
            if *n == 0 {
                ready.push(child);
            }
        }
    }
    if processed != ops.len() {
        return Err(Error::Invalid);
    }
    Ok(ops)
}
fn wire_bytes(ops: &Ops) -> Result<Vec<u8>> {
    let raw = serde_json::to_vec(&ops.iter().collect::<Vec<_>>()).map_err(|_| Error::Invalid)?;
    if raw.len() > MAX_BYTES {
        return Err(Error::Limit);
    }
    Ok(raw)
}
fn maximal<'a>(ops: &'a Ops, target: &Target, slot: u8) -> Vec<(&'a String, &'a Operation)> {
    let selected: Vec<_> = ops
        .iter()
        .filter(|(_, op)| &op.target == target && op.intent.slot() == slot)
        .collect();
    let parents: BTreeSet<_> = selected
        .iter()
        .flat_map(|(_, op)| op.parents.iter())
        .collect();
    selected
        .into_iter()
        .filter(|(id, _)| !parents.contains(id))
        .collect()
}
fn deleted(ops: &Ops, target: &Target) -> bool {
    ops.values()
        .any(|op| &op.target == target && op.intent == Intent::Deleted)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldState {
    Missing,
    Value(Intent),
    Conflict(Vec<Intent>),
    Deleted,
}
#[derive(Clone)]
pub struct Document {
    doc: AutoCommit,
}
impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}
impl Document {
    pub fn new() -> Self {
        Self {
            doc: AutoCommit::new(),
        }
    }
    pub fn fork(&mut self) -> Self {
        Self {
            doc: self.doc.fork(),
        }
    }
    pub fn set(&mut self, target: Target, intent: Intent) -> Result<()> {
        self.write(target, intent, None)
    }
    /// Explicit conflict resolution; stale observed states are refused.
    pub fn resolve(&mut self, target: Target, intent: Intent, observed: Vec<Intent>) -> Result<()> {
        self.write(target, intent, Some(observed))
    }
    fn write(
        &mut self,
        target: Target,
        intent: Intent,
        observed: Option<Vec<Intent>>,
    ) -> Result<()> {
        if !intent.valid(&target) {
            return Err(Error::Invalid);
        }
        let ops = read_ops(&self.doc)?;
        if deleted(&ops, &target) {
            return Err(Error::Deleted);
        }
        if ops.len() >= MAX_OPS {
            return Err(Error::Limit);
        }
        let prior = maximal(&ops, &target, intent.slot());
        let current = self.field(&target, &intent)?;
        match (current, observed) {
            (FieldState::Conflict(actual), Some(expected)) if actual == expected => (),
            (FieldState::Conflict(_), _) | (_, Some(_)) => return Err(Error::Conflict),
            _ => (),
        }
        if prior.len() > MAX_PARENTS {
            return Err(Error::Limit);
        }
        let parents = prior.into_iter().map(|(id, _)| id.clone()).collect();
        let op = Operation {
            target,
            intent,
            parents,
        };
        let id = new_profile_id()?;
        if ops.contains_key(&id) {
            return Err(Error::Random);
        }
        let json = serde_json::to_string(&op).map_err(|_| Error::Invalid)?;
        let mut next = self.doc.clone();
        next.put(ROOT, id, json).map_err(|_| Error::Storage)?;
        wire_bytes(&read_ops(&next)?)?;
        self.doc = next;
        Ok(())
    }
    pub fn field(&self, target: &Target, example: &Intent) -> Result<FieldState> {
        let ops = read_ops(&self.doc)?;
        if deleted(&ops, target) {
            return Ok(FieldState::Deleted);
        }
        let mut states = vec![];
        for (_, op) in maximal(&ops, target, example.slot()) {
            if !states.contains(&op.intent) {
                states.push(op.intent.clone());
            }
        }
        Ok(match states.len() {
            0 => FieldState::Missing,
            1 => FieldState::Value(states.remove(0)),
            _ => FieldState::Conflict(states),
        })
    }
    pub fn merge(&mut self, other: &mut Self) -> Result<()> {
        let before = read_ops(&self.doc)?;
        let incoming = read_ops(&other.doc)?;
        let mut union = before.clone();
        for (id, op) in incoming {
            if let Some(old) = union.insert(id, op.clone()) {
                if old != op {
                    return Err(Error::Conflict);
                }
            }
        }
        if union.len() > MAX_OPS {
            return Err(Error::Limit);
        }
        let mut next = self.doc.clone();
        next.merge(&mut other.doc).map_err(|_| Error::Storage)?;
        if read_ops(&next)? != union {
            return Err(Error::Invalid);
        }
        wire_bytes(&read_ops(&next)?)?;
        self.doc = next;
        Ok(())
    }
    /// Account context is a stable opaque ID, not a username or email.
    /// Caller manages an independently random 256-bit account key.
    pub fn seal(&mut self, account: &[u8; 16], key: &[u8; 32]) -> Result<Vec<u8>> {
        let ops = read_ops(&self.doc)?;
        // Wire format has no Automerge history or compressed container. A
        // bounded JSON sequence keeps imported operations strictly typed.
        let raw = wire_bytes(&ops)?;
        let mut nonce = [0u8; 24];
        OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| Error::Random)?;
        let aad = [DOMAIN, account].concat();
        let ciphertext = XChaCha20Poly1305::new(key.into())
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: &raw,
                    aad: &aad,
                },
            )
            .map_err(|_| Error::Authentication)?;
        let mut sealed = Vec::with_capacity(25 + ciphertext.len());
        sealed.push(1);
        sealed.extend(nonce);
        sealed.extend(ciphertext);
        Ok(sealed)
    }
    pub fn open(account: &[u8; 16], key: &[u8; 32], sealed: &[u8]) -> Result<Self> {
        if sealed.len() > MAX_BYTES + 41 {
            return Err(Error::Limit);
        }
        if sealed.len() < 41 || sealed[0] != 1 {
            return Err(Error::Invalid);
        }
        let aad = [DOMAIN, account].concat();
        let raw = XChaCha20Poly1305::new(key.into())
            .decrypt(
                XNonce::from_slice(&sealed[1..25]),
                Payload {
                    msg: &sealed[25..],
                    aad: &aad,
                },
            )
            .map_err(|_| Error::Authentication)?;
        let entries: Vec<(String, Operation)> =
            serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
        if entries.len() > MAX_OPS {
            return Err(Error::Limit);
        }
        let mut ids = BTreeSet::new();
        let mut doc = AutoCommit::new();
        for (id, op) in entries {
            if !ids.insert(id.clone()) || !id_ok(&id) || !op.intent.valid(&op.target) {
                return Err(Error::Invalid);
            }
            let json = serde_json::to_string(&op).map_err(|_| Error::Invalid)?;
            doc.put(ROOT, id, json).map_err(|_| Error::Storage)?;
        }
        read_ops(&doc)?;
        Ok(Self { doc })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ACCOUNT: [u8; 16] = [7; 16];
    const KEY: [u8; 32] = [9; 32];
    fn val(s: &str) -> Intent {
        Intent::Name(s.into())
    }
    fn fixture() -> (Document, Target) {
        let mut d = Document::new();
        let p = Target::Profile(new_profile_id().unwrap());
        d.set(p.clone(), val("Synthetic laptop")).unwrap();
        (d, p)
    }
    #[test]
    fn three_devices_offline_and_idempotent() {
        let (mut a, p) = fixture();
        let mut b = Document::open(&ACCOUNT, &KEY, &a.seal(&ACCOUNT, &KEY).unwrap()).unwrap();
        let mut c = a.fork();
        let tag_id = new_profile_id().unwrap();
        c.set(p.clone(), Intent::Tags(vec![tag_id.clone()]))
            .unwrap();
        a.set(p.clone(), Intent::Pinned(true)).unwrap();
        b.set(p.clone(), Intent::Port(2222)).unwrap();
        c.set(Target::Settings, Intent::Theme(Theme::Dark)).unwrap();
        a.merge(&mut b).unwrap();
        c.merge(&mut a).unwrap();
        b.merge(&mut c).unwrap();
        a.merge(&mut c).unwrap();
        for d in [&a, &b, &c] {
            assert_eq!(
                d.field(&p, &Intent::Pinned(false)).unwrap(),
                FieldState::Value(Intent::Pinned(true))
            );
            assert_eq!(
                d.field(&p, &Intent::Port(1)).unwrap(),
                FieldState::Value(Intent::Port(2222))
            );
            assert_eq!(
                d.field(&p, &Intent::Tags(vec![])).unwrap(),
                FieldState::Value(Intent::Tags(vec![tag_id.clone()]))
            );
            assert_eq!(
                d.field(&Target::Settings, &Intent::Theme(Theme::Light))
                    .unwrap(),
                FieldState::Value(Intent::Theme(Theme::Dark))
            );
        }
        let before = read_ops(&a.doc).unwrap();
        a.merge(&mut c).unwrap();
        assert_eq!(before, read_ops(&a.doc).unwrap());
    }
    #[test]
    fn concurrent_conflict_must_be_resolved_explicitly() {
        let (mut a, p) = fixture();
        let mut b = a.fork();
        a.set(p.clone(), val("one")).unwrap();
        b.set(p.clone(), val("two")).unwrap();
        a.merge(&mut b).unwrap();
        let FieldState::Conflict(options) = a.field(&p, &val("")).unwrap() else {
            panic!("missing conflict")
        };
        assert_eq!(options.len(), 2);
        assert_eq!(a.set(p.clone(), val("three")), Err(Error::Conflict));
        assert_eq!(
            a.resolve(p.clone(), val("three"), vec![val("one")]),
            Err(Error::Conflict)
        );
        a.resolve(p.clone(), val("three"), options).unwrap();
        b.merge(&mut a).unwrap();
        assert_eq!(
            b.field(&p, &val("")).unwrap(),
            FieldState::Value(val("three"))
        );
    }
    #[test]
    fn tombstone_wins_against_concurrent_edits_and_replay() {
        let (mut a, p) = fixture();
        let mut b = a.fork();
        a.set(p.clone(), Intent::Deleted).unwrap();
        b.set(p.clone(), val("offline rename")).unwrap();
        let mut stale = b.fork();
        b.merge(&mut a).unwrap();
        a.merge(&mut b).unwrap();
        a.merge(&mut stale).unwrap();
        assert_eq!(a.field(&p, &val("")).unwrap(), FieldState::Deleted);
        assert_eq!(b.field(&p, &val("")).unwrap(), FieldState::Deleted);
        assert_eq!(a.set(p.clone(), val("resurrected")), Err(Error::Deleted));
        let fresh = Target::Profile(new_profile_id().unwrap());
        a.set(fresh.clone(), val("new identity")).unwrap();
        assert_ne!(p, fresh);
    }
    #[test]
    fn authenticated_envelope_roundtrip_and_negative_cases() {
        let (mut d, p) = fixture();
        let s = d.seal(&ACCOUNT, &KEY).unwrap();
        let t = d.seal(&ACCOUNT, &KEY).unwrap();
        assert_ne!(&s[1..25], &t[1..25]);
        assert_eq!(
            Document::open(&ACCOUNT, &KEY, &s)
                .unwrap()
                .field(&p, &val(""))
                .unwrap(),
            FieldState::Value(val("Synthetic laptop"))
        );
        let mut tampered = s.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(matches!(
            Document::open(&ACCOUNT, &KEY, &tampered),
            Err(Error::Authentication)
        ));
        assert!(matches!(
            Document::open(&ACCOUNT, &[8; 32], &s),
            Err(Error::Authentication)
        ));
        assert!(matches!(
            Document::open(&[8; 16], &KEY, &s),
            Err(Error::Authentication)
        ));
        assert!(matches!(
            Document::open(&ACCOUNT, &KEY, &s[..25]),
            Err(Error::Invalid)
        ));
        assert!(matches!(
            Document::open(&ACCOUNT, &KEY, &vec![0; MAX_BYTES + 42]),
            Err(Error::Limit)
        ));
    }
    fn raw_seal(raw: &[u8]) -> Vec<u8> {
        let mut nonce = [0u8; 24];
        OsRng.try_fill_bytes(&mut nonce).unwrap();
        let aad = [DOMAIN, &ACCOUNT].concat();
        let ct = XChaCha20Poly1305::new((&KEY).into())
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: raw,
                    aad: &aad,
                },
            )
            .unwrap();
        [vec![1], nonce.to_vec(), ct].concat()
    }
    #[test]
    fn strict_allowlist_refuses_secret_and_device_fields() {
        let id = "00112233445566778899aabbccddeeff";
        for field in [
            "password",
            "private_key",
            "host_trust",
            "local_path",
            "running",
            "device_preference",
        ] {
            let raw = format!(
                "[[\"{id}\",{{\"target\":{{\"profile\":\"{id}\"}},\"intent\":{{\"name\":\"X\"}},\"parents\":[],\"{field}\":\"leak\"}}]]"
            );
            assert!(matches!(
                Document::open(&ACCOUNT, &KEY, &raw_seal(raw.as_bytes())),
                Err(Error::Invalid)
            ));
        }
        let mut d = Document::new();
        assert_eq!(
            d.set(Target::Settings, Intent::Name("local".into())),
            Err(Error::Invalid)
        );
        assert_eq!(
            d.set(
                Target::Profile(id.into()),
                Intent::Host("/local/path".into())
            ),
            Err(Error::Invalid)
        );
        assert_eq!(
            d.set(Target::Profile(id.into()), Intent::Port(0)),
            Err(Error::Invalid)
        );
    }
    #[test]
    fn no_cross_field_parents_or_cycles_or_duplicate_ids() {
        let id = "00112233445566778899aabbccddeeff";
        let raw = format!(
            "[[\"{id}\",{{\"target\":{{\"profile\":\"{id}\"}},\"intent\":{{\"name\":\"X\"}},\"parents\":[\"{id}\"]}}]]"
        );
        assert!(matches!(
            Document::open(&ACCOUNT, &KEY, &raw_seal(raw.as_bytes())),
            Err(Error::Invalid)
        ));
        let op = format!(
            "[\"{id}\",{{\"target\":{{\"profile\":\"{id}\"}},\"intent\":{{\"name\":\"X\"}},\"parents\":[]}}]"
        );
        assert!(matches!(
            Document::open(&ACCOUNT, &KEY, &raw_seal(format!("[{op},{op}]").as_bytes())),
            Err(Error::Invalid)
        ));
        let two = "00112233445566778899aabbccddee00";
        let wrong_parent = format!(
            "[{op},[\"{two}\",{{\"target\":{{\"profile\":\"{id}\"}},\"intent\":{{\"port\":22}},\"parents\":[\"{id}\"]}}]]"
        );
        // Verify malformed-operation rejection is not merely a JSON parse failure.
        assert!(serde_json::from_str::<Vec<(String, Operation)>>(&wrong_parent).is_ok());
        assert!(matches!(
            Document::open(&ACCOUNT, &KEY, &raw_seal(wrong_parent.as_bytes())),
            Err(Error::Invalid)
        ));
        let excessive = format!("[{}]", vec![op; MAX_OPS + 1].join(","));
        assert!(excessive.len() <= MAX_BYTES);
        assert!(matches!(
            Document::open(&ACCOUNT, &KEY, &raw_seal(excessive.as_bytes())),
            Err(Error::Limit)
        ));
    }
}
