//! Pattern: Null Object – `scene.marker`: the stand-in for an object that gives no model, a neutral capsule standing on its
//! feet (1.7 m tall, 0.25 m radius).

use bevy::prelude::*;
use bevy::shape::Aabb3d;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Keyed, Node};
use fs_kernel_scene_stage::vocabulary::{field, kind};

use super::{Spawn, child};
use crate::parts::{Extent, Gridded};
use crate::read;

const TALL: f32 = 1.7;
const RADIUS: f32 = 0.25;

/// Pattern: Null Object – what every object looks like until it says otherwise.
pub(super) struct Marker;

impl Keyed for Marker {
    fn key(&self) -> &'static str {
        kind::MARKER
    }
}

impl Spawn for Marker {
    fn fields(&self) -> &[&str] {
        &[field::COLOR]
    }

    fn spawn(&self, _: &Node, parent: Entity, world: &mut World) -> Result<Entity, Refusal> {
        let capsule = Mesh::from(Capsule3d::new(RADIUS, TALL - 2.0 * RADIUS));
        let up = Vec3::Y * (TALL / 2.0);
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(capsule.translated_by(up));
        let entity = child(parent, world);
        let room = Aabb3d::new(up, Vec3::new(RADIUS, TALL / 2.0, RADIUS));
        let parts = (Mesh3d(mesh), Extent(room), Gridded);
        world.entity_mut(entity).insert(parts);
        Ok(entity)
    }

    fn update(&self, node: &Node, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let color = match read::given(node, field::COLOR) {
            Some(text) => read::color(field::COLOR, text)?,
            None => Color::srgb(0.62, 0.68, 0.76),
        };
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(color);
        world.entity_mut(entity).insert(MeshMaterial3d(material));
        Ok(())
    }
}
