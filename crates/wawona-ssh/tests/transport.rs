//! Private ephemeral fixture; never uses or edits the user's keys/sshd config.
use russh::keys::{PrivateKey, PublicKey};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use tokio::{io::AsyncReadExt, net::TcpListener, time::timeout};
use wawona_ssh::{BridgeTunnel, Error};

fn key(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let status = Command::new("ssh-keygen")
        .args(["-q", "-N", "", "-t", "ed25519", "-f"])
        .arg(&path)
        .status()
        .expect("test-only ssh-keygen");
    assert!(status.success());
    path
}
fn private(path: &Path) -> PrivateKey {
    russh::keys::load_secret_key(path, None).expect("generated test private key")
}
fn public(path: &Path) -> PublicKey {
    private(path).public_key().clone()
}

#[tokio::test]
async fn cancel_during_handshake_closes_socket() {
    timeout(Duration::from_secs(5), async {
        let dir = tempfile::tempdir().unwrap();
        let host = key(dir.path(), "host");
        let user = key(dir.path(), "user");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let peer = tokio::spawn(async move {
            let (mut conn, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            timeout(Duration::from_secs(2), conn.read_to_end(&mut bytes))
                .await
                .unwrap()
                .unwrap();
            assert!(bytes.starts_with(b"SSH-"));
        });
        let result = timeout(
            Duration::from_millis(200),
            BridgeTunnel::connect(addr, "fixture", public(&host), private(&user), 4242),
        )
        .await;
        assert!(
            result.is_err(),
            "handshake should be pending before cancellation"
        );
        peer.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn invalid_inputs_refuse_before_network() {
    let dir = tempfile::tempdir().unwrap();
    let host = key(dir.path(), "host");
    let user = key(dir.path(), "user");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    for (username, port) in [("", 4242), ("bad\nuser", 4242), ("fixture", 0)] {
        assert!(matches!(
            BridgeTunnel::connect(
                listener.local_addr().unwrap(),
                username,
                public(&host),
                private(&user),
                port
            )
            .await,
            Err(Error::InvalidInput)
        ));
    }
    assert!(
        timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );
}

#[cfg(target_os = "linux")]
mod openssh {
    use super::*;
    use std::{
        net::{SocketAddr, TcpListener as StdListener},
        process::{Child, Stdio},
    };
    use tokio::{io::AsyncWriteExt, net::TcpStream, time::sleep};

    struct Server {
        child: Child,
        addr: SocketAddr,
        _dir: tempfile::TempDir,
        log: PathBuf,
        host: PathBuf,
        trusted: PathBuf,
        wrong: PathBuf,
        rotated: PathBuf,
        username: String,
    }
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
    impl Server {
        async fn start(bridge_port: u16) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let host = key(dir.path(), "host");
            let trusted = key(dir.path(), "trusted");
            let wrong = key(dir.path(), "wrong");
            let rotated = key(dir.path(), "rotated");
            let user = Command::new("id").arg("-un").output().unwrap();
            assert!(user.status.success());
            let username = String::from_utf8(user.stdout).unwrap().trim().to_owned();
            assert_ne!(
                username, "root",
                "fixture must run as an unprivileged account"
            );
            let addr = StdListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap();
            let config = dir.path().join("sshd_config");
            let log = dir.path().join("sshd.log");
            std::fs::write(&config, format!("Port {}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}/pid\nAuthorizedKeysFile {}.pub\nStrictModes no\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nPubkeyAuthentication yes\nPermitRootLogin no\nAllowTcpForwarding local\nPermitOpen 127.0.0.1:{}\nAllowAgentForwarding no\nX11Forwarding no\nPermitTTY no\nForceCommand /bin/false\nRekeyLimit 64K\nLogLevel DEBUG1\n", addr.port(), host.display(), dir.path().display(), trusted.display(), bridge_port)).unwrap();
            let child = Command::new("/usr/sbin/sshd")
                .args(["-D", "-e", "-f"])
                .arg(&config)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(std::fs::File::create(&log).unwrap())
                .spawn()
                .expect("hosted test-only OpenSSH server");
            let mut server = Self {
                child,
                addr,
                _dir: dir,
                log,
                host,
                trusted,
                wrong,
                rotated,
                username,
            };
            for _ in 0..100 {
                if TcpStream::connect(addr).await.is_ok() {
                    return server;
                }
                assert!(
                    server.child.try_wait().unwrap().is_none(),
                    "sshd failed: {}",
                    std::fs::read_to_string(&server.log).unwrap_or_default()
                );
                sleep(Duration::from_millis(30)).await;
            }
            panic!(
                "sshd startup timed out: {}",
                std::fs::read_to_string(&server.log).unwrap_or_default()
            );
        }
        async fn tunnel(&self, host: &Path, user: &Path, port: u16) -> Result<BridgeTunnel, Error> {
            BridgeTunnel::connect(self.addr, &self.username, public(host), private(user), port)
                .await
        }
    }
    #[tokio::test]
    async fn authenticates_forwards_rekeys_and_closes_real_openssh() {
        timeout(Duration::from_secs(60), async {
            let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = echo.local_addr().unwrap().port();
            let denied = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let server = Server::start(port).await;
            assert!(matches!(server.tunnel(&server.rotated, &server.trusted,port).await, Err(Error::HostKeyRejected)));
            assert!(matches!(server.tunnel(&server.host,&server.wrong,port).await,Err(Error::AuthenticationRejected)));
            assert!(server.tunnel(&server.host,&server.trusted,denied.local_addr().unwrap().port()).await.is_err());
            assert!(timeout(Duration::from_millis(100),echo.accept()).await.is_err());
            assert!(timeout(Duration::from_millis(100),denied.accept()).await.is_err());
            let pre_roundtrip_keys = std::fs::read_to_string(&server.log).unwrap().matches("SSH2_MSG_NEWKEYS sent").count();
            let expected: Vec<u8> = (0..512*1024).map(|n| (n%251) as u8).collect();
            let peer = tokio::spawn(async move {
                let (mut socket,_) = echo.accept().await.unwrap();
                let mut data = vec![0u8;512*1024];
                socket.read_exact(&mut data).await.unwrap(); assert!(data.iter().enumerate().all(|(i,b)| *b==(i%251) as u8));
                socket.write_all(&data).await.unwrap(); socket.flush().await.unwrap();
                let mut byte=[0]; assert_eq!(socket.read(&mut byte).await.unwrap(),0);
            });
            let mut tunnel=server.tunnel(&server.host,&server.trusted,port).await.unwrap();
            tunnel.stream().write_all(&expected).await.unwrap(); tunnel.stream().flush().await.unwrap();
            let mut received=vec![0;expected.len()]; tunnel.stream().read_exact(&mut received).await.unwrap(); assert_eq!(received,expected);
            tunnel.close().await.unwrap(); timeout(Duration::from_secs(5),peer).await.unwrap().unwrap();
            let log=std::fs::read_to_string(&server.log).unwrap();
            assert!(log.matches("SSH2_MSG_NEWKEYS sent").count()>=pre_roundtrip_keys+2, "server did not record rekey in the positive connection");
            println!("real OpenSSH pinned host, auth negatives, PermitOpen denial, 512 KiB roundtrip, rekey and peer EOF verified");
        }).await.unwrap();
    }

    #[tokio::test]
    async fn actual_wawona_websocket_grant_and_png_over_ssh() {
        use futures_util::{SinkExt, StreamExt};
        use std::io::{Cursor, Write};
        use tokio_tungstenite::tungstenite::Message;
        struct Fixture(Child);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        timeout(Duration::from_secs(60), async {
            let binary = std::env::var_os("WAWONA_BRIDGE_FIXTURE").expect("build pinned browser_fixture first");
            let dir = tempfile::tempdir().unwrap();
            let log = dir.path().join("bridge.log");
            // Synthetic grant confined to the private fixture, never a live credential.
            const GRANT: &str = "fixture-only-grant-1234567890abcdef";
            let child = Command::new(binary).env("WAWONA_WS_TOKEN", GRANT).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(std::fs::File::create(&log).unwrap()).spawn().unwrap();
            let mut fixture = Fixture(child);
            let mut port = None;
            for _ in 0..100 {
                let text = std::fs::read_to_string(&log).unwrap_or_default();
                port = text.lines().find_map(|line| line.split_once("ws listening ws://127.0.0.1:").and_then(|(_, rest)| rest.split('/').next()?.parse::<u16>().ok()));
                if port.is_some() {break;}
                assert!(fixture.0.try_wait().unwrap().is_none(), "bridge fixture exited");
                sleep(Duration::from_millis(30)).await;
            }
            let port=port.expect("real bridge listener");
            let server = Server::start(port).await;
            let mut denied = server.tunnel(&server.host,&server.trusted,port).await.unwrap();
            assert!(matches!(denied.websocket("apple-container", "wrong-fixture-grant-abcdefghijk").await, Err(Error::BridgeGrantRejected)));
            // The SSH channel is not re-used after a failed WebSocket upgrade.
            drop(denied);
            let mut tunnel=server.tunnel(&server.host,&server.trusted,port).await.unwrap();
            let mut ws=tunnel.websocket("apple-container",GRANT).await.unwrap();
            let first=ws.next().await.unwrap().unwrap().into_text().unwrap();
            let welcome:serde_json::Value=serde_json::from_str(&first).unwrap();
            assert_eq!(welcome["type"],"welcome");assert_eq!(welcome["session"],"apple-container");assert_eq!(welcome["input"],"unsupported");
            assert_eq!(welcome["pointer_available"],false);
            let stdin=fixture.0.stdin.as_mut().unwrap();write!(stdin,"1 45 67 89 255\n").unwrap();stdin.flush().unwrap();
            let bytes=loop {
                match ws.next().await.unwrap().unwrap() {Message::Binary(bytes)=>break bytes,Message::Ping(p)=>ws.send(Message::Pong(p)).await.unwrap(),_=>{}}
            };
            let mut reader=png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
            let mut rgba=vec![0;reader.output_buffer_size().unwrap()];
            let frame=reader.next_frame(&mut rgba).unwrap();
            assert_eq!((frame.width,frame.height),(32,24));
            assert_eq!(frame.color_type,png::ColorType::Rgba);
            assert!(rgba[..frame.buffer_size()].chunks_exact(4).all(|pixel|pixel==[89,67,45,255]));
            ws.close(None).await.unwrap();drop(ws);tunnel.close().await.unwrap();
            println!("real Wawona WsHub over OpenSSH: denied wrong grant, authenticated welcome, read-only scope, 32x24 exact RGBA frame and close");
        }).await.unwrap();
    }
}
