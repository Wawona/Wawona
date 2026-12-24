//! Wayland socket manipulation

use std::collections::VecDeque;
use std::io::{ErrorKind, IoSlice, IoSliceMut, Result as IoResult};
use std::mem::MaybeUninit;
use std::slice;
use wawona_portable_io::UnixStream;
use wawona_portable_io::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};

#[cfg(unix)]
use rustix::io::retry_on_intr;
#[cfg(unix)]
use rustix::net::{
    recvmsg, send, sendmsg, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags,
    SendAncillaryBuffer, SendAncillaryMessage, SendFlags,
};

use crate::protocol::{ArgumentType, Message};
use crate::rs::DEFAULT_MAX_BUFFER_SIZE;

use super::wire::{parse_message, write_to_buffers, MessageParseError, MessageWriteError};

/// Maximum number of FD that can be sent in a single socket message
pub const MAX_FDS_OUT: usize = 28;
/// Maximum number of bytes that can be sent in a single socket message
pub const MAX_BYTES_OUT: usize = 4096;

/*
 * Socket
 */

/// A wayland socket
#[derive(Debug)]
pub struct Socket {
    stream: UnixStream,
    #[cfg(windows)]
    windows: std::sync::Mutex<WindowsSocketState>,
}

// Windows reads and writes go through the mutex so Socket methods can stay `&self`.

#[cfg(windows)]
const WINDOWS_FRAME_MAGIC: u32 = 0x324E_4157;
#[cfg(windows)]
const WINDOWS_HEADER: usize = 20;
#[cfg(windows)]
const WINDOWS_MAX_PAYLOAD: usize = 1024 * 1024;
#[cfg(windows)]
const WINDOWS_MAX_RX: usize = WINDOWS_MAX_PAYLOAD + WINDOWS_HEADER + MAX_FDS_OUT * 8;
#[cfg(windows)]
const WINDOWS_HELD_MAX: usize = 256;
#[cfg(windows)]
const WINDOWS_ACK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(windows)]
const WINDOWS_MAX_TX: usize =
    WINDOWS_HEADER + WINDOWS_MAX_PAYLOAD + MAX_FDS_OUT * 8 + 64 * WINDOWS_HEADER;

#[cfg(windows)]
#[derive(Debug)]
struct WindowsSocketState {
    rx: Vec<u8>,
    tx: Vec<u8>,
    /// Local duplicates of handles already named in a sent frame. The caller
    /// may close its fd when send returns. The copy stays open until the peer
    /// acknowledges that it duplicated the handle.
    held: Vec<(u32, OwnedFd)>,
    /// Sequences whose handle frame has been fully written, with the time
    /// that write completed.
    outstanding: Vec<(u32, std::time::Instant)>,
    /// Index in `held` where the frame still being written began.
    frame_hold: usize,
    next_seq: u32,
    frame_queued: bool,
    /// The queued frame has been fully written. This stays set after an ACK
    /// arrives, until the caller observes that the send completed.
    frame_written: bool,
    queued_fds: usize,
    queued_seq: u32,
    queued_len: usize,
    peer: Option<u32>,
    poisoned: bool,
}

#[cfg(windows)]
impl Default for WindowsSocketState {
    fn default() -> Self {
        Self {
            rx: Vec::new(),
            tx: Vec::new(),
            held: Vec::new(),
            outstanding: Vec::new(),
            frame_hold: 0,
            next_seq: 1,
            frame_queued: false,
            frame_written: false,
            queued_fds: 0,
            queued_seq: 0,
            queued_len: 0,
            peer: None,
            poisoned: false,
        }
    }
}

