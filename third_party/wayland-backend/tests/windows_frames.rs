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
