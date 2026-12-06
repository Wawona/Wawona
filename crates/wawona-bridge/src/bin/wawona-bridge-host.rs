//! Long-running host control endpoint (virland-host shape, SHM phase).
//!
//!   wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N]

use std::env;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use wawona_bridge::{
    BufferKind, ControlMessage, SharedPool, DEFAULT_POOL_BYTES, PROTOCOL_VERSION,
};

fn main() {
    if let Err(e) = run() {
        eprintln!("wawona-bridge-host: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut control = PathBuf::from("/tmp/wawona-bridge.sock");
    let mut pool_path = PathBuf::from("/tmp/wawona-bridge.pool");
    let mut shm_mb = DEFAULT_POOL_BYTES / (1024 * 1024);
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
            "-h" | "--help" => {
                eprintln!("usage: wawona-bridge-host [--control PATH] [--pool PATH] [--shm-size-mb N]");
                return Ok(());
            }
            other => return Err(format!("unknown arg {other}")),
        }
    }

    let _ = std::fs::remove_file(&control);
    let size = shm_mb * 1024 * 1024;
    let _pool = SharedPool::create_or_open(&pool_path, size).map_err(|e| e.to_string())?;
    let listener = UnixListener::bind(&control).map_err(|e| e.to_string())?;
    eprintln!(
        "[wawona-bridge-host] listening {} pool {} ({} MiB)",
        control.display(),
        pool_path.display(),
        shm_mb
    );

    let frames = Arc::new(AtomicU64::new(0));
    for stream in listener.incoming() {
        let stream = stream.map_err(|e| e.to_string())?;
        let frames = frames.clone();
        let pool_path = pool_path.clone();
        std::thread::spawn(move || {
            let mut pool = match SharedPool::create_or_open(&pool_path, size) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("pool open: {e}");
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
                        eprintln!("read: {e}");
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
                            eprintln!("bad hello {version}");
                            break;
                        }
                        eprintln!("[host] hello ok");
                    }
                    Ok(ControlMessage::SurfaceCommit(c)) => {
                        let n = frames.fetch_add(1, Ordering::Relaxed) + 1;
                        if matches!(c.kind, BufferKind::ShmArgb8888) {
                            if let Ok(px) = pool.read_argb_pixel(c.pool_offset, c.stride) {
                                let enc = u32::from_le_bytes(px) as u64;
                                if n <= 5 || n % 60 == 0 {
                                    eprintln!(
                                        "[host] commit surface={} seq={} pixel_seq={} n={n}",
                                        c.surface_id, c.frame_seq, enc
                                    );
                                }
                            }
                        }
                    }
                    Ok(ControlMessage::Ping) => {}
                    Ok(ControlMessage::Goodbye) => break,
                    Err(e) => {
                        eprintln!("decode: {e}");
                        break;
                    }
                }
            }
        });
    }
    Ok(())
}