impl Socket {
    /// Send a single message to the socket
    ///
    /// A single socket message can contain several wayland messages
    ///
    /// The `fds` slice should not be longer than `MAX_FDS_OUT`, and the `bytes`
    /// slice should not be longer than `MAX_BYTES_OUT` otherwise the receiving
    /// end may lose some data.
    pub fn send_msg(&self, bytes: &[u8], fds: &[OwnedFd]) -> IoResult<usize> {
        #[cfg(windows)]
        {
            return self.send_msg_windows(bytes, fds);
        }
        #[cfg(unix)]
        {
            #[cfg(not(any(target_vendor = "apple", target_os = "redox")))]
            let flags = SendFlags::DONTWAIT | SendFlags::NOSIGNAL;
            #[cfg(any(target_vendor = "apple", target_os = "redox"))]
            let flags = SendFlags::DONTWAIT;

            if !fds.is_empty() {
                let iov = [IoSlice::new(bytes)];
                let mut cmsg_space =
                    vec![MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(fds.len()))];
                let mut cmsg_buffer = SendAncillaryBuffer::new(&mut cmsg_space);
                let fds =
                    unsafe { slice::from_raw_parts(fds.as_ptr() as *const BorrowedFd, fds.len()) };
                cmsg_buffer.push(SendAncillaryMessage::ScmRights(fds));
                Ok(retry_on_intr(|| {
                    sendmsg(self, &iov, &mut cmsg_buffer, flags)
                })?)
            } else {
                Ok(retry_on_intr(|| send(self, bytes, flags))?)
            }
        }
    }

    /// Receive a single message from the socket
    ///
    /// Return the number of bytes received and the number of Fds received.
    ///
    /// Errors with `WouldBlock` is no message is available.
    ///
    /// A single socket message can contain several wayland messages.
    ///
    /// The `buffer` slice should be at least `MAX_BYTES_OUT` long and the `fds`
    /// slice `MAX_FDS_OUT` long, otherwise some data of the received message may
    /// be lost.
    pub fn rcv_msg(&self, buffer: &mut [u8], fds: &mut VecDeque<OwnedFd>) -> IoResult<usize> {
        #[cfg(windows)]
        {
            return self.rcv_msg_windows(buffer, fds);
        }
        #[cfg(unix)]
        {
            #[cfg(not(any(target_vendor = "apple", target_os = "redox")))]
            let flags = RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC;
            #[cfg(any(target_vendor = "apple", target_os = "redox"))]
            let flags = RecvFlags::DONTWAIT;

            let mut cmsg_space =
                [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS_OUT))];
            let mut cmsg_buffer = RecvAncillaryBuffer::new(&mut cmsg_space);
            let mut iov = [IoSliceMut::new(buffer)];
            let msg =
                retry_on_intr(|| recvmsg(&self.stream, &mut iov[..], &mut cmsg_buffer, flags))?;

            let received_fds = cmsg_buffer
                .drain()
                .filter_map(|cmsg| match cmsg {
                    RecvAncillaryMessage::ScmRights(fds) => Some(fds),
                    _ => None,
                })
                .flatten();
            fds.extend(received_fds);
            #[cfg(any(target_vendor = "apple", target_os = "redox"))]
            for fd in fds.iter() {
                if let Ok(flags) = rustix::io::fcntl_getfd(fd) {
                    let _ = rustix::io::fcntl_setfd(fd, flags | rustix::io::FdFlags::CLOEXEC);
                }
            }
            Ok(msg.bytes)
        }
    }

    #[cfg(windows)]
    fn send_msg_windows(&self, bytes: &[u8], fds: &[OwnedFd]) -> IoResult<usize> {
        let mut state = self.windows.lock().map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::Other, "wayland socket lock poisoned")
        })?;
        if state.poisoned {
            return Err(poisoned_error());
        }
        if ack_overdue(&state) {
            poison_socket(&mut state, &self.stream);
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "wayland handle acknowledgement timed out",
            ));
        }
        flush_tx(&mut state, &self.stream)?;
        if state.frame_queued {
            if !state.tx.is_empty() {
                return Err(std::io::Error::from(ErrorKind::WouldBlock));
            }
            let sent = state.queued_len;
            finish_queued_frame(&mut state);
            return Ok(sent);
        }
        if !state.tx.is_empty() {
            return Err(std::io::Error::from(ErrorKind::WouldBlock));
        }
        if bytes.is_empty() || bytes.len() > WINDOWS_MAX_PAYLOAD || fds.len() > MAX_FDS_OUT {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "wayland frame exceeds payload or fd limit",
            ));
        }
        if state.held.len() + fds.len() > WINDOWS_HELD_MAX {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "wayland handle acknowledgements are outstanding",
            ));
        }
        // Windows AF_UNIX has no SCM_RIGHTS. Keep a local duplicate so the
        // caller may close its fd when send returns. The frame names that
        // duplicate. The peer copies it with DuplicateHandle from this
        // process and never adopts the raw value. The duplicate is closed
        // only after the peer acknowledges that copy.
        let peer = recorded_peer(&mut state, self.stream.as_raw_fd())?;
        let _ = peer;
        let seq = state.next_seq;
        state.next_seq = state.next_seq.wrapping_add(1).max(1);
        state.frame_hold = state.held.len();
        state
            .tx
            .extend_from_slice(&WINDOWS_FRAME_MAGIC.to_ne_bytes());
        state
            .tx
            .extend_from_slice(&(bytes.len() as u32).to_ne_bytes());
        state
            .tx
            .extend_from_slice(&(fds.len() as u32).to_ne_bytes());
        state
            .tx
            .extend_from_slice(&wawona_portable_io::current_pid().to_ne_bytes());
        state.tx.extend_from_slice(&seq.to_ne_bytes());
        state.tx.extend_from_slice(bytes);
        for fd in fds {
            match fd.try_clone() {
                Ok(held) => {
                    let raw = held.as_raw_fd() as u64;
                    state.held.push((seq, held));
                    state.tx.extend_from_slice(&raw.to_ne_bytes());
                }
                Err(err) => {
                    let hold = state.frame_hold;
                    state.held.truncate(hold);
                    state.tx.clear();
                    return Err(err);
                }
            }
        }
        state.frame_queued = true;
        state.queued_fds = fds.len();
        state.queued_seq = seq;
        state.queued_len = bytes.len();
        flush_tx(&mut state, &self.stream)?;
        if !state.tx.is_empty() {
            return Err(std::io::Error::from(ErrorKind::WouldBlock));
        }
        finish_queued_frame(&mut state);
        Ok(bytes.len())
    }

    #[cfg(windows)]
    fn rcv_msg_windows(&self, buffer: &mut [u8], fds: &mut VecDeque<OwnedFd>) -> IoResult<usize> {
        let mut state = self.windows.lock().map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::Other, "wayland socket lock poisoned")
        })?;
        let mut tmp = [0u8; 8192];
        loop {
            if state.poisoned {
                return Err(poisoned_error());
            }
            if ack_overdue(&state) {
                poison_socket(&mut state, &self.stream);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "wayland handle acknowledgement timed out",
                ));
            }
            flush_tx(&mut state, &self.stream)?;
            if state.frame_queued && state.tx.is_empty() {
                note_frame_written(&mut state);
            }
            match take_acks(&mut state, &self.stream) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(err) => {
                    poison_socket(&mut state, &self.stream);
                    return Err(err);
                }
            }
            if state.rx.len() >= WINDOWS_HEADER {
                let magic = u32::from_ne_bytes(state.rx[0..4].try_into().unwrap());
                let payload_len = u32::from_ne_bytes(state.rx[4..8].try_into().unwrap()) as usize;
                let fd_count = u32::from_ne_bytes(state.rx[8..12].try_into().unwrap()) as usize;
                let seq = u32::from_ne_bytes(state.rx[16..20].try_into().unwrap());
                if magic != WINDOWS_FRAME_MAGIC
                    || seq == 0
                    || payload_len == 0
                    || payload_len > WINDOWS_MAX_PAYLOAD
                    || fd_count > MAX_FDS_OUT
                {
                    poison_socket(&mut state, &self.stream);
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "bad wayland frame",
                    ));
                }
                let frame_len = WINDOWS_HEADER + payload_len + fd_count * 8;
                if state.rx.len() >= frame_len {
                    let pid = u32::from_ne_bytes(state.rx[12..16].try_into().unwrap());
                    let peer = match recorded_peer(&mut state, self.stream.as_raw_fd()) {
                        Ok(peer) => peer,
                        Err(err) => {
                            poison_socket(&mut state, &self.stream);
                            return Err(err);
                        }
                    };
                    if pid != peer {
                        poison_socket(&mut state, &self.stream);
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            "wayland frame pid is not the connected peer",
                        ));
                    }
                    let copy = payload_len.min(buffer.len());
                    buffer[..copy].copy_from_slice(&state.rx[WINDOWS_HEADER..WINDOWS_HEADER + copy]);
                    let handles_at = WINDOWS_HEADER + payload_len;
                    let mut taken = Vec::new();
                    for i in 0..fd_count {
                        let at = handles_at + i * 8;
                        let raw = u64::from_ne_bytes(state.rx[at..at + 8].try_into().unwrap());
                        match wawona_portable_io::duplicate_from_pid(peer, raw, false) {
                            Ok(fd) => taken.push(wawona_portable_io::classify_received_handle(fd)),
                            Err(_) => {
                                drop(taken);
                                poison_socket(&mut state, &self.stream);
                                return Err(std::io::Error::new(
                                    std::io::ErrorKind::PermissionDenied,
                                    "wayland frame handle is not a transfer from the peer",
                                ));
                            }
                        }
                    }
                    if copy < payload_len {
                        drop(taken);
                        poison_socket(&mut state, &self.stream);
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "wayland payload larger than receive buffer",
                        ));
                    }
                    if fd_count > 0 {
                        if let Err(err) = queue_ack(&mut state, seq) {
                            drop(taken);
                            return Err(err);
                        }
                        flush_tx(&mut state, &self.stream)?;
                    }
                    state.rx.drain(..frame_len);
                    fds.extend(taken);
                    return Ok(copy);
                }
            }
            if state.rx.len() > WINDOWS_MAX_RX {
                poison_socket(&mut state, &self.stream);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "wayland frame buffer overflow",
                ));
            }
            match self.stream.recv(&mut tmp) {
                Ok(0) => {
                    poison_socket(&mut state, &self.stream);
                    return Ok(0);
                }
                Ok(n) => state.rx.extend_from_slice(&tmp[..n]),
                Err(err)
                    if err.kind() == ErrorKind::WouldBlock || err.raw_os_error() == Some(10035) =>
                {
                    return Err(std::io::Error::from(ErrorKind::WouldBlock));
                }
                Err(err) => {
                    poison_socket(&mut state, &self.stream);
                    return Err(err);
                }
            }
        }
    }
}

