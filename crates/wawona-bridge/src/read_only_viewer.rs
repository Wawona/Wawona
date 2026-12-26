//! Authenticated read-only Wawona WebSocket viewer transport.
//! Native hosts and test harnesses share this implementation. Plain WS is
//! deliberately confined to literal loopback (or localhost mapped to loopback);
//! remote peers require an independently authenticated tunnel. No credential
//! is retained in a URL, diagnostic, frame or persistent profile.
use std::{
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tungstenite::{
    client::IntoClientRequest,
    http::{header::SEC_WEBSOCKET_PROTOCOL, HeaderValue, Uri},
    protocol::{Message, WebSocketConfig},
};

pub const MAX_DIMENSION: u32 = 4096;
pub const MAX_PNG_BYTES: usize = 65 * 1024 * 1024;
const MAX_RGBA_BYTES: usize = 64 * 1024 * 1024;
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
const IO_POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewerError {
    InvalidEndpoint,
    InvalidToken,
    Unavailable,
    Authentication,
    InvalidFrame,
    Closed,
}
impl std::fmt::Display for ViewerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidEndpoint => "Use the selected session's loopback WebSocket endpoint (remote through an authenticated tunnel).",
            Self::InvalidToken => "Enter a 16–256 character URL-safe session token.",
            Self::Unavailable => "Bridge connection unavailable.",
            Self::Authentication => "Bridge session authentication failed.",
            Self::InvalidFrame => "Bridge sent an invalid or oversized CPU frame.",
            Self::Closed => "Stream closed.",
        })
    }
}
impl std::error::Error for ViewerError {}

#[derive(Debug, PartialEq, Eq)]
pub struct CpuFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn token_valid(token: &str) -> bool {
    (16..=256).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b))
}
fn endpoint(url: &str, session: &str) -> Result<SocketAddr, ViewerError> {
    if !crate::is_valid_session_id(session) || url.len() > 512 {
        return Err(ViewerError::InvalidEndpoint);
    }
    let uri: Uri = url.parse().map_err(|_| ViewerError::InvalidEndpoint)?;
    let expected = format!("/ws/{session}");
    if uri.scheme_str() != Some("ws")
        || uri.path_and_query().map(|part| part.as_str()) != Some(expected.as_str())
        || uri
            .authority()
            .is_some_and(|authority| authority.as_str().contains('@'))
    {
        return Err(ViewerError::InvalidEndpoint);
    }
    let ip = match uri.host() {
        Some("localhost" | "127.0.0.1") => IpAddr::V4(Ipv4Addr::LOCALHOST),
        Some("[::1]") => IpAddr::V6(Ipv6Addr::LOCALHOST),
        _ => return Err(ViewerError::InvalidEndpoint),
    };
    let port = uri
        .port_u16()
        .filter(|port| *port != 0)
        .ok_or(ViewerError::InvalidEndpoint)?;
    Ok(SocketAddr::new(ip, port))
}

// The actual TCP socket is never resolved through DNS. Every underlying read
// checks cancellation and the absolute authentication deadline. A peer cannot
// keep an authentication worker alive by sending one byte at a time.
struct BoundedStream<'a> {
    socket: TcpStream,
    stop: &'a AtomicBool,
    deadline: Option<Instant>,
}
impl BoundedStream<'_> {
    fn remaining(&self) -> io::Result<Duration> {
        if self.stop.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "cancelled",
            ));
        }
        match self.deadline {
            Some(deadline) => deadline
                .checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero())
                .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "authentication deadline")),
            None => Ok(IO_POLL),
        }
    }
}
impl Read for BoundedStream<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let remaining = self.remaining()?;
        self.socket.set_read_timeout(Some(remaining))?;
        self.socket.read(bytes)
    }
}
impl Write for BoundedStream<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let remaining = self.remaining()?;
        self.socket
            .set_write_timeout(Some(remaining.min(IO_POLL)))?;
        self.socket.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}
