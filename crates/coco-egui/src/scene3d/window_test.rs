use std::path::{Path, PathBuf};
use std::sync::mpsc;

use eframe::wgpu;

use super::*;
use crate::scene3d::Asset;
use crate::scene3d::gltf_decode::LoadError;
use crate::scene3d::model::Model;
use crate::scene3d::test_scene::{
    EGUI_FORMAT, by_path, decoded_models, device, pipelines, requests, spec,
};

const SIZE: [u32; 2] = [64, 48];

/// A window whose models came from `decode`, once decoding is done.
fn decoded(
    decode: impl Fn(&Path) -> Result<Model, LoadError> + Sync + Send + 'static,
) -> (WindowScene, SharedStatus) {
    let status = Arc::new(Mutex::new(Status::Loading));
    let window = WindowScene::new(spec(), decoded_models(decode), status.clone());
    (window, status)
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

    /// Runs `prepare` at `size` and submits what it recorded.
    fn prepare(&self, window: &mut WindowScene, size: [u32; 2]) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let Gpu {
            device,
            queue,
            pipelines,
        } = self;
        window.prepare(device, queue, pipelines, &mut encoder, size);
        queue.submit([encoder.finish()]);
    }
}

fn status(shared: &SharedStatus) -> Status {
    shared.lock().unwrap().clone()
}

#[test]
fn the_scene_is_loading_until_its_models_decode() {
    let gpu = Gpu::new();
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
    let shared = Arc::new(Mutex::new(Status::Loading));
    let mut window = WindowScene::new(spec(), models, shared.clone());
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Loading);
    assert_eq!(window.target_size(), Some(SIZE));
    drop(release);
    finished.recv().unwrap();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(status(&shared), Status::Ready);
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
fn an_empty_area_drops_the_target_and_draws_nothing() {
    let gpu = Gpu::new();
    let (mut window, shared) = decoded(by_path);
    gpu.prepare(&mut window, SIZE);
    gpu.prepare(&mut window, [0, 48]);
    assert_eq!(window.target_size(), None);
    // Nothing polled: the status stays what it was.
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
fn paint_composites_into_an_egui_pass() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let (mut window, _) = decoded(by_path);
    let mut encoder = device.create_command_encoder(&Default::default());
    window.prepare(&device, &queue, &pipelines, &mut encoder, SIZE);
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
