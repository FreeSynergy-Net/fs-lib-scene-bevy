//! Pattern: Strategy (in a Registry) – `scene.light` (`KHR_lights_punctual`): one object per value of `scene.light.type`.
//!
//! Units: the contract gives lux (directional) and candela (point, spot). Bevy takes lux for the first and lumen for the
//! others, so candela is multiplied by 4 pi. An absent intensity is 1, as in glTF; an absent type is `point`.

use std::f32::consts::PI;

use bevy::ecs::world::EntityWorldMut;
use bevy::prelude::*;
use fs_kernel_interfaces::module::Refusal;
use fs_kernel_interfaces::object::{Keyed, Node, Registry};
use fs_kernel_scene_stage::refuse;
use fs_kernel_scene_stage::vocabulary::{field, kind};

use super::{Spawn, child};
use crate::read;

/// Pattern: Strategy (in a Registry) – one type of light.
trait Lamp: Keyed {
    fn put(&self, color: Color, intensity: f32, entity: &mut EntityWorldMut);
}

struct Sun;
struct Bulb;
struct Spot;

impl Keyed for Sun {
    fn key(&self) -> &'static str {
        "directional"
    }
}
impl Lamp for Sun {
    fn put(&self, color: Color, intensity: f32, entity: &mut EntityWorldMut) {
        entity.insert(DirectionalLight {
            color,
            illuminance: intensity,
            ..default()
        });
    }
}

impl Keyed for Bulb {
    fn key(&self) -> &'static str {
        "point"
    }
}
impl Lamp for Bulb {
    fn put(&self, color: Color, intensity: f32, entity: &mut EntityWorldMut) {
        entity.insert(PointLight {
            color,
            intensity: intensity * 4.0 * PI,
            ..default()
        });
    }
}

impl Keyed for Spot {
    fn key(&self) -> &'static str {
        "spot"
    }
}
impl Lamp for Spot {
    fn put(&self, color: Color, intensity: f32, entity: &mut EntityWorldMut) {
        entity.insert(SpotLight {
            color,
            intensity: intensity * 4.0 * PI,
            ..default()
        });
    }
}

/// Pattern: Factory Method – a light of the tree.
pub(super) struct Light {
    lamps: Registry<dyn Lamp>,
}

impl Light {
    pub(super) fn new() -> Self {
        let mut lamps: Registry<dyn Lamp> = Registry::new();
        for one in [
            Box::new(Sun) as Box<dyn Lamp>,
            Box::new(Bulb),
            Box::new(Spot),
        ] {
            lamps.register(one).expect("light types are distinct");
        }
        Self { lamps }
    }
}

impl Keyed for Light {
    fn key(&self) -> &'static str {
        kind::LIGHT
    }
}

impl Spawn for Light {
    fn fields(&self) -> &[&str] {
        &[
            field::LIGHT_TYPE,
            field::LIGHT_INTENSITY,
            field::LIGHT_COLOR,
        ]
    }

    fn spawn(&self, _: &Node, parent: Entity, world: &mut World) -> Result<Entity, Refusal> {
        Ok(child(parent, world))
    }

    fn update(&self, node: &Node, entity: Entity, world: &mut World) -> Result<(), Refusal> {
        let color = match read::given(node, field::LIGHT_COLOR) {
            Some(text) => read::color(field::LIGHT_COLOR, text)?,
            None => Color::WHITE,
        };
        let intensity = match read::given(node, field::LIGHT_INTENSITY) {
            Some(text) => read::amounts::<1>(field::LIGHT_INTENSITY, text)?[0],
            None => 1.0,
        };
        let asked = read::given(node, field::LIGHT_TYPE).unwrap_or("point");
        let lamp = self
            .lamps
            .get(asked)
            .ok_or_else(|| refuse::unsupported(&format!("{}={asked}", field::LIGHT_TYPE)))?;
        let mut light = world.entity_mut(entity);
        light.remove::<(DirectionalLight, PointLight, SpotLight)>();
        lamp.put(color, intensity, &mut light);
        Ok(())
    }
}
