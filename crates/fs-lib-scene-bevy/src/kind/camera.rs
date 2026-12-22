//! Pattern: Factory Method – `scene.camera` (glTF camera). Who moves it is an object per value of `scene.camera.control`.

use bevy::prelude::*;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Keyed, Node};
use fs_kernel_scene_stage::refuse;
use fs_kernel_scene_stage::vocabulary::{field, kind};

use super::{Spawn, child};
use crate::control::{self, Controlled};
use crate::read;

/// Pattern: Factory Method – a camera of the tree.
pub(super) struct Eye;

impl Keyed for Eye {
    fn key(&self) -> &'static str {
        kind::CAMERA
    }
}

impl Spawn for Eye {
    fn fields(&self) -> &[&str] {
        &[field::CAMERA_YFOV, field::CAMERA_CONTROL]
    }

    fn spawn(&self, _: &Node, parent: Entity, world: &mut World) -> Result<Entity, Refusal> {
        let entity = child(parent, world);
        world
            .entity_mut(entity)
            .insert((Camera3d::default(), crate::look::EXPOSURE));
        Ok(entity)
    }

    fn update(&self, node: &Node, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let mut lens = PerspectiveProjection::default();
        if let Some(text) = read::given(node, field::CAMERA_YFOV) {
            let [yfov] = read::numbers(field::CAMERA_YFOV, text)?;
            if yfov <= 0.0 || yfov >= std::f32::consts::PI {
                let why = format!("{}: '{text}'", field::CAMERA_YFOV);
                return Err(refuse::invalid(&why));
            }
            lens.fov = yfov;
        }
        let asked = read::given(node, field::CAMERA_CONTROL);
        let controls = control::controls();
        let way = controls.get(asked.unwrap_or("none")).ok_or_else(|| {
            let why = format!("{}={}", field::CAMERA_CONTROL, asked.unwrap_or_default());
            refuse::unsupported(&why)
        })?;
        let mut camera = world.entity_mut(entity);
        let eye = camera
            .get::<Transform>()
            .map_or(Vec3::ZERO, |t| t.translation);
        // The orbit turns around the parent: the origin of the camera's own coordinates.
        camera.insert((
            Projection::Perspective(lens),
            Controlled(way.take(eye, Vec3::ZERO)),
        ));
        Ok(())
    }
}
