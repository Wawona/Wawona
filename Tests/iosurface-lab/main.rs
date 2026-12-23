#![cfg(target_os = "macos")]

//! Two-process IOSurface transfer lab. Not a Wayland client.
//!
//! Producer holds the surface. Consumer is a fresh exec and receives only
//! the representation named on its command line.

use std::env;
use std::ffi::CString;
use std::io::Read;
use std::os::unix::io::{FromRawFd, OwnedFd};
use std::process::{Command, Stdio};
use std::ptr;

const WIDTH: u32 = 8;
const HEIGHT: u32 = 4;
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");

#[link(name = "IOSurface", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kIOSurfaceWidth: *const u8;
    static kIOSurfaceHeight: *const u8;
    static kIOSurfaceBytesPerElement: *const u8;
    static kIOSurfacePixelFormat: *const u8;
    static kIOSurfaceIsGlobal: *const u8;
    static kCFBooleanTrue: *const u8;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;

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

    fn IOSurfaceCreate(properties: *const u8) -> *mut u8;
    fn IOSurfaceLookup(id: u32) -> *mut u8;
    fn IOSurfaceGetID(surface: *mut u8) -> u32;
    fn IOSurfaceGetWidth(surface: *mut u8) -> usize;
    fn IOSurfaceGetHeight(surface: *mut u8) -> usize;
    fn IOSurfaceGetBytesPerRow(surface: *mut u8) -> usize;
    fn IOSurfaceGetPixelFormat(surface: *mut u8) -> u32;
    fn IOSurfaceGetAllocSize(surface: *mut u8) -> usize;
    fn IOSurfaceLock(surface: *mut u8, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: *mut u8, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(surface: *mut u8) -> *mut u8;
    fn IOSurfaceCreateMachPort(surface: *mut u8) -> u32;
    fn IOSurfaceLookupFromMachPort(port: u32) -> *mut u8;
    fn IOSurfaceCreateXPCObject(surface: *mut u8) -> *mut u8;
    fn IOSurfaceLookupFromXPCObject(object: *mut u8) -> *mut u8;

    fn mach_task_self() -> u32;
    static mut bootstrap_port: u32;
    fn bootstrap_register(bp: u32, name: *const i8, service: u32) -> i32;
    fn bootstrap_look_up(bp: u32, name: *const i8, service: *mut u32) -> i32;
    fn mach_port_allocate(task: u32, right: i32, name: *mut u32) -> i32;
    fn mach_port_insert_right(task: u32, name: u32, poly: u32, poly_poly: i32) -> i32;
    fn mach_msg(
        msg: *mut u8,
        option: i32,
        send_size: u32,
        recv_size: u32,
        recv_name: u32,
        timeout: u32,
        notify: u32,
    ) -> i32;
    fn mach_port_deallocate(task: u32, port: u32) -> i32;
    fn fileport_makefd(port: u32) -> i32;
    fn fileport_makeport(fd: i32, port: *mut u32) -> i32;
    fn sendmsg(fd: i32, msg: *const u8, flags: i32) -> isize;
    fn recvmsg(fd: i32, msg: *mut u8, flags: i32) -> isize;
    fn close(fd: i32) -> i32;
    fn socketpair(domain: i32, ty: i32, proto: i32, sv: *mut i32) -> i32;
}

fn number(value: i32) -> *mut u8 {
    unsafe { CFNumberCreate(ptr::null_mut(), 9, &value as *const i32 as *const u8) }
}

