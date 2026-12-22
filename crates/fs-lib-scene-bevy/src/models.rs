//! Pattern: Port – where the files of 3D models come from. The engine reads no file and opens no path: the host (or a module
//! behind it) answers by identity with the bytes of one glTF binary (`.glb`), and the engine decodes them from memory.
//!
//! A model file is untrusted input: its size is bounded here by a floor no setting may raise (CLAUDE.md §7a.10), and the
//! viewer runs in split mode (own process). Which models exist, who may see them and where they are stored is the business of
//! the module behind the port, never of the engine.

use std::sync::Arc;

use bevy::asset::io::memory::Dir;
use bevy::ecs::resource::Resource;

/// Name of the in-memory asset source of the models (`fs-model://<name>.glb`).
pub(crate) const SOURCE: &str = "fs-model";

/// Floor: the largest model file, in bytes, the engine decodes.
pub(crate) const LARGEST: usize = 64 * 1024 * 1024;

/// Pattern: Port – the bytes of the model with this identity.
pub trait Models: Send + Sync {
    /// The `.glb` bytes of the model, or `None` when it does not exist (or may not be shown to the asker).
    fn glb(&self, identity: &str) -> Option<Vec<u8>>;
}

/// The port the engine was given.
#[derive(Resource, Clone)]
pub(crate) struct ModelSource(pub(crate) Arc<dyn Models>);

/// The memory the decoder reads from.
#[derive(Resource, Clone)]
pub(crate) struct ModelDir(pub(crate) Dir);
