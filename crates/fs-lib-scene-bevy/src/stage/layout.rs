//! Pattern: Strategy – where markers without a place stand: a grid in tree order, `ceil(sqrt(n))` columns, 1.5 m apart,
//! centred on the parent, rows along +Z. Presentation only, never reported back.

use bevy::prelude::*;

use crate::parts::{Gridded, Placed};

const APART: f32 = 1.5;

/// Lay out the children of `parent` that wait for a place.
#[allow(clippy::cast_precision_loss)] // a handful of columns and rows
pub(super) fn grid(parent: Entity, world: &mut World) {
    let Some(children) = world.get::<Children>(parent) else {
        return;
    };
    let waiting: Vec<Entity> = children
        .iter()
        .filter(|e| world.get::<Gridded>(*e).is_some() && world.get::<Placed>(*e).is_none())
        .collect();
    let columns = (1..=waiting.len())
        .find(|c| c * c >= waiting.len())
        .unwrap_or(1);
    let rows = waiting.len().div_ceil(columns);
    let centred = |at: usize, of: usize| (at as f32 - (of as f32 - 1.0) / 2.0) * APART;
    for (n, entity) in waiting.into_iter().enumerate() {
        let at = Vec3::new(
            centred(n % columns, columns),
            0.0,
            centred(n / columns, rows),
        );
        world
            .entity_mut(entity)
            .insert(Transform::from_translation(at));
    }
}
