//! Pattern: Value Object – how the engine sees: the photographic exposure of every camera it makes.
//!
//! Light is given in physical units (lux, see `sight`); Bevy's own default exposure is a sunny day outdoors, under which a room
//! lit with 1000 lux looks nearly black. The scene is meant for rooms and objects, so the engine's cameras are exposed for
//! indoors. A scene that wants another exposure names a camera of its own with its settings (later).

use bevy::camera::Exposure;

/// The exposure of every camera of the engine.
pub(crate) const EXPOSURE: Exposure = Exposure::INDOOR;
