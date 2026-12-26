//! Versioned, stop-and-wait SHM control transport.
//!
//! The producer retains ownership of a pool region until an exact FrameConsumed
//! receipt arrives. The host emits that receipt only after copying the entire
//! validated region into owned memory. A receipt does not mean that a browser,
//! compositor, or display has presented the frame.

use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::{
    BufferKind, ControlMessage, SeatEvent, SharedPool, SurfaceCommit, TransportError,
    PROTOCOL_VERSION,
};

const MAX_CONTROL_LINE: usize = 4096;
pub const MAX_SHM_FRAME_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_SHM_DIMENSION: u32 = 4096;

/// A pool path has exactly one active producer regardless of WebSocket usage.
/// A waiting or rejected peer must not write the pool before HelloAck.
pub struct PoolPermit(Arc<AtomicBool>);

impl PoolPermit {
    pub fn try_claim(active: &Arc<AtomicBool>) -> Option<Self> {
        active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(Arc::clone(active)))
    }
}

impl Drop for PoolPermit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

struct Channel<S> {
    io: BufReader<S>,
}

impl<S: Read + Write> Channel<S> {
    fn new(io: S) -> Self {
        Self {
            io: BufReader::new(io),
        }
    }

    fn send(&mut self, msg: &ControlMessage) -> Result<(), TransportError> {
        self.io.get_mut().write_all(&msg.encode_line()?)?;
        self.io.get_mut().flush()?;
        Ok(())
    }

    fn receive(&mut self) -> Result<ControlMessage, TransportError> {
        let mut line = Vec::new();
        // Bound reads and allocations even if the peer never sends a newline.
        let read = self
            .io
            .by_ref()
            .take((MAX_CONTROL_LINE + 1) as u64)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "bridge control closed",
            )
            .into());
        }
        if read > MAX_CONTROL_LINE || line.last() != Some(&b'\n') {
            return Err(TransportError::InvalidControl(
                "incomplete or oversized line",
            ));
        }
        ControlMessage::decode_line(&line)
    }
}

fn validate_frame(
    c: &SurfaceCommit,
    pool_size: u64,
    frame_limit: u64,
    last_seq: Option<u64>,
) -> Result<u64, TransportError> {
    if c.kind != BufferKind::ShmArgb8888 {
        return Err(TransportError::InvalidControl(
            "unsupported SHM buffer kind",
        ));
    }
    if c.surface_id == 0
        || c.width == 0
        || c.height == 0
        || c.width > MAX_SHM_DIMENSION
        || c.height > MAX_SHM_DIMENSION
        || c.stride < c.width * 4
        || c.stride % 4 != 0
        || c.pool_offset % 4 != 0
    {
        return Err(TransportError::InvalidControl("invalid SHM geometry"));
    }
    if last_seq.is_some_and(|last| c.frame_seq <= last) {
        return Err(TransportError::InvalidControl(
            "nonmonotonic frame sequence",
        ));
    }
    let size = u64::from(c.stride) * u64::from(c.height);
    if size > frame_limit.min(MAX_SHM_FRAME_BYTES)
        || c.pool_offset
            .checked_add(size)
            .is_none_or(|end| end > pool_size)
    {
        return Err(TransportError::InvalidControl("SHM range outside limits"));
    }
    Ok(size)
}

fn receipt(c: &SurfaceCommit) -> ControlMessage {
    ControlMessage::FrameConsumed {
        surface_id: c.surface_id,
        frame_seq: c.frame_seq,
        pool_offset: c.pool_offset,
    }
}

/// Immutable host-owned transport frame. The producer is free to reuse its
/// shared storage after receipt; consumers must use this copy, not the pool.
#[derive(Debug, PartialEq, Eq)]
pub struct OwnedFrame {
    pub commit: SurfaceCommit,
    pub pixels: Vec<u8>,
}

