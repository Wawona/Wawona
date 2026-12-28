//! Wawona guest↔host bridge: control messages + shared buffer pool.
//!
//! Shaped like virland (control channel + large shared memory), but uses
//! Wawona's own wire format. Not waypipe.

mod pool;
mod protocol;
pub mod remoted_vk;
mod seat;
mod shm_transport;
pub use seat::{valid_browser_key, SeatLease, SeatQueue, SeatScope};

pub use pool::{SharedPool, SharedPoolError, DEFAULT_POOL_BYTES};
pub use protocol::{
    BufferKind, ControlMessage, PresentHint, SeatAction, SeatEvent, SurfaceCommit, TransportError,
    PROTOCOL_VERSION,
};
pub use remoted_vk::{forced_host_icd_name, SwapchainPresentRemote, VkRemoteHeader, VkRemoteOp};
pub use shm_transport::{
    ConsumerSession, OwnedFrame, PoolPermit, ProducerSession, MAX_SHM_FRAME_BYTES,
};

/// Host-side bridge endpoint: owns the shared pool and decodes control messages.
#[derive(Debug)]
pub struct HostBridge {
    pub pool: SharedPool,
}

impl HostBridge {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, SharedPoolError> {
        Ok(Self {
            pool: SharedPool::create_or_open(path, DEFAULT_POOL_BYTES)?,
        })
    }

    /// Metadata-only legacy accessor; production v2 transports must use ConsumerSession.
    pub fn handle(&mut self, msg: ControlMessage) -> Result<Option<PresentHint>, TransportError> {
        match msg {
            ControlMessage::Hello { version } => {
                if version != PROTOCOL_VERSION {
                    return Err(TransportError::VersionMismatch {
                        got: version,
                        want: PROTOCOL_VERSION,
                    });
                }
                Ok(None)
            }
            ControlMessage::SurfaceCommit(commit) => Ok(Some(PresentHint::from_commit(commit))),
            ControlMessage::Ping => Ok(None),
            ControlMessage::Goodbye => Ok(None),
            _ => Err(TransportError::InvalidControl(
                "unexpected metadata message",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn hello_and_commit_round_trip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("pool.bin");
        let mut host = HostBridge::open(&path).unwrap();
        assert!(host
            .handle(ControlMessage::Hello {
                version: PROTOCOL_VERSION
            })
            .unwrap()
            .is_none());
        let hint = host
            .handle(ControlMessage::SurfaceCommit(SurfaceCommit {
                surface_id: 1,
                width: 64,
                height: 64,
                stride: 64 * 4,
                pool_offset: 0,
                kind: BufferKind::ShmArgb8888,
                frame_seq: 7,
            }))
            .unwrap()
            .unwrap();
        assert_eq!(hint.surface_id, 1);
        assert_eq!(hint.frame_seq, 7);
    }
}

// The secure SSH channel is optional until the native session owner and
// secure credential provider are wired. Browser/watch transports must not
// claim arbitrary native TCP support.
#[cfg(all(
    feature = "ssh",
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "linux",
        target_os = "windows"
    )
))]
pub use wawona_ssh as ssh;
