#![cfg(windows)]

use std::collections::VecDeque;
use std::io::{ErrorKind, Write};

use wawona_portable_io::UnixStream;
use wayland_backend::rs::socket::{Socket, MAX_FDS_OUT};

const MAGIC: u32 = 0x324E_4157;

fn pair() -> (Socket, UnixStream) {
    let (client, server) = UnixStream::pair().unwrap();
    client.set_nonblocking(true).unwrap();
    server.set_nonblocking(true).unwrap();
    (Socket::from(client), server)
}

fn frame(pid: u32, payload: &[u8], handles: &[u64]) -> Vec<u8> {
    frame_seq(pid, 1, payload, handles)
}

fn frame_seq(pid: u32, seq: u32, payload: &[u8], handles: &[u64]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC.to_ne_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_ne_bytes());
    out.extend_from_slice(&(handles.len() as u32).to_ne_bytes());
    out.extend_from_slice(&pid.to_ne_bytes());
    out.extend_from_slice(&seq.to_ne_bytes());
    out.extend_from_slice(payload);
    for handle in handles {
        out.extend_from_slice(&handle.to_ne_bytes());
    }
    out
}

#[test]
fn rejects_bad_magic() {
    let (socket, mut peer) = pair();
    let mut bytes = frame(wawona_portable_io::current_pid(), b"abcd", &[]);
    bytes[0] ^= 0xff;
    peer.write_all(&bytes).unwrap();
    let mut buf = [0u8; 64];
    let mut fds = VecDeque::new();
    let err = socket.rcv_msg(&mut buf, &mut fds).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidData);
}

#[test]
fn rejects_truncated_frame_until_complete() {
    let (socket, mut peer) = pair();
    let bytes = frame(wawona_portable_io::current_pid(), b"abcd", &[]);
    peer.write_all(&bytes[..8]).unwrap();
    let mut buf = [0u8; 64];
    let mut fds = VecDeque::new();
    let err = socket.rcv_msg(&mut buf, &mut fds).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::WouldBlock);
    peer.write_all(&bytes[8..]).unwrap();
    let n = socket.rcv_msg(&mut buf, &mut fds).unwrap();
    assert_eq!(&buf[..n], b"abcd");
}

#[test]
fn rejects_oversized_fd_count() {
    let (socket, mut peer) = pair();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MAGIC.to_ne_bytes());
    bytes.extend_from_slice(&4u32.to_ne_bytes());
    bytes.extend_from_slice(&((MAX_FDS_OUT as u32) + 1).to_ne_bytes());
    bytes.extend_from_slice(&wawona_portable_io::current_pid().to_ne_bytes());
    bytes.extend_from_slice(&1u32.to_ne_bytes());
    bytes.extend_from_slice(b"abcd");
    peer.write_all(&bytes).unwrap();
    let mut buf = [0u8; 64];
    let mut fds = VecDeque::new();
    let err = socket.rcv_msg(&mut buf, &mut fds).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidData);
}

#[test]
fn rejects_sender_pid_that_is_not_the_peer() {
    let (socket, mut peer) = pair();
    let bytes = frame(
        wawona_portable_io::current_pid().wrapping_add(1),
        b"abcd",
        &[],
    );
    peer.write_all(&bytes).unwrap();
    let mut buf = [0u8; 64];
    let mut fds = VecDeque::new();
    let err = socket.rcv_msg(&mut buf, &mut fds).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
}

#[test]
fn handle_roundtrip_does_not_adopt_the_sender_handle() {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use wawona_portable_io::{AsRawFd, FromRawFd, OwnedFd};

    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let receiver = Socket::from(right);

    let path = std::env::temp_dir().join(format!(
        "wawona-frame-handle-{}.tmp",
        wawona_portable_io::current_pid()
    ));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.write_all(b"wawona").unwrap();
    let original = file.as_raw_handle() as isize;
    let fd = unsafe { OwnedFd::from_raw_fd(original) };
    std::mem::forget(file);
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();

    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut got = None;
    for _ in 0..20 {
        match receiver.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"fd");
                got = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(err) => panic!("receive failed: {err}"),
        }
    }
    let received = got.expect("handle was not received");
    assert_ne!(received.as_raw_fd(), original);
    let mut transferred = unsafe { std::fs::File::from_raw_handle(received.as_raw_fd() as _) };
    std::mem::forget(received);
    transferred.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 6];
    transferred.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"wawona");
    drop(transferred);
    let mut file = unsafe { std::fs::File::from_raw_handle(original as _) };
    file.seek(SeekFrom::Start(0)).unwrap();
    file.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"wawona");
    std::mem::forget(file);
    drop(fd);
    let _ = std::fs::remove_file(path);
}

