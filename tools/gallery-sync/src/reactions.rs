//! Durable, idempotent Discord REST v10 status reaction state machine.
//!
//! Uses only own-reaction endpoints:
//! - PUT    /channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me
//! - DELETE /channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me
//!
//! Never removes another user's reaction, never requires Manage Messages, and
//! never marks a message Live unless every eligible image in that message is
//! verified against the deployed wawona.io gallery manifest and asset URL.
use super::*;
use crate::live::{Receipt, ReceiptState};
use chrono::{SecondsFormat, Utc};
use std::time::{Duration, Instant, SystemTime};

const API: &str = "https://discord.com/api/v10";
const LIVE_GALLERY_BASE: &str = "https://wawona.io/gallery";
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOTAL_PAGES: usize = 2000;
const MAX_BATCH: usize = 100;
const DEFAULT_BATCH: usize = 40;
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
const RUN_BUDGET: Duration = Duration::from_secs(240);
const STALL_TIMEOUT_SECS: i64 = 2 * 60 * 60;

/// The three bot-owned status reactions permitted in #wawona-gallery.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionStatus {
    Seen,
    Uploading,
    Live,
}

impl ReactionStatus {
    pub const ALL: [Self; 3] = [Self::Seen, Self::Uploading, Self::Live];

    pub fn emoji(self) -> &'static str {
        match self {
            Self::Seen => "👀",
            Self::Uploading => "⏳",
            Self::Live => "✅",
        }
    }

    pub fn encoded(self) -> &'static str {
        match self {
            Self::Seen => "%F0%9F%91%80",
            Self::Uploading => "%E2%8F%B3",
            Self::Live => "%E2%9C%85",
        }
    }

    pub fn from_emoji(s: &str) -> Option<Self> {
        match s {
            "👀" => Some(Self::Seen),
            "⏳" => Some(Self::Uploading),
            "✅" => Some(Self::Live),
            _ => None,
        }
    }
}

/// Per-image state feeding aggregate per-message reaction calculation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum ImagePipelineState {
    Seen,
    Quarantined { reason: String },
    Uploading { started_at: String },
    Failed { reason: String },
    Live,
}

/// Aggregate one status reaction for a message containing 1+ eligible images.
///
/// Rules:
/// - Empty input returns None (non-image messages get no status reaction).
/// - Live requires EVERY eligible image in the message to be verified Live.
/// - Quarantined or failed items never appear Live.
/// - Stalled uploads (older than STALL_TIMEOUT_SECS) revert to Seen with reason.
/// - Active non-stalled uploads show Uploading only when no item is failed/stalled.
pub fn aggregate_status(
    items: &[ImagePipelineState],
    now: DateTime<Utc>,
) -> Option<(ReactionStatus, Option<&'static str>)> {
    if items.is_empty() {
        return None;
    }
    let mut all_live = true;
    let mut any_uploading = false;
    let mut any_stalled = false;
    let mut any_failed = false;
    let mut any_quarantined = false;

    for item in items {
        match item {
            ImagePipelineState::Live => {}
            ImagePipelineState::Seen => {
                all_live = false;
            }
            ImagePipelineState::Quarantined { .. } => {
                all_live = false;
                any_quarantined = true;
            }
            ImagePipelineState::Failed { .. } => {
                all_live = false;
                any_failed = true;
            }
            ImagePipelineState::Uploading { started_at } => {
                all_live = false;
                match date(started_at) {
                    Ok(ts) if now.signed_duration_since(ts).num_seconds() <= STALL_TIMEOUT_SECS => {
                        any_uploading = true;
                    }
                    _ => {
                        any_stalled = true;
                    }
                }
            }
        }
    }

    if all_live {
        return Some((ReactionStatus::Live, None));
    }
    if any_stalled {
        return Some((ReactionStatus::Seen, Some("upload-stalled")));
    }
    if any_failed {
        return Some((ReactionStatus::Seen, Some("pipeline-failed")));
    }
    if any_uploading {
        return Some((ReactionStatus::Uploading, None));
    }
    if any_quarantined {
        return Some((ReactionStatus::Seen, Some("quarantined")));
    }
    Some((ReactionStatus::Seen, Some("awaiting-review")))
}

