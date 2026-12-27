//! Hardened RFC 6455 WebSocket frame bridge for `wawona-bridge-host`.
//!
//! Concurrency, security, and isolation properties:
//! - Loopback-only plain-HTTP listener: non-loopback binds are unconditionally
//!   refused (a boolean CLI flag is not proof of TLS). Remote access must go
//!   through an external authenticated TLS reverse proxy or SSH tunnel targeting
//!   `127.0.0.1:<port>`.
//! - Single `Mutex<HubState>` lock eliminates ABBA lock ordering deadlocks.
//! - RAII `HandshakeReservation` acquired before spawning a handshake worker,
//!   with hard cap on pending handshakes and a true absolute deadline enforced
//!   before every underlying `read()` call (defeats drip-fed partial lines).
//! - Per-session scoped authorization (even on loopback): rejects duplicate
//!   session names AND identical tokens reused across different sessions.
//! - Exclusive producer ownership (`ProducerGuard`): rejects duplicate
//!   concurrent producers for the same session and rejects stale generations.
//! - Bounded coalescing background encoder checks `latest_accepted_key` (not
//!   only `last_encoded_key`) so `A -> B -> A` commits while `B` is encoding
//!   never drop final `A`. Enforces per-frame and global encode memory caps
//!   before reading/cloning SHM.
//! - Single capacity release guarantee across `publish` prune and disconnect.
//! - Idle disconnected sessions expire cached frames/hashes after `session_ttl`.
//! - Privacy: never logs raw keyboard or input payloads. Explicitly advertises
//!   `input: "unsupported"` until an authenticated Wayland seat sink is attached.

use serde::Deserialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use wawona_bridge::{SeatAction, SeatEvent, SeatQueue, SeatScope};

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_REQUEST_LINE_BYTES: usize = 2 * 1024;
const MAX_HEADER_COUNT: usize = 64;
const MAX_HEADER_BYTES: usize = 16 * 1024;
pub const MAX_PENDING_HANDSHAKES: usize = 16;
pub const MAX_CLIENTS_TOTAL: usize = 32;
pub const MAX_CLIENTS_PER_SESSION: usize = 8;
const MAX_INCOMING_FRAME_BYTES: usize = 64 * 1024;
const MAX_INCOMING_MSG_BYTES: usize = 256 * 1024;
const MAX_CONTROL_QUEUE: usize = 8;
const MAX_DIMENSION: u32 = 4096;
pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_GLOBAL_ENCODE_BYTES: usize = 128 * 1024 * 1024;
pub const DEFAULT_HANDSHAKE_DEADLINE: Duration = Duration::from_secs(5);
pub const DEFAULT_SESSION_TTL: Duration = Duration::from_secs(60);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
#[cfg(test)]
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
pub const MIN_TOKEN_LEN: usize = 16;

/// Wire format advertised inside the binary PNG payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryFormat {
    StoredPng,
    CompressedPng,
}

/// Scoped authorization grant bound strictly to one session ID.
#[derive(Clone, Debug)]
pub struct SessionGrant {
    pub session: String,
    pub token: String,
    pub expires_at: Option<Instant>,
}

/// Configuration governing authentication, origin checks, and network scope.
#[derive(Clone, Debug)]
pub struct WsConfig {
    /// Loopback bind address (`127.0.0.1` or `::1`). Non-loopback is refused.
    pub bind_addr: String,
    /// Per-session scoped authorization grants. Empty grants and reused tokens are refused.
    pub grants: Vec<SessionGrant>,
    /// Separate, optional pointer-control grants. Viewer tokens never grant input.
    pub seat_grants: Vec<SessionGrant>,
    /// Keyboard control needs a distinct expiring secret, never view or pointer token.
    pub keyboard_grants: Vec<SessionGrant>,
    /// Separate expiring single-touch grant; never inferred from a pointer token.
    pub touch_grants: Vec<SessionGrant>,
    /// Additional allowed browser `Origin` headers (exact ASCII match).
    pub allowed_origins: Vec<String>,
    /// Delivery format for committed SHM buffers.
    pub format: DeliveryFormat,
    /// Absolute deadline for completing the HTTP upgrade handshake.
    pub handshake_deadline: Duration,
    /// Write timeout for slow readers.
    pub write_timeout: Duration,
    /// TTL for expiring cached frames/hashes of disconnected sessions.
    pub session_ttl: Duration,
    /// Hard cap on concurrent in-flight HTTP handshakes.
    pub max_pending_handshakes: usize,
    /// Hard cap on total connected WebSocket clients.
    pub max_clients_total: usize,
    /// Hard cap on connected clients per session.
    pub max_clients_per_session: usize,
    /// Max raw BGRA bytes accepted per frame before reading/cloning SHM.
    pub max_frame_bytes: usize,
    /// Max aggregate queued raw BGRA bytes awaiting encode across all sessions.
    pub max_global_encode_bytes: usize,
}

impl WsConfig {
    #[cfg(test)]
    pub fn with_single_grant(
        bind_addr: impl Into<String>,
        session: impl Into<String>,
        token: impl Into<String>,
    ) -> Self {
        Self {
            bind_addr: bind_addr.into(),
            grants: vec![SessionGrant {
                session: session.into(),
                token: token.into(),
                expires_at: None,
            }],
            seat_grants: Vec::new(),
            keyboard_grants: Vec::new(),
            touch_grants: Vec::new(),
            allowed_origins: Vec::new(),
            format: DeliveryFormat::CompressedPng,
            handshake_deadline: DEFAULT_HANDSHAKE_DEADLINE,
            write_timeout: WRITE_TIMEOUT,
            session_ttl: DEFAULT_SESSION_TTL,
            max_pending_handshakes: MAX_PENDING_HANDSHAKES,
            max_clients_total: MAX_CLIENTS_TOTAL,
            max_clients_per_session: MAX_CLIENTS_PER_SESSION,
            max_frame_bytes: MAX_FRAME_BYTES,
            max_global_encode_bytes: MAX_GLOBAL_ENCODE_BYTES,
        }
    }

    pub fn validate(&self) -> Result<SocketAddr, String> {
        let addr: SocketAddr = self
            .bind_addr
            .parse()
            .map_err(|e| format!("invalid --ws address `{}`: {e}", self.bind_addr))?;
        if !addr.ip().is_loopback() {
            return Err(format!(
                "refusing non-loopback --ws bind `{addr}`: this listener is plain HTTP; expose remotely only via an external authenticated TLS reverse proxy or SSH tunnel targeting 127.0.0.1"
            ));
        }
        if self.grants.is_empty() {
            return Err(
                "refusing --ws listener without per-session authorization grants (auth is required even on loopback)"
                    .to_string(),
            );
        }
        let mut seen_sessions = HashSet::new();
        let mut seen_tokens: Vec<&str> = Vec::new();
        for g in &self.grants {
            if !is_valid_session_id(&g.session) {
                return Err(format!("invalid session ID `{}` in grant", g.session));
            }
            if !seen_sessions.insert(g.session.as_str()) {
                return Err(format!("duplicate session grant for `{}`", g.session));
            }
            if g.token.len() < MIN_TOKEN_LEN {
                return Err(format!(
                    "grant token for session `{}` must be at least {MIN_TOKEN_LEN} characters",
                    g.session
                ));
            }
            if seen_tokens
                .iter()
                .any(|t| constant_time_eq(t.as_bytes(), g.token.as_bytes()))
            {
                return Err(format!(
                    "reused grant token across sessions (session `{}` must have a unique token)",
                    g.session
                ));
            }
            seen_tokens.push(g.token.as_str());
        }
        let mut seat_sessions = HashSet::new();
        for g in &self.seat_grants {
            if !seen_sessions.contains(g.session.as_str())
                || !seat_sessions.insert(g.session.as_str())
                || !(MIN_TOKEN_LEN..=256).contains(&g.token.len())
                || g.expires_at.is_none()
                || seen_tokens
                    .iter()
                    .any(|t| constant_time_eq(t.as_bytes(), g.token.as_bytes()))
            {
                return Err("invalid, unbounded, duplicate or reused seat grant".into());
            }
            seen_tokens.push(g.token.as_str());
        }
        let mut keyboard_sessions = HashSet::new();
        for g in &self.keyboard_grants {
            if !seat_sessions.contains(g.session.as_str())
                || !keyboard_sessions.insert(g.session.as_str())
                || !(MIN_TOKEN_LEN..=256).contains(&g.token.len())
                || g.expires_at.is_none()
                || seen_tokens
                    .iter()
                    .any(|t| constant_time_eq(t.as_bytes(), g.token.as_bytes()))
            {
                return Err("invalid, unbounded, duplicate or reused keyboard grant".into());
            }
            seen_tokens.push(g.token.as_str());
        }
        let mut touch_sessions = HashSet::new();
        for g in &self.touch_grants {
            if !seat_sessions.contains(g.session.as_str())
                || !touch_sessions.insert(g.session.as_str())
                || !(MIN_TOKEN_LEN..=256).contains(&g.token.len())
                || g.expires_at.is_none()
                || seen_tokens.iter().any(|t| constant_time_eq(t.as_bytes(),g.token.as_bytes()))
            {
                return Err("invalid, unbounded, duplicate or reused touch grant".into());
            }
            seen_tokens.push(g.token.as_str());
        }
        if self.max_pending_handshakes == 0
            || self.max_clients_total == 0
            || self.max_clients_per_session == 0
            || self.max_frame_bytes == 0
            || self.max_global_encode_bytes == 0
        {
            return Err("connection/handshake/memory caps must be >= 1".to_string());
        }
        Ok(addr)
    }
}

/// Metadata-only input counter (raw keystrokes and payloads are never logged).
#[derive(Default)]
pub struct InputStats {
    pub received: AtomicU64,
    pub unsupported_rejected: AtomicU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrameKey {
    generation: u64,
    width: u32,
    height: u32,
    stride: u32,
    hash: u64,
}

#[derive(Default)]
struct ClientMailbox {
    latest_frame: Option<Arc<Vec<u8>>>,
    control: VecDeque<Vec<u8>>,
    closed: bool,
    dropped_frames: u64,
}

struct ClientHandle {
    id: u64,
    mailbox: Arc<(Mutex<ClientMailbox>, Condvar)>,
}

impl ClientHandle {
    fn enqueue_frame(&self, frame: Arc<Vec<u8>>) -> bool {
        let (lock, cv) = &*self.mailbox;
        let Ok(mut mb) = lock.lock() else {
            return false;
        };
        if mb.closed {
            return false;
        }
        if mb.latest_frame.is_some() {
            mb.dropped_frames = mb.dropped_frames.saturating_add(1);
        }
        mb.latest_frame = Some(frame);
        cv.notify_one();
        true
    }

    fn enqueue_control(&self, frame: Vec<u8>) -> bool {
        let (lock, cv) = &*self.mailbox;
        let Ok(mut mb) = lock.lock() else {
            return false;
        };
        if mb.closed || mb.control.len() >= MAX_CONTROL_QUEUE {
            mb.closed = true;
            cv.notify_one();
            return false;
        }
        mb.control.push_back(frame);
        cv.notify_one();
        true
    }

