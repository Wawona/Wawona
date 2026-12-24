//! Guest control loop. Same JSON commits the macOS rootless presenter consumes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use wawona_bridge::{BufferKind, ControlMessage, PresentHint, SharedPool, PROTOCOL_VERSION};

use crate::frame::{HostEvent, ShmFrame};
use crate::ipc::{self, Listener};

pub struct BridgeHost {
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl BridgeHost {
    pub fn spawn(
        control: PathBuf,
        pool: PathBuf,
        pool_size: u64,
        frames: Sender<HostEvent>,
    ) -> Result<Self, String> {
        let running = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&running);
        let thread = thread::Builder::new()
            .name("wawona-bridge".into())
            .spawn(move || {
                if let Err(err) = serve(&control, &pool, pool_size, &flag, frames) {
                    eprintln!("wawona-windows-host: bridge stopped: {err}");
                }
            })
            .map_err(|err| err.to_string())?;
        Ok(Self {
            running,
            thread: Some(thread),
        })
    }
}

impl Drop for BridgeHost {
    fn drop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(
    control: &Path,
    pool: &Path,
    pool_size: u64,
    running: &AtomicBool,
    frames: Sender<HostEvent>,
) -> Result<(), String> {
    let listener =
        Listener::bind(control).map_err(|err| format!("bind {}: {err}", control.display()))?;
    eprintln!(
        "[wawona-windows-host] bridge {} pool {}",
        listener.path().display(),
        pool.display()
    );
    while running.load(Ordering::SeqCst) {
        let Some(mut stream) = listener.accept().map_err(|err| err.to_string())? else {
            continue;
        };
        let pool = pool.to_path_buf();
        let frames = frames.clone();
        let running_child = Arc::new(AtomicBool::new(true));
        thread::spawn(move || {
            if let Err(err) = handle_client(&mut stream, &pool, pool_size, &frames) {
                eprintln!("wawona-windows-host: guest closed: {err}");
            }
            running_child.store(false, Ordering::SeqCst);
        });
    }
    Ok(())
}

fn handle_client(
    stream: &mut socket2::Socket,
    pool_path: &Path,
    pool_size: u64,
    frames: &Sender<HostEvent>,
) -> Result<(), String> {
    let mut pool =
        SharedPool::create_or_open(pool_path, pool_size).map_err(|err| err.to_string())?;
    let mut carry = Vec::new();
    loop {
        let Some(line) = ipc::read_line(stream, &mut carry).map_err(|err| err.to_string())? else {
            return Ok(());
        };
        if line.is_empty() {
            continue;
        }
        let msg = ControlMessage::decode_line(&line).map_err(|err| err.to_string())?;
        match msg {
            ControlMessage::Hello { version } if version == PROTOCOL_VERSION => {}
            ControlMessage::Hello { version } => {
                return Err(format!("protocol {version}, want {PROTOCOL_VERSION}"));
            }
            ControlMessage::SurfaceCommit(commit) => {
                let hint = PresentHint::from_commit(commit);
                if let Some(frame) = frame_from_pool(&mut pool, hint)? {
                    let _ = frames.send(HostEvent::Frame(frame));
                }
            }
            ControlMessage::Goodbye => return Ok(()),
            ControlMessage::Ping => {}
        }
    }
}

fn frame_from_pool(pool: &mut SharedPool, hint: PresentHint) -> Result<Option<ShmFrame>, String> {
    if hint.kind != BufferKind::ShmArgb8888 {
        eprintln!(
            "[wawona-windows-host] skip surface {} kind {:?} (SHM only on this host)",
            hint.surface_id, hint.kind
        );
        return Ok(None);
    }
    if hint.width == 0 || hint.height == 0 || hint.stride < hint.width.saturating_mul(4) {
        return Ok(None);
    }
    let bytes = u64::from(hint.stride) * u64::from(hint.height);
    let pixels = pool
        .read_shm_region(hint.pool_offset, bytes)
        .map_err(|err| err.to_string())?;
    Ok(Some(ShmFrame {
        surface_id: hint.surface_id,
        title: format!("surface {}", hint.surface_id),
        width: hint.width,
        height: hint.height,
        stride: hint.stride,
        frame_seq: hint.frame_seq,
        pixels,
        damage: Vec::new(),
    }))
}
