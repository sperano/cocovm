//! Hand-built models and scenes for the renderer's tests, and the noop
//! wgpu device they upload to (it validates every call and draws nothing).

use eframe::wgpu;
use glam::{Quat, Vec3};
use serde_json::{Map, Value};

use super::model::{Material, Mesh, Model, Node, Primitive, Transform, Vertex};
use super::pipelines::{MSAA_SAMPLES, Pipelines};
use super::{
    Asset, CARTRIDGE_EDGE_PORT, CARTRIDGE_SLOT_PORT, Device, FD502_CONTROLLER_NODE, FloorSpot,
    Mount, Placement, PortRef, Role, SceneSpec,
};

/// egui_wgpu's usual surface format: not sRGB.
pub const EGUI_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub fn device() -> (wgpu::Device, wgpu::Queue) {
    wgpu::Device::noop(&wgpu::DeviceDescriptor::default())
}

pub fn pipelines(device: &wgpu::Device, queue: &wgpu::Queue) -> Pipelines {
    Pipelines::new(device, queue, EGUI_FORMAT, 1, MSAA_SAMPLES)
}

/// What `buffer` (`COPY_SRC`) holds on the GPU: the noop device runs
/// buffer copies and maps its buffers' memory.
pub fn read_buffer(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer) -> Vec<u8> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: buffer.size(),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
    queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    slice.map_async(wgpu::MapMode::Read, |mapped| mapped.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    slice.get_mapped_range().unwrap().to_vec()
}

/// A node at `translation` under `parent`.
pub fn node(name: &str, parent: Option<usize>, translation: Vec3) -> Node {
    Node {
        name: name.to_string(),
        parent,
        children: Vec::new(),
        local: Transform {
            translation,
            ..Transform::IDENTITY
        },
        mesh: None,
        extras: Map::new(),
    }
}

/// A `Port | <port>` empty at `translation` under `parent`.
pub fn port(port: &str, parent: usize, translation: Vec3) -> Node {
    let mut node = node(&format!("Port | {port}"), Some(parent), translation);
    node.extras
        .insert("port".to_string(), Value::String(port.to_string()));
    node
}

/// The computers' cartridge slot's turn (the installed CoCo 3's and
/// CoCo 2's): out of its face along world +X, the computer's right.
pub const SLOT_FACING_RIGHT: Quat = Quat::from_xyzw(0.5, 0.5, -0.5, 0.5);
/// The Multi-Pak's card edge's turn (the installed asset's): in along
/// world −X, so it seats in [`SLOT_FACING_RIGHT`] unturned.
pub const EDGE_POINTING_LEFT: Quat = Quat::from_xyzw(0.5, -0.5, 0.5, 0.5);
/// The ROM pak's and the FD-502 controller's card edge's turn (the
/// installed assets'): lying flat, in along world +Z.
pub const EDGE_POINTING_FORWARD: Quat = Quat::from_xyzw(
    std::f32::consts::FRAC_1_SQRT_2,
    0.0,
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
);

/// [`port`] turned by `rotation`.
pub fn turned_port(port_name: &str, parent: usize, translation: Vec3, rotation: Quat) -> Node {
    let mut node = port(port_name, parent, translation);
    node.local.rotation = rotation;
    node
}

/// A node drawing `mesh`.
pub fn mesh_node(name: &str, parent: Option<usize>, translation: Vec3, mesh: usize) -> Node {
    Node {
        mesh: Some(mesh),
        ..node(name, parent, translation)
    }
}

/// One triangle with `material`, its corners at `points`.
pub fn triangle(points: [[f32; 3]; 3], material: Option<usize>) -> Primitive {
    Primitive {
        vertices: points
            .iter()
            .map(|&position| Vertex {
                position,
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            })
            .collect(),
        indices: vec![0, 1, 2],
        material,
    }
}

/// A one-triangle mesh spanning 0..1 on X and Z, at y = 0.
pub fn unit_mesh(material: Option<usize>) -> Mesh {
    Mesh {
        primitives: vec![triangle(
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            material,
        )],
    }
}

