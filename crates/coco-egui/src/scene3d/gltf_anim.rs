//! Decodes a GLB's animations into [`Clip`]s: their translation,
//! rotation and scale channels. Morph target weights are skipped: the
//! renderer draws no morph targets.

use glam::Vec4;
use gltf::animation::util::ReadOutputs;
use gltf::animation::{Interpolation as GltfInterpolation, Property as GltfProperty};
use gltf::buffer::Source as BufferSource;

use super::clip::{Channel, Clip, Interpolation, Property};
use super::gltf_decode::LoadError;

/// The values a cubic spline keyframe holds: in-tangent, value,
/// out-tangent.
const CUBIC_VALUES_PER_KEY: usize = 3;
/// Where the value sits among a cubic spline keyframe's values.
const CUBIC_VALUE: usize = 1;

/// Every animation of `document` as a clip, in the GLB's order.
pub fn decode_clips(
    document: &gltf::Document,
    blob: Option<&[u8]>,
) -> Result<Vec<Clip>, LoadError> {
    document
        .animations()
        .map(|animation| decode_clip(&animation, blob))
        .collect()
}

fn decode_clip(animation: &gltf::Animation, blob: Option<&[u8]>) -> Result<Clip, LoadError> {
    let mut channels = Vec::new();
    for channel in animation.channels() {
        if let Some(channel) = decode_channel(&channel, blob)? {
            channels.push(channel);
        }
    }
    Ok(Clip {
        name: animation.name().unwrap_or_default().to_string(),
        channels,
    })
}

/// `channel`, or `None` for a morph target weights channel.
fn decode_channel(
    channel: &gltf::animation::Channel,
    blob: Option<&[u8]>,
) -> Result<Option<Channel>, LoadError> {
    let property = match channel.target().property() {
        GltfProperty::Translation => Property::Translation,
        GltfProperty::Rotation => Property::Rotation,
        GltfProperty::Scale => Property::Scale,
        GltfProperty::MorphTargetWeights => return Ok(None),
    };
    let reader = channel.reader(|buffer| match buffer.source() {
        BufferSource::Bin => blob,
        BufferSource::Uri(_) => None,
    });
    let times: Vec<f32> = reader.read_inputs().ok_or(LoadError::Truncated)?.collect();
    let values: Vec<Vec4> = match reader.read_outputs().ok_or(LoadError::Truncated)? {
        ReadOutputs::Translations(items) => items.map(vector).collect(),
        ReadOutputs::Scales(items) => items.map(vector).collect(),
        ReadOutputs::Rotations(items) => items.into_f32().map(Vec4::from_array).collect(),
        ReadOutputs::MorphTargetWeights(_) => return Ok(None),
    };
    let (interpolation, values) = match channel.sampler().interpolation() {
        GltfInterpolation::Step => (Interpolation::Step, values),
        GltfInterpolation::Linear => (Interpolation::Linear, values),
        GltfInterpolation::CubicSpline => (Interpolation::Linear, cubic_values(&values)),
    };
    if values.len() != times.len() || !times.is_sorted() {
        return Err(LoadError::Animation(channel.index()));
    }
    Ok(Some(Channel {
        node: channel.target().node().index(),
        property,
        interpolation,
        times,
        values,
    }))
}

/// A translation or scale keyframe as a channel value.
fn vector([x, y, z]: [f32; 3]) -> Vec4 {
    Vec4::new(x, y, z, 0.0)
}

/// The keyframe values of a cubic spline's `values`, without the
/// tangents; a trailing partial keyframe is dropped.
fn cubic_values(values: &[Vec4]) -> Vec<Vec4> {
    let (keys, _) = values.as_chunks::<CUBIC_VALUES_PER_KEY>();
    keys.iter().map(|key| key[CUBIC_VALUE]).collect()
}

#[cfg(test)]
#[path = "gltf_anim_test.rs"]
mod tests;
