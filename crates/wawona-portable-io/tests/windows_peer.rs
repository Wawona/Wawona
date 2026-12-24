#![cfg(windows)]

use std::os::windows::io::AsRawHandle;
use wawona_portable_io::{current_pid, duplicate_into_pid, peer_pid, AsRawFd, UnixStream};

#[test]
fn peer_pid_matches_the_connected_process() {
    let (client, server) = UnixStream::pair().expect("socket pair");
    assert_eq!(
        peer_pid(client.as_raw_fd()).expect("client peer"),
        current_pid()
    );
    assert_eq!(
        peer_pid(server.as_raw_fd()).expect("server peer"),
        current_pid()
    );
}

#[test]
fn concurrent_socket_pairs_do_not_share_a_path() {
    let threads: Vec<_> = (0..8)
        .map(|_| {
            std::thread::spawn(|| {
                let (client, server) = UnixStream::pair().expect("socket pair");
                assert_eq!(
                    peer_pid(client.as_raw_fd()).expect("client peer"),
                    current_pid()
                );
                assert_eq!(
                    peer_pid(server.as_raw_fd()).expect("server peer"),
                    current_pid()
                );
            })
        })
        .collect();
    for thread in threads {
        thread.join().expect("pair thread");
    }
}

#[test]
fn duplicate_into_peer_creates_a_live_handle() {
    let (client, _server) = UnixStream::pair().expect("socket pair");
    let peer = peer_pid(client.as_raw_fd()).expect("peer");
    let path = std::env::temp_dir().join(format!("wawona-peer-{}.tmp", current_pid()));
    let file = std::fs::File::create(&path).expect("temp file");
    let remote = duplicate_into_pid(peer, file.as_raw_handle() as isize).expect("duplicate");
    assert_ne!(remote, 0);
    wawona_portable_io::close_in_pid(peer, remote).expect("close remote");
    let _ = std::fs::remove_file(path);
}
