//! Minimal Wayland display for the Windows host.
//!
//! `wayland-sys` does not build on Windows, so this speaks the wire protocol
//! directly: registry, compositor, shm, xdg-shell, and wl_shm commits.
//! Windows AF_UNIX cannot pass a pool file descriptor, so the client and the
//! host share the pool file named by `WWN_WAYLAND_SHM`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::thread;

use socket2::Socket;

use crate::frame::{HostEvent, ShmFrame};
use crate::input::{self, HostInput, InputQueue};
use crate::ipc::Listener;

static NEXT_CLIENT: AtomicU64 = AtomicU64::new(1);

const WL_DISPLAY: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Display,
    Registry,
    Compositor,
    Shm,
    Pool,
    Buffer,
    Surface,
    Region,
    Callback,
    WmBase,
    XdgSurface,
    Toplevel,
    Seat,
    Pointer,
    Keyboard,
    Output,
}

struct Object {
    kind: Kind,
    surface: Option<u32>,
}

struct Surface {
    buffer: Option<u32>,
    title: String,
    frame: Option<u32>,
    configured: bool,
    width: u32,
    height: u32,
}

struct Buffer {
    offset: u32,
    width: u32,
    height: u32,
    stride: u32,
}

struct Client {
    client_id: u64,
    objects: HashMap<u32, Object>,
    surfaces: HashMap<u32, Surface>,
    buffers: HashMap<u32, Buffer>,
    pool: Vec<u8>,
    pool_path: PathBuf,
    serial: u32,
    seq: u64,
    frames: Sender<HostEvent>,
    input: InputQueue,
    pointer: Option<u32>,
    keyboard: Option<u32>,
    entered: Option<u32>,
    time: u32,
    mods: u32,
    output_version: u32,
}

pub fn spawn(
    socket_path: PathBuf,
    pool_path: PathBuf,
    frames: Sender<HostEvent>,
    input: InputQueue,
) {
    thread::Builder::new()
        .name("wawona-wayland".into())
        .spawn(move || {
            if let Err(err) = serve(&socket_path, &pool_path, frames, input) {
                eprintln!("wawona-windows-host: wayland display stopped: {err}");
            }
        })
        .ok();
}

fn serve(
    socket_path: &Path,
    pool_path: &Path,
    frames: Sender<HostEvent>,
    input: InputQueue,
) -> Result<(), String> {
    let listener = Listener::bind(socket_path)
        .map_err(|err| format!("bind {}: {err}", socket_path.display()))?;
    eprintln!(
        "[wawona-windows-host] wayland display {} pool {}",
        listener.path().display(),
        pool_path.display()
    );
    loop {
        let _ = input::take_matching(&input, |event| (event.surface() >> 32) == 0);
        let Some(stream) = listener.accept().map_err(|err| err.to_string())? else {
            continue;
        };
        let pool_path = pool_path.to_path_buf();
        let frames = frames.clone();
        let input = input.clone();
        thread::spawn(move || {
            if let Err(err) = serve_client(stream, pool_path, frames, input) {
                eprintln!("wawona-windows-host: wayland client closed: {err}");
            }
        });
    }
}

fn serve_client(
    mut stream: Socket,
    pool_path: PathBuf,
    frames: Sender<HostEvent>,
    input: InputQueue,
) -> Result<(), String> {
    stream
        .set_read_timeout(Some(std::time::Duration::from_millis(15)))
        .map_err(|err| err.to_string())?;
    let mut client = Client {
        client_id: NEXT_CLIENT.fetch_add(1, Ordering::SeqCst),
        objects: HashMap::from([(
            WL_DISPLAY,
            Object {
                kind: Kind::Display,
                surface: None,
            },
        )]),
        surfaces: HashMap::new(),
        buffers: HashMap::new(),
        pool: Vec::new(),
        pool_path,
        serial: 1,
        seq: 0,
        frames,
        input,
        pointer: None,
        keyboard: None,
        entered: None,
        time: 1,
        mods: 0,
        output_version: 1,
    };
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    loop {
        let n = match stream.read(&mut tmp) {
            Ok(0) => {
                client.close_all();
                return Ok(());
            }
            Ok(n) => n,
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut
                    || err.raw_os_error() == Some(10060) =>
            {
                client.flush_input(&mut stream)?;
                continue;
            }
            Err(err) => {
                client.close_all();
                return Err(err.to_string());
            }
        };
        buf.extend_from_slice(&tmp[..n]);
        while let Some((object, opcode, payload)) = take_message(&mut buf)? {
            if let Err(err) = client.dispatch(&mut stream, object, opcode, &payload) {
                client.close_all();
                return Err(err);
            }
        }
        if let Err(err) = client.flush_input(&mut stream) {
            client.close_all();
            return Err(err);
        }
    }
}

