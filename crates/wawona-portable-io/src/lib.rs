//! Portable descriptors and local sockets.
//!
//! Unix builds re-export the standard types so existing Wayland code keeps the
//! same `OwnedFd` and `UnixStream`. Windows builds provide handle-backed types
//! with the same method names the Wayland crates already call.

#![allow(clippy::missing_safety_doc)]

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(any(unix, windows)))]
compile_error!("wawona-portable-io supports Unix and Windows hosts");

#[cfg(test)]
mod tests {
    use super::{pipe, write_all_deadline};
    use std::time::{Duration, Instant};

    #[test]
    fn stalled_reader_times_out_and_later_write_succeeds() {
        let (reader, writer) = pipe().expect("pipe");
        let started = Instant::now();
        let err = write_all_deadline(writer, &vec![7u8; 256 * 1024], Duration::from_millis(200))
            .expect_err("unread pipe must time out");
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
        drop(reader);

        let (reader, writer) = pipe().expect("pipe");
        let payload = b"after-release";
        let reader_thread = std::thread::spawn(move || {
            crate::read_transfer(reader, 64).expect("read")
        });
        write_all_deadline(writer, payload, Duration::from_secs(2)).expect("write");
        assert_eq!(reader_thread.join().expect("join"), payload);
    }
}
