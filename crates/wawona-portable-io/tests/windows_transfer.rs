#![cfg(windows)]

use std::io::{ErrorKind, Write};
use std::os::windows::io::FromRawHandle;
use std::time::{Duration, Instant};

use wawona_portable_io::{pipe, read_transfer, FromRawFd, IntoRawFd, OwnedFd};

fn owned_file(handle: std::os::windows::io::RawHandle) -> OwnedFd {
    unsafe { OwnedFd::from_raw_fd(handle as isize) }
}

#[test]
fn producer_pause_does_not_complete_before_eof() {
    let (reader, writer) = pipe().expect("pipe");
    let writer_file = unsafe { std::fs::File::from_raw_handle(writer.into_raw_fd() as _) };
    let reader_handle = reader.into_raw_fd();
    let started = Instant::now();
    let reader_thread = std::thread::spawn(move || {
        let reader = owned_file(reader_handle as _);
        read_transfer(reader, 1024)
    });

    let mut writer_file = writer_file;
    writer_file.write_all(b"hello ").unwrap();
    std::thread::sleep(Duration::from_millis(350));
    assert!(
        !reader_thread.is_finished(),
        "transfer finished before the writer closed"
    );
    writer_file.write_all(b"world").unwrap();
    drop(writer_file);

    let body = reader_thread.join().expect("reader").expect("transfer");
    assert_eq!(body, b"hello world");
    assert!(started.elapsed() >= Duration::from_millis(350));
}

#[test]
fn open_writer_does_not_complete_a_partial_transfer() {
    let (reader, writer) = pipe().expect("pipe");
    let mut writer_file = unsafe { std::fs::File::from_raw_handle(writer.into_raw_fd() as _) };
    writer_file.write_all(b"partial").unwrap();
    // Leave the writer open so the reader cannot see EOF, then drop the reader
    // side's wait by closing the reader from the transfer after a short bound.
    // The public API waits for EOF, so this case uses a writer that stays open
    // only until the assertion thread observes that no success was returned.
    let reader_handle = reader.into_raw_fd();
    let reader_thread = std::thread::spawn(move || {
        let reader = owned_file(reader_handle as _);
        read_transfer(reader, 1024)
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !reader_thread.is_finished(),
        "open writer produced a completed transfer"
    );
    drop(writer_file);
    let body = reader_thread.join().expect("reader").expect("eof transfer");
    assert_eq!(body, b"partial");
}

#[test]
fn oversized_transfer_fails_closed() {
    let (reader, writer) = pipe().expect("pipe");
    let mut writer_file = unsafe { std::fs::File::from_raw_handle(writer.into_raw_fd() as _) };
    writer_file.write_all(&[b'x'; 8]).unwrap();
    drop(writer_file);
    let err = read_transfer(reader, 4).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::InvalidData);
}
