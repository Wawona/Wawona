//! Hand-rolled Wayland tip compositor for tvOS / visionOS.
//!
//! Avoids `wayland-backend` (rustix `NOSIGNAL` / `CMSG_CLOEXEC` missing on
//! Apple TV / visionOS). Speaks enough wire protocol for a tiny SHM client
//! and exposes a C ABI for Metal present. Not product `WWNCore*`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Mutex;

const WL_DISPLAY_ID: u32 = 1;

#[derive(Clone, Default)]
pub struct TipFrame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pixels: Vec<u8>,
    pub generation: u64,
}

struct ClientState {
    stream: UnixStream,
    next_id: u32,
    objects: HashMap<u32, Obj>,
    // Pending SHM for CreateBuffer before map copy.
    pools: HashMap<u32, (RawFd, i32)>,
    surfaces: HashMap<u32, SurfaceBuf>,
}

#[derive(Clone)]
enum Obj {
    Display,
    Registry,
    Compositor,
    Shm,
    Seat,
    Output,
    XdgWmBase,
    Surface,
    ShmPool,
    Buffer {
        pixels: Vec<u8>,
        width: i32,
        height: i32,
        stride: i32,
    },
    XdgSurface {
        surface: u32,
    },
    XdgToplevel,
    Callback,
    Region,
    Pointer,
    Keyboard,
    Other,
}

#[derive(Clone, Default)]
struct SurfaceBuf {
    attach: Option<u32>,
}

struct TipServerInner {
    listener: UnixListener,
    clients: Vec<ClientState>,
    frame: TipFrame,
    output_w: u32,
    output_h: u32,
    socket_path: String,
}

pub struct TipServer {
    inner: Mutex<TipServerInner>,
}

impl TipServer {
    pub fn create(socket_name: &str, output_w: u32, output_h: u32) -> Result<Self, String> {
        // Prefer a short /tmp path: Darwin sun_path is 104 bytes and iOS-family
        // container tmp dirs exceed that.
        let runtime = {
            let short = format!("/tmp/wwn-tip-{}", std::process::id());
            let _ = std::fs::create_dir_all(&short);
            unsafe { std::env::set_var("XDG_RUNTIME_DIR", &short) };
            short
        };
        let socket_path = format!("{runtime}/{socket_name}");
        let _ = std::fs::remove_file(&socket_path);
        let listener = match UnixListener::bind(&socket_path) {
            Ok(l) => l,
            Err(e) => {
                // Present-only mode: no listening socket, inject_test_pattern still works.
                eprintln!("wwn_tip_create: bind {socket_path} failed ({e}); present-only");
                return Ok(Self {
                    inner: Mutex::new(TipServerInner {
                        listener: {
                            // Bind an ephemeral unreachable path under /tmp for structure.
                            let ghost = format!("/tmp/wwn-tip-ghost-{}", std::process::id());
                            let _ = std::fs::remove_file(&ghost);
                            UnixListener::bind(&ghost).map_err(|e2| format!("ghost bind: {e2}"))?
                        },
                        clients: Vec::new(),
                        frame: TipFrame::default(),
                        output_w: output_w.max(1),
                        output_h: output_h.max(1),
                        socket_path: String::new(),
                    }),
                });
            }
        };
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("nonblocking: {e}"))?;
        unsafe { std::env::set_var("WAYLAND_DISPLAY", socket_name) };
        Ok(Self {
            inner: Mutex::new(TipServerInner {
                listener,
                clients: Vec::new(),
                frame: TipFrame::default(),
                output_w: output_w.max(1),
                output_h: output_h.max(1),
                socket_path,
            }),
        })
    }

    pub fn dispatch(&self) -> Result<(), String> {
        let mut g = self.inner.lock().map_err(|e| e.to_string())?;
        loop {
            match g.listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(true);
                    let mut objects = HashMap::new();
                    objects.insert(WL_DISPLAY_ID, Obj::Display);
                    g.clients.push(ClientState {
                        stream,
                        next_id: 2,
                        objects,
                        pools: HashMap::new(),
                        surfaces: HashMap::new(),
                    });
                    // Advertise globals after accept.
                    let idx = g.clients.len() - 1;
                    advertise_globals(&mut g.clients[idx])?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(format!("accept: {e}")),
            }
        }
        let output_w = g.output_w;
        let output_h = g.output_h;
        let mut i = 0;
        while i < g.clients.len() {
            let mut frame_update: Option<TipFrame> = None;
            let result = {
                let client = &mut g.clients[i];
                process_client(client, &mut frame_update, output_w, output_h)
            };
            if let Some(updated) = frame_update {
                g.frame = updated;
            }
            match result {
                Ok(true) => i += 1,
                Ok(false) | Err(_) => {
                    g.clients.remove(i);
                }
            }
        }
        Ok(())
    }

    pub fn take_frame(&self) -> TipFrame {
        self.inner
            .lock()
            .map(|g| g.frame.clone())
            .unwrap_or_default()
    }

    pub fn set_output_size(&self, w: u32, h: u32) {
        if let Ok(mut g) = self.inner.lock() {
            g.output_w = w.max(1);
            g.output_h = h.max(1);
        }
    }

    pub fn inject_test_pattern(&self, width: u32, height: u32) {
        if let Ok(mut g) = self.inner.lock() {
            g.frame = make_test_pattern(width, height, g.frame.generation.wrapping_add(1));
        }
    }
}

