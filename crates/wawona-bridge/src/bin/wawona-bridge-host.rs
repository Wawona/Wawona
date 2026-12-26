//! Long-running host control endpoint (virland-host shape, SHM phase).
//!
//!   wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N]
//!                      [--ws ADDR] [--ws-grant SESSION=TOKEN ...]
//!                      [--ws-session ID --ws-token SECRET]
//!                      [--ws-allowed-origin ORIGIN]
//!                      [--ws-format stored|compressed]
//!   wawona-bridge-host --dial PATH [--dial PATH ...] [--pool PATH] [--ws ADDR ...]
//!   wawona-bridge-host --ws-bench
//!
//! Security & isolation:
//! - WebSocket listener is loopback-only plain HTTP (expose remotely only via an
//!   external authenticated TLS reverse proxy or SSH tunnel to 127.0.0.1).
//! - Auth is required even on loopback; every session needs a unique scoped token (>= 16 chars).
//! - Exclusive producer ownership per session: requires Hello before SurfaceCommit,
//!   rejects duplicate concurrent producers and stale generations.
//! - Multi-guest `--dial` sockets isolate SHM pools per session (`<pool>.<session>`).
//! - Preserves Windows conditional compilation from PR #256 so Windows builds
//!   keep routing users to `wawona-windows-host`.

#[cfg(unix)]
#[path = "../ws_bridge_impl.rs"]
mod ws_bridge;

#[cfg(unix)]
use std::collections::HashSet;
#[cfg(unix)]
use std::env;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use wawona_bridge::{
    ConsumerSession, PoolPermit, SharedPool, DEFAULT_POOL_BYTES, MAX_SHM_FRAME_BYTES,
};
#[cfg(unix)]
use ws_bridge::{DeliveryFormat, ProducerGuard, SessionGrant, WsConfig, WsHub};

