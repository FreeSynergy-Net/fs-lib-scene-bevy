//! Pattern: Table-driven test – what drag and wheel do to an orbiting camera.

use bevy::prelude::*;
use fs_kernel_scene_frame::SceneInput;

use super::{ORBIT, controls};

const EYE: Vec3 = Vec3::new(0.0, 2.0, 6.0);

fn button(down: bool) -> SceneInput {
    SceneInput::PointerButton { button: 0, down }
}

fn pointer(x: f32, y: f32) -> SceneInput {
    SceneInput::PointerMoved { x, y }
}

fn place(control: &str, inputs: &[SceneInput]) -> Option<Vec3> {
    let mut camera = controls()
        .get(control)
        .expect("known")
        .take(EYE, Vec3::ZERO);
    inputs
        .iter()
        .filter_map(|i| camera.read(i))
        .last()
        .map(|t| t.translation)
}

#[test]
fn a_drag_turns_around_the_target_at_the_same_distance() {
    let drag = [pointer(100.0, 100.0), button(true), pointer(200.0, 100.0)];
    let seen = place(ORBIT, &drag).expect("moved");
    assert!(seen.x < -1.0, "{seen}");
    assert!((seen.y - EYE.y).abs() < 1e-4);
    assert!((seen.length() - EYE.length()).abs() < 1e-4);
}

#[test]
fn moving_without_the_button_or_after_leaving_does_nothing() {
    assert_eq!(
        place(ORBIT, &[pointer(0.0, 0.0), pointer(50.0, 50.0)]),
        None
    );
    let left = [
        button(true),
        SceneInput::PointerLeft,
        pointer(0.0, 0.0),
        pointer(50.0, 0.0),
    ];
    assert_eq!(place(ORBIT, &left), None);
}

#[test]
fn the_wheel_zooms_and_none_never_moves() {
    let wheel = [SceneInput::Wheel {
        dx: 0.0,
        dy: -300.0,
    }];
    let near = place(ORBIT, &wheel).expect("moved");
    assert!(near.length() < EYE.length());
    assert_eq!(place("none", &wheel), None);
}
