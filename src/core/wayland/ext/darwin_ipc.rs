//! Connection-scoped native IPC association (macOS).
//!
//! The Wayland socket carries a one-time credential. That credential is the
//! only way to find the Mach receive right. The kernel audit token on the
//! Mach message must name the same pid as the Wayland socket peer. A
//! bootstrap name is not an authorization boundary by itself.

#![cfg(target_os = "macos")]

use std::collections::HashMap;
use std::ffi::CString;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use wayland_server;
use wayland_server::backend::ClientId;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use crate::core::state::CompositorState;

#[allow(missing_docs, non_camel_case_types, non_snake_case, dead_code)]
pub mod __interfaces {
    use wayland_server::protocol::__interfaces::*;
    wayland_scanner::generate_interfaces!("protocols/wawona/wawona-darwin-ipc-v1.xml");
}

#[allow(missing_docs, non_camel_case_types, non_snake_case, dead_code)]
use self::__interfaces::*;

wayland_scanner::generate_server_code!("protocols/wawona/wawona-darwin-ipc-v1.xml");

use zwp_darwin_ipc_v1::ZwpDarwinIpcV1;

const REASON_PEER: u32 = 1;
const REASON_EXPIRED: u32 = 2;
const REASON_REPLAY: u32 = 3;
const REASON_NO_PEER: u32 = 4;
const REASON_BOUNDED: u32 = 5;
const TTL: Duration = Duration::from_millis(800);
const MAX_SLOTS: usize = 32;

struct Slot {
    client: ClientId,
    wayland_pid: u32,
    port: u32,
    service: CString,
    expires: Instant,
    used: bool,
}

struct Outcome {
    client: ClientId,
    established_marker: Option<u32>,
    rejected: Option<u32>,
}

static PEERS: std::sync::LazyLock<Mutex<HashMap<ClientId, u32>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static SLOTS: Mutex<Vec<Slot>> = Mutex::new(Vec::new());
static OUTCOMES: Mutex<Vec<Outcome>> = Mutex::new(Vec::new());
static OBJECTS: Mutex<Vec<(ClientId, ZwpDarwinIpcV1)>> = Mutex::new(Vec::new());

pub fn note_client(client: ClientId, pid: Option<u32>) {
    if let Some(pid) = pid {
        if let Ok(mut peers) = PEERS.lock() {
            peers.insert(client, pid);
        }
    }
}

pub fn client_gone(client: &ClientId) {
    if let Ok(mut peers) = PEERS.lock() {
        peers.remove(client);
    }
    let dropped = {
        let mut slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
        let mut dropped = 0u32;
        slots.retain(|slot| {
            if &slot.client == client {
                release_slot(slot);
                dropped += 1;
                false
            } else {
                true
            }
        });
        dropped
    };
    if let Ok(mut objects) = OBJECTS.lock() {
        objects.retain(|(id, _)| id != client);
    }
    eprintln!(
        "R6-TXN site=darwin-assoc result=cleanup dropped={dropped}"
    );
}

pub fn peer_pid(fd: std::os::unix::io::RawFd) -> Option<u32> {
    let mut pid: libc::pid_t = -1;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            fd,
            0,
            0x002,
            &mut pid as *mut libc::pid_t as *mut libc::c_void,
            &mut len,
        )
    };
    if rc == 0 && pid > 0 {
        Some(pid as u32)
    } else {
        None
    }
}

pub fn register(dh: &DisplayHandle) {
    dh.create_global::<CompositorState, ZwpDarwinIpcV1, ()>(1, ());
    start_receiver();
}

pub fn flush() {
    let outcomes = {
        let mut q = OUTCOMES.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *q)
    };
    if outcomes.is_empty() {
        return;
    }
    let objects = OBJECTS.lock().unwrap_or_else(|e| e.into_inner());
    for outcome in outcomes {
        let Some((_, object)) = objects.iter().find(|(id, _)| *id == outcome.client) else {
            continue;
        };
        if let Some(marker) = outcome.established_marker {
            object.established(marker);
            eprintln!("R6-TXN site=darwin-assoc result=established marker={marker}");
        }
        if let Some(reason) = outcome.rejected {
            object.rejected(reason);
            eprintln!("R6-TXN site=darwin-assoc result=rejected reason={reason}");
        }
    }
}

fn start_receiver() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| loop {
            let ports: Vec<u32> = SLOTS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .map(|slot| slot.port)
                .collect();
            if ports.is_empty() {
                sweep();
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            for port in ports {
                recv_one(port);
            }
            sweep();
        });
    });
}