#[cfg(unix)]
fn main() {
    if let Err(e) = run() {
        eprintln!("wawona-bridge-host: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(unix))]
fn main() {
    eprintln!("wawona-bridge-host listens on a Unix socket. On Windows run wawona-windows-host.");
    std::process::exit(2);
}

#[cfg(unix)]
fn derive_session_id(label: &str, explicit: Option<&str>) -> Result<String, String> {
    if let Some(id) = explicit {
        if !ws_bridge::is_valid_session_id(id) {
            return Err(format!("invalid session ID `{id}`"));
        }
        return Ok(id.to_string());
    }
    let stem = Path::new(label)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("default");
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .take(64)
        .collect();
    if ws_bridge::is_valid_session_id(&cleaned) {
        Ok(cleaned)
    } else {
        Err(format!(
            "cannot derive valid session ID from `{label}`; pass --ws-session explicitly"
        ))
    }
}

#[cfg(unix)]
fn session_pool_path(base: &Path, session_id: &str, isolate: bool) -> PathBuf {
    if !isolate {
        return base.to_path_buf();
    }
    let parent = base.parent().unwrap_or_else(|| Path::new("."));
    let stem = base
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("wawona-bridge.pool");
    parent.join(format!("{stem}.{session_id}"))
}

#[cfg(unix)]
fn require_private_parent(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let meta =
        std::fs::symlink_metadata(parent).map_err(|e| format!("control/pool parent: {e}"))?;
    if !meta.file_type().is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err("Web bridge control and pool require private (0700) parent directories".into());
    }
    Ok(())
}

#[cfg(unix)]
fn parse_grant(raw: &str) -> Result<SessionGrant, String> {
    let (session, token) = raw
        .split_once('=')
        .ok_or_else(|| "invalid grant (expected SESSION=TOKEN)".to_string())?;
    if !ws_bridge::is_valid_session_id(session) {
        return Err("invalid session ID in grant".to_string());
    }
    if token.len() < ws_bridge::MIN_TOKEN_LEN {
        return Err(format!(
            "token for session `{session}` must be at least {} characters",
            ws_bridge::MIN_TOKEN_LEN
        ));
    }
    Ok(SessionGrant {
        session: session.to_string(),
        token: token.to_string(),
        expires_at: None,
    })
}

#[cfg(unix)]
fn handle_stream(
    stream: UnixStream,
    pool_path: PathBuf,
    size: u64,
    frames: Arc<AtomicU64>,
    ws_hub: Option<Arc<WsHub>>,
    session_id: &str,
    label: &str,
) {
    let producer: Option<ProducerGuard> = if let Some(ref hub) = ws_hub {
        match hub.claim_producer(session_id) {
            Ok(g) => Some(g),
            Err(e) => {
                eprintln!("[wawona-bridge-host] ({label}) rejected producer: {e}");
                return;
            }
        }
    } else {
        None
    };

    let mut pool = match SharedPool::create_or_open(&pool_path, size) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[wawona-bridge-host] ({label}) pool: {e}");
            return;
        }
    };
    if let Err(e) = stream.set_read_timeout(Some(Duration::from_secs(30))) {
        eprintln!("[host] control timeout setup ({label}): {e}");
        return;
    }
    if let Err(e) = stream.set_write_timeout(Some(Duration::from_secs(10))) {
        eprintln!("[host] control timeout setup ({label}): {e}");
        return;
    }
    let allow_seat = ws_hub.as_ref().is_some_and(|h| h.seat_allowed(session_id));
    let allow_keyboard = ws_hub
        .as_ref()
        .is_some_and(|h| h.keyboard_allowed(session_id));
    let allow_touch = ws_hub.as_ref().is_some_and(|h| h.touch_allowed(session_id));
    let mut link = match if allow_seat {
        ConsumerSession::accept_seat_capabilities(stream,pool.size(),allow_keyboard,allow_touch)
    } else {
        ConsumerSession::accept(stream, pool.size())
    } {
        Ok(link) => link,
        Err(e) => {
            eprintln!("[host] handshake refused ({label}): {e}");
            return;
        }
    };
    if link.seat_enabled() {
        if let (Some(hub), Some(prod)) = (ws_hub.as_ref(), producer.as_ref()) {
            if !hub.enable_producer_seat_capabilities(
                session_id,
                prod.generation,
                link.scroll_enabled(),
                link.keyboard_enabled(),
                link.touch_enabled(),
            ) {
                return;
            }
        } else {
            return;
        }
    }
    let frame_limit = ws_hub
        .as_ref()
        .map_or(MAX_SHM_FRAME_BYTES, |h| h.max_frame_bytes() as u64);
    eprintln!("[host] v2 hello ok ({label}) session={session_id}");
    loop {
        let frame = match link.next_frame_and_seat(&mut pool, frame_limit, || {
            let hub = ws_hub.as_ref()?;
            let p = producer.as_ref()?;
            hub.poll_seat(session_id, p.generation)
        }) {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            Err(e) => {
                eprintln!("[host] control refused ({label}): {e}");
                break;
            }
        };
        let c = frame.commit;
        let n = frames.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 5 || n % 60 == 0 {
            eprintln!("[host] owned commit ({label}) session={session_id} surface={} seq={} bytes={} n={n}", c.surface_id, c.frame_seq, frame.pixels.len());
        }
        if let (Some(hub), Some(prod)) = (ws_hub.as_ref(), producer.as_ref()) {
            hub.set_seat_scope(
                session_id,
                wawona_bridge::SeatScope {
                    generation: prod.generation,
                    surface_id: c.surface_id,
                    width: c.width,
                    height: c.height,
                },
            );
            let _ = hub.publish_bgra_frame(
                session_id,
                prod.generation,
                c.frame_seq,
                &frame.pixels,
                c.width,
                c.height,
                c.stride,
            );
        }
    }
}