#[cfg(windows)]
fn poisoned_error() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotConnected,
        "wayland socket is shut down",
    )
}

#[cfg(windows)]
fn poison_socket(state: &mut WindowsSocketState, stream: &UnixStream) {
    if state.poisoned {
        return;
    }
    state.poisoned = true;
    wawona_portable_io::shutdown_socket(stream.as_raw_fd());
    state.held.clear();
    state.outstanding.clear();
    state.tx.clear();
    state.frame_queued = false;
    state.frame_written = false;
    state.queued_len = 0;
}

#[cfg(windows)]
fn recorded_peer(state: &mut WindowsSocketState, socket: RawFd) -> IoResult<u32> {
    let peer = wawona_portable_io::peer_pid(socket)?;
    match state.peer {
        Some(recorded) if recorded != peer => Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "wayland peer pid changed",
        )),
        Some(recorded) => Ok(recorded),
        None => {
            state.peer = Some(peer);
            Ok(peer)
        }
    }
}

#[cfg(windows)]
fn ack_overdue(state: &WindowsSocketState) -> bool {
    state
        .outstanding
        .iter()
        .any(|(_, since)| since.elapsed() >= WINDOWS_ACK_WAIT)
}

#[cfg(windows)]
fn note_frame_written(state: &mut WindowsSocketState) {
    if state.frame_queued && !state.frame_written && state.tx.is_empty() {
        state.frame_written = true;
        if state.queued_fds > 0 {
            state
                .outstanding
                .push((state.queued_seq, std::time::Instant::now()));
        }
    }
}

