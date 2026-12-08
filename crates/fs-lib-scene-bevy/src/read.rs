//! Pattern: Value Object – the numbers of a scene field: decimal text separated by spaces.

use bevy::color::Color;
use fs_interfaces::module::{Refusal, Value};
use fs_interfaces::object::Node;
use fs_kernel_scene_stage::refuse;

/// The text of the field `path` of `node`.
pub(crate) fn given<'a>(node: &'a Node, path: &str) -> Option<&'a str> {
    let found = node.values.iter().find(|v: &&Value| v.path == path);
    found.map(|v| v.text.as_str())
}

/// Exactly `N` finite numbers, or `invalid` naming the field and the text.
#[allow(clippy::result_large_err)]
pub(crate) fn numbers<const N: usize>(path: &str, text: &str) -> Result<[f32; N], Refusal> {
    let read: Vec<f32> = text
        .split_whitespace()
        .map(|word| word.parse().ok().filter(|n: &f32| n.is_finite()))
        .collect::<Option<_>>()
        .unwrap_or_default();
    <[f32; N]>::try_from(read).map_err(|_| refuse::invalid(&format!("{path}: '{text}'")))
}

/// A linear RGB color `r g b`.
#[allow(clippy::result_large_err)]
pub(crate) fn color(path: &str, text: &str) -> Result<Color, Refusal> {
    let [r, g, b] = numbers(path, text)?;
    Ok(Color::linear_rgb(r, g, b))
}