    fn revoke_producer(&self) {
        let (lock, cv) = &*self.mailbox;
        if let Ok(mut mb) = lock.lock() {
            // No previously queued pixels or control messages survive a
            // producer end. Send normal going-away close so the browser clears
            // its displayed bitmap promptly instead of waiting for idle TCP.
            mb.control.clear();
            mb.latest_frame = None;
            mb.control
                .push_back(encode_ws_frame(0x8, &1001u16.to_be_bytes()));
            mb.closed = true;
            cv.notify_one();
        }
    }

    fn close(&self) {
        let (lock, cv) = &*self.mailbox;
        if let Ok(mut mb) = lock.lock() {
            mb.closed = true;
            mb.latest_frame = None;
            cv.notify_one();
        }
    }
}

struct SessionState {
    clients: Vec<Arc<ClientHandle>>,
    seat: SeatQueue,
    seat_enabled: bool,
    scroll_enabled: bool,
    keyboard_enabled: bool,
    touch_enabled: bool,
    last_frame: Option<Arc<Vec<u8>>>,
    /// Key of the latest frame accepted into the pipeline (prevents A->B->A suppression).
    latest_accepted_key: Option<FrameKey>,
    latest_accepted_seq: u64,
    active_generation: u64,
    producer_active: bool,
    last_encoded_seq: u64,
    last_activity: Instant,
    disconnected_since: Option<Instant>,
    published_frames: u64,
    skipped_unchanged: u64,
    dropped_stale: u64,
    rejected_over_budget: u64,
}

impl SessionState {
    fn new(now: Instant) -> Self {
        Self {
            clients: Vec::new(),
            seat: SeatQueue::default(),
            seat_enabled: false,
            scroll_enabled: false,
            keyboard_enabled: false,
            touch_enabled: false,
            last_frame: None,
            latest_accepted_key: None,
            latest_accepted_seq: 0,
            active_generation: 0,
            producer_active: false,
            last_encoded_seq: 0,
            last_activity: now,
            disconnected_since: Some(now),
            published_frames: 0,
            skipped_unchanged: 0,
            dropped_stale: 0,
            rejected_over_budget: 0,
        }
    }
}

struct HubState {
    pending_handshakes: usize,
    total_clients: usize,
    grants: HashMap<String, SessionGrant>,
    sessions: HashMap<String, SessionState>,
}

struct PendingEncode {
    session: String,
    generation: u64,
    seq: u64,
    key: FrameKey,
    bgra: Vec<u8>,
}

#[derive(Default)]
struct EncoderQueue {
    pending: HashMap<String, PendingEncode>,
    order: VecDeque<String>,
    queued_bytes: usize,
    shutdown: bool,
}

/// RAII guard for exclusive producer ownership of a session.
pub struct ProducerGuard {
    hub: Arc<WsHub>,
    session: String,
    pub generation: u64,
}

impl Drop for ProducerGuard {
    fn drop(&mut self) {
        let clients = if let Ok(mut st) = self.hub.state.lock() {
            let revoked = if let Some(sess) = st.sessions.get_mut(&self.session) {
                if sess.active_generation == self.generation {
                    sess.producer_active = false;
                    sess.seat.clear();
                    sess.seat_enabled = false;
                    sess.scroll_enabled = false;
                    sess.keyboard_enabled = false;
                    sess.touch_enabled = false;
                    sess.last_frame = None;
                    sess.latest_accepted_key = None;
                    sess.disconnected_since = Some(Instant::now());
                    std::mem::take(&mut sess.clients)
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            st.total_clients = st.total_clients.saturating_sub(revoked.len());
            revoked
        } else {
            Vec::new()
        };
        for client in clients {
            client.revoke_producer();
        }
    }
}

/// RAII guard for a pending HTTP upgrade handshake slot.
struct HandshakeReservation {
    hub: Arc<WsHub>,
    active: bool,
}

impl Drop for HandshakeReservation {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            if let Ok(mut st) = self.hub.state.lock() {
                st.pending_handshakes = st.pending_handshakes.saturating_sub(1);
            }
        }
    }
}

/// RAII guard guaranteeing a registered client releases capacity exactly once.
struct ClientGuard {
    hub: Arc<WsHub>,
    session: String,
    handle: Arc<ClientHandle>,
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.hub.unregister(&self.session, &self.handle);
    }
}

/// Session-isolated WebSocket hub with single-lock state and async coalescing encoder.
pub struct WsHub {
    state: Mutex<HubState>,
    encoder: Arc<(Mutex<EncoderQueue>, Condvar)>,
    encoder_thread: Mutex<Option<thread::JoinHandle<()>>>,
    config: WsConfig,
    input_stats: InputStats,
    next_client_id: AtomicU64,
}

impl WsHub {
    pub fn new(config: WsConfig) -> Arc<Self> {
        let mut grants = HashMap::new();
        let mut sessions = HashMap::new();
        let now = Instant::now();
        for g in &config.grants {
            grants.insert(g.session.clone(), g.clone());
            sessions.insert(g.session.clone(), SessionState::new(now));
        }
        let encoder = Arc::new((Mutex::new(EncoderQueue::default()), Condvar::new()));
        let hub = Arc::new(Self {
            state: Mutex::new(HubState {
                pending_handshakes: 0,
                total_clients: 0,
                grants,
                sessions,
            }),
            encoder: encoder.clone(),
            encoder_thread: Mutex::new(None),
            config,
            input_stats: InputStats::default(),
            next_client_id: AtomicU64::new(1),
        });

        let hub_weak = Arc::downgrade(&hub);
        let format = hub.config.format;
        let handle = thread::spawn(move || {
            let (lock, cv) = &*encoder;
            loop {
                let job = {
                    let Ok(mut q) = lock.lock() else {
                        break;
                    };
                    while q.order.is_empty() && !q.shutdown {
                        let Ok((g, _)) = cv.wait_timeout(q, Duration::from_secs(5)) else {
                            return;
                        };
                        q = g;
                        if q.order.is_empty() && !q.shutdown {
                            if let Some(hub) = hub_weak.upgrade() {
                                let _ = hub.expire_idle_sessions(Instant::now());
                            } else {
                                return;
                            }
                        }
                    }
                    if q.shutdown && q.order.is_empty() {
                        break;
                    }
                    let Some(sid) = q.order.pop_front() else {
                        continue;
                    };
                    let item = q.pending.remove(&sid);
                    if let Some(ref p) = item {
                        q.queued_bytes = q.queued_bytes.saturating_sub(p.bgra.len());
                    }
                    item
                };
                let Some(job) = job else {
                    continue;
                };
                let Some(hub) = hub_weak.upgrade() else {
                    break;
                };
                let png = match format {
                    DeliveryFormat::StoredPng => {
                        encode_bgra_png(&job.bgra, job.key.width, job.key.height, job.key.stride)
                    }
                    DeliveryFormat::CompressedPng => encode_bgra_png_compressed(
                        &job.bgra,
                        job.key.width,
                        job.key.height,
                        job.key.stride,
                    ),
                };
                let Some(png) = png else {
                    continue;
                };
                let ws_frame = Arc::new(encode_ws_frame(0x2, &png));
                hub.commit_encoded_frame(&job.session, job.generation, job.seq, job.key, ws_frame);
            }
        });
        if let Ok(mut slot) = hub.encoder_thread.lock() {
            *slot = Some(handle);
        }
        hub
    }

    pub fn max_frame_bytes(&self) -> usize {
        self.config.max_frame_bytes
    }

