//! Pattern: Remote Proxy – the host end: starts the engine process and speaks the wire to it.

mod client;
mod import;
mod pictures;
mod remote;
mod set;
mod staging;
mod start;

pub(crate) use client::PROTOCOL;
pub use client::Patience;
pub use remote::Remote;
