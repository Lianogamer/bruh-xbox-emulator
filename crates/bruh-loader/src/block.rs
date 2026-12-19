use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

use bruh_core::{Error, Result};

/// Read-only Block-Device-Schnittstelle (POC, keine Keys/kein Decrypt).
pub trait BlockDevice: Send + Sync {
    fn block_size(&self) -> u64;
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Liest exakt `buf.len()` Bytes ab `offset`.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()>;

    fn read_block(&self, lba: u64, buf: &mut [u8]) -> Result<()> {
        let bs = self.block_size();
        if bs == 0 {
            return Err(Error::Parse("block_size ist 0"));
        }
        if (buf.len() as u64) != bs {
            return Err(Error::Parse("buffer passt nicht zur block_size"));
        }
        let offset = lba
            .checked_mul(bs)
            .ok_or(Error::OutOfBounds { addr: lba, len: bs })?;
        self.read_at(offset, buf)
    }
}

/// Host-Datei als read-only Block-Device (POC).
#[derive(Debug)]
pub struct HostFileBlockDevice {
    file: Mutex<File>,
    len: u64,
    block_size: u64,
}

impl HostFileBlockDevice {
    pub fn open(path: impl AsRef<Path>, block_size: u64) -> Result<Self> {
        if block_size == 0 {
            return Err(Error::Parse("block_size ist 0"));
        }
        let file = File::open(path.as_ref()).map_err(|_| Error::Io("host block device open"))?;
        let len = file
            .metadata()
            .map_err(|_| Error::Io("host block device metadata"))?
            .len();
        Ok(Self {
            file: Mutex::new(file),
            len,
            block_size,
        })
    }
}

impl BlockDevice for HostFileBlockDevice {
    fn block_size(&self) -> u64 {
        self.block_size
    }

    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or(Error::OutOfBounds {
                addr: offset,
                len: buf.len() as u64,
            })?;
        if end > self.len {
            return Err(Error::OutOfBounds {
                addr: offset,
                len: buf.len() as u64,
            });
        }
        let mut f = self
            .file
            .lock()
            .map_err(|_| Error::Io("host block device lock poisoned"))?;
        f.seek(SeekFrom::Start(offset))
            .map_err(|_| Error::Io("host block device seek"))?;
        f.read_exact(buf)
            .map_err(|_| Error::Io("host block device read"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "bruh_loader_block_{name}_{}.bin",
            std::process::id()
        ));
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(bytes).unwrap();
        p
    }

    #[test]
    fn host_file_block_device_read_at_and_block() {
        let p = temp_file("basic", b"01234567abcdefgh");
        let dev = HostFileBlockDevice::open(&p, 4).unwrap();
        assert_eq!(dev.len(), 16);
        assert_eq!(dev.block_size(), 4);
        let mut b = [0u8; 4];
        dev.read_block(2, &mut b).unwrap();
        assert_eq!(&b, b"abcd");
        let mut c = [0u8; 3];
        dev.read_at(5, &mut c).unwrap();
        assert_eq!(&c, b"567");
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn host_file_block_device_bounds_checks() {
        let p = temp_file("bounds", b"abcd");
        let dev = HostFileBlockDevice::open(&p, 2).unwrap();
        let mut b = [0u8; 4];
        let err = dev.read_at(1, &mut b).unwrap_err();
        assert!(matches!(err, Error::OutOfBounds { .. }));
        let mut c = [0u8; 2];
        let err = dev.read_block(2, &mut c).unwrap_err();
        assert!(matches!(err, Error::OutOfBounds { .. }));
        let err = HostFileBlockDevice::open(&p, 0).unwrap_err();
        assert_eq!(err, Error::Parse("block_size ist 0"));
        let _ = std::fs::remove_file(p);
    }
}
