//! Pattern: Adapter – the shared block as a Linux `memfd`, mapped with `memmap2`.

use std::fs::File;
use std::io;
use std::os::fd::{IntoRawFd, OwnedFd};

use memmap2::MmapMut;
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};

pub(crate) const SUPPORTED: bool = true;

pub(crate) struct Block {
    file: File,
    map: MmapMut,
}

/// A handle on its way to the other side; closed if it is dropped before [`Handle::release`].
pub(crate) struct Handle(OwnedFd);

impl Handle {
    /// Give up ownership: whoever receives the number closes it.
    pub(crate) fn release(self) -> i64 {
        i64::from(self.0.into_raw_fd())
    }
}

impl Block {
    pub(crate) fn new(len: usize) -> io::Result<Self> {
        let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
        let file = File::from(memfd_create("fs-scene-frame", flags)?);
        file.set_len(len as u64)?;
        // Nobody can shrink the file under the mapping of the other side.
        fcntl_add_seals(&file, SealFlags::SHRINK | SealFlags::GROW)?;
        Self::over(file)
    }

    fn over(file: File) -> io::Result<Self> {
        // SAFETY: the size is sealed, so the mapping stays backed; the contract lets only one side touch a buffer at a time.
        let map = unsafe { MmapMut::map_mut(&file)? };
        Ok(Self { file, map })
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) -> bool {
        let fits = bytes.len() == self.map.len();
        if fits {
            self.map.copy_from_slice(bytes);
        }
        fits
    }

    pub(crate) fn share(&self) -> io::Result<Handle> {
        Ok(Handle(self.file.try_clone()?.into()))
    }

    /// Test only (the importing half lives in the host adapter): take over a handle from a ticket and map it.
    #[cfg(test)]
    pub(crate) fn adopt(handle: i64, _len: usize) -> io::Result<Self> {
        use std::os::fd::FromRawFd;
        let fd = i32::try_from(handle).map_err(io::Error::other)?;
        // SAFETY: the ticket moved ownership of this descriptor to the caller, once.
        Self::over(File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.map.to_vec()
    }
}
