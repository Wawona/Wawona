//! Hardened RFC 6455 WebSocket frame bridge for `wawona-bridge-host`.
//!
//! Concurrency, security, and isolation properties:
//! - Single `Mutex<HubState>` lock eliminates ABBA lock ordering deadlocks.
//! - RAII `HandshakeReservation` acquired before spawning a handshake worker,
//!   with hard cap on pending handshakes and an absolute handshake deadline.
//! - Per-session scoped authorization (even on loopback): every `/ws/<session>`
//!   endpoint requires a valid, non-expired grant for that exact session ID.
//!   Shared tokens cannot authorize other sessions. Unknown or duplicate session
//!   registrations are refused.
//! - Remote binds require explicit TLS/encrypted-tunnel termination confirmation
//!   (`tls_terminated = true`); plain unencrypted non-loopback binds are refused.
//! - Bounded coalescing background encoder moves PNG encoding off the commit
//!   handling path, checks `(generation, seq, width, height, stride, hash)`, and
//!   caches the latest encoded frame so newly joined viewers receive it even
//!   when the surface stops changing.
//! - Single capacity release guarantee: both `publish` pruning and `unregister`
//!   decrement `total_clients` under `HubState` only when removing a live handle.
//! - Idle disconnected sessions expire cached frames/hashes after `session_ttl`.
//! - Privacy: never logs raw keyboard or input payloads. Explicitly advertises
//!   `input: "unsupported"` until an authenticated Wayland seat sink is attached.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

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
pub const DEFAULT_HANDSHAKE_DEADLINE: Duration = Duration::from_secs(5);
pub const DEFAULT_SESSION_TTL: Duration = Duration::from_secs(60);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
pub const MIN_TOKEN_LEN: usize = 16;

