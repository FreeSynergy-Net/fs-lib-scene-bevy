//! Pattern: Strategy – `scene.place`: translation, rotation (quaternion) and scale relative to the parent.

use bevy::prelude::*;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Keyed;
use fs_kernel_scene_stage::refuse;
use fs_kernel_scene_stage::vocabulary::field;

use super::Field;
use crate::parts::Placed;
use crate::read;

/// The smallest scale of an axis, either way.
const FLAT: f32 = 1e-4;

/// Pattern: Strategy – where a node is.
pub(super) struct Place;

impl Keyed for Place {
    fn key(&self) -> &'static str {
        field::PLACE
    }
}

impl Field for Place {
    fn apply(&self, value: &str, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let n: [f32; 10] = read::numbers(field::PLACE, value)?;
        let turn = Quat::from_xyzw(n[3], n[4], n[5], n[6]);
        // Huge parts overflow the length; the engine cannot make a direction of such a rotation.
        let length = turn.length_squared();
        if !length.is_finite() || length < 1e-6 {
            let why = format!("{}: no rotation in '{value}'", field::PLACE);
            return Err(refuse::invalid(&why));
        }
        let scale = Vec3::new(n[7], n[8], n[9]);
        // A flat node has no directions: a light on it would stop the engine. Negative (mirrored) is fine.
        if scale.abs().min_element() < FLAT {
            let why = format!("{}: no size in '{value}'", field::PLACE);
            return Err(refuse::invalid(&why));
        }
        let place = Transform {
            translation: Vec3::new(n[0], n[1], n[2]),
            rotation: turn.normalize(),
            scale,
        };
        world.entity_mut(entity).insert((place, Placed));
        Ok(())
    }

    fn clear(&self, entity: Entity, world: &mut World) {
        let mut node = world.entity_mut(entity);
        node.insert(Transform::default());
        node.remove::<Placed>();
    }
}
