//! Pattern: Remote Proxy – the host end: starts the engine process and speaks the wire to it.

mod answers;
mod client;
mod import;
mod pictures;
mod remote;
mod seal;
mod set;
mod staging;
mod start;

pub use client::Patience;
pub use remote::Remote;
pub use seal::Seal;
