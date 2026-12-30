//! Windows descriptors. A Wayland "fd" is a kernel HANDLE or SOCKET.

use std::fs::File;
use std::io::{self, Read, Write};
use std::marker::PhantomData;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};

use socket2::{Domain, SockAddr, Socket, Type};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, DUPLICATE_SAME_ACCESS, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Networking::WinSock::{closesocket, WSAIoctl, WSAStartup, SOCKET, WSADATA};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};

pub type RawFd = isize;

static WINSOCK: Once = Once::new();

fn init_winsock() {
    WINSOCK.call_once(|| {
        let mut data = WSADATA::default();
        // SAFETY: WSAStartup is the process-wide Winsock initializer.
        let rc = unsafe { WSAStartup(0x0202, &mut data) };
        if rc != 0 {
            panic!("WSAStartup failed: {rc}");
        }
    });
}

fn last_error() -> io::Error {
    io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)
}

fn socket_marks() -> &'static std::sync::Mutex<std::collections::HashSet<RawFd>> {
    static MARKS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<RawFd>>> =
        std::sync::OnceLock::new();
    MARKS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn is_socket(raw: RawFd) -> bool {
    socket_marks()
        .lock()
        .map(|marks| marks.contains(&raw))
        .unwrap_or(false)
}

fn mark_socket(raw: RawFd) {
    if let Ok(mut marks) = socket_marks().lock() {
        marks.insert(raw);
    }
    track_handle(raw);
}

fn owned_handles() -> &'static std::sync::Mutex<std::collections::HashSet<RawFd>> {
    static HANDLES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<RawFd>>> =
        std::sync::OnceLock::new();
    HANDLES.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn track_handle(raw: RawFd) {
    if raw == 0 || raw == -1 {
        return;
    }
    if let Ok(mut handles) = owned_handles().lock() {
        handles.insert(raw);
    }
}

fn untrack_handle(raw: RawFd) {
    if let Ok(mut handles) = owned_handles().lock() {
        handles.remove(&raw);
    }
}

/// True when this process already owns `raw` through an `OwnedFd`.
pub fn handle_is_owned(raw: u64) -> bool {
    owned_handles()
        .lock()
        .map(|handles| handles.contains(&(raw as RawFd)))
        .unwrap_or(false)
}

fn unmark_socket(raw: RawFd) {
    if let Ok(mut marks) = socket_marks().lock() {
        marks.remove(&raw);
    }
    untrack_handle(raw);
}

#[derive(Debug)]
pub struct OwnedFd {
    raw: RawFd,
    socket: bool,
}

impl OwnedFd {
    fn own(raw: RawFd, socket: bool) -> Self {
        track_handle(raw);
        Self { raw, socket }
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        duplicate(self.raw, self.socket)
    }

    pub fn as_raw_fd(&self) -> RawFd {
        self.raw
    }
}

impl Drop for OwnedFd {
    fn drop(&mut self) {
        untrack_handle(self.raw);
        close_raw(self.raw, self.socket);
    }
}

impl AsRawFd for OwnedFd {
    fn as_raw_fd(&self) -> RawFd {
        self.raw
    }
}

impl AsFd for OwnedFd {
    fn as_fd(&self) -> BorrowedFd<'_> {
        BorrowedFd {
            raw: self.raw,
            socket: self.socket,
            _life: PhantomData,
        }
    }
}

impl FromRawFd for OwnedFd {
    unsafe fn from_raw_fd(raw: RawFd) -> Self {
        Self::own(raw, is_socket(raw))
    }
}

impl IntoRawFd for OwnedFd {
    fn into_raw_fd(self) -> RawFd {
        let raw = self.raw;
        untrack_handle(raw);
        std::mem::forget(self);
        raw
    }
}

impl From<File> for OwnedFd {
    fn from(file: File) -> Self {
        let raw = file.into_raw_handle() as RawFd;
        Self::own(raw, false)
    }
}