fn make_test_pattern(width: u32, height: u32, generation: u64) -> TipFrame {
    let stride = width.saturating_mul(4);
    let mut pixels = vec![0u8; (stride as usize).saturating_mul(height as usize)];
    for y in 0..height {
        for x in 0..width {
            let i = (y * stride + x * 4) as usize;
            let checker = ((x / 40) ^ (y / 40)) & 1;
            if x < 40 && y < 40 {
                pixels[i] = 0x20;
                pixels[i + 1] = 0x20;
                pixels[i + 2] = 0xE0;
                pixels[i + 3] = 0xFF;
            } else if checker == 1 {
                pixels[i] = 0xC0;
                pixels[i + 1] = 0xA0;
                pixels[i + 2] = 0x20;
                pixels[i + 3] = 0xFF;
            } else {
                pixels[i] = 0x40;
                pixels[i + 1] = 0x30;
                pixels[i + 2] = 0x10;
                pixels[i + 3] = 0xFF;
            }
        }
    }
    TipFrame {
        width,
        height,
        stride,
        pixels,
        generation,
    }
}

fn advertise_globals(client: &mut ClientState) -> Result<(), String> {
    // wl_registry is created by the client via get_registry. Until then we wait.
    let _ = client;
    Ok(())
}

fn send_event(
    stream: &mut UnixStream,
    object: u32,
    opcode: u16,
    body: &[u32],
) -> Result<(), String> {
    let size = ((2 + body.len()) * 4) as u32;
    let header = [object, (size << 16) | opcode as u32];
    stream
        .write_all(bytemuck_u32(&header))
        .and_then(|_| {
            if body.is_empty() {
                Ok(())
            } else {
                stream.write_all(bytemuck_u32(body))
            }
        })
        .map_err(|e| format!("send: {e}"))
}

fn send_event_str(
    stream: &mut UnixStream,
    object: u32,
    opcode: u16,
    prefix: &[u32],
    s: &str,
    suffix: &[u32],
) -> Result<(), String> {
    let bytes = s.as_bytes();
    let len = bytes.len() + 1;
    let padded = (len + 3) & !3;
    let size = ((2 + prefix.len() + 1 + padded / 4 + suffix.len()) * 4) as u32;
    let header = [object, (size << 16) | opcode as u32];
    stream
        .write_all(bytemuck_u32(&header))
        .map_err(|e| e.to_string())?;
    if !prefix.is_empty() {
        stream
            .write_all(bytemuck_u32(prefix))
            .map_err(|e| e.to_string())?;
    }
    let len_word = [len as u32];
    stream
        .write_all(bytemuck_u32(&len_word))
        .map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; padded];
    buf[..bytes.len()].copy_from_slice(bytes);
    stream.write_all(&buf).map_err(|e| e.to_string())?;
    if !suffix.is_empty() {
        stream
            .write_all(bytemuck_u32(suffix))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn bytemuck_u32(words: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(words.as_ptr() as *const u8, words.len() * 4) }
}

