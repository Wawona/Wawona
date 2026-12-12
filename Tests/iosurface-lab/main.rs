//! Two-process IOSurface transfer lab. Not a Wayland client.
//!
//! Producer holds the surface. Consumer is a fresh exec and receives only
//! the representation named on its command line.

use std::env;
use std::ffi::CString;
use std::io::Read;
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
    fn mach_port_deallocate(task: u32, port: u32) -> i32;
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

fn paint(surface: *mut u8) -> bool {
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
        // Asymmetric BGRA: top-left and bottom-right differ.
        let first = base;
        first.write(0x11);
        first.add(1).write(0x22);
        first.add(2).write(0x33);
        first.add(3).write(0xFF);
        let last = base.add(stride * (HEIGHT as usize - 1) + 4 * (WIDTH as usize - 1));
        last.write(0xAA);
        last.add(1).write(0xBB);
        last.add(2).write(0xCC);
        last.add(3).write(0x7F);
        IOSurfaceUnlock(surface, 0, ptr::null_mut()) == 0
    }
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
        _ => {
            println!("lab exe={}", env::current_exe().unwrap().display());
            parent_cross_lookup(false);
            parent_cross_lookup(true);
            parent_mach();
            parent_xpc_same_process();
        }
    }
}
