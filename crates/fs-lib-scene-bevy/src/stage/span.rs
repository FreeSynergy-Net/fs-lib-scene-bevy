//! Pattern: Value Object – how much a node and all above it shrink and grow what hangs there, as bounds.
//!
//! Scales multiply down the tree. Past these limits the engine can no longer make a direction of a place, and a light there
//! would stop it; so the whole chain is measured before anything is made.

use bevy::prelude::*;

const SMALLEST: f32 = 1e-6;
const LARGEST: f32 = 1e6;

#[derive(Clone, Copy)]
pub(super) struct Span {
    low: f32,
    high: f32,
}

impl Span {
    /// Nothing above.
    pub(super) const ONE: Self = Self {
        low: 1.0,
        high: 1.0,
    };

    /// With a node of this scale below.
    pub(super) fn then(self, scale: Vec3) -> Self {
        Self {
            low: self.low * scale.abs().min_element(),
            high: self.high * scale.abs().max_element(),
        }
    }

    pub(super) fn is_drawable(self) -> bool {
        self.low >= SMALLEST && self.high <= LARGEST
    }

    /// What a shown node and everything above it make of their children.
    pub(super) fn of(entity: Entity, world: &World) -> Self {
        let mut span = Self::ONE;
        let mut at = Some(entity);
        while let Some(entity) = at {
            if let Some(place) = world.get::<Transform>(entity) {
                span = span.then(place.scale);
            }
            at = world.get::<ChildOf>(entity).map(ChildOf::parent);
        }
        span
    }
}
