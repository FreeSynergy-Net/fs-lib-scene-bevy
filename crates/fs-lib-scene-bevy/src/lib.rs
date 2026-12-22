//! Pattern: Bridge – the engine side: the host that owns the window is separated from the engine that draws 3D, and only finished pictures and raw input cross the border.
//!
//! This is the only FreeSynergy crate that names Bevy. It holds no rules, no storage, no GUI and no window.
//!
//! [`BevyEngine`] is the engine side of the contract `scene-frame` (`FrameSource`). It draws with Bevy, without a window, on a
//! thread of its own, and hands each picture over by the transport `cpu-shared` (see [`CPU_SHARED`]).
//!
//! The same object is the `Stage` of the contract `scene-stage`: it takes a scene tree and changes to it, reports where the
//! labelled nodes sit on the picture (it draws no text) and which object a press hit. Node kinds (`scene.group`,
//! `scene.marker`, `scene.camera`, `scene.light`) and fields are objects in registries. A tree that uses anything else
//! (generated things, shapes, physics, clips) is refused as `unsupported` and nothing changes.
//!
//! The raw input of a tick moves the cameras that are controlled by it (`scene.camera.control`; the engine's default camera,
//! used while the tree has none, orbits what it looks at).
//!
//! Models (`scene.model`) arrive through the port [`Models`]. Not here yet: shapes, generated things, physics, the ray test behind `Anchor::in_sight`, transports that share GPU
//! memory.

mod control;
mod core;
mod decoder_confined;
mod engine;
mod export;
mod field;
mod furnish;
mod headless;
mod kind;
mod ledger;
mod look;
mod mailbox;
mod model_check;
mod model_image;
mod model_judge;
mod models;
mod parts;
mod read;
mod sight;
mod snapshot;
mod stage;

#[cfg(test)]
mod mailbox_tests;
#[cfg(test)]
mod model_check_tests;
#[cfg(test)]
mod model_gate_tests;
#[cfg(test)]
mod model_range_tests;
// Linux only: where there is no confinement for the decoder a model is refused (decoder_confined.rs), so no model arrives.
#[cfg(all(test, target_os = "linux"))]
mod model_tests;
#[cfg(test)]
mod picture_tests;

pub use engine::{BevyEngine, Waiting};
pub use fs_scene_transport_shm::{CPU_SHARED, FIELD_SIZE, FIELD_STRIDE};
pub use model_check::ModelLimits;
pub use models::Models;
