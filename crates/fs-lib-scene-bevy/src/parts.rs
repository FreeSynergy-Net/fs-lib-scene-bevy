//! Pattern: Value Object – the facts the stage writes on an entity; plain data, read by the walker and by the picture's snapshot.

use bevy::prelude::*;
use bevy::shape::Aabb3d;

/// The identity of the object a node stands for. A node without identity has none.
#[derive(Component)]
pub(crate) struct ObjectId(pub(crate) String);

/// The kind of that object (`scene.of`), what a signal names.
#[derive(Component)]
pub(crate) struct ObjectKind(pub(crate) String);

/// The kind of the scene node (`scene.marker` ...).
#[derive(Component)]
pub(crate) struct SceneKind(pub(crate) String);

/// The node has a label; the host holds the words and draws them.
#[derive(Component)]
pub(crate) struct Labelled;

/// The room the node's own body takes, in the node's coordinates. Only such a node can be picked.
#[derive(Component, Clone, Copy)]
pub(crate) struct Extent(pub(crate) Aabb3d);

/// Laid out on the grid as long as the node has no place.
#[derive(Component)]
pub(crate) struct Gridded;

/// The module gave a place.
#[derive(Component)]
pub(crate) struct Placed;

/// The color behind everything, if this node is the root.
#[derive(Component)]
pub(crate) struct Backdrop(pub(crate) Color);

/// The light from everywhere in lux, if this node is the root.
#[derive(Component)]
pub(crate) struct Ambient(pub(crate) f32);

/// The engine's own camera; `touched` once the person moved it.
#[derive(Component, Default)]
pub(crate) struct DefaultCamera {
    pub(crate) touched: bool,
}

/// The eight corners of `room`, moved by `by`.
pub(crate) fn corners(room: &Aabb3d, by: &GlobalTransform) -> [Vec3; 8] {
    let (low, high) = (Vec3::from(room.min), Vec3::from(room.max));
    std::array::from_fn(|n| {
        let pick = |bit: usize, a: f32, b: f32| if n & bit == 0 { a } else { b };
        by.transform_point(Vec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        ))
    })
}