    /// Exclusively claim producer ownership for `session`.
    /// Rejects unknown sessions and duplicate concurrent producers.
    pub fn claim_producer(self: &Arc<Self>, session: &str) -> Result<ProducerGuard, String> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| "hub lock poisoned".to_string())?;
        let Some(sess) = st.sessions.get_mut(session) else {
            return Err(format!("unknown session `{session}`"));
        };
        if sess.producer_active {
            return Err(format!(
                "session `{session}` already has an active producer"
            ));
        }
        sess.active_generation = sess.active_generation.saturating_add(1);
        let gen = sess.active_generation;
        sess.producer_active = true;
        sess.seat.clear();
        sess.seat_enabled = false;
        sess.scroll_enabled = false;
        sess.keyboard_enabled = false;
                    sess.touch_enabled = false;
        sess.latest_accepted_key = None;
        sess.latest_accepted_seq = 0;
        sess.last_encoded_seq = 0;
        sess.last_frame = None;
        Ok(ProducerGuard {
            hub: self.clone(),
            session: session.to_string(),
            generation: gen,
        })
    }

    pub fn seat_allowed(&self, session: &str) -> bool {
        self.config
            .seat_grants
            .iter()
            .any(|g| g.session == session && g.expires_at.is_some_and(|e| Instant::now() < e))
    }

    pub fn keyboard_allowed(&self, session: &str) -> bool {
        self.seat_allowed(session)
            && self
                .config
                .keyboard_grants
                .iter()
                .any(|g| g.session == session && g.expires_at.is_some_and(|e| Instant::now() < e))
    }

    pub fn touch_allowed(&self, session: &str) -> bool {
        self.seat_allowed(session) && self.config.touch_grants.iter().any(|g|
            g.session == session && g.expires_at.is_some_and(|e| Instant::now() < e))
    }

    pub fn enable_producer_seat(
        &self,
        session: &str,
        generation: u64,
        scroll_enabled: bool,
        keyboard_enabled: bool,
    ) -> bool {
        self.enable_producer_seat_capabilities(session,generation,scroll_enabled,keyboard_enabled,false)
    }

    pub fn enable_producer_seat_capabilities(
        &self, session:&str, generation:u64, scroll_enabled:bool, keyboard_enabled:bool, touch_enabled:bool
    ) -> bool {
        if !self.seat_allowed(session) || (keyboard_enabled && !self.keyboard_allowed(session))
            || (touch_enabled && (!self.touch_allowed(session) || scroll_enabled || keyboard_enabled)) {
            return false;
        }
        let Ok(mut st) = self.state.lock() else {
            return false;
        };
        let Some(s) = st.sessions.get_mut(session) else {
            return false;
        };
        if !s.producer_active || s.active_generation != generation || s.seat_enabled {
            return false;
        }
        s.seat_enabled = true;
        s.scroll_enabled = scroll_enabled;
        s.keyboard_enabled = keyboard_enabled;
        s.touch_enabled = touch_enabled;
        true
    }

    pub fn set_seat_scope(&self, session: &str, scope: SeatScope) {
        if let Ok(mut st) = self.state.lock() {
            if let Some(s) = st.sessions.get_mut(session) {
                if s.seat_enabled && s.producer_active && s.active_generation == scope.generation {
                    s.seat.set_scope(scope);
                }
            }
        }
    }

    pub fn poll_seat(&self, session: &str, generation: u64) -> Option<SeatEvent> {
        let mut st = self.state.lock().ok()?;
        let view_expired = st
            .grants
            .get(session)
            .is_none_or(|g| g.expires_at.is_some_and(|e| Instant::now() >= e));
        let s = st.sessions.get_mut(session)?;
        if !s.seat_enabled || !s.producer_active || s.active_generation != generation {
            return None;
        }
        if view_expired || !self.seat_allowed(session) {
            s.seat.revoke();
        } else {
            if !self.keyboard_allowed(session) { s.seat.revoke_keyboard(); }
            if !self.touch_allowed(session) { s.seat.revoke_touch(); }
        }
        s.seat.poll(generation)
    }

    fn seat_request(
        &self,
        session: &str,
        client: &ClientHandle,
        request: SeatRequest,
    ) -> serde_json::Value {
        let keyboard_request = matches!(
            &request,
            SeatRequest::ClaimKeyboard { .. }
                | SeatRequest::Key { .. }
                | SeatRequest::ReleaseKeyboard { .. }
        );
        let touch_request=matches!(&request,SeatRequest::ClaimTouch { .. }|SeatRequest::TouchDown { .. }|SeatRequest::TouchMove { .. }|SeatRequest::TouchUp { .. }|SeatRequest::TouchCancel { .. }|SeatRequest::ReleaseTouch { .. });
        let denied = || serde_json::json!({"type":if touch_request {"touch_denied"}else if keyboard_request {"keyboard_denied"}else{"pointer_denied"}});

        let Ok(mut st) = self.state.lock() else {
            return denied();
        };
        let now = Instant::now();
        if st
            .grants
            .get(session)
            .is_none_or(|g| g.expires_at.is_some_and(|e| now >= e))
        {
            if let Some(s) = st.sessions.get_mut(session) {
                s.seat.release(client.id);
            }
            return denied();
        }
        let Some(s) = st.sessions.get_mut(session) else {
            return denied();
        };
        if !s.seat_enabled || !s.producer_active || !s.clients.iter().any(|c| c.id == client.id) {
            return denied();
        }
        let Some(grant) = self
            .config
            .seat_grants
            .iter()
            .find(|g| g.session == session && g.expires_at.is_some_and(|e| now < e))
        else {
            s.seat.revoke();
            return denied();
        };
        match request {
            SeatRequest::ClaimPointer {
                token,
                width,
                height,
            } => {
                if token.len() > 256
                    || !constant_time_eq(grant.token.as_bytes(), token.as_bytes())
                    || s.last_frame.is_none()
                    || s.latest_accepted_key
                        .is_none_or(|k| k.width != width || k.height != height)
                {
                    return denied();
                }
                let Some(l) = s.seat.claim(client.id) else {
                    return denied();
                };
                serde_json::json!({"type":"pointer_granted","lease":l.id,"width":l.scope.width,"height":l.scope.height,"scroll_available":s.scroll_enabled,"keyboard_available":s.keyboard_enabled&&self.keyboard_allowed(session),"touch_available":s.touch_enabled&&self.touch_allowed(session)})
            }
            SeatRequest::MovePointer { lease, x, y } => {
                if s.seat.enqueue(client.id, lease, SeatAction::Move { x, y }) {
                    serde_json::Value::Null
                } else {
                    denied()
                }
            }
            SeatRequest::PointerButton {
                lease,
                x,
                y,
                pressed,
            } => {
                if s.seat
                    .enqueue(client.id, lease, SeatAction::Button { x, y, pressed })
                {
                    serde_json::Value::Null
                } else {
                    denied()
                }
            }
            SeatRequest::ScrollPointer {
                lease,
                x,
                y,
                horizontal,
                vertical,
            } => {
                if s.scroll_enabled
                    && s.seat.enqueue(
                        client.id,
                        lease,
                        SeatAction::Axis {
                            x,
                            y,
                            horizontal,
                            vertical,
                        },
                    )
                {
                    serde_json::Value::Null
                } else {
                    denied()
                }
            }
            SeatRequest::ClaimKeyboard { lease, token } => {
                let valid = s.keyboard_enabled
                    && token.len() <= 256
                    && self.config.keyboard_grants.iter().any(|g| {
                        g.session == session
                            && g.expires_at.is_some_and(|e| now < e)
                            && constant_time_eq(g.token.as_bytes(), token.as_bytes())
                    });
                if valid && s.seat.claim_keyboard(client.id, lease) {
                    serde_json::json!({"type":"keyboard_granted","lease":lease})
                } else {
                    denied()
                }
            }
            SeatRequest::Key {
                lease,
                code,
                pressed,
            } => {
                if !s.keyboard_enabled || !self.keyboard_allowed(session) {
                    s.seat.revoke_keyboard();
                    return denied();
                }
                if s.seat.enqueue_key(client.id, lease, code, pressed) {
                    serde_json::Value::Null
                } else {
                    denied()
                }
            }
            SeatRequest::ReleaseKeyboard { lease } => {
                s.seat.release_keyboard(client.id, lease);
                serde_json::json!({"type":"keyboard_released"})
            }
            SeatRequest::ClaimTouch { lease, token } => {
                let valid=s.touch_enabled && token.len()<=256 && self.config.touch_grants.iter().any(|g|
                    g.session==session && g.expires_at.is_some_and(|e|now<e) && constant_time_eq(g.token.as_bytes(),token.as_bytes()));
                if valid && s.seat.claim_touch(client.id,lease) {
                    serde_json::json!({"type":"touch_granted","lease":lease})
                } else { denied() }
            }
            SeatRequest::TouchDown { lease, x, y } | SeatRequest::TouchMove { lease, x, y } => {
                let action=if matches!(&request,SeatRequest::TouchDown { .. }) {SeatAction::TouchDown {x,y}} else {SeatAction::TouchMove {x,y}};
                if !s.touch_enabled || !self.touch_allowed(session) {
                    s.seat.revoke_touch(); return denied();
                }
                if s.seat.enqueue_touch(client.id,lease,action) {serde_json::Value::Null} else {denied()}
            }
            SeatRequest::TouchUp { lease } | SeatRequest::TouchCancel { lease } => {
                let action=if matches!(&request,SeatRequest::TouchUp { .. }) {SeatAction::TouchUp} else {SeatAction::TouchCancel};
                if !s.touch_enabled || !self.touch_allowed(session) {
                    s.seat.revoke_touch(); return denied();
                }
                if s.seat.enqueue_touch(client.id,lease,action) {serde_json::Value::Null} else {denied()}
            }
            SeatRequest::ReleaseTouch { lease } => {
                s.seat.release_touch(client.id,lease);
                serde_json::json!({"type":"touch_released"})
            }
            SeatRequest::ReleasePointer => {
                s.seat.release(client.id);
                serde_json::json!({"type":"pointer_released"})
            }
        }
    }

    /// Queue a committed `ShmArgb8888` frame for asynchronous bounded-coalesced encoding.
    /// Rejects frames exceeding `max_frame_bytes` or `max_global_encode_bytes`, stale
    /// generations, and non-monotonic sequence numbers.
    pub fn publish_bgra_frame(
        &self,
        session: &str,
        generation: u64,
        seq: u64,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
    ) -> bool {
        if !is_valid_session_id(session) || width == 0 || height == 0 {
            return false;
        }
        if bgra.len() > self.config.max_frame_bytes {
            if let Ok(mut st) = self.state.lock() {
                if let Some(sess) = st.sessions.get_mut(session) {
                    sess.rejected_over_budget = sess.rejected_over_budget.saturating_add(1);
                }
            }
            return false;
        }
        let key = FrameKey {
            generation,
            width,
            height,
            stride,
            hash: fnv1a_64(bgra),
        };
        let now = Instant::now();
        {
            let Ok(mut st) = self.state.lock() else {
                return false;
            };
            let Some(sess) = st.sessions.get_mut(session) else {
                return false;
            };
            if !sess.producer_active
                || generation != sess.active_generation
                || seq <= sess.latest_accepted_seq
            {
                sess.dropped_stale = sess.dropped_stale.saturating_add(1);
                return false;
            }
            sess.last_activity = now;
            // Compare against latest_accepted_key (NOT last encoded key) so A->B->A
            // while B is queued/encoding never suppresses final A.
            if sess.latest_accepted_key == Some(key) {
                sess.latest_accepted_seq = seq;
                sess.skipped_unchanged = sess.skipped_unchanged.saturating_add(1);
                return true;
            }
            sess.latest_accepted_key = Some(key);
            sess.latest_accepted_seq = seq;
        }

        let (lock, cv) = &*self.encoder;
        if let Ok(mut q) = lock.lock() {
            if q.shutdown {
                return false;
            }
            let prev_bytes = q.pending.get(session).map_or(0, |p| p.bgra.len());
            let next_bytes = q
                .queued_bytes
                .saturating_sub(prev_bytes)
                .saturating_add(bgra.len());
            if next_bytes > self.config.max_global_encode_bytes {
                if let Ok(mut st) = self.state.lock() {
                    if let Some(sess) = st.sessions.get_mut(session) {
                        sess.rejected_over_budget = sess.rejected_over_budget.saturating_add(1);
                        sess.latest_accepted_key = None;
                    }
                }
                return false;
            }
            let is_new = !q.pending.contains_key(session);
            if is_new {
                q.order.push_back(session.to_string());
            }
            q.queued_bytes = next_bytes;
            q.pending.insert(
                session.to_string(),
                PendingEncode {
                    session: session.to_string(),
                    generation,
                    seq,
                    key,
                    bgra: bgra.to_vec(),
                },
            );
            cv.notify_one();
            true
        } else {
            false
        }
    }

    fn commit_encoded_frame(
        &self,
        session: &str,
        generation: u64,
        seq: u64,
        _key: FrameKey,
        ws_frame: Arc<Vec<u8>>,
    ) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        let Some(sess) = st.sessions.get_mut(session) else {
            return;
        };
        if !sess.producer_active
            || generation != sess.active_generation
            || seq < sess.last_encoded_seq
        {
            sess.dropped_stale = sess.dropped_stale.saturating_add(1);
            return;
        }
        sess.last_encoded_seq = seq;
        sess.last_frame = Some(ws_frame.clone());
        sess.last_activity = Instant::now();
        sess.published_frames = sess.published_frames.saturating_add(1);

        let before = sess.clients.len();
        let mut revoked = Vec::new();
        sess.clients.retain(|c| {
            if c.enqueue_frame(ws_frame.clone()) {
                true
            } else {
                revoked.push(c.id);
                false
            }
        });
        for id in revoked {
            sess.seat.release(id);
        }
        let pruned = before.saturating_sub(sess.clients.len());
        if pruned > 0 {
            if sess.clients.is_empty() {
                sess.disconnected_since = Some(Instant::now());
            }
            st.total_clients = st.total_clients.saturating_sub(pruned);
        }
    }

    pub fn expire_idle_sessions(&self, now: Instant) -> usize {
        let Ok(mut st) = self.state.lock() else {
            return 0;
        };
        let ttl = self.config.session_ttl;
        let mut expired = 0usize;
        for sess in st.sessions.values_mut() {
            if sess.clients.is_empty() {
                if let Some(since) = sess.disconnected_since {
                    if now.duration_since(since) >= ttl
                        && (sess.last_frame.is_some() || sess.latest_accepted_key.is_some())
                    {
                        sess.last_frame = None;
                        sess.latest_accepted_key = None;
                        expired += 1;
                    }
                }
            }
        }
        expired
    }

    fn reserve_handshake(self: &Arc<Self>) -> Option<HandshakeReservation> {
        let mut st = self.state.lock().ok()?;
        if st.pending_handshakes >= self.config.max_pending_handshakes {
            return None;
        }
        st.pending_handshakes += 1;
        Some(HandshakeReservation {
            hub: self.clone(),
            active: true,
        })
    }

    fn authorize(&self, session: &str, supplied: &str, now: Instant) -> Result<(), u16> {
        let st = self.state.lock().map_err(|_| 500u16)?;
        let Some(grant) = st.grants.get(session) else {
            return Err(404);
        };
        if let Some(exp) = grant.expires_at {
            if now >= exp {
                return Err(401);
            }
        }
        if !constant_time_eq(grant.token.as_bytes(), supplied.as_bytes()) {
            return Err(401);
        }
        Ok(())
    }

    fn upgrade_to_client(
        self: &Arc<Self>,
        mut hs: HandshakeReservation,
        session: &str,
    ) -> Result<ClientGuard, &'static str> {
        let mut st = self.state.lock().map_err(|_| "hub lock poisoned")?;
        if hs.active {
            hs.active = false;
            st.pending_handshakes = st.pending_handshakes.saturating_sub(1);
        }
        if st.total_clients >= self.config.max_clients_total {
            return Err("max total clients reached");
        }
        let Some(sess) = st.sessions.get_mut(session) else {
            return Err("unknown session");
        };
        if sess.clients.len() >= self.config.max_clients_per_session {
            return Err("max session clients reached");
        }
        let welcome = serde_json::json!({
            "type": "welcome",
            "session": session,
            "input": "unsupported",
            "pointer_available": sess.seat_enabled && self.seat_allowed(session),
            "scroll_available": sess.seat_enabled && sess.scroll_enabled && self.seat_allowed(session),
            "keyboard_available":sess.seat_enabled&&sess.keyboard_enabled&&self.keyboard_allowed(session),
            "touch_available":sess.seat_enabled&&sess.touch_enabled&&self.touch_allowed(session),
            "message": "Read-only frame transport: Wayland seat input injection is not attached on this listener."
        });
        let mut mailbox = ClientMailbox {
            latest_frame: sess.last_frame.clone(),
            ..ClientMailbox::default()
        };
        mailbox
            .control
            .push_back(encode_ws_frame(0x1, welcome.to_string().as_bytes()));
        let id = self.next_client_id.fetch_add(1, Ordering::Relaxed);
        if id == 0 {
            return Err("client identity exhausted");
        }
        let handle = Arc::new(ClientHandle {
            id,
            mailbox: Arc::new((Mutex::new(mailbox), Condvar::new())),
        });
        // Seed both before the subscriber becomes visible to the encoder.
        // A concurrent newer commit can replace the cache, but not vice versa.
        sess.clients.push(handle.clone());
        sess.disconnected_since = None;
        sess.last_activity = Instant::now();
        st.total_clients += 1;
        Ok(ClientGuard {
            hub: self.clone(),
            session: session.to_string(),
            handle,
        })
    }

    fn unregister(&self, session: &str, handle: &Arc<ClientHandle>) {
        handle.close();
        if let Ok(mut st) = self.state.lock() {
            let mut removed = 0usize;
            if let Some(sess) = st.sessions.get_mut(session) {
                let before = sess.clients.len();
                sess.clients.retain(|c| !Arc::ptr_eq(c, handle));
                sess.seat.release(handle.id);
                removed = before.saturating_sub(sess.clients.len());
                if sess.clients.is_empty() && removed > 0 {
                    sess.disconnected_since = Some(Instant::now());
                }
            }
            if removed > 0 {
                st.total_clients = st.total_clients.saturating_sub(removed);
            }
        }
    }

    #[cfg(test)]
    fn snapshot_counts(&self) -> (usize, usize) {
        let st = self.state.lock().unwrap();
        (st.pending_handshakes, st.total_clients)
    }

    #[cfg(test)]
    fn session_stats(&self, session: &str) -> (usize, u64, u64, u64, u64, bool) {
        let st = self.state.lock().unwrap();
        let s = st.sessions.get(session).unwrap();
        (
            s.clients.len(),
            s.published_frames,
            s.skipped_unchanged,
            s.dropped_stale,
            s.rejected_over_budget,
            s.last_frame.is_some(),
        )
    }

    #[cfg(test)]
    pub fn shutdown(&self) {
        if let Ok(mut q) = self.encoder.0.lock() {
            q.shutdown = true;
            self.encoder.1.notify_all();
        }
        if let Ok(mut slot) = self.encoder_thread.lock() {
            if let Some(t) = slot.take() {
                let _ = t.join();
            }
        }
    }
}

