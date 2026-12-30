//! In-process Wayland SHM client that paints a distinctive magenta + white-X buffer.
//! Proves tip present shows real client pixels, not the host checker fallback.

use crate::ancillary::send_with_fds;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, IntoRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

const WIDTH: i32 = 320;
const HEIGHT: i32 = 240;
const STRIDE: i32 = WIDTH * 4;

/// Connect to the tip socket and commit one SHM frame with a unique pattern.
pub fn run_demo_client(socket_path: &str) -> Result<(), String> {
    if socket_path.is_empty() || !Path::new(socket_path).exists() {
        return Err(format!("demo client: missing socket {socket_path}"));
    }
    let mut stream = UnixStream::connect(socket_path).map_err(|e| format!("connect: {e}"))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(500)));

    let mut next_id = 2u32;
    let mut alloc = || {
        let id = next_id;
        next_id += 1;
        id
    };

    let registry = alloc();
    send_req(&mut stream, 1, 1, &u32_bytes(&[registry]))?; // get_registry
    let sync_cb = alloc();
    send_req(&mut stream, 1, 0, &u32_bytes(&[sync_cb]))?; // sync

    let mut compositor = 0u32;
    let mut shm = 0u32;
    let mut xdg_wm = 0u32;
    let mut rx = Vec::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut synced = false;
    while !synced && std::time::Instant::now() < deadline {
        pump(&mut stream, &mut rx)?;
        while let Some((oid, opcode, body)) = pop_msg(&mut rx) {
            if oid == registry && opcode == 0 {
                // global(name, interface, version)
                let name = read_u32(&body, 0).unwrap_or(0);
                if let Some((iface, off)) = parse_string(&body, 4) {
                    let _ver = read_u32(&body, off).unwrap_or(1);
                    match iface {
                        "wl_compositor" => {
                            compositor = alloc();
                            send_bind(&mut stream, registry, name, iface, 4, compositor)?;
                        }
                        "wl_shm" => {
                            shm = alloc();
                            send_bind(&mut stream, registry, name, iface, 1, shm)?;
                        }
                        "xdg_wm_base" => {
                            xdg_wm = alloc();
                            send_bind(&mut stream, registry, name, iface, 4, xdg_wm)?;
                        }
                        _ => {}
                    }
                }
            } else if oid == sync_cb && opcode == 0 {
                synced = true;
            }
        }
    }
    if compositor == 0 || shm == 0 {
        return Err("demo client: missing compositor/shm globals".into());
    }

    let surface = alloc();
    send_req(&mut stream, compositor, 0, &u32_bytes(&[surface]))?;

    let mut xdg_surface = 0u32;
    let mut toplevel = 0u32;
    if xdg_wm != 0 {
        xdg_surface = alloc();
        send_req(&mut stream, xdg_wm, 2, &u32_bytes(&[xdg_surface, surface]))?;
        // Wait for configure briefly.
        let cfg_deadline = std::time::Instant::now() + std::time::Duration::from_millis(800);
        while std::time::Instant::now() < cfg_deadline {
            pump(&mut stream, &mut rx)?;
            while let Some((oid, opcode, body)) = pop_msg(&mut rx) {
                if oid == xdg_surface && opcode == 0 {
                    // configure(serial) -> ack
                    let serial = read_u32(&body, 0).unwrap_or(1);
                    send_req(&mut stream, xdg_surface, 4, &u32_bytes(&[serial]))?; // ack_configure
                    if toplevel == 0 {
                        toplevel = alloc();
                        send_req(&mut stream, xdg_surface, 1, &u32_bytes(&[toplevel]))?;
                    }
                }
            }
            if toplevel != 0 {
                break;
            }
        }
        if toplevel == 0 {
            toplevel = alloc();
            send_req(&mut stream, xdg_surface, 1, &u32_bytes(&[toplevel]))?;
        }
    }

    let pool_bytes = (STRIDE * HEIGHT) as usize;
    let (pool_fd, path) = make_shm_fd(pool_bytes)?;
    paint_magenta_x(pool_fd, pool_bytes)?;

    let pool = alloc();
    // create_pool(id, fd, size) with SCM_RIGHTS
    let mut payload = Vec::new();
    payload.extend_from_slice(&u32_bytes(&[pool]));
    // fd is ancillary; wire body continues with size
    payload.extend_from_slice(&i32_bytes(&[pool_bytes as i32]));
    let header = wayland_header(shm, 0, 8 + payload.len());
    let mut msg = Vec::new();
    msg.extend_from_slice(&header);
    msg.extend_from_slice(&payload);
    send_with_fds(&stream, &msg, &[pool_fd]).map_err(|e| format!("create_pool send: {e}"))?;
    // We still own a dup for painting already done; close our copy after send.
    unsafe {
        libc::close(pool_fd);
    }
    let _ = std::fs::remove_file(&path);

    let buffer = alloc();
    // create_buffer(id, offset, width, height, stride, format=0 argb8888)
    send_req(
        &mut stream,
        pool,
        0,
        &u32_bytes(&[buffer, 0, WIDTH as u32, HEIGHT as u32, STRIDE as u32, 0]),
    )?;

    // attach(buffer, 0, 0) + damage + commit
    send_req(&mut stream, surface, 1, &u32_bytes(&[buffer, 0, 0]))?;
    send_req(
        &mut stream,
        surface,
        2, // damage
        &u32_bytes(&[0, 0, WIDTH as u32, HEIGHT as u32]),
    )?;
    let frame_cb = alloc();
    send_req(&mut stream, surface, 3, &u32_bytes(&[frame_cb]))?; // frame
    send_req(&mut stream, surface, 6, &[])?; // commit

    // Drain briefly so the compositor processes attach/commit.
    let drain = std::time::Instant::now() + std::time::Duration::from_millis(500);
    while std::time::Instant::now() < drain {
        let _ = pump(&mut stream, &mut rx);
        while pop_msg(&mut rx).is_some() {}
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    eprintln!(
        "wwn_tip demo_client: committed magenta-X SHM {}x{} via {socket_path}",
        WIDTH, HEIGHT
    );
    Ok(())
}

