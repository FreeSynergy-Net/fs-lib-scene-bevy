//! Pattern: Null Object – systems without an implementation yet: `cpu-shared` is not offered there.

use std::io;

pub(crate) const SUPPORTED: bool = false;

pub(crate) struct Block;

pub(crate) struct Handle;

impl Handle {
    pub(crate) fn release(self) -> i64 {
        -1
    }
}

fn unsupported() -> io::Error {
    io::Error::from(io::ErrorKind::Unsupported)
}

impl Block {
    pub(crate) fn new(_: usize) -> io::Result<Self> {
        Err(unsupported())
    }

    pub(crate) fn write(&mut self, _: &[u8]) -> bool {
        false
    }

    pub(crate) fn share(&self) -> io::Result<Handle> {
        Err(unsupported())
    }

    #[cfg(test)]
    pub(crate) fn adopt(_: i64, _: usize) -> io::Result<Self> {
        Err(unsupported())
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> Vec<u8> {
        Vec::new()
    }
}
