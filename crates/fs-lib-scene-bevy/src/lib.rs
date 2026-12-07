//! Pattern: Bridge – the engine side: the host that owns the window is separated from the engine that draws 3D, and only finished pictures and raw input cross the border.
//!
//! This is the only FreeSynergy crate that names Bevy. It holds no rules, no storage, no GUI and no window.
//!
//! [`BevyEngine`] is the engine side of the contract `scene-frame` (`FrameSource`). It draws with Bevy, without a window, on a
//! thread of its own, and hands each picture over by the transport `cpu-shared` (see [`CPU_SHARED`]).
//!
//! Not here yet: the scene itself (contract `scene-stage`: until then the engine draws an empty scene seen by its default camera),
//! raw input (the `input` of a tick is ignored), transports that share GPU memory.

mod core;
mod engine;
mod export;
mod furnish;
mod headless;
mod ledger;
mod mailbox;
mod shm;

#[cfg(test)]
mod mailbox_tests;
#[cfg(test)]
mod picture_tests;

pub use engine::BevyEngine;
pub use export::cpu_shared::{CPU_SHARED, FIELD_SIZE, FIELD_STRIDE};