fn create_surface(global: bool) -> *mut u8 {
    unsafe {
        let width = number(WIDTH as i32);
        let height = number(HEIGHT as i32);
        let bpe = number(4);
        let format = number(BGRA as i32);
        let mut keys: Vec<*const u8> = vec![
            kIOSurfaceWidth,
            kIOSurfaceHeight,
            kIOSurfaceBytesPerElement,
            kIOSurfacePixelFormat,
        ];
        let mut vals: Vec<*const u8> = vec![width, height, bpe, format];
        if global {
            keys.push(kIOSurfaceIsGlobal);
            vals.push(kCFBooleanTrue);
        }
        let dict = CFDictionaryCreate(
            ptr::null_mut(),
            keys.as_ptr(),
            vals.as_ptr(),
            keys.len() as isize,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        let surface = IOSurfaceCreate(dict);
        CFRelease(dict);
        CFRelease(width);
        CFRelease(height);
        CFRelease(bpe);
        CFRelease(format);
        surface
    }
}

fn paint_corners(surface: *mut u8, first: [u8; 4], last: [u8; 4]) -> bool {
    unsafe {
        if IOSurfaceLock(surface, 0, ptr::null_mut()) != 0 {
            return false;
        }
        let base = IOSurfaceGetBaseAddress(surface);
        let stride = IOSurfaceGetBytesPerRow(surface);
        if base.is_null() || stride < 4 {
            let _ = IOSurfaceUnlock(surface, 0, ptr::null_mut());
            return false;
        }
        ptr::write_bytes(base, 0, stride * HEIGHT as usize);
        ptr::copy_nonoverlapping(first.as_ptr(), base, 4);
        let last_p = base.add(stride * (HEIGHT as usize - 1) + 4 * (WIDTH as usize - 1));
        ptr::copy_nonoverlapping(last.as_ptr(), last_p, 4);
        IOSurfaceUnlock(surface, 0, ptr::null_mut()) == 0
    }
}

fn paint(surface: *mut u8) -> bool {
    paint_corners(surface, [0x11, 0x22, 0x33, 0xFF], [0xAA, 0xBB, 0xCC, 0x7F])
}

fn pixels(surface: *mut u8) -> Option<(u32, u32)> {
    unsafe {
        if IOSurfaceLock(surface, 1, ptr::null_mut()) != 0 {
            return None;
        }
        let base = IOSurfaceGetBaseAddress(surface);
        let stride = IOSurfaceGetBytesPerRow(surface);
        if base.is_null() {
            let _ = IOSurfaceUnlock(surface, 1, ptr::null_mut());
            return None;
        }
        let first = u32::from_le_bytes([
            *base,
            *base.add(1),
            *base.add(2),
            *base.add(3),
        ]);
        let last_p = base.add(stride * (HEIGHT as usize - 1) + 4 * (WIDTH as usize - 1));
        let last = u32::from_le_bytes([
            *last_p,
            *last_p.add(1),
            *last_p.add(2),
            *last_p.add(3),
        ]);
        let _ = IOSurfaceUnlock(surface, 1, ptr::null_mut());
        Some((first, last))
    }
}

fn describe(tag: &str, surface: *mut u8) {
    if surface.is_null() {
        println!("{tag} surface=null");
        return;
    }
    unsafe {
        let pix = pixels(surface);
        println!(
            "{tag} id={} {}x{} stride={} format={:#x} alloc={} pixels={:?}",
            IOSurfaceGetID(surface),
            IOSurfaceGetWidth(surface),
            IOSurfaceGetHeight(surface),
            IOSurfaceGetBytesPerRow(surface),
            IOSurfaceGetPixelFormat(surface),
            IOSurfaceGetAllocSize(surface),
            pix
        );
    }
}

fn bootstrap() -> u32 {
    unsafe { bootstrap_port }
}

fn consumer_lookup(id: u32) {
    let surface = unsafe { IOSurfaceLookup(id) };
    describe(&format!("child-lookup id={id}"), surface);
    if !surface.is_null() {
        unsafe { CFRelease(surface) };
    }
}

fn consumer_mach(name: &str) {
    let bp = bootstrap();
    let c_name = CString::new(name).unwrap();
    let mut service = 0u32;
    let kr = unsafe { bootstrap_look_up(bp, c_name.as_ptr(), &mut service) };
    println!("child-mach bootstrap_look_up kr={kr} port={service}");
    if kr != 0 || service == 0 {
        return;
    }
    let surface = unsafe { IOSurfaceLookupFromMachPort(service) };
    describe("child-mach", surface);
    if !surface.is_null() {
        unsafe { CFRelease(surface) };
    }
    unsafe { mach_port_deallocate(mach_task_self(), service) };
}

fn parent_cross_lookup(global: bool) {
    let surface = create_surface(global);
    println!(
        "producer global={global} created={}",
        !surface.is_null()
    );
    if surface.is_null() {
        return;
    }
    if !paint(surface) {
        println!("producer global={global} paint failed");
        unsafe { CFRelease(surface) };
        return;
    }
    let id = unsafe { IOSurfaceGetID(surface) };
    let own = unsafe { IOSurfaceLookup(id) };
    println!(
        "producer global={global} own_lookup={}",
        if own.is_null() { "null" } else { "ok" }
    );
    if !own.is_null() {
        unsafe { CFRelease(own) };
    }
    let exe = env::current_exe().expect("exe");
    let child = Command::new(exe)
        .arg("lookup")
        .arg(id.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn();
    match child {
        Ok(mut child) => {
            let mut out = String::new();
            let _ = child.stdout.take().unwrap().read_to_string(&mut out);
            let status = child.wait();
            println!(
                "producer global={global} child_status={status:?} held_id={id}\n{out}"
            );
        }
        Err(err) => println!("producer global={global} spawn failed {err}"),
    }
    unsafe { CFRelease(surface) };
    let exe = env::current_exe().expect("exe");
    match Command::new(exe)
        .arg("lookup")
        .arg(id.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(mut child) => {
            let mut out = String::new();
            let _ = child.stdout.take().unwrap().read_to_string(&mut out);
            let status = child.wait();
            println!(
                "producer global={global} released_before_child status={status:?} id={id}\n{out}"
            );
        }
        Err(err) => println!("producer released spawn failed {err}"),
    }
}

fn parent_mach() {
    let surface = create_surface(true);
    if surface.is_null() || !paint(surface) {
        println!("producer mach setup failed");
        if !surface.is_null() {
            unsafe { CFRelease(surface) };
        }
        return;
    }
    let port = unsafe { IOSurfaceCreateMachPort(surface) };
    let same = unsafe { IOSurfaceLookupFromMachPort(port) };
    println!(
        "producer mach same_process_lookup={} port={port}",
        if same.is_null() { "null" } else { "ok" }
    );
    if !same.is_null() {
        unsafe { CFRelease(same) };
    }
    let name = format!("io.wawona.iosurface-lab.{}", std::process::id());
    let c_name = CString::new(name.clone()).unwrap();
    let kr = unsafe { bootstrap_register(bootstrap(), c_name.as_ptr(), port) };
    println!("producer mach bootstrap_register kr={kr} name={name}");
    if kr == 0 {
        let exe = env::current_exe().expect("exe");
        match Command::new(exe)
            .arg("mach")
            .arg(&name)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(mut child) => {
                let mut out = String::new();
                let _ = child.stdout.take().unwrap().read_to_string(&mut out);
                let status = child.wait();
                println!("producer mach child_status={status:?}\n{out}");
            }
            Err(err) => println!("producer mach spawn failed {err}"),
        }
        unsafe { CFRelease(surface) };
        match Command::new(env::current_exe().expect("exe"))
            .arg("mach")
            .arg(&name)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(mut child) => {
                let mut out = String::new();
                let _ = child.stdout.take().unwrap().read_to_string(&mut out);
                let status = child.wait();
                println!("producer mach after_surface_release status={status:?}\n{out}");
            }
            Err(err) => println!("producer mach second spawn failed {err}"),
        }
    } else {
        unsafe { CFRelease(surface) };
    }
    unsafe {
        mach_port_deallocate(mach_task_self(), port);
    }
}