pub fn material(double_sided: bool, alpha: super::model::AlphaMode) -> Material {
    Material {
        name: "m".to_string(),
        double_sided,
        alpha,
        ..Material::DEFAULT
    }
}

/// The computer: its cartridge slot at (0.2, 0.05, 0.1), facing right,
/// and a body mesh.
pub fn computer() -> Model {
    Model {
        nodes: vec![
            node("coco", None, Vec3::ZERO),
            turned_port(
                CARTRIDGE_SLOT_PORT,
                0,
                Vec3::new(0.2, 0.05, 0.1),
                SLOT_FACING_RIGHT,
            ),
            mesh_node("body", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        ..Model::default()
    }
}

/// The Multi-Pak: its edge at (-0.1, 0, 0), pointing left, and slot 1
/// at (0.05, 0.02, -0.1), facing right as the computer's slot does, so
/// every mount of [`spec`] is a plain move.
pub fn multipak() -> Model {
    Model {
        nodes: vec![
            node("mpi", None, Vec3::ZERO),
            turned_port(
                CARTRIDGE_EDGE_PORT,
                0,
                Vec3::new(-0.1, 0.0, 0.0),
                EDGE_POINTING_LEFT,
            ),
            turned_port("slot 1", 0, Vec3::new(0.05, 0.02, -0.1), SLOT_FACING_RIGHT),
        ],
        roots: vec![0],
        ..Model::default()
    }
}

/// The FD-502: the controller assembly at (-0.3, 0, 0) holding the card
/// edge 0.01 above it, pointing left, and the controller's mesh (node 3);
/// the drive's mesh (node 4) hangs off the root.
pub fn fd502() -> Model {
    Model {
        nodes: vec![
            node("fd502", None, Vec3::ZERO),
            node(FD502_CONTROLLER_NODE, Some(0), Vec3::new(-0.3, 0.0, 0.0)),
            turned_port(
                CARTRIDGE_EDGE_PORT,
                1,
                Vec3::new(0.0, 0.01, 0.0),
                EDGE_POINTING_LEFT,
            ),
            mesh_node("controller", Some(1), Vec3::ZERO, 0),
            mesh_node("drive", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        ..Model::default()
    }
}

pub const DRIVES_AT: FloorSpot = FloorSpot { x: 0.44, z: -0.12 };

/// The computer on the origin, a Multi-Pak in its slot and the FD-502
/// controller in the Multi-Pak's slot 1, with its drive at [`DRIVES_AT`];
/// the models of [`computer`], [`multipak`] and [`fd502`], in that order.
pub fn spec() -> SceneSpec {
    let device = |role, asset, placement| Device {
        role,
        asset,
        placement,
    };
    SceneSpec {
        devices: vec![
            device(
                Role::Computer,
                Asset::CoCo3,
                Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
            ),
            device(Role::MultiPak, Asset::MultiPak, Placement::Mounted),
            device(Role::Drives, Asset::FD502, Placement::Floor(DRIVES_AT)),
        ],
        mounts: vec![
            Mount {
                plug: PortRef {
                    role: Role::MultiPak,
                    port: CARTRIDGE_EDGE_PORT,
                },
                socket: PortRef {
                    role: Role::Computer,
                    port: CARTRIDGE_SLOT_PORT,
                },
                carries: None,
            },
            Mount {
                plug: PortRef {
                    role: Role::Drives,
                    port: CARTRIDGE_EDGE_PORT,
                },
                socket: PortRef {
                    role: Role::MultiPak,
                    port: "slot 1",
                },
                carries: Some(FD502_CONTROLLER_NODE),
            },
        ],
    }
}

/// The test scene's requests: each device's asset, its id as the path.
pub fn requests() -> Vec<(Asset, std::path::PathBuf)> {
    spec()
        .devices
        .iter()
        .map(|device| (device.asset, std::path::PathBuf::from(device.asset.id())))
        .collect()
}

/// [`spec`]'s model for each of [`requests`]' paths.
pub fn by_path(path: &std::path::Path) -> Result<Model, super::gltf_decode::LoadError> {
    Ok(match path.to_str().unwrap() {
        "trs80-coco3" => computer(),
        "tandy-multipak" => multipak(),
        _ => fd502(),
    })
}

/// [`requests`] decoded by `decode`, once decoding is done.
pub fn decoded_models(
    decode: impl Fn(&std::path::Path) -> Result<Model, super::gltf_decode::LoadError>
    + Sync
    + Send
    + 'static,
) -> super::model_loader::SceneModels<super::window::Uploaded> {
    let (done, finished) = std::sync::mpsc::channel();
    let models = super::model_loader::SceneModels::spawn_with(
        requests(),
        move || done.send(()).unwrap(),
        decode,
    );
    finished.recv().unwrap();
    models
}

/// A [`super::GpuHost`] on an egui_wgpu renderer of the noop device, the
/// pipelines installed.
pub fn host() -> (super::GpuHost, wgpu::Device, wgpu::Queue) {
    let (device, queue) = device();
    let options = eframe::egui_wgpu::RendererOptions::default();
    let renderer = eframe::egui_wgpu::Renderer::new(&device, EGUI_FORMAT, options);
    let renderer = std::sync::Arc::new(eframe::egui::mutex::RwLock::new(renderer));
    let host = super::GpuHost::with_pipelines(renderer, pipelines(&device, &queue));
    (host, device, queue)
}

/// Uploads a `size` image to `renderer` as egui texture `id` with
/// `options`, as egui_wgpu does when it paints a frame that set it.
pub fn upload_texture(
    renderer: &mut eframe::egui_wgpu::Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    id: eframe::egui::TextureId,
    size: [usize; 2],
    options: eframe::egui::TextureOptions,
) {
    let image = eframe::egui::ColorImage::filled(size, eframe::egui::Color32::WHITE);
    let delta = eframe::egui::epaint::ImageDelta::full(image, options);
    renderer.update_texture(device, queue, id, &delta);
}

/// The frame of a `size` texture uploaded to a renderer of `device`, the
/// whole of it on the glass.
pub fn screen_frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: [usize; 2],
) -> super::screen::ScreenFrame {
    screen_frame_with(device, queue, size, eframe::egui::TextureOptions::NEAREST)
}

/// [`screen_frame`] uploaded with `texture` options.
pub fn screen_frame_with(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: [usize; 2],
    texture: eframe::egui::TextureOptions,
) -> super::screen::ScreenFrame {
    use eframe::egui;
    let options = eframe::egui_wgpu::RendererOptions::default();
    let mut renderer = eframe::egui_wgpu::Renderer::new(device, EGUI_FORMAT, options);
    let id = egui::TextureId::Managed(1);
    upload_texture(&mut renderer, device, queue, id, size, texture);
    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    super::screen::ScreenFrame::lookup(&renderer, id, uv).expect("uploaded")
}

/// Prepares the scene callbacks among `shapes` on `host`'s renderer, as
/// egui_wgpu does when it paints them, and returns the CRT params of each
/// window `host` has open afterwards.
pub fn prepared_crt_params(
    host: &super::GpuHost,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ctx: &eframe::egui::Context,
    shapes: Vec<eframe::egui::epaint::ClippedShape>,
) -> Vec<super::CrtParams> {
    let crt = super::window::WindowScene::crt_params;
    prepared_windows(host, device, queue, ctx, shapes, crt)
}

/// [`prepared_crt_params`] for the keys each window draws down next.
pub fn prepared_keys(
    host: &super::GpuHost,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ctx: &eframe::egui::Context,
    shapes: Vec<eframe::egui::epaint::ClippedShape>,
) -> Vec<super::KeyMatrix> {
    let keys = super::window::WindowScene::keys;
    prepared_windows(host, device, queue, ctx, shapes, keys)
}

/// [`prepared_crt_params`] for whether each window draws its power
/// switch on next.
pub fn prepared_power(
    host: &super::GpuHost,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ctx: &eframe::egui::Context,
    shapes: Vec<eframe::egui::epaint::ClippedShape>,
) -> Vec<bool> {
    let power = super::window::WindowScene::power;
    prepared_windows(host, device, queue, ctx, shapes, power)
}

/// [`prepared_crt_params`] for how each window draws its drives next.
pub fn prepared_drives(
    host: &super::GpuHost,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ctx: &eframe::egui::Context,
    shapes: Vec<eframe::egui::epaint::ClippedShape>,
) -> Vec<super::drives::DrivePose> {
    let drives = super::window::WindowScene::drives;
    prepared_windows(host, device, queue, ctx, shapes, drives)
}

/// Where each open 3D window draws its slot cartridge once the scene
/// callbacks among `shapes` are prepared, as [`prepared_crt_params`]
/// prepares them.
pub fn prepared_cartridge(
    host: &super::GpuHost,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ctx: &eframe::egui::Context,
    shapes: Vec<eframe::egui::epaint::ClippedShape>,
) -> Vec<super::cartridge::Pose> {
    let cartridge = super::window::WindowScene::cartridge;
    prepared_windows(host, device, queue, ctx, shapes, cartridge)
}

/// Prepares the scene callbacks among `shapes` as [`prepared_crt_params`]
/// does, and returns what `read` reads off each window open afterwards.
fn prepared_windows<T>(
    host: &super::GpuHost,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    ctx: &eframe::egui::Context,
    shapes: Vec<eframe::egui::epaint::ClippedShape>,
    read: impl Fn(&super::window::WindowScene) -> T,
) -> Vec<T> {
    let pixels_per_point = ctx.pixels_per_point();
    let primitives = ctx.tessellate(shapes, pixels_per_point);
    let descriptor = eframe::egui_wgpu::ScreenDescriptor {
        size_in_pixels: PREPARED_SCREEN_PIXELS,
        pixels_per_point,
    };
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut renderer = host.renderer().write();
    renderer.update_buffers(device, queue, &mut encoder, &primitives, &descriptor);
    queue.submit([encoder.finish()]);
    let resources = renderer
        .callback_resources
        .get::<super::window::Scene3DResources>()
        .unwrap();
    resources.windows.values().map(read).collect()
}

/// The screen [`prepared_crt_params`] prepares for.
const PREPARED_SCREEN_PIXELS: [u32; 2] = [800, 600];

/// A primitive covering -1..1 on X and Y at depth `z`, facing +Z.
pub fn square(z: f32) -> Primitive {
    let mut primitive = triangle([[-1.0, -1.0, z], [1.0, -1.0, z], [1.0, 1.0, z]], None);
    let mut upper = triangle([[-1.0, -1.0, z], [1.0, 1.0, z], [-1.0, 1.0, z]], None);
    primitive.vertices.append(&mut upper.vertices);
    primitive.indices.extend([3, 4, 5]);
    primitive
}

/// Every mesh node of `model` (model 0 of its scene) drawn where it is
/// modeled.
pub fn modeled_draws(model: &Model) -> Vec<super::layout::DrawNode> {
    model
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            Some(super::layout::DrawNode {
                model: 0,
                node: index,
                mesh: node.mesh?,
                world: model.world(index),
                root: glam::Mat4::IDENTITY,
            })
        })
        .collect()
}

/// A model that is one key at `(row, col)`: a square 2 m wide on the
/// origin, facing +Z.
pub fn key_wall((row, col): (u8, u8)) -> Model {
    let mut key = mesh_node("key_K", None, Vec3::ZERO, 0);
    key.extras
        .insert("matrix_row".to_string(), Value::from(row));
    key.extras
        .insert("matrix_col".to_string(), Value::from(col));
    Model {
        nodes: vec![key],
        roots: vec![0],
        meshes: vec![Mesh {
            primitives: vec![square(0.0)],
        }],
        ..Model::default()
    }
}

/// The geometry the renderer publishes for [`key_wall`]: its box, no
/// glass and its picking.
pub fn key_wall_geometry(pos: (u8, u8)) -> super::orbit::SceneGeometry {
    let model = key_wall(pos);
    let pick = super::pick::PickScene::build(&[&model], &modeled_draws(&model));
    super::orbit::SceneGeometry {
        bounds: Some((Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0))),
        screen: None,
        pick: Some(std::sync::Arc::new(pick)),
        transport: None,
    }
}