#[test]
fn rejects_a_handle_the_peer_does_not_own() {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use wawona_portable_io::{FromRawFd, OwnedFd};

    let (socket, mut peer) = pair();
    let path = std::env::temp_dir().join(format!(
        "wawona-local-handle-{}.tmp",
        wawona_portable_io::current_pid()
    ));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.write_all(b"owned").unwrap();
    let local = file.as_raw_handle() as isize;
    let owned = unsafe { OwnedFd::from_raw_fd(local) };
    std::mem::forget(file);
    // A value that is not an open handle in the sender must not be adopted,
    // even when the same number is live in the receiver.
    let forged = (local as u64).wrapping_add(0x10000);
    let bytes = frame(wawona_portable_io::current_pid(), b"fd", &[forged]);
    peer.write_all(&bytes).unwrap();
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let err = socket.rcv_msg(&mut buf, &mut fds).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert!(fds.is_empty());
    let mut file = unsafe { std::fs::File::from_raw_handle(local as _) };
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 5];
    file.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"owned");
    std::mem::forget(file);
    drop(owned);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sender_may_close_its_handle_after_send() {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use wawona_portable_io::{AsRawFd, FromRawFd, OwnedFd};

    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let receiver = Socket::from(right);

    let path = std::env::temp_dir().join(format!(
        "wawona-close-after-send-{}.tmp",
        wawona_portable_io::current_pid()
    ));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.write_all(b"held").unwrap();
    let original = file.as_raw_handle() as isize;
    let fd = unsafe { OwnedFd::from_raw_fd(original) };
    std::mem::forget(file);
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);

    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut got = None;
    for _ in 0..20 {
        match receiver.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"fd");
                got = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(err) => panic!("receive failed: {err}"),
        }
    }
    let received = got.expect("handle was not received");
    assert_ne!(received.as_raw_fd(), original);
    let mut transferred = unsafe { std::fs::File::from_raw_handle(received.as_raw_fd() as _) };
    std::mem::forget(received);
    transferred.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 4];
    transferred.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"held");
    drop(transferred);
    let _ = std::fs::remove_file(path);
}

#[test]
fn peer_cannot_name_a_handle_owned_by_the_receiver() {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::io::AsRawHandle;
    use wawona_portable_io::UnixListener;

    if std::env::var_os("WAWONA_FORGE_CHILD").is_some() {
        forge_child();
        return;
    }

    let dir = std::env::temp_dir().join(format!(
        "wawona-forge-{}",
        wawona_portable_io::current_pid()
    ));
    let _ = std::fs::create_dir_all(&dir);
    let socket_path = dir.join("peer.sock");
    let file_path = dir.join("owned.tmp");
    let listener = UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&file_path)
        .unwrap();
    file.write_all(b"owned").unwrap();
    let local = file.as_raw_handle() as u64;

    let exe = std::env::current_exe().unwrap();
    let mut child = std::process::Command::new(exe)
        .env("WAWONA_FORGE_CHILD", &socket_path)
        .env("WAWONA_FORGE_HANDLE", local.to_string())
        .arg("--exact")
        .arg("peer_cannot_name_a_handle_owned_by_the_receiver")
        .arg("--nocapture")
        .spawn()
        .unwrap();

    let mut accepted = None;
    for _ in 0..100 {
        match listener.accept() {
            Ok(pair) => {
                accepted = Some(pair);
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(err) => panic!("accept failed: {err}"),
        }
    }
    let (peer, _) = accepted.expect("child did not connect");
    peer.set_nonblocking(true).unwrap();
    let socket = Socket::from(peer);
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut err = None;
    for _ in 0..50 {
        match socket.rcv_msg(&mut buf, &mut fds) {
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            other => {
                err = Some(other);
                break;
            }
        }
    }
    let result = err.expect("receiver saw no frame");
    assert!(result.is_err(), "forged handle was accepted: {result:?}");
    assert_eq!(result.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert!(fds.is_empty());
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 5];
    file.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"owned");
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(dir);
}

fn forge_child() {
    use std::io::Write;
    use wawona_portable_io::UnixStream;

    let path = std::env::var_os("WAWONA_FORGE_CHILD").unwrap();
    let handle: u64 = std::env::var("WAWONA_FORGE_HANDLE").unwrap().parse().unwrap();
    let mut stream = UnixStream::connect(path).unwrap();
    let bytes = frame(wawona_portable_io::current_pid(), b"fd", &[handle]);
    stream.write_all(&bytes).unwrap();
}