fn make_shm_fd(size: usize) -> Result<(RawFd, String), String> {
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let path = format!(
        "{runtime}/wwn-tip-demo-{}-{}.shm",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map_err(|e| format!("shm file: {e}"))?;
    file.set_len(size as u64)
        .map_err(|e| format!("truncate: {e}"))?;
    let fd = file.into_raw_fd();
    Ok((fd, path))
}

fn paint_magenta_x(fd: RawFd, size: usize) -> Result<(), String> {
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    if ptr == libc::MAP_FAILED {
        return Err(format!("mmap paint: {}", std::io::Error::last_os_error()));
    }
    let pixels = unsafe { std::slice::from_raw_parts_mut(ptr as *mut u8, size) };
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let i = (y * STRIDE + x * 4) as usize;
            // BGRA: magenta base (#FF00AA-ish) with white X diagonals.
            let on_diag = (x - y).abs() < 6 || (x + y - WIDTH).abs() < 6;
            if on_diag {
                pixels[i] = 0xFF;
                pixels[i + 1] = 0xFF;
                pixels[i + 2] = 0xFF;
                pixels[i + 3] = 0xFF;
            } else {
                pixels[i] = 0xAA; // B
                pixels[i + 1] = 0x00; // G
                pixels[i + 2] = 0xFF; // R
                pixels[i + 3] = 0xFF;
            }
        }
    }
    unsafe {
        libc::munmap(ptr, size);
    }
    Ok(())
}

fn send_bind(
    stream: &mut UnixStream,
    registry: u32,
    name: u32,
    iface: &str,
    version: u32,
    new_id: u32,
) -> Result<(), String> {
    // bind(name, interface, version, id)
    let mut body = Vec::new();
    body.extend_from_slice(&u32_bytes(&[name]));
    body.extend_from_slice(&pack_string(iface));
    body.extend_from_slice(&u32_bytes(&[version, new_id]));
    send_req(stream, registry, 0, &body)
}

fn send_req(stream: &mut UnixStream, object: u32, opcode: u16, body: &[u8]) -> Result<(), String> {
    let header = wayland_header(object, opcode, 8 + body.len());
    stream
        .write_all(&header)
        .and_then(|_| {
            if body.is_empty() {
                Ok(())
            } else {
                stream.write_all(body)
            }
        })
        .map_err(|e| format!("send_req: {e}"))
}

fn wayland_header(object: u32, opcode: u16, size: usize) -> [u8; 8] {
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&object.to_ne_bytes());
    let word1 = ((size as u32) << 16) | opcode as u32;
    out[4..].copy_from_slice(&word1.to_ne_bytes());
    out
}

fn u32_bytes(words: &[u32]) -> Vec<u8> {
    let mut v = Vec::with_capacity(words.len() * 4);
    for w in words {
        v.extend_from_slice(&w.to_ne_bytes());
    }
    v
}

fn i32_bytes(words: &[i32]) -> Vec<u8> {
    let mut v = Vec::with_capacity(words.len() * 4);
    for w in words {
        v.extend_from_slice(&w.to_ne_bytes());
    }
    v
}

fn pack_string(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let len = bytes.len() + 1;
    let padded = (len + 3) & !3;
    let mut out = vec![0u8; 4 + padded];
    out[0..4].copy_from_slice(&(len as u32).to_ne_bytes());
    out[4..4 + bytes.len()].copy_from_slice(bytes);
    out
}

fn pump(stream: &mut UnixStream, rx: &mut Vec<u8>) -> Result<(), String> {
    let mut buf = [0u8; 4096];
    match stream.read(&mut buf) {
        Ok(0) => Ok(()),
        Ok(n) => {
            rx.extend_from_slice(&buf[..n]);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(()),
        Err(e) => Err(format!("pump: {e}")),
    }
}

fn pop_msg(rx: &mut Vec<u8>) -> Option<(u32, u16, Vec<u8>)> {
    if rx.len() < 8 {
        return None;
    }
    let id = u32::from_ne_bytes(rx[0..4].try_into().ok()?);
    let word1 = u32::from_ne_bytes(rx[4..8].try_into().ok()?);
    let size = (word1 >> 16) as usize;
    let opcode = (word1 & 0xffff) as u16;
    if size < 8 || rx.len() < size {
        return None;
    }
    let body = rx[8..size].to_vec();
    rx.drain(..size);
    Some((id, opcode, body))
}

fn read_u32(body: &[u8], at: usize) -> Option<u32> {
    body.get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_ne_bytes)
}

fn parse_string(body: &[u8], at: usize) -> Option<(&str, usize)> {
    let len = read_u32(body, at)? as usize;
    let start = at + 4;
    let padded = (len + 3) & !3;
    let end = start + padded;
    if end > body.len() || len == 0 {
        return None;
    }
    let s = std::str::from_utf8(&body[start..start + len - 1]).ok()?;
    Some((s, end))
}

#[allow(dead_code)]
fn _as_raw(fd: impl AsRawFd) -> RawFd {
    fd.as_raw_fd()
}
