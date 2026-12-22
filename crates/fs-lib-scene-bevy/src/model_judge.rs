//! Pattern: Guard (part of `model_check`) – what the JSON part of a model asks the decoder to do, counted BEFORE the decoder starts.
//!
//! The decoder copies an accessor again for every reference to it (primitive attributes, indices, morph targets, skins, animation
//! samplers), and a sparse accessor without a buffer view becomes `count x element size` of zeros: so what is bounded is what is
//! READ, every reference counted, not what the file holds. Pictures are PNG or JPEG only and their size is read from the header.

use serde_json::Value;

use crate::model_check::{Fault, ModelLimits};
use crate::model_image;

/// Extensions that unpack pictures with no bound (KTX2 with zstd and the like): refused even when only "used".
const NEVER: [&str; 3] = ["KHR_texture_basisu", "EXT_texture_webp", "EXT_texture_avif"];

fn list<'a>(json: &'a Value, key: &str) -> &'a [Value] {
    json.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn number(json: &Value, key: &str) -> Option<u64> {
    json.get(key).and_then(Value::as_u64)
}

pub(crate) fn judge(json: &Value, bin: &[u8], limits: &ModelLimits) -> Result<(), Fault> {
    outside(json)?;
    extensions(json, limits)?;
    if list(json, "nodes").len() > limits.nodes
        || list(json, "images").len() > limits.images
        || list(json, "meshes").len() > limits.meshes
        || list(json, "materials").len() > limits.materials
        || list(json, "textures").len() > limits.textures
        || primitives(json).count() > limits.primitives
    {
        return Err(Fault::TooMany);
    }
    ranges(json, bin)?;
    reads(json, limits)?;
    pictures(json, bin, limits)
}

/// Buffers and images live inside the file: a `uri` (a path, `../`, `file:`, `data:`, an address, another source) is no way in.
fn outside(json: &Value) -> Result<(), Fault> {
    let named = list(json, "buffers")
        .iter()
        .chain(list(json, "images"))
        .any(|part| part.get("uri").is_some());
    if named || list(json, "buffers").len() > 1 {
        return Err(Fault::External);
    }
    Ok(())
}

fn extensions(json: &Value, limits: &ModelLimits) -> Result<(), Fault> {
    for used in list(json, "extensionsUsed")
        .iter()
        .chain(list(json, "extensionsRequired"))
    {
        if NEVER.contains(&used.as_str().ok_or(Fault::Extension)?) {
            return Err(Fault::Extension);
        }
    }
    for needed in list(json, "extensionsRequired") {
        let name = needed.as_str().ok_or(Fault::Extension)?;
        if !limits.extensions.iter().any(|ok| ok == name) {
            return Err(Fault::Extension);
        }
    }
    Ok(())
}

fn primitives(json: &Value) -> impl Iterator<Item = &Value> {
    list(json, "meshes")
        .iter()
        .flat_map(|mesh| list(mesh, "primitives"))
}

/// Every buffer and buffer view lies inside the binary part (the decoder slices it and would panic on a range outside).
fn ranges(json: &Value, bin: &[u8]) -> Result<(), Fault> {
    let inside = |offset: u64, length: u64| {
        offset
            .checked_add(length)
            .is_some_and(|end| end <= bin.len() as u64)
    };
    for buffer in list(json, "buffers") {
        if !inside(0, number(buffer, "byteLength").ok_or(Fault::Range)?) {
            return Err(Fault::Range);
        }
    }
    for view in list(json, "bufferViews") {
        let (offset, length) = (
            number(view, "byteOffset").unwrap_or(0),
            number(view, "byteLength").ok_or(Fault::Range)?,
        );
        if number(view, "buffer") != Some(0) || !inside(offset, length) {
            return Err(Fault::Range);
        }
    }
    accessors_in_views(json)
}

/// An accessor with a buffer view reads `byteOffset + (count - 1) x stride + element` bytes of it: no more than the view holds.
fn accessors_in_views(json: &Value) -> Result<(), Fault> {
    let views = list(json, "bufferViews");
    for accessor in list(json, "accessors") {
        let Some(view) = number(accessor, "bufferView") else {
            continue;
        };
        let view = usize::try_from(view)
            .ok()
            .and_then(|at| views.get(at))
            .ok_or(Fault::Range)?;
        let element = stored(accessor)
            .zip(parts(accessor))
            .and_then(|(part, parts)| part.checked_mul(parts))
            .ok_or(Fault::Range)?;
        let count = number(accessor, "count").ok_or(Fault::Range)?;
        let stride = number(view, "byteStride").unwrap_or(element).max(element);
        let end = count
            .checked_sub(1)
            .map_or(Some(0), |last| {
                last.checked_mul(stride)?.checked_add(element)
            })
            .and_then(|read| read.checked_add(number(accessor, "byteOffset").unwrap_or(0)))
            .ok_or(Fault::Range)?;
        if end > number(view, "byteLength").ok_or(Fault::Range)? {
            return Err(Fault::Range);
        }
    }
    Ok(())
}

/// How many numbers one element of this accessor type holds.
fn parts(accessor: &Value) -> Option<u64> {
    Some(match accessor.get("type")?.as_str()? {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        _ => return None,
    })
}

/// The bytes a value of this component type takes when STORED.
fn stored(accessor: &Value) -> Option<u64> {
    Some(match number(accessor, "componentType")? {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return None,
    })
}

