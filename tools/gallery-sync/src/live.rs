//! Opt-in read-only REST v10 ingestion. No public archive writes.
use super::*;
use chrono::{SecondsFormat, Utc};
use std::time::{Duration, Instant, SystemTime};

const API: &str = "https://discord.com/api/v10";
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;
const MAX_TOTAL_PAGES: usize = 2000;
const MAX_LOCATORS: usize = 40_000;
const MAX_CANDIDATE_BYTES: usize = 64 * 1024 * 1024;
const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;
const MAX_PAGES: usize = 100;
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
const RUN_BUDGET: Duration = Duration::from_secs(240);
const CDN_EXCEEDS_DECLARED: &str = "Discord CDN attachment exceeds declared byte size";
const API_EXCEEDS_LIMIT: &str = "Discord API response exceeds byte limit";
const RATE_EXCEEDS_LIMIT: &str = "Discord rate-limit response exceeds byte limit";

/// Request paths are built from validated numeric IDs, never from captions.
#[derive(Clone, Eq, PartialEq)]
pub enum Request {
    Identity,
    Channel(String),
    Witness(String, String),
    History(String, Option<String>),
    // Do not Debug/log requests in production: the CDN URL has a signature.
    Cdn(String),
}

pub struct Response {
    pub status: u16,
    pub retry_after: Option<String>,
    pub reset_after: Option<String>,
    pub remaining: Option<String>,
    pub bytes: Vec<u8>,
    // A 200 CDN response over its declared attachment byte limit. The
    // offending bytes are discarded; headers still enforce request pacing.
    pub oversized: bool,
}

pub trait Transport {
    fn get(&mut self, request: &Request, max_bytes: usize) -> Result<Response>;
    fn wait(&mut self, duration: Duration) -> Result<()>;
}

struct Https {
    api: ureq::Agent,
    cdn: ureq::Agent,
    token: String,
    deadline: Instant,
}

impl Https {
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
            cdn: agent(),
            token,
            deadline: Instant::now() + RUN_BUDGET,
        })
    }
}