pub struct ProducerSession<S> {
    channel: Channel<S>,
    pool_size: u64,
    last_seq: Option<u64>,
    poisoned: bool,
    seat_enabled: bool,
    scroll_enabled: bool,
    keyboard_enabled: bool,
    touch_enabled: bool,
}

impl<S: Read + Write> ProducerSession<S> {
    pub fn connect(io: S, pool_size: u64) -> Result<Self, TransportError> {
        Self::connect_mode(io, pool_size, false, false, false, false)
    }

    /// Only explicitly opted-in producers may request the pointer seat.
    pub fn connect_seat(io: S, pool_size: u64) -> Result<Self, TransportError> {
        Self::connect_mode(io, pool_size, true, false, false, false)
    }

    pub fn connect_scroll_seat(io: S, pool_size: u64) -> Result<Self, TransportError> {
        Self::connect_mode(io, pool_size, true, true, false, false)
    }
    pub fn connect_keyboard_seat(
        io: S,
        pool_size: u64,
        scroll: bool,
    ) -> Result<Self, TransportError> {
        Self::connect_mode(io, pool_size, true, scroll, true, false)
    }
    pub fn connect_touch_seat(io: S, pool_size: u64) -> Result<Self, TransportError> {
        Self::connect_mode(io, pool_size, true, false, false, true)
    }
    fn connect_mode(
        io: S,
        pool_size: u64,
        seat_enabled: bool,
        scroll_enabled: bool,
        keyboard_enabled: bool,
        touch_enabled: bool,
    ) -> Result<Self, TransportError> {
        let mut channel = Channel::new(io);
        channel.send(&if touch_enabled {
            ControlMessage::TouchSeatHello { version: PROTOCOL_VERSION }
        } else if keyboard_enabled {
            ControlMessage::KeyboardSeatHello {
                version: PROTOCOL_VERSION,
                scroll: scroll_enabled,
            }
        } else if scroll_enabled {
            ControlMessage::ScrollSeatHello {
                version: PROTOCOL_VERSION,
            }
        } else if seat_enabled {
            ControlMessage::SeatHello {
                version: PROTOCOL_VERSION,
            }
        } else {
            ControlMessage::Hello {
                version: PROTOCOL_VERSION,
            }
        })?;
        let expected = if touch_enabled {
            ControlMessage::TouchSeatHelloAck { version: PROTOCOL_VERSION, pool_bytes: pool_size }
        } else if keyboard_enabled {
            ControlMessage::KeyboardSeatHelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
                scroll: scroll_enabled,
            }
        } else if scroll_enabled {
            ControlMessage::ScrollSeatHelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
            }
        } else if seat_enabled {
            ControlMessage::SeatHelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
            }
        } else {
            ControlMessage::HelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
            }
        };
        if channel.receive()? != expected {
            return Err(TransportError::InvalidControl("unexpected HelloAck"));
        }
        Ok(Self {
            channel,
            pool_size,
            last_seq: None,
            poisoned: false,
            seat_enabled,
            scroll_enabled,
            keyboard_enabled,
            touch_enabled,
        })
    }

    /// Blocking one-frame window. Call from a transport worker, not a Wayland
    /// dispatch/UI thread. Any transport failure poisons the connection so
    /// subsequent calls cannot overwrite an outstanding shared region.
    pub fn submit(
        &mut self,
        pool: &mut SharedPool,
        commit: SurfaceCommit,
        pixels: &[u8],
    ) -> Result<(), TransportError> {
        if self.poisoned || pool.size() != self.pool_size {
            return Err(TransportError::InvalidControl(
                "producer session unavailable",
            ));
        }
        let byte_len = validate_frame(&commit, pool.size(), MAX_SHM_FRAME_BYTES, self.last_seq)?;
        if pixels.len() as u64 != byte_len {
            return Err(TransportError::InvalidControl(
                "SHM payload length mismatch",
            ));
        }
        let expected = receipt(&commit);
        self.poisoned = true;
        pool.write_at(commit.pool_offset, pixels)?;
        let seq = commit.frame_seq;
        self.channel.send(&ControlMessage::SurfaceCommit(commit))?;
        if self.channel.receive()? != expected {
            return Err(TransportError::InvalidControl("mismatched frame receipt"));
        }
        self.last_seq = Some(seq);
        self.poisoned = false;
        Ok(())
    }

    /// A request/reply after an exact frame ACK, never unsolicited input
    /// interleaved with the ownership protocol.
    pub fn poll_seat(&mut self) -> Result<Option<SeatEvent>, TransportError> {
        if self.poisoned || !self.seat_enabled {
            return Err(TransportError::InvalidControl("seat not negotiated"));
        }
        self.poisoned = true;
        self.channel.send(&ControlMessage::SeatPoll)?;
        let ControlMessage::SeatReply { event } = self.channel.receive()? else {
            return Err(TransportError::InvalidControl("unexpected seat reply"));
        };
        if !self.touch_enabled && event.is_some_and(|e| e.action.is_touch()) {
            return Err(TransportError::InvalidControl("touch not negotiated"));
        }
        if !self.keyboard_enabled
            && event.is_some_and(|e| {
                matches!(
                    e.action,
                    crate::SeatAction::KeyboardEnter
                        | crate::SeatAction::KeyboardReset
                        | crate::SeatAction::Key { .. }
                )
            })
        {
            return Err(TransportError::InvalidControl("keyboard not negotiated"));
        }
        if !self.scroll_enabled
            && event.is_some_and(|e| matches!(e.action, crate::SeatAction::Axis { .. }))
        {
            return Err(TransportError::InvalidControl("scroll not negotiated"));
        }
        self.poisoned = false;
        Ok(event)
    }

    pub fn ping(&mut self) -> Result<(), TransportError> {
        if self.poisoned {
            return Err(TransportError::InvalidControl(
                "producer session unavailable",
            ));
        }
        self.poisoned = true;
        self.channel.send(&ControlMessage::Ping)?;
        self.poisoned = false;
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), TransportError> {
        if self.poisoned {
            return Err(TransportError::InvalidControl(
                "producer session unavailable",
            ));
        }
        self.channel.send(&ControlMessage::Goodbye)
    }
}

