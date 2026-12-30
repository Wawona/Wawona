//! macOS bridge pool → compositor-present queue (host-Wayland).
//!
//! Background thread accepts `wawona-bridge` control commits, copies SHM from
//! the shared pool, and enqueues `CBufferData` for Swift rootless Metal present.

#![cfg(target_os = "macos")]

use std::fs;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use wawona_portable_io::UnixListener;

use wawona_bridge::{BufferKind, ControlMessage, PresentHint, SharedPool, PROTOCOL_VERSION};

use super::c_api::CBufferData;

/// Pixel ownership stays in `Vec<u8>` until Swift pops; `CBufferData` is built on the pop path.
struct PendingFrame {
    window_id: u64,
    surface_id: u32,
    buffer_id: u64,
    width: u32,
    height: u32,
    stride: u32,
    pixels: Vec<u8>,
}

struct BridgePresentState {
    pool_size: u64,
    pending: Vec<PendingFrame>,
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

fn hint_to_pending(pool: &mut SharedPool, hint: PresentHint) -> Option<PendingFrame> {
    let byte_len = u64::from(hint.stride) * u64::from(hint.height);
    let pixels = match hint.kind {
        BufferKind::ShmArgb8888 => pool.read_shm_region(hint.pool_offset, byte_len).ok()?,
        BufferKind::IoSurfaceId | BufferKind::RemotedVulkan => return None,
    };
    Some(PendingFrame {
        window_id: hint.surface_id,
        surface_id: hint.surface_id as u32,
        buffer_id: hint.frame_seq,
        width: hint.width,
        height: hint.height,
        stride: hint.stride,
        pixels,
    })
}

fn touch_rootless_probe(frame_seq: u64) {
    let Ok(path) = std::env::var("WWN_ROOTLESS_PROBE") else {
        return;
    };
    let body = format!("frame_seq={frame_seq}\nmax_seq={frame_seq}\n");
    let _ = fs::write(path, body);
}

fn pending_to_cbuffer(frame: PendingFrame) -> CBufferData {
    let PendingFrame {
        window_id,
        surface_id,
        buffer_id,
        width,
        height,
        stride,
        mut pixels,
    } = frame;
    let size = pixels.len();
    let capacity = pixels.capacity();
    let ptr = pixels.as_mut_ptr();
    std::mem::forget(pixels);
    CBufferData {
        window_id,
        surface_id,
        buffer_id,
        width,
        height,
        stride,
        format: 0,
        pixels: ptr,
        size,
        capacity,
        iosurface_id: 0,
        cpu_y_flip: 0,
        _pad_present: [0; 3],
        top_origin_row_reverse: 0,
        _pad_scale: [0; 3],
        buffer_scale: 1,
        content_seq: 0,
    }
}

fn host_loop(control: PathBuf, pool_path: PathBuf, pool_size: u64, running: Arc<AtomicBool>) {
    let _ = std::fs::remove_file(&control);
    let listener = match UnixListener::bind(&control) {
        Ok(l) => l,
        Err(e) => {
            crate::wlog!(
                crate::util::logging::FFI,
                "bridge present: bind {} failed: {e}",
                control.display()
            );
            running.store(false, Ordering::SeqCst);
            return;
        }
    };
    crate::wlog!(
        crate::util::logging::FFI,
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
                        let seq = hint.frame_seq;
                        if let Some(buf) = hint_to_pending(&mut pool, hint) {
                            touch_rootless_probe(seq);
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
    crate::wlog!(
        crate::util::logging::FFI,
        "bridge present listener spawning on {}",
        control.display()
    );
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
    st.pending.pop().map(|f| Box::new(pending_to_cbuffer(f)))
}

pub fn bridge_present_auto_start_from_env() {
    if std::env::var("WWN_BRIDGE_PRESENT").ok().as_deref() == Some("0") {
        return;
    }
    let control = std::env::var("WWN_BRIDGE_CONTROL")
        .unwrap_or_else(|_| "/tmp/wawona-bridge.sock".to_string());
    let pool =
        std::env::var("WWN_BRIDGE_POOL").unwrap_or_else(|_| "/tmp/wawona-bridge.pool".to_string());
    let size = std::env::var("WWN_BRIDGE_POOL_BYTES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(wawona_bridge::DEFAULT_POOL_BYTES);
    let _ = bridge_present_start(Path::new(&control), Path::new(&pool), size);
}
