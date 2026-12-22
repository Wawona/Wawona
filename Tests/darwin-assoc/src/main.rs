//! Connection-association client. The credential is never printed.
//! Pass it on fd 3 when that fd is open.

use std::ffi::CString;
use std::io::{Read, Write};
use std::os::unix::io::FromRawFd;
use std::process::id;

use wayland_client;
use wayland_client::backend as wayland_backend;
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

#[allow(missing_docs, non_camel_case_types, non_snake_case, dead_code)]
pub mod __interfaces {
    use wayland_backend;
    use wayland_client::protocol::__interfaces::*;
    wayland_scanner::generate_interfaces!("../../protocols/wawona/wawona-darwin-ipc-v1.xml");
}
#[allow(missing_docs, non_camel_case_types, non_snake_case, dead_code)]
use self::__interfaces::*;
wayland_scanner::generate_client_code!("../../protocols/wawona/wawona-darwin-ipc-v1.xml");

use zwp_darwin_ipc_v1::ZwpDarwinIpcV1;

struct App {
    ipc: Option<ZwpDarwinIpcV1>,
    compositor: Option<wl_compositor::WlCompositor>,
    imported: Option<(i32, i32, i32)>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            println!("global {interface} version={version}");
            if interface == "zwp_darwin_ipc_v1" {
                state.ipc = Some(registry.bind(name, version.min(1), qh, ()));
            }
            if interface == "wl_compositor" {
                state.compositor = Some(registry.bind(name, version.min(4), qh, ()));
            }
        }
    }
}

