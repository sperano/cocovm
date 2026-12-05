//! The CCR-81's transport in the node buffer.

use glam::Mat4;

use super::*;
use crate::scene3d::Asset;
use crate::scene3d::lighting::TRANSFORM_BYTES;
use crate::scene3d::test_recorder::{
    HUB_SLOT, KEY_PRESS_SECONDS, PLAY_SLOT, SLOTS, recorder, recorder_spec,
};
use crate::scene3d::test_scene::{computer, device, pipelines, read_buffer, spec};
use crate::scene3d::transport::PLAY;

fn upload(spec: &SceneSpec, model: Model, asset: Asset) -> (GpuScene, wgpu::Device, wgpu::Queue) {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let loaded = [LoadedModel { asset, model }];
    let scene = GpuScene::upload(&device, &queue, &pipelines, spec, &loaded).unwrap();
    (scene, device, queue)
}

/// Each slot's normal matrix bytes, after its model matrix.
fn normals(scene: &GpuScene, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<Vec<u8>> {
    let bytes = read_buffer(device, queue, &scene.nodes);
    (0..scene.slots as u64)
        .map(|slot| {
            let start = (slot * scene.stride + MODEL_OFFSET) as usize;
            bytes[start + super::super::lighting::MODEL_BYTES..start + TRANSFORM_BYTES].to_vec()
        })
        .collect()
}

#[test]
fn a_scene_with_a_recorder_publishes_its_clip_timings() {
    let (scene, _, _) = upload(&recorder_spec(), recorder(), Asset::CCR81);
    let timings = scene.geometry().transport.expect("the recorder's timings");
    assert_eq!(timings.key_press[PLAY], KEY_PRESS_SECONDS);
    let (scene, _, _) = upload(&spec_without_recorder(), computer(), Asset::CoCo3);
    assert_eq!(scene.geometry().transport, None);
}

/// [`spec`]'s computer alone.
fn spec_without_recorder() -> SceneSpec {
    let mut spec = spec();
    spec.devices.truncate(1);
    spec.mounts.clear();
    spec
}

#[test]
fn a_pressed_key_rewrites_its_transforms_and_normals_only() {
    let (scene, device, queue) = upload(&recorder_spec(), recorder(), Asset::CCR81);
    let rest = scene.transforms(&device, &queue);
    assert_eq!(rest.len(), SLOTS);
    let mut pressed = TransportPose::REST;
    pressed.keys[PLAY] = KEY_PRESS_SECONDS;
    scene.set_transport(&queue, &TransportPose::REST, &pressed);
    let posed = scene.transforms(&device, &queue);
    let moved: Vec<usize> = (0..SLOTS).filter(|&i| posed[i] != rest[i]).collect();
    assert_eq!(moved, [PLAY_SLOT]);
    let expected = NodeUniforms::new(posed[PLAY_SLOT]);
    let normal = &normals(&scene, &device, &queue)[PLAY_SLOT];
    assert_eq!(normal[..], bytemuck::bytes_of(&expected.normal)[..]);
    scene.set_transport(&queue, &pressed, &TransportPose::REST);
    assert_eq!(scene.transforms(&device, &queue), rest);
}

#[test]
fn a_hidden_cassette_draws_a_zero_matrix_and_keeps_its_normals() {
    let (scene, device, queue) = upload(&recorder_spec(), recorder(), Asset::CCR81);
    let rest = scene.transforms(&device, &queue);
    let rest_normals = normals(&scene, &device, &queue);
    let hidden = TransportPose {
        cassette: false,
        ..TransportPose::REST
    };
    scene.set_transport(&queue, &TransportPose::REST, &hidden);
    let posed = scene.transforms(&device, &queue);
    assert_eq!(posed[HUB_SLOT], Mat4::ZERO);
    assert_eq!(normals(&scene, &device, &queue), rest_normals);
    scene.set_transport(&queue, &hidden, &TransportPose::REST);
    assert_eq!(scene.transforms(&device, &queue), rest);
}

#[test]
fn a_scene_without_a_recorder_ignores_a_transport_pose() {
    let (scene, device, queue) = upload(&spec_without_recorder(), computer(), Asset::CoCo3);
    let rest = scene.transforms(&device, &queue);
    let hidden = TransportPose {
        cassette: false,
        ..TransportPose::REST
    };
    scene.set_transport(&queue, &TransportPose::REST, &hidden);
    assert_eq!(scene.transforms(&device, &queue), rest);
}
