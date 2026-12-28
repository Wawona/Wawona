//! In-process authenticated SSH transport for Wawona Bridge. This crate owns
//! no system sshd, executable, credential store, or trust-on-first-use policy.
#![forbid(unsafe_code)]

use russh::{
    client,
    keys::{Algorithm, PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate},
};
use std::{
    io,
    net::{Shutdown, SocketAddr, TcpStream as StdTcpStream},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const HANDSHAKE_LIMIT: Duration = Duration::from_secs(15);
const CLOSE_LIMIT: Duration = Duration::from_secs(3);

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidInput,
    Io,
    HostKeyRejected,
    Ssh,
    Timeout,
    AuthenticationRejected,
    BridgeGrantRejected,
    WebSocket,
}
impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}
impl From<russh::Error> for Error {
    fn from(value: russh::Error) -> Self {
        if matches!(value, russh::Error::UnknownKey) {
            Self::HostKeyRejected
        } else {
            Self::Ssh
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidInput => "invalid SSH input",
            Self::Io => "SSH socket error",
            Self::HostKeyRejected => "SSH host key rejected",
            Self::Ssh => "SSH protocol error",
            Self::Timeout => "SSH deadline exceeded",
            Self::AuthenticationRejected => "SSH authentication rejected",
            Self::BridgeGrantRejected => "Wawona bridge grant rejected",
            Self::WebSocket => "Wawona bridge WebSocket error",
        })
    }
}
impl std::error::Error for Error {}

struct PinnedHost(PublicKeyOrCertificate);
impl client::Handler for PinnedHost {
    type Error = russh::Error;
    async fn check_server_key(
        &mut self,
        received: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(received == &self.0)
    }
    async fn check_server_key_rekey(
        &mut self,
        key: client::RekeyServerKey<'_>,
    ) -> Result<bool, Self::Error> {
        Ok(key.presented == &self.0 && key.presented == key.previous)
    }
}

// A duplicated socket owner deliberately shuts down the underlying socket
// even if the Russh task has not completed when the caller cancels/drops.
struct SocketGuard(StdTcpStream);
impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// Exactly one authenticated direct-TCPIP channel to the remote host's
/// loopback Wawona bridge. No arbitrary target, command, shell or agent forwarding.
#[must_use]
pub struct BridgeTunnel {
    channel: russh::ChannelStream<client::Msg>,
    session: client::Handle<PinnedHost>,
    _socket: SocketGuard,
    bridge_port: u16,
}
impl BridgeTunnel {
    /// The caller must resolve the endpoint and supply a previously verified
    /// host key and a private key from secure storage. Initial supported key
    /// family is Ed25519, with other families admitted only after proof.
    pub async fn connect(
        endpoint: SocketAddr,
        username: &str,
        host_pin: PublicKey,
        user_key: PrivateKey,
        bridge_port: u16,
    ) -> Result<Self, Error> {
        if username.is_empty()
            || username.len() > 255
            || username.chars().any(char::is_control)
            || endpoint.port() == 0
            || bridge_port == 0
            || host_pin.algorithm() != Algorithm::Ed25519
            || user_key.algorithm() != Algorithm::Ed25519
        {
            return Err(Error::InvalidInput);
        }
        timeout(HANDSHAKE_LIMIT, async {
            let socket = TcpStream::connect(endpoint).await?.into_std()?;
            let guard = SocketGuard(socket.try_clone()?);
            socket.set_nodelay(true)?;
            let socket = TcpStream::from_std(socket)?;
            let mut config = client::Config::default();
            config.window_size = 256 * 1024;
            config.maximum_packet_size = 32 * 1024;
            config.channel_buffer_size = 8;
            config.max_channels = 1;
            config.inactivity_timeout = Some(Duration::from_secs(60));
            config.keepalive_interval = Some(Duration::from_secs(15));
            config.keepalive_max = 2;
            let mut session =
                client::connect_stream(Arc::new(config), socket, PinnedHost(host_pin.into()))
                    .await?;
            let result = session
                .authenticate_publickey(
                    username,
                    PrivateKeyWithHashAlg::new(Arc::new(user_key), None),
                )
                .await?;
            if !result.success() {
                return Err(Error::AuthenticationRejected);
            }
            let channel = session
                .channel_open_direct_tcpip("127.0.0.1", u32::from(bridge_port), "127.0.0.1", 0)
                .await?
                .into_stream();
            Ok(Self {
                channel,
                session,
                _socket: guard,
                bridge_port,
            })
        })
        .await
        .map_err(|_| Error::Timeout)?
    }
    /// Pass this byte stream to the bridge protocol layer. Authentication of
    /// Wawona's protocol/seat access is still required above this transport.
    pub fn stream(&mut self) -> &mut (impl AsyncRead + AsyncWrite + Unpin) {
        &mut self.channel
    }
    /// Open the authenticated Wawona WebSocket protocol on the already secured
    /// remote loopback channel. The grant is a header, never a URL or log.
    /// The caller retains ownership of the SSH tunnel and its cancellation.
    pub async fn websocket(
        &mut self,
        session: &str,
        grant: &str,
    ) -> Result<tokio_tungstenite::WebSocketStream<&mut russh::ChannelStream<client::Msg>>, Error>
    {
        use tokio_tungstenite::tungstenite::{
            client::IntoClientRequest,
            http::{HeaderValue, header::AUTHORIZATION},
            protocol::WebSocketConfig,
        };
        if session.is_empty()
            || session.len() > 64
            || session.contains("..")
            || !session
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            || !(16..=256).contains(&grant.len())
            || !grant.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Error::InvalidInput);
        }
        let mut request = format!("ws://127.0.0.1:{}/ws/{session}", self.bridge_port)
            .into_client_request()
            .map_err(|_| Error::InvalidInput)?;
        let mut authorization =
            HeaderValue::from_str(&format!("Bearer {grant}")).map_err(|_| Error::InvalidInput)?;
        authorization.set_sensitive(true);
        request.headers_mut().insert(AUTHORIZATION, authorization);
        // Bound the incoming encoded frame and message, and the write queue.
        let config = WebSocketConfig::default()
            .max_message_size(Some(65 * 1024 * 1024))
            .max_frame_size(Some(65 * 1024 * 1024))
            .max_write_buffer_size(1024 * 1024);
        let result = timeout(
            HANDSHAKE_LIMIT,
            tokio_tungstenite::client_async_with_config(request, &mut self.channel, Some(config)),
        )
        .await
        .map_err(|_| Error::Timeout)?;
        match result {
            Ok((socket, _)) => Ok(socket),
            Err(tokio_tungstenite::tungstenite::Error::Http(response))
                if matches!(response.status().as_u16(), 401 | 403) =>
            {
                Err(Error::BridgeGrantRejected)
            }
            Err(_) => Err(Error::WebSocket),
        }
    }

    pub async fn close(mut self) -> Result<(), Error> {
        timeout(CLOSE_LIMIT, async {
            self.channel.shutdown().await?;
            self.session
                .disconnect(russh::Disconnect::ByApplication, "", "")
                .await?;
            match (&mut self.session).await {
                Ok(()) | Err(russh::Error::Disconnect) => Ok(()),
                Err(e) => Err(e.into()),
            }
        })
        .await
        .map_err(|_| Error::Timeout)?
    }
}
