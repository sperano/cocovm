use glam::Vec4;
use serde_json::{Value, json};

use super::super::clip::{Interpolation, Property};
use super::super::gltf_decode::{LoadError, decode};
use super::super::test_glb::Bin;

/// A GLB of two nodes and one animation `name` whose channels are
/// `channels` over `samplers`, both built on `bin`.
fn animated(bin: Bin, name: &str, samplers: Value, channels: Value) -> Vec<u8> {
    bin.finish(json!({
        "asset": { "version": "2.0" },
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "root", "children": [1] }, { "name": "part" }],
        "animations": [{ "name": name, "samplers": samplers, "channels": channels }],
    }))
}

/// A sampler over `input` and `output` with `interpolation`.
fn sampler(input: usize, output: usize, interpolation: &str) -> Value {
    json!({ "input": input, "output": output, "interpolation": interpolation })
}

fn channel(sampler: usize, node: usize, path: &str) -> Value {
    json!({ "sampler": sampler, "target": { "node": node, "path": path } })
}

#[test]
fn translation_rotation_and_scale_channels_decode() {
    let mut bin = Bin::default();
    let times = bin.floats("SCALAR", &[[0.0], [0.5]]);
    let moves = bin.floats("VEC3", &[[0.0, 0.0, 0.0], [1.0, 2.0, 3.0]]);
    let turns = bin.floats("VEC4", &[[0.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 0.0]]);
    let scales = bin.floats("VEC3", &[[1.0, 1.0, 1.0], [2.0, 2.0, 2.0]]);
    let samplers = json!([
        sampler(times, moves, "LINEAR"),
        sampler(times, turns, "STEP"),
        sampler(times, scales, "LINEAR"),
    ]);
    let channels = json!([
        channel(0, 1, "translation"),
        channel(1, 1, "rotation"),
        channel(2, 0, "scale"),
    ]);
    let model = decode(&animated(bin, "Key PLAY press", samplers, channels)).unwrap();
    let clip = model.clip("Key PLAY press").expect("the clip by name");
    assert_eq!(clip.duration(), 0.5);
    let moved = clip.channel(1, Property::Translation).unwrap();
    assert_eq!(moved.interpolation, Interpolation::Linear);
    assert_eq!(moved.times, [0.0, 0.5]);
    assert_eq!(moved.values[1], Vec4::new(1.0, 2.0, 3.0, 0.0));
    let turned = clip.channel(1, Property::Rotation).unwrap();
    assert_eq!(turned.interpolation, Interpolation::Step);
    assert_eq!(turned.values[1], Vec4::new(0.0, 1.0, 0.0, 0.0));
    let scaled = clip.channel(0, Property::Scale).unwrap();
    assert_eq!(scaled.values[1], Vec4::new(2.0, 2.0, 2.0, 0.0));
}

#[test]
fn a_cubic_spline_keeps_its_key_values_between_the_tangents() {
    let mut bin = Bin::default();
    let times = bin.floats("SCALAR", &[[0.0], [1.0]]);
    let tangent = [9.0, 9.0, 9.0];
    let values = bin.floats(
        "VEC3",
        &[
            tangent,
            [1.0, 0.0, 0.0],
            tangent,
            tangent,
            [3.0, 0.0, 0.0],
            tangent,
        ],
    );
    let samplers = json!([sampler(times, values, "CUBICSPLINE")]);
    let channels = json!([channel(0, 1, "translation")]);
    let model = decode(&animated(bin, "slide", samplers, channels)).unwrap();
    let slide = model.clips[0].channel(1, Property::Translation).unwrap();
    assert_eq!(slide.interpolation, Interpolation::Linear);
    assert_eq!(
        slide.values,
        [Vec4::new(1.0, 0.0, 0.0, 0.0), Vec4::new(3.0, 0.0, 0.0, 0.0)]
    );
}

#[test]
fn morph_target_weights_are_skipped() {
    let mut bin = Bin::default();
    let times = bin.floats("SCALAR", &[[0.0], [1.0]]);
    let weights = bin.floats("SCALAR", &[[0.0], [1.0]]);
    let samplers = json!([sampler(times, weights, "LINEAR")]);
    let channels = json!([channel(0, 1, "weights")]);
    let model = decode(&animated(bin, "morph", samplers, channels)).unwrap();
    assert_eq!(model.clips[0].name, "morph");
    assert!(model.clips[0].channels.is_empty());
}

#[test]
fn keyframe_times_and_values_that_do_not_pair_up_are_refused() {
    let mut bin = Bin::default();
    let times = bin.floats("SCALAR", &[[0.0], [1.0], [2.0]]);
    let moves = bin.floats("VEC3", &[[0.0; 3], [1.0; 3]]);
    let samplers = json!([sampler(times, moves, "LINEAR")]);
    let channels = json!([channel(0, 1, "translation")]);
    let error = decode(&animated(bin, "short", samplers, channels)).unwrap_err();
    assert_eq!(error, LoadError::Animation(0));
    assert_eq!(
        error.to_string(),
        "animation channel 0 has keyframes that do not pair up or go backward"
    );
}

#[test]
fn keyframe_times_that_go_backward_are_refused() {
    let mut bin = Bin::default();
    let times = bin.floats("SCALAR", &[[1.0], [0.0]]);
    let moves = bin.floats("VEC3", &[[0.0; 3], [1.0; 3]]);
    let samplers = json!([sampler(times, moves, "LINEAR")]);
    let channels = json!([channel(0, 1, "translation")]);
    let error = decode(&animated(bin, "backward", samplers, channels)).unwrap_err();
    assert_eq!(error, LoadError::Animation(0));
}

#[test]
fn a_model_without_animations_has_no_clips() {
    let glb = Bin::default().finish(json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "name": "still" }],
    }));
    let model = decode(&glb).unwrap();
    assert!(model.clips.is_empty());
    assert!(model.clip("Reels play").is_none());
}
