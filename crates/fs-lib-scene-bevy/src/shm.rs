//! Pattern: Adapter – one shared-memory block, one implementation per operating system, chosen at compile time.
//!
//! Every `Block` has: `new(len)`, `write(bytes) -> bool` (false: wrong length), `share()` (a second handle to hand over).

#[cfg(any(target_os = "linux", target_os = "android"))]
mod memfd;
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) use memfd::{Block, SUPPORTED};

#[cfg(windows)]
mod file_mapping;
#[cfg(windows)]
pub(crate) use file_mapping::{Block, SUPPORTED};

#[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
mod absent;
#[cfg(not(any(target_os = "linux", target_os = "android", windows)))]
pub(crate) use absent::{Block, SUPPORTED};