impl From<OwnedFd> for File {
    fn from(fd: OwnedFd) -> Self {
        let raw = fd.into_raw_fd();
        // SAFETY: OwnedFd owns this HANDLE and forgets it above.
        unsafe { File::from_raw_handle(raw as RawHandle) }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BorrowedFd<'a> {
    raw: RawFd,
    socket: bool,
    _life: PhantomData<&'a OwnedFd>,
}

impl BorrowedFd<'_> {
    pub fn try_clone_to_owned(&self) -> io::Result<OwnedFd> {
        duplicate(self.raw, self.socket)
    }

    /// # Safety
    /// `raw` must stay open for the returned borrow lifetime.
    pub unsafe fn borrow_raw(raw: RawFd) -> BorrowedFd<'static> {
        BorrowedFd {
            raw,
            socket: is_socket(raw),
            _life: PhantomData,
        }
    }
}

impl AsRawFd for isize {
    fn as_raw_fd(&self) -> RawFd {
        *self
    }
}

impl AsRawFd for BorrowedFd<'_> {
    fn as_raw_fd(&self) -> RawFd {
        self.raw
    }
}

impl AsFd for BorrowedFd<'_> {
    fn as_fd(&self) -> BorrowedFd<'_> {
        *self
    }
}

pub trait AsFd {
    fn as_fd(&self) -> BorrowedFd<'_>;
}

pub trait AsRawFd {
    fn as_raw_fd(&self) -> RawFd;
}

pub trait FromRawFd {
    /// # Safety
    /// `raw` must be an open handle owned by the caller.
    unsafe fn from_raw_fd(raw: RawFd) -> Self;
}

pub trait IntoRawFd {
    fn into_raw_fd(self) -> RawFd;
}

impl AsFd for File {
    fn as_fd(&self) -> BorrowedFd<'_> {
        BorrowedFd {
            raw: self.as_raw_handle() as RawFd,
            socket: false,
            _life: PhantomData,
        }
    }
}

impl AsRawFd for File {
    fn as_raw_fd(&self) -> RawFd {
        self.as_raw_handle() as RawFd
    }
}

fn duplicate(raw: RawFd, socket: bool) -> io::Result<OwnedFd> {
    let mut out: HANDLE = INVALID_HANDLE_VALUE;
    // SAFETY: both process handles are the current process.
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            raw as HANDLE,
            GetCurrentProcess(),
            &mut out,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    if ok == 0 {
        return Err(last_error());
    }
    let raw = out as RawFd;
    if socket {
        mark_socket(raw);
    }
    Ok(OwnedFd::own(raw, socket))
}

fn close_raw(raw: RawFd, socket: bool) {
    if raw == 0 || raw == -1 {
        return;
    }
    if socket {
        unmark_socket(raw);
        // SAFETY: raw is a SOCKET we own.
        unsafe {
            closesocket(raw as SOCKET);
        }
    } else {
        // SAFETY: raw is a HANDLE we own.
        unsafe {
            CloseHandle(raw as HANDLE);
        }
    }
}

/// Mark a handle copied from another process when it is a socket.
/// The local socket table does not know handles this process did not create.
pub fn classify_received_handle(fd: OwnedFd) -> OwnedFd {
    if fd.socket || !handle_is_socket(fd.raw) {
        return fd;
    }
    let raw = fd.into_raw_fd();
    mark_socket(raw);
    OwnedFd::own(raw, true)
}

fn handle_is_socket(raw: RawFd) -> bool {
    use windows_sys::Win32::Networking::WinSock::{getsockopt, SOL_SOCKET, SO_TYPE};
    init_winsock();
    let mut kind = 0i32;
    let mut len = std::mem::size_of::<i32>() as i32;
    // SAFETY: kind and len are writable, and raw is only probed.
    let rc = unsafe {
        getsockopt(
            raw as SOCKET,
            SOL_SOCKET,
            SO_TYPE,
            (&mut kind as *mut i32).cast(),
            &mut len,
        )
    };
    rc == 0
}

