//! A window poses its joysticks after the ports once the scene is
//! uploaded.

use std::path::PathBuf;
use std::sync::mpsc;

use coco_core::joystick::{LEFT, POT_MAX};

use super::tests::{Gpu, SIZE};
use super::*;
use crate::scene3d::test_joystick::{BUTTON_SLOT, GRIP_SLOT, asset_joystick};
use crate::scene3d::{Asset, Device, FloorSpot, Placement, Role, Side};

/// A window of the left port's joystick alone, its model decoded.
fn joystick_window() -> WindowScene {
    let (done, finished) = mpsc::channel();
    let asset = Asset::DeluxeJoystick;
    let requests = vec![(asset, PathBuf::from(asset.id()))];
    let models = SceneModels::spawn_with(
        requests,
        move || done.send(()).unwrap(),
        |_| Ok(asset_joystick()),
    );
    finished.recv().unwrap();
    let spec = SceneSpec {
        devices: vec![Device {
            role: Role::Joystick(Side::Left),
            asset,
            placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
        }],
        mounts: Vec::new(),
    };
    WindowScene::new(
        spec,
        models,
        Arc::new(Mutex::new(Status::Loading)),
        Box::new(|| ()),
        SharedGeometry::default(),
    )
}

#[test]
fn the_ports_reach_the_node_buffer() {
    let gpu = Gpu::new();
    let mut window = joystick_window();
    gpu.prepare(&mut window, SIZE);
    let rest = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    let mut held = JoystickStates::CENTERED;
    held.pots[LEFT] = [POT_MAX, POT_MAX];
    held.fire[LEFT] = true;
    window.set_joysticks(held);
    assert_eq!(window.joysticks(), held);
    assert_eq!(window.joysticks_drawn(), JoystickStates::CENTERED);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.joysticks_drawn(), held);
    let posed = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    let moved: Vec<usize> = (0..rest.len()).filter(|&i| posed[i] != rest[i]).collect();
    assert_eq!(moved, [GRIP_SLOT, BUTTON_SLOT]);
    window.set_joysticks(JoystickStates::CENTERED);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(
        window.node_transforms(&gpu.device, &gpu.queue).unwrap(),
        rest
    );
}
