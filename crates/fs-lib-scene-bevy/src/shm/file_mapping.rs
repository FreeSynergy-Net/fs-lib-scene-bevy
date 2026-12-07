//! Pattern: Adapter – the shared block as a Windows file mapping backed by the page file.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    PAGE_READWRITE, UnmapViewOfFile,
};

pub(crate) const SUPPORTED: bool = true;

pub(crate) struct Block {
    mapping: OwnedHandle,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
}

/// A handle on its way to the other side; closed if it is dropped before [`Handle::release`].
pub(crate) struct Handle(OwnedHandle);

impl Handle {
    /// Give up ownership: whoever receives the number closes it.
    pub(crate) fn release(self) -> i64 {
        self.0.into_raw_handle() as i64
    }
}

impl Block {
    pub(crate) fn new(len: usize) -> io::Result<Self> {
        let size = len as u64;
        let (high, low) = ((size >> 32) as u32, (size & u64::from(u32::MAX)) as u32);
        // SAFETY: an unnamed mapping of the page file; no pointer argument is read (both are null).
        let raw = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                high,
                low,
                std::ptr::null(),
            )
        };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a new handle that nobody else owns.
        Self::over(unsafe { OwnedHandle::from_raw_handle(raw) }, len)
    }

    fn over(mapping: OwnedHandle, len: usize) -> io::Result<Self> {
        // SAFETY: `mapping` is a live file mapping; the view is checked for null and unmapped once, in `drop`.
        let view =
            unsafe { MapViewOfFile(mapping.as_raw_handle(), FILE_MAP_ALL_ACCESS, 0, 0, len) };
        if view.Value.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { mapping, view, len })
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) -> bool {
        let fits = bytes.len() == self.len;
        if fits {
            // SAFETY: the view is `len` bytes long and cannot overlap a Rust slice; one side touches a buffer at a time.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.view.Value.cast(), self.len);
            }
        }
        fits
    }

    pub(crate) fn share(&self) -> io::Result<Handle> {
        Ok(Handle(self.mapping.try_clone()?))
    }

    /// Test only (the importing half lives in the host adapter): take over a handle from a ticket and map it.
    #[cfg(test)]
    pub(crate) fn adopt(handle: i64, len: usize) -> io::Result<Self> {
        let raw = handle as usize as *mut std::ffi::c_void;
        // SAFETY: the ticket moved ownership of this handle to the caller, once.
        Self::over(unsafe { OwnedHandle::from_raw_handle(raw) }, len)
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> Vec<u8> {
        // SAFETY: the view is `len` readable bytes while `self` lives.
        unsafe { std::slice::from_raw_parts(self.view.Value.cast::<u8>(), self.len) }.to_vec()
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: the view came from `MapViewOfFile` and is unmapped only here.
        unsafe { UnmapViewOfFile(self.view) };
    }
}