/// Duplicate `raw` from `pid` into this process. The returned handle is new.
/// `raw` must name a handle owned by `pid`, not a handle in this process.
pub fn duplicate_from_pid(pid: u32, raw: u64, socket: bool) -> io::Result<OwnedFd> {
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_DUP_HANDLE};
    if pid == 0 || raw == 0 || raw == u64::MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid pid or handle",
        ));
    }
    // SAFETY: OpenProcess returns a handle we close below.
    let process = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, pid) };
    if process.is_null() {
        return Err(last_error());
    }
    let mut out: HANDLE = INVALID_HANDLE_VALUE;
    let ok = unsafe {
        DuplicateHandle(
            process,
            raw as HANDLE,
            GetCurrentProcess(),
            &mut out,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    unsafe {
        CloseHandle(process);
    }
    if ok == 0 {
        return Err(last_error());
    }
    let raw = out as RawFd;
    if socket {
        mark_socket(raw);
    }
    Ok(OwnedFd::own(raw, socket))
}

pub fn current_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

/// Shut down both directions of a connected socket. Used to poison a
/// transport before unacknowledged handle duplicates are released.
pub fn shutdown_socket(socket: RawFd) {
    use windows_sys::Win32::Networking::WinSock::shutdown;
    init_winsock();
    // SAFETY: socket is a connected SOCKET owned by the caller. SD_BOTH is 2.
    unsafe {
        shutdown(socket as SOCKET, 2);
    }
}

/// PID of the process on the other end of a connected AF_UNIX socket.
pub fn peer_pid(socket: RawFd) -> io::Result<u32> {
    // SIO_AF_UNIX_GETPEERPID from afunix.h: IOC_OUT | IOC_VENDOR | 256.
    const SIO_AF_UNIX_GETPEERPID: u32 = 0x5800_0100;
    init_winsock();
    let mut pid = 0u32;
    let mut returned = 0u32;
    // SAFETY: socket is a connected AF_UNIX SOCKET, and pid is a writable u32.
    let rc = unsafe {
        WSAIoctl(
            socket as SOCKET,
            SIO_AF_UNIX_GETPEERPID,
            std::ptr::null(),
            0,
            (&mut pid as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
            &mut returned,
            std::ptr::null_mut(),
            None,
        )
    };
    if rc != 0 || pid == 0 {
        return Err(last_error());
    }
    Ok(pid)
}

/// Duplicate `raw` from this process into `pid`. The returned value is a handle
/// in the target process. The caller still owns `raw`.
pub fn duplicate_into_pid(pid: u32, raw: RawFd) -> io::Result<u64> {
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_DUP_HANDLE};
    if pid == 0 || raw == 0 || raw == -1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid pid or handle",
        ));
    }
    // SAFETY: OpenProcess returns a handle we close below.
    let process = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, pid) };
    if process.is_null() {
        return Err(last_error());
    }
    let mut out: HANDLE = INVALID_HANDLE_VALUE;
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            raw as HANDLE,
            process,
            &mut out,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    unsafe {
        CloseHandle(process);
    }
    if ok == 0 {
        return Err(last_error());
    }
    Ok(out as u64)
}

/// Close a handle that lives in `pid`. Used to unwind a transfer that duplicated
/// into the peer and then failed before the peer took ownership.
pub fn close_in_pid(pid: u32, raw: u64) -> io::Result<()> {
    use windows_sys::Win32::Foundation::DUPLICATE_CLOSE_SOURCE;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_DUP_HANDLE};
    if pid == 0 || raw == 0 {
        return Ok(());
    }
    // SAFETY: OpenProcess returns a handle we close below.
    let process = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, pid) };
    if process.is_null() {
        return Err(last_error());
    }
    let mut out: HANDLE = INVALID_HANDLE_VALUE;
    let ok = unsafe {
        DuplicateHandle(
            process,
            raw as HANDLE,
            GetCurrentProcess(),
            &mut out,
            0,
            0,
            DUPLICATE_CLOSE_SOURCE,
        )
    };
    unsafe {
        CloseHandle(process);
        if ok != 0 && !out.is_null() && out != INVALID_HANDLE_VALUE {
            CloseHandle(out);
        }
    }
    if ok == 0 {
        return Err(last_error());
    }
    Ok(())
}

