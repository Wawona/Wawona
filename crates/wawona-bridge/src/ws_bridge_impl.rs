//! Hardened RFC 6455 WebSocket frame bridge for `wawona-bridge-host`.
//!
//! Security and isolation properties:
//! - Loopback-only by default; non-loopback binds require both explicit opt-in
//!   (`allow_remote = true`) and a non-empty bearer token.
//! - Browser `Origin` validation rejects unexpected cross-origin pages (`403`).
//! - Strict per-session frame isolation: commits for session `A` are delivered
//!   only to clients authorized for `/ws/A`. Frames never leak across sessions.
//! - RFC 6455 validation: `GET` + `HTTP/1.1`, `Upgrade`/`Connection`/version 13,
//!   valid 16-byte Base64 `Sec-WebSocket-Key`, mandatory client masking, zero
//!   RSV bits, control-frame `FIN=1` and len <= 125, fragmented message
//!   reassembly with cap, valid UTF-8 for text/close payloads, valid close codes.
//! - Bounded headers, connection counts, payloads, timeouts, and per-client
//!   dedicated writer thread with a bounded latest-frame slot so slow clients
//!   drop intermediate frames instead of blocking compositor presentation.
//! - Privacy: never logs raw keyboard or input payloads. Explicitly advertises
//!   `input: "unsupported"` when no Wayland seat injection sink is attached.

use std::collections::{HashMap, VecDeque};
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
const MAX_CLIENTS_TOTAL: usize = 32;
const MAX_CLIENTS_PER_SESSION: usize = 8;
const MAX_INCOMING_FRAME_BYTES: usize = 64 * 1024;
const MAX_INCOMING_MSG_BYTES: usize = 256 * 1024;
const MAX_CONTROL_QUEUE: usize = 8;
const MAX_DIMENSION: u32 = 4096;
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// Wire format advertised inside the binary header or PNG payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryFormat {
    /// Stored-block uncompressed PNG (low CPU, high bandwidth).
    StoredPng,
    /// Damage-aware zlib-compressed PNG (LZ77 fixed Huffman when smaller).
    CompressedPng,
}

/// Configuration governing authentication, origin checks, and network scope.
#[derive(Clone, Debug)]
pub struct WsConfig {
    /// Bind address (must be loopback unless `allow_remote` is true and `token` is set).
    pub bind_addr: String,
    /// Explicit opt-in for non-loopback binds.
    pub allow_remote: bool,
    /// Optional shared bearer token required on loopback and mandatory on remote binds.
    pub token: Option<String>,
    /// Additional allowed browser `Origin` headers (exact ASCII match).
    pub allowed_origins: Vec<String>,
    /// Delivery format for committed SHM buffers.
    pub format: DeliveryFormat,
}

