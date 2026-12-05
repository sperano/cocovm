//! The joysticks' sticks and fire buttons in the node buffer.

use coco_core::joystick::{LEFT, POT_MAX, RIGHT};
use glam::{Mat3, Vec3};

use super::*;
use crate::scene3d::joystick::JoystickStates;
use crate::scene3d::lighting::transform_bytes;
use crate::scene3d::test_joystick::{BUTTON_SLOT, GRIP_SLOT, TILT_DEG, TRAVEL_M, asset_joystick};
use crate::scene3d::test_scene::{device, pipelines, read_buffer};
use crate::scene3d::{Asset, Device, FloorSpot, Placement, Role, Side};

const EPS: f32 = 1e-5;

/// The left port's joystick alone, standing unturned.
fn upload() -> (GpuScene, wgpu::Device, wgpu::Queue) {
    upload_sides(&[Side::Left])
}

/// A joystick on each of `sides`, in that device order, standing unturned.
fn upload_sides(sides: &[Side]) -> (GpuScene, wgpu::Device, wgpu::Queue) {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let devices = sides.iter().map(|&side| Device {
        role: Role::Joystick(side),
        asset: Asset::DeluxeJoystick,
        placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
    });
    let spec = SceneSpec {
        devices: devices.collect(),
        mounts: Vec::new(),
    };
    let loaded: Vec<LoadedModel> = sides
        .iter()
        .map(|_| LoadedModel {
            asset: Asset::DeluxeJoystick,
            model: asset_joystick(),
        })
        .collect();
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec, &loaded).unwrap();
    (scene, device, queue)
}

/// Slot `slot`'s transforms (model, then normal matrix) as the GPU holds them.
fn transform_slot(
    scene: &GpuScene,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    slot: usize,
) -> Vec<u8> {
    let bytes = read_buffer(device, queue, &scene.nodes);
    let start = (slot as u64 * scene.stride + MODEL_OFFSET) as usize;
    bytes[start..start + crate::scene3d::lighting::TRANSFORM_BYTES].to_vec()
}

#[test]
fn the_stick_turns_and_the_button_goes_down_in_the_node_buffer() {
    let (scene, device, queue) = upload();
    let rest = scene.transforms(&device, &queue);
    let mut held = JoystickStates::CENTERED;
    held.pots[LEFT][0] = POT_MAX;
    held.fire[LEFT] = true;
    scene.set_joysticks(&queue, JoystickStates::CENTERED, held);
    let posed = scene.transforms(&device, &queue);
    let moved: Vec<usize> = (0..rest.len()).filter(|&i| posed[i] != rest[i]).collect();
    assert_eq!(moved, [GRIP_SLOT, BUTTON_SLOT], "the case stays put");
    // Hard right: a turn about world −Z (Blender +Y) by the full limit.
    let turn = Mat3::from_mat4(posed[GRIP_SLOT]) * Mat3::from_mat4(rest[GRIP_SLOT]).inverse();
    let expected = Mat3::from_rotation_z(-(TILT_DEG as f32).to_radians());
    assert!(turn.abs_diff_eq(expected, EPS), "{turn:?}");
    assert_eq!(
        transform_slot(&scene, &device, &queue, GRIP_SLOT),
        transform_bytes(posed[GRIP_SLOT]),
        "the stick's normals turn with it"
    );
    let pressed = (posed[BUTTON_SLOT].w_axis - rest[BUTTON_SLOT].w_axis).truncate();
    assert!(
        pressed.abs_diff_eq(Vec3::NEG_Y * TRAVEL_M as f32, EPS),
        "{pressed}"
    );
    scene.set_joysticks(&queue, held, JoystickStates::CENTERED);
    assert_eq!(scene.transforms(&device, &queue), rest);
}

#[test]
fn the_other_port_moves_only_its_own_joystick() {
    let (scene, device, queue) = upload_sides(&[Side::Left, Side::Right]);
    let rest = scene.transforms(&device, &queue);
    let mut other = JoystickStates::CENTERED;
    other.pots[RIGHT] = [0, POT_MAX];
    other.fire[RIGHT] = true;
    scene.set_joysticks(&queue, JoystickStates::CENTERED, other);
    let posed = scene.transforms(&device, &queue);
    let moved: Vec<usize> = (0..rest.len()).filter(|&i| posed[i] != rest[i]).collect();
    let right = rest.len() / 2;
    assert_eq!(
        moved,
        [right + GRIP_SLOT, right + BUTTON_SLOT],
        "only the right joystick's stick and button"
    );
}