fn process_client(
    client: &mut ClientState,
    frame_update: &mut Option<TipFrame>,
    output_w: u32,
    output_h: u32,
) -> Result<bool, String> {
    let mut buf = [0u8; 4096];
    let n = match client.stream.read(&mut buf) {
        Ok(0) => return Ok(false),
        Ok(n) => n,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(true),
        Err(_) => return Ok(false),
    };
    let mut off = 0;
    while off + 8 <= n {
        let id = u32::from_ne_bytes(buf[off..off + 4].try_into().unwrap());
        let word1 = u32::from_ne_bytes(buf[off + 4..off + 8].try_into().unwrap());
        let size = (word1 >> 16) as usize;
        let opcode = (word1 & 0xffff) as u16;
        if size < 8 || off + size > n {
            break;
        }
        let body = &buf[off + 8..off + size];
        handle_request(client, frame_update, output_w, output_h, id, opcode, body)?;
        off += size;
    }
    Ok(true)
}

fn read_u32(body: &[u8], at: usize) -> Option<u32> {
    body.get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_ne_bytes)
}

fn handle_request(
    client: &mut ClientState,
    frame_update: &mut Option<TipFrame>,
    output_w: u32,
    output_h: u32,
    id: u32,
    opcode: u16,
    body: &[u8],
) -> Result<(), String> {
    let kind = client.objects.get(&id).cloned().unwrap_or(Obj::Other);
    match kind {
        Obj::Display => match opcode {
            1 => {
                // get_registry(new_id)
                let new_id = read_u32(body, 0).ok_or("registry id")?;
                client.objects.insert(new_id, Obj::Registry);
                // Emit globals: name, interface, version
                send_global(&mut client.stream, new_id, 1, "wl_compositor", 4)?;
                send_global(&mut client.stream, new_id, 2, "wl_shm", 1)?;
                send_global(&mut client.stream, new_id, 3, "wl_seat", 8)?;
                send_global(&mut client.stream, new_id, 4, "wl_output", 3)?;
                send_global(&mut client.stream, new_id, 5, "xdg_wm_base", 4)?;
            }
            0 => {
                // sync(callback)
                let cb = read_u32(body, 0).ok_or("callback")?;
                client.objects.insert(cb, Obj::Callback);
                send_event(&mut client.stream, cb, 0, &[1])?; // done(serial)
            }
            _ => {}
        },
        Obj::Registry => {
            if opcode == 0 {
                // bind(name, interface, version, id) — parse id at end.
                // layout: name:u32, interface:string, version:u32, id:u32
                let name = read_u32(body, 0).unwrap_or(0);
                let (iface, after) = parse_string(body, 4).unwrap_or(("", body.len()));
                let _version = read_u32(body, after).unwrap_or(1);
                let new_id = read_u32(body, after + 4).unwrap_or(0);
                let obj = match (name, iface) {
                    (1, _) | (_, "wl_compositor") => Obj::Compositor,
                    (2, _) | (_, "wl_shm") => Obj::Shm,
                    (3, _) | (_, "wl_seat") => Obj::Seat,
                    (4, _) | (_, "wl_output") => Obj::Output,
                    (5, _) | (_, "xdg_wm_base") => Obj::XdgWmBase,
                    _ => Obj::Other,
                };
                client.objects.insert(new_id, obj.clone());
                if matches!(obj, Obj::Shm) {
                    // format events
                    send_event(&mut client.stream, new_id, 0, &[0])?; // argb8888
                    send_event(&mut client.stream, new_id, 0, &[1])?; // xrgb8888
                }
                if matches!(obj, Obj::Seat) {
                    send_event(&mut client.stream, new_id, 0, &[3])?; // pointer|keyboard
                }
                if matches!(obj, Obj::Output) {
                    // geometry + mode + done (simplified)
                    send_event(
                        &mut client.stream,
                        new_id,
                        1, // mode
                        &[
                            0x3, // current|preferred
                            output_w as i32 as u32,
                            output_h as i32 as u32,
                            60_000,
                        ],
                    )?;
                    send_event(&mut client.stream, new_id, 2, &[])?; // done
                }
            }
        }
        Obj::Compositor => match opcode {
            0 => {
                let sid = read_u32(body, 0).ok_or("surface")?;
                client.objects.insert(sid, Obj::Surface);
                client.surfaces.insert(sid, SurfaceBuf::default());
            }
            1 => {
                let rid = read_u32(body, 0).unwrap_or(0);
                client.objects.insert(rid, Obj::Region);
            }
            _ => {}
        },
        Obj::Shm => {
            if opcode == 0 {
                // create_pool(id, fd, size) — fd via SCM_RIGHTS is not parsed from
                // this byte buffer. Tip clients that need real SHM should use
                // wwn_tip_inject_test_pattern or the product WWNCore path.
                let pid = read_u32(body, 0).unwrap_or(0);
                let size = read_u32(body, 4).unwrap_or(0) as i32;
                client.objects.insert(pid, Obj::ShmPool);
                client.pools.insert(pid, (-1, size));
            }
        }
        Obj::ShmPool => {
            if opcode == 0 {
                // create_buffer(id, offset, width, height, stride, format)
                let bid = read_u32(body, 0).unwrap_or(0);
                let _offset = read_u32(body, 4).unwrap_or(0) as i32;
                let width = read_u32(body, 8).unwrap_or(0) as i32;
                let height = read_u32(body, 12).unwrap_or(0) as i32;
                let stride = read_u32(body, 16).unwrap_or(0) as i32;
                let nbytes = stride.saturating_mul(height).max(0) as usize;
                // Without the pool fd we synthesize the tip checker so present
                // still lights up when a client completes the handshake.
                let pattern = make_test_pattern(width.max(1) as u32, height.max(1) as u32, 0);
                let mut pixels = pattern.pixels;
                pixels.truncate(nbytes.max(pixels.len()));
                if pixels.len() < nbytes {
                    pixels.resize(nbytes, 0);
                }
                client.objects.insert(
                    bid,
                    Obj::Buffer {
                        pixels,
                        width,
                        height,
                        stride,
                    },
                );
            }
        }
        Obj::Surface => match opcode {
            1 => {
                // attach(buffer, x, y)
                let buffer = read_u32(body, 0).unwrap_or(0);
                if let Some(surf) = client.surfaces.get_mut(&id) {
                    surf.attach = if buffer == 0 { None } else { Some(buffer) };
                }
            }
            6 => {
                // commit
                if let Some(surf) = client.surfaces.get(&id).cloned() {
                    if let Some(bid) = surf.attach {
                        if let Some(Obj::Buffer {
                            pixels,
                            width,
                            height,
                            stride,
                        }) = client.objects.get(&bid).cloned()
                        {
                            let generation = frame_update
                                .as_ref()
                                .map(|f| f.generation.wrapping_add(1))
                                .unwrap_or(1);
                            *frame_update = Some(TipFrame {
                                width: width.max(0) as u32,
                                height: height.max(0) as u32,
                                stride: stride.max(0) as u32,
                                pixels,
                                generation,
                            });
                            // release buffer
                            send_event(&mut client.stream, bid, 0, &[])?;
                        }
                    }
                }
            }
            3 => {
                // frame(callback)
                let cb = read_u32(body, 0).unwrap_or(0);
                client.objects.insert(cb, Obj::Callback);
                let t = (std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
                    & 0xffff_ffff) as u32;
                send_event(&mut client.stream, cb, 0, &[t])?;
            }
            _ => {}
        },
        Obj::XdgWmBase => {
            if opcode == 2 {
                // get_xdg_surface(id, surface)
                let xid = read_u32(body, 0).unwrap_or(0);
                let surface = read_u32(body, 4).unwrap_or(0);
                client.objects.insert(xid, Obj::XdgSurface { surface });
                send_event(&mut client.stream, xid, 0, &[1])?; // configure
            }
        }
        Obj::XdgSurface { .. } => {
            if opcode == 1 {
                // get_toplevel(id)
                let tid = read_u32(body, 0).unwrap_or(0);
                client.objects.insert(tid, Obj::XdgToplevel);
                send_event(
                    &mut client.stream,
                    tid,
                    0,
                    &[output_w as i32 as u32, output_h as i32 as u32, 0],
                )?;
                // xdg_surface.configure again
                send_event(&mut client.stream, id, 0, &[2])?;
            }
        }
        Obj::Seat => match opcode {
            0 => {
                let pid = read_u32(body, 0).unwrap_or(0);
                client.objects.insert(pid, Obj::Pointer);
            }
            1 => {
                let kid = read_u32(body, 0).unwrap_or(0);
                client.objects.insert(kid, Obj::Keyboard);
            }
            _ => {}
        },
        _ => {}
    }
    Ok(())
}