#[cfg(windows)]
fn finish_queued_frame(state: &mut WindowsSocketState) {
    note_frame_written(state);
    state.frame_queued = false;
    state.frame_written = false;
    state.queued_fds = 0;
    state.queued_seq = 0;
    state.queued_len = 0;
}

#[cfg(windows)]
fn flush_tx(state: &mut WindowsSocketState, stream: &UnixStream) -> IoResult<()> {
    while !state.tx.is_empty() {
        match stream.send(&state.tx) {
            Ok(0) => {
                poison_socket(state, stream);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "wayland socket closed",
                ));
            }
            Ok(n) => {
                state.tx.drain(..n);
            }
            Err(err)
                if err.kind() == ErrorKind::WouldBlock
                    || err.kind() == ErrorKind::Interrupted
                    || err.raw_os_error() == Some(10035) =>
            {
                return Ok(());
            }
            Err(err) => {
                poison_socket(state, stream);
                return Err(err);
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn queue_ack(state: &mut WindowsSocketState, seq: u32) -> IoResult<()> {
    if state.tx.len() + WINDOWS_HEADER > WINDOWS_MAX_TX {
        return Err(std::io::Error::from(ErrorKind::WouldBlock));
    }
    state
        .tx
        .extend_from_slice(&WINDOWS_FRAME_MAGIC.to_ne_bytes());
    state.tx.extend_from_slice(&0u32.to_ne_bytes());
    state.tx.extend_from_slice(&0u32.to_ne_bytes());
    state
        .tx
        .extend_from_slice(&wawona_portable_io::current_pid().to_ne_bytes());
    state.tx.extend_from_slice(&seq.to_ne_bytes());
    Ok(())
}

#[cfg(windows)]
impl Socket {
    fn flush_windows_tx(&self) -> IoResult<()> {
        let mut state = self.windows.lock().map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::Other, "wayland socket lock poisoned")
        })?;
        if state.poisoned {
            return Err(poisoned_error());
        }
        flush_tx(&mut state, &self.stream)?;
        if state.frame_queued && state.tx.is_empty() {
            note_frame_written(&mut state);
        }
        if !state.tx.is_empty() {
            return Err(std::io::Error::from(ErrorKind::WouldBlock));
        }
        Ok(())
    }
}

