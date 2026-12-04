use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use eframe::wgpu;

use super::*;
use crate::scene3d::Asset;
use crate::scene3d::gltf_decode::LoadError;
use crate::scene3d::model::Model;
use crate::scene3d::pick::Part;
use crate::scene3d::test_scene::{
    EGUI_FORMAT, by_path, decoded_models, device, pipelines, requests, screen_frame,
    screen_frame_with, spec,
};

const SIZE: [u32; 2] = [64, 48];

/// A window whose models came from `decode`, once decoding is done.
fn decoded(
    decode: impl Fn(&Path) -> Result<Model, LoadError> + Sync + Send + 'static,
) -> (WindowScene, SharedStatus) {
    let status = Arc::new(Mutex::new(Status::Loading));
    let window = WindowScene::new(
        spec(),
        decoded_models(decode),
        status.clone(),
        Box::new(|| ()),
        SharedGeometry::default(),
    );
    (window, status)
}

/// A window whose decoders all wait for the returned sender to go; the
/// receiver hears when decoding is done. It counts its status changes.
struct Blocked {
    window: WindowScene,
    status: SharedStatus,
    changes: Arc<AtomicUsize>,
    release: mpsc::Sender<()>,
    finished: mpsc::Receiver<()>,
}

impl Blocked {
    fn new() -> Self {
        let (release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        let (done, finished) = mpsc::channel();
        let models = SceneModels::spawn_with(
            requests(),
            move || done.send(()).unwrap(),
            move |path| {
                // Every decoder waits for the test's go (or its hang-up).
                let _ = released.lock().unwrap().recv();
                by_path(path)
            },
        );
        let status = Arc::new(Mutex::new(Status::Loading));
        let changes = Arc::new(AtomicUsize::new(0));
        let counter = changes.clone();
        let on_change = Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        Blocked {
            window: WindowScene::new(
                spec(),
                models,
                status.clone(),
                on_change,
                SharedGeometry::default(),
            ),
            status,
            changes,
            release,
            finished,
        }
    }

    /// Lets every decoder finish and waits until decoding is done.
    fn finish_decoding(self) -> (WindowScene, SharedStatus, Arc<AtomicUsize>) {
        drop(self.release);
        self.finished.recv().unwrap();
        (self.window, self.status, self.changes)
    }
}

/// One noop device and its pipelines, for every `prepare` of a window.
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
}

impl Gpu {
    fn new() -> Self {
        let (device, queue) = device();
        let pipelines = pipelines(&device, &queue);
        Gpu {
            device,
            queue,
            pipelines,
        }
    }

    /// Runs `prepare` at `size`, the machine off, and submits what it
    /// recorded.
    fn prepare(&self, window: &mut WindowScene, size: [u32; 2]) {
        self.prepare_showing(window, size, None);
    }

    /// Runs `prepare` at `size` with `screen` on the glass.
    fn prepare_showing(
        &self,
        window: &mut WindowScene,
        size: [u32; 2],
        screen: Option<&ScreenFrame>,
    ) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let Gpu {
            device,
            queue,
            pipelines,
        } = self;
        window.prepare(device, queue, pipelines, &mut encoder, size, screen);
        queue.submit([encoder.finish()]);
    }
}

fn status(shared: &SharedStatus) -> Status {
    shared.lock().unwrap().clone()
}

#[test]
fn the_scene_is_loading_until_its_models_decode() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::new();
    gpu.prepare(&mut blocked.window, SIZE);
    assert_eq!(status(&blocked.status), Status::Loading);
    assert_eq!(blocked.window.target_size(), Some(SIZE));
    let (mut window, shared, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Ready);
}

#[test]
fn only_a_status_change_asks_for_another_frame() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::new();
    gpu.prepare(&mut blocked.window, SIZE);
    // Still loading, as the window opened: nothing new to show.
    assert_eq!(blocked.changes.load(Ordering::SeqCst), 0);
    let (mut window, _, changes) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(changes.load(Ordering::SeqCst), 1);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(changes.load(Ordering::SeqCst), 1);
}