#[test]
fn peer_exit_during_transfer_fails_closed() {
    let (socket, peer) = pair();
    drop(peer);
    let mut failed = false;
    for _ in 0..8 {
        if socket.send_msg(b"abcd", &[]).is_err() {
            failed = true;
            break;
        }
        let mut buf = [0u8; 16];
        let mut fds = VecDeque::new();
        match socket.rcv_msg(&mut buf, &mut fds) {
            Ok(0) | Err(_) => {
                failed = true;
                break;
            }
            Ok(_) => {}
        }
    }
    assert!(failed, "socket stayed usable after the peer exited");
}

#[test]
fn delayed_receiver_still_duplicates_the_held_handle() {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use wawona_portable_io::{AsRawFd, FromRawFd, OwnedFd};

    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let receiver = Socket::from(right);

    let path = std::env::temp_dir().join(format!(
        "wawona-delayed-handle-{}.tmp",
        wawona_portable_io::current_pid()
    ));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.write_all(b"late").unwrap();
    let original = file.as_raw_handle() as isize;
    let fd = unsafe { OwnedFd::from_raw_fd(original) };
    std::mem::forget(file);
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);

    std::thread::sleep(std::time::Duration::from_millis(500));

    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut got = None;
    for _ in 0..20 {
        match receiver.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"fd");
                got = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(err) => panic!("receive failed: {err}"),
        }
    }
    let received = got.expect("delayed handle was not received");
    assert_ne!(received.as_raw_fd(), original);
    let mut transferred = unsafe { std::fs::File::from_raw_handle(received.as_raw_fd() as _) };
    std::mem::forget(received);
    transferred.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 4];
    transferred.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"late");
    drop(transferred);
    let _ = std::fs::remove_file(path);
}

fn ack_frame(pid: u32, seq: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC.to_ne_bytes());
    out.extend_from_slice(&0u32.to_ne_bytes());
    out.extend_from_slice(&0u32.to_ne_bytes());
    out.extend_from_slice(&pid.to_ne_bytes());
    out.extend_from_slice(&seq.to_ne_bytes());
    out
}

fn read_some(peer: &mut UnixStream, want: usize) -> Vec<u8> {
    use std::io::Read;
    let mut got = Vec::new();
    let start = std::time::Instant::now();
    while got.len() < want && start.elapsed() < std::time::Duration::from_secs(2) {
        let mut buf = [0u8; 512];
        match peer.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("peer read failed: {err}"),
        }
    }
    got
}

fn handle_count() -> u32 {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessHandleCount(process: isize, count: *mut u32) -> i32;
    }
    let mut count = 0u32;
    let ok = unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) };
    assert_ne!(ok, 0);
    count
}

fn open_payload(name: &str, body: &[u8]) -> (std::path::PathBuf, wawona_portable_io::OwnedFd, isize) {
    use std::io::Write;
    use std::os::windows::io::AsRawHandle;
    use wawona_portable_io::{FromRawFd, OwnedFd};
    let path = std::env::temp_dir().join(format!(
        "wawona-{name}-{}.tmp",
        wawona_portable_io::current_pid()
    ));
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.write_all(body).unwrap();
    let original = file.as_raw_handle() as isize;
    let fd = unsafe { OwnedFd::from_raw_fd(original) };
    std::mem::forget(file);
    (path, fd, original)
}