#[cfg(windows)]
fn take_acks(state: &mut WindowsSocketState, stream: &UnixStream) -> IoResult<bool> {
    let mut consumed = false;
    let mut off = 0;
    while state.rx.len().saturating_sub(off) >= WINDOWS_HEADER {
        let magic = u32::from_ne_bytes(state.rx[off..off + 4].try_into().unwrap());
        let payload_len = u32::from_ne_bytes(state.rx[off + 4..off + 8].try_into().unwrap()) as usize;
        let fd_count = u32::from_ne_bytes(state.rx[off + 8..off + 12].try_into().unwrap()) as usize;
        let pid = u32::from_ne_bytes(state.rx[off + 12..off + 16].try_into().unwrap());
        let seq = u32::from_ne_bytes(state.rx[off + 16..off + 20].try_into().unwrap());
        if magic != WINDOWS_FRAME_MAGIC
            || seq == 0
            || payload_len > WINDOWS_MAX_PAYLOAD
            || fd_count > MAX_FDS_OUT
            || (payload_len == 0 && fd_count != 0)
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "bad wayland frame",
            ));
        }
        let frame_len = if payload_len == 0 {
            WINDOWS_HEADER
        } else {
            WINDOWS_HEADER + payload_len + fd_count * 8
        };
        if state.rx.len() - off < frame_len {
            break;
        }
        if payload_len != 0 {
            off += frame_len;
            continue;
        }
        let peer = recorded_peer(state, stream.as_raw_fd())?;
        if pid != peer {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "wayland acknowledgement pid is not the connected peer",
            ));
        }
        if !state.outstanding.iter().any(|(held_seq, _)| *held_seq == seq) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "wayland acknowledgement sequence is not outstanding",
            ));
        }
        state.held.retain(|(held_seq, _)| *held_seq != seq);
        state.outstanding.retain(|(held_seq, _)| *held_seq != seq);
        state.rx.drain(off..off + frame_len);
        consumed = true;
    }
    Ok(consumed)
}

#[cfg(windows)]
impl Drop for Socket {
    fn drop(&mut self) {
        if let Ok(mut state) = self.windows.lock() {
            poison_socket(&mut state, &self.stream);
        }
    }
}

impl From<UnixStream> for Socket {
    fn from(stream: UnixStream) -> Self {
        // Apple Darwin doesn't have MSG_NOSIGNAL; uses SO_NOSIGPIPE instead
        #[cfg(target_vendor = "apple")]
        let _ = rustix::net::sockopt::set_socket_nosigpipe(&stream, true);
        let _ = stream.set_nonblocking(true);
        Self {
            stream,
            #[cfg(windows)]
            windows: std::sync::Mutex::new(WindowsSocketState::default()),
        }
    }
}

impl AsFd for Socket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.stream.as_fd()
    }
}

impl AsRawFd for Socket {
    fn as_raw_fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }
}

/*
 * BufferedSocket
 */

/// An adapter around a raw Socket that directly handles buffering and
/// conversion from/to wayland messages
#[derive(Debug)]
pub struct BufferedSocket {
    socket: Socket,
    in_data: Buffer<u8>,
    in_fds: VecDeque<OwnedFd>,
    out_data: Buffer<u8>,
    out_fds: Vec<OwnedFd>,
    max_buffer_size: Option<usize>,
}

impl BufferedSocket {
    /// Wrap a Socket into a Buffered Socket
    pub fn new(socket: Socket, max_buffer_size: Option<usize>) -> Self {
        Self {
            socket,
            in_data: Buffer::new(DEFAULT_MAX_BUFFER_SIZE),
            in_fds: VecDeque::new(),
            out_data: Buffer::new(DEFAULT_MAX_BUFFER_SIZE),
            out_fds: Vec::new(),
            max_buffer_size: max_buffer_size.map(round_max_buffer_size),
        }
    }

    /// Flush the contents of the outgoing buffer into the socket
    pub fn flush(&mut self) -> IoResult<()> {
        #[cfg(windows)]
        self.socket.flush_windows_tx()?;
        let bytes = self.out_data.get_contents();
        let fds = &self.out_fds;
        let mut written_bytes = 0;
        let mut written_fds = 0;
        let mut ret = Ok(());
        while written_bytes < bytes.len() {
            let mut bytes_to_write = &bytes[written_bytes..];
            let mut fds_to_write = &fds[written_fds..];
            if fds_to_write.len() > MAX_FDS_OUT {
                // While we need to send more than MAX_FDS_OUT fds,
                // send them with separate send_msg calls in MAX_FDS_OUT sized chunks
                // together with 1 byte of normal data.
                // This achieves the same that libwayland does in wl_connection_flush
                // and ensures that all file descriptors are sent
                // before we run out of bytes of normal data to send.
                bytes_to_write = &bytes_to_write[..1];
                fds_to_write = &fds_to_write[..MAX_FDS_OUT];
            }
            if bytes_to_write.len() > MAX_BYTES_OUT {
                // Also ensure the MAX_BYTES_OUT limit, this stays redundant as long
                // as self.out_data has a fixed MAX_BYTES_OUT size and cannot grow.
                bytes_to_write = &bytes_to_write[..MAX_BYTES_OUT];
            }
            match self.socket.send_msg(bytes_to_write, fds_to_write) {
                Ok(0) => {
                    // This branch should be unreachable because
                    // a non-zero sized send or sendmsg should never return 0
                    written_fds += fds_to_write.len();
                    break;
                }
                Ok(count) => {
                    written_bytes += count;
                    written_fds += fds_to_write.len();
                }
                Err(error) => {
                    ret = Err(error);
                    break;
                }
            }
        }
        // Either the flush is done or got an error, so clean up and
        // remove the data and the fds which were sent form the outgoing buffers
        self.out_data.offset(written_bytes);
        self.out_data.move_to_front();
        self.out_fds.drain(..written_fds);
        ret
    }

