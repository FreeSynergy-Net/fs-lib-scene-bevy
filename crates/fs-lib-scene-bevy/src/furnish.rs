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

/// Pattern: Strategy – the world gets the port of model files.
pub(crate) struct Given(
    pub(crate) std::sync::Arc<dyn crate::Models>,
    pub(crate) crate::ModelLimits,
);

impl Furnish for Given {
    fn furnish(&self, world: &mut World) {
        world.insert_resource(crate::models::ModelSource(self.0.clone()));
        world.insert_resource(crate::models::Limits(self.1.clone().tightened()));
        world.add_observer(crate::models::release);
    }
}