#[derive(Debug)]
pub struct UnixStream {
    socket: Socket,
}

impl UnixStream {
    pub fn connect(path: impl AsRef<Path>) -> io::Result<Self> {
        init_winsock();
        let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
        socket.connect(&SockAddr::unix(path.as_ref())?)?;
        mark_socket(raw_socket(&socket));
        Ok(Self { socket })
    }

    pub fn pair() -> io::Result<(Self, Self)> {
        socket_pair()
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.socket.set_nonblocking(nonblocking)
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        let socket = self.socket.try_clone()?;
        mark_socket(raw_socket(&socket));
        Ok(Self { socket })
    }

    pub fn send(&self, buf: &[u8]) -> io::Result<usize> {
        self.socket.send(buf)
    }

    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        let uninit = unsafe {
            std::slice::from_raw_parts_mut(
                buf.as_mut_ptr().cast::<std::mem::MaybeUninit<u8>>(),
                buf.len(),
            )
        };
        self.socket.recv(uninit)
    }
}

impl From<OwnedFd> for UnixStream {
    fn from(fd: OwnedFd) -> Self {
        use std::os::windows::io::FromRawSocket;
        let raw = fd.into_raw_fd();
        mark_socket(raw);
        // SAFETY: raw is a SOCKET owned by the caller-provided fd.
        let socket = unsafe { Socket::from_raw_socket(raw as _) };
        Self { socket }
    }
}

impl IntoRawFd for UnixStream {
    fn into_raw_fd(self) -> RawFd {
        let raw = raw_socket(&self.socket);
        std::mem::forget(self);
        raw
    }
}

impl UnixStream {
    pub fn incoming(&self) -> Incoming<'_> {
        Incoming {
            listener: None,
            stream_owner: Some(self),
        }
    }
}

impl UnixListener {
    pub fn incoming(&self) -> Incoming<'_> {
        Incoming {
            listener: Some(self),
            stream_owner: None,
        }
    }
}

pub struct Incoming<'a> {
    listener: Option<&'a UnixListener>,
    stream_owner: Option<&'a UnixStream>,
}

impl Iterator for Incoming<'_> {
    type Item = io::Result<UnixStream>;

    fn next(&mut self) -> Option<Self::Item> {
        let listener = self.listener?;
        Some(listener.accept().map(|(stream, ())| stream))
    }
}

impl Read for UnixStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.socket.read(buf)
    }
}

impl Write for UnixStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.socket.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

impl AsRawFd for UnixStream {
    fn as_raw_fd(&self) -> RawFd {
        raw_socket(&self.socket)
    }
}

impl AsFd for UnixStream {
    fn as_fd(&self) -> BorrowedFd<'_> {
        BorrowedFd {
            raw: raw_socket(&self.socket),
            socket: true,
            _life: PhantomData,
        }
    }
}

impl Drop for UnixStream {
    fn drop(&mut self) {
        unmark_socket(raw_socket(&self.socket));
    }
}

#[derive(Debug)]
pub struct UnixListener {
    socket: Socket,
    path: PathBuf,
}

impl UnixListener {
    pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
        init_winsock();
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let _ = std::fs::remove_file(&path);
        let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
        socket.bind(&SockAddr::unix(&path)?)?;
        socket.listen(128)?;
        mark_socket(raw_socket(&socket));
        Ok(Self { socket, path })
    }

    pub fn accept(&self) -> io::Result<(UnixStream, ())> {
        let (socket, _) = self.socket.accept()?;
        mark_socket(raw_socket(&socket));
        Ok((UnixStream { socket }, ()))
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.socket.set_nonblocking(nonblocking)
    }
}

impl AsRawFd for UnixListener {
    fn as_raw_fd(&self) -> RawFd {
        raw_socket(&self.socket)
    }
}

