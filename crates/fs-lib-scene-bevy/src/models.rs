//! Pattern: Port – where the files of 3D models come from. The engine reads no file and opens no path: the host (or a module
//! behind it) answers by identity with the bytes of one glTF binary (`.glb`), and the engine decodes them from memory.
//!
//! A model file is untrusted input: its size is bounded here by a floor no setting may raise (CLAUDE.md §7a.10). Today the
//! engine decodes it inside the program that holds it (bundled mode, no process of its own); the split mode (own process, own
//! profile) is the target and its security review comes before V1. Which models exist, who may see them and where they are
//! stored is the business of the module behind the port, never of the engine.

use std::sync::Arc;

use bevy::asset::io::memory::Dir;
use bevy::camera::primitives::Aabb;
use bevy::ecs::resource::Resource;
use bevy::prelude::*;
use bevy::shape::Aabb3d;

use crate::parts::{Extent, corners};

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

/// A model that has no room yet: Bevy decodes the file in the background, so the room is known only some pictures later.
#[derive(Component)]
pub(crate) struct Unmeasured;

/// Gives every decoded model the room its meshes take, in the model's own coordinates, so the engine can frame it and a
/// press can hit it. Returns whether any model was measured (the caller then looks at the tree again).
pub(crate) fn measure(world: &mut World) -> bool {
    let mut waiting = world.query_filtered::<Entity, With<Unmeasured>>();
    let models: Vec<Entity> = waiting.iter(world).collect();
    let mut any = false;
    for model in models {
        let Some(own) = world.get::<GlobalTransform>(model).copied() else {
            continue;
        };
        let back = own.affine().inverse();
        let mut low_high: Option<(Vec3, Vec3)> = None;
        let mut open = vec![model];
        while let Some(entity) = open.pop() {
            if let (Some(aabb), Some(at)) = (
                world.get::<Aabb>(entity),
                world.get::<GlobalTransform>(entity),
            ) {
                let room = Aabb3d::new(Vec3::from(aabb.center), Vec3::from(aabb.half_extents));
                for corner in corners(&room, at) {
                    let local = back.transform_point3(corner);
                    let (low, high) = low_high.unwrap_or((local, local));
                    low_high = Some((low.min(local), high.max(local)));
                }
            }
            if let Some(children) = world.get::<Children>(entity) {
                open.extend(children.iter());
            }
        }
        if let Some((low, high)) = low_high {
            let mut entity = world.entity_mut(model);
            entity.insert(Extent(Aabb3d::new(low.midpoint(high), (high - low) / 2.0)));
            entity.remove::<Unmeasured>();
            any = true;
        }
    }
    any
}