#[test]
fn wrong_ack_sequence_shuts_the_socket_down() {
    use std::io::Write;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let mut peer = right;
    let (path, fd, _) = open_payload("wrong-ack", b"ack");
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);
    let frame = read_some(&mut peer, 20);
    assert!(frame.len() >= 20);
    let seq = u32::from_ne_bytes(frame[16..20].try_into().unwrap());
    peer.write_all(&ack_frame(wawona_portable_io::current_pid(), seq.wrapping_add(9)))
        .unwrap();
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut failed = false;
    for _ in 0..40 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(_) => {
                failed = true;
                break;
            }
            Ok(_) => panic!("wrong acknowledgement was accepted"),
        }
    }
    assert!(failed, "wrong acknowledgement left the socket open");
    assert!(sender.send_msg(b"again", &[]).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn duplicate_ack_shuts_the_socket_down() {
    use std::io::Write;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let mut peer = right;
    let (path, fd, _) = open_payload("dup-ack", b"dup");
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);
    let frame = read_some(&mut peer, 20);
    let seq = u32::from_ne_bytes(frame[16..20].try_into().unwrap());
    let ack = ack_frame(wawona_portable_io::current_pid(), seq);
    peer.write_all(&ack).unwrap();
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut saw_first = false;
    for _ in 0..40 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                saw_first = true;
                break;
            }
            Err(err) => panic!("first acknowledgement failed: {err}"),
            Ok(_) => panic!("unexpected payload"),
        }
    }
    assert!(saw_first);
    peer.write_all(&ack).unwrap();
    let mut failed = false;
    for _ in 0..40 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(_) => {
                failed = true;
                break;
            }
            Ok(_) => panic!("duplicate acknowledgement was accepted"),
        }
    }
    assert!(failed, "duplicate acknowledgement left the socket open");
    assert!(sender.send_msg(b"again", &[]).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn missing_ack_shuts_the_socket_down() {
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let mut peer = right;
    let (path, fd, _) = open_payload("missing-ack", b"miss");
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);
    let frame = read_some(&mut peer, 20);
    assert!(frame.len() >= 20);
    std::thread::sleep(std::time::Duration::from_millis(5200));
    let err = sender.send_msg(b"later", &[]).unwrap_err();
    assert!(
        err.kind() == ErrorKind::TimedOut || err.kind() == ErrorKind::NotConnected,
        "missing acknowledgement returned {err}"
    );
    assert!(sender.send_msg(b"again", &[]).is_err());
    let mut buf = [0u8; 8];
    let mut fds = VecDeque::new();
    assert!(sender.rcv_msg(&mut buf, &mut fds).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn stalled_peer_returns_would_block_without_waiting() {
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let _peer = right;
    let payload = [b'x'; 4096];
    let mut blocked = false;
    let start = std::time::Instant::now();
    for _ in 0..4096 {
        match sender.send_msg(&payload, &[]) {
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                blocked = true;
                break;
            }
            Err(err) => panic!("stalled send failed: {err}"),
        }
    }
    assert!(blocked, "peer that never reads did not apply backpressure");
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
    let again = std::time::Instant::now();
    let err = sender.send_msg(&payload, &[]).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::WouldBlock);
    assert!(again.elapsed() < std::time::Duration::from_millis(200));
}

#[test]
fn acknowledgement_follows_a_partial_frame() {
    use std::io::{Read, Write};
    use wawona_portable_io::AsRawFd;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let mut peer = right;
    let payload = [b'p'; 4096];
    let mut blocked = false;
    for _ in 0..4096 {
        match sender.send_msg(&payload, &[]) {
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                blocked = true;
                break;
            }
            Err(err) => panic!("fill failed: {err}"),
        }
    }
    assert!(blocked);
    let (path, fd, _) = open_payload("partial-ack", b"part");
    let handle_frame = frame(wawona_portable_io::current_pid(), b"fd", &[fd.as_raw_fd() as u64]);
    peer.write_all(&handle_frame).unwrap();
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut received = false;
    for _ in 0..40 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"fd");
                received = true;
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("handle receive failed: {err}"),
        }
    }
    assert!(received);
    let mut raw = Vec::new();
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(2) {
        let mut chunk = [0u8; 8192];
        match peer.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                if raw.len() > 20 && start.elapsed() > std::time::Duration::from_millis(200) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("drain failed: {err}"),
        }
        let _ = sender.send_msg(&payload, &[]);
    }
    let mut off = 0usize;
    let mut saw_ack = false;
    while off + 20 <= raw.len() {
        let magic = u32::from_ne_bytes(raw[off..off + 4].try_into().unwrap());
        let payload_len = u32::from_ne_bytes(raw[off + 4..off + 8].try_into().unwrap()) as usize;
        let fd_count = u32::from_ne_bytes(raw[off + 8..off + 12].try_into().unwrap()) as usize;
        assert_eq!(magic, MAGIC, "acknowledgement split a data frame");
        let frame_len = if payload_len == 0 {
            20
        } else {
            20 + payload_len + fd_count * 8
        };
        if off + frame_len > raw.len() {
            break;
        }
        if payload_len == 0 {
            saw_ack = true;
        }
        off += frame_len;
    }
    assert!(saw_ack, "acknowledgement was not delivered after the partial frame");
    drop(fd);
    let _ = std::fs::remove_file(path);
}

#[test]
fn handle_count_returns_after_acknowledgement() {
    use std::io::{Read, Seek, SeekFrom};
    use std::os::windows::io::FromRawHandle;
    use wawona_portable_io::AsRawFd;
    let before = handle_count();
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let receiver = Socket::from(right);
    let (path, fd, _) = open_payload("handle-count", b"count");
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut got = None;
    for _ in 0..40 {
        match receiver.rcv_msg(&mut buf, &mut fds) {
            Ok(_) => {
                got = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("receive failed: {err}"),
        }
    }
    let received = got.expect("handle");
    let mut file = unsafe { std::fs::File::from_raw_handle(received.as_raw_fd() as _) };
    std::mem::forget(received);
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 5];
    file.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"count");
    drop(file);
    for _ in 0..20 {
        let mut ack_buf = [0u8; 8];
        let mut ack_fds = VecDeque::new();
        match sender.rcv_msg(&mut ack_buf, &mut ack_fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => panic!("ack receive failed: {err}"),
            Ok(_) => {}
        }
    }
    drop(sender);
    drop(receiver);
    let after = handle_count();
    assert!(
        after <= before + 2,
        "handle count grew from {before} to {after}"
    );
    let _ = std::fs::remove_file(path);
}

