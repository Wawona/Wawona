//! Control-plane messages between guest agent and host.

use serde::{Deserialize, Serialize};

pub fn is_valid_session_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !s.contains("..")
}


/// Shared authenticated viewer request wire schema; never Debug-print tokens.
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SeatRequest {
    ClaimPointer {
        token: String,
        width: u32,
        height: u32,
    },
    MovePointer {
        lease: u64,
        x: u32,
        y: u32,
    },
    PointerButton {
        lease: u64,
        x: u32,
        y: u32,
        pressed: bool,
    },
    ScrollPointer {
        lease: u64,
        x: u32,
        y: u32,
        horizontal: i16,
        vertical: i16,
    },
    ClaimKeyboard {
        lease: u64,
        token: String,
    },
    Key {
        lease: u64,
        code: u16,
        pressed: bool,
    },
    ReleaseKeyboard {
        lease: u64,
    },
    ClaimTouch { lease:u64, token:String },
    TouchDown { lease:u64, x:u32, y:u32 },
    TouchMove { lease:u64, x:u32, y:u32 },
    TouchUp { lease:u64 },
    TouchCancel { lease:u64 },
    ReleaseTouch { lease:u64 },
    ReleasePointer,
}

/// Bump when the control ABI breaks.
pub const PROTOCOL_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BufferKind {
    ShmArgb8888,
    IoSurfaceId,
    RemotedVulkan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ControlMessage {
    Hello {
        version: u32,
    },
    HelloAck {
        version: u32,
        pool_bytes: u64,
    },
    FrameConsumed {
        surface_id: u64,
        frame_seq: u64,
        pool_offset: u64,
    },
    // Optional capability negotiated separately: existing read-only producers
    // remain protocol-v2 compatible and cannot poll input.
    SeatHello {
        version: u32,
    },
    SeatHelloAck {
        version: u32,
        pool_bytes: u64,
    },
    // Explicit scroll capability: a pointer-only producer must never receive axis events.
    ScrollSeatHello {
        version: u32,
    },
    ScrollSeatHelloAck {
        version: u32,
        pool_bytes: u64,
    },
    KeyboardSeatHello {
        version: u32,
        scroll: bool,
    },
    KeyboardSeatHelloAck {
        version: u32,
        pool_bytes: u64,
        scroll: bool,
    },
    // Explicit single-contact touch, independent of scroll/keyboard opt-ins.
    TouchSeatHello { version: u32 },
    TouchSeatHelloAck { version: u32, pool_bytes: u64 },
    SeatPoll,
    SeatReply {
        event: Option<SeatEvent>,
    },
    Ping,
    Goodbye,
    SurfaceCommit(SurfaceCommit),
}

/// Strictly scoped seat input. No client-supplied window IDs or global
/// coordinates are accepted. Geometry and producer identity are verified at
/// both ends before dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeatEvent {
    pub generation: u64,
    pub lease: u64,
    pub sequence: u64,
    pub surface_id: u64,
    pub width: u32,
    pub height: u32,
    pub action: SeatAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SeatAction {
    Move {
        x: u32,
        y: u32,
    },
    Button {
        x: u32,
        y: u32,
        pressed: bool,
    },
    Axis {
        x: u32,
        y: u32,
        horizontal: i16,
        vertical: i16,
    },
    KeyboardEnter,
    Key {
        code: u16,
        pressed: bool,
    },
    KeyboardReset,
    TouchGrant,
    TouchDown { x: u32, y: u32 },
    TouchMove { x: u32, y: u32 },
    TouchUp,
    TouchCancel,
    TouchReset,
    Reset,
}

impl SeatAction {
    pub fn is_touch(self) -> bool {
        matches!(self, Self::TouchGrant | Self::TouchDown { .. } | Self::TouchMove { .. } | Self::TouchUp | Self::TouchCancel | Self::TouchReset)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceCommit {
    pub surface_id: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pool_offset: u64,
    pub kind: BufferKind,
    /// Monotonic frame id for freshness probes (virland-style).
    pub frame_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresentHint {
    pub surface_id: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub pool_offset: u64,
    pub kind: BufferKind,
    pub frame_seq: u64,
}

impl PresentHint {
    pub fn from_commit(c: SurfaceCommit) -> Self {
        Self {
            surface_id: c.surface_id,
            width: c.width,
            height: c.height,
            stride: c.stride,
            pool_offset: c.pool_offset,
            kind: c.kind,
            frame_seq: c.frame_seq,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("protocol version mismatch: got {got}, want {want}")]
    VersionMismatch { got: u32, want: u32 },
    #[error("invalid bridge control: {0}")]
    InvalidControl(&'static str),
    #[error("shared pool: {0}")]
    Pool(#[from] crate::SharedPoolError),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

impl ControlMessage {
    pub fn encode_line(&self) -> Result<Vec<u8>, TransportError> {
        let mut v = serde_json::to_vec(self)?;
        v.push(b'\n');
        Ok(v)
    }

    pub fn decode_line(line: &[u8]) -> Result<Self, TransportError> {
        Ok(serde_json::from_slice(line)?)
    }
}
