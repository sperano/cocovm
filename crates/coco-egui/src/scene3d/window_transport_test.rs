//! A window poses its recorder's transport once the scene is uploaded,
//! and publishes the recorder's clip timings with the geometry.

use std::path::PathBuf;
use std::sync::mpsc;

use super::tests::{Gpu, SIZE};
use super::*;
use crate::scene3d::Asset;
use crate::scene3d::test_recorder::{KEY_PRESS_SECONDS, PLAY_SLOT, recorder, recorder_spec};
use crate::scene3d::transport::PLAY;

/// A window of the recorder alone, its model decoded.
fn recorder_window() -> WindowScene {
    let (done, finished) = mpsc::channel();
    let requests = vec![(Asset::CCR81, PathBuf::from(Asset::CCR81.id()))];
    let models =
        SceneModels::spawn_with(requests, move || done.send(()).unwrap(), |_| Ok(recorder()));
    finished.recv().unwrap();
    WindowScene::new(
        recorder_spec(),
        models,
        Arc::new(Mutex::new(Status::Loading)),
        Box::new(|| ()),
        SharedGeometry::default(),
    )
}

#[test]
fn the_transport_pose_reaches_the_node_buffer_and_the_timings_the_geometry() {
    let gpu = Gpu::new();
    let mut window = recorder_window();
    let mut pressed = TransportPose::REST;
    pressed.keys[PLAY] = KEY_PRESS_SECONDS;
    window.set_transport(pressed);
    assert_eq!(window.transport(), pressed);
    assert_eq!(window.transport_drawn(), TransportPose::REST);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.transport_drawn(), pressed);
    let timings = window.geometry().lock().unwrap().transport;
    assert_eq!(timings.map(|t| t.key_press[PLAY]), Some(KEY_PRESS_SECONDS));
    let down = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    window.set_transport(TransportPose::REST);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.transport_drawn(), TransportPose::REST);
    let up = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    let moved: Vec<usize> = (0..up.len()).filter(|&i| up[i] != down[i]).collect();
    assert_eq!(moved, [PLAY_SLOT]);
}
