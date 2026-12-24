//! Long-running host control endpoint (virland-host shape, SHM phase).
//!
//!   wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N]
//!                      [--ws ADDR] [--ws-session ID] [--ws-token SECRET]
//!                      [--ws-allow-remote] [--ws-allowed-origin ORIGIN]
//!                      [--ws-format stored|compressed]
//!   wawona-bridge-host --dial PATH [--dial PATH ...] [--pool PATH] [--ws ADDR ...]
//!   wawona-bridge-host --ws-bench
//!
//! Default: listen on `--control` (local / Colima shared sock).
//! `--dial`: connect to guest-published sockets (Apple Container
//! `--publish-socket`). Repeat `--dial` for several guests.
//! `--ws`: optional hardened RFC 6455 WebSocket endpoint streaming committed
//! SHM frames strictly to authorized subscribers of the matching session.
//!
//! Preserves Windows conditional compilation from PR #256 so Windows builds
//! keep routing users to `wawona-windows-host`.

#[cfg(unix)]
#[path = "../ws_bridge_impl.rs"]
mod ws_bridge;

#[cfg(unix)]
use std::env;
#[cfg(unix)]
use std::io::{BufRead, BufReader};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use wawona_bridge::{BufferKind, ControlMessage, SharedPool, DEFAULT_POOL_BYTES, PROTOCOL_VERSION};
#[cfg(unix)]
use ws_bridge::{DeliveryFormat, WsConfig, WsHub};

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
fn derive_session_id(label: &str, explicit: Option<&str>) -> String {
    if let Some(id) = explicit {
        return id.to_string();
    }
    let stem = std::path::Path::new(label)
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
        cleaned
    } else {
        "default".to_string()
    }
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
    let mut pool = match SharedPool::create_or_open(&pool_path, size) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[wawona-bridge-host] ({label}) pool: {e}");
            return;
        }
    };
    let mut r = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) => {
                eprintln!("[wawona-bridge-host] ({label}) closed");
                return;
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!("[wawona-bridge-host] ({label}) read: {e}");
                return;
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match ControlMessage::decode_line(trimmed.as_bytes()) {
            Ok(ControlMessage::Hello { version }) => {
                if version != PROTOCOL_VERSION {
                    eprintln!("bad hello {version} ({label})");
                    break;
                }
                eprintln!("[host] hello ok ({label}) session={session_id}");
            }
            Ok(ControlMessage::SurfaceCommit(c)) => {
                let n = frames.fetch_add(1, Ordering::Relaxed) + 1;
                if matches!(c.kind, BufferKind::ShmArgb8888) {
                    if let Ok(px) = pool.read_argb_pixel(c.pool_offset, c.stride) {
                        let enc = u32::from_le_bytes(px) as u64;
                        if n <= 5 || n % 60 == 0 {
                            eprintln!(
                                "[host] commit ({label}) session={session_id} surface={} seq={} pixel_seq={enc} n={n}",
                                c.surface_id, c.frame_seq
                            );
                        }
                    }
                    if let Some(hub) = ws_hub.as_ref() {
                        if let Some(byte_len) = (c.stride as u64).checked_mul(c.height as u64) {
                            if let Ok(buf) = pool.read_shm_region(c.pool_offset, byte_len) {
                                hub.publish_bgra_frame(
                                    session_id, &buf, c.width, c.height, c.stride,
                                );
                            }
                        }
                    }
                }
            }
            Ok(ControlMessage::Ping) => {}
            Ok(ControlMessage::Goodbye) => break,
            Err(e) => {
                eprintln!("decode ({label}): {e}");
                break;
            }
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
    let mut ws_allow_remote = false;
    let mut ws_allowed_origins: Vec<String> = Vec::new();
    let mut ws_format = DeliveryFormat::CompressedPng;
    let mut dials: Vec<PathBuf> = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--control" => {
                control = PathBuf::from(args.next().ok_or("--control needs path")?);
            }
            "--pool" => {
                pool_path = PathBuf::from(args.next().ok_or("--pool needs path")?);
            }
            "--shm-size-mb" => {
                shm_mb = args
                    .next()
                    .ok_or("--shm-size-mb needs integer")?
                    .parse()
                    .map_err(|e| format!("shm-size-mb: {e}"))?;
            }
            "--ws" => {
                ws_addr = Some(args.next().ok_or("--ws needs host:port")?);
            }
            "--ws-session" => {
                let s = args.next().ok_or("--ws-session needs id")?;
                if !ws_bridge::is_valid_session_id(&s) {
                    return Err(format!("invalid --ws-session `{s}`"));
                }
                ws_session = Some(s);
            }
            "--ws-token" => {
                ws_token = Some(args.next().ok_or("--ws-token needs value")?);
            }
            "--ws-allow-remote" => {
                ws_allow_remote = true;
            }
            "--ws-allowed-origin" => {
                ws_allowed_origins.push(args.next().ok_or("--ws-allowed-origin needs origin")?);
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
            "--dial" => {
                dials.push(PathBuf::from(args.next().ok_or("--dial needs path")?));
            }
            "-h" | "--help" => {
                eprintln!(
                    "usage: wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N] [--ws ADDR] [--ws-session ID] [--ws-token SECRET] [--ws-allow-remote] [--ws-allowed-origin ORIGIN] [--ws-format stored|compressed]\n       wawona-bridge-host --dial PATH [--dial PATH ...] [--pool PATH] [--ws ADDR ...]\n       wawona-bridge-host --ws-bench"
                );
                return Ok(());
            }
            other => return Err(format!("unknown arg: {other}")),
        }
    }

    let size = shm_mb * 1024 * 1024;
    let _pool = SharedPool::create_or_open(&pool_path, size).map_err(|e| e.to_string())?;
    let frames = Arc::new(AtomicU64::new(0));
    let ws_hub = if let Some(addr) = ws_addr {
        let cfg = WsConfig {
            bind_addr: addr,
            allow_remote: ws_allow_remote,
            token: ws_token,
            allowed_origins: ws_allowed_origins,
            format: ws_format,
        };
        cfg.validate()?;
        let hub = WsHub::new(cfg.clone());
        ws_bridge::spawn_listener(cfg, hub.clone())?;
        Some(hub)
    } else {
        None
    };

    if !dials.is_empty() {
        eprintln!(
            "[wawona-bridge-host] dialing {} guest(s) pool={}",
            dials.len(),
            pool_path.display()
        );
        let mut joins = Vec::new();
        for dial in dials {
            let frames = frames.clone();
            let pool_path = pool_path.clone();
            let ws_hub = ws_hub.clone();
            let label = dial.display().to_string();
            let sid = derive_session_id(&label, ws_session.as_deref());
            joins.push(thread::spawn(move || {
                let stream = match dial_with_retry(&dial, 100) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("[wawona-bridge-host] {e}");
                        return;
                    }
                };
                handle_stream(stream, pool_path, size, frames, ws_hub, &sid, &label);
            }));
        }
        for j in joins {
            let _ = j.join();
        }
        return Ok(());
    }

    if control.exists() {
        let _ = std::fs::remove_file(&control);
    }
    let listener = UnixListener::bind(&control).map_err(|e| format!("bind: {e}"))?;
    eprintln!(
        "[wawona-bridge-host] listening control={} pool={} shm_mb={shm_mb}",
        control.display(),
        pool_path.display()
    );
    let sid = derive_session_id(&control.display().to_string(), ws_session.as_deref());
    for stream in listener.incoming() {
        let stream = stream.map_err(|e| e.to_string())?;
        let frames = frames.clone();
        let pool_path = pool_path.clone();
        let ws_hub = ws_hub.clone();
        let sid = sid.clone();
        thread::spawn(move || {
            handle_stream(stream, pool_path, size, frames, ws_hub, &sid, "listen")
        });
    }
    Ok(())
}
