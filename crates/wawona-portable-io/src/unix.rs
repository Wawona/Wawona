pub use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
pub use std::os::unix::net::{UnixListener, UnixStream};

pub fn socket_pair() -> std::io::Result<(UnixStream, UnixStream)> {
    UnixStream::pair()
}

/// Read a Wayland selection transfer. Unix pipes reach EOF when the writer closes.
pub fn read_transfer(fd: OwnedFd, max_bytes: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut file = std::fs::File::from(fd);
    let mut buf = Vec::new();
    file.by_ref()
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut buf)?;
    if buf.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "selection transfer exceeds the size limit",
        ));
    }
    Ok(buf)
}

pub fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    rustix_pipe()
}

fn rustix_pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let (read, write) = std::io::pipe()?;
    Ok((
        unsafe { OwnedFd::from_raw_fd(read.into_raw_fd()) },
        unsafe { OwnedFd::from_raw_fd(write.into_raw_fd()) },
    ))
}

/// Close a raw descriptor that is no longer owned by an `OwnedFd`.
///
/// # Safety
/// `raw` must be an open descriptor owned by the caller.
pub unsafe fn close_raw_fd(raw: RawFd) {
    unsafe {
        drop(OwnedFd::from_raw_fd(raw));
    }
}

pub unsafe fn map_shared(fd: BorrowedFd<'_>, size: usize, offset: u64) -> std::io::Result<*mut u8> {
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd.as_raw_fd(),
            offset as libc::off_t,
        )
    };
    if ptr == libc::MAP_FAILED {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(ptr as *mut u8)
    }
}

pub unsafe fn unmap_shared(ptr: *mut u8, size: usize) -> std::io::Result<()> {
    let rc = unsafe { libc::munmap(ptr as *mut libc::c_void, size) };
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}