    // internal method
    //
    // attempts to write a message in the internal out buffers,
    // returns true if successful
    //
    // if false is returned, it means there is not enough space
    // in the buffer
    fn attempt_write_message(&mut self, msg: &Message<u32, RawFd>) -> IoResult<bool> {
        let fds_len = self.out_fds.len();
        loop {
            match write_to_buffers(msg, self.out_data.get_writable_storage(), &mut self.out_fds) {
                Ok(bytes_out) => {
                    self.out_data.advance(bytes_out);
                    return Ok(true);
                }
                Err(MessageWriteError::BufferTooSmall) => {
                    self.out_fds.truncate(fds_len);
                    if self
                        .max_buffer_size
                        .is_some_and(|s| s <= self.out_data.storage.len())
                    {
                        return Ok(false);
                    }
                    self.out_data.increase_capacity();
                }
                Err(MessageWriteError::DupFdFailed(e)) => {
                    return Err(e);
                }
            }
        }
    }

    /// Write a message to the outgoing buffer
    ///
    /// This method may flush the internal buffer if necessary (if it is full).
    ///
    /// If the message is too big to fit in the buffer, the error `Error::Sys(E2BIG)`
    /// will be returned.
    pub fn write_message(&mut self, msg: &Message<u32, RawFd>) -> IoResult<()> {
        if !self.attempt_write_message(msg)? {
            // the attempt failed, there is not enough space in the buffer
            // we need to flush it
            if let Err(e) = self.flush() {
                if e.kind() != ErrorKind::WouldBlock {
                    return Err(e);
                }
            }
            if !self.attempt_write_message(msg)? {
                // If this fails again, this means the message is too big
                // to be transmitted at all
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "message too big",
                ));
            }
        }
        Ok(())
    }

    /// Try to fill the incoming buffers of this socket, to prepare
    /// a new round of parsing.
    pub fn fill_incoming_buffers(&mut self) -> IoResult<()> {
        // reorganize the buffers
        self.in_data.move_to_front();
        // receive a message
        let in_bytes = {
            let bytes = self.in_data.get_writable_storage();
            self.socket.rcv_msg(bytes, &mut self.in_fds)?
        };
        if in_bytes == 0 {
            // the other end of the socket was closed
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "wayland socket closed",
            ));
        }
        // advance the storage
        self.in_data.advance(in_bytes);
        Ok(())
    }

    /// Read and deserialize a single message from the incoming buffers socket
    ///
    /// This method requires one closure that given an object id and an opcode,
    /// must provide the signature of the associated request/event, in the form of
    /// a `&'static [ArgumentType]`.
    pub fn read_one_message<F>(
        &mut self,
        mut signature: F,
    ) -> Result<Message<u32, OwnedFd>, MessageParseError>
    where
        F: FnMut(u32, u16) -> Option<&'static [ArgumentType]>,
    {
        let (msg, read_data) = {
            let data = self.in_data.get_contents();
            if data.len() < 2 * 4 {
                return Err(MessageParseError::MissingData);
            }
            let object_id = u32::from_ne_bytes([data[0], data[1], data[2], data[3]]);
            let word_2 = u32::from_ne_bytes([data[4], data[5], data[6], data[7]]);
            let opcode = (word_2 & 0x0000_FFFF) as u16;
            if let Some(sig) = signature(object_id, opcode) {
                match parse_message(data, sig, &mut self.in_fds) {
                    Ok((msg, rest_data)) => (msg, data.len() - rest_data.len()),
                    Err(e) => return Err(e),
                }
            } else {
                // no signature found ?
                return Err(MessageParseError::Malformed);
            }
        };

        self.in_data.offset(read_data);

        Ok(msg)
    }

    pub fn set_max_buffer_size(&mut self, max_buffer_size: Option<usize>) {
        // TODO: what if it decreases?
        self.max_buffer_size = max_buffer_size.map(round_max_buffer_size);
    }
}

impl AsRawFd for BufferedSocket {
    fn as_raw_fd(&self) -> RawFd {
        self.socket.as_raw_fd()
    }
}

impl AsFd for BufferedSocket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }
}

/*
 * Buffer
 */
#[derive(Debug)]
struct Buffer<T: Copy> {
    storage: Vec<T>,
    occupied: usize,
    offset: usize,
}

