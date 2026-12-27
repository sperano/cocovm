use eframe::egui_wgpu::RendererOptions;

use super::*;
use crate::scene3d::RoomStyle;
use crate::scene3d::crt::{CrtParams, Effect};
use crate::scene3d::test_scene::{EGUI_FORMAT, by_path, decoded_models, device, host, spec};
use crate::scene3d::window::Status;

/// SHIFT `(6, 7)` and A `(0, 1)` held.
const KEYS: KeyMatrix = KeyMatrix::new([0b10, 0, 0, 0, 0, 0, 0b1000_0000]);
/// Drive 0's door half open and drive 1 lit, the rest shut and dark.
const DRIVES: DrivePose = {
    let mut pose = DrivePose {
        open: [0.0; crate::scene3d::drives::DRIVES],
        lit: [false; crate::scene3d::drives::DRIVES],
    };
    pose.open[0] = 0.5;
    pose.lit[1] = true;
    pose
};

/// The left port's stick hard right and up, its button held; the right
/// port's centered.
const JOYSTICKS: JoystickStates = {
    use coco_core::joystick::{LEFT, POT_MAX};
    let mut states = JoystickStates::CENTERED;
    states.pots[LEFT] = [POT_MAX, 0];
    states.fire[LEFT] = true;
    states
};

fn open(host: &GpuHost) -> WindowGuard {
    let status = Arc::new(std::sync::Mutex::new(Status::Loading));
    host.open(
        spec(),
        decoded_models(by_path),
        status,
        Box::new(|| ()),
        Default::default(),
    )
}

fn keys(host: &GpuHost) -> Vec<u64> {
    let renderer = host.renderer().read();
    let resources = renderer
        .callback_resources
        .get::<Scene3DResources>()
        .unwrap();
    let mut keys: Vec<u64> = resources.windows.keys().copied().collect();
    keys.sort_unstable();
    keys
}

fn screen(size_in_pixels: [u32; 2], pixels_per_point: f32) -> ScreenDescriptor {
    ScreenDescriptor {
        size_in_pixels,
        pixels_per_point,
    }
}

#[test]
fn each_window_gets_its_own_entry_and_dropping_it_frees_it() {
    let (host, _, _) = host();
    assert!(keys(&host).is_empty());
    let first = open(&host);
    let second = open(&host);
    assert_ne!(first.key(), second.key());
    let mut both = vec![first.key(), second.key()];
    both.sort_unstable();
    assert_eq!(keys(&host), both);
    let kept = second.key();
    drop(first);
    assert_eq!(keys(&host), [kept]);
    drop(second);
    assert!(keys(&host).is_empty());
}

#[test]
fn the_callback_size_is_egui_s_rounded_viewport() {
    let rect = egui::Rect::from_min_max(egui::pos2(10.3, 20.0), egui::pos2(110.6, 95.2));
    let callback = SceneCallback {
        key: 0,
        rect,
        frame: FrameState::default(),
    };
    // At 2 pixels a point: 21..221 wide, 40..190 high.
    assert_eq!(callback.size(&screen([1000, 1000], 2.0)), [200, 150]);
    // Clamped to a screen 150 pixels wide: 21..150.
    assert_eq!(callback.size(&screen([150, 1000], 2.0)), [129, 150]);
}

/// A transport pose the callback hands its window: PLAY down, the door
/// opening, the reels and counter on.
const TRANSPORT: TransportPose = TransportPose {
    keys: [0.0, 0.125, 0.0, 0.0, 0.0, 0.0],
    door: 0.2,
    eject_tap: true,
    reels: [0.1, 0.3],
    counter: 42.0,
    cassette: true,
};