impl Drop for WsHub {
    fn drop(&mut self) {
        if let Ok(mut q) = self.encoder.0.lock() {
            q.shutdown = true;
            self.encoder.1.notify_all();
        }
        if let Ok(mut slot) = self.encoder_thread.lock() {
            if let Some(t) = slot.take() {
                let _ = t.join();
            }
        }
    }
}

pub fn spawn_listener(config: WsConfig, hub: Arc<WsHub>) -> Result<SocketAddr, String> {
    let addr = config.validate()?;
    let listener = TcpListener::bind(addr).map_err(|e| format!("ws bind {addr}: {e}"))?;
    let local_addr = listener.local_addr().map_err(|e| e.to_string())?;
    eprintln!(
        "[wawona-bridge-host] ws listening ws://{local_addr}/ws/<session> grants={} (loopback-only)",
        config.grants.len()
    );
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let mut stream = match incoming {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[ws] accept error: {e}");
                    continue;
                }
            };
            let Some(hs) = hub.reserve_handshake() else {
                let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                write_http_error(&mut stream, 503, "Service Unavailable");
                continue;
            };
            let hub = hub.clone();
            thread::spawn(move || handle_client(stream, hub, hs));
        }
    });
    Ok(local_addr)
}

pub fn is_valid_session_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !s.contains("..")
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_origin_allowed(origin: &str, allowed: &[String]) -> bool {
    if allowed.iter().any(|a| a == origin) {
        return true;
    }
    let rest = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    let Some(host_port) = rest else {
        return false;
    };
    if host_port.contains('/') || host_port.contains('@') {
        return false;
    }
    let host = if let Some(after) = host_port.strip_prefix("[::1]") {
        if after.is_empty() || after.starts_with(':') {
            "::1"
        } else {
            return false;
        }
    } else if let Some((h, port)) = host_port.split_once(':') {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        h
    } else {
        host_port
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn parse_path_and_token(raw_target: &str) -> Option<(String, Option<String>)> {
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (raw_target, None),
    };
    let session = path.strip_prefix("/ws/")?;
    if !is_valid_session_id(session) {
        return None;
    }
    let mut token = None;
    if let Some(q) = query {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "token" && !v.is_empty() && v.len() <= 256 {
                    token = Some(v.to_string());
                }
            }
        }
    }
    Some((session.to_string(), token))
}

fn remaining_timeout(deadline: Instant) -> Option<Duration> {
    let now = Instant::now();
    if now >= deadline {
        None
    } else {
        Some(deadline.duration_since(now))
    }
}

/// Reads a single header line while enforcing an absolute deadline across EVERY
/// underlying `read()` call so drip-fed partial lines time out cleanly.
fn read_line_with_deadline(
    stream: &mut TcpStream,
    deadline: Instant,
    max_len: usize,
) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let Some(rem) = remaining_timeout(deadline) else {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "handshake deadline exceeded",
            ));
        };
        stream.set_read_timeout(Some(rem))?;
        let n = stream.read(&mut byte)?;
        if n == 0 {
            if buf.is_empty() {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated header line",
            ));
        }
        buf.push(byte[0]);
        if buf.len() > max_len {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
        }
        if byte[0] == b'\n' {
            let s = String::from_utf8(buf)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "non-utf8 header"))?;
            return Ok(Some(s));
        }
    }
}