fn compile_c_peer() -> std::path::PathBuf {
    static PEER: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    PEER.get_or_init(compile_c_peer_once).clone()
}

fn compile_c_peer_once() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "wawona-c-peer-{}",
        wawona_portable_io::current_pid()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("windows_c_peer.exe");
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let peer = manifest.join("tests/windows_c_peer.c");
    let transport = manifest.join("../wayland/src/wayland-win32.c");
    let include = manifest.join("../wayland/src");
    let stub = std::env::temp_dir().join("wawona-msvc-timespec.h");
    std::fs::write(
        &stub,
        "#ifndef _TIMESPEC_DEFINED\n#define _TIMESPEC_DEFINED\nstruct timespec { long long tv_sec; long tv_nsec; };\n#endif\n",
    )
    .unwrap();
    let candidates = [
        r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat",
    ];
    let mut vcvars = candidates
        .iter()
        .find(|path| std::path::Path::new(path).exists())
        .map(|path| path.to_string());
    if vcvars.is_none() {
        let vswhere = r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe";
        if std::path::Path::new(vswhere).exists() {
            if let Ok(output) = std::process::Command::new(vswhere)
                .args([
                    "-latest",
                    "-products",
                    "*",
                    "-requires",
                    "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                    "-property",
                    "installationPath",
                ])
                .output()
            {
                let root = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let found = format!(r"{root}\VC\Auxiliary\Build\vcvars64.bat");
                if std::path::Path::new(&found).exists() {
                    vcvars = Some(found);
                }
            }
        }
    }
    let vcvars = vcvars.expect("MSVC vcvars64.bat");
    let script = dir.join("build.cmd");
    let command = format!(
        "@echo off\r\ncall \"{vcvars}\"\r\nif errorlevel 1 exit /b 1\r\ncl /nologo /W3 /I \"{}\" /FI \"{}\" \"{}\" \"{}\" /Fo\"{}\\\\\" /Fe\"{}\" ws2_32.lib\r\n",
        include.display(),
        stub.display(),
        peer.display(),
        transport.display(),
        dir.display(),
        out.display()
    );
    std::fs::write(&script, command).unwrap();
    let status = std::process::Command::new("cmd")
        .current_dir(&dir)
        .args(["/c", script.to_str().unwrap()])
        .status()
        .expect("cl");
    assert!(status.success(), "C peer compile failed");
    out
}

fn accept_peer(listener: &wawona_portable_io::UnixListener) -> UnixStream {
    for _ in 0..100 {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(true).unwrap();
                return stream;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(err) => panic!("accept failed: {err}"),
        }
    }
    panic!("C peer did not connect");
}

