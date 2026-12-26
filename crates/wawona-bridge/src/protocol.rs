//! Control-plane messages between guest agent and host.

use serde::{Deserialize, Serialize};

/// Session identity admitted by both the authenticated bridge listener and
/// native viewer. No path separators, traversal, or ambiguous encodings.
pub fn is_valid_session_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !s.contains("..")
}

/// Bump when the control ABI breaks.
pub const PROTOCOL_VERSION: u32 = 1;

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
    Hello { version: u32 },
    Ping,
    Goodbye,
    SurfaceCommit(SurfaceCommit),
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