impl Dispatch<ZwpDarwinIpcV1, ()> for App {
    fn event(
        state: &mut Self,
        _proxy: &ZwpDarwinIpcV1,
        event: zwp_darwin_ipc_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_darwin_ipc_v1::Event::Credential { token, ttl_ms } => {
                println!("event=credential bytes={} ttl_ms={ttl_ms} pid={}", token.len(), id());
                if token.len() == 32 {
                    let mut fd = unsafe { std::fs::File::from_raw_fd(3) };
                    let _ = fd.write_all(&token);
                    std::mem::forget(fd);
                }
            }
            zwp_darwin_ipc_v1::Event::Established { marker } => {
                println!("event=established marker={marker} pid={}", id());
            }
            zwp_darwin_ipc_v1::Event::ImportFailed { reason } => {
                println!("event=import_failed reason={reason} pid={}", id());
            }
            zwp_darwin_ipc_v1::Event::Imported {
                width,
                height,
                stride,
                format,
                alloc_size,
                pixel0,
                pixel1,
            } => {
                state.imported = Some((width, height, stride));
                println!(
                    "event=imported {width}x{height} stride={stride} format={format:#x} alloc={alloc_size} px0={pixel0:#x} px1={pixel1:#x} pid={}",
                    id()
                );
            }
            zwp_darwin_ipc_v1::Event::Rejected { reason } => {
                println!("event=rejected reason={reason} pid={}", id());
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for App {
    fn event(_: &mut Self, _: &wl_compositor::WlCompositor, _: wl_compositor::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_surface::WlSurface, ()> for App {
    fn event(_: &mut Self, _: &wl_surface::WlSurface, _: wl_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_buffer::WlBuffer, ()> for App {
    fn event(_: &mut Self, _: &wl_buffer::WlBuffer, event: wl_buffer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_buffer::Event::Release = event {
            println!("event=wl_buffer.release pid={}", id());
        }
    }
}

fn send_marker(name_bytes: &[u8], marker: u32) -> (i32, u32) {
    let hex: String = name_bytes.iter().map(|b| format!("{b:02x}")).collect();
    let service = CString::new(format!("w{hex}")).unwrap();
    let mut dest = 0u32;
    let kr = unsafe { bootstrap_look_up(bootstrap_port, service.as_ptr(), &mut dest) };
    println!("mach-lookup kr={kr} pid={}", id());
    if kr != 0 {
        return (kr, 0);
    }
    let mut buf = [0u8; 32];
    let bits = 19u32;
    buf[0..4].copy_from_slice(&bits.to_ne_bytes());
    buf[4..8].copy_from_slice(&24u32.to_ne_bytes());
    buf[8..12].copy_from_slice(&dest.to_ne_bytes());
    buf[20..24].copy_from_slice(&marker.to_ne_bytes());
    let sent = unsafe { mach_msg(buf.as_mut_ptr(), 1, 24, 0, 0, 0, 0) };
    println!("mach-send marker={marker} kr={sent} pid={}", id());
    (sent, dest)
}

fn send_iosurface(dest: u32) -> i32 {
    let surface = make_surface();
    if surface.is_null() {
        return -1;
    }
    paint(surface);
    let port = unsafe { IOSurfaceCreateMachPort(surface) };
    unsafe { CFRelease(surface) };
    let mut buf = [0u8; 64];
    let bits = 19u32 | 0x8000_0000;
    buf[0..4].copy_from_slice(&bits.to_ne_bytes());
    buf[4..8].copy_from_slice(&44u32.to_ne_bytes());
    buf[8..12].copy_from_slice(&dest.to_ne_bytes());
    buf[20..24].copy_from_slice(&2i32.to_ne_bytes());
    buf[24..28].copy_from_slice(&1u32.to_ne_bytes());
    buf[28..32].copy_from_slice(&port.to_ne_bytes());
    buf[38] = 17;
    buf[39] = 0;
    let sent = unsafe { mach_msg(buf.as_mut_ptr(), 1, 44, 0, 0, 0, 0) };
    unsafe { mach_port_deallocate(mach_task_self(), port) };
    unsafe { mach_port_deallocate(mach_task_self(), dest) };
    sent
}

fn make_surface() -> *mut u8 {
    let w = number(8);
    let h = number(4);
    let bpe = number(4);
    let fmt = number(u32::from_be_bytes(*b"BGRA") as i32);
    let vals = [w, h, bpe, fmt];
    let dict = unsafe {
        let keys = [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat];
        CFDictionaryCreate(std::ptr::null_mut(), keys.as_ptr(), vals.as_ptr() as *const *const u8, 4, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks)
    };
    let surface = unsafe { IOSurfaceCreate(dict) };
    unsafe { CFRelease(dict) };
    surface
}

fn number(value: i32) -> *mut u8 {
    unsafe { CFNumberCreate(std::ptr::null_mut(), 3, &value as *const i32 as *const u8) }
}

fn paint(surface: *mut u8) {
    unsafe {
        if IOSurfaceLock(surface, 0, std::ptr::null_mut()) != 0 {
            return;
        }
        let base = IOSurfaceGetBaseAddress(surface);
        let stride = IOSurfaceGetBytesPerRow(surface);
        std::ptr::write_unaligned(base as *mut u32, 0xFF33_2211);
        let last = base.add(3 * stride + 7 * 4);
        std::ptr::write_unaligned(last as *mut u32, 0x7FCC_BBAA);
        IOSurfaceUnlock(surface, 0, std::ptr::null_mut());
    }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "own".into());
    if mode == "parent" {
        parent();
        return;
    }
    let conn = Connection::connect_to_env().expect("connect");
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let registry = conn.display().get_registry(&qh, ());
    let mut app = App { ipc: None, compositor: None, imported: None };
    queue.roundtrip(&mut app).unwrap();
    let ipc = app.ipc.take().expect("no zwp_darwin_ipc_v1");
    ipc.begin();
    queue.roundtrip(&mut app).unwrap();
    if mode == "drop-before" {
        println!("event=drop-before pid={}", id());
        return;
    }
    let mut token = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut token);
    if mode == "expire" {
        std::thread::sleep(std::time::Duration::from_millis(1000));
    }
    if token.len() >= 32 {
        let local = std::fs::read("/dev/null").ok();
        let _ = local;
        println!(
            "token-source stdin_bytes={} mode={mode}",
            token.len()
        );
        let (kr, dest) = send_marker(&token[..32], 0xBEEF);
        println!("mach-result kr={kr} mode={mode} pid={}", id());
        if mode == "import" && kr == 0 {
            let sent = send_iosurface(dest);
            println!("iosurface-send kr={sent} pid={}", id());
        } else if dest != 0 {
            unsafe { mach_port_deallocate(mach_task_self(), dest) };
        }
        if mode == "replay" && kr == 0 {
            queue.roundtrip(&mut app).unwrap();
            let (kr2, dest2) = send_marker(&token[..32], 0xBEEF);
            if dest2 != 0 {
                unsafe { mach_port_deallocate(mach_task_self(), dest2) };
            }
            println!("mach-replay kr={kr2} pid={}", id());
            queue.roundtrip(&mut app).unwrap();
        }
    }
    for _ in 0..6 {
        queue.roundtrip(&mut app).ok();
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    if mode == "import" {
        if let (Some((w, h, stride)), Some(compositor)) = (app.imported, app.compositor.as_ref()) {
            let buffer = ipc.create_buffer(w, h, stride, &qh, ());
            let surface = compositor.create_surface(&qh, ());
            surface.attach(Some(&buffer), 0, 0);
            surface.commit();
            queue.roundtrip(&mut app).ok();
            buffer.destroy();
            queue.roundtrip(&mut app).ok();
            println!("event=buffer-destroyed {w}x{h} stride={stride}");
        } else {
            println!("event=import-missing");
        }
    }
    if mode == "drop-after" {
        println!("event=drop-after pid={}", id());
    }
}

fn parent() {
    use std::os::unix::io::{AsRawFd, FromRawFd};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let host = std::env::var("WAWONA_COMPOSITOR").expect("WAWONA_COMPOSITOR");
    let runtime = std::env::var("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR");
    let log_path = std::env::var("WAWONA_ASSOC_LOG").unwrap_or_else(|_| "/tmp/darwin-assoc-host.log".into());
    let log = std::fs::File::create(&log_path).unwrap();
    let mut host_child = Command::new(host)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("WAYLAND_DISPLAY", "wayland-0")
        .stdout(Stdio::from(log.try_clone().unwrap()))
        .stderr(Stdio::from(log))
        .spawn()
        .expect("host");
    std::thread::sleep(std::time::Duration::from_millis(400));
    let exe = std::env::current_exe().unwrap();
    let run = |mode: &str, token: Option<&[u8]>| -> (i32, String, Vec<u8>) {
        let mut fds = [0i32; 2];
        unsafe { pipe(fds.as_mut_ptr()) };
        let mut cmd = Command::new(&exe);
        cmd.arg(mode)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("WAYLAND_DISPLAY", "wayland-0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let write_fd = fds[1];
        unsafe {
            cmd.pre_exec(move || {
                dup2(write_fd, 3);
                Ok(())
            });
        }
        let mut child = cmd.spawn().expect("client");
        unsafe { close(fds[1]) };
        let mut secret = [0u8; 32];
        let got = unsafe {
            let mut file = std::fs::File::from_raw_fd(fds[0]);
            let n = file.read(&mut secret).unwrap_or(0);
            std::mem::forget(file);
            n
        };
        if let Some(token) = token {
            let mut stdin = child.stdin.take().unwrap();
            let _ = stdin.write_all(token);
        } else if got == 32 {
            let mut stdin = child.stdin.take().unwrap();
            let _ = stdin.write_all(&secret);
        }
        drop(child.stdin.take());
        let out = {
            let mut s = String::new();
            let _ = child.stdout.take().unwrap().read_to_string(&mut s);
            s
        };
        let status = child.wait().unwrap().code().unwrap_or(1);
        println!("--- client mode={mode} status={status}\n{out}");
        (status, out, secret.to_vec())
    };
    let hold = |mode: &str| {
        let mut fds = [0i32; 2];
        unsafe { pipe(fds.as_mut_ptr()) };
        let mut cmd = Command::new(&exe);
        cmd.arg(mode)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("WAYLAND_DISPLAY", "wayland-0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let write_fd = fds[1];
        unsafe {
            cmd.pre_exec(move || {
                dup2(write_fd, 3);
                Ok(())
            });
        }
        let child = cmd.spawn().expect("hold");
        unsafe { close(fds[1]) };
        let mut secret = [0u8; 32];
        let mut file = unsafe { std::fs::File::from_raw_fd(fds[0]) };
        let n = file.read(&mut secret).unwrap_or(0);
        std::mem::forget(file);
        assert_eq!(n, 32);
        (child, secret)
    };
    let (mut held, token_a) = hold("own");
    let (_st_x, out_x, _) = run("steal", Some(&token_a));
    {
        let mut stdin = held.stdin.take().unwrap();
        let _ = stdin.write_all(&token_a);
    }
    let mut out_a = String::new();
    let _ = held.stdout.take().unwrap().read_to_string(&mut out_a);
    let st_a = held.wait().unwrap().code().unwrap_or(1);
    println!("--- client mode=own-after-steal status={st_a}\n{out_a}");
    let (st_b, out_b, _) = run("own", None);
    let (_st_e, out_e, _) = run("expire", None);
    let (_st_r, out_r, _) = run("replay", None);
    let (_st_d, out_d, _) = run("drop-before", None);
    let (_st_f, out_f, _) = run("drop-after", None);
    let (_st_i, out_i, _) = run("import", None);
    let _ = host_child.kill();
    let host_log = std::fs::read_to_string(&log_path).unwrap_or_default();
    let ok = st_a == 0
        && st_b == 0
        && out_a.contains("event=established")
        && out_b.contains("event=established")
        && out_x.contains("mach-send")
        && host_log.contains("result=rejected reason=1")
        && out_e.contains("event=rejected reason=2")
        && out_r.contains("event=rejected reason=3")
        && out_d.contains("event=drop-before")
        && out_f.contains("event=established")
        && out_i.contains("event=imported")
        && out_i.contains("px0=0xff332211")
        && out_i.contains("px1=0x7fccbbaa")
        && out_i.contains("event=buffer-destroyed")
        && host_log.contains("state=BUFFER_CREATED")
        && host_log.contains("state=COMMITTED")
        && host_log.matches("result=cleanup").count() >= 2;
    println!("summary ok={ok}");
    std::process::exit(if ok { 0 } else { 1 });
}

#[link(name = "IOSurface", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn pipe(fds: *mut i32) -> i32;
    fn dup2(old: i32, new: i32) -> i32;
    fn close(fd: i32) -> i32;
    static mut bootstrap_port: u32;
    fn bootstrap_look_up(bp: u32, name: *const i8, service: *mut u32) -> i32;
    fn mach_msg(
        header: *mut u8,
        option: u32,
        send_size: u32,
        recv_size: u32,
        rcv_name: u32,
        timeout: u32,
        notify: u32,
    ) -> i32;
    fn mach_port_deallocate(task: u32, name: u32) -> i32;
    fn mach_task_self() -> u32;
    fn IOSurfaceCreate(properties: *const u8) -> *mut u8;
    fn IOSurfaceCreateMachPort(surface: *mut u8) -> u32;
    fn IOSurfaceLock(surface: *mut u8, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: *mut u8, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(surface: *mut u8) -> *mut u8;
    fn IOSurfaceGetBytesPerRow(surface: *mut u8) -> usize;
    fn CFNumberCreate(allocator: *mut u8, kind: i32, value: *const u8) -> *mut u8;
    fn CFDictionaryCreate(
        allocator: *mut u8,
        keys: *const *const u8,
        values: *const *const u8,
        num: isize,
        key_cb: *const u8,
        value_cb: *const u8,
    ) -> *mut u8;
    fn CFRelease(value: *mut u8);
    static kIOSurfaceWidth: *const u8;
    static kIOSurfaceHeight: *const u8;
    static kIOSurfaceBytesPerElement: *const u8;
    static kIOSurfacePixelFormat: *const u8;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
}