/// Preserve the strict body cap. Only a successful CDN response can be
/// returned as an attachment-specific overflow; API and rate-limit overflow
/// abort the entire operation. No oversized raw body escapes this function.
fn bounded_body(
    status: u16,
    is_api: bool,
    content_length: Option<&str>,
    content_encoding: Option<&str>,
    cap: usize,
    reader: impl Read,
) -> Result<(Vec<u8>, bool)> {
    if status != 200 && status != 429 {
        return Ok((Vec::new(), false));
    }
    let limit = if status == 429 { 16_384 } else { cap };
    require(
        content_encoding.is_none_or(|v| v == "identity"),
        "Discord compressed response refused",
    )?;
    let overflow = || {
        if status == 429 {
            Err(RATE_EXCEEDS_LIMIT)
        } else if is_api {
            Err(API_EXCEEDS_LIMIT)
        } else {
            Ok((Vec::new(), true))
        }
    };
    if let Some(value) = content_length {
        let length = value
            .parse::<usize>()
            .map_err(|_| "Discord invalid content length")?;
        if length > limit {
            return overflow();
        }
    }
    let mut bytes = Vec::new();
    let probe = limit.checked_add(1).ok_or("Discord byte limit overflow")?;
    reader
        .take(probe as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Discord body read failed")?;
    if bytes.len() > limit {
        return overflow();
    }
    Ok((bytes, false))
}

fn candidate_budget_after(downloaded: usize, declared: usize) -> Option<usize> {
    // Reserve a single byte of proof for every candidate, including a
    // lengthless response. The aggregate cap covers actual probe bytes too.
    downloaded
        .checked_add(declared)?
        .checked_add(1)
        .filter(|&v| v <= MAX_CANDIDATE_BYTES)
}

impl Transport for Https {
    fn get(&mut self, request: &Request, max_bytes: usize) -> Result<Response> {
        require(
            Instant::now() + Duration::from_secs(15) <= self.deadline,
            "live read deadline reached",
        )?;
        let (url, is_api) = match request {
            Request::Identity => (format!("{API}/users/@me"), true),
            Request::Channel(c) => (format!("{API}/channels/{c}"), true),
            Request::Witness(c, m) => (format!("{API}/channels/{c}/messages/{m}"), true),
            Request::History(c, b) => (
                format!(
                    "{API}/channels/{c}/messages?limit=100{}",
                    b.as_ref()
                        .map(|v| format!("&before={v}"))
                        .unwrap_or_default()
                ),
                true,
            ),
            Request::Cdn(url) => (url.clone(), false),
        };
        // Separate TLS clients; never send bot authorization to the CDN.
        let mut request = if is_api {
            self.api.get(&url)
        } else {
            self.cdn.get(&url)
        };
        if is_api {
            request = request.header("Authorization", format!("Bot {}", self.token));
        }
        let mut response = request
            .header("Accept-Encoding", "identity")
            .call()
            .map_err(|_| "Discord transport failure")?;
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
        // Never print a response body/error object or request URL.
        let content_length = header("content-length");
        let content_encoding = header("content-encoding");
        let (bytes, oversized) = bounded_body(
            status,
            is_api,
            content_length.as_deref(),
            content_encoding.as_deref(),
            max_bytes,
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
    fn wait(&mut self, duration: Duration) -> Result<()> {
        require(
            Instant::now() + duration <= self.deadline,
            "rate delay exceeds live deadline",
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

fn request(t: &mut impl Transport, req: &Request, cap: usize) -> Result<Vec<u8>> {
    for attempt in 0..=3 {
        let r = t.get(req, cap)?;
        match r.status {
            200 => {
                let oversized = r.oversized || r.bytes.len() > cap;
                if oversized && !matches!(req, Request::Cdn(_)) {
                    return Err(API_EXCEEDS_LIMIT);
                }
                // Conservative serialized pacing, respect an exhausted route bucket.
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
                if oversized {
                    return Err(CDN_EXCEEDS_DECLARED);
                }
                return Ok(r.bytes);
            }
            401 | 403 => return Err("Discord permission refused; no reconciliation"),
            429 if attempt < 3 => {
                require(!r.oversized && r.bytes.len() <= 16_384, RATE_EXCEEDS_LIMIT)?;
                let body: serde_json::Value =
                    serde_json::from_slice(&r.bytes).map_err(|_| "invalid rate-limit body")?;
                let b = body.get("retry_after").and_then(|v| v.as_f64());
                let h = r
                    .retry_after
                    .as_deref()
                    .map(|v| v.parse::<f64>().map_err(|_| "invalid Retry-After"))
                    .transpose()?;
                let mut seconds = 0.0_f64;
                require(b.is_some() || h.is_some(), "missing rate-limit delay")?;
                for v in [b, h].into_iter().flatten() {
                    delay(v)?;
                    seconds = seconds.max(v);
                }
                t.wait(delay(seconds)?)?;
            }
            500..=599 if attempt < 3 => {
                let base = Duration::from_secs(1 << attempt);
                let pause = match r.retry_after.as_deref() {
                    Some(v) => base.max(delay(v.parse().map_err(|_| "invalid Retry-After")?)?),
                    None => base,
                };
                t.wait(pause)?;
            }
            _ => return Err("Discord request failed; no reconciliation"),
        }
    }
    Err("Discord retry budget exhausted")
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|_| "invalid Discord response")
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
struct ApiMessage {
    id: String,
    channel_id: String,
    timestamp: String,
    edited_timestamp: Option<String>,
    author: Identity,
    mentions: Vec<Identity>,
    attachments: Vec<ApiAttachment>,
    #[serde(rename = "type")]
    kind: u8,
    webhook_id: Option<String>,
    interaction_metadata: Option<serde_json::Value>,
    interaction: Option<serde_json::Value>,
    #[serde(default)]
    content: String,
}
#[derive(Deserialize)]
struct ApiAttachment {
    id: String,
    url: String,
    filename: String,
    content_type: Option<String>,
    size: usize,
}

fn utc(raw: &str) -> Result<String> {
    Ok(DateTime::parse_from_rfc3339(raw)
        .map_err(|_| "invalid Discord timestamp")?
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::AutoSi, true))
}
impl ApiMessage {
    fn normalized(&self) -> Result<Message> {
        Ok(Message {
            id: self.id.clone(),
            channel_id: self.channel_id.clone(),
            posted_at: utc(&self.timestamp)?,
            edited_at: self.edited_timestamp.as_deref().map(utc).transpose()?,
            attachments: self
                .attachments
                .iter()
                .map(|a| Attachment {
                    id: a.id.clone(),
                    url: a.url.clone(),
                    filename: a.filename.clone(),
                    content_type: a.content_type.clone().unwrap_or_default(),
                    size: a.size,
                })
                .collect(),
        })
    }
}

pub struct LiveConfig {
    pub source: Config,
    pub witness_message: String,
    pub witness_attachment: String,
    pub max_pages: usize,
    pub max_candidates: usize,
    pub recent_only: bool,
    pub diagnose_quarantine: bool,
    pub retry_embedded_profile: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locator {
    pub message_id: String,
    pub attachment_id: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    namespace: String,
    before: Option<String>,
    witness_seen: bool,
    pages: usize,
    entries: BTreeMap<String, InventoryItem>,
    locators: BTreeMap<String, Locator>,
}
impl Checkpoint {
    fn new(config: &Config) -> Self {
        Self {
            namespace: namespace(config),
            before: None,
            witness_seen: false,
            pages: 0,
            entries: BTreeMap::new(),
            locators: BTreeMap::new(),
        }
    }
    fn validate(&self, config: &Config) -> Result<()> {
        require(
            self.namespace == namespace(config)
                && self.pages <= MAX_TOTAL_PAGES
                && self.entries.len() <= MAX_LOCATORS
                && self.entries.len() == self.locators.len()
                && self
                    .before
                    .as_deref()
                    .is_some_and(|v| snowflake(v).is_some()),
            "invalid private checkpoint",
        )?;
        let mut ids = BTreeSet::new();
        for (key, locator) in &self.locators {
            require(
                snowflake(&locator.message_id).is_some()
                    && snowflake(&locator.attachment_id).is_some()
                    && ids.insert(&locator.attachment_id)
                    && key
                        == &format!(
                            "sha256:{}",
                            digest(
                                format!(
                                    "{}\0{}\0{}",
                                    self.namespace, locator.message_id, locator.attachment_id
                                )
                                .as_bytes()
                            )
                        )
                    && self
                        .entries
                        .get(key)
                        .is_some_and(|r| hex(&r.fingerprint, 64)),
                "invalid private locator",
            )?;
        }
        Ok(())
    }
}
fn witness(m: &ApiMessage, bot: &str, cfg: &LiveConfig) -> Result<()> {
    require(
        m.id == cfg.witness_message
            && m.channel_id == cfg.source.scope.channel_id
            && m.kind == 0
            && m.webhook_id.is_none()
            && m.interaction_metadata.is_none()
            && m.interaction.is_none()
            && !m.author.bot
            && m.author.id != bot
            && snowflake(&m.author.id).is_some()
            && !m.mentions.iter().any(|u| u.id == bot),
        "attachment visibility witness is not ordinary human message",
    )?;
    let normalized = m.normalized()?;
    require(
        normalized.attachments.iter().any(|a| {
            a.id == cfg.witness_attachment && a.size > 0 && safe_discord_url(&cfg.source.scope, a)
        }),
        "attachment visibility witness missing or unsafe",
    )
}
#[derive(Serialize)]
pub struct Candidate {
    pub source_key: String,
    pub fingerprint: String,
    pub asset: Asset,
    pub posted_at: String,
    pub source_modified_at: Option<String>,
    pub imported_at: String,
}
#[derive(Serialize)]
pub struct Hint {
    pub source_key: String,
    pub caption: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub fingerprint: String,
    pub state: ReceiptState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<RejectionReason>,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReceiptState {
    Sanitized,
    Quarantined,
}
/// Only closed, constant classifications may leave private processing.
/// Never persist a decoder error string, URL, caption or source identity here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RejectionReason {
    DownloadSizeMismatch,
    DownloadExceedsDeclaredSize,
    ImageByteLimit,
    UnrecognizedImageFormat,
    UnsupportedImageFormat,
    AnimatedPng,
    InvalidPngStructure,
    InvalidHeaderOrDecoderLimit,
    ImagePixelLimit,
    UnsupportedImageDepth,
    InvalidColorProfile,
    EmbeddedColorProfile,
    UnsupportedColorProfile,
    ColorConversionFailed,
    RefreshedProfileAbsent,
    InvalidOrientation,
    ImageDecodeFailed,
    PngEncodeFailed,
    SanitizedByteLimit,
    OtherSanitizerRejection,
    RefreshedAttachmentMissing,
    RefreshedMetadataChanged,
    RefreshedMetadataUnsafe,
    RetrySanitizedStillQuarantined,
}

pub fn classify_sanitizer_error(error: &'static str) -> RejectionReason {
    match error {
        "image byte limit" => RejectionReason::ImageByteLimit,
        "unrecognized image format" => RejectionReason::UnrecognizedImageFormat,
        "unsupported image format" => RejectionReason::UnsupportedImageFormat,
        "animated PNG requires separate review" => RejectionReason::AnimatedPng,
        "truncated PNG chunk"
        | "invalid PNG header"
        | "PNG chunk overflow"
        | "truncated PNG payload"
        | "unexpected bytes after PNG end"
        | "PNG end missing" => RejectionReason::InvalidPngStructure,
        "invalid image header" => RejectionReason::InvalidHeaderOrDecoderLimit,
        "image pixel limit" => RejectionReason::ImagePixelLimit,
        "unsupported image depth" => RejectionReason::UnsupportedImageDepth,
        "invalid color profile" => RejectionReason::InvalidColorProfile,
        "unsupported color profile" => RejectionReason::UnsupportedColorProfile,
        "color conversion failed" => RejectionReason::ColorConversionFailed,
        "embedded color profile requires managed conversion" => {
            RejectionReason::EmbeddedColorProfile
        }
        "invalid orientation" => RejectionReason::InvalidOrientation,
        "image decode failed" => RejectionReason::ImageDecodeFailed,
        "PNG encode failed" => RejectionReason::PngEncodeFailed,
        "sanitized byte limit" => RejectionReason::SanitizedByteLimit,
        _ => RejectionReason::OtherSanitizerRejection,
    }
}

fn quarantine(fingerprint: &str, reason: RejectionReason) -> Receipt {
    Receipt {
        fingerprint: fingerprint.to_owned(),
        state: ReceiptState::Quarantined,
        reason: Some(reason),
    }
}

pub struct LiveResult {
    pub inventory: Option<Inventory>,
    pub checkpoint: Option<Checkpoint>,
    pub candidates: Vec<(Candidate, Vec<u8>)>,
    pub hints: Vec<Hint>,
    pub rejected_candidates: usize,
    pub quarantined: BTreeMap<String, Receipt>,
    pub reason_counts: BTreeMap<RejectionReason, usize>,
    pub diagnostic_attempted: usize,
    pub profile_retry_attempted: usize,
    pub deferred_candidates: usize,
    pub held_existing_changes: usize,
    pub observed: usize,
    pub complete: bool,
}

fn targeted_receipt(cfg: &LiveConfig, r: &Receipt) -> bool {
    r.state == ReceiptState::Quarantined
        && if cfg.diagnose_quarantine {
            r.reason.is_none()
        } else {
            cfg.retry_embedded_profile && r.reason == Some(RejectionReason::EmbeddedColorProfile)
        }
}

/// Each private checkpoint stores only bounded opaque metadata and exact numeric
/// locators, never signed URLs, message content or original images. Recent scans
/// observe changes without absence inference; full scans resume an older cursor.
pub fn ingest(
    t: &mut impl Transport,
    cfg: &LiveConfig,
    skip: &BTreeMap<String, Receipt>,
    prior: Option<Checkpoint>,
) -> Result<LiveResult> {
    ingest_with_policy(t, cfg, skip, prior, false)
}

/// Daily intake never re-fetches an existing receipt, even when edited.
pub fn ingest_new_only(
    t: &mut impl Transport,
    cfg: &LiveConfig,
    skip: &BTreeMap<String, Receipt>,
    prior: Option<Checkpoint>,
) -> Result<LiveResult> {
    require(
        !cfg.recent_only
            && !cfg.diagnose_quarantine
            && !cfg.retry_embedded_profile
            && (1..=2).contains(&cfg.max_candidates),
        "new-only intake requires full scan and one or two candidates",
    )?;
    ingest_with_policy(t, cfg, skip, prior, true)
}

fn ingest_with_policy(
    t: &mut impl Transport,
    cfg: &LiveConfig,
    skip: &BTreeMap<String, Receipt>,
    prior: Option<Checkpoint>,
    new_only: bool,
) -> Result<LiveResult> {
    validate_scope(&cfg.source)?;
    require(
        snowflake(&cfg.witness_message).is_some()
            && snowflake(&cfg.witness_attachment).is_some()
            && cfg.max_pages > 0
            && cfg.max_pages <= MAX_PAGES
            && cfg.max_candidates <= 16,
        "invalid live scope or budget",
    )?;
    require(
        !cfg.recent_only || prior.is_none(),
        "recent scan cannot consume full checkpoint",
    )?;
    let targeted = cfg.diagnose_quarantine || cfg.retry_embedded_profile;
    require(
        !(cfg.diagnose_quarantine && cfg.retry_embedded_profile),
        "conflicting private retry modes",
    )?;
    if targeted {
        let count = skip.values().filter(|r| targeted_receipt(cfg, r)).count();
        require(!cfg.recent_only && prior.is_some() && (1..=2).contains(&count)
            && cfg.max_candidates == count, "targeted retry requires one or two exact matching quarantine receipts and full checkpoint")?;
    }
    let mut state = if let Some(p) = prior {
        p.validate(&cfg.source)?;
        p
    } else {
        Checkpoint::new(&cfg.source)
    };
    let identity: Identity = decode(&request(t, &Request::Identity, MAX_PAGE_BYTES)?)?;
    require(
        identity.bot && snowflake(&identity.id).is_some(),
        "credential is not a bot",
    )?;
    let c = &cfg.source.scope.channel_id;
    let channel: Channel = decode(&request(t, &Request::Channel(c.clone()), MAX_PAGE_BYTES)?)?;
    require(
        channel.id == *c
            && channel.guild_id == cfg.source.scope.guild_id
            && channel.kind == 0
            && channel.name == "wawona-gallery",
        "configured channel identity mismatch",
    )?;
    let witness_req = Request::Witness(c.clone(), cfg.witness_message.clone());
    let w: ApiMessage = decode(&request(t, &witness_req, MAX_PAGE_BYTES)?)?;
    witness(&w, &identity.id, cfg)?;
    let mut history_bytes = 0;
    let mut finished = false;
    let mut attachment_ids: BTreeSet<String> = state
        .locators
        .values()
        .map(|x| x.attachment_id.clone())
        .collect();
    for _ in 0..cfg.max_pages {
        require(
            state.pages < MAX_TOTAL_PAGES,
            "full scan exceeds maximum total pages",
        )?;
        let raw = request(
            t,
            &Request::History(c.clone(), state.before.clone()),
            MAX_PAGE_BYTES,
        )?;
        history_bytes += raw.len();
        require(
            history_bytes <= MAX_HISTORY_BYTES,
            "history byte budget exhausted",
        )?;
        let api_messages: Vec<ApiMessage> = decode(&raw)?;
        require(
            api_messages.len() <= 100,
            "page exceeds Discord message limit",
        )?;
        state.pages += 1;
        if api_messages.is_empty() {
            finished = true;
            break;
        }
        let mut last = state
            .before
            .as_deref()
            .and_then(snowflake)
            .unwrap_or(u64::MAX);
        let mut messages = Vec::new();
        for m in api_messages {
            let id = snowflake(&m.id).ok_or("invalid Discord message id")?;
            require(
                m.channel_id == *c && id < last,
                "out of scope or unordered message",
            )?;
            last = id;
            if m.id == cfg.witness_message {
                witness(&m, &identity.id, cfg)?;
                state.witness_seen = true;
            }
            let normalized = m.normalized()?;
            for a in &normalized.attachments {
                require(
                    attachment_ids.insert(a.id.clone()),
                    "duplicate attachment across history pages",
                )?;
                let locator = Locator {
                    message_id: normalized.id.clone(),
                    attachment_id: a.id.clone(),
                };
                require(
                    state
                        .locators
                        .insert(source_key(&cfg.source, &normalized, a), locator)
                        .is_none(),
                    "duplicate source across history pages",
                )?;
                require(
                    state.locators.len() <= MAX_LOCATORS,
                    "private locator budget exhausted",
                )?;
            }
            messages.push(normalized);
        }
        // Reuse offline page admission and its exact metadata fingerprints.
        let next = messages.last().map(|m| m.id.clone());
        let page = Scan {
            scope: cfg.source.scope.clone(),
            attachment_access_verified: true,
            replies: vec![
                Reply {
                    before: None,
                    status: 200,
                    retry_after_ms: None,
                    messages,
                },
                Reply {
                    before: next.clone(),
                    status: 200,
                    retry_after_ms: None,
                    messages: vec![],
                },
            ],
        };
        let observed = scan(&cfg.source, &page)?;
        for (k, v) in observed.entries {
            require(
                state.entries.insert(k, v).is_none(),
                "duplicate metadata across history pages",
            )?;
        }
        state.before = next;
    }
    if finished {
        require(
            state.witness_seen,
            "visibility witness absent from complete history",
        )?;
    }
    // Confirm access after history. A permission change never produces absence.
    let w: ApiMessage = decode(&request(t, &witness_req, MAX_PAGE_BYTES)?)?;
    witness(&w, &identity.id, cfg)?;
    if targeted {
        require(
            finished && state.witness_seen,
            "diagnostic mode requires complete verified history",
        )?;
        require(
            skip.iter()
                .filter(|(_, r)| targeted_receipt(cfg, r))
                .all(|(key, r)| {
                    state.entries.get(key).is_some_and(|row| {
                        row.admissible_metadata && row.fingerprint == r.fingerprint
                    })
                }),
            "diagnostic receipt no longer matches exact admitted metadata",
        )?;
    }
    let mut reason_counts = BTreeMap::<RejectionReason, usize>::new();
    let mut candidates = Vec::new();
    let mut private_hints = Vec::new();
    let mut rejected_candidates = 0;
    let mut quarantined = BTreeMap::new();
    let mut output_bytes = 0;
    let mut deferred_candidates = 0;
    let mut held_existing_changes = 0;
    let mut downloaded = 0;
    let mut attempted = 0;
    // Refresh exact source messages; the checkpoint contains no stale URL.
    for (key, locator) in &state.locators {
        let row = &state.entries[key];
        let receipt = skip.get(key);
        if new_only {
            if let Some(receipt) = receipt {
                if receipt.fingerprint != row.fingerprint {
                    held_existing_changes += 1;
                }
                continue;
            }
        }
        if !row.admissible_metadata {
            continue;
        }
        if targeted {
            // Never re-fetch a new, edited or already sanitized source in either mode.
            if !receipt
                .is_some_and(|r| targeted_receipt(cfg, r) && r.fingerprint == row.fingerprint)
            {
                continue;
            }
        } else if receipt.is_some_and(|r| r.fingerprint == row.fingerprint) {
            continue;
        }
        if attempted >= cfg.max_candidates
            || downloaded >= MAX_CANDIDATE_BYTES
            || output_bytes >= MAX_OUTPUT_BYTES
        {
            deferred_candidates += 1;
            continue;
        }
        attempted += 1;
        let live: ApiMessage = decode(&request(
            t,
            &Request::Witness(c.clone(), locator.message_id.clone()),
            MAX_PAGE_BYTES,
        )?)?;
        require(
            live.id == locator.message_id && live.channel_id == *c,
            "refreshed message scope mismatch",
        )?;
        let m = live.normalized()?;
        let Some(a) = m.attachments.iter().find(|a| a.id == locator.attachment_id) else {
            rejected_candidates += 1;
            *reason_counts
                .entry(RejectionReason::RefreshedAttachmentMissing)
                .or_default() += 1;
            continue;
        };
        // Require the same metadata snapshot reviewed in this scan; edits wait for next poll.
        let fingerprint = digest(
            &serde_json::to_vec(&(
                &m.posted_at,
                &m.edited_at,
                &a.filename,
                &a.content_type,
                a.size,
            ))
            .map_err(|_| "serialize refreshed fingerprint")?,
        );
        if fingerprint != row.fingerprint {
            rejected_candidates += 1;
            *reason_counts
                .entry(RejectionReason::RefreshedMetadataChanged)
                .or_default() += 1;
            continue;
        }
        if !safe_discord_url(&cfg.source.scope, a)
            || !matches!(a.content_type.as_str(), "image/png" | "image/jpeg")
            || a.size == 0
            || a.size > MAX_IMAGE_BYTES
        {
            rejected_candidates += 1;
            *reason_counts
                .entry(RejectionReason::RefreshedMetadataUnsafe)
                .or_default() += 1;
            continue;
        }
        let Some(charged) = candidate_budget_after(downloaded, a.size) else {
            deferred_candidates += 1;
            continue;
        };
        downloaded = charged;
        let raw = match request(t, &Request::Cdn(a.url.clone()), a.size) {
            Ok(bytes) => bytes,
            Err(CDN_EXCEEDS_DECLARED) => {
                rejected_candidates += 1;
                let reason = RejectionReason::DownloadExceedsDeclaredSize;
                *reason_counts.entry(reason).or_default() += 1;
                quarantined.insert(key.clone(), quarantine(&row.fingerprint, reason));
                continue;
            }
            Err(error) => return Err(error),
        };
        if raw.len() != a.size {
            rejected_candidates += 1;
            let reason = RejectionReason::DownloadSizeMismatch;
            *reason_counts.entry(reason).or_default() += 1;
            quarantined.insert(key.clone(), quarantine(&row.fingerprint, reason));
            continue;
        }
        let (asset, png, managed) = match sanitize_with_color(&raw) {
            Ok(value) => value,
            Err(error) => {
                rejected_candidates += 1;
                let reason = classify_sanitizer_error(error);
                *reason_counts.entry(reason).or_default() += 1;
                quarantined.insert(key.clone(), quarantine(&row.fingerprint, reason));
                continue;
            }
        };
        // Diagnostic mode is classification only. Even now-decodable bytes
        // stay in memory and the existing quarantine remains in place.
        if cfg.diagnose_quarantine {
            let reason = RejectionReason::RetrySanitizedStillQuarantined;
            *reason_counts.entry(reason).or_default() += 1;
            quarantined.insert(key.clone(), quarantine(&row.fingerprint, reason));
            continue;
        }
        if cfg.retry_embedded_profile && !managed {
            rejected_candidates += 1;
            let reason = RejectionReason::RefreshedProfileAbsent;
            *reason_counts.entry(reason).or_default() += 1;
            quarantined.insert(key.clone(), quarantine(&row.fingerprint, reason));
            continue;
        }
        if output_bytes + png.len() > MAX_OUTPUT_BYTES {
            deferred_candidates += 1;
            continue;
        }
        output_bytes += png.len();
        let imported_at =
            DateTime::<Utc>::from(SystemTime::now()).to_rfc3339_opts(SecondsFormat::AutoSi, true);
        require(
            date(&imported_at)? >= date(&m.posted_at)?
                && m.edited_at
                    .as_deref()
                    .map(date)
                    .transpose()?
                    .is_none_or(|edited| {
                        date(&imported_at).is_ok_and(|imported| imported >= edited)
                    }),
            "source timestamp later than import",
        )?;
        private_hints.push(Hint {
            source_key: key.clone(),
            caption: live.content.chars().take(1024).collect(),
        });
        candidates.push((
            Candidate {
                source_key: key.clone(),
                fingerprint: row.fingerprint.clone(),
                asset,
                posted_at: m.posted_at,
                source_modified_at: m.edited_at,
                imported_at,
            },
            png,
        ));
    }
    let observed = state.entries.len();
    let complete = finished && !cfg.recent_only;
    let mut inventory = None;
    let mut checkpoint = None;
    if complete || cfg.recent_only {
        inventory = Some(Inventory {
            namespace: state.namespace.clone(),
            entries: state.entries.clone(),
        });
    }
    // Retain complete locators when a bounded candidate drain remains. No
    // subsequent poll re-downloads a receipt with the same fingerprint.
    if !cfg.recent_only
        && (!complete || targeted || (cfg.max_candidates > 0 && deferred_candidates > 0))
    {
        state.validate(&cfg.source)?;
        checkpoint = Some(state);
    }
    Ok(LiveResult {
        inventory,
        checkpoint,
        candidates,
        hints: private_hints,
        rejected_candidates,
        quarantined,
        reason_counts,
        diagnostic_attempted: if cfg.diagnose_quarantine {
            attempted
        } else {
            0
        },
        profile_retry_attempted: if cfg.retry_embedded_profile {
            attempted
        } else {
            0
        },
        deferred_candidates,
        held_existing_changes,
        observed,
        complete,
    })
}

fn env(name: &str) -> Result<String> {
    std::env::var(name).map_err(|_| "required private environment missing")
}
fn optional_num(name: &str, default: usize) -> Result<usize> {
    match std::env::var(name) {
        Ok(v) => v.parse().map_err(|_| "invalid live budget"),
        Err(std::env::VarError::NotPresent) => Ok(default),
        Err(_) => Err("invalid live budget"),
    }
}
fn private_dir(path: &Path) -> Result<()> {
    require(path.is_absolute(), "private staging must be absolute")?;
    let meta = fs::symlink_metadata(path).map_err(|_| "private staging unavailable")?;
    require(
        meta.is_dir() && !meta.file_type().is_symlink(),
        "private staging must be real directory",
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        require(
            meta.permissions().mode() & 0o077 == 0,
            "private staging permissions must be 0700",
        )?;
    }
    Ok(())
}
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_idempotent(
        path,
        &serde_json::to_vec_pretty(value).map_err(|_| "private JSON serialization failed")?,
        MAX_JSON_BYTES,
    )
}

/// Merge a recent observation without treating unseen older messages as absent.
pub fn reconcile_inventory(
    mut observed: Inventory,
    previous: Option<&Inventory>,
    complete: bool,
) -> Result<(Inventory, Plan)> {
    if !complete {
        if let Some(previous) = previous {
            require(
                previous.namespace == observed.namespace,
                "inventory scope changed",
            )?;
            for (k, v) in &previous.entries {
                observed
                    .entries
                    .entry(k.clone())
                    .or_insert_with(|| v.clone());
            }
        }
    }
    let report = plan(&observed, previous)?;
    Ok((observed, report))
}

pub fn run_from_env() -> Result<()> {
    require(
        env("GALLERY_LIVE_READ")? == "YES_PRIVATE_READ_ONLY",
        "live read requires explicit opt-in",
    )?;
    let stage = PathBuf::from(env("GALLERY_PRIVATE_STAGE")?);
    private_dir(&stage)?;
    require(
        fs::read_dir(&stage)
            .map_err(|_| "private staging unavailable")?
            .next()
            .is_none(),
        "private stage must start empty",
    )?;
    let cfg = LiveConfig {
        source: Config {
            scope: Scope {
                guild_id: env("GALLERY_GUILD_ID")?,
                channel_id: env("GALLERY_CHANNEL_ID")?,
            },
            source_salt: env("GALLERY_SOURCE_SALT")?,
        },
        witness_message: env("GALLERY_WITNESS_MESSAGE_ID")?,
        witness_attachment: env("GALLERY_WITNESS_ATTACHMENT_ID")?,
        max_pages: optional_num("GALLERY_MAX_PAGES", 32)?,
        max_candidates: optional_num("GALLERY_MAX_CANDIDATES", 0)?,
        recent_only: match std::env::var("GALLERY_SCAN_MODE").as_deref() {
            Ok("recent") => true,
            Ok("full") | Err(_) => false,
            _ => return Err("invalid scan mode"),
        },
        diagnose_quarantine: match std::env::var("GALLERY_DIAGNOSE_QUARANTINE").as_deref() {
            Ok("MATCH_EXISTING_PRIVATE_RECEIPTS") => true,
            Err(std::env::VarError::NotPresent) => false,
            _ => return Err("invalid diagnostic opt-in"),
        },
        retry_embedded_profile: match std::env::var("GALLERY_RETRY_EMBEDDED_PROFILE").as_deref() {
            Ok("MATCH_CLASSIFIED_PRIVATE_RECEIPTS") => true,
            Err(std::env::VarError::NotPresent) => false,
            _ => return Err("invalid profile retry opt-in"),
        },
    };
    let mut old: Option<Inventory> = std::env::var("GALLERY_PREVIOUS_INVENTORY")
        .ok()
        .map(|v| read_json(Path::new(&v)))
        .transpose()?;
    let mut receipts: BTreeMap<String, Receipt> = std::env::var("GALLERY_PREVIOUS_RECEIPTS")
        .ok()
        .map(|v| read_json(Path::new(&v)))
        .transpose()?
        .unwrap_or_default();
    require(
        receipts.iter().all(|(k, v)| {
            opaque(k)
                && hex(&v.fingerprint, 64)
                && (v.state == ReceiptState::Quarantined || v.reason.is_none())
        }),
        "invalid private receipt index",
    )?;
    // Never log token/config, raw error payloads or signed attachment URLs.
    let mut transport = Https::new(env("GALLERY_BOT_TOKEN")?)?;
    let checkpoint: Option<Checkpoint> = std::env::var("GALLERY_PREVIOUS_CHECKPOINT")
        .ok()
        .map(|v| read_json(Path::new(&v)))
        .transpose()?;
    if cfg.diagnose_quarantine || cfg.retry_embedded_profile {
        let prior = checkpoint.as_ref().ok_or("diagnostic checkpoint missing")?;
        let inventory = old.as_ref().ok_or("diagnostic inventory missing")?;
        require(
            prior.namespace == inventory.namespace && prior.entries == inventory.entries,
            "diagnostic checkpoint and inventory differ",
        )?;
        plan(inventory, None)?;
    }
    let new_only = match std::env::var("GALLERY_NEW_ONLY").as_deref() {
        Ok("YES_NEW_RECEIPTS_ONLY") => true,
        Err(std::env::VarError::NotPresent) => false,
        _ => return Err("invalid new-only opt-in"),
    };
    let out = if new_only {
        ingest_new_only(&mut transport, &cfg, &receipts, checkpoint)?
    } else {
        ingest(&mut transport, &cfg, &receipts, checkpoint)?
    };
    if new_only {
        println!(
            "gallery new-only held existing changes: {}",
            out.held_existing_changes
        );
    }
    let mut report = None;
    if let Some(observed) = out.inventory {
        if cfg.diagnose_quarantine || cfg.retry_embedded_profile {
            let prior = old.as_ref().ok_or("diagnostic inventory missing")?;
            require(
                prior.namespace == observed.namespace && prior.entries == observed.entries,
                "diagnostic history changed; no reconciliation",
            )?;
            report = Some(plan(prior, Some(prior))?);
        } else {
            let (merged, delta) = reconcile_inventory(observed, old.as_ref(), out.complete)?;
            report = Some(delta);
            old = Some(merged);
        }
    }
    // Private output only. Completion marker (inventory) is written last.
    let mut records = Vec::new();
    for (candidate, bytes) in out.candidates {
        write_idempotent(
            &stage.join(format!("{}.png", candidate.asset.sha256)),
            &bytes,
            MAX_IMAGE_BYTES,
        )?;
        receipts.insert(
            candidate.source_key.clone(),
            Receipt {
                fingerprint: candidate.fingerprint.clone(),
                state: ReceiptState::Sanitized,
                reason: None,
            },
        );
        records.push(candidate);
    }
    write_json(&stage.join("candidates.json"), &records)?;
    write_json(&stage.join("private-hints.json"), &out.hints)?;
    receipts.extend(out.quarantined);
    write_json(&stage.join("receipts.json"), &receipts)?;
    let reason_summary = serde_json::json!({"diagnostic_only":cfg.diagnose_quarantine,"diagnostic_attempted":out.diagnostic_attempted,"profile_retry_attempted":out.profile_retry_attempted,"reasons":out.reason_counts});
    write_json(&stage.join("rejection-summary.json"), &reason_summary)?;
    // Safe aggregate only. No keys, fingerprints, paths or original errors.
    println!(
        "gallery rejection summary: {}",
        serde_json::to_string(&reason_summary).map_err(|_| "serialize reason summary")?
    );
    if let Some(checkpoint) = out.checkpoint {
        write_json(&stage.join("checkpoint.json"), &checkpoint)?;
    }
    if let Some(inventory) = old {
        write_json(&stage.join("inventory.json"), &inventory)?;
    }
    write_json(
        &stage.join("complete-run.json"),
        &serde_json::json!({"complete_history":out.complete,"observed":out.observed}),
    )?;
    // Counts only; no public publication side effects.
    println!("gallery private read: complete_history={} observed={} added={} changed={} absent_requires_review={} staged={} rejected={} deferred={}",out.complete,out.observed,report.as_ref().map_or(0,|r|r.added),report.as_ref().map_or(0,|r|r.changed_metadata),report.as_ref().map_or(0,|r|r.absent_requires_review),records.len(),out.rejected_candidates,out.deferred_candidates);
    Ok(())
}

#[cfg(test)]
mod bounded_body_tests {
    use super::*;
    use std::io::{self, Cursor};

    struct NoRead;
    impl Read for NoRead {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("oversized declared body must not be read");
        }
    }

    #[test]
    fn declared_oversized_cdn_is_classified_without_reading_body() {
        assert_eq!(
            bounded_body(200, false, Some("6"), Some("identity"), 5, NoRead).unwrap(),
            (vec![], true)
        );
        assert_eq!(
            bounded_body(200, true, Some("6"), None, 5, NoRead).unwrap_err(),
            API_EXCEEDS_LIMIT
        );
        assert_eq!(
            bounded_body(429, false, Some("16385"), None, 5, NoRead).unwrap_err(),
            RATE_EXCEEDS_LIMIT
        );
    }

    #[test]
    fn lengthless_body_reads_only_one_probe_byte_and_discards_overflow() {
        let mut data = Cursor::new([0u8; 100]);
        assert_eq!(
            bounded_body(200, false, None, None, 5, &mut data).unwrap(),
            (vec![], true)
        );
        assert_eq!(data.position(), 6);
        let mut data = Cursor::new([0u8; 100]);
        assert_eq!(
            bounded_body(200, true, None, None, 5, &mut data).unwrap_err(),
            API_EXCEEDS_LIMIT
        );
        assert_eq!(data.position(), 6);
        let mut data = Cursor::new(vec![0u8; 16_500]);
        assert_eq!(
            bounded_body(429, false, None, None, 5, &mut data).unwrap_err(),
            RATE_EXCEEDS_LIMIT
        );
        assert_eq!(data.position(), 16_385);
        assert_eq!(
            bounded_body(200, false, None, None, 5, Cursor::new([1u8; 5])).unwrap(),
            (vec![1; 5], false)
        );
    }

    #[test]
    fn malformed_length_and_compressed_response_fail_closed() {
        assert_eq!(
            bounded_body(200, false, Some("invalid"), None, 5, NoRead).unwrap_err(),
            "Discord invalid content length"
        );
        assert_eq!(
            bounded_body(200, false, Some("100"), Some("gzip"), 5, NoRead).unwrap_err(),
            "Discord compressed response refused"
        );
    }

    #[test]
    fn aggregate_budget_reserves_one_probe_byte_per_candidate() {
        assert_eq!(
            candidate_budget_after(0, MAX_IMAGE_BYTES),
            Some(MAX_IMAGE_BYTES + 1)
        );
        assert_eq!(
            candidate_budget_after(MAX_CANDIDATE_BYTES - 6, 5),
            Some(MAX_CANDIDATE_BYTES)
        );
        assert_eq!(candidate_budget_after(MAX_CANDIDATE_BYTES - 5, 5), None);
        assert_eq!(candidate_budget_after(usize::MAX, 5), None);
    }
}
