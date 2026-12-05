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
use crate::scene3d::target::Target;
use crate::scene3d::test_scene::{device, pipelines};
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

/// A CoCo 3 on its CM-8 with a ROM pak in its slot.
const ROM_PAK_DESK: &str = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\n\
    video = \"ntsc\"\nvariant = \"coco3\"\ndisplay = \"rgb\"\n\
    [peripherals.cartridge]\nkind = \"rompak\"\npath = \"a.ccc\"\n";

/// A CoCo 3 on its CM-8 with a Multi-Pak holding a ROM pak in slot 2.
const MULTIPAK_ROM_PAK_DESK: &str = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\n\
    video = \"ntsc\"\nvariant = \"coco3\"\ndisplay = \"rgb\"\n\
    [peripherals.cartridge]\nkind = \"mpi\"\nslots = [{ kind = \"empty\" }, \
    { kind = \"rompak\", path = \"a.ccc\" }, { kind = \"empty\" }, { kind = \"empty\" }]\n";

/// The models of `spec` from the installed bundle; `None` when any of them
/// is not installed (bundle v1 has no ROM pak).
fn installed(spec: &SceneSpec) -> Option<Vec<LoadedModel>> {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    let all_there = spec
        .devices
        .iter()
        .all(|device| crate::scene3d::asset_installed(&root, device.asset));
    if !all_there {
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

/// Where `port` ends up in the world, carried transform included.
fn port_at(spec: &SceneSpec, models: &[&Model], placed: &[Placed], port: PortRef) -> Mat4 {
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
        world = carried.transform * world;
    }
    world
}

/// The node of `port` on its device's model.
fn port_node(spec: &SceneSpec, models: &[&Model], port: PortRef) -> (usize, usize) {
    let device = spec
        .devices
        .iter()
        .position(|d| d.role == port.role)
        .unwrap();
    (device, models[device].port(port.port).unwrap())
}

/// Asserts every mount of `spec` seats its plug its insert depth past the
/// socket's face, pointing into it, both upright alike.
fn assert_seated(spec: &SceneSpec, models: &[&Model], placed: &[Placed]) {
    for mount in &spec.mounts {
        let plug = port_at(spec, models, placed, mount.plug);
        let socket = port_at(spec, models, placed, mount.socket);
        let (device, node) = port_node(spec, models, mount.plug);
        let depth = insert_depth(models[device], node);
        assert!(depth > 0.0, "{mount:?}: the asset gives an insert depth");
        let out = out_of(socket);
        let expected = socket.transform_point3(Vec3::ZERO) - out * depth;
        let at = plug.transform_point3(Vec3::ZERO);
        assert!(
            at.distance(expected) < SEATED_M,
            "{mount:?}: plug {at}, expected {expected}"
        );
        assert!(
            out_of(plug).abs_diff_eq(-out, SEATED_M),
            "{mount:?}: facing"
        );
        let up = |m: Mat4| m.transform_vector3(Vec3::Z).normalize();
        assert!(
            up(plug).abs_diff_eq(up(socket), SEATED_M),
            "{mount:?}: upright"
        );
    }
}

#[test]
fn the_installed_rom_pak_lies_seated_in_the_coco3_s_slot() {
    let def: MachineDef = toml::from_str(ROM_PAK_DESK).unwrap();
    let spec = compose(&def).unwrap();
    let Some(loaded) = installed(&spec) else {
        eprintln!("skipping: no ROM pak model installed");
        return;
    };
    let models: Vec<&Model> = loaded.iter().map(|l| &l.model).collect();
    let placed = place(&spec, &models).unwrap();
    assert_seated(&spec, &models, &placed);
    // Flat, label up, its card edge pointing left into the right-side slot.
    let root = placed[2].root;
    assert!(
        root.transform_vector3(Vec3::Y)
            .abs_diff_eq(Vec3::Y, SEATED_M)
    );
    assert!(
        root.transform_vector3(Vec3::Z)
            .abs_diff_eq(Vec3::NEG_X, SEATED_M)
    );
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec, &loaded).unwrap();
    // From above the slot's mouth, the slot is what the pointer is on.
    let draws = draw_nodes(&models, &placed);
    let nodes = crate::scene3d::cartridge_nodes::CartridgeNodes::build(&spec, &models, &draws)
        .expect("the pak is the slot cartridge");
    assert!(
        nodes.travel().x > 0.0,
        "out to the right: {}",
        nodes.travel()
    );
    let (low, high) = nodes.slot_box();
    let above = Vec3::new((low.x + high.x) / 2.0, 1.0, (low.z + high.z) / 2.0);
    let part = scene.pick.pick(above, Vec3::NEG_Y);
    assert_eq!(part, Some(crate::scene3d::Part::Cartridge));
}

#[test]
fn the_installed_rom_pak_stands_seated_in_a_multipak_slot() {
    let def: MachineDef = toml::from_str(MULTIPAK_ROM_PAK_DESK).unwrap();
    let spec = compose(&def).unwrap();
    let Some(loaded) = installed(&spec) else {
        eprintln!("skipping: no ROM pak model installed");
        return;
    };
    let models: Vec<&Model> = loaded.iter().map(|l| &l.model).collect();
    let placed = place(&spec, &models).unwrap();
    assert_seated(&spec, &models, &placed);
    // Upright, its card edge pointing down into the slot.
    let root = placed[3].root;
    assert!(
        root.transform_vector3(Vec3::Z)
            .abs_diff_eq(Vec3::NEG_Y, SEATED_M)
    );
    let draws = draw_nodes(&models, &placed);
    let inert = crate::scene3d::cartridge_nodes::CartridgeNodes::build(&spec, &models, &draws);
    assert_eq!(inert, None, "a pak in a Multi-Pak never moves");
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
    assert_seated(&spec, &models, &placed);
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
    let crt = crate::scene3d::crt_targets::CrtTargets::new(&device, &pipelines);
    let target = Target::new(&device, &pipelines, [320, 240]);
    let camera = crate::scene3d::camera::Camera::framing(scene.bounds, target.aspect());
    scene.update(&queue, &camera, target.aspect());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = target.begin(&mut encoder, eframe::wgpu::Color::BLACK);
        scene.draw(&mut pass, &pipelines, crt.glass());
    }
    queue.submit([encoder.finish()]);
}
