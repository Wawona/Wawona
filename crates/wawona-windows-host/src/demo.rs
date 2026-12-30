//! In-process guest. Writes SHM into the shared pool and commits over AF_UNIX,
//! the same path a Linux guest agent uses.

use std::path::Path;
use std::thread;
use std::time::Duration;

use wawona_bridge::{BufferKind, ControlMessage, SharedPool, SurfaceCommit, PROTOCOL_VERSION};

use crate::frame::paint_demo;
use crate::ipc;

pub fn spawn(control: &Path, pool_path: &Path, pool_size: u64) {
    let control = control.to_path_buf();
    let pool_path = pool_path.to_path_buf();
    thread::Builder::new()
        .name("wawona-demo-guest".into())
        .spawn(move || {
            if let Err(err) = run(&control, &pool_path, pool_size) {
                eprintln!("wawona-windows-host: demo guest: {err}");
            }
        })
        .ok();
}

fn run(control: &Path, pool_path: &Path, pool_size: u64) -> Result<(), String> {
    let mut pool = SharedPool::create_or_open(pool_path, pool_size).map_err(|err| err.to_string())?;
    let mut stream = None;
    for _ in 0..50 {
        match ipc::connect(control) {
            Ok(sock) => {
                stream = Some(sock);
                break;
            }
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut stream = stream.ok_or("demo guest could not connect to the bridge")?;
    let hello = ControlMessage::Hello {
        version: PROTOCOL_VERSION,
    }
    .encode_line()
    .map_err(|err| err.to_string())?;
    ipc::write_all(&mut stream, &hello).map_err(|err| err.to_string())?;

    // Two toplevels, like macOS rootless: one prefers the GPU window, one the CPU window.
    for seq in 1u64.. {
        for surface in [1u64, 2] {
            let frame = paint_demo(surface, seq, 640, 400);
            let offset = if surface == 1 { 0 } else { frame.byte_len() as u64 };
            pool.write_at(offset, &frame.pixels)
                .map_err(|err| err.to_string())?;
            let commit = ControlMessage::SurfaceCommit(SurfaceCommit {
                surface_id: surface,
                width: frame.width,
                height: frame.height,
                stride: frame.stride,
                pool_offset: offset,
                kind: BufferKind::ShmArgb8888,
                frame_seq: seq,
            })
            .encode_line()
            .map_err(|err| err.to_string())?;
            if ipc::write_all(&mut stream, &commit).is_err() {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(33));
    }
    #[allow(unreachable_code)]
    Ok(())
}