impl<T: Copy + Default> Buffer<T> {
    fn new(size: usize) -> Self {
        Self {
            storage: vec![T::default(); size],
            occupied: 0,
            offset: 0,
        }
    }

    /// Advance the internal counter of occupied space
    fn advance(&mut self, bytes: usize) {
        self.occupied += bytes;
    }

    /// Advance the read offset of current occupied space
    fn offset(&mut self, bytes: usize) {
        self.offset += bytes;
    }

    fn increase_capacity(&mut self) {
        let new_len = self.storage.len() * 2;
        self.storage.resize_with(new_len, Default::default);
    }

    /// Clears the contents of the buffer
    ///
    /// This only sets the counter of occupied space back to zero,
    /// allowing previous content to be overwritten.
    #[allow(unused)]
    fn clear(&mut self) {
        self.occupied = 0;
        self.offset = 0;
    }

    /// Get the current contents of the occupied space of the buffer
    fn get_contents(&self) -> &[T] {
        &self.storage[(self.offset)..(self.occupied)]
    }

    /// Get mutable access to the unoccupied space of the buffer
    fn get_writable_storage(&mut self) -> &mut [T] {
        &mut self.storage[(self.occupied)..]
    }

    /// Move the unread contents of the buffer to the front, to ensure
    /// maximal write space availability
    fn move_to_front(&mut self) {
        if self.occupied > self.offset {
            self.storage.copy_within((self.offset)..(self.occupied), 0)
        }
        self.occupied -= self.offset;
        self.offset = 0;
    }
}