#[cfg(unix)]
fn dial_with_retry(path: &PathBuf, attempts: u32) -> Result<UnixStream, String> {
    let mut last = String::new();
    for i in 0..attempts {
        match UnixStream::connect(path) {
            Ok(s) => return Ok(s),
            Err(e) => {
                last = e.to_string();
                if i + 1 < attempts {
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
    Err(format!("dial {}: {last}", path.display()))
}

#[cfg(unix)]
fn run() -> Result<(), String> {
    let mut control = PathBuf::from("/tmp/wawona-bridge.sock");
    let mut pool_path = PathBuf::from("/tmp/wawona-bridge.pool");
    let mut shm_mb = DEFAULT_POOL_BYTES / (1024 * 1024);
    let mut ws_addr: Option<String> = None;
    let mut ws_session: Option<String> = None;
    let mut ws_token: Option<String> = env::var("WAWONA_WS_TOKEN").ok().filter(|s| !s.is_empty());
    let mut ws_grants: Vec<SessionGrant> = Vec::new();
    let mut ws_seat_grants: Vec<SessionGrant> = Vec::new();
    let mut ws_keyboard_grants: Vec<SessionGrant> = Vec::new();
    let mut ws_touch_grants: Vec<SessionGrant> = Vec::new();
    let mut ws_allowed_origins: Vec<String> = Vec::new();
    let mut ws_format = DeliveryFormat::CompressedPng;
    let mut dials: Vec<PathBuf> = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--control" => control = PathBuf::from(args.next().ok_or("--control needs path")?),
            "--pool" => pool_path = PathBuf::from(args.next().ok_or("--pool needs path")?),
            "--shm-size-mb" => {
                shm_mb = args
                    .next()
                    .ok_or("--shm-size-mb needs integer")?
                    .parse()
                    .map_err(|e| format!("shm-size-mb: {e}"))?;
            }
            "--ws" => ws_addr = Some(args.next().ok_or("--ws needs host:port")?),
            "--ws-grant" => ws_grants.push(parse_grant(
                &args.next().ok_or("--ws-grant needs SESSION=TOKEN")?,
            )?),
            "--ws-seat-grant" => {
                let mut grant =
                    parse_grant(&args.next().ok_or("--ws-seat-grant needs SESSION=TOKEN")?)?;
                grant.expires_at = Some(std::time::Instant::now() + Duration::from_secs(30 * 60));
                ws_seat_grants.push(grant);
            }
            "--ws-keyboard-grant" => {
                let mut grant = parse_grant(
                    &args
                        .next()
                        .ok_or("--ws-keyboard-grant needs SESSION=TOKEN")?,
                )?;
                grant.expires_at = Some(std::time::Instant::now() + Duration::from_secs(30 * 60));
                ws_keyboard_grants.push(grant);
            }
            "--ws-touch-grant" => {
                let mut grant=parse_grant(&args.next().ok_or("--ws-touch-grant needs SESSION=TOKEN")?)?;
                grant.expires_at=Some(std::time::Instant::now()+Duration::from_secs(30*60));
                ws_touch_grants.push(grant);
            }
            "--ws-session" => {
                let s = args.next().ok_or("--ws-session needs id")?;
                if !ws_bridge::is_valid_session_id(&s) {
                    return Err(format!("invalid --ws-session `{s}`"));
                }
                ws_session = Some(s);
            }
            "--ws-token" => ws_token = Some(args.next().ok_or("--ws-token needs value")?),
            "--ws-allowed-origin" => {
                ws_allowed_origins.push(args.next().ok_or("--ws-allowed-origin needs origin")?)
            }
            "--ws-format" => {
                let f = args.next().ok_or("--ws-format needs stored|compressed")?;
                ws_format = match f.as_str() {
                    "stored" => DeliveryFormat::StoredPng,
                    "compressed" => DeliveryFormat::CompressedPng,
                    _ => return Err(format!("invalid --ws-format `{f}`")),
                };
            }
            "--ws-bench" => {
                ws_bridge::run_benchmark();
                return Ok(());
            }
            "--dial" => dials.push(PathBuf::from(args.next().ok_or("--dial needs path")?)),
            "-h" | "--help" => {
                eprintln!(
                    "usage: wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N] [--ws LOOPBACK:PORT] [--ws-grant SESSION=TOKEN ...] [--ws-seat-grant SESSION=TOKEN ...] [--ws-keyboard-grant SESSION=TOKEN ...] [--ws-touch-grant SESSION=TOKEN ...] [--ws-session ID --ws-token SECRET] [--ws-allowed-origin ORIGIN] [--ws-format stored|compressed]\n       wawona-bridge-host --dial PATH [--dial PATH ...] [--pool PATH] [--ws ADDR ...]\n       wawona-bridge-host --ws-bench"
                );
                return Ok(());
            }
            other => return Err(format!("unknown arg: {other}")),
        }
    }

    let size = shm_mb
        .checked_mul(1024 * 1024)
        .filter(|v| *v > 0)
        .ok_or("invalid shared pool size")?;
    let frames = Arc::new(AtomicU64::new(0));

    let mut dial_sessions = Vec::with_capacity(dials.len());
    if !dials.is_empty() {
        let mut seen = HashSet::new();
        for dial in &dials {
            if dials.len() > 1 && ws_session.is_some() {
                return Err(
                    "cannot reuse single --ws-session across multiple --dial guests".to_string(),
                );
            }
            let sid = derive_session_id(&dial.display().to_string(), ws_session.as_deref())?;
            if !seen.insert(sid.clone()) {
                return Err(format!(
                    "sanitized session ID collision on `{sid}` across --dial guests"
                ));
            }
            dial_sessions.push((dial.clone(), sid));
        }
    }

    let listen_sid = if dials.is_empty() {
        Some(derive_session_id(
            &control.display().to_string(),
            ws_session.as_deref(),
        )?)
    } else {
        None
    };

    if ws_grants.is_empty() {
        if let Some(tok) = ws_token.take() {
            if let Some(sid) = listen_sid.as_deref() {
                ws_grants.push(SessionGrant {
                    session: sid.to_string(),
                    token: tok,
                    expires_at: None,
                });
            } else if dial_sessions.len() == 1 {
                ws_grants.push(SessionGrant {
                    session: dial_sessions[0].1.clone(),
                    token: tok,
                    expires_at: None,
                });
            } else {
                return Err(
                    "multiple --dial guests require unique per-session --ws-grant SESSION=TOKEN entries"
                        .to_string(),
                );
            }
        }
    }

    let ws_hub = if let Some(addr) = ws_addr {
        // A remote viewer grant must never expose frames from an unrelated
        // local uid that can race our shared control/pool paths.
        require_private_parent(&pool_path)?;
        if dials.is_empty() {
            require_private_parent(&control)?;
        } else {
            for dial in &dials {
                require_private_parent(dial)?;
            }
        }
        let cfg = WsConfig {
            bind_addr: addr,
            grants: ws_grants,
            seat_grants: ws_seat_grants,
            keyboard_grants: ws_keyboard_grants,
            touch_grants: ws_touch_grants,
            allowed_origins: ws_allowed_origins,
            format: ws_format,
            handshake_deadline: ws_bridge::DEFAULT_HANDSHAKE_DEADLINE,
            write_timeout: Duration::from_secs(2),
            session_ttl: ws_bridge::DEFAULT_SESSION_TTL,
            max_pending_handshakes: ws_bridge::MAX_PENDING_HANDSHAKES,
            max_clients_total: ws_bridge::MAX_CLIENTS_TOTAL,
            max_clients_per_session: ws_bridge::MAX_CLIENTS_PER_SESSION,
            max_frame_bytes: ws_bridge::MAX_FRAME_BYTES,
            max_global_encode_bytes: ws_bridge::MAX_GLOBAL_ENCODE_BYTES,
        };
        cfg.validate()?;
        let hub = WsHub::new(cfg.clone());
        ws_bridge::spawn_listener(cfg, hub.clone())?;
        Some(hub)
    } else {
        None
    };

    if !dial_sessions.is_empty() {
        let isolate_pools = dial_sessions.len() > 1;
        eprintln!(
            "[wawona-bridge-host] dialing {} guest(s) base_pool={} isolated_pools={isolate_pools}",
            dial_sessions.len(),
            pool_path.display()
        );
        let mut joins = Vec::new();
        for (dial, sid) in dial_sessions {
            let frames = frames.clone();
            let guest_pool = session_pool_path(&pool_path, &sid, isolate_pools);
            let _ = SharedPool::create_or_open(&guest_pool, size).map_err(|e| e.to_string())?;
            let ws_hub = ws_hub.clone();
            let label = dial.display().to_string();
            joins.push(thread::spawn(move || {
                let stream = match dial_with_retry(&dial, 100) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("[wawona-bridge-host] {e}");
                        return;
                    }
                };
                handle_stream(stream, guest_pool, size, frames, ws_hub, &sid, &label);
            }));
        }
        for j in joins {
            let _ = j.join();
        }
        return Ok(());
    }

    let _pool = SharedPool::create_or_open(&pool_path, size).map_err(|e| e.to_string())?;
    if control.exists() {
        let _ = std::fs::remove_file(&control);
    }
    let listener = UnixListener::bind(&control).map_err(|e| format!("bind: {e}"))?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&control, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("control socket permissions: {e}"))?;
    }
    eprintln!(
        "[wawona-bridge-host] listening control={} pool={} shm_mb={shm_mb}",
        control.display(),
        pool_path.display()
    );
    let sid = listen_sid.unwrap_or_else(|| "default".to_string());
    let pool_active = Arc::new(AtomicBool::new(false));
    for stream in listener.incoming() {
        let stream = stream.map_err(|e| e.to_string())?;
        let Some(permit) = PoolPermit::try_claim(&pool_active) else {
            eprintln!("[host] rejected duplicate active pool producer");
            continue;
        };
        let frames = frames.clone();
        let pool_path = pool_path.clone();
        let ws_hub = ws_hub.clone();
        let sid = sid.clone();
        thread::spawn(move || {
            let _permit = permit;
            handle_stream(stream, pool_path, size, frames, ws_hub, &sid, "listen")
        });
    }
    Ok(())
}
