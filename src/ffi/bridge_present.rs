//! macOS bridge pool → compositor-present queue (host-Wayland).
//!
//! Background thread accepts `wawona-bridge` control commits, copies SHM from
//! the shared pool, and enqueues `CBufferData` for Swift rootless Metal present.

#![cfg(target_os = "macos")]

use std::io::BufRead;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};

use wawona_bridge::{BufferKind, ControlMessage, PresentHint, SharedPool, PROTOCOL_VERSION};

use super::c_api::CBufferData;

struct BridgePresentState {
    pool_size: u64,
    pending: Vec<CBufferData>,
    host_thread: Option<JoinHandle<()>>,
    running: Arc<AtomicBool>,
}

static STATE: OnceLock<Mutex<BridgePresentState>> = OnceLock::new();

fn state() -> &'static Mutex<BridgePresentState> {
    STATE.get_or_init(|| {
        Mutex::new(BridgePresentState {
            pool_size: wawona_bridge::DEFAULT_POOL_BYTES,
            pending: Vec::new(),
            host_thread: None,
            running: Arc::new(AtomicBool::new(false)),
        })
    })
}

fn hint_to_cbuffer(pool: &mut SharedPool, hint: PresentHint) -> Option<CBufferData> {
    let byte_len = u64::from(hint.stride) * u64::from(hint.height);
    let pixels = match hint.kind {
        BufferKind::ShmArgb8888 => pool.read_shm_region(hint.pool_offset, byte_len).ok()?,
        BufferKind::IoSurfaceId | BufferKind::RemotedVulkan => return None,
    };
    let size = pixels.len();
    let capacity = pixels.capacity();
    let mut pixels = pixels;
    let ptr = pixels.as_mut_ptr();
    std::mem::forget(pixels);
    Some(CBufferData {
        window_id: hint.surface_id,
        surface_id: hint.surface_id as u32,
        buffer_id: hint.frame_seq,
        width: hint.width,
        height: hint.height,
        stride: hint.stride,
        format: 0,
        pixels: ptr,
        size,
        capacity,
        iosurface_id: 0,
        cpu_y_flip: 0,
        _pad_present: [0; 3],
        top_origin_row_reverse: 0,
    })
}

fn host_loop(control: PathBuf, pool_path: PathBuf, pool_size: u64, running: Arc<AtomicBool>) {
    let _ = std::fs::remove_file(&control);
    let listener = match UnixListener::bind(&control) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("bridge present: bind {}: {e}", control.display());
            running.store(false, Ordering::SeqCst);
            return;
        }
    };
    tracing::info!(
        "bridge present host listening {} pool {}",
        control.display(),
        pool_path.display()
    );

    for stream in listener.incoming() {
        if !running.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let pool_path = pool_path.clone();
        let running_child = Arc::clone(&running);
        thread::spawn(move || {
            let mut pool = match SharedPool::create_or_open(&pool_path, pool_size) {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("bridge present pool: {e}");
                    return;
                }
            };
            let reader = std::io::BufReader::new(stream);
            for line in reader.lines() {
                if !running_child.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                let Ok(msg) = ControlMessage::decode_line(line.as_bytes()) else {
                    continue;
                };
                match msg {
                    ControlMessage::Hello { version } if version == PROTOCOL_VERSION => {}
                    ControlMessage::SurfaceCommit(c) => {
                        let hint = PresentHint::from_commit(c);
                        if let Some(buf) = hint_to_cbuffer(&mut pool, hint) {
                            if let Ok(mut st) = state().lock() {
                                st.pending.push(buf);
                            }
                        }
                    }
                    ControlMessage::Goodbye => break,
                    _ => {}
                }
            }
        });
    }
    running.store(false, Ordering::SeqCst);
}

/// Start bridge control listener + pool reader for rootless present (idempotent).
pub fn bridge_present_start(control: &Path, pool: &Path, pool_size: u64) -> bool {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return false,
    };
    if st.running.load(Ordering::SeqCst) {
        return true;
    }
    st.pool_size = pool_size;
    let control_path = control.to_path_buf();
    let pool_path = pool.to_path_buf();
    let running = Arc::new(AtomicBool::new(true));
    st.running = Arc::clone(&running);
    st.host_thread = Some(thread::spawn(move || {
        host_loop(control_path, pool_path, pool_size, running);
    }));
    true
}

pub fn bridge_present_stop() {
    let mut st = match state().lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    st.running.store(false, Ordering::SeqCst);
    if let Some(h) = st.host_thread.take() {
        let _ = h.join();
    }
    st.pending.clear();
}

pub fn bridge_present_pop() -> Option<Box<CBufferData>> {
    let mut st = state().lock().ok()?;
    st.pending.pop().map(Box::new)
}

pub fn bridge_present_auto_start_from_env() {
    if std::env::var("WWN_BRIDGE_PRESENT").ok().as_deref() == Some("0") {
        return;
    }
    let control = std::env::var("WWN_BRIDGE_CONTROL")
        .unwrap_or_else(|_| "/tmp/wawona-bridge.sock".to_string());
    let pool = std::env::var("WWN_BRIDGE_POOL")
        .unwrap_or_else(|_| "/tmp/wawona-bridge.pool".to_string());
    let size = std::env::var("WWN_BRIDGE_POOL_BYTES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(wawona_bridge::DEFAULT_POOL_BYTES);
    let _ = bridge_present_start(Path::new(&control), Path::new(&pool), size);
}