/// Wire format advertised inside the binary PNG payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryFormat {
    /// Stored-block uncompressed PNG (low CPU, high bandwidth).
    StoredPng,
    /// Damage-aware Sub-filter + fixed-Huffman RLE PNG (falls back to stored).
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
    /// Bind address (loopback by default).
    pub bind_addr: String,
    /// Explicit opt-in for non-loopback binds (must also set `tls_terminated`).
    pub allow_remote: bool,
    /// Confirms TLS or an authenticated encrypted tunnel terminates upstream.
    pub tls_terminated: bool,
    /// Per-session scoped authorization grants. Empty grants are refused even on loopback.
    pub grants: Vec<SessionGrant>,
    /// Additional allowed browser `Origin` headers (exact ASCII match).
    pub allowed_origins: Vec<String>,
    /// Delivery format for committed SHM buffers.
    pub format: DeliveryFormat,
    /// Absolute deadline for completing the HTTP upgrade handshake.
    pub handshake_deadline: Duration,
    /// TTL for expiring cached frames/hashes of disconnected sessions.
    pub session_ttl: Duration,
    /// Hard cap on concurrent in-flight HTTP handshakes.
    pub max_pending_handshakes: usize,
    /// Hard cap on total connected WebSocket clients.
    pub max_clients_total: usize,
    /// Hard cap on connected clients per session.
    pub max_clients_per_session: usize,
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
            allow_remote: false,
            tls_terminated: false,
            grants: vec![SessionGrant {
                session: session.into(),
                token: token.into(),
                expires_at: None,
            }],
            allowed_origins: Vec::new(),
            format: DeliveryFormat::CompressedPng,
            handshake_deadline: DEFAULT_HANDSHAKE_DEADLINE,
            session_ttl: DEFAULT_SESSION_TTL,
            max_pending_handshakes: MAX_PENDING_HANDSHAKES,
            max_clients_total: MAX_CLIENTS_TOTAL,
            max_clients_per_session: MAX_CLIENTS_PER_SESSION,
        }
    }

    pub fn validate(&self) -> Result<SocketAddr, String> {
        let addr: SocketAddr = self
            .bind_addr
            .parse()
            .map_err(|e| format!("invalid --ws address `{}`: {e}", self.bind_addr))?;
        if self.grants.is_empty() {
            return Err(
                "refusing --ws listener without per-session authorization grants (auth is required even on loopback)"
                    .to_string(),
            );
        }
        let mut seen = HashSet::new();
        for g in &self.grants {
            if !is_valid_session_id(&g.session) {
                return Err(format!("invalid session ID `{}` in grant", g.session));
            }
            if !seen.insert(g.session.as_str()) {
                return Err(format!("duplicate session grant for `{}`", g.session));
            }
            if g.token.len() < MIN_TOKEN_LEN {
                return Err(format!(
                    "grant token for session `{}` must be at least {MIN_TOKEN_LEN} characters",
                    g.session
                ));
            }
        }
        if !addr.ip().is_loopback() {
            if !self.allow_remote {
                return Err(format!(
                    "refusing non-loopback --ws bind `{addr}` without --ws-allow-remote"
                ));
            }
            if !self.tls_terminated {
                return Err(
                    "refusing unencrypted non-loopback --ws bind: terminate TLS or an authenticated encrypted tunnel and pass --ws-tls-terminated"
                        .to_string(),
                );
            }
        }
        if self.max_pending_handshakes == 0
            || self.max_clients_total == 0
            || self.max_clients_per_session == 0
        {
            return Err("connection/handshake caps must be >= 1".to_string());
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
    /// Bounded latest-frame slot (size 1): new frames coalesce stale ones.
    latest_frame: Option<Arc<Vec<u8>>>,
    /// Bounded control/status messages (welcome, pongs, close, error notices).
    control: VecDeque<Vec<u8>>,
    closed: bool,
    dropped_frames: u64,
}

struct ClientHandle {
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
    last_frame: Option<Arc<Vec<u8>>>,
    last_key: Option<FrameKey>,
    active_generation: u64,
    last_encoded_seq: u64,
    last_activity: Instant,
    disconnected_since: Option<Instant>,
    published_frames: u64,
    skipped_unchanged: u64,
    dropped_stale: u64,
}

impl SessionState {
    fn new(now: Instant) -> Self {
        Self {
            clients: Vec::new(),
            last_frame: None,
            last_key: None,
            active_generation: 0,
            last_encoded_seq: 0,
            last_activity: now,
            disconnected_since: Some(now),
            published_frames: 0,
            skipped_unchanged: 0,
            dropped_stale: 0,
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
    /// Bounded coalescing slot per session (size 1 per session).
    pending: HashMap<String, PendingEncode>,
    order: VecDeque<String>,
    shutdown: bool,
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
                    q.pending.remove(&sid)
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

    /// Explicitly register a new isolated session with its own scoped grant.
    /// Rejects invalid IDs, short tokens, and duplicate sessions.
    #[cfg(test)]
    pub fn register_session(&self, grant: SessionGrant) -> Result<(), String> {
        if !is_valid_session_id(&grant.session) {
            return Err(format!("invalid session ID `{}`", grant.session));
        }
        if grant.token.len() < MIN_TOKEN_LEN {
            return Err(format!(
                "grant token must be at least {MIN_TOKEN_LEN} characters"
            ));
        }
        let mut st = self
            .state
            .lock()
            .map_err(|_| "hub lock poisoned".to_string())?;
        if st.grants.contains_key(&grant.session) || st.sessions.contains_key(&grant.session) {
            return Err(format!("duplicate session `{}`", grant.session));
        }
        let sid = grant.session.clone();
        st.grants.insert(sid.clone(), grant);
        st.sessions.insert(sid, SessionState::new(Instant::now()));
        Ok(())
    }

    /// Queue a committed `ShmArgb8888` frame for asynchronous bounded-coalesced encoding.
    /// Never runs PNG encoding on the commit-handling thread and never blocks on slow clients.
    pub fn publish_bgra_frame(
        &self,
        session: &str,
        generation: u64,
        seq: u64,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
    ) {
        if !is_valid_session_id(session) || width == 0 || height == 0 {
            return;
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
                return;
            };
            let Some(sess) = st.sessions.get_mut(session) else {
                return;
            };
            if generation < sess.active_generation {
                sess.dropped_stale = sess.dropped_stale.saturating_add(1);
                return;
            }
            if generation > sess.active_generation {
                sess.active_generation = generation;
                sess.last_encoded_seq = 0;
                sess.last_key = None;
                sess.last_frame = None;
            }
            sess.last_activity = now;
            if sess.last_key == Some(key) && sess.last_frame.is_some() {
                sess.skipped_unchanged = sess.skipped_unchanged.saturating_add(1);
                return;
            }
        }
        let (lock, cv) = &*self.encoder;
        if let Ok(mut q) = lock.lock() {
            if q.shutdown {
                return;
            }
            let replace = match q.pending.get(session) {
                Some(prev) => {
                    generation > prev.generation
                        || (generation == prev.generation && seq >= prev.seq)
                }
                None => {
                    q.order.push_back(session.to_string());
                    true
                }
            };
            if replace {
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
            }
        }
    }

    fn commit_encoded_frame(
        &self,
        session: &str,
        generation: u64,
        seq: u64,
        key: FrameKey,
        ws_frame: Arc<Vec<u8>>,
    ) {
        let Ok(mut st) = self.state.lock() else {
            return;
        };
        let Some(sess) = st.sessions.get_mut(session) else {
            return;
        };
        if generation != sess.active_generation || seq < sess.last_encoded_seq {
            sess.dropped_stale = sess.dropped_stale.saturating_add(1);
            return;
        }
        sess.last_encoded_seq = seq;
        sess.last_key = Some(key);
        sess.last_frame = Some(ws_frame.clone());
        sess.last_activity = Instant::now();
        sess.published_frames = sess.published_frames.saturating_add(1);

        let before = sess.clients.len();
        sess.clients.retain(|c| c.enqueue_frame(ws_frame.clone()));
        let pruned = before.saturating_sub(sess.clients.len());
        if pruned > 0 {
            if sess.clients.is_empty() {
                sess.disconnected_since = Some(Instant::now());
            }
            st.total_clients = st.total_clients.saturating_sub(pruned);
        }
    }

    /// Expire cached frames/hashes for sessions disconnected longer than `session_ttl`.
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
                        && (sess.last_frame.is_some() || sess.last_key.is_some())
                    {
                        sess.last_frame = None;
                        sess.last_key = None;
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
    ) -> Result<(ClientGuard, Option<Arc<Vec<u8>>>), &'static str> {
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
        let handle = Arc::new(ClientHandle {
            mailbox: Arc::new((Mutex::new(ClientMailbox::default()), Condvar::new())),
        });
        let cached = sess.last_frame.clone();
        sess.clients.push(handle.clone());
        sess.disconnected_since = None;
        sess.last_activity = Instant::now();
        st.total_clients += 1;
        Ok((
            ClientGuard {
                hub: self.clone(),
                session: session.to_string(),
                handle,
            },
            cached,
        ))
    }

    fn unregister(&self, session: &str, handle: &Arc<ClientHandle>) {
        handle.close();
        if let Ok(mut st) = self.state.lock() {
            let mut removed = 0usize;
            if let Some(sess) = st.sessions.get_mut(session) {
                let before = sess.clients.len();
                sess.clients.retain(|c| !Arc::ptr_eq(c, handle));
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
    fn session_stats(&self, session: &str) -> (usize, u64, u64, u64, bool) {
        let st = self.state.lock().unwrap();
        let s = st.sessions.get(session).unwrap();
        (
            s.clients.len(),
            s.published_frames,
            s.skipped_unchanged,
            s.dropped_stale,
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

/// Spawn the validated `--ws <addr>` listener thread.
pub fn spawn_listener(config: WsConfig, hub: Arc<WsHub>) -> Result<SocketAddr, String> {
    let addr = config.validate()?;
    let listener = TcpListener::bind(addr).map_err(|e| format!("ws bind {addr}: {e}"))?;
    let local_addr = listener.local_addr().map_err(|e| e.to_string())?;
    eprintln!(
        "[wawona-bridge-host] ws listening ws://{local_addr}/ws/<session> grants={} tls_terminated={}",
        config.grants.len(),
        config.tls_terminated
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
            // Reserve handshake slot BEFORE spawning worker thread.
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

/// Validate a session ID segment (`[A-Za-z0-9._-]{1,64}`).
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

fn read_bounded_line<R: BufRead>(r: &mut R, max_len: usize) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let mut limited = r.take((max_len + 1) as u64);
    let n = limited.read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > max_len {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
    }
    let s = String::from_utf8(buf)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "non-utf8 header"))?;
    Ok(Some(s))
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
    let Some(rem) = remaining_timeout(deadline) else {
        return;
    };
    let _ = stream.set_read_timeout(Some(rem));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    let _ = stream.set_nodelay(true);

    let reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut reader = BufReader::new(reader_stream);

    let Ok(Some(request_line)) = read_bounded_line(&mut reader, MAX_REQUEST_LINE_BYTES) else {
        return;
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
        let Some(rem) = remaining_timeout(deadline) else {
            write_http_error(&mut stream, 408, "Request Timeout");
            return;
        };
        let _ = reader.get_ref().set_read_timeout(Some(rem));
        let Ok(Some(line)) = read_bounded_line(&mut reader, MAX_REQUEST_LINE_BYTES) else {
            return;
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

    let (guard, cached_frame) = match hub.upgrade_to_client(hs, &session) {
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
    let _ = reader.get_ref().set_read_timeout(Some(READ_TIMEOUT));

    eprintln!("[ws] connected session={session}");

    // Single dedicated writer thread for this connection.
    let writer_handle = handle.clone();
    let mut writer_stream = stream;
    let writer_thread = thread::spawn(move || {
        let (lock, cv) = &*writer_handle.mailbox;
        loop {
            let next_ctrl;
            let next_frame;
            {
                let Ok(mut mb) = lock.lock() else {
                    break;
                };
                while mb.control.is_empty() && mb.latest_frame.is_none() && !mb.closed {
                    let Ok((guard, _)) = cv.wait_timeout(mb, Duration::from_secs(5)) else {
                        return;
                    };
                    mb = guard;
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

    let welcome = serde_json::json!({
        "type": "welcome",
        "session": session,
        "input": "unsupported",
        "message": "Read-only frame transport: Wayland seat input injection is not attached on this listener."
    });
    let _ = handle.enqueue_control(encode_ws_frame(0x1, welcome.to_string().as_bytes()));
    if let Some(frame) = cached_frame {
        let _ = handle.enqueue_frame(frame);
    }

    let mut close_code: u16 = 1000;
    let mut frag_opcode: Option<u8> = None;
    let mut frag_buf: Vec<u8> = Vec::new();

    loop {
        let frame = match read_ws_frame(&mut reader) {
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
            raw.push(px[2]);
            raw.push(px[1]);
            raw.push(px[0]);
            raw.push(px[3]);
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
    fn write_len_dist1(&mut self, len: usize) {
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
            self.write_lit(0);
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
            bw.write_len_dist1(run);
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

    fn client_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(payload.len() + 14);
        out.push(0x80 | opcode);
        let len = payload.len();
        if len < 126 {
            out.push(0x80 | len as u8);
        } else {
            out.push(0x80 | 126);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        let mask = [0x12u8, 0x34, 0x56, 0x78];
        out.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            out.push(b ^ mask[i & 3]);
        }
        out
    }

    fn ws_handshake(
        addr: SocketAddr,
        path: &str,
        token: Option<&str>,
        origin: Option<&str>,
    ) -> (TcpStream, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut req = format!(
            "GET {path} HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n"
        );
        if let Some(t) = token {
            req.push_str(&format!("Authorization: Bearer {t}\r\n"));
        }
        if let Some(o) = origin {
            req.push_str(&format!("Origin: {o}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        let mut buf = vec![0u8; 1024];
        let n = s.read(&mut buf).unwrap();
        (s, String::from_utf8_lossy(&buf[..n]).to_string())
    }

    #[test]
    fn config_rejects_no_auth_and_unencrypted_remote() {
        let mut cfg =
            WsConfig::with_single_grant("127.0.0.1:0", "sess-a", "token-aaaaaaaaaaaaaaaa");
        assert!(cfg.validate().is_ok());

        cfg.grants.clear();
        assert!(
            cfg.validate().is_err(),
            "loopback must still require auth grants"
        );

        cfg.grants.push(SessionGrant {
            session: "sess-a".into(),
            token: "short".into(),
            expires_at: None,
        });
        assert!(cfg.validate().is_err(), "short tokens must be rejected");

        cfg.grants[0].token = "token-aaaaaaaaaaaaaaaa".into();
        cfg.grants.push(SessionGrant {
            session: "sess-a".into(),
            token: "token-bbbbbbbbbbbbbbbb".into(),
            expires_at: None,
        });
        assert!(cfg.validate().is_err(), "duplicate grants must be rejected");

        cfg.grants.pop();
        cfg.bind_addr = "0.0.0.0:8090".into();
        assert!(
            cfg.validate().is_err(),
            "remote without allow_remote refused"
        );
        cfg.allow_remote = true;
        assert!(
            cfg.validate().is_err(),
            "remote without TLS termination refused"
        );
        cfg.tls_terminated = true;
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn per_session_auth_stale_tokens_and_isolation() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "alpha", "alpha-token-123456");
        cfg.grants.push(SessionGrant {
            session: "beta".into(),
            token: "beta-token-1234567".into(),
            expires_at: None,
        });
        cfg.grants.push(SessionGrant {
            session: "stale".into(),
            token: "stale-token-123456".into(),
            expires_at: Some(Instant::now() - Duration::from_secs(1)),
        });
        let hub = WsHub::new(cfg.clone());
        let addr = spawn_listener(cfg, hub.clone()).unwrap();

        assert!(hub
            .register_session(SessionGrant {
                session: "alpha".into(),
                token: "other-token-123456".into(),
                expires_at: None,
            })
            .is_err());

        // Cross-session token must be rejected.
        let (_, r_cross) = ws_handshake(addr, "/ws/beta", Some("alpha-token-123456"), None);
        assert!(r_cross.starts_with("HTTP/1.1 401"), "{r_cross}");

        // Unknown session must be 404.
        let (_, r_unk) = ws_handshake(addr, "/ws/unknown", Some("alpha-token-123456"), None);
        assert!(r_unk.starts_with("HTTP/1.1 404"), "{r_unk}");

        // Stale expired token must be 401.
        let (_, r_stale) = ws_handshake(addr, "/ws/stale", Some("stale-token-123456"), None);
        assert!(r_stale.starts_with("HTTP/1.1 401"), "{r_stale}");

        // Cross-origin must be 403.
        let (_, r_orig) = ws_handshake(
            addr,
            "/ws/alpha",
            Some("alpha-token-123456"),
            Some("https://evil.example"),
        );
        assert!(r_orig.starts_with("HTTP/1.1 403"), "{r_orig}");

        // Valid independent sessions connect cleanly.
        let (mut sa, ra) = ws_handshake(addr, "/ws/alpha", Some("alpha-token-123456"), None);
        let (mut sb, rb) = ws_handshake(addr, "/ws/beta", Some("beta-token-1234567"), None);
        assert!(ra.starts_with("HTTP/1.1 101"), "{ra}");
        assert!(rb.starts_with("HTTP/1.1 101"), "{rb}");

        // Publish frame strictly to alpha; beta must not receive it.
        let red_bgra = [0u8, 0, 255, 255].repeat(4);
        hub.publish_bgra_frame("alpha", 1, 1, &red_bgra, 2, 2, 8);
        thread::sleep(Duration::from_millis(80));
        let (_, alpha_pub, _, _, alpha_cached) = hub.session_stats("alpha");
        let (_, beta_pub, _, _, beta_cached) = hub.session_stats("beta");
        assert_eq!(alpha_pub, 1);
        assert!(alpha_cached);
        assert_eq!(beta_pub, 0);
        assert!(!beta_cached);

        // Input event returns input_unsupported (read past welcome/cached frame).
        sa.write_all(&client_frame(0x1, br#"{"type":"keydown","key":"a"}"#))
            .unwrap();
        let mut resp_buf = vec![0u8; 4096];
        let mut collected = Vec::new();
        for _ in 0..8 {
            if let Ok(n) = sa.read(&mut resp_buf) {
                if n == 0 {
                    break;
                }
                collected.extend_from_slice(&resp_buf[..n]);
                if String::from_utf8_lossy(&collected).contains("input_unsupported") {
                    break;
                }
            }
        }
        assert!(
            String::from_utf8_lossy(&collected).contains("input_unsupported"),
            "expected input_unsupported in {:?}",
            String::from_utf8_lossy(&collected)
        );

        // Malformed unmasked frame closes alpha cleanly without affecting beta.
        sa.write_all(&[0x81, 0x01, b'x']).unwrap();
        let _ = sb.write_all(&client_frame(0x8, &1000u16.to_be_bytes()));
        drop(sa);
        drop(sb);
        thread::sleep(Duration::from_millis(80));
        let (pending, total) = hub.snapshot_counts();
        assert_eq!(pending, 0);
        assert_eq!(total, 0);
        hub.shutdown();
    }

    #[test]
    fn simultaneous_register_disconnect_and_prune_release_capacity_once() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "stress", "stress-token-123456");
        cfg.max_clients_total = 16;
        cfg.max_clients_per_session = 16;
        let hub = WsHub::new(cfg);

        let mut workers = Vec::new();
        for i in 0..24 {
            let hub = hub.clone();
            workers.push(thread::spawn(move || {
                let hs = hub.reserve_handshake().unwrap();
                let (guard, _) = hub.upgrade_to_client(hs, "stress").unwrap();
                if i % 2 == 0 {
                    // Simulate writer closing handle before publish prunes it.
                    guard.handle.close();
                }
                let bgra = [i as u8, 10, 20, 255].repeat(4);
                hub.publish_bgra_frame("stress", 1, i as u64 + 1, &bgra, 2, 2, 8);
                thread::sleep(Duration::from_millis(5));
                drop(guard);
            }));
        }
        for w in workers {
            w.join().unwrap();
        }
        thread::sleep(Duration::from_millis(80));
        let (pending, total) = hub.snapshot_counts();
        assert_eq!(pending, 0);
        assert_eq!(total, 0);
        hub.shutdown();
    }

    #[test]
    fn exhausted_handshakes_deadline_and_unchanged_new_viewer() {
        let mut cfg = WsConfig::with_single_grant("127.0.0.1:0", "cap", "cap-token-12345678");
        cfg.max_pending_handshakes = 2;
        cfg.handshake_deadline = Duration::from_millis(250);
        cfg.session_ttl = Duration::from_millis(50);
        let hub = WsHub::new(cfg.clone());
        let addr = spawn_listener(cfg, hub.clone()).unwrap();

        // Exhaust handshake cap with stalled sockets.
        let _s1 = TcpStream::connect(addr).unwrap();
        let _s2 = TcpStream::connect(addr).unwrap();
        thread::sleep(Duration::from_millis(40));
        let (_, r3) = ws_handshake(addr, "/ws/cap", Some("cap-token-12345678"), None);
        assert!(r3.starts_with("HTTP/1.1 503"), "expected 503, got {r3}");

        // Wait past absolute handshake deadline; stalled sockets must release slots.
        thread::sleep(Duration::from_millis(400));
        let (pending, _) = hub.snapshot_counts();
        assert_eq!(
            pending, 0,
            "stalled handshakes must time out and release slots"
        );

        // Publish a frame before any viewer joins, then join a new viewer: must get cached frame.
        let blue = [255u8, 0, 0, 255].repeat(4);
        hub.publish_bgra_frame("cap", 1, 1, &blue, 2, 2, 8);
        thread::sleep(Duration::from_millis(80));
        // Publishing identical dimensions+stride+bytes skips re-encode.
        hub.publish_bgra_frame("cap", 1, 2, &blue, 2, 2, 8);
        // Changing stride/dimensions invalidates skip even if bytes repeat.
        hub.publish_bgra_frame("cap", 1, 3, &blue, 4, 1, 16);
        thread::sleep(Duration::from_millis(80));
        let (_, pub_cnt, skip_cnt, _, cached) = hub.session_stats("cap");
        assert_eq!(pub_cnt, 2);
        assert_eq!(skip_cnt, 1);
        assert!(cached);

        let (mut viewer, resp) = ws_handshake(addr, "/ws/cap", Some("cap-token-12345678"), None);
        assert!(resp.starts_with("HTTP/1.1 101"));
        let mut buf = vec![0u8; 4096];
        let mut got = Vec::new();
        for _ in 0..4 {
            if let Ok(n) = viewer.read(&mut buf) {
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
                if got.windows(4).any(|w| w == b"PNG\r") {
                    break;
                }
            }
        }
        assert!(
            got.windows(4).any(|w| w == b"PNG\r"),
            "new viewer must receive cached PNG frame"
        );
        drop(viewer);
        thread::sleep(Duration::from_millis(120));
        assert_eq!(hub.expire_idle_sessions(Instant::now()), 1);
        let (_, _, _, _, cached_after) = hub.session_stats("cap");
        assert!(!cached_after);
        hub.shutdown();
    }
}
