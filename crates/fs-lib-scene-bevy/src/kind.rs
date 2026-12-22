//! Pattern: Abstract Factory (in a Registry) – one object per scene node kind builds and refreshes its entity; the walker
//! calls the registry and knows no kind. A new kind is a new object and one line here.

mod camera;
mod group;
mod light;
mod marker;
mod model;

use bevy::prelude::*;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Keyed, Node, Registry};

/// Pattern: Abstract Factory (in a Registry) – one node kind, keyed by its name.
#[allow(clippy::result_large_err)]
pub(crate) trait Spawn: Keyed {
    /// The scene fields this kind reads itself.
    fn fields(&self) -> &[&str];

    /// Make the entity under `parent`, without reading fields: `update` follows.
    fn spawn(&self, node: &Node, parent: Entity, world: &mut World) -> Result<Entity, Refusal>;

    /// Read the kind's own fields; an absent one is back at its default. The place is already applied.
    fn update(&self, node: &Node, entity: Entity, world: &mut World) -> Result<(), Refusal>;
}

/// An entity of the stage under `parent`, at the parent's place.
fn child(parent: Entity, world: &mut World) -> Entity {
    let bundle = (Transform::default(), Visibility::default(), ChildOf(parent));
    world.spawn(bundle).id()
}

pub(crate) fn kinds() -> Registry<dyn Spawn> {
    let mut all: Registry<dyn Spawn> = Registry::new();
    for one in [
        Box::new(group::Group) as Box<dyn Spawn>,
        Box::new(marker::Marker),
        Box::new(camera::Eye),
        Box::new(light::Light::new()),
        Box::new(model::Model),
    ] {
        all.register(one).expect("kind keys are distinct");
    }
    all
}
