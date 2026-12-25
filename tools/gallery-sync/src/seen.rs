//! Bounded recent-message acknowledgement. Only this actor's 👀 PUT exists.
//! Separate private cursor/metadata; does not change frozen historical state.
use super::*;
use crate::live::{self, ApiMessage, LiveConfig, Locator, Response};
use std::time::{Duration, Instant};
const API: &str = "https://discord.com/api/v10";
const PAGE: usize = 20;
const MAX_PAGES: usize = 4;
const MAX_METADATA: usize = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 40_000;

#[derive(Clone, Eq, PartialEq)]
pub enum SeenRequest {
    Identity,
    Channel(String),
    Message(String, String),
    Recent(String, Option<String>),
    PutSeen(String, String),
}
pub trait SeenTransport {
    fn send(&mut self, r: &SeenRequest) -> Result<Response>;
    fn wait(&mut self, d: Duration) -> Result<()>;
}
struct HttpsSeen {
    api: ureq::Agent,
    token: String,
    channel: String,
    deadline: Instant,
}
impl HttpsSeen {
    fn new(token: String, channel: String) -> Result<Self> {
        require(
            !token.is_empty()
                && token.len() <= 512
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "invalid bot credential",
        )?;
        require(snowflake(&channel).is_some(), "invalid configured channel")?;
        Ok(Self {
            api: ureq::Agent::new_with_config(
                ureq::Agent::config_builder()
                    .http_status_as_error(false)
                    .max_redirects(0)
                    .max_redirects_will_error(true)
                    .proxy(None)
                    .timeout_global(Some(Duration::from_secs(15)))
                    .user_agent("DiscordBot (https://github.com/Wawona/Wawona, 1.0)")
                    .build(),
            ),
            token,
            channel,
            deadline: Instant::now() + Duration::from_secs(120),
        })
    }
    fn check_channel(&self, c: &str) -> Result<()> {
        require(c == self.channel, "seen request outside configured channel")
    }
}
impl SeenTransport for HttpsSeen {
    fn send(&mut self, r: &SeenRequest) -> Result<Response> {
        require(
            Instant::now() + Duration::from_secs(15) <= self.deadline,
            "seen sync deadline reached",
        )?;
        let auth = format!("Bot {}", self.token);
        let mut response = match r {
            SeenRequest::Identity => self
                .api
                .get(&format!("{API}/users/@me"))
                .header("Authorization", &auth)
                .header("Accept-Encoding", "identity")
                .call(),
            SeenRequest::Channel(c) => {
                self.check_channel(c)?;
                self.api
                    .get(&format!("{API}/channels/{c}"))
                    .header("Authorization", &auth)
                    .header("Accept-Encoding", "identity")
                    .call()
            }
            SeenRequest::Message(c, m) => {
                self.check_channel(c)?;
                require(snowflake(m).is_some(), "invalid message id")?;
                self.api
                    .get(&format!("{API}/channels/{c}/messages/{m}"))
                    .header("Authorization", &auth)
                    .header("Accept-Encoding", "identity")
                    .call()
            }
            SeenRequest::Recent(c, b) => {
                self.check_channel(c)?;
                require(
                    b.as_ref().is_none_or(|v| snowflake(v).is_some()),
                    "invalid recent cursor",
                )?;
                self.api
                    .get(&format!(
                        "{API}/channels/{c}/messages?limit={PAGE}{}",
                        b.as_ref()
                            .map(|v| format!("&before={v}"))
                            .unwrap_or_default()
                    ))
                    .header("Authorization", &auth)
                    .header("Accept-Encoding", "identity")
                    .call()
            }
            SeenRequest::PutSeen(c, m) => {
                self.check_channel(c)?;
                require(snowflake(m).is_some(), "invalid message id")?;
                self.api
                    .put(&format!(
                        "{API}/channels/{c}/messages/{m}/reactions/%F0%9F%91%80/@me"
                    ))
                    .header("Authorization", &auth)
                    .header("Content-Length", "0")
                    .send_empty()
            }
        }
        .map_err(|_| "seen transport failed")?;
        let status = response.status().as_u16();
        let header = |n: &str| {
            response
                .headers()
                .get(n)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let retry_after = header("retry-after");
        let reset_after = header("x-ratelimit-reset-after");
        let remaining = header("x-ratelimit-remaining");
        let len = header("content-length");
        let encoding = header("content-encoding");
        let (bytes, oversized) = live::bounded_body(
            status,
            true,
            len.as_deref(),
            encoding.as_deref(),
            MAX_METADATA,
            response.body_mut().as_reader(),
        )?;
        Ok(Response {
            status,
            retry_after,
            reset_after,
            remaining,
            bytes,
            oversized,
        })
    }
    fn wait(&mut self, d: Duration) -> Result<()> {
        require(
            Instant::now() + d <= self.deadline,
            "seen rate delay exceeds deadline",
        )?;
        std::thread::sleep(d);
        Ok(())
    }
}
fn get(t: &mut impl SeenTransport, r: &SeenRequest) -> Result<Vec<u8>> {
    for attempt in 0..=3 {
        let resp = t.send(r)?;
        require(
            !resp.oversized && resp.bytes.len() <= MAX_METADATA,
            "seen metadata byte limit",
        )?;
        let good = if matches!(r, SeenRequest::PutSeen(..)) {
            resp.status == 204
        } else {
            resp.status == 200
        };
        if good {
            let pause = if resp.remaining.as_deref() == Some("0") {
                live::delay(
                    resp.reset_after
                        .as_deref()
                        .ok_or("missing reset delay")?
                        .parse()
                        .map_err(|_| "invalid reset delay")?,
                )?
            } else {
                Duration::from_millis(250)
            };
            t.wait(pause)?;
            return Ok(resp.bytes);
        }
        match resp.status {
            401 | 403 => return Err("seen permission refused"),
            // Discord can delete a pending message; do not treat another
            // unavailable response as proof that the gallery is absent.
            429 if attempt < 3 => {
                require(
                    resp.bytes.len() <= 16_384,
                    "seen rate-limit body exceeds cap",
                )?;
                let body: serde_json::Value = serde_json::from_slice(&resp.bytes)
                    .map_err(|_| "invalid seen rate-limit body")?;
                let b = body.get("retry_after").and_then(|v| v.as_f64());
                let h = resp
                    .retry_after
                    .as_deref()
                    .map(|v| v.parse::<f64>().map_err(|_| "invalid Retry-After"))
                    .transpose()?;
                require(b.is_some() || h.is_some(), "missing rate-limit delay")?;
                let mut seconds = 0f64;
                for v in [b, h].into_iter().flatten() {
                    live::delay(v)?;
                    seconds = seconds.max(v);
                }
                t.wait(live::delay(seconds)?)?;
            }
            500..=599 if attempt < 3 => {
                let base = Duration::from_secs(1 << attempt);
                let d = match resp.retry_after.as_deref() {
                    Some(v) => {
                        base.max(live::delay(v.parse().map_err(|_| "invalid Retry-After")?)?)
                    }
                    None => base,
                };
                t.wait(d)?;
            }
            _ => return Err("seen request failed; no state advance"),
        }
    }
    Err("seen retry budget exhausted")
}
fn decode<T: serde::de::DeserializeOwned>(raw: &[u8]) -> Result<T> {
    serde_json::from_slice(raw).map_err(|_| "invalid seen metadata")
}
#[derive(Deserialize)]
struct Identity {
    id: String,
    #[serde(default)]
    bot: bool,
}
#[derive(Deserialize)]
struct Channel {
    id: String,
    guild_id: String,
    name: String,
    #[serde(rename = "type")]
    kind: u8,
}
#[derive(Deserialize)]
struct Emoji {
    name: Option<String>,
}
#[derive(Deserialize)]
struct Reaction {
    #[serde(default)]
    me: bool,
    emoji: Emoji,
}
#[derive(Deserialize)]
struct RecentMessage {
    #[serde(flatten)]
    body: ApiMessage,
    #[serde(default)]
    reactions: Vec<Reaction>,
}
impl RecentMessage {
    fn owned_status(&self) -> bool {
        self.reactions
            .iter()
            .any(|r| r.me && matches!(r.emoji.name.as_deref(), Some("👀" | "⏳" | "✅")))
    }
    fn own_seen(&self) -> bool {
        self.reactions
            .iter()
            .any(|r| r.me && r.emoji.name.as_deref() == Some("👀"))
    }
    fn image_message(&self, config: &Config, m: &Message, bot: &str) -> bool {
        self.body.ordinary_human(bot)
            && m.attachments.iter().any(|a| {
                let lower = a.filename.to_ascii_lowercase();
                a.size > 0
                    && safe_discord_url(&config.scope, a)
                    && (a.content_type.starts_with("image/")
                        || [".png", ".jpg", ".jpeg", ".webp", ".gif"]
                            .iter()
                            .any(|e| lower.ends_with(e)))
            })
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecentEntry {
    item: InventoryItem,
    locator: Locator,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    head: String,
    before: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecentState {
    schema_version: u8,
    namespace: String,
    cursor: Option<String>,
    window: Option<Window>,
    entries: BTreeMap<String, RecentEntry>,
    pending_ack: BTreeMap<String, String>,
}
fn opaque_message(ns: &str, id: &str) -> String {
    format!(
        "sha256:{}",
        digest(format!("{ns}\0message\0{id}").as_bytes())
    )
}
impl RecentState {
    fn new(config: &Config) -> Self {
        Self {
            schema_version: 1,
            namespace: namespace(config),
            cursor: None,
            window: None,
            entries: BTreeMap::new(),
            pending_ack: BTreeMap::new(),
        }
    }
    fn validate(&self, config: &Config) -> Result<()> {
        require(
            self.schema_version == 1
                && self.namespace == namespace(config)
                && self.entries.len() <= MAX_ENTRIES
                && self.pending_ack.len() <= MAX_ENTRIES
                && self
                    .cursor
                    .as_deref()
                    .is_none_or(|v| snowflake(v).is_some()),
            "invalid recent state",
        )?;
        if let Some(w) = &self.window {
            require(
                snowflake(&w.head).is_some()
                    && snowflake(&w.before).is_some()
                    && snowflake(&w.head) >= snowflake(&w.before)
                    && self
                        .cursor
                        .as_deref()
                        .is_some_and(|v| snowflake(v) < snowflake(&w.before)),
                "invalid recent window",
            )?;
        }
        for (k, v) in &self.entries {
            require(
                snowflake(&v.locator.message_id).is_some()
                    && snowflake(&v.locator.attachment_id).is_some()
                    && hex(&v.item.fingerprint, 64)
                    && *k
                        == format!(
                            "sha256:{}",
                            digest(
                                format!(
                                    "{}\0{}\0{}",
                                    self.namespace, v.locator.message_id, v.locator.attachment_id
                                )
                                .as_bytes()
                            )
                        ),
                "invalid recent entry",
            )?;
        }
        for (k, id) in &self.pending_ack {
            require(
                snowflake(id).is_some() && *k == opaque_message(&self.namespace, id),
                "invalid recent pending acknowledgement",
            )?;
        }
        Ok(())
    }
}
#[derive(Default, Serialize)]
struct Summary {
    observed_recent_messages: usize,
    observed_image_messages: usize,
    new_records: usize,
    changed_records: usize,
    acknowledged: usize,
    already_owned: usize,
    pending_ack: usize,
    cursor_gap_pending: bool,
    baseline: bool,
}
fn sync(t: &mut impl SeenTransport, cfg: &LiveConfig, state: &mut RecentState) -> Result<Summary> {
    validate_scope(&cfg.source)?;
    state.validate(&cfg.source)?;
    require(
        snowflake(&cfg.witness_message).is_some() && snowflake(&cfg.witness_attachment).is_some(),
        "invalid visibility witness",
    )?;
    let c = &cfg.source.scope.channel_id;
    let bot: Identity = decode(&get(t, &SeenRequest::Identity)?)?;
    require(
        bot.bot && snowflake(&bot.id).is_some(),
        "seen credential is not bot",
    )?;
    let ch: Channel = decode(&get(t, &SeenRequest::Channel(c.clone()))?)?;
    require(
        ch.id == *c
            && ch.guild_id == cfg.source.scope.guild_id
            && ch.kind == 0
            && ch.name == "wawona-gallery",
        "seen configured channel identity mismatch",
    )?;
    let witness_req = SeenRequest::Message(c.clone(), cfg.witness_message.clone());
    let w: ApiMessage = decode(&get(t, &witness_req)?)?;
    live::witness(&w, &bot.id, cfg)?;
    let mut sum = Summary::default();
    let baseline = state.cursor.is_none();
    sum.baseline = baseline;
    let anchor = state.cursor.as_deref().and_then(snowflake);
    let mut head = state.window.as_ref().map(|w| w.head.clone());
    let mut before = state.window.as_ref().map(|w| w.before.clone());
    let mut finished = false;
    let mut seen_attachments = BTreeSet::new();
    for _ in 0..MAX_PAGES {
        let messages: Vec<RecentMessage> =
            decode(&get(t, &SeenRequest::Recent(c.clone(), before.clone()))?)?;
        require(messages.len() <= PAGE, "seen recent page limit")?;
        if messages.is_empty() {
            finished = true;
            break;
        }
        let mut last = before.as_deref().and_then(snowflake).unwrap_or(u64::MAX);
        // Validate the whole returned page before considering any acknowledgement.
        for r in &messages {
            let m = r.body.normalized()?;
            let id = snowflake(&m.id).ok_or("invalid recent message id")?;
            require(
                m.channel_id == *c && id < last,
                "seen recent message scope or order mismatch",
            )?;
            last = id;
            let posted = date(&m.posted_at)?;
            if let Some(ed) = &m.edited_at {
                require(date(ed)? >= posted, "invalid recent edit time")?;
            }
            for a in &m.attachments {
                require(
                    snowflake(&a.id).is_some() && seen_attachments.insert(a.id.clone()),
                    "duplicate recent attachment",
                )?;
            }
        }
        for r in &messages {
            let m = r.body.normalized()?;
            let id = snowflake(&m.id).unwrap_or(0);
            if head.is_none() {
                head = Some(m.id.clone());
            }
            if anchor.is_some_and(|a| id <= a) {
                finished = true;
                break;
            }
            sum.observed_recent_messages += 1;
            for a in &m.attachments {
                let (key, item) = inventory_item(&cfg.source, &m, a)?;
                let entry = RecentEntry {
                    item,
                    locator: Locator {
                        message_id: m.id.clone(),
                        attachment_id: a.id.clone(),
                    },
                };
                match state.entries.insert(key, entry) {
                    None => sum.new_records += 1,
                    Some(old) => {
                        let (key, new) = inventory_item(&cfg.source, &m, a)?;
                        if old.item != new {
                            sum.changed_records += 1;
                        }
                        require(state.entries.contains_key(&key), "recent entry missing")?;
                    }
                }
            }
            let key = opaque_message(&state.namespace, &m.id);
            if r.image_message(&cfg.source, &m, &bot.id) {
                sum.observed_image_messages += 1;
                if r.owned_status() {
                    state.pending_ack.remove(&key);
                    sum.already_owned += 1;
                } else {
                    state.pending_ack.insert(key, m.id.clone());
                }
            }
        }
        if baseline || finished {
            finished = true;
            break;
        }
        before = messages
            .last()
            .map(|r| r.body.normalized().map(|m| m.id))
            .transpose()?;
    }
    if finished {
        if let Some(h) = head {
            if anchor.is_none_or(|a| snowflake(&h).is_some_and(|v| v > a)) {
                state.cursor = Some(h);
            }
        }
        state.window = None;
    } else {
        state.window = Some(Window {
            head: head.ok_or("seen window missing head")?,
            before: before.ok_or("seen window missing cursor")?,
        });
    }
    state.validate(&cfg.source)?;
    let w: ApiMessage = decode(&get(t, &witness_req)?)?;
    live::witness(&w, &bot.id, cfg)?;
    // At most one pending message can be refreshed and acknowledged per invocation.
    // Existing bot status and human reactions are never deleted or replaced.
    if let Some((key, id)) = state
        .pending_ack
        .iter()
        .max_by_key(|(_, id)| snowflake(id))
        .map(|(k, v)| (k.clone(), v.clone()))
    {
        let req = SeenRequest::Message(c.clone(), id.clone());
        let r: RecentMessage = decode(&get(t, &req)?)?;
        let m = r.body.normalized()?;
        require(
            m.id == id && m.channel_id == *c,
            "seen refreshed message scope mismatch",
        )?;
        if r.owned_status() {
            state.pending_ack.remove(&key);
            sum.already_owned += 1;
        } else if !r.image_message(&cfg.source, &m, &bot.id) {
            state.pending_ack.remove(&key);
        } else {
            get(t, &SeenRequest::PutSeen(c.clone(), id.clone()))?;
            let actual: RecentMessage = decode(&get(t, &req)?)?;
            let m = actual.body.normalized()?;
            require(
                m.id == id && m.channel_id == *c && actual.own_seen(),
                "seen acknowledgement readback failed",
            )?;
            state.pending_ack.remove(&key);
            sum.acknowledged = 1;
        }
    }
    sum.pending_ack = state.pending_ack.len();
    sum.cursor_gap_pending = state.window.is_some();
    state.validate(&cfg.source)?;
    Ok(sum)
}
fn env(name: &str) -> Result<String> {
    std::env::var(name).map_err(|_| "required seen environment missing")
}
pub fn run_from_env() -> Result<()> {
    require(
        env("GALLERY_SEEN_RECENT")? == "YES_ADD_ONLY_SEEN",
        "seen recent needs explicit opt-in",
    )?;
    let stage = PathBuf::from(env("GALLERY_PRIVATE_STAGE")?);
    live::private_dir(&stage)?;
    require(
        fs::read_dir(&stage)
            .map_err(|_| "seen stage unavailable")?
            .next()
            .is_none(),
        "seen stage must start empty",
    )?;
    let source = Config {
        scope: Scope {
            guild_id: env("GALLERY_GUILD_ID")?,
            channel_id: env("GALLERY_CHANNEL_ID")?,
        },
        source_salt: env("GALLERY_SOURCE_SALT")?,
    };
    let cfg = LiveConfig {
        source,
        witness_message: env("GALLERY_WITNESS_MESSAGE_ID")?,
        witness_attachment: env("GALLERY_WITNESS_ATTACHMENT_ID")?,
        max_pages: 1,
        max_candidates: 0,
        recent_only: true,
        diagnose_quarantine: false,
        retry_embedded_profile: false,
    };
    let mut state: RecentState = match std::env::var("GALLERY_PREVIOUS_RECENT_STATE") {
        Ok(p) => read_json(Path::new(&p))?,
        Err(std::env::VarError::NotPresent) => RecentState::new(&cfg.source),
        Err(_) => return Err("invalid recent state location"),
    };
    let mut t = HttpsSeen::new(
        env("GALLERY_BOT_TOKEN")?,
        cfg.source.scope.channel_id.clone(),
    )?;
    let summary = sync(&mut t, &cfg, &mut state)?;
    live::write_json(&stage.join("recent-state.json"), &state)?;
    live::write_json(&stage.join("recent-summary.json"), &summary)?;
    println!(
        "gallery recent seen: {}",
        serde_json::to_string(&summary).map_err(|_| "seen summary serialization failed")?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::VecDeque;

    fn cfg() -> LiveConfig {
        LiveConfig {
            source: Config {
                scope: Scope {
                    guild_id: "100".into(),
                    channel_id: "200".into(),
                },
                source_salt: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                    .into(),
            },
            witness_message: "300".into(),
            witness_attachment: "301".into(),
            max_pages: 1,
            max_candidates: 0,
            recent_only: true,
            diagnose_quarantine: false,
            retry_embedded_profile: false,
        }
    }
    fn message(id: u64, attachment: bool, status: Option<(&str, bool)>) -> Value {
        let attachments = if attachment {
            json!([{"id":(id+1).to_string(),"filename":"test.png","url":format!("https://cdn.discordapp.com/attachments/200/{}/test.png?ex=secret-signed-url",id+1),"content_type":"image/png","size":100}])
        } else {
            json!([])
        };
        let reactions = status
            .map(|(emoji, me)| json!([{"me":me,"emoji":{"name":emoji}}]))
            .unwrap_or(json!([]));
        json!({"id":id.to_string(),"channel_id":"200","timestamp":"2026-12-25T20:00:00Z","edited_timestamp":null,"author":{"id":"998","bot":false},"mentions":[],"attachments":attachments,"type":0,"content":"secret-caption","reactions":reactions})
    }
    fn ok(v: Value) -> Response {
        Response {
            status: 200,
            retry_after: None,
            reset_after: None,
            remaining: None,
            bytes: serde_json::to_vec(&v).unwrap(),
            oversized: false,
        }
    }
    fn empty() -> Response {
        Response {
            status: 204,
            retry_after: None,
            reset_after: None,
            remaining: None,
            bytes: vec![],
            oversized: false,
        }
    }
    struct Mock {
        responses: VecDeque<Response>,
        ops: Vec<SeenRequest>,
    }
    impl Mock {
        fn new(mut replies: Vec<Response>) -> Self {
            let mut responses = vec![
                ok(json!({"id":"999","bot":true})),
                ok(json!({"id":"200","guild_id":"100","name":"wawona-gallery","type":0})),
                ok(message(300, true, None)),
            ];
            responses.append(&mut replies);
            Self {
                responses: responses.into(),
                ops: vec![],
            }
        }
    }
    impl SeenTransport for Mock {
        fn send(&mut self, r: &SeenRequest) -> Result<Response> {
            self.ops.push(r.clone());
            self.responses.pop_front().ok_or("unexpected test request")
        }
        fn wait(&mut self, _: Duration) -> Result<()> {
            Ok(())
        }
    }
    fn puts(t: &Mock) -> usize {
        t.ops
            .iter()
            .filter(|op| matches!(op, SeenRequest::PutSeen(..)))
            .count()
    }
    #[test]
    fn only_one_seen_and_readback_preserves_other_statuses() {
        let cfg = cfg();
        let mut state = RecentState::new(&cfg.source);
        let mut t = Mock::new(vec![
            ok(json!([
                message(500, true, Some(("👍", false))),
                message(490, true, Some(("✅", true))),
                message(480, true, Some(("⏳", true))),
                message(470, true, Some(("👀", true))),
                message(460, false, None)
            ])),
            ok(message(300, true, None)),
            ok(message(500, true, None)),
            empty(),
            ok(message(500, true, Some(("👀", true)))),
        ]);
        let s = sync(&mut t, &cfg, &mut state).unwrap();
        assert_eq!(puts(&t), 1);
        assert_eq!(s.acknowledged, 1);
        assert_eq!(s.pending_ack, 0);
        assert_eq!(s.already_owned, 3);
        assert_eq!(state.cursor.as_deref(), Some("500"));
        assert!(t.responses.is_empty());
        let serialized = serde_json::to_string(&state).unwrap();
        assert!(!serialized.contains("secret-caption"));
        assert!(!serialized.contains("secret-signed-url"));
        assert!(!serialized.contains("test.png"));
        assert_eq!(state.entries.len(), 4);
        let mut again = Mock::new(vec![
            ok(json!([message(500, true, Some(("👀", true)))])),
            ok(message(300, true, None)),
        ]);
        let s = sync(&mut again, &cfg, &mut state).unwrap();
        assert_eq!(puts(&again), 0);
        assert_eq!(s.acknowledged, 0);
    }
    #[test]
    fn visibility_witness_failed_no_ack() {
        let cfg = cfg();
        let mut state = RecentState::new(&cfg.source);
        let mut t = Mock::new(vec![
            ok(json!([message(500, true, None)])),
            ok(message(300, false, None)),
        ]);
        assert!(sync(&mut t, &cfg, &mut state).is_err());
        assert_eq!(puts(&t), 0);
    }
    #[test]
    fn one_pending_per_run_and_fresh_advanced_status_not_overwritten() {
        let cfg = cfg();
        let mut state = RecentState::new(&cfg.source);
        let mut t = Mock::new(vec![
            ok(json!([message(500, true, None), message(490, true, None)])),
            ok(message(300, true, None)),
            ok(message(500, true, Some(("✅", true)))),
        ]);
        let s = sync(&mut t, &cfg, &mut state).unwrap();
        assert_eq!(puts(&t), 0);
        assert_eq!(s.pending_ack, 1);
        assert_eq!(s.already_owned, 1);
        let mut next = Mock::new(vec![
            ok(json!([message(500, true, Some(("✅", true)))])),
            ok(message(300, true, None)),
            ok(message(490, true, None)),
            empty(),
            ok(message(490, true, Some(("👀", true)))),
        ]);
        let s = sync(&mut next, &cfg, &mut state).unwrap();
        assert_eq!(puts(&next), 1);
        assert_eq!(s.pending_ack, 0);
    }
    #[test]
    fn scoped_mismatch_before_writes() {
        let cfg = cfg();
        let mut state = RecentState::new(&cfg.source);
        let mut bad = message(500, true, None);
        bad["channel_id"] = json!("201");
        let mut t = Mock::new(vec![ok(json!([bad]))]);
        assert!(sync(&mut t, &cfg, &mut state).is_err());
        assert_eq!(puts(&t), 0);
    }
    #[test]
    fn bounded_gap_resumes_without_losing_old_cursor() {
        let cfg = cfg();
        let mut state = RecentState::new(&cfg.source);
        state.cursor = Some("400".into());
        let pages = (0..4)
            .map(|p| {
                ok(json!((0..20)
                    .map(|i| message(600 - (p * 20 + i) * 2, false, None))
                    .collect::<Vec<_>>()))
            })
            .chain([ok(message(300, true, None))])
            .collect();
        let mut t = Mock::new(pages);
        let s = sync(&mut t, &cfg, &mut state).unwrap();
        assert!(s.cursor_gap_pending);
        assert_eq!(state.cursor.as_deref(), Some("400"));
        assert_eq!(state.window.as_ref().unwrap().head, "600");
        let mut next = Mock::new(vec![
            ok(json!([
                message(410, false, None),
                message(400, false, None)
            ])),
            ok(message(300, true, None)),
        ]);
        let s = sync(&mut next, &cfg, &mut state).unwrap();
        assert!(!s.cursor_gap_pending);
        assert_eq!(state.cursor.as_deref(), Some("600"));
        assert_eq!(puts(&next), 0);
    }
    #[test]
    fn reaction_readback_required() {
        let cfg = cfg();
        let mut state = RecentState::new(&cfg.source);
        let mut t = Mock::new(vec![
            ok(json!([message(500, true, None)])),
            ok(message(300, true, None)),
            ok(message(500, true, None)),
            empty(),
            ok(message(500, true, None)),
        ]);
        assert!(sync(&mut t, &cfg, &mut state).is_err());
        assert_eq!(puts(&t), 1);
    }
}