#[test]
fn the_glass_shows_each_prepare_s_frame_and_is_black_without_one() {
    let gpu = Gpu::new();
    let frame = screen_frame(&gpu.device, &gpu.queue, [640, 225]);
    let mut blocked = Blocked::new();
    gpu.prepare_showing(&mut blocked.window, SIZE, Some(&frame));
    // Bound while the models still load, ready for their first draw.
    assert_eq!(blocked.window.screen().shown(), Some(Some(&frame)));
    let (mut window, shared, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Ready);
    assert_eq!(window.screen().shown(), Some(None));
    // The draw list's glass pipeline validates against the bound frame.
    gpu.prepare_showing(&mut window, SIZE, Some(&frame));
    assert_eq!(window.screen().shown(), Some(Some(&frame)));
}

#[test]
fn the_glass_magnifies_as_the_last_frame_shown() {
    let gpu = Gpu::new();
    // Magnified with the nearest texel, as egui shows the CoCo's screen.
    let frame = screen_frame(&gpu.device, &gpu.queue, [640, 225]);
    let (mut window, _, _) = Blocked::new().finish_decoding();
    gpu.prepare(&mut window, SIZE);
    let mag = |window: &WindowScene| window.crt().expect("created by prepare").mag();
    assert_eq!(mag(&window), wgpu::FilterMode::Linear);
    gpu.prepare_showing(&mut window, SIZE, Some(&frame));
    assert_eq!(mag(&window), wgpu::FilterMode::Nearest);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(mag(&window), wgpu::FilterMode::Nearest);
    // A frame egui magnifies linearly switches the glass back.
    let linear = screen_frame_with(
        &gpu.device,
        &gpu.queue,
        [640, 225],
        eframe::egui::TextureOptions::LINEAR,
    );
    gpu.prepare_showing(&mut window, SIZE, Some(&linear));
    assert_eq!(mag(&window), wgpu::FilterMode::Linear);
}

/// Whether `window`'s last prepare wrote `style`'s room to the GPU.
fn assert_drawn_in(window: &WindowScene, style: RoomStyle) {
    let look = style.look();
    let uniforms = window.room_uniforms().expect("room uniforms written");
    let walls = if look.walls { 1.0 } else { 0.0 };
    assert_eq!(uniforms.grid[3], walls, "{style:?}");
    assert_eq!(
        uniforms.line_color,
        look.line.extend(0.0).to_array(),
        "{style:?}"
    );
    assert_eq!(
        uniforms.sky_horizon,
        look.sky_horizon.extend(0.0).to_array(),
        "{style:?}"
    );
}

#[test]
fn the_room_is_drawn_in_its_style_while_loading_and_once_ready() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::new();
    assert_eq!(blocked.window.room_style(), DEFAULT_ROOM_STYLE);
    assert!(!blocked.window.has_room());
    // Every style's draw validates on the noop device, models or not.
    for style in RoomStyle::ALL {
        blocked.window.set_room_style(style);
        gpu.prepare(&mut blocked.window, SIZE);
        assert_drawn_in(&blocked.window, style);
    }
    assert_eq!(status(&blocked.status), Status::Loading);
    let (mut window, shared, _) = blocked.finish_decoding();
    window.set_room_style(RoomStyle::VectorRoom);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Ready);
    assert_drawn_in(&window, RoomStyle::VectorRoom);
}

fn geometry(window: &WindowScene) -> SceneGeometry {
    window.geometry.lock().unwrap().clone()
}

#[test]
fn the_camera_follows_the_orbit_around_the_published_geometry() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::new();
    let orbit = Orbit {
        yaw: -0.7,
        pitch: 0.4,
        zoom: 1.5,
        dolly: 0.0,
    };
    blocked.window.set_orbit(orbit);
    gpu.prepare(&mut blocked.window, SIZE);
    // Nothing to frame while loading: the empty scene's camera.
    assert_eq!(geometry(&blocked.window), SceneGeometry::default());
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    let published = geometry(&window);
    assert!(published.bounds.is_some(), "the models' extent");
    // The test models have no display glass.
    assert_eq!(published.screen, None);
    let aspect = SIZE[0] as f32 / SIZE[1] as f32;
    let eye = orbit.camera(&published, aspect).eye();
    let uniforms = window.room_uniforms().unwrap();
    assert_eq!(uniforms.eye, eye.extend(1.0).to_array());
}

