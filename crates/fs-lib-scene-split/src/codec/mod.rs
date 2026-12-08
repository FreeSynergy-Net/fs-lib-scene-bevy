//! Pattern: Data Mapper – the values of the two contracts to and from `scene.capnp`; both ends read everything as foreign data.

mod frame;
mod read;
mod stage;

pub(crate) use frame::*;
pub(crate) use read::*;
pub(crate) use stage::*;