fn parent_xpc_same_process() {
    let surface = create_surface(true);
    if surface.is_null() || !paint(surface) {
        println!("producer xpc setup failed");
        if !surface.is_null() {
            unsafe { CFRelease(surface) };
        }
        return;
    }
    let object = unsafe { IOSurfaceCreateXPCObject(surface) };
    let imported = unsafe { IOSurfaceLookupFromXPCObject(object) };
    println!(
        "producer xpc same_process object_null={} lookup={}",
        object.is_null(),
        if imported.is_null() { "null" } else { "ok" }
    );
    if !imported.is_null() {
        describe("producer-xpc", imported);
        unsafe { CFRelease(imported) };
    }
    if !object.is_null() {
        unsafe { CFRelease(object) };
    }
    unsafe { CFRelease(surface) };
    println!(
        "producer xpc cross_process=not_run reason=no launchd service or inherited endpoint"
    );
}

fn send_right(conn: i32, port: u32, tag: u8) -> bool {
    // fileport_makefd wraps the send right in an fd. SCM_RIGHTS moves that
    // fd onto this connection only. The payload byte is not a port name.
    let wrapped = unsafe { fileport_makefd(port) };
    if wrapped < 0 {
        println!("fileport_makefd failed");
        return false;
    }
    let mut iov_buf = [tag];
    let mut iov = [iov_buf.as_mut_ptr() as u64, 1u64];
    let mut control = [0u8; 16];
    control[0..4].copy_from_slice(&16u32.to_ne_bytes());
    control[4..8].copy_from_slice(&0xffffu32.to_ne_bytes());
    control[8..12].copy_from_slice(&1u32.to_ne_bytes());
    control[12..16].copy_from_slice(&(wrapped as i32).to_ne_bytes());
    let mut hdr = [0u8; 48];
    hdr[16..24].copy_from_slice(&(iov.as_mut_ptr() as u64).to_ne_bytes());
    hdr[24..28].copy_from_slice(&1i32.to_ne_bytes());
    hdr[32..40].copy_from_slice(&(control.as_mut_ptr() as u64).to_ne_bytes());
    hdr[40..44].copy_from_slice(&16u32.to_ne_bytes());
    let n = unsafe { sendmsg(conn, hdr.as_ptr(), 0) };
    unsafe { close(wrapped) };
    println!("sock-send tag={tag} bytes={n}");
    n == 1
}