/// The bytes one accessor is asked to produce AS THE DECODER KEEPS THEM: every number becomes a 32-bit float (a normalised byte
/// is four times as large after the read), also for a sparse accessor with no buffer view.
fn weight(accessor: &Value) -> Option<u64> {
    stored(accessor)?;
    number(accessor, "count")?.checked_mul(parts(accessor)?.checked_mul(4)?)
}

/// A triangle list without normals is rebuilt by the decoder: every vertex of every triangle is copied (`indices` or, with none,
/// the positions) with all attributes plus a flat normal. What that takes is counted once per such primitive.
fn expansion(json: &Value, primitive: &Value) -> Option<u64> {
    let mode = number(primitive, "mode").unwrap_or(4);
    let attributes = primitive.get("attributes").and_then(Value::as_object)?;
    if mode != 4 || attributes.contains_key("NORMAL") {
        return Some(0);
    }
    let accessors = list(json, "accessors");
    let at = |n: u64| accessors.get(usize::try_from(n).ok()?);
    let vertices = number(
        at(number(primitive, "indices").or_else(|| number_of(attributes, "POSITION"))?)?,
        "count",
    )?;
    let mut width = 12u64;
    for index in attributes.values().filter_map(Value::as_u64) {
        width = width.checked_add(parts(at(index)?)?.checked_mul(4)?)?;
    }
    vertices.checked_mul(width)
}

fn number_of(map: &serde_json::Map<String, Value>, key: &str) -> Option<u64> {
    map.get(key).and_then(Value::as_u64)
}

/// The accessor numbers a mesh, a skin or an animation points at, one entry per reference.
fn references(json: &Value) -> Vec<u64> {
    let mut found = Vec::new();
    for primitive in primitives(json) {
        if let Some(attributes) = primitive.get("attributes").and_then(Value::as_object) {
            found.extend(attributes.values().filter_map(Value::as_u64));
        }
        found.extend(number(primitive, "indices"));
        for target in list(primitive, "targets") {
            if let Some(map) = target.as_object() {
                found.extend(map.values().filter_map(Value::as_u64));
            }
        }
    }
    for skin in list(json, "skins") {
        found.extend(number(skin, "inverseBindMatrices"));
    }
    for animation in list(json, "animations") {
        // Bevy reads the input and output of the sampler once per CHANNEL that names it.
        for channel in list(animation, "channels") {
            let sampler = number(channel, "sampler")
                .and_then(|at| usize::try_from(at).ok())
                .and_then(|at| list(animation, "samplers").get(at));
            match sampler {
                Some(sampler) => {
                    found.extend(number(sampler, "input"));
                    found.extend(number(sampler, "output"));
                }
                // A channel without its sampler cannot be played: counted as unreadable.
                None => found.push(u64::MAX),
            }
        }
    }
    found
}

fn reads(json: &Value, limits: &ModelLimits) -> Result<(), Fault> {
    let accessors = list(json, "accessors");
    let elements = accessors
        .iter()
        .try_fold(0u64, |sum, one| sum.checked_add(number(one, "count")?))
        .ok_or(Fault::TooMany)?;
    if elements > limits.vertices {
        return Err(Fault::TooMany);
    }
    let mut total = 0u64;
    for number in references(json) {
        let one = usize::try_from(number)
            .ok()
            .and_then(|at| accessors.get(at))
            .and_then(weight)
            .ok_or(Fault::TooMany)?;
        total = total.checked_add(one).ok_or(Fault::TooMany)?;
        if total > limits.read {
            return Err(Fault::TooMany);
        }
    }
    for primitive in primitives(json) {
        total = total
            .checked_add(expansion(json, primitive).ok_or(Fault::TooMany)?)
            .ok_or(Fault::TooMany)?;
        if total > limits.read {
            return Err(Fault::TooMany);
        }
    }
    Ok(())
}

/// Only PNG and JPEG, kept inside the file; the pixels are counted per TEXTURE, because the decoder unpacks the picture again for
/// every texture that names it.
fn pictures(json: &Value, bin: &[u8], limits: &ModelLimits) -> Result<(), Fault> {
    let views = list(json, "bufferViews");
    let mut sizes = Vec::new();
    for image in list(json, "images") {
        let mime = image
            .get("mimeType")
            .and_then(Value::as_str)
            .ok_or(Fault::Image)?;
        let view = number(image, "bufferView")
            .and_then(|at| usize::try_from(at).ok())
            .and_then(|at| views.get(at))
            .ok_or(Fault::Image)?;
        let from =
            usize::try_from(number(view, "byteOffset").unwrap_or(0)).map_err(|_| Fault::Range)?;
        let length = usize::try_from(number(view, "byteLength").ok_or(Fault::Range)?)
            .map_err(|_| Fault::Range)?;
        let bytes = bin
            .get(from..from.saturating_add(length))
            .ok_or(Fault::Range)?;
        let (width, height) = model_image::size(mime, bytes).ok_or(Fault::Image)?;
        sizes.push(width.checked_mul(height).ok_or(Fault::TooMany)?);
    }
    let mut pixels = 0u64;
    for texture in list(json, "textures") {
        let Some(source) = number(texture, "source") else {
            continue;
        };
        let one = usize::try_from(source)
            .ok()
            .and_then(|at| sizes.get(at))
            .ok_or(Fault::Image)?;
        pixels = pixels.checked_add(*one).ok_or(Fault::TooMany)?;
        if pixels > limits.pixels {
            return Err(Fault::TooMany);
        }
    }
    Ok(())
}