#[test]
fn an_empty_area_draws_no_room() {
    let gpu = Gpu::new();
    let (mut window, _) = decoded(by_path);
    gpu.prepare(&mut window, [0, 48]);
    assert!(!window.has_room());
}

#[test]
fn the_target_follows_the_window_size() {
    let gpu = Gpu::new();
    let (mut window, shared) = decoded(by_path);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Ready);
    assert_eq!(window.target_size(), Some(SIZE));
    gpu.prepare(&mut window, [32, 32]);
    assert_eq!(window.target_size(), Some([32, 32]));
}

#[test]
fn an_empty_area_drops_the_target_and_polls_nothing() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::new();
    gpu.prepare(&mut blocked.window, SIZE);
    let (mut window, shared, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, [0, 48]);
    assert_eq!(window.target_size(), None);
    // Decoded but not polled: a poll would have made it Ready.
    assert_eq!(status(&shared), Status::Loading);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Ready);
}

#[test]
fn a_model_that_fails_to_decode_fails_the_scene() {
    let gpu = Gpu::new();
    let (mut window, shared) = decoded(|path| match path.to_str() {
        Some("tandy-multipak") => Err(LoadError::Truncated),
        _ => by_path(path),
    });
    gpu.prepare(&mut window, SIZE);
    let expected = crate::scene3d::model_loader::SceneLoadError::Model {
        asset: Asset::MultiPak,
        path: PathBuf::from("tandy-multipak"),
        error: LoadError::Truncated,
    };
    assert_eq!(status(&shared), Status::Failed(expected.to_string()));
}

#[test]
fn a_scene_that_cannot_be_laid_out_fails_with_the_reason() {
    let gpu = Gpu::new();
    let (mut window, shared) = decoded(|path| {
        let mut model = by_path(path)?;
        if path.to_str() == Some("tandy-multipak") {
            model.nodes.truncate(1);
        }
        Ok(model)
    });
    gpu.prepare(&mut window, SIZE);
    assert_eq!(
        status(&shared),
        Status::Failed("3D model tandy-multipak has no port \"cartridge edge\"".to_string())
    );
}

#[test]
fn paint_records_a_composite_pass_wgpu_accepts() {
    // Validation only: the noop device draws nothing to read back.
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let (mut window, _) = decoded(by_path);
    let mut encoder = device.create_command_encoder(&Default::default());
    window.prepare(&device, &queue, &pipelines, &mut encoder, SIZE, None);
    let surface = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 100,
            height: 80,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: EGUI_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = surface.create_view(&Default::default());
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations::default(),
            })],
            ..Default::default()
        });
        let mut pass = pass.forget_lifetime();
        window.paint(&mut pass, &pipelines);
    }
    queue.submit([encoder.finish()]);
}

/// [`by_path`] with a display glass on the computer, at its origin.
fn with_glass(path: &Path) -> Result<Model, LoadError> {
    let mut model = by_path(path)?;
    if path == Path::new(Asset::CoCo3.id()) {
        let glass = crate::scene3d::test_scene::mesh_node(
            crate::scene3d::SCREEN_NODE,
            Some(0),
            glam::Vec3::ZERO,
            0,
        );
        model.nodes.push(glass);
    }
    Ok(model)
}

#[test]
fn each_prepare_moves_the_glass_to_the_other_phosphor_surface() {
    let gpu = Gpu::new();
    let frame = screen_frame(&gpu.device, &gpu.queue, [640, 225]);
    let (mut window, _) = decoded(with_glass);
    assert!(window.crt().is_none());
    gpu.prepare_showing(&mut window, SIZE, Some(&frame));
    assert_eq!(window.crt().unwrap().latest(), 1);
    // The machine off: the phosphor pass still runs, fading to black.
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.crt().unwrap().latest(), 0);
}

