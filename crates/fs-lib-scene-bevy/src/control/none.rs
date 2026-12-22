//! Pattern: Null Object – `none`: only the module places the camera.

use bevy::prelude::*;
use fs_kernel_interfaces::object::Keyed;
use fs_kernel_scene_frame::SceneInput;

use super::{Control, Moves};

/// Pattern: Null Object – a camera no input moves.
pub(super) struct Fixed;

impl Keyed for Fixed {
    fn key(&self) -> &'static str {
        "none"
    }
}

impl Control for Fixed {
    fn take(&self, _: Vec3, _: Vec3) -> Box<dyn Moves> {
        Box::new(Fixed)
    }
}

impl Moves for Fixed {
    fn read(&mut self, _: &SceneInput) -> Option<Transform> {
        None
    }
}
