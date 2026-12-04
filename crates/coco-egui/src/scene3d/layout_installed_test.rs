//! The layout of real scenes from the installed 3D asset bundle: each mount
//! seats its plug on its socket, and the scene uploads and records on the
//! noop device. Skips when the bundle is absent, as the other installed-asset
//! tests do.

use glam::{Mat4, Vec3};

use super::*;
use crate::machine_def::MachineDef;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::gpu_scene::GpuScene;
use crate::scene3d::model_loader::{LoadedModel, model_path};
use crate::scene3d::screen::ScreenBinding;
use crate::scene3d::target::Target;
use crate::scene3d::test_scene::{device, pipelines, screen_frame};
use crate::scene3d::{ASSETS_DIR_ENV, PortRef, assets_root, compose};

/// Plug and socket within a tenth of a millimeter.
const SEATED_M: f32 = 1e-4;

/// The world Z of the installed CM-8's bezel lip over its glass in
/// [`FULL_DESK`], measured from the asset: 13 mm in front of the glass.
const CM8_LIP_FRONT_Z: f32 = -0.2241;

/// A CoCo 3 on its CM-8 with a Multi-Pak holding the FD-502 controller in
/// slot 4, and a tape (the CCR-81): every installed model.
const FULL_DESK: &str = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\n\
    video = \"ntsc\"\nvariant = \"coco3\"\ndisplay = \"rgb\"\n\
    [peripherals.cartridge]\nkind = \"mpi\"\nslots = [{ kind = \"empty\" }, \
    { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"fd502\" }]\n\
    [media]\ntape = \"a.cas\"\n";

fn installed(spec: &SceneSpec) -> Option<Vec<LoadedModel>> {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    if !root.is_dir() {
        return None;
    }
    let loaded = spec.devices.iter().map(|device| {
        let path = model_path(&root, device.asset);
        let model = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        LoadedModel {
            asset: device.asset,
            model,
        }
    });
    Some(loaded.collect())
}

/// Where `port` ends up in the world, carried offset included.
fn port_at(spec: &SceneSpec, models: &[&Model], placed: &[Placed], port: PortRef) -> Vec3 {
    let device = spec
        .devices
        .iter()
        .position(|d| d.role == port.role)
        .unwrap();
    let model = models[device];
    let node = model.port(port.port).unwrap();
    let mut world = placed[device].root * model.world(node);
    if let Some(carried) = placed[device].carried
        && is_under(model, node, carried.node)
    {
        world = Mat4::from_translation(carried.offset) * world;
    }
    world.transform_point3(Vec3::ZERO)
}

#[test]
fn every_mount_of_the_installed_full_desk_is_seated() {
    let def: MachineDef = toml::from_str(FULL_DESK).unwrap();
    let spec = compose(&def).unwrap();
    let Some(loaded) = installed(&spec) else {
        eprintln!("skipping: no 3D assets installed");
        return;
    };
    let models: Vec<&Model> = loaded.iter().map(|l| &l.model).collect();
    let placed = place(&spec, &models).unwrap();
    assert_eq!(spec.mounts.len(), 2, "the Multi-Pak and the controller");
    for mount in &spec.mounts {
        let plug = port_at(&spec, &models, &placed, mount.plug);
        let socket = port_at(&spec, &models, &placed, mount.socket);
        assert!(
            plug.distance(socket) < SEATED_M,
            "{mount:?}: plug {plug}, socket {socket}"
        );
    }
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec, &loaded).unwrap();
    assert!(!scene.draws.is_empty());
    assert!(
        scene.draws.iter().any(|draw| draw.screen),
        "the CM-8's glass"
    );
    // The CM-8's bezel lip stands in front of its glass; the glow floats
    // in front of both.
    let (_, glass_high) = scene.screen_bounds.unwrap();
    assert!(
        glass_high.z < CM8_LIP_FRONT_Z,
        "glass front at {}",
        glass_high.z
    );
    let glow = scene.glow_quad.expect("a glow quad over the glass");
    assert!(
        glow.center.z > CM8_LIP_FRONT_Z,
        "glow at {}, lip front at {CM8_LIP_FRONT_Z}",
        glow.center.z
    );
    let frame = screen_frame(&device, &queue, [640, 225]);
    let mut screen = ScreenBinding::default();
    let screen = screen.update(&device, &pipelines, Some(&frame));
    let target = Target::new(&device, &pipelines, [320, 240]);
    let camera = crate::scene3d::camera::Camera::framing(scene.bounds, target.aspect());
    scene.update(&queue, &camera, target.aspect());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = target.begin(&mut encoder, eframe::wgpu::Color::BLACK);
        scene.draw(&mut pass, &pipelines, screen);
    }
    queue.submit([encoder.finish()]);
}