fn recv_one(port: u32) {
    let mut buf = [0u8; 128];
    let options = 2u32 | 0x100 | (3 << 24);
    let kr = unsafe { mach_msg(buf.as_mut_ptr(), options, 0, buf.len() as u32, port, 30, 0) };
    if kr != 0 {
        if kr != 0x1000_4003 {
            eprintln!("R6-TXN site=darwin-assoc mach-recv kr={kr} port={port}");
        }
        return;
    }
    eprintln!("R6-TXN site=darwin-assoc mach-recv kr=0 port={port}");
    let marker = u32::from_ne_bytes(buf[20..24].try_into().unwrap());
    let mut token = Audit { val: [0; 8] };
    for (i, chunk) in buf[44..76].chunks_exact(4).enumerate() {
        token.val[i] = u32::from_ne_bytes(chunk.try_into().unwrap());
    }
    let sender = unsafe { audit_token_to_pid(token) };
    let mut slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(slot) = slots.iter_mut().find(|slot| slot.port == port) else {
        eprintln!("R6-TXN site=darwin-assoc mach-recv orphan port={port}");
        return;
    };
    eprintln!(
        "R6-TXN site=darwin-assoc mach-recv sender={sender} expect={} used={}",
        slot.wayland_pid, slot.used
    );
    if slot.used {
        let client = slot.client.clone();
        drop(slots);
        push(Outcome {
            client,
            established_marker: None,
            rejected: Some(REASON_REPLAY),
        });
        return;
    }
    if Instant::now() > slot.expires {
        let client = slot.client.clone();
        release_slot(slot);
        slot.used = true;
        drop(slots);
        push(Outcome {
            client,
            established_marker: None,
            rejected: Some(REASON_EXPIRED),
        });
        return;
    }
    if sender <= 0 || sender as u32 != slot.wayland_pid {
        let client = slot.client.clone();
        drop(slots);
        push(Outcome {
            client,
            established_marker: None,
            rejected: Some(REASON_PEER),
        });
        return;
    }
    slot.used = true;
    unregister(&slot.service);
    let client = slot.client.clone();
    drop(slots);
    push(Outcome {
        client,
        established_marker: Some(marker),
        rejected: None,
    });
}

fn sweep() {
    let mut slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    let mut expired = Vec::new();
    for slot in slots.iter_mut() {
        if !slot.used && Instant::now() > slot.expires {
            release_slot(slot);
            slot.used = true;
            expired.push(slot.client.clone());
        }
    }
    drop(slots);
    for client in expired {
        push(Outcome {
            client,
            established_marker: None,
            rejected: Some(REASON_EXPIRED),
        });
    }
}

fn push(outcome: Outcome) {
    if let Ok(mut q) = OUTCOMES.lock() {
        q.push(outcome);
    }
}

fn release_slot(slot: &Slot) {
    unregister(&slot.service);
    unsafe {
        mach_port_deallocate(mach_task_self(), slot.port);
    }
}

fn unregister(service: &CString) {
    unsafe {
        bootstrap_register(bootstrap_port, service.as_ptr(), 0);
    }
}

fn issue(client: ClientId) -> Result<(Vec<u8>, u32), u32> {
    let pid = PEERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&client)
        .copied()
        .ok_or(REASON_NO_PEER)?;
    let mut slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    if slots.iter().filter(|slot| !slot.used).count() >= MAX_SLOTS {
        return Err(REASON_BOUNDED);
    }
    let mut secret = [0u8; 32];
    let rc = unsafe { libc::getentropy(secret.as_mut_ptr() as *mut libc::c_void, secret.len()) };
    if rc != 0 {
        return Err(REASON_NO_PEER);
    }
    let hex: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    let service = CString::new(format!("w{hex}")).map_err(|_| REASON_NO_PEER)?;
    let mut port = 0u32;
    let alloc = unsafe { mach_port_allocate(mach_task_self(), 1, &mut port) };
    let insert = unsafe { mach_port_insert_right(mach_task_self(), port, port, 20) };
    let reg = unsafe { bootstrap_register(bootstrap_port, service.as_ptr(), port) };
    if alloc != 0 || insert != 0 || reg != 0 {
        if port != 0 {
            unsafe { mach_port_deallocate(mach_task_self(), port) };
        }
        return Err(REASON_NO_PEER);
    }
    slots.push(Slot {
        client,
        wayland_pid: pid,
        port,
        service,
        expires: Instant::now() + TTL,
        used: false,
    });
    Ok((secret.to_vec(), TTL.as_millis() as u32))
}

impl GlobalDispatch<ZwpDarwinIpcV1, ()> for CompositorState {
    fn bind(
        _state: &mut Self,
        _handle: &DisplayHandle,
        client: &Client,
        resource: New<ZwpDarwinIpcV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let object = data_init.init(resource, ());
        if let Ok(mut objects) = OBJECTS.lock() {
            objects.push((client.id(), object));
        }
    }
}

impl Dispatch<ZwpDarwinIpcV1, ()> for CompositorState {
    fn request(
        _state: &mut Self,
        client: &Client,
        resource: &ZwpDarwinIpcV1,
        request: zwp_darwin_ipc_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwp_darwin_ipc_v1::Request::Begin => match issue(client.id()) {
                Ok((token, ttl)) => {
                    resource.credential(token, ttl);
                }
                Err(reason) => {
                    resource.rejected(reason);
                    eprintln!("R6-TXN site=darwin-assoc result=rejected reason={reason}");
                }
            },
            zwp_darwin_ipc_v1::Request::Destroy => {
                if let Ok(mut objects) = OBJECTS.lock() {
                    objects.retain(|(id, _)| *id != client.id());
                }
            }
            _ => {}
        }
    }
}

#[repr(C)]
struct Audit {
    val: [u32; 8],
}

#[link(name = "bsm")]
extern "C" {
    static mut bootstrap_port: u32;
    fn bootstrap_register(bp: u32, name: *const i8, service: u32) -> i32;
    fn mach_msg(
        header: *mut u8,
        option: u32,
        send_size: u32,
        recv_size: u32,
        rcv_name: u32,
        timeout: u32,
        notify: u32,
    ) -> i32;
    fn mach_port_allocate(task: u32, right: i32, name: *mut u32) -> i32;
    fn mach_port_insert_right(task: u32, name: u32, poly: u32, poly_poly: i32) -> i32;
    fn mach_port_deallocate(task: u32, name: u32) -> i32;
    fn mach_task_self() -> u32;
    fn audit_token_to_pid(token: Audit) -> i32;
}