impl Client {
    fn dispatch(
        &mut self,
        stream: &mut Socket,
        object: u32,
        opcode: u16,
        payload: &[u8],
    ) -> Result<(), String> {
        let kind = self
            .objects
            .get(&object)
            .map(|item| item.kind)
            .ok_or_else(|| format!("unknown object {object}"))?;
        match (kind, opcode) {
            (Kind::Display, 0) => {
                let callback = read_u32(payload, 0)?;
                self.objects.insert(
                    callback,
                    Object {
                        kind: Kind::Callback,
                        surface: None,
                    },
                );
                self.callback_done(stream, callback)?;
            }
            (Kind::Display, 1) => {
                let registry = read_u32(payload, 0)?;
                self.objects.insert(
                    registry,
                    Object {
                        kind: Kind::Registry,
                        surface: None,
                    },
                );
                self.global(stream, registry, 1, "wl_compositor", 4)?;
                self.global(stream, registry, 2, "wl_shm", 1)?;
                self.global(stream, registry, 3, "xdg_wm_base", 1)?;
                self.global(stream, registry, 4, "wl_seat", 1)?;
                self.global(stream, registry, 5, "wl_output", 2)?;
            }
            (Kind::Registry, 0) => self.bind(stream, payload)?,
            (Kind::Compositor, 0) => {
                let id = read_u32(payload, 0)?;
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::Surface,
                        surface: Some(id),
                    },
                );
                self.surfaces.insert(
                    id,
                    Surface {
                        buffer: None,
                        title: "Wayland client".into(),
                        frame: None,
                        configured: false,
                        width: 640,
                        height: 400,
                    },
                );
            }
            (Kind::Compositor, 1) => {
                let id = read_u32(payload, 0)?;
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::Region,
                        surface: None,
                    },
                );
            }
            (Kind::Shm, 0) => {
                let id = read_u32(payload, 0)?;
                let size = read_u32(payload, 4)? as usize;
                match std::fs::read(&self.pool_path) {
                    Ok(bytes) => self.pool = bytes,
                    Err(_) => self.pool.clear(),
                }
                if self.pool.len() < size {
                    self.pool.resize(size, 0);
                }
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::Pool,
                        surface: None,
                    },
                );
            }
            (Kind::Pool, 0) => {
                let id = read_u32(payload, 0)?;
                let buffer = Buffer {
                    offset: read_u32(payload, 4)?,
                    width: read_u32(payload, 8)?,
                    height: read_u32(payload, 12)?,
                    stride: read_u32(payload, 16)?,
                };
                self.buffers.insert(id, buffer);
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::Buffer,
                        surface: None,
                    },
                );
            }
            (Kind::Surface, 1) => {
                let buffer = read_u32(payload, 0)?;
                if let Some(surface) = self.surface_mut(object) {
                    surface.buffer = if buffer == 0 { None } else { Some(buffer) };
                }
            }
            (Kind::Surface, 3) => {
                let callback = read_u32(payload, 0)?;
                self.objects.insert(
                    callback,
                    Object {
                        kind: Kind::Callback,
                        surface: Some(object),
                    },
                );
                if let Some(surface) = self.surface_mut(object) {
                    surface.frame = Some(callback);
                }
            }
            (Kind::Surface, 6) => self.commit(stream, object)?,
            (Kind::Surface, 0) => {
                self.unmap(object);
                self.destroy(stream, object)?;
            }
            (Kind::Buffer, 0) => {
                self.buffers.remove(&object);
                self.destroy(stream, object)?;
            }
            (Kind::Pool, 1) | (Kind::Region, 0) | (Kind::Callback, 0) => {
                self.destroy(stream, object)?;
            }
            (Kind::Toplevel, 0) | (Kind::XdgSurface, 0) | (Kind::WmBase, 0) => {
                if kind == Kind::Toplevel {
                    if let Some(surface) = self.objects.get(&object).and_then(|item| item.surface) {
                        self.unmap(surface);
                    }
                }
                self.destroy(stream, object)?;
            }
            (Kind::Output, _) => {}
            (Kind::WmBase, 2) => {
                let id = read_u32(payload, 0)?;
                let surface = read_u32(payload, 4)?;
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::XdgSurface,
                        surface: Some(surface),
                    },
                );
            }
            (Kind::WmBase, 3) => {}
            (Kind::XdgSurface, 1) => {
                let id = read_u32(payload, 0)?;
                let surface = self.objects.get(&object).and_then(|item| item.surface);
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::Toplevel,
                        surface,
                    },
                );
            }
            (Kind::XdgSurface, 4) => {
                if let Some(surface) = self.objects.get(&object).and_then(|item| item.surface) {
                    if let Some(state) = self.surfaces.get_mut(&surface) {
                        state.configured = true;
                    }
                }
            }
            (Kind::Toplevel, 2) => {
                let title = read_string(payload, 0)?;
                if let Some(surface) = self.objects.get(&object).and_then(|item| item.surface) {
                    if let Some(state) = self.surfaces.get_mut(&surface) {
                        state.title = title;
                    }
                }
            }
            (Kind::Seat, 0) => {
                let id = read_u32(payload, 0)?;
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::Pointer,
                        surface: None,
                    },
                );
                self.pointer = Some(id);
            }
            (Kind::Seat, 1) => {
                let id = read_u32(payload, 0)?;
                self.objects.insert(
                    id,
                    Object {
                        kind: Kind::Keyboard,
                        surface: None,
                    },
                );
                self.keyboard = Some(id);
                // format 1 is xkb_v1. Windows AF_UNIX cannot pass the keymap fd,
                // so size is 0 and the lab client uses the raw key code.
                let mut keymap = Vec::new();
                keymap.extend_from_slice(&1u32.to_ne_bytes());
                keymap.extend_from_slice(&0u32.to_ne_bytes());
                self.event(stream, id, 0, &keymap)?;
            }
            (Kind::Toplevel, _)
            | (Kind::XdgSurface, _)
            | (Kind::Region, _)
            | (Kind::Surface, _)
            | (Kind::Seat, _)
            | (Kind::Pointer, _)
            | (Kind::Keyboard, _) => {}
            _ => {
                eprintln!("wawona-windows-host: ignored wayland request {kind:?} opcode {opcode}");
            }
        }
        Ok(())
    }

    fn bind(&mut self, stream: &mut Socket, payload: &[u8]) -> Result<(), String> {
        let name = read_u32(payload, 0)?;
        let (_iface, next) = read_string_at(payload, 4)?;
        let version = read_u32(payload, next)?;
        let id = read_u32(payload, next + 4)?;
        let kind = match name {
            1 => Kind::Compositor,
            2 => Kind::Shm,
            3 => Kind::WmBase,
            4 => Kind::Seat,
            5 => Kind::Output,
            other => return Err(format!("unknown global {other}")),
        };
        self.objects.insert(
            id,
            Object {
                kind,
                surface: None,
            },
        );
        if kind == Kind::Seat {
            // pointer | keyboard
            self.event(stream, id, 0, &3u32.to_ne_bytes())?;
        }
        if kind == Kind::Shm {
            // wl_shm.format: ARGB8888 and XRGB8888, sent at bind.
            self.event(stream, id, 0, &0u32.to_ne_bytes())?;
            self.event(stream, id, 0, &1u32.to_ne_bytes())?;
        }
        if kind == Kind::Output {
            self.output_version = version.max(1);
            self.advertise_output(stream, id)?;
        }
        Ok(())
    }

    fn flush_input(&mut self, stream: &mut Socket) -> Result<(), String> {
        let client_id = self.client_id;
        for event in input::take_matching(&self.input, |event| (event.surface() >> 32) == client_id)
        {
            self.deliver(stream, event)?;
        }
        Ok(())
    }

    fn sid(&self, object: u32) -> u64 {
        (self.client_id << 32) | u64::from(object)
    }

    fn object_id(surface: u64) -> u32 {
        surface as u32
    }

    fn destroy(&mut self, stream: &mut Socket, object: u32) -> Result<(), String> {
        self.objects.remove(&object);
        self.event(stream, WL_DISPLAY, 1, &object.to_ne_bytes())
    }

    fn unmap(&mut self, surface: u32) {
        if self.surfaces.remove(&surface).is_some() {
            let _ = self.frames.send(HostEvent::Closed {
                surface_id: self.sid(surface),
            });
        }
        if self.entered == Some(surface) {
            self.entered = None;
        }
    }

    fn close_all(&mut self) {
        let ids: Vec<u32> = self.surfaces.keys().copied().collect();
        for surface in ids {
            self.unmap(surface);
        }
    }

    fn keyboard_enter(&mut self, stream: &mut Socket, surface: u32) -> Result<(), String> {
        let Some(keyboard) = self.keyboard else {
            return Ok(());
        };
        if !self.surfaces.contains_key(&surface) {
            return Ok(());
        }
        let mut key_enter = Vec::new();
        key_enter.extend_from_slice(&self.serial.to_ne_bytes());
        key_enter.extend_from_slice(&surface.to_ne_bytes());
        key_enter.extend_from_slice(&0u32.to_ne_bytes());
        self.event(stream, keyboard, 1, &key_enter)?;
        self.keyboard_modifiers(stream)
    }

    fn keyboard_modifiers(&mut self, stream: &mut Socket) -> Result<(), String> {
        let Some(keyboard) = self.keyboard else {
            return Ok(());
        };
        let mut payload = Vec::new();
        payload.extend_from_slice(&self.serial.to_ne_bytes());
        payload.extend_from_slice(&self.mods.to_ne_bytes());
        payload.extend_from_slice(&0u32.to_ne_bytes());
        payload.extend_from_slice(&0u32.to_ne_bytes());
        payload.extend_from_slice(&0u32.to_ne_bytes());
        self.event(stream, keyboard, 4, &payload)
    }

    fn advertise_output(&self, stream: &mut Socket, output: u32) -> Result<(), String> {
        let mut geometry = Vec::new();
        for value in [0i32, 0, 0, 0, 0] {
            geometry.extend_from_slice(&value.to_ne_bytes());
        }
        put_string(&mut geometry, "Wawona");
        put_string(&mut geometry, "Windows");
        geometry.extend_from_slice(&0i32.to_ne_bytes());
        self.event(stream, output, 0, &geometry)?;
        let mut mode = Vec::new();
        for value in [3u32, 1920, 1080, 60000] {
            mode.extend_from_slice(&value.to_ne_bytes());
        }
        self.event(stream, output, 1, &mode)?;
        if self.output_version >= 2 {
            self.event(stream, output, 3, &1i32.to_ne_bytes())?;
            self.event(stream, output, 2, &[])?;
        }
        Ok(())
    }

    fn deliver(&mut self, stream: &mut Socket, event: HostInput) -> Result<(), String> {
        self.time = self.time.wrapping_add(1);
        self.serial = self.serial.wrapping_add(1);
        match event {
            HostInput::Motion { surface, x, y } => {
                let Some(pointer) = self.pointer else {
                    return Ok(());
                };
                let surface = Self::object_id(surface);
                if !self.surfaces.contains_key(&surface) {
                    return Ok(());
                }
                if self.entered != Some(surface) {
                    let mut enter = Vec::new();
                    enter.extend_from_slice(&self.serial.to_ne_bytes());
                    enter.extend_from_slice(&surface.to_ne_bytes());
                    enter.extend_from_slice(&fixed(x).to_ne_bytes());
                    enter.extend_from_slice(&fixed(y).to_ne_bytes());
                    self.event(stream, pointer, 0, &enter)?;
                    self.entered = Some(surface);
                    if let Some(focus) = self.entered {
                        self.keyboard_enter(stream, focus)?;
                    }
                }
                let mut motion = Vec::new();
                motion.extend_from_slice(&self.time.to_ne_bytes());
                motion.extend_from_slice(&fixed(x).to_ne_bytes());
                motion.extend_from_slice(&fixed(y).to_ne_bytes());
                self.event(stream, pointer, 2, &motion)?;
            }
            HostInput::Button {
                surface,
                button,
                pressed,
            } => {
                let Some(pointer) = self.pointer else {
                    return Ok(());
                };
                if self.entered != Some(Self::object_id(surface)) {
                    self.deliver(
                        stream,
                        HostInput::Motion {
                            surface,
                            x: 0,
                            y: 0,
                        },
                    )?;
                }
                let mut payload = Vec::new();
                payload.extend_from_slice(&self.serial.to_ne_bytes());
                payload.extend_from_slice(&self.time.to_ne_bytes());
                payload.extend_from_slice(&button.to_ne_bytes());
                payload.extend_from_slice(&u32::from(pressed).to_ne_bytes());
                self.event(stream, pointer, 3, &payload)?;
            }
            HostInput::Key {
                surface,
                key,
                pressed,
            } => {
                let Some(keyboard) = self.keyboard else {
                    return Ok(());
                };
                if self.entered != Some(Self::object_id(surface)) {
                    self.keyboard_enter(stream, Self::object_id(surface))?;
                }
                let mut payload = Vec::new();
                payload.extend_from_slice(&self.serial.to_ne_bytes());
                payload.extend_from_slice(&self.time.to_ne_bytes());
                payload.extend_from_slice(&key.to_ne_bytes());
                payload.extend_from_slice(&u32::from(pressed).to_ne_bytes());
                self.event(stream, keyboard, 3, &payload)?;
            }
            HostInput::Modifiers { depressed, .. } => {
                self.mods = depressed;
                self.keyboard_modifiers(stream)?;
            }
            HostInput::Focus { surface, focused } => {
                let surface = Self::object_id(surface);
                if focused {
                    self.keyboard_enter(stream, surface)?;
                } else if let Some(keyboard) = self.keyboard {
                    let mut leave = Vec::new();
                    leave.extend_from_slice(&self.serial.to_ne_bytes());
                    leave.extend_from_slice(&surface.to_ne_bytes());
                    self.event(stream, keyboard, 2, &leave)?;
                }
            }
            HostInput::Leave { surface } => {
                let Some(pointer) = self.pointer else {
                    return Ok(());
                };
                let surface = Self::object_id(surface);
                if self.entered == Some(surface) {
                    let mut leave = Vec::new();
                    leave.extend_from_slice(&self.serial.to_ne_bytes());
                    leave.extend_from_slice(&surface.to_ne_bytes());
                    self.event(stream, pointer, 1, &leave)?;
                    self.entered = None;
                }
            }
            HostInput::Resize {
                surface,
                width,
                height,
            } => {
                let surface_id = Self::object_id(surface);
                let Some(state) = self.surfaces.get_mut(&surface_id) else {
                    return Ok(());
                };
                if !state.configured || (state.width == width && state.height == height) {
                    return Ok(());
                }
                state.width = width;
                state.height = height;
                self.send_configure(stream, surface_id, width, height)?;
            }
            HostInput::Close { surface } => {
                let toplevel = self
                    .objects
                    .iter()
                    .find(|(_, item)| {
                        item.kind == Kind::Toplevel
                            && item.surface == Some(Self::object_id(surface))
                    })
                    .map(|(id, _)| *id);
                if let Some(toplevel) = toplevel {
                    self.event(stream, toplevel, 1, &[])?;
                }
            }
        }
        Ok(())
    }

    fn send_configure(
        &mut self,
        stream: &mut Socket,
        surface_id: u32,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let xdg = self
            .objects
            .iter()
            .find(|(_, item)| item.kind == Kind::XdgSurface && item.surface == Some(surface_id))
            .map(|(id, _)| *id);
        let toplevel = self
            .objects
            .iter()
            .find(|(_, item)| item.kind == Kind::Toplevel && item.surface == Some(surface_id))
            .map(|(id, _)| *id);
        if let (Some(xdg), Some(toplevel)) = (xdg, toplevel) {
            let mut cfg = Vec::new();
            cfg.extend_from_slice(&(width as i32).to_ne_bytes());
            cfg.extend_from_slice(&(height as i32).to_ne_bytes());
            // states: activated
            cfg.extend_from_slice(&4u32.to_ne_bytes());
            cfg.extend_from_slice(&4u32.to_ne_bytes());
            self.event(stream, toplevel, 0, &cfg)?;
            self.serial = self.serial.wrapping_add(1);
            self.event(stream, xdg, 0, &self.serial.to_ne_bytes())?;
        }
        Ok(())
    }

    fn commit(&mut self, stream: &mut Socket, surface_id: u32) -> Result<(), String> {
        let configured = self
            .surfaces
            .get(&surface_id)
            .map(|s| s.configured)
            .unwrap_or(false);
        if !configured {
            let xdg = self
                .objects
                .iter()
                .find(|(_, item)| item.kind == Kind::XdgSurface && item.surface == Some(surface_id))
                .map(|(id, _)| *id);
            let toplevel = self
                .objects
                .iter()
                .find(|(_, item)| item.kind == Kind::Toplevel && item.surface == Some(surface_id))
                .map(|(id, _)| *id);
            if xdg.is_some() && toplevel.is_some() {
                self.send_configure(stream, surface_id, 640, 400)?;
            }
            return Ok(());
        }
        let Some(buffer_id) = self.surfaces.get(&surface_id).and_then(|s| s.buffer) else {
            return Ok(());
        };
        let Some(buffer) = self.buffers.get(&buffer_id) else {
            return Ok(());
        };
        if let Ok(bytes) = std::fs::read(&self.pool_path) {
            self.pool = bytes;
        }
        let start = buffer.offset as usize;
        let len = buffer.stride as usize * buffer.height as usize;
        let end = start.saturating_add(len);
        if end > self.pool.len() || buffer.width == 0 || buffer.height == 0 {
            return Err("wayland commit is outside the shm pool".into());
        }
        self.seq += 1;
        let title = self
            .surfaces
            .get(&surface_id)
            .map(|s| s.title.clone())
            .unwrap_or_else(|| "Wayland client".into());
        let frame = ShmFrame {
            surface_id: self.sid(surface_id),
            title,
            width: buffer.width,
            height: buffer.height,
            stride: buffer.stride,
            frame_seq: self.seq,
            pixels: self.pool[start..end].to_vec(),
        };
        let _ = self.frames.send(HostEvent::Frame(frame));
        self.event(stream, buffer_id, 0, &[])?;
        if let Some(callback) = self
            .surfaces
            .get_mut(&surface_id)
            .and_then(|s| s.frame.take())
        {
            self.callback_done(stream, callback)?;
        }
        Ok(())
    }

    fn surface_mut(&mut self, id: u32) -> Option<&mut Surface> {
        self.surfaces.get_mut(&id)
    }

    fn global(
        &self,
        stream: &mut Socket,
        registry: u32,
        name: u32,
        iface: &str,
        version: u32,
    ) -> Result<(), String> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&name.to_ne_bytes());
        put_string(&mut payload, iface);
        payload.extend_from_slice(&version.to_ne_bytes());
        self.event(stream, registry, 0, &payload)
    }

    fn callback_done(&self, stream: &mut Socket, callback: u32) -> Result<(), String> {
        self.event(stream, callback, 0, &self.serial.to_ne_bytes())
    }

    fn event(
        &self,
        stream: &mut Socket,
        object: u32,
        opcode: u16,
        payload: &[u8],
    ) -> Result<(), String> {
        let size = (8 + payload.len()) as u32;
        let mut msg = Vec::with_capacity(size as usize);
        msg.extend_from_slice(&object.to_ne_bytes());
        msg.extend_from_slice(&((size << 16) | u32::from(opcode)).to_ne_bytes());
        msg.extend_from_slice(payload);
        stream.write_all(&msg).map_err(|err| err.to_string())
    }
}

