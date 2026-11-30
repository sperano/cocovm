//! The one conversion from the assets' Blender sources to the glTF frame the
//! 3D view works in.
//!
//! Blender models are Z-up in millimeters; glTF is Y-up in meters. The
//! assets' glTF export (+Y Up, meter scene scale) already converts the
//! geometry and every node transform, so the GLB's vertices and transforms
//! are used as they are. What it leaves in Blender terms is the extras the
//! modelers wrote by hand: lengths in millimeters (`insert_depth_mm`,
//! `pressed_travel_mm`, `slot_offsets_mm`, …), and motion axes named in the
//! Blender object's local frame (`"translate local -Z"`). [`convert_extras`]
//! rewrites the lengths to meters at load; [`local_axis`] maps an axis.

use glam::Vec3;
use serde_json::{Map, Number, Value};

/// Suffix of an extra holding millimeters.
const MM_SUFFIX: &str = "_mm";
/// Suffix of the same extra in meters, as [`convert_extras`] stores it.
pub const M_SUFFIX: &str = "_m";
const MM_PER_M: f64 = 1000.0;

/// Replaces every `<name>_mm` extra holding a number, or an array of
/// numbers, by `<name>_m` in meters. Other extras stay as they are; an
/// `_mm` extra holding anything else is kept unconverted, since no length
/// can be read from it.
pub fn convert_extras(extras: &mut Map<String, Value>) {
    let lengths: Vec<String> = extras
        .iter()
        .filter(|(key, value)| key.ends_with(MM_SUFFIX) && to_meters(value).is_some())
        .map(|(key, _)| key.clone())
        .collect();
    for key in lengths {
        let Some(value) = extras.remove(&key).as_ref().and_then(to_meters) else {
            continue;
        };
        let stem = &key[..key.len() - MM_SUFFIX.len()];
        extras.insert(format!("{stem}{M_SUFFIX}"), value);
    }
}

fn to_meters(value: &Value) -> Option<Value> {
    match value {
        Value::Number(mm) => mm_to_m(mm),
        Value::Array(items) => items
            .iter()
            .map(|item| item.as_number().and_then(mm_to_m))
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        _ => None,
    }
}

fn mm_to_m(mm: &Number) -> Option<Value> {
    let meters = mm.as_f64()? / MM_PER_M;
    Number::from_f64(meters).map(Value::Number)
}

/// The glTF local axis of a node for `axis` in its Blender object's local
/// frame. The export maps Blender (x, y, z) to glTF (x, z, −y) on both
/// sides of every transform, so a port's Blender +Z (out along the cable)
/// is its glTF +Y.
pub fn local_axis(axis: Vec3) -> Vec3 {
    Vec3::new(axis.x, axis.z, -axis.y)
}

#[cfg(test)]
#[path = "blender_test.rs"]
mod tests;