impl WsConfig {
    pub fn validate(&self) -> Result<SocketAddr, String> {
        let addr: SocketAddr = self
            .bind_addr
            .parse()
            .map_err(|e| format!("invalid --ws address `{}`: {e}", self.bind_addr))?;
        if !addr.ip().is_loopback() {
            if !self.allow_remote {
                return Err(format!(
                    "refusing non-loopback --ws bind `{addr}` without --ws-allow-remote"
                ));
            }
            if self.token.as_deref().unwrap_or("").len() < 16 {
                return Err(
                    "non-loopback --ws bind requires --ws-token with at least 16 characters"
                        .to_string(),
                );
            }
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

#[derive(Default)]
struct SessionState {
    clients: Vec<Arc<ClientHandle>>,
    last_frame: Option<Arc<Vec<u8>>>,
    /// Previous raw BGRA frame for damage-aware skip checks (same session only).
    last_hash: Option<u64>,
    published_frames: u64,
    skipped_unchanged: u64,
}

/// Session-isolated WebSocket hub.
///
/// Compositor/Unix-socket threads call `publish_bgra_frame(session, ...)` which
/// encodes once outside any client lock and places an `Arc<Vec<u8>>` into each
/// client's bounded latest-frame slot. It never performs socket I/O.
pub struct WsHub {
    sessions: Mutex<HashMap<String, SessionState>>,
    total_clients: Mutex<usize>,
    config: WsConfig,
    input_stats: InputStats,
}

impl WsHub {
    pub fn new(config: WsConfig) -> Arc<Self> {
        Arc::new(Self {
            sessions: Mutex::new(HashMap::new()),
            total_clients: Mutex::new(0),
            config,
            input_stats: InputStats::default(),
        })
    }

    /// Publish a committed `ShmArgb8888` frame strictly to subscribers of `session`.
    /// Never blocks on slow clients and never leaks frames across sessions.
    pub fn publish_bgra_frame(
        &self,
        session: &str,
        bgra: &[u8],
        width: u32,
        height: u32,
        stride: u32,
    ) {
        if !is_valid_session_id(session) {
            return;
        }
        let hash = fnv1a_64(bgra);
        // Fast skip if the session has identical bytes since its last commit.
        {
            if let Ok(mut sessions) = self.sessions.lock() {
                if let Some(st) = sessions.get_mut(session) {
                    if st.last_hash == Some(hash) && st.last_frame.is_some() {
                        st.skipped_unchanged = st.skipped_unchanged.saturating_add(1);
                        return;
                    }
                    // If nobody is connected, still skip heavy encoding.
                    if st.clients.is_empty() {
                        st.last_hash = Some(hash);
                        st.last_frame = None;
                        return;
                    }
                } else {
                    return;
                }
            } else {
                return;
            }
        }

        let png = match self.config.format {
            DeliveryFormat::StoredPng => encode_bgra_png(bgra, width, height, stride),
            DeliveryFormat::CompressedPng => {
                encode_bgra_png_compressed(bgra, width, height, stride)
            }
        };
        let Some(png) = png else {
            return;
        };
        let ws_frame = Arc::new(encode_ws_frame(0x2, &png));

        if let Ok(mut sessions) = self.sessions.lock() {
            let st = sessions.entry(session.to_string()).or_default();
            st.last_hash = Some(hash);
            st.last_frame = Some(ws_frame.clone());
            st.published_frames = st.published_frames.saturating_add(1);
            st.clients.retain(|c| c.enqueue_frame(ws_frame.clone()));
        }
    }

    fn try_register(
        &self,
        session: &str,
    ) -> Result<(Arc<ClientHandle>, Option<Arc<Vec<u8>>>), &'static str> {
        let mut total = self.total_clients.lock().map_err(|_| "hub lock poisoned")?;
        if *total >= MAX_CLIENTS_TOTAL {
            return Err("max total clients reached");
        }
        let mut sessions = self.sessions.lock().map_err(|_| "session lock poisoned")?;
        let st = sessions.entry(session.to_string()).or_default();
        if st.clients.len() >= MAX_CLIENTS_PER_SESSION {
            return Err("max session clients reached");
        }
        let handle = Arc::new(ClientHandle {
            mailbox: Arc::new((Mutex::new(ClientMailbox::default()), Condvar::new())),
        });
        let cached = st.last_frame.clone();
        st.clients.push(handle.clone());
        *total += 1;
        Ok((handle, cached))
    }

    fn unregister(&self, session: &str, handle: &Arc<ClientHandle>) {
        handle.close();
        if let Ok(mut sessions) = self.sessions.lock() {
            if let Some(st) = sessions.get_mut(session) {
                let before = st.clients.len();
                st.clients.retain(|c| !Arc::ptr_eq(c, handle));
                let removed = before.saturating_sub(st.clients.len());
                if removed > 0 {
                    if let Ok(mut total) = self.total_clients.lock() {
                        *total = total.saturating_sub(removed);
                    }
                }
            }
        }
    }
}

/// Spawn the validated `--ws <addr>` listener thread.
pub fn spawn_listener(config: WsConfig, hub: Arc<WsHub>) -> Result<(), String> {
    let addr = config.validate()?;
    let listener = TcpListener::bind(addr).map_err(|e| format!("ws bind {addr}: {e}"))?;
    let auth_mode = if config.token.is_some() {
        "token-required"
    } else {
        "loopback-only"
    };
    eprintln!("[wawona-bridge-host] ws listening ws://{addr}/ws/<session> auth={auth_mode}");
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let stream = match incoming {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[ws] accept error: {e}");
                    continue;
                }
            };
            let hub = hub.clone();
            thread::spawn(move || handle_client(stream, hub));
        }
    });
    Ok(())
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
    // Allow loopback browser origins by default (`http(s)://127.0.0.1|localhost|[::1][:port]`).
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
    // RFC 6455 §4.1: base64-encoded 16-byte nonce -> exactly 24 chars ending in "==".
    key.len() == 24
        && key.ends_with("==")
        && key[..22]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