fn take_message(buf: &mut Vec<u8>) -> Result<Option<(u32, u16, Vec<u8>)>, String> {
    if buf.len() < 8 {
        return Ok(None);
    }
    let object = u32::from_ne_bytes(
        buf[0..4]
            .try_into()
            .map_err(|_| "short wayland header".to_string())?,
    );
    let word = u32::from_ne_bytes(
        buf[4..8]
            .try_into()
            .map_err(|_| "short wayland header".to_string())?,
    );
    let opcode = (word & 0xffff) as u16;
    let size = (word >> 16) as usize;
    if size < 8 || size % 4 != 0 {
        return Err(format!("bad wayland message size {size}"));
    }
    if buf.len() < size {
        return Ok(None);
    }
    let payload = buf[8..size].to_vec();
    buf.drain(..size);
    Ok(Some((object, opcode, payload)))
}

fn read_u32(payload: &[u8], at: usize) -> Result<u32, String> {
    let bytes = payload
        .get(at..at + 4)
        .ok_or_else(|| "short wayland argument".to_string())?;
    Ok(u32::from_ne_bytes(
        bytes
            .try_into()
            .map_err(|_| "short wayland argument".to_string())?,
    ))
}

fn read_string(payload: &[u8], at: usize) -> Result<String, String> {
    read_string_at(payload, at).map(|(text, _)| text)
}

