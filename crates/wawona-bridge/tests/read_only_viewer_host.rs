//! Real Wawona bridge-host wire compatibility for the reusable native viewer.
//! Uses a synthetic two-pixel producer; actual Wayland producer evidence is
//! separate and must not be inferred from this test.
#![cfg(all(unix, feature = "read-only-viewer"))]
use std::{
    net::TcpListener,
    os::unix::{fs::{DirBuilderExt, PermissionsExt}, net::UnixStream},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use wawona_bridge::{
    read_only_viewer::{self, CpuFrame},
    BufferKind, ProducerSession, SharedPool, SurfaceCommit,
};
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn actual_host_authentication_and_shared_pool_frame() {
    let temp = tempfile::tempdir().unwrap();
    // The shared v2 host deliberately refuses a publicly accessible pool/socket parent.
    // Create the fixture directory atomically with private permissions, not a later chmod.
    let runtime = temp.path().join("private");
    std::fs::DirBuilder::new().mode(0o700).create(&runtime).unwrap();
    assert_eq!(std::fs::metadata(&runtime).unwrap().permissions().mode() & 0o777, 0o700);
    let control = runtime.join("bridge.sock");
    let pool = runtime.join("pool");
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let token = "synthetic_native_fixture_only";
    let host_log = temp.path().join("host.log");
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_wawona-bridge-host"))
            .args([
                "--control",
                control.to_str().unwrap(),
                "--pool",
                pool.to_str().unwrap(),
                "--shm-size-mb",
                "1",
                "--ws",
                &format!("127.0.0.1:{port}"),
                "--ws-session",
                "desktop-linux",
                "--ws-token",
                token,
            ])
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&host_log).unwrap())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = loop {
        if let Ok(socket) = UnixStream::connect(&control) {
            break socket;
        }
        assert!(
            server.0.try_wait().unwrap().is_none(),
            "bridge host exited: {}",
            std::fs::read_to_string(&host_log).unwrap_or_default()
        );
        assert!(Instant::now() < deadline, "actual host control unavailable");
        thread::sleep(Duration::from_millis(20));
    };
    let mut shared = SharedPool::create_or_open(&pool, 1024 * 1024).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    stream.set_write_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut producer=ProducerSession::connect(stream,shared.size()).unwrap();
    producer.submit(&mut shared, SurfaceCommit {
        surface_id:1,width:2,height:1,stride:8,pool_offset:0,kind:BufferKind::ShmArgb8888,frame_seq:1,
    }, &[33,22,11,255,66,55,44,255]).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let guard = stop.clone();
    // Wake a disconnected observer rather than hang a test indefinitely.
    let timeout = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !guard.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        guard.store(true, Ordering::Release);
    });
    let mut seen = None;
    let mut authenticated = false;
    let result = read_only_viewer::receive(
        &format!("ws://127.0.0.1:{port}/ws/desktop-linux"),
        "desktop-linux",
        token,
        &stop,
        || authenticated = true,
        |frame| {
            seen = Some(frame);
            false
        },
    );
    stop.store(true, Ordering::Release);
    timeout.join().unwrap();
    assert_eq!(result, Ok(()));
    assert!(authenticated);
    assert_eq!(
        seen,
        Some(CpuFrame {
            width: 2,
            height: 1,
            rgba: vec![11, 22, 33, 255, 44, 55, 66, 255]
        })
    );
    let wrong = AtomicBool::new(false);
    assert_eq!(
        read_only_viewer::receive(
            &format!("ws://127.0.0.1:{port}/ws/desktop-linux"),
            "desktop-linux",
            "wrong_synthetic_token",
            &wrong,
            || panic!("invalid token authenticated"),
            |_| panic!("invalid token frame")
        ),
        Err(read_only_viewer::ViewerError::Authentication)
    );
}