#[test]
fn prepare_renders_the_window_of_its_key_at_the_viewport_size_in_its_room_orbit_crt_and_power() {
    let (host, device, queue) = host();
    let window = open(&host);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(40.0, 30.0));
    let orbit = Orbit {
        yaw: 1.0,
        pitch: 0.5,
        zoom: 2.0,
        dolly: 0.25,
        pan: glam::Vec3::new(0.1, -0.05, 0.2),
    };
    let crt = CrtParams {
        scanlines: Effect {
            on: false,
            strength: 0.7,
        },
        ..CrtParams::default()
    };
    let frame = FrameState {
        room: RoomStyle::SunsetGrid,
        orbit,
        crt,
        screen: None,
        highlight: None,
        keys: KEYS,
        power: true,
        cartridge: Pose::Out(0.25),
        drives: DRIVES,
        transport: TRANSPORT,
        joysticks: JOYSTICKS,
    };
    let callback = window.callback(rect, frame);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = host.renderer().write();
    let screen = screen([800, 600], 1.5);
    let buffers = callback.prepare(
        &device,
        &queue,
        &screen,
        &mut encoder,
        &mut renderer.callback_resources,
    );
    assert!(buffers.is_empty(), "recorded into egui's encoder");
    let resources = renderer
        .callback_resources
        .get::<Scene3DResources>()
        .unwrap();
    let scene = &resources.windows[&window.key()];
    assert_eq!(scene.target_size(), Some([60, 45]));
    assert_eq!(scene.room_style(), RoomStyle::SunsetGrid);
    assert_eq!(scene.orbit(), orbit);
    assert_eq!(scene.crt_params(), crt);
    assert_eq!(scene.keys(), KEYS);
    assert!(scene.power());
    assert_eq!(scene.cartridge(), Pose::Out(0.25));
    assert_eq!(scene.drives(), DRIVES);
    assert_eq!(scene.transport(), TRANSPORT);
    assert_eq!(scene.joysticks(), JOYSTICKS);
    assert!(scene.has_room(), "the room's uniforms are on the GPU");
    drop(renderer);
    queue.submit([encoder.finish()]);
}

#[test]
fn a_callback_prepares_its_own_window_among_several() {
    let (host, device, queue) = host();
    let first = open(&host);
    let second = open(&host);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(40.0, 30.0));
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = host.renderer().write();
    second.callback(rect, FrameState::default()).prepare(
        &device,
        &queue,
        &screen([800, 600], 1.5),
        &mut encoder,
        &mut renderer.callback_resources,
    );
    let resources = renderer
        .callback_resources
        .get::<Scene3DResources>()
        .unwrap();
    assert_eq!(resources.windows[&first.key()].target_size(), None);
    assert_eq!(
        resources.windows[&second.key()].target_size(),
        Some([60, 45])
    );
    drop(renderer);
    queue.submit([encoder.finish()]);
}

#[test]
fn a_callback_for_a_closed_window_does_nothing() {
    let (host, device, queue) = host();
    let window = open(&host);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(40.0, 30.0));
    let callback = window.callback(rect, FrameState::default());
    drop(window);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = host.renderer().write();
    callback.prepare(
        &device,
        &queue,
        &screen([800, 600], 1.0),
        &mut encoder,
        &mut renderer.callback_resources,
    );
    // Not recreated by its late callback.
    let resources = renderer
        .callback_resources
        .get::<Scene3DResources>()
        .unwrap();
    assert!(resources.windows.is_empty());
}

#[test]
fn without_installed_pipelines_callbacks_and_windows_are_inert() {
    let (device, queue) = device();
    let renderer = egui_wgpu::Renderer::new(&device, EGUI_FORMAT, RendererOptions::default());
    let host = GpuHost {
        renderer: Arc::new(RwLock::new(renderer)),
    };
    let window = open(&host);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(40.0, 30.0));
    let callback = window.callback(rect, FrameState::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = host.renderer().write();
    let buffers = callback.prepare(
        &device,
        &queue,
        &screen([800, 600], 1.0),
        &mut encoder,
        &mut renderer.callback_resources,
    );
    assert!(buffers.is_empty());
    assert!(
        renderer
            .callback_resources
            .get::<Scene3DResources>()
            .is_none()
    );
    drop(renderer);
    // Dropping the guard finds nothing to remove.
    drop(window);
}

#[test]
fn prepare_hands_the_frame_s_highlight_to_its_window() {
    let (host, device, queue) = host();
    let window = open(&host);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(40.0, 30.0));
    let key = Part::Key((0, 1));
    let frame = FrameState {
        highlight: Some(key),
        ..FrameState::default()
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = host.renderer().write();
    window.callback(rect, frame).prepare(
        &device,
        &queue,
        &screen([800, 600], 1.0),
        &mut encoder,
        &mut renderer.callback_resources,
    );
    let resources = renderer
        .callback_resources
        .get::<Scene3DResources>()
        .unwrap();
    assert_eq!(resources.windows[&window.key()].highlighted(), Some(key));
    drop(renderer);
    queue.submit([encoder.finish()]);
}