impl AsFd for UnixListener {
    fn as_fd(&self) -> BorrowedFd<'_> {
        BorrowedFd {
            raw: raw_socket(&self.socket),
            socket: true,
            _life: PhantomData,
        }
    }
}

impl Drop for UnixListener {
    fn drop(&mut self) {
        unmark_socket(raw_socket(&self.socket));
        let _ = std::fs::remove_file(&self.path);
    }
}

impl From<OwnedFd> for UnixListener {
    fn from(fd: OwnedFd) -> Self {
        use std::os::windows::io::FromRawSocket;
        let raw = fd.into_raw_fd();
        mark_socket(raw);
        // SAFETY: raw is a listening SOCKET owned by the caller-provided fd.
        let socket = unsafe { Socket::from_raw_socket(raw as _) };
        Self {
            socket,
            path: PathBuf::new(),
        }
    }
}

macro_rules! impl_as_socket {
    ($ty:ty) => {
        impl std::os::windows::io::AsRawSocket for $ty {
            fn as_raw_socket(&self) -> std::os::windows::io::RawSocket {
                use crate::AsRawFd;
                self.as_raw_fd() as std::os::windows::io::RawSocket
            }
        }
        impl std::os::windows::io::AsSocket for $ty {
            fn as_socket(&self) -> std::os::windows::io::BorrowedSocket<'_> {
                unsafe {
                    std::os::windows::io::BorrowedSocket::borrow_raw(
                        std::os::windows::io::AsRawSocket::as_raw_socket(self),
                    )
                }
            }
        }
    };
}

impl_as_socket!(OwnedFd);
impl_as_socket!(BorrowedFd<'_>);
impl_as_socket!(UnixStream);
impl_as_socket!(UnixListener);

/// Read a Wayland selection transfer.
///
/// Success requires a real pipe EOF. An idle writer or a deadline does not
/// turn a partial buffer into a completed transfer.
pub fn read_transfer(fd: OwnedFd, max_bytes: usize) -> io::Result<Vec<u8>> {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Storage::FileSystem::ReadFile;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;

    let handle = fd.as_raw_fd() as HANDLE;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut buf = Vec::new();
    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "selection transfer timed out",
            ));
        }
        let mut avail = 0u32;
        // SAFETY: handle is the live read end owned by fd for this call.
        let peeked = unsafe {
            PeekNamedPipe(
                handle,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut avail,
                std::ptr::null_mut(),
            )
        };
        if peeked == 0 {
            let err = last_error();
            // ERROR_BROKEN_PIPE
            if err.raw_os_error() == Some(109) {
                break;
            }
            return Err(err);
        }
        if avail > 0 {
            let want = (avail as usize).min(max_bytes.saturating_sub(buf.len()).saturating_add(1));
            let mut chunk = vec![0u8; want.max(1)];
            let mut read = 0u32;
            // SAFETY: chunk is writable for `want` bytes and handle is the pipe read end.
            let ok = unsafe {
                ReadFile(
                    handle,
                    chunk.as_mut_ptr(),
                    want as u32,
                    &mut read,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                let err = last_error();
                if err.raw_os_error() == Some(109) {
                    break;
                }
                return Err(err);
            }
            if read == 0 {
                break;
            }
            chunk.truncate(read as usize);
            buf.extend_from_slice(&chunk);
            if buf.len() > max_bytes {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "selection transfer exceeds the size limit",
                ));
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "selection transfer timed out",
                ));
            }
            continue;
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "selection transfer timed out",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(fd);
    Ok(buf)
}

