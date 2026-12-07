//! Pattern: Bridge – the engine side: the host that owns the window is separated from the engine that draws 3D, and only finished pictures and raw input cross the border.
//!
//! This is the only FreeSynergy crate that names Bevy. It holds no rules, no storage, no GUI and no window.
//!
//! [`BevyEngine`] is the engine side of the contract `scene-frame` (`FrameSource`). It draws with Bevy, without a window, on a
//! thread of its own, and hands each picture over by the transport `cpu-shared` (see [`CPU_SHARED`]).
//!
//! The raw input of a tick moves the cameras that are controlled by it (`scene.camera.control`; the engine's default camera
//! orbits the origin).
//!
//! Not here yet: the scene itself (contract `scene-stage`: until then the engine draws an empty scene seen by its default camera),
//! picking, transports that share GPU memory.

mod control;
mod core;
mod engine;
mod export;
mod furnish;
mod headless;
mod ledger;
mod mailbox;

#[cfg(test)]
mod mailbox_tests;
#[cfg(test)]
mod picture_tests;

pub use engine::{BevyEngine, Waiting};
pub use fs_scene_transport_shm::{CPU_SHARED, FIELD_SIZE, FIELD_STRIDE};