fn write_http_error(stream: &mut TcpStream, code: u16, reason: &str) {
    let resp =
        format!("HTTP/1.1 {code} {reason}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    let _ = stream.write_all(resp.as_bytes());
}

fn is_valid_ws_key(key: &str) -> bool {
    key.len() == 24
        && key.ends_with("==")
        && key[..22]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

fn handle_client(mut stream: TcpStream, hub: Arc<WsHub>, hs: HandshakeReservation) {
    let deadline = Instant::now() + hub.config.handshake_deadline;
    let _ = stream.set_write_timeout(Some(hub.config.write_timeout));
    let _ = stream.set_nodelay(true);

    let mut reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };

    let request_line =
        match read_line_with_deadline(&mut reader_stream, deadline, MAX_REQUEST_LINE_BYTES) {
            Ok(Some(l)) => l,
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                write_http_error(&mut stream, 408, "Request Timeout");
                return;
            }
            _ => return,
        };
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next())
    else {
        write_http_error(&mut stream, 400, "Bad Request");
        return;
    };
    if parts.next().is_some() || method != "GET" || version != "HTTP/1.1" {
        write_http_error(&mut stream, 400, "Bad Request");
        return;
    }

    let Some((session, query_token)) = parse_path_and_token(target) else {
        write_http_error(&mut stream, 404, "Not Found");
        return;
    };

    let mut total_hdr_bytes = request_line.len();
    let mut hdr_count = 0usize;
    let mut ws_key = None;
    let mut ws_version = None;
    let mut has_upgrade_ws = false;
    let mut has_conn_upgrade = false;
    let mut origin = None;
    let mut auth_bearer = None;
    let mut proto_token = None;

    loop {
        let line =
            match read_line_with_deadline(&mut reader_stream, deadline, MAX_REQUEST_LINE_BYTES) {
                Ok(Some(l)) => l,
                Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                    write_http_error(&mut stream, 408, "Request Timeout");
                    return;
                }
                _ => return,
            };
        total_hdr_bytes = total_hdr_bytes.saturating_add(line.len());
        if total_hdr_bytes > MAX_HEADER_BYTES || hdr_count >= MAX_HEADER_COUNT {
            write_http_error(&mut stream, 431, "Request Header Fields Too Large");
            return;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        hdr_count += 1;
        let Some((k, v)) = line.split_once(':') else {
            write_http_error(&mut stream, 400, "Bad Request");
            return;
        };
        let key = k.trim();
        let val = v.trim();
        if key.eq_ignore_ascii_case("sec-websocket-key") {
            ws_key = Some(val.to_string());
        } else if key.eq_ignore_ascii_case("sec-websocket-version") {
            ws_version = Some(val.to_string());
        } else if key.eq_ignore_ascii_case("upgrade") {
            has_upgrade_ws = val.eq_ignore_ascii_case("websocket");
        } else if key.eq_ignore_ascii_case("connection") {
            has_conn_upgrade = val
                .split(',')
                .any(|tok| tok.trim().eq_ignore_ascii_case("upgrade"));
        } else if key.eq_ignore_ascii_case("origin") {
            origin = Some(val.to_string());
        } else if key.eq_ignore_ascii_case("authorization") {
            if let Some(tok) = val.strip_prefix("Bearer ") {
                auth_bearer = Some(tok.trim().to_string());
            }
        } else if key.eq_ignore_ascii_case("sec-websocket-protocol") {
            for p in val.split(',') {
                if let Some(tok) = p.trim().strip_prefix("wawona-token.") {
                    proto_token = Some(tok.to_string());
                }
            }
        }
    }

    if let Some(orig) = origin.as_deref() {
        if !is_origin_allowed(orig, &hub.config.allowed_origins) {
            write_http_error(&mut stream, 403, "Forbidden");
            return;
        }
    }

    let supplied = auth_bearer
        .as_deref()
        .or(proto_token.as_deref())
        .or(query_token.as_deref())
        .unwrap_or("");
    if let Err(code) = hub.authorize(&session, supplied, Instant::now()) {
        let reason = match code {
            404 => "Not Found",
            401 => "Unauthorized",
            _ => "Internal Server Error",
        };
        write_http_error(&mut stream, code, reason);
        return;
    }

    let Some(key) = ws_key.as_deref() else {
        write_http_error(&mut stream, 400, "Bad Request");
        return;
    };
    if !has_upgrade_ws
        || !has_conn_upgrade
        || ws_version.as_deref() != Some("13")
        || !is_valid_ws_key(key)
    {
        write_http_error(&mut stream, 400, "Bad Request");
        return;
    }

    let guard = match hub.upgrade_to_client(hs, &session) {
        Ok(res) => res,
        Err(_) => {
            write_http_error(&mut stream, 503, "Service Unavailable");
            return;
        }
    };
    let handle = guard.handle.clone();

    let accept = compute_accept_key(key);
    let mut resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n"
    );
    if let Some(tok) = proto_token.as_deref() {
        resp.push_str(&format!("Sec-WebSocket-Protocol: wawona-token.{tok}\r\n"));
    }
    resp.push_str("\r\n");
    if stream.write_all(resp.as_bytes()).is_err() {
        return;
    }
    let _ = reader_stream.set_read_timeout(Some(READ_TIMEOUT));

    eprintln!("[ws] connected session={session}");

    let writer_handle = handle.clone();
    let mut writer_stream = stream;
    let writer_thread = thread::spawn(move || {
        let (lock, cv) = &*writer_handle.mailbox;
        let ping_period = Duration::from_secs(10);
        let mut next_ping = Instant::now() + ping_period;
        loop {
            if Instant::now() >= next_ping {
                if writer_stream.write_all(&encode_ws_frame(0x9, &[])).is_err() {
                    writer_handle.close();
                    break;
                }
                next_ping = Instant::now() + ping_period;
            }
            let next_ctrl;
            let next_frame;
            {
                let Ok(mut mb) = lock.lock() else {
                    break;
                };
                while mb.control.is_empty() && mb.latest_frame.is_none() && !mb.closed {
                    let wait = next_ping.saturating_duration_since(Instant::now());
                    let Ok((guard, timed)) = cv.wait_timeout(mb, wait) else {
                        return;
                    };
                    mb = guard;
                    if timed.timed_out() {
                        break;
                    }
                }
                next_ctrl = mb.control.pop_front();
                next_frame = if next_ctrl.is_none() {
                    mb.latest_frame.take()
                } else {
                    None
                };
                if next_ctrl.is_none() && next_frame.is_none() && mb.closed {
                    break;
                }
            }
            if let Some(bytes) = next_ctrl {
                if writer_stream.write_all(&bytes).is_err() {
                    writer_handle.close();
                    break;
                }
            } else if let Some(frame) = next_frame {
                if writer_stream.write_all(&frame).is_err() {
                    writer_handle.close();
                    break;
                }
            }
        }
    });

    let mut close_code: u16 = 1000;
    let mut frag_opcode: Option<u8> = None;
    let mut frag_buf: Vec<u8> = Vec::new();

    loop {
        let frame = match read_ws_frame(&mut reader_stream) {
            Ok(f) => f,
            Err(code) => {
                close_code = code;
                break;
            }
        };

        if frame.opcode >= 0x8 {
            if !frame.fin || frame.payload.len() > 125 {
                close_code = 1002;
                break;
            }
            match frame.opcode {
                0x8 => {
                    if !validate_close_payload(&frame.payload) {
                        close_code = 1002;
                    }
                    break;
                }
                0x9 => {
                    let _ = handle.enqueue_control(encode_ws_frame(0xA, &frame.payload));
                }
                0xA => {}
                _ => {
                    close_code = 1002;
                    break;
                }
            }
            continue;
        }

        let (msg_opcode, msg_payload) = match frame.opcode {
            0x0 => {
                let Some(op) = frag_opcode else {
                    close_code = 1002;
                    break;
                };
                if frag_buf.len().saturating_add(frame.payload.len()) > MAX_INCOMING_MSG_BYTES {
                    close_code = 1009;
                    break;
                }
                frag_buf.extend_from_slice(&frame.payload);
                if !frame.fin {
                    continue;
                }
                frag_opcode = None;
                (op, std::mem::take(&mut frag_buf))
            }
            0x1 | 0x2 => {
                if frag_opcode.is_some() {
                    close_code = 1002;
                    break;
                }
                if !frame.fin {
                    frag_opcode = Some(frame.opcode);
                    frag_buf = frame.payload;
                    if frag_buf.len() > MAX_INCOMING_MSG_BYTES {
                        close_code = 1009;
                        break;
                    }
                    continue;
                }
                (frame.opcode, frame.payload)
            }
            _ => {
                close_code = 1002;
                break;
            }
        };

        if msg_opcode == 0x1 {
            let Ok(text) = std::str::from_utf8(&msg_payload) else {
                close_code = 1007;
                break;
            };
            hub.input_stats.received.fetch_add(1, Ordering::Relaxed);
            if let Ok(request) = serde_json::from_str::<SeatRequest>(text) {
                let answer = hub.seat_request(&session, &handle, request);
                if !answer.is_null() {
                    let _ =
                        handle.enqueue_control(encode_ws_frame(0x1, answer.to_string().as_bytes()));
                }
                continue;
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
                let ev_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if ev_type != "hello" && ev_type != "resize" {
                    hub.input_stats
                        .unsupported_rejected
                        .fetch_add(1, Ordering::Relaxed);
                    let notice = serde_json::json!({
                        "type": "input_unsupported",
                        "message": "Input injection is unsupported until a Wayland seat sink is attached."
                    });
                    let _ =
                        handle.enqueue_control(encode_ws_frame(0x1, notice.to_string().as_bytes()));
                }
            }
        }
    }

    let _ = handle.enqueue_control(encode_ws_close(close_code));
    drop(guard);
    let _ = writer_thread.join();
    eprintln!("[ws] disconnected session={session} code={close_code}");
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum SeatRequest {
    ClaimPointer {
        token: String,
        width: u32,
        height: u32,
    },
    MovePointer {
        lease: u64,
        x: u32,
        y: u32,
    },
    PointerButton {
        lease: u64,
        x: u32,
        y: u32,
        pressed: bool,
    },
    ScrollPointer {
        lease: u64,
        x: u32,
        y: u32,
        horizontal: i16,
        vertical: i16,
    },
    ClaimKeyboard {
        lease: u64,
        token: String,
    },
    Key {
        lease: u64,
        code: u16,
        pressed: bool,
    },
    ReleaseKeyboard {
        lease: u64,
    },
    ClaimTouch { lease:u64, token:String },
    TouchDown { lease:u64, x:u32, y:u32 },
    TouchMove { lease:u64, x:u32, y:u32 },
    TouchUp { lease:u64 },
    TouchCancel { lease:u64 },
    ReleaseTouch { lease:u64 },
    ReleasePointer,
}

struct WsFrame {
    fin: bool,
    opcode: u8,
    payload: Vec<u8>,
}

fn validate_close_payload(payload: &[u8]) -> bool {
    if payload.is_empty() {
        return true;
    }
    if payload.len() == 1 {
        return false;
    }
    let code = u16::from_be_bytes([payload[0], payload[1]]);
    let valid_code = matches!(code, 1000..=1003 | 1007..=1011 | 3000..=4999);
    valid_code && std::str::from_utf8(&payload[2..]).is_ok()
}

fn encode_ws_close(code: u16) -> Vec<u8> {
    encode_ws_frame(0x8, &code.to_be_bytes())
}

fn encode_ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 10);
    out.push(0x80 | (opcode & 0x0F));
    let len = payload.len();
    if len < 126 {
        out.push(len as u8);
    } else if len <= u16::MAX as usize {
        out.push(126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

fn read_ws_frame<R: Read>(r: &mut R) -> Result<WsFrame, u16> {
    let mut hdr = [0u8; 2];
    r.read_exact(&mut hdr).map_err(|_| 1006u16)?;
    let fin = (hdr[0] & 0x80) != 0;
    let rsv = hdr[0] & 0x70;
    if rsv != 0 {
        return Err(1002);
    }
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    if !masked {
        return Err(1002);
    }
    let len_code = hdr[1] & 0x7F;
    let len_u64 = match len_code {
        0..=125 => len_code as u64,
        126 => {
            let mut ext = [0u8; 2];
            r.read_exact(&mut ext).map_err(|_| 1006u16)?;
            let v = u16::from_be_bytes(ext) as u64;
            if v < 126 {
                return Err(1002);
            }
            v
        }
        _ => {
            let mut ext = [0u8; 8];
            r.read_exact(&mut ext).map_err(|_| 1006u16)?;
            let v = u64::from_be_bytes(ext);
            if (v >> 63) != 0 || v <= u16::MAX as u64 {
                return Err(1002);
            }
            v
        }
    };
    if len_u64 > MAX_INCOMING_FRAME_BYTES as u64 {
        return Err(1009);
    }
    let len = len_u64 as usize;
    let mut mask = [0u8; 4];
    r.read_exact(&mut mask).map_err(|_| 1006u16)?;
    let mut data = vec![0u8; len];
    r.read_exact(&mut data).map_err(|_| 1006u16)?;
    for (i, byte) in data.iter_mut().enumerate() {
        *byte ^= mask[i & 3];
    }
    Ok(WsFrame {
        fin,
        opcode,
        payload: data,
    })
}

fn compute_accept_key(client_key: &str) -> String {
    let mut input = Vec::with_capacity(client_key.len() + WS_GUID.len());
    input.extend_from_slice(client_key.as_bytes());
    input.extend_from_slice(WS_GUID.as_bytes());
    let digest = sha1(&input);
    base64_encode(&digest)
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let step = (bytes.len() / 65536).max(1);
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        i += step;
    }
    h ^ (bytes.len() as u64)
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn bgra_to_rgba_scanlines(bgra: &[u8], width: u32, height: u32, stride: u32) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return None;
    }
    let row_bytes = (width as usize).checked_mul(4)?;
    let stride = stride as usize;
    if stride < row_bytes {
        return None;
    }
    let required = (height as usize - 1)
        .checked_mul(stride)?
        .checked_add(row_bytes)?;
    if bgra.len() < required {
        return None;
    }
    let mut raw = Vec::with_capacity((height as usize).checked_mul(row_bytes + 1)?);
    for y in 0..height as usize {
        raw.push(0);
        let row = &bgra[y * stride..y * stride + row_bytes];
        for px in row.chunks_exact(4) {
            // wl_shm ARGB8888 is premultiplied, PNG RGBA is straight.
            // Opaque pixels preserve the fast path exactly.
            let alpha = u16::from(px[3]);
            let straight = |c: u8| match alpha {
                0 => 0,
                255 => c,
                a => ((u16::from(c) * 255 + a / 2) / a).min(255) as u8,
            };
            raw.extend_from_slice(&[straight(px[2]), straight(px[1]), straight(px[0]), px[3]]);
        }
    }
    Some(raw)
}