/// Anonymous pipe. The read end is returned first.
/// Write every byte, or stop when `timeout` expires. The descriptor is closed on return.
pub fn write_all_deadline(fd: OwnedFd, payload: &[u8], timeout: std::time::Duration) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::WriteFile;
    use windows_sys::Win32::System::Pipes::{SetNamedPipeHandleState, PIPE_NOWAIT};

    let socket = fd.socket || handle_is_socket(fd.raw);
    if socket {
        let raw = fd.into_raw_fd();
        mark_socket(raw);
        // SAFETY: raw is a SOCKET owned by this function until the stream drops.
        let mut stream = UnixStream::from(unsafe { OwnedFd::from_raw_fd(raw) });
        stream.set_nonblocking(true)?;
        let deadline = std::time::Instant::now() + timeout;
        let mut written = 0usize;
        while written < payload.len() {
            if std::time::Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "drop transfer write timed out",
                ));
            }
            match stream.write(&payload[written..]) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "drop transfer wrote zero bytes",
                    ));
                }
                Ok(n) => written += n,
                Err(err)
                    if err.kind() == io::ErrorKind::WouldBlock
                        || err.kind() == io::ErrorKind::Interrupted =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(err) => return Err(err),
            }
        }
        return Ok(());
    }

    let mode = PIPE_NOWAIT;
    // SAFETY: fd owns this pipe handle for the duration of the write.
    let ok = unsafe {
        SetNamedPipeHandleState(
            fd.as_raw_fd() as HANDLE,
            &mode,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(last_error());
    }
    let deadline = std::time::Instant::now() + timeout;
    let mut written = 0usize;
    while written < payload.len() {
        if std::time::Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "drop transfer write timed out",
            ));
        }
        let chunk = (payload.len() - written).min(u32::MAX as usize) as u32;
        let mut wrote = 0u32;
        // SAFETY: the handle stays open and the payload slice is valid for this call.
        let ok = unsafe {
            WriteFile(
                fd.as_raw_fd() as HANDLE,
                payload[written..].as_ptr(),
                chunk,
                &mut wrote,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(last_error());
        }
        if wrote == 0 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            continue;
        }
        written += wrote as usize;
    }
    Ok(())
}

pub fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    use windows_sys::Win32::System::Pipes::CreatePipe;
    let mut read: HANDLE = INVALID_HANDLE_VALUE;
    let mut write: HANDLE = INVALID_HANDLE_VALUE;
    let ok = unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) };
    if ok == 0 {
        return Err(last_error());
    }
    Ok((
        OwnedFd::own(read as RawFd, false),
        OwnedFd::own(write as RawFd, false),
    ))
}

/// Close a raw descriptor that is no longer owned by an `OwnedFd`.
///
/// # Safety
/// `raw` must be an open handle or socket owned by the caller.
pub unsafe fn close_raw_fd(raw: RawFd) {
    close_raw(raw, is_socket(raw));
}

