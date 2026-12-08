//! Pattern: Mediator – after the tree changed: which camera looks, and what is behind and around everything.
//!
//! Without a camera in the tree the engine's own camera looks at the room the scene takes (until the person moves it). With
//! cameras in the tree the first one in tree order draws. Ambient light is given in lux; Bevy takes cd/m^2, so it is divided
//! by pi (a uniform surrounding). Absent: 1000 lux.

use std::f32::consts::PI;

use bevy::light::GlobalAmbientLight;
use bevy::prelude::*;

use crate::control::{self, Controlled};
use crate::parts::{Ambient, Backdrop, DefaultCamera, Extent, corners};

const SURROUND_LUX: f32 = 1000.0;
/// Metres kept free around the room for labels.
const LABEL_ROOM: f32 = 0.3;

/// Apply what the shown tree (root `top`) says; returns the color behind everything, if it names one.
pub(crate) fn look(top: Option<Entity>, world: &mut World) -> Option<Color> {
    let backdrop = top.and_then(|t| world.get::<Backdrop>(t)).map(|b| b.0);
    let lux = top
        .and_then(|t| world.get::<Ambient>(t))
        .map_or(SURROUND_LUX, |a| a.0);
    world.insert_resource(GlobalAmbientLight {
        brightness: lux / PI,
        ..default()
    });

    let mut cameras = Vec::new();
    let mut room: Option<(Vec3, Vec3)> = None;
    let mut open: Vec<(Entity, GlobalTransform)> = top
        .into_iter()
        .map(|t| (t, GlobalTransform::IDENTITY))
        .collect();
    while let Some((entity, parent)) = open.pop() {
        // Computed here: the engine has not run since the change.
        let place = world.get::<Transform>(entity).copied().unwrap_or_default();
        let here = parent.mul_transform(place);
        if world.get::<Camera>(entity).is_some() {
            cameras.push(entity);
        }
        if let Some(extent) = world.get::<Extent>(entity) {
            for corner in corners(&extent.0, &here) {
                let (low, high) = room.unwrap_or((corner, corner));
                room = Some((low.min(corner), high.max(corner)));
            }
        }
        if let Some(children) = world.get::<Children>(entity) {
            // Reversed, so they come off the stack in tree order.
            open.extend(children.iter().rev().map(|c| (c, here)));
        }
    }
    for (n, camera) in cameras.iter().enumerate() {
        if let Some(mut camera) = world.get_mut::<Camera>(*camera) {
            camera.is_active = n == 0;
        }
    }
    default_camera(cameras.is_empty(), room, world);
    backdrop
}

fn default_camera(needed: bool, room: Option<(Vec3, Vec3)>, world: &mut World) {
    let mut own = world.query::<(Entity, &DefaultCamera)>();
    let Some((entity, touched)) = own.iter(world).next().map(|(e, d)| (e, d.touched)) else {
        return;
    };
    if let Some(mut camera) = world.get_mut::<Camera>(entity) {
        camera.is_active = needed;
    }
    let Some((low, high)) = room.filter(|_| needed && !touched) else {
        return;
    };
    let middle = low.midpoint(high);
    // Far enough that the sphere around the room, and a label above it, fits into the vertical angle of view.
    let radius = ((high - low).length() / 2.0 + LABEL_ROOM).max(1.0);
    let away = radius / (PerspectiveProjection::default().fov / 2.0).sin();
    let eye = middle + Vec3::new(0.0, 0.7, 1.0).normalize() * away;
    let mut camera = world.entity_mut(entity);
    camera.insert(Transform::from_translation(eye).looking_at(middle, Vec3::Y));
    if let Some(orbit) = control::controls().get(control::ORBIT) {
        camera.insert(Controlled(orbit.take(eye, middle)));
    }
}