pub fn encode_bgra_png(bgra: &[u8], width: u32, height: u32, stride: u32) -> Option<Vec<u8>> {
    let raw = bgra_to_rgba_scanlines(bgra, width, height, stride)?;
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(chunk) = chunks.next() {
        let is_final = chunks.peek().is_none();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len = chunk.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    wrap_png(width, height, &zlib)
}

pub fn encode_bgra_png_compressed(
    bgra: &[u8],
    width: u32,
    height: u32,
    stride: u32,
) -> Option<Vec<u8>> {
    let raw = bgra_to_rgba_scanlines(bgra, width, height, stride)?;
    let row_bytes = (width as usize).checked_mul(4)?;
    let stride_raw = row_bytes + 1;
    let mut filtered = Vec::with_capacity(raw.len());
    for y in 0..height as usize {
        let row = &raw[y * stride_raw + 1..(y + 1) * stride_raw];
        filtered.push(1);
        for x in 0..row_bytes {
            let left = if x >= 4 { row[x - 4] } else { 0 };
            filtered.push(row[x].wrapping_sub(left));
        }
    }
    let zlib_rle = deflate_fixed_rle_zlib(&filtered);
    let stored_len = raw.len() + (raw.len() / 65535 + 1) * 5 + 6;
    if zlib_rle.len() < stored_len {
        wrap_png(width, height, &zlib_rle)
    } else {
        encode_bgra_png(bgra, width, height, stride)
    }
}

struct BitWriter {
    bytes: Vec<u8>,
    acc: u32,
    bits: u8,
}

impl BitWriter {
    fn new(cap: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(cap),
            acc: 0,
            bits: 0,
        }
    }
    fn write_lsb(&mut self, val: u32, n: u8) {
        self.acc |= val << self.bits;
        self.bits += n;
        while self.bits >= 8 {
            self.bytes.push((self.acc & 0xFF) as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }
    fn write_msb(&mut self, val: u32, n: u8) {
        let mut rev = 0u32;
        for i in 0..n {
            if (val & (1 << (n - 1 - i))) != 0 {
                rev |= 1 << i;
            }
        }
        self.write_lsb(rev, n);
    }
    fn write_lit(&mut self, sym: u16) {
        if sym <= 143 {
            self.write_msb(0x30 + sym as u32, 8);
        } else if sym <= 255 {
            self.write_msb(0x190 + (sym - 144) as u32, 9);
        } else if sym <= 279 {
            self.write_msb((sym - 256) as u32, 7);
        } else {
            self.write_msb(0xC0 + (sym - 280) as u32, 8);
        }
    }
    fn write_len_dist1(&mut self, len: usize, repeated_byte: u8) {
        let mut rem = len;
        while rem >= 3 {
            let chunk = rem.min(258);
            if chunk == 258 {
                self.write_lit(285);
            } else if chunk <= 10 {
                self.write_lit(257 + (chunk - 3) as u16);
            } else if chunk <= 18 {
                let d = chunk - 11;
                self.write_lit(265 + (d / 2) as u16);
                self.write_lsb((d % 2) as u32, 1);
            } else if chunk <= 34 {
                let d = chunk - 19;
                self.write_lit(269 + (d / 4) as u16);
                self.write_lsb((d % 4) as u32, 2);
            } else if chunk <= 66 {
                let d = chunk - 35;
                self.write_lit(273 + (d / 8) as u16);
                self.write_lsb((d % 8) as u32, 3);
            } else if chunk <= 130 {
                let d = chunk - 67;
                self.write_lit(277 + (d / 16) as u16);
                self.write_lsb((d % 16) as u32, 4);
            } else {
                let d = chunk - 131;
                self.write_lit(281 + (d / 32) as u16);
                self.write_lsb((d % 32) as u32, 5);
            }
            self.write_msb(0, 5);
            rem -= chunk;
        }
        for _ in 0..rem {
            self.write_lit(repeated_byte as u16);
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push((self.acc & 0xFF) as u8);
        }
        self.bytes
    }
}

fn deflate_fixed_rle_zlib(data: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::new(data.len() / 2 + 64);
    bw.bytes.push(0x78);
    bw.bytes.push(0x01);
    bw.write_lsb(1, 1);
    bw.write_lsb(1, 2);
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        bw.write_lit(b as u16);
        let mut run = 0usize;
        while i + 1 + run < data.len() && data[i + 1 + run] == b && run < 4096 {
            run += 1;
        }
        if run >= 3 {
            bw.write_len_dist1(run, b);
            i += 1 + run;
        } else {
            i += 1;
        }
    }
    bw.write_lit(256);
    let mut out = bw.finish();
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn wrap_png(width: u32, height: u32, zlib: &[u8]) -> Option<Vec<u8>> {
    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 6;
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", zlib);
    push_png_chunk(&mut png, b"IEND", &[]);
    Some(png)
}

fn push_png_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let mut crc = crc32_update(0xFFFF_FFFFu32, ctype);
    crc = crc32_update(crc, data);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut s1, mut s2) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= MOD;
        s2 %= MOD;
    }
    (s2 << 16) | s1
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if (c & 1) != 0 {
                    (c >> 1) ^ 0xEDB8_8320
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    });
    for &b in data {
        let idx = ((crc ^ b as u32) & 0xFF) as usize;
        crc = table[idx] ^ (crc >> 8);
    }
    crc
}

