//! Host-backed shared buffer pool (virland nvdimm idea without kernel module).

use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Default pool size: 256 MiB (same class as virland).
pub const DEFAULT_POOL_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum SharedPoolError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("existing pool size {actual} differs from requested size {expected}")]
    SizeMismatch { actual: u64, expected: u64 },
    #[error("pool must be a private regular file")]
    UnsafePool,
    #[error("offset {offset} + {len} exceeds pool size {size}")]
    OutOfRange { offset: u64, len: u64, size: u64 },
}

#[derive(Debug)]
pub struct SharedPool {
    path: PathBuf,
    size: u64,
    file: std::fs::File,
}

impl SharedPool {
    pub fn create_or_open(path: impl AsRef<Path>, size: u64) -> Result<Self, SharedPoolError> {
        let path = path.as_ref().to_path_buf();
        let mut create = OpenOptions::new();
        create.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            create.mode(0o600);
        }
        let file = match create.open(&path) {
            Ok(file) => {
                file.set_len(size)?;
                file
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Never truncate a live pool. Each endpoint must agree on its
                // size; stale/mismatched files need explicit operator cleanup.
                let metadata = std::fs::symlink_metadata(&path)?;
                if !metadata.file_type().is_file() {
                    return Err(SharedPoolError::UnsafePool);
                }
                let file = OpenOptions::new().read(true).write(true).open(&path)?;
                let metadata = file.metadata()?;
                if !metadata.is_file() {
                    return Err(SharedPoolError::UnsafePool);
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if metadata.permissions().mode() & 0o077 != 0 {
                        return Err(SharedPoolError::UnsafePool);
                    }
                }
                if metadata.len() != size {
                    return Err(SharedPoolError::SizeMismatch {
                        actual: metadata.len(),
                        expected: size,
                    });
                }
                file
            }
            Err(e) => return Err(e.into()),
        };
        Ok(Self { path, size, file })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn write_at(&mut self, offset: u64, bytes: &[u8]) -> Result<(), SharedPoolError> {
        let end = offset
            .checked_add(bytes.len() as u64)
            .ok_or(SharedPoolError::OutOfRange {
                offset,
                len: bytes.len() as u64,
                size: self.size,
            })?;
        if end > self.size {
            return Err(SharedPoolError::OutOfRange {
                offset,
                len: bytes.len() as u64,
                size: self.size,
            });
        }
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.write_all(bytes)?;
        Ok(())
    }

    pub fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<(), SharedPoolError> {
        let end = offset
            .checked_add(out.len() as u64)
            .ok_or(SharedPoolError::OutOfRange {
                offset,
                len: out.len() as u64,
                size: self.size,
            })?;
        if end > self.size {
            return Err(SharedPoolError::OutOfRange {
                offset,
                len: out.len() as u64,
                size: self.size,
            });
        }
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(out)?;
        Ok(())
    }

    /// Read the top-left ARGB8888 pixel for freshness probes.
    pub fn read_argb_pixel(
        &mut self,
        offset: u64,
        stride: u32,
    ) -> Result<[u8; 4], SharedPoolError> {
        let _ = stride;
        let mut px = [0u8; 4];
        self.read_at(offset, &mut px)?;
        Ok(px)
    }

    /// Read a contiguous SHM region (virland pool → host present).
    pub fn read_shm_region(
        &mut self,
        offset: u64,
        byte_len: u64,
    ) -> Result<Vec<u8>, SharedPoolError> {
        if offset
            .checked_add(byte_len)
            .is_none_or(|end| end > self.size)
        {
            return Err(SharedPoolError::OutOfRange {
                offset,
                len: byte_len,
                size: self.size,
            });
        }
        let len = usize::try_from(byte_len).map_err(|_| SharedPoolError::OutOfRange {
            offset,
            len: byte_len,
            size: self.size,
        })?;
        let mut out = vec![0u8; len];
        self.read_at(offset, &mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn write_read_pixel() {
        let dir = tempdir().unwrap();
        let mut pool = SharedPool::create_or_open(dir.path().join("p"), 4096).unwrap();
        pool.write_at(0, &[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        assert_eq!(pool.read_argb_pixel(0, 8).unwrap(), [1, 2, 3, 4]);
    }
}
