//! Long-running host control endpoint (virland-host shape, SHM phase).
//!
//!   wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N] [--ws ADDR]
//!   wawona-bridge-host --dial PATH [--dial PATH ...] [--pool PATH] [--ws ADDR]
//!
//! Default: listen on `--control` (local / Colima shared sock).
//! `--dial`: connect to guest-published sockets (Apple Container
//! `--publish-socket`). Repeat `--dial` for several guests.
//! `--ws`: optional RFC 6455 WebSocket endpoint streaming committed SHM frames
//! as PNG blobs to browser viewers and logging incoming JSON input events.

#[path = "../ws_bridge_impl.rs"]
mod ws_bridge;

use std::env;
use std::io::{BufRead, BufReader};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use wawona_bridge::{
    BufferKind, ControlMessage, SharedPool, DEFAULT_POOL_BYTES, PROTOCOL_VERSION,
};
use ws_bridge::WsHub;

fn main() {
    if let Err(e) = run() {
        eprintln!("wawona-bridge-host: {e}");
        std::process::exit(1);
    }
}

fn handle_stream(
    stream: UnixStream,
    pool_path: PathBuf,
    size: u64,
    frames: Arc<AtomicU64>,
    ws_hub: Option<Arc<WsHub>>,
    label: &str,
) {
    let mut pool = match SharedPool::create_or_open(&pool_path, size) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("pool open ({label}): {e}");
            return;
        }
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                eprintln!("read ({label}): {e}");
                break;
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
                eprintln!("[host] hello ok ({label})");
            }
            Ok(ControlMessage::SurfaceCommit(c)) => {
                let n = frames.fetch_add(1, Ordering::Relaxed) + 1;
                if matches!(c.kind, BufferKind::ShmArgb8888) {
                    if let Ok(px) = pool.read_argb_pixel(c.pool_offset, c.stride) {
                        let enc = u32::from_le_bytes(px) as u64;
                        if n <= 5 || n % 60 == 0 {
                            eprintln!(
                                "[host] commit ({label}) surface={} seq={} pixel_seq={} n={n}",
                                c.surface_id, c.frame_seq, enc
                            );
                        }
                    }
                    if let Some(hub) = ws_hub.as_ref() {
                        if let Some(byte_len) =
                            (c.stride as u64).checked_mul(c.height as u64)
                        {
                            if let Ok(buf) = pool.read_shm_region(c.pool_offset, byte_len) {
                                if let Some(png) =
                                    ws_bridge::encode_bgra_png(&buf, c.width, c.height, c.stride)
                                {
                                    hub.broadcast_png(png);
                                }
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

fn dial_with_retry(path: &PathBuf, attempts: u32) -> Result<UnixStream, String> {
    let mut last = String::new();
    for i in 0..attempts {
        match UnixStream::connect(path) {
            Ok(s) => return Ok(s),
            Err(e) => {
                last = e.to_string();
                if i + 1 < attempts {
                    thread::sleep(Duration::from_millis(200));
                }
            }
        }
    }
    Err(format!("dial {}: {last}", path.display()))
}

fn run() -> Result<(), String> {
    let mut control = PathBuf::from("/tmp/wawona-bridge.sock");
    let mut pool_path = PathBuf::from("/tmp/wawona-bridge.pool");
    let mut shm_mb = DEFAULT_POOL_BYTES / (1024 * 1024);
    let mut ws_addr: Option<String> = None;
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
                    .ok_or("--shm-size-mb needs number")?
                    .parse()
                    .map_err(|e| format!("shm-size-mb: {e}"))?;
            }
            "--ws" => {
                ws_addr = Some(args.next().ok_or("--ws needs host:port")?);
            }
            "--dial" => {
                dials.push(PathBuf::from(args.next().ok_or("--dial needs path")?));
            }
            "-h" | "--help" => {
                eprintln!(
                    "usage: wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N] [--ws ADDR]\n       wawona-bridge-host --dial PATH [--dial PATH ...] [--pool PATH] [--ws ADDR]"
                );
                return Ok(());
            }
            other => return Err(format!("unknown arg {other}")),
        }
    }

    let size = shm_mb * 1024 * 1024;
    let _pool = SharedPool::create_or_open(&pool_path, size).map_err(|e| e.to_string())?;
    let frames = Arc::new(AtomicU64::new(0));
    let ws_hub = if let Some(addr) = ws_addr {
        let hub = WsHub::new();
        ws_bridge::spawn_listener(addr, hub.clone())?;
        Some(hub)
    } else {
        None
    };

    if !dials.is_empty() {
        eprintln!(
            "[wawona-bridge-host] dialing {} guest(s) pool {} ({} MiB)",
            dials.len(),
            pool_path.display(),
            shm_mb
        );
        let mut joins = Vec::new();
        for dial in dials {
            let frames = frames.clone();
            let pool_path = pool_path.clone();
            let ws_hub = ws_hub.clone();
            let label = dial.display().to_string();
            joins.push(thread::spawn(move || {
                let stream = match dial_with_retry(&dial, 100) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("{e}");
                        return;
                    }
                };
                handle_stream(stream, pool_path, size, frames, ws_hub, &label);
            }));
        }
        for j in joins {
            let _ = j.join();
        }
        eprintln!(
            "[wawona-bridge-host] dial session done; frames={}",
            frames.load(Ordering::Relaxed)
        );
        return Ok(());
    }

    let _ = std::fs::remove_file(&control);
    let listener = UnixListener::bind(&control).map_err(|e| e.to_string())?;
    eprintln!(
        "[wawona-bridge-host] listening {} pool {} ({} MiB)",
        control.display(),
        pool_path.display(),
        shm_mb
    );

    for stream in listener.incoming() {
        let stream = stream.map_err(|e| e.to_string())?;
        let frames = frames.clone();
        let pool_path = pool_path.clone();
        let ws_hub = ws_hub.clone();
        thread::spawn(move || handle_stream(stream, pool_path, size, frames, ws_hub, "listen"));
    }
    Ok(())
}