fn read_string_at(payload: &[u8], at: usize) -> Result<(String, usize), String> {
    let len = read_u32(payload, at)? as usize;
    let start = at + 4;
    let end = start + len;
    let bytes = payload
        .get(start..end)
        .ok_or_else(|| "short wayland string".to_string())?;
    let text = String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or(&[])).into_owned();
    let padded = start + ((len + 3) & !3);
    Ok((text, padded))
}

fn fixed(px: i32) -> i32 {
    px.saturating_mul(256)
}

fn put_string(buf: &mut Vec<u8>, text: &str) {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    buf.extend_from_slice(&(bytes.len() as u32).to_ne_bytes());
    buf.extend_from_slice(&bytes);
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_bind_reads_version_and_new_id() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&5u32.to_ne_bytes());
        put_string(&mut payload, "wl_output");
        payload.extend_from_slice(&2u32.to_ne_bytes());
        payload.extend_from_slice(&9u32.to_ne_bytes());
        assert_eq!(read_u32(&payload, 0).ok(), Some(5));
        let parsed = read_string_at(&payload, 4).ok();
        assert_eq!(
            parsed.as_ref().map(|(iface, _)| iface.as_str()),
            Some("wl_output")
        );
        let next = parsed.map(|(_, next)| next).unwrap_or(0);
        assert_eq!(read_u32(&payload, next).ok(), Some(2));
        assert_eq!(read_u32(&payload, next + 4).ok(), Some(9));
    }

    #[test]
    fn namespaced_surface_keeps_object_id() {
        let surface = (3u64 << 32) | 0x0a;
        assert_eq!(Client::object_id(surface), 10);
        assert_eq!(surface >> 32, 3);
    }
}