#[test]
fn c_peer_receives_a_handle_after_delay() {
    use std::io::Read;
    use wawona_portable_io::UnixListener;
    let exe = compile_c_peer();
    let dir = std::env::temp_dir().join(format!(
        "wawona-c-recv-{}",
        wawona_portable_io::current_pid()
    ));
    let _ = std::fs::create_dir_all(&dir);
    let socket_path = dir.join("peer.sock");
    let listener = UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = std::process::Command::new(&exe)
        .arg("recv-delay")
        .arg(&socket_path)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stream = accept_peer(&listener);
    let sender = Socket::from(stream);
    let (path, fd, _) = open_payload("c-recv", b"from-rust");
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);
    let started = std::time::Instant::now();
    let status = child.wait().unwrap();
    assert!(status.success(), "C receiver failed");
    assert!(started.elapsed() >= std::time::Duration::from_millis(400));
    let mut body = String::new();
    child.stdout.take().unwrap().read_to_string(&mut body).unwrap();
    assert_eq!(body, "from-rust");
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn c_peer_sends_a_handle_after_delay() {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::io::FromRawHandle;
    use wawona_portable_io::{AsRawFd, UnixListener};
    let exe = compile_c_peer();
    let dir = std::env::temp_dir().join(format!(
        "wawona-c-send-{}",
        wawona_portable_io::current_pid()
    ));
    let _ = std::fs::create_dir_all(&dir);
    let socket_path = dir.join("peer.sock");
    let file_path = dir.join("payload.tmp");
    let mut file = std::fs::File::create(&file_path).unwrap();
    file.write_all(b"from-c").unwrap();
    drop(file);
    let listener = UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = std::process::Command::new(&exe)
        .arg("send-delay")
        .arg(&socket_path)
        .arg(&file_path)
        .spawn()
        .unwrap();
    let stream = accept_peer(&listener);
    let receiver = Socket::from(stream);
    let started = std::time::Instant::now();
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut got = None;
    for _ in 0..200 {
        match receiver.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"cfd");
                got = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(err) => panic!("C send receive failed: {err}"),
        }
    }
    assert!(started.elapsed() >= std::time::Duration::from_millis(400));
    let received = got.expect("C handle was not received");
    let mut transferred = unsafe { std::fs::File::from_raw_handle(received.as_raw_fd() as _) };
    std::mem::forget(received);
    transferred.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 6];
    transferred.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"from-c");
    assert!(child.wait().unwrap().success());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn both_sides_send_handles_at_the_same_time() {
    use std::io::{Read, Seek, SeekFrom};
    use std::os::windows::io::FromRawHandle;
    use wawona_portable_io::AsRawFd;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let a = Socket::from(left);
    let b = Socket::from(right);
    let (path_a, fd_a, _) = open_payload("bidir-a", b"side-a");
    let (path_b, fd_b, _) = open_payload("bidir-b", b"side-b");
    a.send_msg(b"aaa", std::slice::from_ref(&fd_a)).unwrap();
    b.send_msg(b"bbb", std::slice::from_ref(&fd_b)).unwrap();
    drop(fd_a);
    drop(fd_b);

    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut got_b = None;
    for _ in 0..40 {
        match b.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"aaa");
                got_b = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("b receive failed: {err}"),
        }
    }
    let mut got_a = None;
    for _ in 0..40 {
        match a.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"bbb");
                got_a = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("a receive failed: {err}"),
        }
    }
    let recv_a = got_a.expect("a did not receive");
    let recv_b = got_b.expect("b did not receive");
    let mut file_a = unsafe { std::fs::File::from_raw_handle(recv_a.as_raw_fd() as _) };
    let mut file_b = unsafe { std::fs::File::from_raw_handle(recv_b.as_raw_fd() as _) };
    std::mem::forget(recv_a);
    std::mem::forget(recv_b);
    file_a.seek(SeekFrom::Start(0)).unwrap();
    file_b.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 6];
    file_a.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"side-b");
    file_b.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"side-a");
    let _ = std::fs::remove_file(path_a);
    let _ = std::fs::remove_file(path_b);
}

#[test]
fn c_and_rust_exchange_handles_together() {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::os::windows::io::FromRawHandle;
    use wawona_portable_io::{AsRawFd, UnixListener};
    let exe = compile_c_peer();
    let dir = std::env::temp_dir().join(format!(
        "wawona-c-bidir-{}",
        wawona_portable_io::current_pid()
    ));
    let _ = std::fs::create_dir_all(&dir);
    let socket_path = dir.join("peer.sock");
    let file_path = dir.join("payload.tmp");
    let mut file = std::fs::File::create(&file_path).unwrap();
    file.write_all(b"from-c").unwrap();
    drop(file);
    let listener = UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = std::process::Command::new(&exe)
        .arg("bidir")
        .arg(&socket_path)
        .arg(&file_path)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stream = accept_peer(&listener);
    let host = Socket::from(stream);
    let (path, fd, _) = open_payload("c-bidir", b"from-rust");
    host.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    drop(fd);
    let mut buf = [0u8; 16];
    let mut fds = VecDeque::new();
    let mut got = None;
    for _ in 0..200 {
        match host.rcv_msg(&mut buf, &mut fds) {
            Ok(n) => {
                assert_eq!(&buf[..n], b"cfd");
                got = fds.pop_front();
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(err) => panic!("bidir receive failed: {err}"),
        }
    }
    let received = got.expect("C handle was not received");
    let mut transferred = unsafe { std::fs::File::from_raw_handle(received.as_raw_fd() as _) };
    std::mem::forget(received);
    transferred.seek(SeekFrom::Start(0)).unwrap();
    let mut body = [0u8; 6];
    transferred.read_exact(&mut body).unwrap();
    assert_eq!(&body, b"from-c");
    assert!(child.wait().unwrap().success());
    let mut text = String::new();
    child.stdout.take().unwrap().read_to_string(&mut text).unwrap();
    assert_eq!(text, "from-rust");
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_dir_all(dir);
}

fn drain_peer(peer: &mut UnixStream, raw: &mut Vec<u8>) {
    use std::io::Read;
    loop {
        let mut chunk = [0u8; 8192];
        match peer.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => panic!("peer drain failed: {err}"),
        }
    }
}

