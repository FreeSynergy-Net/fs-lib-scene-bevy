//! Pattern: Composite – `scene.group`: only holds (and places) its children.

use bevy::prelude::*;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Keyed, Node};
use fs_kernel_scene_stage::vocabulary::kind;

use super::{Spawn, child};

/// Pattern: Composite – a node with nothing of its own.
pub(super) struct Group;

impl Keyed for Group {
    fn key(&self) -> &'static str {
        kind::GROUP
    }
}

impl Spawn for Group {
    fn fields(&self) -> &[&str] {
        &[]
    }

    fn spawn(&self, _: &Node, parent: Entity, world: &mut World) -> Result<Entity, Refusal> {
        Ok(child(parent, world))
    }

    fn update(&self, _: &Node, _: Entity, _: &mut World) -> Result<(), Refusal> {
        Ok(())
    }
}
