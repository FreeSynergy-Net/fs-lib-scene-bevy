//! Pattern: Strategy – what is in the world before the first picture; the engine itself brings no scene content.

use bevy::ecs::world::World;

/// Pattern: Strategy – put things into a new world. Bevy types stay inside this crate.
pub(crate) trait Furnish: Send {
    fn furnish(&self, world: &mut World);
}

/// Pattern: Null Object – nothing: only the engine's default camera.
pub(crate) struct Bare;

impl Furnish for Bare {
    fn furnish(&self, _: &mut World) {}
}