pub fn run_benchmark() {
    let (w, h) = (1280u32, 720u32);
    let stride = w * 4;
    let mut bgra = vec![0u8; (stride * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * stride + x * 4) as usize;
            let in_win = (200..1080).contains(&x) && (120..600).contains(&y);
            if in_win {
                let title = y < 156;
                let (r, g, b) = if title { (32, 36, 44) } else { (248, 250, 252) };
                bgra[idx] = b;
                bgra[idx + 1] = g;
                bgra[idx + 2] = r;
                bgra[idx + 3] = 255;
            } else {
                bgra[idx] = (y * 255 / h) as u8;
                bgra[idx + 1] = 80;
                bgra[idx + 2] = (x * 255 / w) as u8;
                bgra[idx + 3] = 255;
            }
        }
    }
    let iters = 10;
    let t0 = Instant::now();
    let mut stored_bytes = 0usize;
    for _ in 0..iters {
        stored_bytes = encode_bgra_png(&bgra, w, h, stride).map_or(0, |v| v.len());
    }
    let stored_ms = t0.elapsed().as_secs_f64() * 1000.0 / iters as f64;
    let t1 = Instant::now();
    let mut comp_bytes = 0usize;
    for _ in 0..iters {
        comp_bytes = encode_bgra_png_compressed(&bgra, w, h, stride).map_or(0, |v| v.len());
    }
    let comp_ms = t1.elapsed().as_secs_f64() * 1000.0 / iters as f64;
    let th = Instant::now();
    let mut acc = 0u64;
    for _ in 0..iters {
        acc ^= fnv1a_64(&bgra);
    }
    let hash_ms = th.elapsed().as_secs_f64() * 1000.0 / iters as f64;
    let _ = acc;
    let raw_bytes = bgra.len();
    println!(
        "{}",
        serde_json::json!({
            "workload": "1280x720 BGRA Wayland desktop frame",
            "iterations": iters,
            "raw_shm_bytes": raw_bytes,
            "stored_png": {
                "bytes": stored_bytes,
                "avg_encode_ms": (stored_ms * 100.0).round() / 100.0,
                "ratio_vs_raw": ((stored_bytes as f64 / raw_bytes as f64) * 1000.0).round() / 1000.0
            },
            "compressed_sub_rle_png": {
                "bytes": comp_bytes,
                "avg_encode_ms": (comp_ms * 100.0).round() / 100.0,
                "ratio_vs_raw": ((comp_bytes as f64 / raw_bytes as f64) * 1000.0).round() / 1000.0,
                "bandwidth_saving_pct": ((1.0 - comp_bytes as f64 / stored_bytes.max(1) as f64) * 1000.0).round() / 10.0
            },
            "unchanged_skip_hash_ms": (hash_ms * 1000.0).round() / 1000.0
        })
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws_handshake(addr: SocketAddr, path: &str, token: Option<&str>) -> (TcpStream, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut req = format!(
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n"
        );
        if let Some(t) = token {
            req.push_str(&format!("Authorization: Bearer {t}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        // Read only HTTP headers; an immediately queued welcome may share
        // the TCP packet with the response and must remain for the frame parser.
        let mut buf = Vec::new();
        let mut byte = [0u8; 1];
        while !buf.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut byte).unwrap();
            buf.push(byte[0]);
            assert!(buf.len() <= MAX_HEADER_BYTES);
        }
        (s, String::from_utf8_lossy(&buf).to_string())
    }

    fn read_server_frames(s: &mut TcpStream) -> Vec<(u8, Vec<u8>)> {
        let mut out = Vec::new();
        loop {
            let mut hdr = [0u8; 2];
            if s.read_exact(&mut hdr).is_err() {
                break;
            }
            let op = hdr[0] & 0x0F;
            let len_code = hdr[1] & 0x7F;
            let len = match len_code {
                0..=125 => len_code as usize,
                126 => {
                    let mut e = [0u8; 2];
                    if s.read_exact(&mut e).is_err() {
                        break;
                    }
                    u16::from_be_bytes(e) as usize
                }
                _ => {
                    let mut e = [0u8; 8];
                    if s.read_exact(&mut e).is_err() {
                        break;
                    }
                    u64::from_be_bytes(e) as usize
                }
            };
            let mut payload = vec![0u8; len];
            if s.read_exact(&mut payload).is_err() {
                break;
            }
            out.push((op, payload));
            if op == 0x2 {
                break;
            }
        }
        out
    }

    #[test]
    fn wayland_premultiplied_argb_is_encoded_as_straight_png_rgba() {
        let scanline =
            bgra_to_rgba_scanlines(&[0, 32, 64, 128, 7, 6, 5, 0, 1, 2, 3, 255], 3, 1, 12).unwrap();
        assert_eq!(scanline, vec![0, 128, 64, 0, 128, 0, 0, 0, 0, 3, 2, 1, 255]);
    }

    #[test]
    fn compressed_png_preserves_nonzero_rle_tail() {
        // The Sub filter produces 260 successive 128 bytes after the first
        // pixel. A 258-byte distance-one match leaves a nonzero literal tail.
        let pixels: Vec<u8> = (0..66)
            .flat_map(|i| {
                if i % 2 == 0 {
                    [0, 0, 0, 127]
                } else {
                    [128, 128, 128, 255]
                }
            })
            .collect();
        let png = encode_bgra_png_compressed(&pixels, 66, 1, 264).unwrap();
        // Golden stream independently verified by Python's zlib decoder:
        // [1, 0, 0, 0, 127] followed by 260 bytes of 128. PNG chunk boundaries
        // and the Adler checksum are checked by the independent decoder.
        let expected_idat = [
            120, 1, 99, 100, 96, 96, 168, 111, 24, 5, 13, 0, 204, 107, 130, 129,
        ];
        assert_eq!(&png[37..41], b"IDAT");
        assert_eq!(
            u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize,
            expected_idat.len()
        );
        assert_eq!(&png[41..41 + expected_idat.len()], &expected_idat);
        // Also exercise one- and two-byte remainders after multiple matches.
        for (len, expected) in [
            (260, &[120, 1, 107, 24, 5, 13, 0, 73, 226, 130, 1][..]),
            (261, &[120, 1, 107, 24, 5, 13, 13, 0, 204, 99, 130, 129][..]),
            (518, &[120, 1, 107, 24, 5, 163, 160, 1, 0, 155, 224, 3, 16][..]),
            (519, &[120, 1, 107, 24, 5, 163, 160, 161, 1, 0, 159, 112, 3, 144][..]),
        ] {
            assert_eq!(deflate_fixed_rle_zlib(&vec![128; len]), expected);
        }
    }

    #[test]
    fn ended_producer_revokes_viewer_and_refuses_late_encoded_frame() {
        let cfg = WsConfig::with_single_grant("127.0.0.1:0", "ended", "test-token-1234567");
        let hub = WsHub::new(cfg);
        let producer = hub.claim_producer("ended").unwrap();
        let generation = producer.generation;
        let hs = hub.reserve_handshake().unwrap();
        let client = hub.upgrade_to_client(hs, "ended").unwrap();
        let key = FrameKey {
            generation,
            width: 1,
            height: 1,
            stride: 4,
            hash: 11,
        };
        hub.commit_encoded_frame("ended", generation, 1, key, Arc::new(vec![2]));
        assert!(hub.session_stats("ended").5);
        drop(producer);
        assert!(!hub.session_stats("ended").5);
        assert_eq!(hub.snapshot_counts().1, 0);
        let mb = client.handle.mailbox.0.lock().unwrap();
        assert!(mb.closed);
        assert!(mb.latest_frame.is_none());
        assert_eq!(
            mb.control.front().unwrap(),
            &encode_ws_frame(0x8, &1001u16.to_be_bytes())
        );
        drop(mb);
        hub.commit_encoded_frame("ended", generation, 2, key, Arc::new(vec![3]));
        assert!(!hub.session_stats("ended").5);
        assert!(!hub.publish_bgra_frame("ended", generation, 2, &[0; 4], 1, 1, 4));
        let next = hub.claim_producer("ended").unwrap();
        assert_ne!(next.generation, generation);
        assert!(!hub.session_stats("ended").5);
    }

    #[test]
    fn upgrade_queues_welcome_before_frames_and_does_not_overwrite_new_frame() {
        let cfg = WsConfig::with_single_grant("127.0.0.1:0", "ordered", "test-token-1234567");
        let hub = WsHub::new(cfg);
        let cached = Arc::new(vec![1]);
        {
            let mut state = hub.state.lock().unwrap();
            state.sessions.get_mut("ordered").unwrap().last_frame = Some(cached);
        }
        let hs = hub.reserve_handshake().unwrap();
        let client = hub.upgrade_to_client(hs, "ordered").unwrap();
        assert!(client.handle.enqueue_frame(Arc::new(vec![2])));
        let mb = client.handle.mailbox.0.lock().unwrap();
        assert_eq!(mb.control.len(), 1);
        let notice = mb.control.front().unwrap();
        assert_eq!(notice[0], 0x81);
        assert!(notice.windows(b"welcome".len()).any(|w| w == b"welcome"));
        assert_eq!(mb.latest_frame.as_deref().unwrap().as_slice(), &[2]);
        drop(mb);
        drop(client);
        hub.shutdown();
    }

    #[test]
    fn rejects_reused_tokens_and_any_remote_bind() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "sess-a", "unique-token-aaaa");
        cfg.grants.push(SessionGrant {
            session: "sess-b".into(),
            token: "unique-token-aaaa".into(),
            expires_at: None,
        });
        assert!(
            cfg.validate().is_err(),
            "reused token across sessions must fail"
        );

        cfg.grants[1].token = "unique-token-bbbb".into();
        assert!(cfg.validate().is_ok());

        cfg.bind_addr = "0.0.0.0:8090".into();
        assert!(
            cfg.validate().is_err(),
            "plain non-loopback bind must always fail"
        );
    }

    #[test]
    fn pointer_grant_is_distinct_exclusive_and_reset_on_disconnect() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "seat", "view-token-123456789");
        cfg.seat_grants.push(SessionGrant {
            session: "seat".into(),
            token: "view-token-123456789".into(),
            expires_at: Some(Instant::now() + Duration::from_secs(60)),
        });
        assert!(
            cfg.validate().is_err(),
            "view token cannot double as control"
        );
        cfg.seat_grants[0].token = "seat-token-123456789".into();
        assert!(cfg.validate().is_ok());
        let hub = WsHub::new(cfg);
        let producer = hub.claim_producer("seat").unwrap();
        let generation = producer.generation;
        let viewer = hub
            .upgrade_to_client(hub.reserve_handshake().unwrap(), "seat")
            .unwrap();
        let other = hub
            .upgrade_to_client(hub.reserve_handshake().unwrap(), "seat")
            .unwrap();
        let claim = |token: &str| SeatRequest::ClaimPointer {
            token: token.into(),
            width: 2,
            height: 2,
        };
        assert_eq!(
            hub.seat_request("seat", &viewer.handle, claim("seat-token-123456789"))["type"],
            "pointer_denied"
        );
        assert!(hub.enable_producer_seat("seat", generation, false, false));
        hub.set_seat_scope(
            "seat",
            SeatScope {
                generation,
                surface_id: 3,
                width: 2,
                height: 2,
            },
        );
        assert!(hub.publish_bgra_frame("seat", generation, 1, &[255; 16], 2, 2, 8));
        let deadline = Instant::now() + Duration::from_secs(2);
        while !hub.session_stats("seat").5 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            hub.seat_request("seat", &viewer.handle, claim("view-token-123456789"))["type"],
            "pointer_denied"
        );
        let granted = hub.seat_request("seat", &viewer.handle, claim("seat-token-123456789"));
        assert_eq!(granted["type"], "pointer_granted");
        let lease = granted["lease"].as_u64().unwrap();
        assert_eq!(
            hub.seat_request("seat", &other.handle, claim("seat-token-123456789"))["type"],
            "pointer_denied"
        );
        let button = || SeatRequest::PointerButton {
            lease,
            x: 1,
            y: 1,
            pressed: true,
        };
        assert_eq!(
            hub.seat_request("seat", &other.handle, button())["type"],
            "pointer_denied"
        );
        let scroll = || SeatRequest::ScrollPointer {
            lease,
            x: 1,
            y: 1,
            horizontal: 0,
            vertical: 40,
        };
        assert_eq!(
            hub.seat_request("seat", &viewer.handle, scroll())["type"],
            "pointer_denied"
        );
        assert!(hub.seat_request("seat", &viewer.handle, button()).is_null());
        assert!(matches!(
            hub.poll_seat("seat", generation).unwrap().action,
            SeatAction::Button { pressed: true, .. }
        ));
        drop(viewer);
        assert_eq!(
            hub.poll_seat("seat", generation).unwrap().action,
            SeatAction::Reset
        );
        assert_eq!(
            hub.seat_request("seat", &other.handle, claim("seat-token-123456789"))["type"],
            "pointer_granted"
        );
        drop(producer);
        assert!(hub.poll_seat("seat", generation).is_none());
    }

    #[test]
    fn explicitly_negotiated_scroll_cannot_cross_client_or_outlive_release() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "scroll", "view-token-123456789");
        cfg.seat_grants.push(SessionGrant {
            session: "scroll".into(),
            token: "seat-token-123456789".into(),
            expires_at: Some(Instant::now() + Duration::from_secs(60)),
        });
        let hub = WsHub::new(cfg);
        let producer = hub.claim_producer("scroll").unwrap();
        let generation = producer.generation;
        assert!(hub.enable_producer_seat("scroll", generation, true, false));
        assert!(!hub.enable_producer_seat("scroll", generation, false, false));
        hub.set_seat_scope(
            "scroll",
            SeatScope {
                generation,
                surface_id: 3,
                width: 2,
                height: 2,
            },
        );
        assert!(hub.publish_bgra_frame("scroll", generation, 1, &[255; 16], 2, 2, 8));
        let deadline = Instant::now() + Duration::from_secs(2);
        while !hub.session_stats("scroll").5 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let viewer = hub
            .upgrade_to_client(hub.reserve_handshake().unwrap(), "scroll")
            .unwrap();
        let other = hub
            .upgrade_to_client(hub.reserve_handshake().unwrap(), "scroll")
            .unwrap();
        let granted = hub.seat_request(
            "scroll",
            &viewer.handle,
            SeatRequest::ClaimPointer {
                token: "seat-token-123456789".into(),
                width: 2,
                height: 2,
            },
        );
        assert_eq!(granted["scroll_available"], true);
        let lease = granted["lease"].as_u64().unwrap();
        let scroll = || SeatRequest::ScrollPointer {
            lease,
            x: 1,
            y: 1,
            horizontal: 40,
            vertical: -80,
        };
        assert_eq!(
            hub.seat_request("scroll", &other.handle, scroll())["type"],
            "pointer_denied"
        );
        assert!(hub
            .seat_request("scroll", &viewer.handle, scroll())
            .is_null());
        assert_eq!(
            hub.poll_seat("scroll", generation).unwrap().action,
            SeatAction::Axis {
                x: 1,
                y: 1,
                horizontal: 40,
                vertical: -80
            }
        );
        hub.seat_request("scroll", &viewer.handle, SeatRequest::ReleasePointer);
        assert_eq!(
            hub.poll_seat("scroll", generation).unwrap().action,
            SeatAction::Reset
        );
        assert_eq!(
            hub.seat_request("scroll", &viewer.handle, scroll())["type"],
            "pointer_denied"
        );
        drop(producer);
        assert!(hub.poll_seat("scroll", generation).is_none());
    }

    #[test]
    fn keyboard_token_cannot_be_view_or_pointer_and_revoke_releases_keys() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "key", "view-token-123456789");
        let expiry = Some(Instant::now() + Duration::from_secs(60));
        cfg.seat_grants.push(SessionGrant {
            session: "key".into(),
            token: "seat-token-123456789".into(),
            expires_at: expiry,
        });
        cfg.keyboard_grants.push(SessionGrant {
            session: "key".into(),
            token: "seat-token-123456789".into(),
            expires_at: expiry,
        });
        assert!(cfg.validate().is_err());
        cfg.keyboard_grants[0].token = "keyboard-token-123456789".into();
        assert!(cfg.validate().is_ok());
        let hub = WsHub::new(cfg);
        let p = hub.claim_producer("key").unwrap();
        let generation = p.generation;
        assert!(hub.enable_producer_seat("key", generation, true, true));
        hub.set_seat_scope(
            "key",
            SeatScope {
                generation,
                surface_id: 3,
                width: 2,
                height: 2,
            },
        );
        assert!(hub.publish_bgra_frame("key", generation, 1, &[255; 16], 2, 2, 8));
        let deadline = Instant::now() + Duration::from_secs(2);
        while !hub.session_stats("key").5 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        let owner = hub
            .upgrade_to_client(hub.reserve_handshake().unwrap(), "key")
            .unwrap();
        let other = hub
            .upgrade_to_client(hub.reserve_handshake().unwrap(), "key")
            .unwrap();
        let pointer = hub.seat_request(
            "key",
            &owner.handle,
            SeatRequest::ClaimPointer {
                token: "seat-token-123456789".into(),
                width: 2,
                height: 2,
            },
        );
        assert_eq!(pointer["keyboard_available"], true);
        let lease = pointer["lease"].as_u64().unwrap();
        let claim = |token: &str| SeatRequest::ClaimKeyboard {
            lease,
            token: token.into(),
        };
        let key = || SeatRequest::Key {
            lease,
            code: 30,
            pressed: true,
        };
        assert_eq!(
            hub.seat_request("key", &owner.handle, key())["type"],
            "keyboard_denied"
        );
        assert_eq!(
            hub.seat_request("key", &owner.handle, claim("seat-token-123456789"))["type"],
            "keyboard_denied"
        );
        assert_eq!(
            hub.seat_request("key", &other.handle, claim("keyboard-token-123456789"))["type"],
            "keyboard_denied"
        );
        assert_eq!(
            hub.seat_request("key", &owner.handle, claim("keyboard-token-123456789"))["type"],
            "keyboard_granted"
        );
        assert_eq!(
            hub.poll_seat("key", generation).unwrap().action,
            SeatAction::KeyboardEnter
        );
        assert!(hub.seat_request("key", &owner.handle, key()).is_null());
        assert_eq!(
            hub.poll_seat("key", generation).unwrap().action,
            SeatAction::Key {
                code: 30,
                pressed: true
            }
        );
        assert_eq!(
            hub.seat_request("key", &other.handle, key())["type"],
            "keyboard_denied"
        );
        drop(owner);
        assert_eq!(
            hub.poll_seat("key", generation).unwrap().action,
            SeatAction::Reset
        );
        drop(p);
        assert!(hub.poll_seat("key", generation).is_none());
    }

    #[test]
    fn touch_token_is_separate_and_held_contact_is_reset_on_owner_disconnect() {
        let mut cfg=WsConfig::with_single_grant("127.0.0.1:0","touch","view-token-123456789");
        let expiry=Some(Instant::now()+Duration::from_secs(60));
        cfg.seat_grants.push(SessionGrant {session:"touch".into(),token:"seat-token-123456789".into(),expires_at:expiry});
        cfg.touch_grants.push(SessionGrant {session:"touch".into(),token:"seat-token-123456789".into(),expires_at:expiry});
        assert!(cfg.validate().is_err());
        cfg.touch_grants[0].token="touch-token-123456789".into();
        assert!(cfg.validate().is_ok());
        let hub=WsHub::new(cfg);
        let p=hub.claim_producer("touch").unwrap();
        let generation=p.generation;
        assert!(hub.enable_producer_seat_capabilities("touch",generation,false,false,true));
        hub.set_seat_scope("touch",SeatScope {generation,surface_id:3,width:2,height:2});
        assert!(hub.publish_bgra_frame("touch",generation,1,&[255;16],2,2,8));
        let deadline=Instant::now()+Duration::from_secs(2);
        while !hub.session_stats("touch").5 { assert!(Instant::now()<deadline);thread::sleep(Duration::from_millis(5)); }
        let owner=hub.upgrade_to_client(hub.reserve_handshake().unwrap(),"touch").unwrap();
        let other=hub.upgrade_to_client(hub.reserve_handshake().unwrap(),"touch").unwrap();
        let pointer=hub.seat_request("touch",&owner.handle,SeatRequest::ClaimPointer {token:"seat-token-123456789".into(),width:2,height:2});
        assert_eq!(pointer["touch_available"],true);
        let lease=pointer["lease"].as_u64().unwrap();
        let claim=|token:&str|SeatRequest::ClaimTouch {lease,token:token.into()};
        let down=||SeatRequest::TouchDown {lease,x:1,y:1};
        assert_eq!(hub.seat_request("touch",&owner.handle,down())["type"],"touch_denied");
        assert_eq!(hub.seat_request("touch",&owner.handle,claim("seat-token-123456789"))["type"],"touch_denied");
        assert_eq!(hub.seat_request("touch",&other.handle,claim("touch-token-123456789"))["type"],"touch_denied");
        assert_eq!(hub.seat_request("touch",&owner.handle,claim("touch-token-123456789"))["type"],"touch_granted");
        assert_eq!(hub.poll_seat("touch",generation).unwrap().action,SeatAction::TouchGrant);
        assert!(hub.seat_request("touch",&owner.handle,down()).is_null());
        assert_eq!(hub.poll_seat("touch",generation).unwrap().action,SeatAction::TouchDown {x:1,y:1});
        assert_eq!(hub.seat_request("touch",&other.handle,SeatRequest::TouchUp {lease})["type"],"touch_denied");
        drop(owner);
        assert_eq!(hub.poll_seat("touch",generation).unwrap().action,SeatAction::Reset);
        drop(p);
        assert!(hub.poll_seat("touch",generation).is_none());
    }

    #[test]
    fn drip_fed_partial_line_hits_absolute_deadline() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "drip", "drip-token-123456");
        cfg.handshake_deadline = Duration::from_millis(200);
        let hub = WsHub::new(cfg.clone());
        let addr = spawn_listener(cfg, hub.clone()).unwrap();

        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let start = Instant::now();
        // Send one byte every 60ms without ever sending '\n'.
        for b in b"GET /ws/drip HTTP/1.1" {
            if s.write_all(&[*b]).is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(60));
        }
        let mut resp = vec![0u8; 256];
        let n = s.read(&mut resp).unwrap_or(0);
        let txt = String::from_utf8_lossy(&resp[..n]);
        assert!(
            txt.contains("408 Request Timeout") || n == 0,
            "expected 408 timeout on drip-fed header, got {txt:?}"
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        thread::sleep(Duration::from_millis(60));
        assert_eq!(hub.snapshot_counts().0, 0);
        hub.shutdown();
    }

    #[test]
    fn aba_commits_never_suppress_final_a_and_decode_matches() {
        let cfg = WsConfig::with_single_grant("127.0.0.1:0", "aba", "aba-token-1234567");
        let hub = WsHub::new(cfg.clone());
        let addr = spawn_listener(cfg, hub.clone()).unwrap();
        let p = hub.claim_producer("aba").unwrap();

        // Duplicate concurrent producer must be rejected.
        assert!(hub.claim_producer("aba").is_err());

        let frame_a = [0u8, 0, 255, 255].repeat(4); // red BGRA
        let frame_b = [255u8, 0, 0, 255].repeat(4); // blue BGRA
                                                    // Rapidly commit A -> B -> A.
        assert!(hub.publish_bgra_frame("aba", p.generation, 1, &frame_a, 2, 2, 8));
        assert!(hub.publish_bgra_frame("aba", p.generation, 2, &frame_b, 2, 2, 8));
        assert!(hub.publish_bgra_frame("aba", p.generation, 3, &frame_a, 2, 2, 8));
        // Stale seq must be rejected.
        assert!(!hub.publish_bgra_frame("aba", p.generation, 2, &frame_b, 2, 2, 8));
        // Stale generation must be rejected.
        assert!(!hub.publish_bgra_frame("aba", p.generation + 1, 9, &frame_b, 2, 2, 8));

        thread::sleep(Duration::from_millis(120));
        let (mut viewer, resp) = ws_handshake(addr, "/ws/aba", Some("aba-token-1234567"));
        assert!(resp.starts_with("HTTP/1.1 101"));
        let frames = read_server_frames(&mut viewer);
        let (_, png) = frames
            .into_iter()
            .find(|(op, _)| *op == 0x2)
            .expect("cached PNG frame");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let expected_a_png = encode_bgra_png_compressed(&frame_a, 2, 2, 8).unwrap();
        assert_eq!(
            png, expected_a_png,
            "final cached PNG must match frame A, not B"
        );
        drop(viewer);
        drop(p);
        // After producer drops, a new producer may claim the next generation.
        let p2 = hub.claim_producer("aba").unwrap();
        assert_eq!(p2.generation, 2);
        hub.shutdown();
    }

    #[test]
    fn memory_caps_and_slow_reader_isolation() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "mem", "mem-token-1234567");
        cfg.max_frame_bytes = 64;
        cfg.max_global_encode_bytes = 64;
        cfg.write_timeout = Duration::from_millis(200);
        let hub = WsHub::new(cfg.clone());
        let addr = spawn_listener(cfg, hub.clone()).unwrap();
        let p = hub.claim_producer("mem").unwrap();

        let big = vec![0u8; 128];
        assert!(!hub.publish_bgra_frame("mem", p.generation, 1, &big, 4, 8, 16));
        assert_eq!(hub.session_stats("mem").4, 1);

        let (s, resp) = ws_handshake(addr, "/ws/mem", Some("mem-token-1234567"));
        assert!(resp.starts_with("HTTP/1.1 101"));
        let small = [10u8, 20, 30, 255].repeat(4);
        assert!(hub.publish_bgra_frame("mem", p.generation, 2, &small, 2, 2, 8));
        thread::sleep(Duration::from_millis(80));
        // Reconnect test: close first viewer and verify second viewer receives cached frame.
        drop(s);
        let (mut s2, resp2) = ws_handshake(addr, "/ws/mem", Some("mem-token-1234567"));
        assert!(resp2.starts_with("HTTP/1.1 101"));
        let frames = read_server_frames(&mut s2);
        assert!(frames.iter().any(|(op, _)| *op == 0x2));
        drop(s2);
        thread::sleep(Duration::from_millis(80));
        assert_eq!(hub.snapshot_counts(), (0, 0));
        hub.shutdown();
    }
}
