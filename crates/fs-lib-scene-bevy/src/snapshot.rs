//! Pattern: Memento – what the picture drawn last shows: where its labels belong and what a press on it hits. The person
//! presses on what they see, so later changes of the stage do not move it.
//!
//! A label belongs 0.15 m above the room the node (with its children) takes. `in_sight` is always `true` in this version.
//! A press hits the nearest body by its bounding box; cameras, lights and groups have no body of their own.

use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::shape::{Aabb3d, RayCast3d};
use fs_kernel_interfaces::module::Value;
use fs_kernel_scene_frame::SceneInput;
use fs_kernel_scene_stage::vocabulary::{field, signal};
use fs_kernel_scene_stage::{Anchor, Signal};

use crate::parts::{Extent, Labelled, ObjectId, ObjectKind, corners};

const ABOVE: f32 = 0.15;

struct Body {
    node: String,
    of: String,
    to_world: Affine3A,
    room: Aabb3d,
}

#[derive(Default)]
pub(crate) struct Snapshot {
    eye: Option<(Camera, GlobalTransform)>,
    bodies: Vec<Body>,
    pub(crate) anchors: Vec<Anchor>,
}

impl Snapshot {
    /// Read the world as it was just drawn.
    pub(crate) fn take(world: &mut World) -> Self {
        let mut cameras = world.query::<(&Camera, &GlobalTransform)>();
        let eye = cameras
            .iter(world)
            .find(|(camera, _)| camera.is_active)
            .map(|(camera, place)| (camera.clone(), *place));
        let mut solid =
            world.query::<(&ObjectId, Option<&ObjectKind>, &Extent, &GlobalTransform)>();
        let bodies = solid
            .iter(world)
            .map(|(id, of, extent, place)| Body {
                node: id.0.clone(),
                of: of.map(|of| of.0.clone()).unwrap_or_default(),
                to_world: place.affine(),
                room: extent.0,
            })
            .collect();
        let mut named =
            world.query_filtered::<(Entity, &ObjectId, &GlobalTransform), With<Labelled>>();
        let named: Vec<(Entity, String, GlobalTransform)> = named
            .iter(world)
            .map(|(e, id, place)| (e, id.0.clone(), *place))
            .collect();
        let anchors = match &eye {
            Some(eye) => named
                .into_iter()
                .filter_map(|(e, node, place)| anchor(eye, node, above(e, &place, world)))
                .collect(),
            None => Vec::new(),
        };
        Self {
            eye,
            bodies,
            anchors,
        }
    }

    /// The signal of a press at `at` (pixels of the picture), if it meets a body.
    fn pick(&self, at: Vec2) -> Option<Signal> {
        let (camera, place) = self.eye.as_ref()?;
        let ray = camera.viewport_to_world(place, at).ok()?;
        let hit = self.bodies.iter().filter_map(|body| {
            // The ray goes into the body's own coordinates, where its box is straight.
            let back = body.to_world.inverse();
            let from = back.transform_point3(ray.origin);
            let along = Dir3::new(back.transform_vector3(*ray.direction)).ok()?;
            let cast = RayCast3d::from_ray(Ray3d::new(from, along), f32::MAX);
            let far = cast.aabb_intersection_at(&body.room)?;
            let point = body.to_world.transform_point3(from + *along * far);
            Some((ray.origin.distance(point), point, body))
        });
        let (_, point, body) = hit.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let point = format!("{} {} {}", point.x, point.y, point.z);
        Some(Signal {
            key: signal::PICKED.into(),
            node: body.node.clone(),
            of: body.of.clone(),
            other: String::new(),
            values: vec![Value::new(field::POINT, &point)],
        })
    }
}

/// The point above the node where its label belongs.
fn above(entity: Entity, place: &GlobalTransform, world: &World) -> Vec3 {
    let mut room: Option<(Vec3, Vec3)> = None;
    let mut open = vec![entity];
    while let Some(entity) = open.pop() {
        if let (Some(extent), Some(here)) = (
            world.get::<Extent>(entity),
            world.get::<GlobalTransform>(entity),
        ) {
            for corner in corners(&extent.0, here) {
                let (low, high) = room.unwrap_or((corner, corner));
                room = Some((low.min(corner), high.max(corner)));
            }
        }
        if let Some(children) = world.get::<Children>(entity) {
            open.extend(children.iter());
        }
    }
    let top = room.map_or(place.translation(), |(low, high)| {
        let middle = low.midpoint(high);
        Vec3::new(middle.x, high.y, middle.z)
    });
    top + Vec3::Y * ABOVE
}

/// `None` for a point outside the picture.
fn anchor((camera, place): &(Camera, GlobalTransform), node: String, at: Vec3) -> Option<Anchor> {
    let seen = camera.world_to_viewport(place, at).ok()?;
    let size = camera.logical_viewport_size()?;
    let inside = seen.cmpge(Vec2::ZERO).all() && seen.cmple(size).all();
    inside.then(|| Anchor {
        node,
        x: seen.x,
        y: seen.y,
        distance: place.translation().distance(at),
        in_sight: true,
    })
}

/// Where the pointer is, kept between ticks.
#[derive(Default)]
pub(crate) struct Pointer(Option<Vec2>);

impl Pointer {
    /// Every press of the main button in `input` that meets a body of the picture.
    pub(crate) fn picks(&mut self, input: &[SceneInput], seen: &Snapshot) -> Vec<Signal> {
        let mut picked = Vec::new();
        for one in input {
            // The contract's raw input is a small closed set, read here in one place.
            match *one {
                SceneInput::PointerMoved { x, y } => self.0 = Some(Vec2::new(x, y)),
                SceneInput::PointerLeft => self.0 = None,
                SceneInput::PointerButton {
                    button: 0,
                    down: true,
                } => picked.extend(self.0.and_then(|at| seen.pick(at))),
                _ => {}
            }
        }
        picked
    }
}
