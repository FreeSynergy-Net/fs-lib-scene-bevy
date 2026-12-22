//! Pattern: Strategy – the two fields of the root node, `scene.background` and `scene.ambient`. They are noted on the node;
//! the stage reads them from the root only.

use bevy::prelude::*;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::Keyed;
use fs_kernel_scene_stage::vocabulary::field;

use super::Field;
use crate::parts::{Ambient, Backdrop};
use crate::read;

/// Pattern: Strategy – the color behind everything.
pub(super) struct Background;

impl Keyed for Background {
    fn key(&self) -> &'static str {
        field::BACKGROUND
    }
}

impl Field for Background {
    fn apply(&self, value: &str, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let color = read::color(field::BACKGROUND, value)?;
        world.entity_mut(entity).insert(Backdrop(color));
        Ok(())
    }

    fn clear(&self, entity: Entity, world: &mut World) {
        world.entity_mut(entity).remove::<Backdrop>();
    }
}

/// Pattern: Strategy – the light from everywhere.
pub(super) struct Surround;

impl Keyed for Surround {
    fn key(&self) -> &'static str {
        field::AMBIENT
    }
}

impl Field for Surround {
    fn apply(&self, value: &str, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let [lux] = read::amounts(field::AMBIENT, value)?;
        world.entity_mut(entity).insert(Ambient(lux));
        Ok(())
    }

    fn clear(&self, entity: Entity, world: &mut World) {
        world.entity_mut(entity).remove::<Ambient>();
    }
}