fn send_global(
    stream: &mut UnixStream,
    registry: u32,
    name: u32,
    iface: &str,
    version: u32,
) -> Result<(), String> {
    // wl_registry.global(name, interface, version) opcode 0
    send_event_str(stream, registry, 0, &[name], iface, &[version])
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

// Silence unused OwnedFd helpers kept for a follow-up SCM_RIGHTS path.
#[allow(dead_code)]
fn take_fd(fd: RawFd) -> OwnedFd {
    unsafe { OwnedFd::from_raw_fd(fd) }
}

#[allow(dead_code)]
fn leak_fd(fd: OwnedFd) -> RawFd {
    fd.into_raw_fd()
}

// --- C ABI -------------------------------------------------------------------

#[repr(C)]
pub struct WwnTipFrame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub generation: u64,
    pub pixels: *const u8,
    pub size: usize,
}

pub struct CHandle {
    server: TipServer,
    last: TipFrame,
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_create(
    socket_name: *const libc::c_char,
    output_w: u32,
    output_h: u32,
) -> *mut CHandle {
    if socket_name.is_null() {
        return std::ptr::null_mut();
    }
    let name = std::ffi::CStr::from_ptr(socket_name).to_string_lossy();
    match TipServer::create(&name, output_w, output_h) {
        Ok(server) => Box::into_raw(Box::new(CHandle {
            server,
            last: TipFrame::default(),
        })),
        Err(e) => {
            eprintln!("wwn_tip_create: {e}");
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_dispatch(handle: *mut CHandle) -> i32 {
    if handle.is_null() {
        return 0;
    }
    match (*handle).server.dispatch() {
        Ok(()) => 1,
        Err(_) => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_set_output_size(handle: *mut CHandle, w: u32, h: u32) {
    if !handle.is_null() {
        (*handle).server.set_output_size(w, h);
    }
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_copy_frame(handle: *mut CHandle, out: *mut WwnTipFrame) -> i32 {
    if handle.is_null() || out.is_null() {
        return 0;
    }
    let frame = (*handle).server.take_frame();
    if frame.generation == 0 || frame.pixels.is_empty() {
        return 0;
    }
    (*handle).last = frame.clone();
    (*out).width = frame.width;
    (*out).height = frame.height;
    (*out).stride = frame.stride;
    (*out).generation = frame.generation;
    (*out).pixels = (*handle).last.pixels.as_ptr();
    (*out).size = (*handle).last.pixels.len();
    1
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_destroy(handle: *mut CHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_inject_test_pattern(
    handle: *mut CHandle,
    width: u32,
    height: u32,
) -> i32 {
    if handle.is_null() || width == 0 || height == 0 {
        return 0;
    }
    (*handle).server.inject_test_pattern(width, height);
    1
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_socket_path(handle: *mut CHandle) -> *mut libc::c_char {
    if handle.is_null() {
        return std::ptr::null_mut();
    }
    let path = (*handle)
        .server
        .inner
        .lock()
        .map(|g| g.socket_path.clone())
        .unwrap_or_default();
    let c = std::ffi::CString::new(path).unwrap_or_default();
    c.into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn wwn_tip_string_free(s: *mut libc::c_char) {
    if !s.is_null() {
        drop(std::ffi::CString::from_raw(s));
    }
}