/// Verified snapshot of what is actually deployed on https://wawona.io/gallery/.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DeployedGallery {
    pub verified: bool,
    pub live_sha256: BTreeSet<String>,
}

/// Durable private state entry for one message containing screenshot attachments.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageReactionRecord {
    pub applied: Option<ReactionStatus>,
    pub desired: ReactionStatus,
    pub pending_transition: Option<PendingTransition>,
    pub reason: Option<String>,
    pub updated_at: String,
    pub image_count: usize,
}

/// Explicit in-flight marker so an interrupted DELETE/PUT reconciles on retry.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingTransition {
    pub from: Option<ReactionStatus>,
    pub to: ReactionStatus,
    pub removed_old: bool,
    pub added_new: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionState {
    pub schema_version: u32,
    pub namespace: String,
    pub messages: BTreeMap<String, MessageReactionRecord>,
}

impl ReactionState {
    pub fn new(namespace: String) -> Self {
        Self {
            schema_version: 1,
            namespace,
            messages: BTreeMap::new(),
        }
    }
}

/// Non-sensitive aggregate receipt safe for private summaries and PR reports.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReactionSummary {
    pub total_messages_with_images: usize,
    pub already_correct: usize,
    pub added: usize,
    pub transitioned: usize,
    pub reconciled: usize,
    pub deferred: usize,
    pub seen: usize,
    pub uploading: usize,
    pub live: usize,
    pub stalled_returned_to_seen: usize,
    pub deploy_verified: bool,
    pub rate_limit_retries: usize,
    pub complete_scan: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReactionEmoji {
    pub name: String,
    pub me: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReactionMessage {
    pub id: String,
    pub channel_id: String,
    pub attachment_keys: Vec<String>,
    pub my_status_reactions: BTreeSet<ReactionStatus>,
}

#[derive(Clone, Eq, PartialEq)]
pub enum ReactionRequest {
    Identity,
    Channel(String),
    History(String, Option<String>),
    PutOwnReaction(String, String, ReactionStatus),
    DeleteOwnReaction(String, String, ReactionStatus),
    DeployedIndex,
    DeployedAsset(String),
}

pub struct ReactionResponse {
    pub status: u16,
    pub retry_after: Option<String>,
    pub reset_after: Option<String>,
    pub remaining: Option<String>,
    pub bytes: Vec<u8>,
}

pub trait ReactionTransport {
    fn send(&mut self, req: &ReactionRequest, max_bytes: usize) -> Result<ReactionResponse>;
    fn wait(&mut self, duration: Duration) -> Result<()>;
}

struct HttpsReactionTransport {
    api: ureq::Agent,
    site: ureq::Agent,
    token: String,
    deadline: Instant,
}

impl HttpsReactionTransport {
    fn new(token: String) -> Result<Self> {
        require(
            !token.is_empty()
                && token.len() <= 512
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "invalid bot credential",
        )?;
        let agent = || {
            ureq::Agent::new_with_config(
                ureq::Agent::config_builder()
                    .http_status_as_error(false)
                    .max_redirects(0)
                    .max_redirects_will_error(true)
                    .proxy(None)
                    .timeout_global(Some(Duration::from_secs(15)))
                    .user_agent("DiscordBot (https://github.com/Wawona/Wawona, 1.0)")
                    .build(),
            )
        };
        Ok(Self {
            api: agent(),
            site: agent(),
            token,
            deadline: Instant::now() + RUN_BUDGET,
        })
    }
}

impl ReactionTransport for HttpsReactionTransport {
    fn send(&mut self, req: &ReactionRequest, max_bytes: usize) -> Result<ReactionResponse> {
        require(
            Instant::now() + Duration::from_secs(15) <= self.deadline,
            "reaction sync deadline reached",
        )?;
        let res = match req {
            ReactionRequest::Identity => self
                .api
                .get(&format!("{API}/users/@me"))
                .header("Authorization", format!("Bot {}", self.token))
                .header("Accept-Encoding", "identity")
                .call(),
            ReactionRequest::Channel(c) => self
                .api
                .get(&format!("{API}/channels/{c}"))
                .header("Authorization", format!("Bot {}", self.token))
                .header("Accept-Encoding", "identity")
                .call(),
            ReactionRequest::History(c, before) => {
                let url = format!(
                    "{API}/channels/{c}/messages?limit=100{}",
                    before
                        .as_ref()
                        .map(|v| format!("&before={v}"))
                        .unwrap_or_default()
                );
                self.api
                    .get(&url)
                    .header("Authorization", format!("Bot {}", self.token))
                    .header("Accept-Encoding", "identity")
                    .call()
            }
            ReactionRequest::PutOwnReaction(c, m, s) => {
                let url = format!(
                    "{API}/channels/{c}/messages/{m}/reactions/{}/@me",
                    s.encoded()
                );
                self.api
                    .put(&url)
                    .header("Authorization", format!("Bot {}", self.token))
                    .header("Content-Length", "0")
                    .send_empty()
            }
            ReactionRequest::DeleteOwnReaction(c, m, s) => {
                let url = format!(
                    "{API}/channels/{c}/messages/{m}/reactions/{}/@me",
                    s.encoded()
                );
                self.api
                    .delete(&url)
                    .header("Authorization", format!("Bot {}", self.token))
                    .call()
            }
            ReactionRequest::DeployedIndex => self
                .site
                .get(&format!("{LIVE_GALLERY_BASE}/index.json"))
                .header("Accept-Encoding", "identity")
                .call(),
            ReactionRequest::DeployedAsset(path) => {
                require(
                    !path.contains("..") && path.starts_with('/'),
                    "invalid deployed asset path",
                )?;
                self.site.head(&format!("https://wawona.io{path}")).call()
            }
        }
        .map_err(|_| "reaction transport failure")?;

        let status = res.status().as_u16();
        let header = |n: &str| {
            res.headers()
                .get(n)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let retry_after = header("retry-after");
        let reset_after = header("x-ratelimit-reset-after");
        let remaining = header("x-ratelimit-remaining");
        let mut bytes = Vec::new();
        if status == 200 || status == 429 {
            let limit = if status == 429 { 16_384 } else { max_bytes };
            let mut body = res.into_body();
            body.as_reader()
                .take((limit + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|_| "reaction body read failed")?;
            require(bytes.len() <= limit, "reaction response exceeds byte limit")?;
        }
        Ok(ReactionResponse {
            status,
            retry_after,
            reset_after,
            remaining,
            bytes,
        })
    }

    fn wait(&mut self, duration: Duration) -> Result<()> {
        require(
            Instant::now() + duration <= self.deadline,
            "rate delay exceeds reaction deadline",
        )?;
        std::thread::sleep(duration);
        Ok(())
    }
}

fn delay(seconds: f64) -> Result<Duration> {
    require(
        seconds.is_finite() && seconds >= 0.0 && seconds <= MAX_RETRY_DELAY.as_secs_f64(),
        "server retry delay exceeds budget",
    )?;
    Ok(Duration::from_millis((seconds * 1000.0).ceil() as u64).max(Duration::from_millis(250)))
}

fn send_checked(
    t: &mut impl ReactionTransport,
    req: &ReactionRequest,
    cap: usize,
    retries: &mut usize,
) -> Result<ReactionResponse> {
    for attempt in 0..=3 {
        let r = t.send(req, cap)?;
        match r.status {
            200 | 204 => {
                let pause = if r.remaining.as_deref() == Some("0") {
                    delay(
                        r.reset_after
                            .as_deref()
                            .ok_or("missing reset delay")?
                            .parse()
                            .map_err(|_| "invalid reset delay")?,
                    )?
                } else {
                    Duration::from_millis(250)
                };
                t.wait(pause)?;
                return Ok(r);
            }
            401 | 403 => return Err("Discord reaction permission refused"),
            429 if attempt < 3 => {
                *retries += 1;
                let body: serde_json::Value =
                    serde_json::from_slice(&r.bytes).map_err(|_| "invalid rate-limit body")?;
                let b = body.get("retry_after").and_then(|v| v.as_f64());
                let h = r
                    .retry_after
                    .as_deref()
                    .map(|v| v.parse::<f64>().map_err(|_| "invalid Retry-After"))
                    .transpose()?;
                require(b.is_some() || h.is_some(), "missing rate-limit delay")?;
                let mut seconds = 0.0_f64;
                for v in [b, h].into_iter().flatten() {
                    delay(v)?;
                    seconds = seconds.max(v);
                }
                t.wait(delay(seconds)?)?;
            }
            500..=599 if attempt < 3 => {
                *retries += 1;
                let base = Duration::from_secs(1 << attempt);
                let pause = match r.retry_after.as_deref() {
                    Some(v) => base.max(delay(v.parse().map_err(|_| "invalid Retry-After")?)?),
                    None => base,
                };
                t.wait(pause)?;
            }
            _ => return Err("Discord reaction request failed"),
        }
    }
    Err("Discord reaction retry budget exhausted")
}

/// Probe the actually deployed https://wawona.io/gallery/index.json and verify
/// every referenced archive asset returns HTTP 200. Fails closed (verified=false)
/// on any network error, 404, malformed JSON, or missing asset.
pub fn fetch_deployed_gallery(t: &mut impl ReactionTransport) -> DeployedGallery {
    let Ok(res) = t.send(&ReactionRequest::DeployedIndex, MAX_MANIFEST_BYTES) else {
        return DeployedGallery::default();
    };
    if res.status != 200 {
        return DeployedGallery::default();
    }
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&res.bytes) else {
        return DeployedGallery::default();
    };
    let Some(entries) = val.get("entries").and_then(|v| v.as_array()) else {
        return DeployedGallery::default();
    };
    let mut live_sha256 = BTreeSet::new();
    for entry in entries {
        let Some(sha) = entry
            .get("id")
            .and_then(|v| v.as_str())
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|h| hex(h, 64))
        else {
            continue;
        };
        let asset_path = entry
            .get("derivatives")
            .and_then(|d| d.get("largest"))
            .and_then(|v| v.as_str())
            .or_else(|| entry.get("url").and_then(|v| v.as_str()));
        if let Some(path) = asset_path {
            if let Ok(head) = t.send(&ReactionRequest::DeployedAsset(path.to_owned()), 0) {
                if head.status == 200 {
                    live_sha256.insert(sha.to_owned());
                }
            }
        }
    }
    DeployedGallery {
        verified: true,
        live_sha256,
    }
}

#[derive(Deserialize)]
struct ApiIdentity {
    id: String,
    #[serde(default)]
    bot: bool,
}

#[derive(Deserialize)]
struct ApiChannel {
    id: String,
    guild_id: String,
    name: String,
    #[serde(rename = "type")]
    kind: u8,
}

#[derive(Deserialize)]
struct ApiReaction {
    #[serde(default)]
    me: bool,
    emoji: ApiEmoji,
}

#[derive(Deserialize)]
struct ApiEmoji {
    name: Option<String>,
}

#[derive(Deserialize)]
struct ApiMessage {
    id: String,
    channel_id: String,
    #[serde(default)]
    attachments: Vec<ApiAttachment>,
    #[serde(default)]
    reactions: Vec<ApiReaction>,
}

#[derive(Deserialize)]
struct ApiAttachment {
    id: String,
    #[serde(default)]
    content_type: Option<String>,
    #[serde(default)]
    filename: String,
}

fn is_image_attachment(a: &ApiAttachment) -> bool {
    if let Some(ct) = &a.content_type {
        if ct.starts_with("image/") {
            return true;
        }
    }
    let lower = a.filename.to_ascii_lowercase();
    lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
}

/// Apply one message's transition cleanly:
/// 1. Delete every bot-owned status reaction that does not match `desired`.
/// 2. Add `desired` only if not already present with `me == true`.
/// 3. Update durable `ReactionState` after each completed step.
pub fn reconcile_message(
    t: &mut impl ReactionTransport,
    channel_id: &str,
    msg: &ReactionMessage,
    desired: ReactionStatus,
    reason: Option<&'static str>,
    state: &mut ReactionState,
    summary: &mut ReactionSummary,
    now_iso: &str,
) -> Result<bool> {
    let prev = state.messages.get(&msg.id).cloned();
    let had_pending = prev
        .as_ref()
        .and_then(|p| p.pending_transition.clone())
        .is_some();
    let was_uploading = prev
        .as_ref()
        .is_some_and(|p| p.applied == Some(ReactionStatus::Uploading));

    // Exact match fast path: zero Discord write calls.
    if msg.my_status_reactions.len() == 1 && msg.my_status_reactions.contains(&desired) {
        summary.already_correct += 1;
        state.messages.insert(
            msg.id.clone(),
            MessageReactionRecord {
                applied: Some(desired),
                desired,
                pending_transition: None,
                reason: reason.map(str::to_owned),
                updated_at: now_iso.to_owned(),
                image_count: msg.attachment_keys.len(),
            },
        );
        return Ok(false);
    }

    let stale: Vec<ReactionStatus> = msg
        .my_status_reactions
        .iter()
        .copied()
        .filter(|s| *s != desired)
        .collect();
    let needs_add = !msg.my_status_reactions.contains(&desired);

    let mut pending = PendingTransition {
        from: stale.first().copied(),
        to: desired,
        removed_old: stale.is_empty(),
        added_new: !needs_add,
    };

    state.messages.insert(
        msg.id.clone(),
        MessageReactionRecord {
            applied: prev.as_ref().and_then(|p| p.applied),
            desired,
            pending_transition: Some(pending.clone()),
            reason: reason.map(str::to_owned),
            updated_at: now_iso.to_owned(),
            image_count: msg.attachment_keys.len(),
        },
    );

    // Step 1: Delete own previous status reactions BEFORE adding the new one.
    for old in &stale {
        send_checked(
            t,
            &ReactionRequest::DeleteOwnReaction(channel_id.to_owned(), msg.id.clone(), *old),
            0,
            &mut summary.rate_limit_retries,
        )?;
    }
    pending.removed_old = true;
    state.messages.get_mut(&msg.id).unwrap().pending_transition = Some(pending.clone());

    // Step 2: Add own desired status reaction.
    if needs_add {
        send_checked(
            t,
            &ReactionRequest::PutOwnReaction(channel_id.to_owned(), msg.id.clone(), desired),
            0,
            &mut summary.rate_limit_retries,
        )?;
    }

    if had_pending || stale.len() > 1 {
        summary.reconciled += 1;
    } else if !stale.is_empty() {
        summary.transitioned += 1;
    } else {
        summary.added += 1;
    }
    if was_uploading && desired == ReactionStatus::Seen && reason == Some("upload-stalled") {
        summary.stalled_returned_to_seen += 1;
    }

    state.messages.insert(
        msg.id.clone(),
        MessageReactionRecord {
            applied: Some(desired),
            desired,
            pending_transition: None,
            reason: reason.map(str::to_owned),
            updated_at: now_iso.to_owned(),
            image_count: msg.attachment_keys.len(),
        },
    );
    Ok(true)
}

pub struct ReactionSyncConfig {
    pub scope: Scope,
    pub source_salt: String,
    pub batch_limit: usize,
    pub status_by_source_key: BTreeMap<String, ImagePipelineState>,
}

/// Paginate #wawona-gallery history, compute aggregate status per image message,
/// and reconcile bot-owned reactions within `batch_limit`.
pub fn sync_reactions(
    t: &mut impl ReactionTransport,
    cfg: &ReactionSyncConfig,
    state: &mut ReactionState,
    deployed: &DeployedGallery,
    now: DateTime<Utc>,
) -> Result<ReactionSummary> {
    let source_cfg = Config {
        scope: cfg.scope.clone(),
        source_salt: cfg.source_salt.clone(),
    };
    validate_scope(&source_cfg)?;
    let expected_ns = namespace(&source_cfg);
    if state.namespace.is_empty() {
        state.namespace = expected_ns.clone();
    } else {
        require(
            state.namespace == expected_ns,
            "reaction state scope mismatch",
        )?;
    }

    let mut summary = ReactionSummary {
        deploy_verified: deployed.verified,
        ..Default::default()
    };

    // 1. Verify bot identity and exact channel scope (#wawona-gallery).
    let id_res = send_checked(
        t,
        &ReactionRequest::Identity,
        MAX_PAGE_BYTES,
        &mut summary.rate_limit_retries,
    )?;
    let identity: ApiIdentity =
        serde_json::from_slice(&id_res.bytes).map_err(|_| "invalid bot identity response")?;
    require(
        identity.bot && snowflake(&identity.id).is_some(),
        "credential is not a bot",
    )?;

    let ch_res = send_checked(
        t,
        &ReactionRequest::Channel(cfg.scope.channel_id.clone()),
        MAX_PAGE_BYTES,
        &mut summary.rate_limit_retries,
    )?;
    let channel: ApiChannel =
        serde_json::from_slice(&ch_res.bytes).map_err(|_| "invalid channel response")?;
    require(
        channel.id == cfg.scope.channel_id
            && channel.guild_id == cfg.scope.guild_id
            && channel.kind == 0
            && channel.name == "wawona-gallery",
        "configured channel identity mismatch",
    )?;

    // 2. Paginate history oldest-bound safely via `before` cursor.
    let mut before: Option<String> = None;
    let mut pages = 0;
    let mut messages = Vec::new();
    let mut complete_scan = false;

    while pages < MAX_TOTAL_PAGES {
        let res = send_checked(
            t,
            &ReactionRequest::History(cfg.scope.channel_id.clone(), before.clone()),
            MAX_PAGE_BYTES,
            &mut summary.rate_limit_retries,
        )?;
        let api_msgs: Vec<ApiMessage> =
            serde_json::from_slice(&res.bytes).map_err(|_| "invalid message history response")?;
        require(api_msgs.len() <= 100, "page exceeds Discord message limit")?;
        pages += 1;
        if api_msgs.is_empty() {
            complete_scan = true;
            break;
        }
        let mut last_id = before.as_deref().and_then(snowflake).unwrap_or(u64::MAX);
        for m in &api_msgs {
            let id = snowflake(&m.id).ok_or("invalid Discord message id")?;
            require(
                m.channel_id == cfg.scope.channel_id && id < last_id,
                "out of scope or unordered message",
            )?;
            last_id = id;
            let attachment_keys: Vec<String> = m
                .attachments
                .iter()
                .filter(|a| is_image_attachment(a))
                .map(|a| {
                    format!(
                        "sha256:{}",
                        digest(format!("{}\0{}\0{}", expected_ns, m.id, a.id).as_bytes())
                    )
                })
                .collect();
            if attachment_keys.is_empty() {
                continue;
            }
            let my_status_reactions: BTreeSet<ReactionStatus> = m
                .reactions
                .iter()
                .filter(|r| r.me)
                .filter_map(|r| r.emoji.name.as_deref().and_then(ReactionStatus::from_emoji))
                .collect();
            messages.push(ReactionMessage {
                id: m.id.clone(),
                channel_id: m.channel_id.clone(),
                attachment_keys,
                my_status_reactions,
            });
        }
        before = api_msgs.last().map(|m| m.id.clone());
    }

    summary.complete_scan = complete_scan;
    summary.total_messages_with_images = messages.len();

    // 3. Reconcile oldest-to-newest within bounded batch budget.
    messages.reverse();
    let now_iso = now.to_rfc3339_opts(SecondsFormat::AutoSi, true);
    let mut updates = 0;

    for msg in &messages {
        let items: Vec<ImagePipelineState> = msg
            .attachment_keys
            .iter()
            .map(|key| {
                cfg.status_by_source_key
                    .get(key)
                    .cloned()
                    .unwrap_or(ImagePipelineState::Seen)
            })
            .collect();
        let Some((desired, reason)) = aggregate_status(&items, now) else {
            continue;
        };
        // Never allow Live if deployment was not actually verified.
        let (desired, reason) = if desired == ReactionStatus::Live && !deployed.verified {
            (ReactionStatus::Seen, Some("deploy-not-verified"))
        } else {
            (desired, reason)
        };
        match desired {
            ReactionStatus::Seen => summary.seen += 1,
            ReactionStatus::Uploading => summary.uploading += 1,
            ReactionStatus::Live => summary.live += 1,
        }
        let already =
            msg.my_status_reactions.len() == 1 && msg.my_status_reactions.contains(&desired);
        if !already && updates >= cfg.batch_limit {
            summary.deferred += 1;
            continue;
        }
        if reconcile_message(
            t,
            &cfg.scope.channel_id,
            msg,
            desired,
            reason,
            state,
            &mut summary,
            &now_iso,
        )? {
            updates += 1;
        }
    }

    Ok(summary)
}

fn env_req(name: &str) -> Result<String> {
    std::env::var(name).map_err(|_| "required reaction environment missing")
}

pub fn run_from_env() -> Result<()> {
    require(
        env_req("GALLERY_REACTIONS_ENABLED")? == "YES_ADD_OWN_REACTIONS",
        "reaction sync requires explicit opt-in",
    )?;
    let stage = PathBuf::from(env_req("GALLERY_PRIVATE_STAGE")?);
    require(stage.is_absolute(), "private staging must be absolute")?;
    let batch_limit = match std::env::var("GALLERY_REACTION_BATCH") {
        Ok(v) => v.parse::<usize>().map_err(|_| "invalid reaction batch")?,
        Err(std::env::VarError::NotPresent) => DEFAULT_BATCH,
        Err(_) => return Err("invalid reaction batch"),
    };
    require(
        batch_limit > 0 && batch_limit <= MAX_BATCH,
        "reaction batch out of bounds",
    )?;

    let scope = Scope {
        guild_id: env_req("GALLERY_GUILD_ID")?,
        channel_id: env_req("GALLERY_CHANNEL_ID")?,
    };
    let source_salt = env_req("GALLERY_SOURCE_SALT")?;
    let source_cfg = Config {
        scope: scope.clone(),
        source_salt: source_salt.clone(),
    };
    validate_scope(&source_cfg)?;
    let ns = namespace(&source_cfg);

    let mut state: ReactionState = match std::env::var("GALLERY_PREVIOUS_REACTION_STATE") {
        Ok(path) if Path::new(&path).exists() => read_json(Path::new(&path))?,
        _ => ReactionState::new(ns),
    };

    let receipts: BTreeMap<String, Receipt> = match std::env::var("GALLERY_PREVIOUS_RECEIPTS") {
        Ok(path) if Path::new(&path).exists() => read_json(Path::new(&path))?,
        _ => BTreeMap::new(),
    };

    let mut transport = HttpsReactionTransport::new(env_req("GALLERY_BOT_TOKEN")?)?;
    let deployed = fetch_deployed_gallery(&mut transport);

    // Build per-source-key pipeline state from private receipts only.
    // No receipt or artifact alone ever produces Live.
    let mut status_by_source_key = BTreeMap::new();
    for (key, receipt) in receipts {
        let s = match receipt.state {
            ReceiptState::Quarantined => ImagePipelineState::Quarantined {
                reason: "quarantined".to_owned(),
            },
            ReceiptState::Sanitized => ImagePipelineState::Seen,
        };
        status_by_source_key.insert(key, s);
    }

    let cfg = ReactionSyncConfig {
        scope,
        source_salt,
        batch_limit,
        status_by_source_key,
    };

    let summary = sync_reactions(
        &mut transport,
        &cfg,
        &mut state,
        &deployed,
        DateTime::<Utc>::from(SystemTime::now()),
    )?;

    write_idempotent(
        &stage.join("reaction-state.json"),
        &serde_json::to_vec_pretty(&state).map_err(|_| "serialize reaction state")?,
        MAX_JSON_BYTES,
    )?;
    let summary_bytes =
        serde_json::to_vec_pretty(&summary).map_err(|_| "serialize reaction summary")?;
    write_idempotent(
        &stage.join("reaction-summary.json"),
        &summary_bytes,
        MAX_JSON_BYTES,
    )?;
    println!(
        "{}",
        serde_json::to_string(&summary).map_err(|_| "serialize reaction summary")?
    );
    Ok(())
}