pub struct ConsumerSession<S> {
    channel: Channel<S>,
    pool_size: u64,
    last_seq: Option<u64>,
    terminated: bool,
    seat_enabled: bool,
    scroll_enabled: bool,
    keyboard_enabled: bool,
    touch_enabled: bool,
}

impl<S: Read + Write> ConsumerSession<S> {
    pub fn accept(io: S, pool_size: u64) -> Result<Self, TransportError> {
        Self::accept_mode(io, pool_size, false, false, false)
    }

    /// Allow a seat-aware producer only when the host has a configured sink.
    pub fn accept_seat(io: S, pool_size: u64) -> Result<Self, TransportError> {
        Self::accept_mode(io, pool_size, true, false, false)
    }

    pub fn accept_keyboard_seat(io: S, pool_size: u64) -> Result<Self, TransportError> {
        Self::accept_mode(io, pool_size, true, true, false)
    }
    pub fn accept_seat_capabilities(io: S, pool_size: u64, allow_keyboard: bool, allow_touch: bool) -> Result<Self, TransportError> {
        Self::accept_mode(io, pool_size, true, allow_keyboard, allow_touch)
    }
    fn accept_mode(
        io: S,
        pool_size: u64,
        allow_seat: bool,
        allow_keyboard: bool,
        allow_touch: bool,
    ) -> Result<Self, TransportError> {
        let mut channel = Channel::new(io);
        let (seat_enabled, scroll_enabled, keyboard_enabled, touch_enabled) = match channel.receive()? {
            ControlMessage::TouchSeatHello { version } if version == PROTOCOL_VERSION && allow_touch => (true, false, false, true),
            ControlMessage::Hello { version } if version == PROTOCOL_VERSION => {
                (false, false, false, false)
            }
            ControlMessage::KeyboardSeatHello { version, scroll }
                if version == PROTOCOL_VERSION && allow_keyboard =>
            {
                (true, scroll, true, false)
            }
            ControlMessage::SeatHello { version } if version == PROTOCOL_VERSION && allow_seat => {
                (true, false, false, false)
            }
            ControlMessage::ScrollSeatHello { version }
                if version == PROTOCOL_VERSION && allow_seat =>
            {
                (true, true, false, false)
            }
            ControlMessage::Hello { version } => {
                return Err(TransportError::VersionMismatch {
                    got: version,
                    want: PROTOCOL_VERSION,
                });
            }
            _ => return Err(TransportError::InvalidControl("Hello required")),
        };
        channel.send(&if touch_enabled {
            ControlMessage::TouchSeatHelloAck { version: PROTOCOL_VERSION, pool_bytes: pool_size }
        } else if keyboard_enabled {
            ControlMessage::KeyboardSeatHelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
                scroll: scroll_enabled,
            }
        } else if scroll_enabled {
            ControlMessage::ScrollSeatHelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
            }
        } else if seat_enabled {
            ControlMessage::SeatHelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
            }
        } else {
            ControlMessage::HelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: pool_size,
            }
        })?;
        Ok(Self {
            channel,
            pool_size,
            last_seq: None,
            terminated: false,
            seat_enabled,
            scroll_enabled,
            keyboard_enabled,
            touch_enabled,
        })
    }

    /// Validate and copy exactly one frame; the receipt releases only the SHM
    /// region, not a compositor or browser presentation fence.
    pub fn next_frame(
        &mut self,
        pool: &mut SharedPool,
        frame_limit: u64,
    ) -> Result<Option<OwnedFrame>, TransportError> {
        self.next_frame_and_seat(pool, frame_limit, || None)
    }

    pub fn seat_enabled(&self) -> bool {
        self.seat_enabled
    }
    pub fn scroll_enabled(&self) -> bool {
        self.scroll_enabled
    }
    pub fn keyboard_enabled(&self) -> bool {
        self.keyboard_enabled
    }
    pub fn touch_enabled(&self) -> bool { self.touch_enabled }

    /// The callback must return only already-authenticated, generation-scoped
    /// events. The read-only accept path does not negotiate this extension.
    pub fn next_frame_and_seat(
        &mut self,
        pool: &mut SharedPool,
        frame_limit: u64,
        mut next_seat: impl FnMut() -> Option<SeatEvent>,
    ) -> Result<Option<OwnedFrame>, TransportError> {
        if self.terminated || pool.size() != self.pool_size {
            return Err(TransportError::InvalidControl(
                "consumer session unavailable",
            ));
        }
        // Poison on every failed read/parse/validation/copy/receipt.
        self.terminated = true;
        loop {
            match self.channel.receive()? {
                ControlMessage::Ping => {}
                ControlMessage::SeatPoll if self.seat_enabled => {
                    let event = next_seat();
                    if !self.touch_enabled && event.is_some_and(|e| e.action.is_touch()) {
                        return Err(TransportError::InvalidControl("touch not negotiated"));
                    }
                    if !self.keyboard_enabled
                        && event.is_some_and(|e| {
                            matches!(
                                e.action,
                                crate::SeatAction::KeyboardEnter
                                    | crate::SeatAction::KeyboardReset
                                    | crate::SeatAction::Key { .. }
                            )
                        })
                    {
                        return Err(TransportError::InvalidControl("keyboard not negotiated"));
                    }
                    if !self.scroll_enabled
                        && event.is_some_and(|e| matches!(e.action, crate::SeatAction::Axis { .. }))
                    {
                        return Err(TransportError::InvalidControl("scroll not negotiated"));
                    }
                    self.channel.send(&ControlMessage::SeatReply { event })?;
                }
                ControlMessage::Goodbye => return Ok(None),
                ControlMessage::SurfaceCommit(commit) => {
                    let len = validate_frame(&commit, pool.size(), frame_limit, self.last_seq)?;
                    let pixels = pool.read_shm_region(commit.pool_offset, len)?;
                    self.channel.send(&receipt(&commit))?;
                    self.last_seq = Some(commit.frame_seq);
                    self.terminated = false;
                    return Ok(Some(OwnedFrame { commit, pixels }));
                }
                _ => {
                    return Err(TransportError::InvalidControl(
                        "unexpected producer message",
                    ))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::time::Duration;
    use tempfile::tempdir;

    fn commit(seq: u64) -> SurfaceCommit {
        SurfaceCommit {
            surface_id: 3,
            width: 2,
            height: 2,
            stride: 8,
            pool_offset: 0,
            kind: BufferKind::ShmArgb8888,
            frame_seq: seq,
        }
    }

    fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        for stream in [&client, &server] {
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            stream
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
        }
        (client, server)
    }

    #[test]
    fn exact_receipt_guards_reuse_and_owned_pixels_survive_later_write() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("pool");
        let mut producer_pool = SharedPool::create_or_open(&path, 4096).unwrap();
        let mut consumer_pool = SharedPool::create_or_open(&path, 4096).unwrap();
        let (producer_io, consumer_io) = pair();
        let (copied, wait_for_copy) = mpsc::channel();
        let host = std::thread::spawn(move || {
            let mut consumer = ConsumerSession::accept(consumer_io, 4096).unwrap();
            let old = consumer
                .next_frame(&mut consumer_pool, 4096)
                .unwrap()
                .unwrap();
            copied.send(()).unwrap();
            let new = consumer
                .next_frame(&mut consumer_pool, 4096)
                .unwrap()
                .unwrap();
            assert_eq!(old.pixels, vec![0x11; 16]);
            assert_eq!(new.pixels, vec![0x22; 16]);
            assert_eq!(old.commit.frame_seq, 1);
            assert_eq!(new.commit.frame_seq, 2);
            assert!(consumer
                .next_frame(&mut consumer_pool, 4096)
                .unwrap()
                .is_none());
        });
        let mut producer = ProducerSession::connect(producer_io, 4096).unwrap();
        producer
            .submit(&mut producer_pool, commit(1), &[0x11; 16])
            .unwrap();
        wait_for_copy.recv_timeout(Duration::from_secs(3)).unwrap();
        producer
            .submit(&mut producer_pool, commit(2), &[0x22; 16])
            .unwrap();
        producer.finish().unwrap();
        host.join().unwrap();
    }

    #[test]
    fn producer_blocks_until_exact_receipt_and_does_not_reuse_on_bad_ack() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("pool");
        let mut producer_pool = SharedPool::create_or_open(&path, 4096).unwrap();
        let mut observer = SharedPool::create_or_open(&path, 4096).unwrap();
        let (producer_io, consumer_io) = pair();
        let (sent, wait_for_sent) = mpsc::channel();
        let (release, wait_for_release) = mpsc::channel();
        let (result, wait_result) = mpsc::channel();
        let host = std::thread::spawn(move || {
            let mut ch = Channel::new(consumer_io);
            assert_eq!(
                ch.receive().unwrap(),
                ControlMessage::Hello {
                    version: PROTOCOL_VERSION
                }
            );
            ch.send(&ControlMessage::HelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: 4096,
            })
            .unwrap();
            assert_eq!(
                ch.receive().unwrap(),
                ControlMessage::SurfaceCommit(commit(1))
            );
            sent.send(()).unwrap();
            wait_for_release
                .recv_timeout(Duration::from_secs(3))
                .unwrap();
            ch.send(&receipt(&commit(9))).unwrap(); // invalid tuple
        });
        let producer = std::thread::spawn(move || {
            let mut p = ProducerSession::connect(producer_io, 4096).unwrap();
            let first = p.submit(&mut producer_pool, commit(1), &[0x11; 16]);
            let second = p.submit(&mut producer_pool, commit(2), &[0x22; 16]);
            result.send((first.is_err(), second.is_err())).unwrap();
        });
        wait_for_sent.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(observer.read_shm_region(0, 16).unwrap(), vec![0x11; 16]);
        assert!(wait_result.recv_timeout(Duration::from_millis(75)).is_err());
        release.send(()).unwrap();
        assert_eq!(
            wait_result.recv_timeout(Duration::from_secs(3)).unwrap(),
            (true, true)
        );
        assert_eq!(observer.read_shm_region(0, 16).unwrap(), vec![0x11; 16]);
        producer.join().unwrap();
        host.join().unwrap();
    }

    #[test]
    fn seat_negotiation_is_opt_in_and_reply_never_confused_with_frame_ack() {
        use crate::SeatAction;
        let dir = tempdir().unwrap();
        let path = dir.path().join("pool");
        let mut producer_pool = SharedPool::create_or_open(&path, 4096).unwrap();
        let mut consumer_pool = SharedPool::create_or_open(&path, 4096).unwrap();
        let (producer_io, consumer_io) = pair();
        let expected = SeatEvent {
            generation: 1,
            lease: 1,
            sequence: 1,
            surface_id: 3,
            width: 2,
            height: 2,
            action: SeatAction::Button {
                x: 1,
                y: 1,
                pressed: true,
            },
        };
        let host = std::thread::spawn(move || {
            let mut link = ConsumerSession::accept_seat(consumer_io, 4096).unwrap();
            assert!(link.seat_enabled());
            let mut event = Some(expected);
            let mut next = || event.take();
            let frame = link
                .next_frame_and_seat(&mut consumer_pool, 4096, &mut next)
                .unwrap()
                .unwrap();
            assert_eq!(frame.pixels, vec![0x11; 16]);
            assert!(link
                .next_frame_and_seat(&mut consumer_pool, 4096, &mut next)
                .unwrap()
                .is_none());
        });
        let mut p = ProducerSession::connect_seat(producer_io, 4096).unwrap();
        assert_eq!(p.poll_seat().unwrap(), Some(expected));
        p.submit(&mut producer_pool, commit(1), &[0x11; 16])
            .unwrap();
        assert_eq!(p.poll_seat().unwrap(), None);
        p.finish().unwrap();
        host.join().unwrap();
    }

    #[test]
    fn touch_requires_its_own_optional_negotiation() {
        let (pi, ci) = pair();
        let worker = std::thread::spawn(move || assert!(ConsumerSession::accept_seat(ci, 4096).is_err()));
        assert!(ProducerSession::connect_touch_seat(pi, 4096).is_err());
        worker.join().unwrap();
        let (pi, ci) = pair();
        let dir = tempdir().unwrap();
        let mut pool = SharedPool::create_or_open(&dir.path().join("pool"), 4096).unwrap();
        let event = SeatEvent { generation:1, lease:1, sequence:1, surface_id:3, width:2, height:2, action:crate::SeatAction::TouchDown { x:1, y:1 } };
        let worker = std::thread::spawn(move || {
            let mut link=ConsumerSession::accept_seat_capabilities(ci,4096,false,true).unwrap();
            assert!(link.touch_enabled() && !link.scroll_enabled() && !link.keyboard_enabled());
            let mut e=Some(event);
            assert!(link.next_frame_and_seat(&mut pool,4096,||e.take()).unwrap().is_none());
        });
        let mut p=ProducerSession::connect_touch_seat(pi,4096).unwrap();
        assert_eq!(p.poll_seat().unwrap(),Some(event));
        p.finish().unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn keyboard_requires_its_own_opt_in() {
        let (pi, ci) = pair();
        let worker =
            std::thread::spawn(move || assert!(ConsumerSession::accept_seat(ci, 4096).is_err()));
        assert!(ProducerSession::connect_keyboard_seat(pi, 4096, true).is_err());
        worker.join().unwrap();
        let (pi, ci) = pair();
        let dir = tempdir().unwrap();
        let mut pool = SharedPool::create_or_open(&dir.path().join("pool"), 4096).unwrap();
        let event = SeatEvent {
            generation: 1,
            lease: 1,
            sequence: 1,
            surface_id: 3,
            width: 2,
            height: 2,
            action: crate::SeatAction::Key {
                code: 30,
                pressed: true,
            },
        };
        let worker = std::thread::spawn(move || {
            let mut link = ConsumerSession::accept_keyboard_seat(ci, 4096).unwrap();
            assert!(link.keyboard_enabled() && link.scroll_enabled());
            let mut e = Some(event);
            assert!(link
                .next_frame_and_seat(&mut pool, 4096, || e.take())
                .unwrap()
                .is_none());
        });
        let mut p = ProducerSession::connect_keyboard_seat(pi, 4096, true).unwrap();
        assert_eq!(p.poll_seat().unwrap(), Some(event));
        p.finish().unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn scroll_requires_explicit_negotiation() {
        use crate::SeatAction;
        let (pi, ci) = pair();
        let worker =
            std::thread::spawn(move || assert!(ConsumerSession::accept(ci, 4096).is_err()));
        assert!(ProducerSession::connect_scroll_seat(pi, 4096).is_err());
        worker.join().unwrap();
        let (pi, ci) = pair();
        let dir = tempdir().unwrap();
        let path = dir.path().join("pool");
        let mut pool = SharedPool::create_or_open(&path, 4096).unwrap();
        let event = SeatEvent {
            generation: 1,
            lease: 1,
            sequence: 1,
            surface_id: 3,
            width: 2,
            height: 2,
            action: SeatAction::Axis {
                x: 1,
                y: 1,
                horizontal: 0,
                vertical: 40,
            },
        };
        let worker = std::thread::spawn(move || {
            let mut link = ConsumerSession::accept_seat(ci, 4096).unwrap();
            assert!(link.scroll_enabled());
            let mut e = Some(event);
            assert!(link
                .next_frame_and_seat(&mut pool, 4096, || e.take())
                .unwrap()
                .is_none());
        });
        let mut p = ProducerSession::connect_scroll_seat(pi, 4096).unwrap();
        assert_eq!(p.poll_seat().unwrap(), Some(event));
        p.finish().unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn seat_request_refused_by_read_only_control_path() {
        let (producer_io, consumer_io) = pair();
        let worker = std::thread::spawn(move || {
            assert!(ConsumerSession::accept(consumer_io, 4096).is_err());
        });
        assert!(ProducerSession::connect_seat(producer_io, 4096).is_err());
        worker.join().unwrap();
        let (producer_io, consumer_io) = pair();
        let worker = std::thread::spawn(move || {
            let c = ConsumerSession::accept_seat(consumer_io, 4096).unwrap();
            assert!(!c.seat_enabled());
        });
        let mut p = ProducerSession::connect(producer_io, 4096).unwrap();
        assert!(p.poll_seat().is_err());
        worker.join().unwrap();
    }

    // Scripted transport allows inspecting every write, including whether a
    // malformed/old/replayed message received any ownership receipt.
    #[derive(Default)]
    struct Scripted {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Scripted {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            self.input.read(out)
        }
    }
    impl Write for Scripted {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.output.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    fn scripted(messages: &[ControlMessage]) -> Scripted {
        Scripted {
            input: Cursor::new(
                messages
                    .iter()
                    .flat_map(|m| m.encode_line().unwrap())
                    .collect(),
            ),
            output: Vec::new(),
        }
    }

    #[test]
    fn prior_protocol_and_pre_hello_commit_are_refused() {
        for msg in [
            ControlMessage::Hello { version: 1 },
            ControlMessage::SurfaceCommit(commit(1)),
            receipt(&commit(1)),
        ] {
            assert!(ConsumerSession::accept(scripted(&[msg]), 4096).is_err());
        }
        assert!(ProducerSession::connect(
            scripted(&[ControlMessage::HelloAck {
                version: PROTOCOL_VERSION,
                pool_bytes: 2048,
            }]),
            4096
        )
        .is_err());
    }

    #[test]
    fn consumer_rejects_invalid_geometry_stale_and_wrong_direction_without_ack() {
        let dir = tempdir().unwrap();
        let mut pool = SharedPool::create_or_open(dir.path().join("pool"), 4096).unwrap();
        let hello = ControlMessage::Hello {
            version: PROTOCOL_VERSION,
        };
        let mut invalid = vec![
            SurfaceCommit {
                pool_offset: u64::MAX - 3,
                ..commit(2)
            },
            SurfaceCommit {
                stride: 4,
                ..commit(2)
            },
            SurfaceCommit {
                width: 0,
                ..commit(2)
            },
            SurfaceCommit {
                width: 4097,
                ..commit(2)
            },
            SurfaceCommit {
                surface_id: 0,
                ..commit(2)
            },
            SurfaceCommit {
                kind: BufferKind::IoSurfaceId,
                ..commit(2)
            },
            SurfaceCommit {
                pool_offset: 4092,
                ..commit(2)
            },
            commit(1), // replay
        ]
        .into_iter()
        .map(ControlMessage::SurfaceCommit)
        .collect::<Vec<_>>();
        invalid.push(receipt(&commit(2))); // wrong direction
        invalid.push(hello.clone()); // repeated handshake
        for msg in invalid {
            let mut host = ConsumerSession::accept(
                scripted(&[hello.clone(), ControlMessage::SurfaceCommit(commit(1)), msg]),
                4096,
            )
            .unwrap();
            assert!(host.next_frame(&mut pool, 4096).unwrap().is_some());
            let sent = host.channel.io.get_ref().output.clone();
            assert!(host.next_frame(&mut pool, 4096).is_err());
            assert_eq!(host.channel.io.get_ref().output, sent);
            assert!(
                host.next_frame(&mut pool, 4096).is_err(),
                "session must remain poisoned"
            );
        }
    }

    #[test]
    fn oversized_or_truncated_control_and_frame_budget_are_refused() {
        for bytes in [
            vec![b'a'; MAX_CONTROL_LINE + 1],
            b"{\"t\":\"hello\"".to_vec(),
        ] {
            assert!(ConsumerSession::accept(
                Scripted {
                    input: Cursor::new(bytes),
                    output: vec![]
                },
                4096
            )
            .is_err());
        }
        let dir = tempdir().unwrap();
        let mut pool = SharedPool::create_or_open(dir.path().join("pool"), 4096).unwrap();
        let mut host = ConsumerSession::accept(
            scripted(&[
                ControlMessage::Hello {
                    version: PROTOCOL_VERSION,
                },
                ControlMessage::SurfaceCommit(commit(1)),
            ]),
            4096,
        )
        .unwrap();
        assert!(host.next_frame(&mut pool, 15).is_err());
    }

    #[test]
    fn pool_permit_and_size_mismatch_fail_closed() {
        let claimed = Arc::new(AtomicBool::new(false));
        let previous = PoolPermit::try_claim(&claimed).unwrap();
        assert!(PoolPermit::try_claim(&claimed).is_none());
        drop(previous);
        assert!(PoolPermit::try_claim(&claimed).is_some());
        let dir = tempdir().unwrap();
        let path = dir.path().join("pool");
        let mut pool = SharedPool::create_or_open(&path, 4096).unwrap();
        pool.write_at(0, &[1, 2, 3, 4]).unwrap();
        assert!(SharedPool::create_or_open(&path, 0).is_err());
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 4096);
        assert!(pool.read_shm_region(0, u64::MAX).is_err());
        assert_eq!(pool.read_shm_region(0, 4).unwrap(), vec![1, 2, 3, 4]);
    }
}
