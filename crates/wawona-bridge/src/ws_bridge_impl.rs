//! Pure-stdlib RFC 6455 WebSocket broadcaster for `wawona-bridge-host`.
//!
//! Avoids extra crate dependencies and Cargo.lock churn while letting browser
//! clients (`modules/wawona-present/web/index.js`) connect directly to
//! `ws://<addr>/ws/<machineId>`, receive real `ShmArgb8888` commits encoded as
//! PNG binary frames, and send JSON input events (`hello`, `resize`, pointer,
//! wheel, keydown/keyup) back toward the compositor seat.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Shared state across the Unix socket reader threads and WebSocket clients.
#[derive(Default)]
pub struct WsHub {
    clients: Mutex<Vec<TcpStream>>,
    last_frame: Mutex<Option<Vec<u8>>>,
}

impl WsHub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Broadcast a binary PNG frame to all connected WebSocket clients and
    /// cache it so newly connected viewers see the latest surface immediately.
    pub fn broadcast_png(&self, png: Vec<u8>) {
        if let Ok(mut last) = self.last_frame.lock() {
            *last = Some(png.clone());
        }
        let frame = encode_ws_frame(0x2, &png);
        if let Ok(mut clients) = self.clients.lock() {
            clients.retain_mut(|stream| stream.write_all(&frame).is_ok());
        }
    }

    fn register(&self, mut stream: TcpStream) {
        if let Ok(last) = self.last_frame.lock() {
            if let Some(png) = last.as_ref() {
                let frame = encode_ws_frame(0x2, png);
                if stream.write_all(&frame).is_err() {
                    return;
                }
            }
        }
        if let Ok(mut clients) = self.clients.lock() {
            clients.push(stream);
        }
    }
}

/// Spawn the `--ws <addr>` listener thread.
pub fn spawn_listener(addr: String, hub: Arc<WsHub>) -> Result<(), String> {
    let listener = TcpListener::bind(&addr).map_err(|e| format!("ws bind {addr}: {e}"))?;
    eprintln!("[wawona-bridge-host] ws listening ws://{addr}/ws/<session>");
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let stream = match incoming {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[ws] accept error: {e}");
                    continue;
                }
            };
            let hub = hub.clone();
            thread::spawn(move || handle_client(stream, hub));
        }
    });
    Ok(())
}

fn handle_client(mut stream: TcpStream, hub: Arc<WsHub>) {
    let peer = stream.peer_addr().map(|a| a.to_string()).unwrap_or_default();
    let reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let mut reader = BufReader::new(reader_stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/ws")
        .to_string();

    let mut ws_key = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => return,
            Ok(_) => {
                if line == "\r\n" || line == "\n" {
                    break;
                }
                if let Some((k, v)) = line.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("sec-websocket-key") {
                        ws_key = Some(v.trim().to_string());
                    }
                }
            }
            Err(_) => return,
        }
    }

    let Some(key) = ws_key else {
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
        return;
    };

    let accept = compute_accept_key(&key);
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if stream.write_all(resp.as_bytes()).is_err() {
        return;
    }
    eprintln!("[ws] connected peer={peer} path={path}");

    let write_clone = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    hub.register(write_clone);

    // Read incoming client input frames (JSON events or close/ping).
    loop {
        match read_ws_frame(&mut reader) {
            Some((0x8, _)) => break, // close
            Some((0x9, payload)) => {
                let pong = encode_ws_frame(0xA, &payload);
                if stream.write_all(&pong).is_err() {
                    break;
                }
            }
            Some((0x1, payload)) => {
                if let Ok(text) = std::str::from_utf8(&payload) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
                        let ev_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("unknown");
                        eprintln!("[ws] input ({path}) type={ev_type} payload={text}");
                    } else {
                        eprintln!("[ws] text ({path}) non-json len={}", text.len());
                    }
                }
            }
            Some(_) => {}
            None => break,
        }
    }
    eprintln!("[ws] disconnected peer={peer} path={path}");
}

fn encode_ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 10);
    out.push(0x80 | (opcode & 0x0F));
    let len = payload.len();
    if len < 126 {
        out.push(len as u8);
    } else if len <= u16::MAX as usize {
        out.push(126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

fn read_ws_frame<R: Read>(r: &mut R) -> Option<(u8, Vec<u8>)> {
    let mut hdr = [0u8; 2];
    r.read_exact(&mut hdr).ok()?;
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = (hdr[1] & 0x7F) as usize;
    if len == 126 {
        let mut ext = [0u8; 2];
        r.read_exact(&mut ext).ok()?;
        len = u16::from_be_bytes(ext) as usize;
    } else if len == 127 {
        let mut ext = [0u8; 8];
        r.read_exact(&mut ext).ok()?;
        len = u64::from_be_bytes(ext) as usize;
    }
    // Cap incoming control/input frame size to 1 MiB.
    if len > 1024 * 1024 {
        return None;
    }
    let mut mask = [0u8; 4];
    if masked {
        r.read_exact(&mut mask).ok()?;
    }
    let mut data = vec![0u8; len];
    r.read_exact(&mut data).ok()?;
    if masked {
        for (i, byte) in data.iter_mut().enumerate() {
            *byte ^= mask[i & 3];
        }
    }
    Some((opcode, data))
}

fn compute_accept_key(client_key: &str) -> String {
    let mut input = Vec::with_capacity(client_key.len() + WS_GUID.len());
    input.extend_from_slice(client_key.as_bytes());
    input.extend_from_slice(WS_GUID.as_bytes());
    let digest = sha1(&input);
    base64_encode(&digest)
}

/// Minimal FIPS 180-4 SHA-1 for RFC 6455 Sec-WebSocket-Accept handshake.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Encode a little-endian BGRA (`ShmArgb8888`) pixel buffer as a valid PNG
/// using uncompressed zlib stored blocks (zero external deps, instant encode).
pub fn encode_bgra_png(bgra: &[u8], width: u32, height: u32, stride: u32) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return None;
    }
    let row_bytes = (width as usize).checked_mul(4)?;
    let stride = stride as usize;
    if stride < row_bytes {
        return None;
    }
    let required = (height as usize - 1).checked_mul(stride)?.checked_add(row_bytes)?;
    if bgra.len() < required {
        return None;
    }

    let mut raw = Vec::with_capacity(height as usize * (1 + row_bytes));
    for y in 0..height as usize {
        raw.push(0); // filter type 0 (None)
        let row = &bgra[y * stride..y * stride + row_bytes];
        for px in row.chunks_exact(4) {
            // BGRA -> RGBA
            raw.push(px[2]);
            raw.push(px[1]);
            raw.push(px[0]);
            raw.push(px[3]);
        }
    }

    // Wrap raw scanlines in zlib stored blocks (RFC 1950 + RFC 1951).
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(chunk) = chunks.next() {
        let is_final = chunks.peek().is_none();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len = chunk.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    let adler = adler32(&raw);
    zlib.extend_from_slice(&adler.to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
    ihdr[10] = 0; // deflate
    ihdr[11] = 0; // filter
    ihdr[12] = 0; // interlace
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &zlib);
    push_png_chunk(&mut png, b"IEND", &[]);
    Some(png)
}

fn push_png_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(ctype);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in data {
        s1 = (s1 + b as u32) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}