fn handle_seq(raw: &[u8]) -> Option<u32> {
    let mut off = 0usize;
    while off + 20 <= raw.len() {
        let payload_len = u32::from_ne_bytes(raw[off + 4..off + 8].try_into().unwrap()) as usize;
        let fd_count = u32::from_ne_bytes(raw[off + 8..off + 12].try_into().unwrap()) as usize;
        let frame_seq = u32::from_ne_bytes(raw[off + 16..off + 20].try_into().unwrap());
        let frame_len = 20 + payload_len + fd_count * 8;
        if off + frame_len > raw.len() {
            break;
        }
        if fd_count > 0 {
            return Some(frame_seq);
        }
        off += frame_len;
    }
    None
}

#[test]
fn ack_consumed_on_receive_is_not_reopened_before_send_retry() {
    use std::io::Write;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let mut peer = right;
    let payload = [b'z'; 4096];
    let (path, fd, _) = open_payload("ack-before-retry", b"retry");
    let mut raw = Vec::new();
    let mut blocked = false;
    for _ in 0..64 {
        let mut filler_blocked = false;
        for _ in 0..8192 {
            match sender.send_msg(&payload, &[]) {
                Ok(_) => {}
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    filler_blocked = true;
                    break;
                }
                Err(err) => panic!("fill failed: {err}"),
            }
        }
        assert!(filler_blocked, "filler send did not apply backpressure");
        let finish = std::time::Instant::now();
        let mut filler_done = false;
        while finish.elapsed() < std::time::Duration::from_secs(2) {
            use std::io::Read;
            let mut one = [0u8; 1];
            match peer.read(&mut one) {
                Ok(1) => raw.push(one[0]),
                Ok(_) => {}
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(err) => panic!("peer drain failed: {err}"),
            }
            match sender.send_msg(&payload, &[]) {
                Ok(_) => {
                    filler_done = true;
                    break;
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {}
                Err(err) => panic!("filler completion failed: {err}"),
            }
        }
        assert!(filler_done, "queued filler frame did not finish");
        match sender.send_msg(&[b'h'; 65536], std::slice::from_ref(&fd)) {
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                blocked = true;
                break;
            }
            Err(err) => panic!("handle send failed: {err}"),
        }
    }
    assert!(blocked, "handle frame was not left queued");
    let start = std::time::Instant::now();
    let mut seq = None;
    while start.elapsed() < std::time::Duration::from_secs(2) {
        drain_peer(&mut peer, &mut raw);
        seq = handle_seq(&raw);
        let mut buf = [0u8; 8];
        let mut fds = VecDeque::new();
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {}
            Err(err) => panic!("flush receive failed: {err}"),
            Ok(_) => panic!("sender received an unexpected payload"),
        }
        if seq.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let seq = seq.expect("handle frame was not written");
    peer.write_all(&ack_frame(wawona_portable_io::current_pid(), seq))
        .unwrap();
    let mut buf = [0u8; 8];
    let mut fds = VecDeque::new();
    for _ in 0..40 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => panic!("ack receive failed: {err}"),
            Ok(_) => panic!("sender received an unexpected payload"),
        }
    }
    for _ in 0..5 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {}
            other => panic!("receive after ack failed: {other:?}"),
        }
    }
    let retry = sender.send_msg(&[b'h'; 65536], std::slice::from_ref(&fd));
    assert!(retry.is_ok(), "send retry after acknowledgement failed: {retry:?}");
    peer.write_all(&ack_frame(wawona_portable_io::current_pid(), seq))
        .unwrap();
    let mut failed = false;
    for _ in 0..40 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(_) => {
                failed = true;
                break;
            }
            Ok(_) => panic!("reopened acknowledgement was accepted"),
        }
    }
    assert!(failed, "duplicate ack after receive was accepted");
    drop(fd);
    let _ = std::fs::remove_file(path);
}