fn round_max_buffer_size(max_buffer_size: usize) -> usize {
    max_buffer_size
        .checked_next_power_of_two()
        .unwrap_or(usize::MAX)
        .max(DEFAULT_MAX_BUFFER_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{AllowNull, Argument, ArgumentType, Message};

    use std::ffi::CString;
    use wawona_portable_io::IntoRawFd;

    use smallvec::smallvec;

    fn same_file(a: BorrowedFd, b: BorrowedFd) -> bool {
        let stat1 = rustix::fs::fstat(a).unwrap();
        let stat2 = rustix::fs::fstat(b).unwrap();
        stat1.st_dev == stat2.st_dev && stat1.st_ino == stat2.st_ino
    }

    // check if two messages are equal
    //
    // if arguments contain FDs, check that the fd point to
    // the same file, rather than are the same number.
    fn assert_eq_msgs<Fd: AsRawFd + std::fmt::Debug>(
        msg1: &Message<u32, Fd>,
        msg2: &Message<u32, Fd>,
    ) {
        assert_eq!(msg1.sender_id, msg2.sender_id);
        assert_eq!(msg1.opcode, msg2.opcode);
        assert_eq!(msg1.args.len(), msg2.args.len());
        for (arg1, arg2) in msg1.args.iter().zip(msg2.args.iter()) {
            if let (Argument::Fd(fd1), Argument::Fd(fd2)) = (arg1, arg2) {
                let fd1 = unsafe { BorrowedFd::borrow_raw(fd1.as_raw_fd()) };
                let fd2 = unsafe { BorrowedFd::borrow_raw(fd2.as_raw_fd()) };
                assert!(same_file(fd1, fd2));
            } else {
                assert_eq!(arg1, arg2);
            }
        }
    }

    #[test]
    fn write_read_cycle() {
        let msg = Message {
            sender_id: 42,
            opcode: 7,
            args: smallvec![
                Argument::Uint(3),
                Argument::Fixed(-89),
                Argument::Str(Some(Box::new(
                    CString::new(&b"I like trains!"[..]).unwrap()
                ))),
                Argument::Array(vec![1, 2, 3, 4, 5, 6, 7, 8, 9].into()),
                Argument::Object(88),
                Argument::NewId(56),
                Argument::Int(-25),
            ],
        };

        let (client, server) = ::wawona_portable_io::UnixStream::pair().unwrap();
        let mut client = BufferedSocket::new(Socket::from(client), Some(DEFAULT_MAX_BUFFER_SIZE));
        let mut server = BufferedSocket::new(Socket::from(server), Some(DEFAULT_MAX_BUFFER_SIZE));

        client.write_message(&msg).unwrap();
        client.flush().unwrap();

        static SIGNATURE: &[ArgumentType] = &[
            ArgumentType::Uint,
            ArgumentType::Fixed,
            ArgumentType::Str(AllowNull::No),
            ArgumentType::Array,
            ArgumentType::Object(AllowNull::No),
            ArgumentType::NewId,
            ArgumentType::Int,
        ];

        server.fill_incoming_buffers().unwrap();

        let ret_msg = server
            .read_one_message(|sender_id, opcode| {
                if sender_id == 42 && opcode == 7 {
                    Some(SIGNATURE)
                } else {
                    None
                }
            })
            .unwrap();

        assert_eq_msgs(
            &msg.map_fd(|fd| fd.as_raw_fd()),
            &ret_msg.map_fd(IntoRawFd::into_raw_fd),
        );
    }

    #[test]
    fn write_read_cycle_fd() {
        let msg = Message {
            sender_id: 42,
            opcode: 7,
            args: smallvec![
                Argument::Fd(1), // stdin
                Argument::Fd(0), // stdout
            ],
        };

        let (client, server) = ::wawona_portable_io::UnixStream::pair().unwrap();
        let mut client = BufferedSocket::new(Socket::from(client), Some(DEFAULT_MAX_BUFFER_SIZE));
        let mut server = BufferedSocket::new(Socket::from(server), Some(DEFAULT_MAX_BUFFER_SIZE));

        client.write_message(&msg).unwrap();
        client.flush().unwrap();

        static SIGNATURE: &[ArgumentType] = &[ArgumentType::Fd, ArgumentType::Fd];

        server.fill_incoming_buffers().unwrap();

        let ret_msg = server
            .read_one_message(|sender_id, opcode| {
                if sender_id == 42 && opcode == 7 {
                    Some(SIGNATURE)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq_msgs(
            &msg.map_fd(|fd| fd.as_raw_fd()),
            &ret_msg.map_fd(IntoRawFd::into_raw_fd),
        );
    }

    #[test]
    fn write_read_cycle_multiple() {
        let messages = vec![
            Message {
                sender_id: 42,
                opcode: 0,
                args: smallvec![
                    Argument::Int(42),
                    Argument::Str(Some(Box::new(CString::new(&b"I like trains"[..]).unwrap()))),
                ],
            },
            Message {
                sender_id: 42,
                opcode: 1,
                args: smallvec![
                    Argument::Fd(1), // stdin
                    Argument::Fd(0), // stdout
                ],
            },
            Message {
                sender_id: 42,
                opcode: 2,
                args: smallvec![
                    Argument::Uint(3),
                    Argument::Fd(2), // stderr
                ],
            },
        ];

        static SIGNATURES: &[&[ArgumentType]] = &[
            &[ArgumentType::Int, ArgumentType::Str(AllowNull::No)],
            &[ArgumentType::Fd, ArgumentType::Fd],
            &[ArgumentType::Uint, ArgumentType::Fd],
        ];

        let (client, server) = ::wawona_portable_io::UnixStream::pair().unwrap();
        let mut client = BufferedSocket::new(Socket::from(client), Some(DEFAULT_MAX_BUFFER_SIZE));
        let mut server = BufferedSocket::new(Socket::from(server), Some(DEFAULT_MAX_BUFFER_SIZE));

        for msg in &messages {
            client.write_message(msg).unwrap();
        }
        client.flush().unwrap();

        server.fill_incoming_buffers().unwrap();

        let mut recv_msgs = Vec::new();
        while let Ok(message) = server.read_one_message(|sender_id, opcode| {
            if sender_id == 42 {
                Some(SIGNATURES[opcode as usize])
            } else {
                None
            }
        }) {
            recv_msgs.push(message);
        }
        assert_eq!(recv_msgs.len(), 3);
        for (msg1, msg2) in messages.into_iter().zip(recv_msgs.into_iter()) {
            assert_eq_msgs(
                &msg1.map_fd(|fd| fd.as_raw_fd()),
                &msg2.map_fd(IntoRawFd::into_raw_fd),
            );
        }
    }

    #[test]
    fn parse_with_string_len_multiple_of_4() {
        let msg = Message {
            sender_id: 2,
            opcode: 0,
            args: smallvec![
                Argument::Uint(18),
                Argument::Str(Some(Box::new(CString::new(&b"wl_shell"[..]).unwrap()))),
                Argument::Uint(1),
            ],
        };

        let (client, server) = ::wawona_portable_io::UnixStream::pair().unwrap();
        let mut client = BufferedSocket::new(Socket::from(client), Some(DEFAULT_MAX_BUFFER_SIZE));
        let mut server = BufferedSocket::new(Socket::from(server), Some(DEFAULT_MAX_BUFFER_SIZE));

        client.write_message(&msg).unwrap();
        client.flush().unwrap();

        static SIGNATURE: &[ArgumentType] = &[
            ArgumentType::Uint,
            ArgumentType::Str(AllowNull::No),
            ArgumentType::Uint,
        ];

        server.fill_incoming_buffers().unwrap();

        let ret_msg = server
            .read_one_message(|sender_id, opcode| {
                if sender_id == 2 && opcode == 0 {
                    Some(SIGNATURE)
                } else {
                    None
                }
            })
            .unwrap();

        assert_eq_msgs(
            &msg.map_fd(|fd| fd.as_raw_fd()),
            &ret_msg.map_fd(IntoRawFd::into_raw_fd),
        );
    }
}