fn timeout(error: &tungstenite::Error) -> bool {
    matches!(error, tungstenite::Error::Io(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

fn decode_png(bytes: &[u8]) -> Result<CpuFrame, ViewerError> {
    if bytes.len() < 33
        || bytes.len() > MAX_PNG_BYTES
        || bytes[..8] != *b"\x89PNG\r\n\x1a\n"
        || bytes[8..16] != *b"\0\0\0\rIHDR"
    {
        return Err(ViewerError::InvalidFrame);
    }
    let dimension = |start: usize| {
        u32::from_be_bytes([
            bytes[start],
            bytes[start + 1],
            bytes[start + 2],
            bytes[start + 3],
        ])
    };
    let (width, height) = (dimension(16), dimension(20));
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(ViewerError::InvalidFrame);
    }
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    decoder.set_limits(png::Limits {
        bytes: MAX_RGBA_BYTES + 1024 * 1024,
    });
    let mut reader = decoder.read_info().map_err(|_| ViewerError::InvalidFrame)?;
    let size = reader.output_buffer_size();
    if size > MAX_RGBA_BYTES {
        return Err(ViewerError::InvalidFrame);
    }
    let mut pixels = vec![0; size];
    let frame = reader
        .next_frame(&mut pixels)
        .map_err(|_| ViewerError::InvalidFrame)?;
    if frame.width != width || frame.height != height || frame.bit_depth != png::BitDepth::Eight {
        return Err(ViewerError::InvalidFrame);
    }
    pixels.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => {
            let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
            for p in pixels.chunks_exact(3) {
                rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
            rgba
        }
        _ => return Err(ViewerError::InvalidFrame),
    };
    if rgba.len() != width as usize * height as usize * 4 {
        return Err(ViewerError::InvalidFrame);
    }
    Ok(CpuFrame {
        width,
        height,
        rgba,
    })
}

/// Run one read-only viewer. A native host owns the surrounding worker and
/// supplies a bounded frame sink. No input messages are sent, even when the
/// bridge reports input capabilities. Credentials are never printed.
pub fn receive(
    url: &str,
    session: &str,
    token: &str,
    stop: &AtomicBool,
    mut authenticated: impl FnMut(),
    mut frame: impl FnMut(CpuFrame) -> bool,
) -> Result<(), ViewerError> {
    let address = endpoint(url, session)?;
    if !token_valid(token) {
        return Err(ViewerError::InvalidToken);
    }
    let deadline = Instant::now() + AUTH_TIMEOUT;
    let socket =
        TcpStream::connect_timeout(&address, AUTH_TIMEOUT).map_err(|_| ViewerError::Unavailable)?;
    let protocol = format!("wawona-token.{token}");
    let mut request = url
        .into_client_request()
        .map_err(|_| ViewerError::InvalidEndpoint)?;
    request.headers_mut().insert(
        SEC_WEBSOCKET_PROTOCOL,
        HeaderValue::from_str(&protocol).map_err(|_| ViewerError::InvalidToken)?,
    );
    let stream = BoundedStream {
        socket,
        stop,
        deadline: Some(deadline),
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_PNG_BYTES))
        .max_frame_size(Some(MAX_PNG_BYTES));
    let (mut ws, response) = tungstenite::client::client_with_config(request, stream, Some(config))
        .map_err(|_| ViewerError::Authentication)?;
    if response
        .headers()
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|value| value.to_str().ok())
        != Some(protocol.as_str())
    {
        return Err(ViewerError::Authentication);
    }
    let mut welcomed = false;
    loop {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        match ws.read() {
            Ok(Message::Text(text)) if !welcomed => {
                if text.len() > 4096 {
                    return Err(ViewerError::Authentication);
                }
                let welcome: serde_json::Value =
                    serde_json::from_str(text.as_str()).map_err(|_| ViewerError::Authentication)?;
                if welcome["type"] != "welcome"
                    || welcome["session"] != session
                    || welcome["input"] != "unsupported"
                {
                    return Err(ViewerError::Authentication);
                }
                welcomed = true;
                ws.get_mut().deadline = None;
                authenticated();
            }
            Ok(Message::Text(text)) => {
                if text.len() > 4096 {
                    return Err(ViewerError::InvalidFrame);
                }
                // Read-only viewer ignores control grants.
            }
            Ok(Message::Binary(bytes)) if welcomed => {
                if !frame(decode_png(&bytes)?) {
                    return Ok(());
                }
            }
            Ok(Message::Binary(_)) => return Err(ViewerError::Authentication),
            Ok(Message::Ping(_) | Message::Pong(_)) => {}
            Ok(Message::Close(_)) => return Err(ViewerError::Closed),
            Ok(_) => return Err(ViewerError::InvalidFrame),
            Err(error) if timeout(&error) => {
                if !welcomed && Instant::now() >= deadline {
                    return Err(ViewerError::Authentication);
                }
            }
            Err(_) if stop.load(Ordering::Acquire) => return Ok(()),
            Err(_) => return Err(ViewerError::Closed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_session_loopback_and_safe_token_are_admitted() {
        for host in ["127.0.0.1", "localhost", "[::1]"] {
            assert!(endpoint(
                &format!("ws://{host}:8090/ws/desktop-linux"),
                "desktop-linux"
            )
            .unwrap()
            .ip()
            .is_loopback());
        }
        for url in [
            "ws://192.0.2.1:8090/ws/desktop-linux",
            "ws://127.0.0.1.evil:8090/ws/desktop-linux",
            "ws://user@127.0.0.1:8090/ws/desktop-linux",
            "ws://127.0.0.1:8090/ws/other",
            "ws://127.0.0.1:8090/ws/desktop-linux?token=bad",
            "ws://127.0.0.1/ws/desktop-linux",
            "wss://127.0.0.1:8090/ws/desktop-linux",
        ] {
            assert_eq!(
                endpoint(url, "desktop-linux"),
                Err(ViewerError::InvalidEndpoint)
            );
        }
        assert!(endpoint("ws://127.0.0.1:8090/ws/../bad", "../bad").is_err());
        assert!(endpoint("ws://127.0.0.1:8090/ws/x..y", "x..y").is_err());
        assert!(!token_valid("short"));
        assert!(!token_valid("synthetic token with spaces"));
        assert!(token_valid("synthetic_fixture_token"));
    }

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&[11, 22, 33, 255, 44, 55, 66, 128])
                .unwrap();
        }
        bytes
    }
    #[test]
    fn actual_png_decode_and_dimension_bounds() {
        let bytes = png();
        assert_eq!(
            decode_png(&bytes).unwrap(),
            CpuFrame {
                width: 2,
                height: 1,
                rgba: vec![11, 22, 33, 255, 44, 55, 66, 128]
            }
        );
        let mut bad = bytes.clone();
        bad[16..20].copy_from_slice(&4097u32.to_be_bytes());
        assert_eq!(decode_png(&bad), Err(ViewerError::InvalidFrame));
        assert_eq!(decode_png(&bytes[..24]), Err(ViewerError::InvalidFrame));
    }

    #[test]
    fn actual_websocket_requires_session_welcome_before_pixels() {
        use std::{net::TcpListener, thread};
        use tungstenite::handshake::server::{Request, Response};
        for outcome in [0, 1, 2] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let worker = thread::spawn(move || {
                let (socket, _) = listener.accept().unwrap();
                let mut ws =
                    tungstenite::accept_hdr(socket, |request: &Request, mut response: Response| {
                        let selected = request
                            .headers()
                            .get(SEC_WEBSOCKET_PROTOCOL)
                            .unwrap()
                            .clone();
                        assert_eq!(
                            selected.to_str().unwrap(),
                            "wawona-token.synthetic_fixture_token"
                        );
                        response
                            .headers_mut()
                            .insert(SEC_WEBSOCKET_PROTOCOL, selected);
                        Ok(response)
                    })
                    .unwrap();
                if outcome != 1 {
                    ws.send(Message::Text(serde_json::json!({"type":"welcome","session":if outcome==2{"different-session"}else{"desktop-linux"},"input":"unsupported"}).to_string().into())).unwrap();
                }
                ws.send(Message::Binary(png().into())).unwrap();
            });
            let stop = AtomicBool::new(false);
            let mut authed = false;
            let mut seen = 0;
            let result = receive(
                &format!("ws://127.0.0.1:{port}/ws/desktop-linux"),
                "desktop-linux",
                "synthetic_fixture_token",
                &stop,
                || authed = true,
                |frame| {
                    assert_eq!(frame.width, 2);
                    seen += 1;
                    false
                },
            );
            worker.join().unwrap();
            if outcome == 0 {
                assert_eq!(result, Ok(()));
                assert!(authed);
                assert_eq!(seen, 1);
            } else {
                assert_eq!(result, Err(ViewerError::Authentication));
                assert!(!authed);
                assert_eq!(seen, 0);
            }
        }
    }
}