fn recv_right(conn: i32) -> Option<(u8, u32)> {
    let mut iov_buf = [0u8; 1];
    let mut iov_base = iov_buf.as_mut_ptr();
    let mut iov_len: usize = 1;
    let mut iov = [iov_base as u64, iov_len as u64];
    let _ = (&mut iov_base, &mut iov_len);
    let mut control = [0u8; 16];
    let mut hdr = [0u8; 48];
    hdr[16..24].copy_from_slice(&(iov.as_mut_ptr() as u64).to_ne_bytes());
    hdr[24..28].copy_from_slice(&1i32.to_ne_bytes());
    hdr[32..40].copy_from_slice(&(control.as_mut_ptr() as u64).to_ne_bytes());
    hdr[40..44].copy_from_slice(&16u32.to_ne_bytes());
    let n = unsafe { recvmsg(conn, hdr.as_mut_ptr(), 0) };
    if n != 1 {
        println!("sock-recv bytes={n}");
        return None;
    }
    let mut fd_bytes = [0u8; 4];
    fd_bytes.copy_from_slice(&control[12..16]);
    let fd = i32::from_ne_bytes(fd_bytes);
    let mut port = 0u32;
    let kr = unsafe { fileport_makeport(fd, &mut port) };
    println!("sock-recv tag={} fd={fd} fileport_makeport={kr} port={port}", iov_buf[0]);
    if kr != 0 || port == 0 {
        return None;
    }
    Some((iov_buf[0], port))
}

const PATTERN_A: ([u8; 4], [u8; 4]) = ([0x11, 0x22, 0x33, 0xFF], [0xAA, 0xBB, 0xCC, 0x7F]);
const PATTERN_B: ([u8; 4], [u8; 4]) = ([0x44, 0x55, 0x66, 0xFF], [0x01, 0x02, 0x03, 0x80]);

fn sock_producer(tag: u8) {
    let (first, last) = if tag == 1 { PATTERN_A } else { PATTERN_B };
    let surface = create_surface(false);
    if surface.is_null() || !paint_corners(surface, first, last) {
        println!("sock-producer setup failed");
        if !surface.is_null() {
            unsafe { CFRelease(surface) };
        }
        return;
    }
    let port = unsafe { IOSurfaceCreateMachPort(surface) };
    unsafe { CFRelease(surface) };
    if !send_right(0, port, tag) {
        println!("sock-producer send failed");
    }
    unsafe { mach_port_deallocate(mach_task_self(), port) };
}

fn expect_pattern(tag: u8, surface: *mut u8) -> bool {
    let (first, last) = if tag == 1 { PATTERN_A } else { PATTERN_B };
    let got = pixels(surface);
    let want_first = u32::from_le_bytes(first);
    let want_last = u32::from_le_bytes(last);
    let ok = got == Some((want_first, want_last));
    println!("sock-import tag={tag} ok={ok} pixels={got:?}");
    ok
}