#[test]
fn an_empty_area_runs_no_crt_pass() {
    let gpu = Gpu::new();
    let (mut window, _) = decoded(with_glass);
    gpu.prepare(&mut window, [64, 0]);
    assert!(window.crt().is_none());
}

#[test]
fn the_glow_quad_sits_in_front_of_the_ready_glass_seen_by_the_camera() {
    use crate::scene3d::crt::{DEFAULT_BLOOM, GLOW_QUAD_LIFT};
    let gpu = Gpu::new();
    let (mut window, shared) = decoded(with_glass);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Ready);
    let published = geometry(&window);
    let (low, high) = published.screen.expect("the glass");
    let uniforms = *window.crt().unwrap().quad().expect("a glow quad");
    let mid = (low + high) * 0.5;
    // The computer stands no further forward than its glass.
    let front = high.z + GLOW_QUAD_LIFT;
    assert_eq!(
        uniforms.center_strength,
        [mid.x, mid.y, front, DEFAULT_BLOOM]
    );
    let aspect = SIZE[0] as f32 / SIZE[1] as f32;
    let camera = window.orbit().camera(&published, aspect);
    assert_eq!(
        uniforms.view_proj,
        camera.view_proj(aspect).to_cols_array_2d()
    );
}

#[test]
fn no_glow_quad_while_loading_without_glass_or_with_the_bloom_off() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::new();
    gpu.prepare(&mut blocked.window, SIZE);
    assert_eq!(blocked.window.crt().unwrap().quad(), None, "loading");
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.crt().unwrap().quad(), None, "no glass");
    let (mut window, _) = decoded(with_glass);
    let mut params = crate::scene3d::crt::CrtParams::default();
    params.bloom.on = false;
    window.set_crt_params(params);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.crt().unwrap().quad(), None, "bloom off");
}

#[test]
fn the_face_follows_the_params_and_keeps_the_last_frame_s_scanlines() {
    use crate::scene3d::crt::{CrtParams, FaceUniforms};
    let gpu = Gpu::new();
    let (mut window, _) = decoded(with_glass);
    let mut params = CrtParams::default();
    params.grille.on = false;
    window.set_crt_params(params);
    let frame = screen_frame(&gpu.device, &gpu.queue, [640, 225]);
    gpu.prepare_showing(&mut window, SIZE, Some(&frame));
    let face = |window: &WindowScene| *window.crt().unwrap().face();
    assert_eq!(face(&window), FaceUniforms::new(params, 225.0));
    // The machine turned off: the fading image keeps its lines.
    gpu.prepare(&mut window, SIZE);
    assert_eq!(face(&window), FaceUniforms::new(params, 225.0));
}

/// The computer at `(0, 1)` of the keyboard: [`by_path`]'s models, the
/// computer's body a key.
fn with_key(path: &Path) -> Result<Model, LoadError> {
    let mut model = by_path(path)?;
    if path == Path::new(Asset::CoCo3.id()) {
        let body = model.node("body").unwrap();
        let node = &mut model.nodes[body];
        node.name = "key_A".to_string();
        node.extras.insert("matrix_row".to_string(), 0.into());
        node.extras.insert("matrix_col".to_string(), 1.into());
    }
    Ok(model)
}

const KEY_A: Part = Part::Key((0, 1));

#[test]
fn the_ready_scene_publishes_its_parts_for_picking() {
    let gpu = Gpu::new();
    let (mut window, _) = decoded(with_key);
    gpu.prepare(&mut window, SIZE);
    let pick = geometry(&window).pick.expect("published once ready");
    let slots: Vec<usize> = pick.slots(KEY_A).collect();
    // The computer's body is the first drawn node.
    assert_eq!(slots, [0]);
}

#[test]
fn the_highlight_follows_each_prepare_once_the_scene_is_ready() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::new();
    blocked.window.set_highlight(Some(KEY_A));
    gpu.prepare(&mut blocked.window, SIZE);
    assert_eq!(blocked.window.highlighted(), None, "nothing to light yet");
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.highlighted(), Some(KEY_A));
    window.set_highlight(None);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.highlighted(), None);
}
