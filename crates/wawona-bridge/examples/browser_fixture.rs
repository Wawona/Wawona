//! Test-only WebSocket fixture. Runs the exact production WsHub and PNG encoder,
//! accepts synthetic BGRA markers from stdin, and never injects Wayland input.
//! Not a product binary, Unix transport test, or genuine Wayland client proof.

#[path = "../src/ws_bridge_impl.rs"]
mod ws_bridge;

use std::io::{self, BufRead};
use std::time::Duration;
use ws_bridge::{DeliveryFormat, SessionGrant, WsConfig, WsHub};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let token = std::env::var("WAWONA_WS_TOKEN")?;
    let config = WsConfig {
        bind_addr: "127.0.0.1:0".into(),
        grants: vec![SessionGrant {
            session: "apple-container".into(),
            token,
            expires_at: None,
        }],
        seat_grants: Vec::new(),
        keyboard_grants: Vec::new(),
        touch_grants: Vec::new(),
        allowed_origins: Vec::new(),
        format: DeliveryFormat::CompressedPng,
        handshake_deadline: ws_bridge::DEFAULT_HANDSHAKE_DEADLINE,
        write_timeout: Duration::from_secs(2),
        session_ttl: ws_bridge::DEFAULT_SESSION_TTL,
        max_pending_handshakes: ws_bridge::MAX_PENDING_HANDSHAKES,
        max_clients_total: ws_bridge::MAX_CLIENTS_TOTAL,
        max_clients_per_session: ws_bridge::MAX_CLIENTS_PER_SESSION,
        max_frame_bytes: ws_bridge::MAX_FRAME_BYTES,
        max_global_encode_bytes: ws_bridge::MAX_GLOBAL_ENCODE_BYTES,
    };
    let hub = WsHub::new(config.clone());
    ws_bridge::spawn_listener(config, hub.clone())?;
    let producer = hub.claim_producer("apple-container")?;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let values = line
            .split_ascii_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        let [seq, b, g, r, a] = values.as_slice() else {
            return Err("expected sequence and four BGRA components".into());
        };
        let pixel: [u8; 4] = [
            (*b).try_into()?,
            (*g).try_into()?,
            (*r).try_into()?,
            (*a).try_into()?,
        ];
        let bytes = pixel.repeat(32 * 24);
        if !hub.publish_bgra_frame(
            "apple-container",
            producer.generation,
            *seq,
            &bytes,
            32,
            24,
            32 * 4,
        ) {
            return Err("synthetic commit refused".into());
        }
        println!("accepted {seq}");
    }
    Ok(())
}