pub fn socket_pair() -> io::Result<(UnixStream, UnixStream)> {
    init_winsock();
    // SystemTime can repeat across threads, and bind removes a stale path.
    // A counter keeps concurrent pairs from sharing one AF_UNIX name.
    static PAIR_SEQ: AtomicU64 = AtomicU64::new(0);
    let mut last_err = None;
    for _ in 0..8 {
        let seq = PAIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path =
            std::env::temp_dir().join(format!("wawona-pair-{}-{seq}-{stamp}.sock", current_pid()));
        match pair_at(&path) {
            Ok(pair) => return Ok(pair),
            Err(err)
                if err.kind() == io::ErrorKind::AddrInUse || err.raw_os_error() == Some(10048) =>
            {
                last_err = Some(err);
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_err.unwrap_or_else(|| {
        io::Error::new(io::ErrorKind::AddrInUse, "socket pair path stayed busy")
    }))
}

fn pair_at(path: &Path) -> io::Result<(UnixStream, UnixStream)> {
    let listener = UnixListener::bind(path)?;
    listener.set_nonblocking(false)?;
    let client = UnixStream::connect(path)?;
    let (server, _) = listener.accept()?;
    Ok((client, server))
}

fn raw_socket(socket: &Socket) -> RawFd {
    use std::os::windows::io::AsRawSocket;
    socket.as_raw_socket() as RawFd
}

/// Block until `raw` is readable, or until the socket errors.
pub fn wait_readable(raw: RawFd) -> io::Result<()> {
    use windows_sys::Win32::Networking::WinSock::{
        WSAGetLastError, WSAPoll, POLLERR, POLLHUP, POLLRDNORM, SOCKET_ERROR, WSAPOLLFD,
    };
    init_winsock();
    let mut pfd = WSAPOLLFD {
        fd: raw as SOCKET,
        events: POLLRDNORM,
        revents: 0,
    };
    loop {
        // SAFETY: pfd is a single initialized poll descriptor for this socket.
        let rc = unsafe { WSAPoll(&mut pfd, 1, -1) };
        if rc == SOCKET_ERROR {
            let code = unsafe { WSAGetLastError() };
            if code == 10004 {
                // WSAEINTR
                continue;
            }
            return Err(io::Error::from_raw_os_error(code));
        }
        if pfd.revents & (POLLRDNORM | POLLERR | POLLHUP) != 0 {
            return Ok(());
        }
    }
}

/// Byte length of the file behind `fd`.
pub fn file_size(fd: BorrowedFd<'_>) -> io::Result<u64> {
    use windows_sys::Win32::Storage::FileSystem::{
        FileStandardInfo, GetFileInformationByHandleEx, GetFileSizeEx, FILE_STANDARD_INFO,
    };
    let mut info = FILE_STANDARD_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            fd.as_raw_fd() as HANDLE,
            FileStandardInfo,
            &mut info as *mut _ as *mut _,
            std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if ok == 0 {
        let mut size = 0i64;
        let ok = unsafe { GetFileSizeEx(fd.as_raw_fd() as HANDLE, &mut size) };
        if ok == 0 {
            return Err(last_error());
        }
        return Ok(size as u64);
    }
    Ok(info.EndOfFile as u64)
}

/// Map `size` bytes of `fd` shared and writable.
///
/// # Safety
/// `fd` must stay open for the lifetime of the mapping.
pub unsafe fn map_shared(fd: BorrowedFd<'_>, size: usize, offset: u64) -> io::Result<*mut u8> {
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, MapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE, PAGE_READWRITE,
    };
    let mapping = unsafe {
        CreateFileMappingW(
            fd.as_raw_fd() as HANDLE,
            std::ptr::null(),
            PAGE_READWRITE,
            ((size as u64 + offset) >> 32) as u32,
            (size as u64 + offset) as u32,
            std::ptr::null(),
        )
    };
    if mapping.is_null() {
        return Err(last_error());
    }
    let view = unsafe {
        MapViewOfFile(
            mapping,
            FILE_MAP_READ | FILE_MAP_WRITE,
            (offset >> 32) as u32,
            offset as u32,
            size,
        )
    };
    unsafe {
        CloseHandle(mapping);
    }
    if view.Value.is_null() {
        return Err(last_error());
    }
    Ok(view.Value as *mut u8)
}

/// Unmap a view created by [`map_shared`].
///
/// # Safety
/// `ptr` must come from [`map_shared`].
pub unsafe fn unmap_shared(ptr: *mut u8, _size: usize) -> io::Result<()> {
    use windows_sys::Win32::System::Memory::UnmapViewOfFile;
    use windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS;
    let ok = unsafe {
        UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
            Value: ptr as *mut _,
        })
    };
    if ok == 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Replace a mapped view with anonymous zeroed pages at the same address.
///
/// # Safety
/// `ptr` must be a mapping of `size` bytes.
pub unsafe fn replace_with_anonymous(ptr: *mut u8, size: usize) -> io::Result<()> {
    use windows_sys::Win32::System::Memory::{
        VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE,
    };
    unsafe {
        unmap_shared(ptr, size)?;
    }
    let mapped = unsafe {
        VirtualAlloc(
            ptr as *mut _,
            size,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
        )
    };
    if mapped.is_null() {
        return Err(last_error());
    }
    Ok(())
}

/// Create an unnamed event handle used as a poll stand-in.
pub fn create_poll_handle() -> io::Result<OwnedFd> {
    use windows_sys::Win32::System::Threading::CreateEventW;
    let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if handle.is_null() {
        return Err(last_error());
    }
    Ok(OwnedFd::own(handle as RawFd, false))
}