fn parent_socket_pair() {
    let mut ok_a = false;
    let mut ok_b = false;
    let mut crossed = false;
    for tag in [1u8, 2u8] {
        let mut sv = [0i32; 2];
        let rc = unsafe { socketpair(1, 1, 0, sv.as_mut_ptr()) };
        if rc != 0 {
            println!("socketpair failed {rc}");
            return;
        }
        let exe = env::current_exe().expect("exe");
        let child = Command::new(exe)
            .arg("sock")
            .arg(tag.to_string())
            .stdin(unsafe { Stdio::from(OwnedFd::from_raw_fd(sv[1])) })
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(err) => {
                println!("sock spawn failed {err}");
                unsafe { close(sv[0]) };
                return;
            }
        };
        let mut out = String::new();
        let _ = child.stdout.take().unwrap().read_to_string(&mut out);
        let status = child.wait();
        println!("sock-producer tag={tag} status={status:?}\n{out}");
        match recv_right(sv[0]) {
            Some((got_tag, port)) => {
                let surface = unsafe { IOSurfaceLookupFromMachPort(port) };
                let matched = !surface.is_null() && got_tag == tag && expect_pattern(tag, surface);
                if tag == 1 {
                    ok_a = matched;
                } else {
                    ok_b = matched;
                }
                if !surface.is_null() {
                    unsafe { CFRelease(surface) };
                }
                unsafe { mach_port_deallocate(mach_task_self(), port) };
            }
            None => println!("sock-import tag={tag} no right"),
        }
        let again = recv_right(sv[0]);
        println!("sock-replay tag={tag} second_recv={}", again.is_some());
        unsafe { close(sv[0]) };
    }
    let mut guessed = 0u32;
    let guess_rc = unsafe { fileport_makeport(-1, &mut guessed) };
    println!("sock-guess fileport_makeport(-1)={guess_rc}");
    println!("sock-summary a={ok_a} b={ok_b} crossed={crossed}");
    let _ = crossed;
}

fn send_surface_right(dest: u32, surface_port: u32, token: u32) -> i32 {
    let mut buf = [0u8; 64];
    let bits = 19u32 | 0x8000_0000;
    buf[0..4].copy_from_slice(&bits.to_ne_bytes());
    buf[4..8].copy_from_slice(&44u32.to_ne_bytes());
    buf[8..12].copy_from_slice(&dest.to_ne_bytes());
    buf[20..24].copy_from_slice(&1i32.to_ne_bytes());
    buf[24..28].copy_from_slice(&1u32.to_ne_bytes());
    buf[28..32].copy_from_slice(&surface_port.to_ne_bytes());
    buf[38] = 17;
    buf[39] = 0;
    buf[40..44].copy_from_slice(&token.to_ne_bytes());
    unsafe { mach_msg(buf.as_mut_ptr(), 1, 44, 0, 0, 0, 0) }
}

fn xfer_producer(name: &str, tag: u8, token: u32) {
    let (first, last) = if tag == 1 { PATTERN_A } else { PATTERN_B };
    let surface = create_surface(false);
    if surface.is_null() || !paint_corners(surface, first, last) {
        println!("xfer setup failed");
        if !surface.is_null() {
            unsafe { CFRelease(surface) };
        }
        return;
    }
    let surface_port = unsafe { IOSurfaceCreateMachPort(surface) };
    unsafe { CFRelease(surface) };
    let c_name = CString::new(name).unwrap();
    let mut dest = 0u32;
    let kr = unsafe { bootstrap_look_up(bootstrap_port, c_name.as_ptr(), &mut dest) };
    println!("xfer-lookup name={name} kr={kr} dest={dest}");
    if kr != 0 {
        unsafe { mach_port_deallocate(mach_task_self(), surface_port) };
        return;
    }
    let sent = send_surface_right(dest, surface_port, token);
    println!("xfer-send tag={tag} token={token:#x} kr={sent}");
    unsafe { mach_port_deallocate(mach_task_self(), surface_port) };
}

fn recv_surface(port: u32) -> Option<(u32, u32)> {
    let mut buf = [0u8; 256];
    let kr = unsafe { mach_msg(buf.as_mut_ptr(), 2 | 0x400, 0, 256, port, 2000, 0) };
    if kr != 0 {
        println!("xfer-recv kr={kr}");
        return None;
    }
    let mut name = [0u8; 4];
    name.copy_from_slice(&buf[28..32]);
    let mut token = [0u8; 4];
    token.copy_from_slice(&buf[40..44]);
    Some((u32::from_ne_bytes(name), u32::from_ne_bytes(token)))
}

