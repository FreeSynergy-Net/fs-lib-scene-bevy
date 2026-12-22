//! Pattern: Strategy (in a Registry) – who moves a camera from raw input: one object per value of `scene.camera.control`; a
//! new way is a new object and one line here.

mod none;
mod orbit;

use bevy::prelude::*;
use fs_kernel_interfaces::object::{Keyed, Registry};
use fs_kernel_scene_frame::SceneInput;

use crate::parts::DefaultCamera;

/// The value of the engine's own default camera.
pub(crate) const ORBIT: &str = "orbit";

/// Pattern: Strategy (in a Registry) – one way to control a camera.
pub(crate) trait Control: Keyed {
    /// Take over a camera that stands at `eye` and belongs to the thing at `target`.
    fn take(&self, eye: Vec3, target: Vec3) -> Box<dyn Moves>;
}

/// Pattern: State – the control of one camera, with what it remembers between inputs.
pub(crate) trait Moves: Send + Sync {
    /// Read one input; the camera's new place, if it moved.
    fn read(&mut self, input: &SceneInput) -> Option<Transform>;
}

/// The control of one camera entity.
#[derive(Component)]
pub(crate) struct Controlled(pub(crate) Box<dyn Moves>);

pub(crate) fn controls() -> Registry<dyn Control> {
    let mut all: Registry<dyn Control> = Registry::new();
    for one in [
        Box::new(none::Fixed) as Box<dyn Control>,
        Box::new(orbit::Orbit),
    ] {
        all.register(one).expect("control keys are distinct");
    }
    all
}

/// Give every controlled camera that draws this input, in order.
pub(crate) fn drive(world: &mut World, input: &[SceneInput]) {
    let mut cameras = world.query::<(
        &mut Transform,
        &mut Controlled,
        Option<&Camera>,
        Option<&mut DefaultCamera>,
    )>();
    for (mut place, mut control, camera, mut own) in cameras.iter_mut(world) {
        if camera.is_some_and(|c| !c.is_active) {
            continue;
        }
        for one in input {
            if let Some(moved) = control.0.read(one) {
                *place = moved;
                // From now on a changed scene leaves the camera where the person put it.
                if let Some(own) = own.as_mut() {
                    own.touched = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