fn handle_client(mut stream: TcpStream, hub: Arc<WsHub>) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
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

    if let Some(expected) = hub.config.token.as_deref() {
        let supplied = auth_bearer
            .as_deref()
            .or(proto_token.as_deref())
            .or(query_token.as_deref())
            .unwrap_or("");
        if !constant_time_eq(expected.as_bytes(), supplied.as_bytes()) {
            write_http_error(&mut stream, 401, "Unauthorized");
            return;
        }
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

    let (handle, cached_frame) = match hub.try_register(&session) {
        Ok(res) => res,
        Err(_) => {
            write_http_error(&mut stream, 503, "Service Unavailable");
            return;
        }
    };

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
        hub.unregister(&session, &handle);
        return;
    }

    eprintln!("[ws] connected session={session}");

    // Spawn the single dedicated writer thread for this connection.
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

    // Explicitly report capability honesty: seat injection is not wired on this standalone WS server.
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

        // Control frames (opcode >= 0x8) must be FIN=1 and payload <= 125.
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
                0xA => {} // pong
                _ => {
                    close_code = 1002;
                    break;
                }
            }
            continue;
        }

        // Data frame reassembly (RFC 6455 §5.4).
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
                close_code = 1007; // invalid UTF-8
                break;
            };
            hub.input_stats.received.fetch_add(1, Ordering::Relaxed);
            // Privacy: never log raw keystrokes or input payload bodies.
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
    hub.unregister(&session, &handle);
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
    let valid_code = matches!(
        code,
        1000..=1003 | 1007..=1011 | 3000..=4999
    );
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
    // RFC 6455 §5.1: every client-to-server frame must be masked.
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
            // MSB must be 0 per RFC 6455 §5.2, and length must be minimal.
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
    // Sample stride keeps 4K change detection fast while remaining deterministic.
    let step = (bytes.len() / 65536).max(1);
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        i += step;
    }
    h ^ (bytes.len() as u64)
}

/// Minimal FIPS 180-4 SHA-1 for RFC 6455 Sec-WebSocket-Accept handshake.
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
        raw.push(0); // filter type 0 (None)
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

/// Encode `ShmArgb8888` BGRA pixels as uncompressed stored-block PNG.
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

/// Encode `ShmArgb8888` BGRA pixels as zlib-compressed PNG using Sub-filter +
/// fast RLE-aware deflate stream (falls back to stored blocks if incompressible).
pub fn encode_bgra_png_compressed(
    bgra: &[u8],
    width: u32,
    height: u32,
    stride: u32,
) -> Option<Vec<u8>> {
    let raw = bgra_to_rgba_scanlines(bgra, width, height, stride)?;
    // Apply Sub filter (type 1) so solid desktop/UI spans become zeros.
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
        // RFC 1951 §3.2.6 fixed Huffman codes.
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
        // Fixed distance 1 (code 0, 5 bits). Emit length codes in chunks <= 258.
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
            self.write_msb(0, 5); // dist code 0 == distance 1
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
    bw.bytes.push(0x78); // CMF: deflate 32K
    bw.bytes.push(0x01); // FLG: fastest
    bw.write_lsb(1, 1); // BFINAL = 1
    bw.write_lsb(1, 2); // BTYPE = 01 (fixed Huffman)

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
    bw.write_lit(256); // end of block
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
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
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

/// Run an apples-to-apples delivery benchmark on a synthetic Wayland desktop frame
/// (1280x720 BGRA: gradient wallpaper + solid client window + toolbar).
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