fn register_connection(name: &str) -> u32 {
    let mut port = 0u32;
    let alloc = unsafe { mach_port_allocate(mach_task_self(), 1, &mut port) };
    let insert = unsafe { mach_port_insert_right(mach_task_self(), port, port, 20) };
    let c_name = CString::new(name).unwrap();
    let reg = unsafe { bootstrap_register(bootstrap_port, c_name.as_ptr(), port) };
    println!("xfer-register name={name} alloc={alloc} insert={insert} reg={reg} port={port}");
    port
}

fn import_once(port: u32, expect_token: u32, tag: u8, seen: &mut Vec<u32>) -> bool {
    match recv_surface(port) {
        Some((right, token)) => {
            if token != expect_token || seen.contains(&token) {
                println!(
                    "xfer-reject token={token:#x} expected={expect_token:#x} replay={}",
                    seen.contains(&token)
                );
                unsafe { mach_port_deallocate(mach_task_self(), right) };
                return false;
            }
            let surface = unsafe { IOSurfaceLookupFromMachPort(right) };
            let ok = !surface.is_null() && expect_pattern(tag, surface);
            if !surface.is_null() {
                unsafe { CFRelease(surface) };
            }
            unsafe { mach_port_deallocate(mach_task_self(), right) };
            seen.push(token);
            let again = unsafe { IOSurfaceLookupFromMachPort(right) };
            println!("xfer-second-lookup tag={tag} null={}", again.is_null());
            if !again.is_null() {
                unsafe { CFRelease(again) };
            }
            ok
        }
        None => false,
    }
}

fn spawn_xfer(name: &str, tag: u8, token: u32) {
    let exe = env::current_exe().expect("exe");
    let mut child = Command::new(exe)
        .arg("xfer")
        .arg(name)
        .arg(tag.to_string())
        .arg(token.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn xfer");
    let mut out = String::new();
    let _ = child.stdout.take().unwrap().read_to_string(&mut out);
    let status = child.wait();
    println!("xfer-child tag={tag} status={status:?}\n{out}");
}

fn parent_xfer() {
    let pid = std::process::id();
    let name_a = format!("dev.wawona.lab.{pid}.a");
    let name_b = format!("dev.wawona.lab.{pid}.b");
    let port_a = register_connection(&name_a);
    let port_b = register_connection(&name_b);
    spawn_xfer(&name_a, 1, 0xA1);
    spawn_xfer(&name_b, 2, 0xB2);
    let mut seen_a = Vec::new();
    let mut seen_b = Vec::new();
    let ok_a = import_once(port_a, 0xA1, 1, &mut seen_a);
    let ok_b = import_once(port_b, 0xB2, 2, &mut seen_b);
    spawn_xfer(&name_a, 1, 0xA1);
    let replay = import_once(port_a, 0xA1, 1, &mut seen_a);
    spawn_xfer(&name_b, 2, 0xDEAD);
    let wrong = import_once(port_b, 0xB2, 2, &mut seen_b);
    spawn_xfer("dev.wawona.lab.guessed", 1, 0xA1);
    println!("xfer-summary a={ok_a} b={ok_b} replay_imported={replay} wrong_token_imported={wrong}");
    unsafe {
        mach_port_deallocate(mach_task_self(), port_a);
        mach_port_deallocate(mach_task_self(), port_b);
    }
}

fn main() {
    let mut args = env::args();
    let _exe = args.next();
    match args.next().as_deref() {
        Some("lookup") => {
            let id: u32 = args.next().unwrap_or_default().parse().unwrap_or(0);
            consumer_lookup(id);
        }
        Some("mach") => {
            let name = args.next().unwrap_or_default();
            consumer_mach(&name);
        }
        Some("sock") => {
            let tag: u8 = args.next().unwrap_or_default().parse().unwrap_or(1);
            sock_producer(tag);
        }
        Some("sock-parent") => parent_socket_pair(),
        Some("xfer") => {
            let name = args.next().unwrap_or_default();
            let tag: u8 = args.next().unwrap_or_default().parse().unwrap_or(1);
            let token: u32 = args.next().unwrap_or_default().parse().unwrap_or(0);
            xfer_producer(&name, tag, token);
        }
        Some("xfer-parent") => parent_xfer(),
        _ => {
            println!("lab exe={}", env::current_exe().unwrap().display());
            parent_cross_lookup(false);
            parent_cross_lookup(true);
            parent_mach();
            parent_xpc_same_process();
        }
    }
}