#[test]
fn partial_ack_waits_until_the_frame_is_complete() {
    use std::io::Read;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let sender = Socket::from(left);
    let mut peer = right;
    let (path, fd, _) = open_payload("partial-ack-frame", b"partack");
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    let mut raw = Vec::new();
    let start = std::time::Instant::now();
    while raw.len() < 30 && start.elapsed() < std::time::Duration::from_secs(2) {
        let mut chunk = [0u8; 64];
        match peer.read(&mut chunk) {
            Ok(n) if n > 0 => raw.extend_from_slice(&chunk[..n]),
            Ok(_) => break,
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("frame read failed: {err}"),
        }
    }
    assert!(raw.len() >= 30, "handle frame was not written");
    let seq = u32::from_ne_bytes(raw[16..20].try_into().unwrap());
    let ack = ack_frame(wawona_portable_io::current_pid(), seq);
    peer.write_all(&ack[..10]).unwrap();
    let mut buf = [0u8; 8];
    let mut fds = VecDeque::new();
    let partial = sender.rcv_msg(&mut buf, &mut fds).unwrap_err();
    assert_eq!(partial.kind(), ErrorKind::WouldBlock);
    sender
        .send_msg(b"still-open", &[])
        .expect("partial acknowledgement closed the socket");
    peer.write_all(&ack[10..]).unwrap();
    for _ in 0..40 {
        match sender.rcv_msg(&mut buf, &mut fds) {
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => panic!("completed acknowledgement failed: {err}"),
            Ok(_) => panic!("sender received an unexpected payload"),
        }
    }
    drop(fd);
    let _ = std::fs::remove_file(path);
}

#[test]
fn pending_ack_flushes_without_a_following_message() {
    use std::io::Read;
    use wayland_backend::rs::socket::BufferedSocket;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let socket = Socket::from(left);
    let payload = [b'q'; 4096];
    let mut blocked = false;
    for _ in 0..4096 {
        match socket.send_msg(&payload, &[]) {
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                blocked = true;
                break;
            }
            Err(err) => panic!("fill failed: {err}"),
        }
    }
    assert!(blocked);
    let mut buffered = BufferedSocket::new(socket, None);
    let sender = Socket::from(right.try_clone().unwrap());
    let mut peer = right;
    let (path, fd, _) = open_payload("flush-ack", b"flush");
    sender.send_msg(b"fd", std::slice::from_ref(&fd)).unwrap();
    let mut saw_frame = false;
    for _ in 0..40 {
        match buffered.fill_incoming_buffers() {
            Ok(()) => {
                saw_frame = true;
                break;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("incoming fill failed: {err}"),
        }
    }
    assert!(saw_frame);
    let mut drained = Vec::new();
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(2) {
        let mut chunk = [0u8; 8192];
        match peer.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => drained.extend_from_slice(&chunk[..n]),
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => panic!("drain failed: {err}"),
        }
    }
    let flushed = buffered.flush();
    assert!(
        flushed.is_ok() || flushed.as_ref().unwrap_err().kind() == ErrorKind::WouldBlock,
        "flush failed: {flushed:?}"
    );
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(2) {
        let mut chunk = [0u8; 256];
        match peer.read(&mut chunk) {
            Ok(n) if n > 0 => drained.extend_from_slice(&chunk[..n]),
            Ok(_) => break,
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                if drained.windows(20).any(|window| {
                    window[4..8] == 0u32.to_ne_bytes() && window[0..4] == MAGIC.to_ne_bytes()
                }) {
                    break;
                }
                let _ = buffered.flush();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(err) => panic!("ack read failed: {err}"),
        }
    }
    assert!(
        drained.windows(8).any(|window| {
            window[0..4] == MAGIC.to_ne_bytes() && window[4..8] == 0u32.to_ne_bytes()
        }),
        "pending acknowledgement was not flushed"
    );
    drop(fd);
    let _ = std::fs::remove_file(path);
}

#[test]
fn oversized_ack_queue_returns_would_block() {
    use std::io::Write;
    use wawona_portable_io::AsRawFd;
    let (left, right) = UnixStream::pair().unwrap();
    left.set_nonblocking(true).unwrap();
    right.set_nonblocking(true).unwrap();
    let receiver = Socket::from(left);
    let mut peer = right;
    let payload = [b'b'; 4096];
    for _ in 0..4096 {
        match receiver.send_msg(&payload, &[]) {
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::WouldBlock => break,
            Err(err) => panic!("fill failed: {err}"),
        }
    }
    let (path, fd, _) = open_payload("ack-bound", b"bound");
    let mut blocked = false;
    for seq in 1..80000u32 {
        let bytes = frame_seq(
            wawona_portable_io::current_pid(),
            seq,
            b"fd",
            &[fd.as_raw_fd() as u64],
        );
        if peer.write_all(&bytes).is_err() {
            break;
        }
        let mut buf = [0u8; 16];
        let mut fds = VecDeque::new();
        match receiver.rcv_msg(&mut buf, &mut fds) {
            Ok(_) => {
                for received in fds.drain(..) {
                    drop(received);
                }
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                blocked = true;
                break;
            }
            Err(err) => panic!("bounded receive failed: {err}"),
        }
    }
    assert!(blocked, "acknowledgement queue grew without bound");
    drop(fd);
    let _ = std::fs::remove_file(path);
}
