//! Pattern: State – `orbit`: dragging with the main button turns the camera around its target, the wheel zooms.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use fs_kernel_interfaces::object::Keyed;
use fs_kernel_scene_frame::SceneInput;

use super::{Control, Moves, ORBIT};

/// Turn per pixel of drag, in radians.
const TURN: f32 = 0.006;
/// Part of the distance per pixel of wheel (as an exponent, so in and out undo each other).
const ZOOM: f32 = 0.002;
/// The camera stops short of straight above and below.
const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.05;
const NEAREST: f32 = 0.5;
const FARTHEST: f32 = 1000.0;

/// Pattern: Factory Method – makes the orbit state of one camera.
pub(super) struct Orbit;

impl Keyed for Orbit {
    fn key(&self) -> &'static str {
        ORBIT
    }
}

impl Control for Orbit {
    fn take(&self, eye: Vec3, target: Vec3) -> Box<dyn Moves> {
        let arm = eye - target;
        let distance = arm.length().max(NEAREST);
        Box::new(Around {
            target,
            yaw: arm.x.atan2(arm.z),
            pitch: (arm.y / distance).clamp(-1.0, 1.0).asin(),
            distance,
            held: false,
            at: None,
        })
    }
}

/// Where one orbiting camera is.
struct Around {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    held: bool,
    at: Option<(f32, f32)>,
}

impl Around {
    fn place(&self) -> Transform {
        let flat = self.pitch.cos() * self.distance;
        let arm = Vec3::new(
            flat * self.yaw.sin(),
            self.pitch.sin() * self.distance,
            flat * self.yaw.cos(),
        );
        Transform::from_translation(self.target + arm).looking_at(self.target, Vec3::Y)
    }

    fn moved_to(&mut self, x: f32, y: f32) -> Option<Transform> {
        let from = self.at.replace((x, y));
        let (from_x, from_y) = from.filter(|_| self.held)?;
        // The scene follows the hand: drag right, the camera goes left; drag down, it goes up.
        self.yaw -= (x - from_x) * TURN;
        self.pitch = (self.pitch + (y - from_y) * TURN).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        Some(self.place())
    }
}

impl Moves for Around {
    // The contract's raw input is a small closed set, read here in one place.
    fn read(&mut self, input: &SceneInput) -> Option<Transform> {
        match *input {
            SceneInput::PointerMoved { x, y } => self.moved_to(x, y),
            SceneInput::PointerButton { button: 0, down } => {
                self.held = down;
                None
            }
            SceneInput::PointerLeft | SceneInput::Focus(false) => {
                self.held = false;
                self.at = None;
                None
            }
            SceneInput::Wheel { dy, .. } => {
                self.distance = (self.distance * (dy * ZOOM).exp()).clamp(NEAREST, FARTHEST);
                Some(self.place())
            }
            _ => None,
        }
    }
}
