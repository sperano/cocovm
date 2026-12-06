//! The cables of real desks from the installed 3D asset bundle: every
//! composed cable finds its ports, nothing lies under the floor, and each
//! captive cable a scene cable replaces is left out. Skips when the bundle
//! is absent, as the other installed-asset tests do.

use super::*;
use crate::machine_def::MachineDef;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::layout::{draw_nodes, place};
use crate::scene3d::model_loader::model_path;
use crate::scene3d::{ASSETS_DIR_ENV, assets_root, compose};

/// Below the floor by more than float rounding.
const UNDER_FLOOR_M: f32 = -1e-5;

const HEAD: &str = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n";

/// A CoCo 3 on its CM-8, the FD-502 in its slot, a tape and both
/// joysticks: the RGB lead, the ribbon, the cassette cable and both
/// joystick leads.
const COCO3_DESK: &str = "variant = \"coco3\"\ndisplay = \"rgb\"\n\
    [peripherals.cartridge]\nkind = \"fd502\"\n[media]\ntape = \"a.cas\"\n\
    [ui]\njoy_left = \"mouse\"\njoy_right = \"keys\"\n";

/// A CoCo 2 on its TV with a tape: the RF lead and the cassette cable.
const COCO2_DESK: &str = "variant = \"coco2\"\n[media]\ntape = \"a.cas\"\n";

/// A CoCo 3 with the FD-502 controller in a Multi-Pak: the ribbon runs
/// straight from the upright controller.
const MULTIPAK_DESK: &str = "variant = \"coco3\"\ndisplay = \"rgb\"\n\
    [peripherals.cartridge]\nkind = \"mpi\"\nslots = [{ kind = \"empty\" }, \
    { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"fd502\" }]\n";

/// The desk's spec and models, `None` when the bundle is not installed.
fn installed(hardware: &str) -> Option<(SceneSpec, Vec<Model>)> {
    let def: MachineDef = toml::from_str(&format!("{HEAD}{hardware}")).unwrap();
    let spec = compose(&def).unwrap();
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    let all_there = spec
        .devices
        .iter()
        .all(|device| crate::scene3d::asset_installed(&root, device.asset));
    if !all_there {
        return None;
    }
    let models = spec
        .devices
        .iter()
        .map(|device| {
            let path = model_path(&root, device.asset);
            load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        })
        .collect();
    Some((spec, models))
}

/// The cable node names built, and the names of the captive nodes left out.
fn route(spec: &SceneSpec, models: &[Model]) -> (CableScene, Vec<String>) {
    let models: Vec<&Model> = models.iter().collect();
    let placed = place(spec, &models).unwrap();
    let scene = CableScene::build(spec, &models, &placed);
    let hidden = draw_nodes(&models, &placed)
        .iter()
        .filter(|draw| scene.replaces(&models, draw))
        .map(|draw| models[draw.model].nodes[draw.node].name.clone())
        .collect();
    (scene, hidden)
}

fn assert_routed(spec: &SceneSpec, scene: &CableScene) {
    let built: Vec<String> = scene.model.nodes.iter().map(|n| n.name.clone()).collect();
    let composed: Vec<String> = super::cables(spec)
        .iter()
        .map(|cable| format!("{CABLE_PREFIX}{}", cable.name))
        .collect();
    assert_eq!(built, composed, "every composed cable finds its ports");
    for (node, mesh) in scene.model.nodes.iter().zip(&scene.model.meshes) {
        let lowest = mesh
            .primitives
            .iter()
            .flat_map(|p| &p.vertices)
            .map(|v| v.position[1])
            .fold(f32::MAX, f32::min);
        assert!(lowest >= UNDER_FLOOR_M, "{}: lowest {lowest}", node.name);
    }
}

fn hidden_count(hidden: &[String], prefix: &str) -> usize {
    hidden
        .iter()
        .filter(|name| name.starts_with(prefix))
        .count()
}

#[test]
fn the_installed_coco3_desk_is_cabled_and_its_captives_hidden() {
    let Some((spec, models)) = installed(COCO3_DESK) else {
        eprintln!("skipping: no 3D assets installed");
        return;
    };
    let (scene, hidden) = route(&spec, &models);
    assert_routed(&spec, &scene);
    assert_eq!(
        scene.model.nodes.len(),
        8,
        "RGB, ribbon, cassette ×4, joysticks ×2"
    );
    // Bundle v1's captives: the CoCo 3's ten RGB conductors, the CM-8's
    // lead and its connector, the FD-502's 34 ribbon conductors, and each
    // joystick's lead and plug.
    assert_eq!(hidden_count(&hidden, "RGB | ribbon conductor"), 10);
    assert_eq!(hidden_count(&hidden, "Captive RGB lead"), 1);
    assert_eq!(hidden_count(&hidden, "Ribbon | conductor"), 34);
    assert_eq!(hidden_count(&hidden, "Lead | captive cable"), 2);
    assert_eq!(hidden_count(&hidden, "Plug | "), 6);
}

#[test]
fn the_installed_coco2_desk_is_cabled() {
    let Some((spec, models)) = installed(COCO2_DESK) else {
        eprintln!("skipping: no 3D assets installed");
        return;
    };
    let (scene, hidden) = route(&spec, &models);
    assert_routed(&spec, &scene);
    assert_eq!(scene.model.nodes.len(), 5, "RF, cassette ×4");
    assert_eq!(hidden, Vec::<String>::new(), "neither has a captive cable");
}

#[test]
fn the_installed_multipak_ribbon_rises_to_the_upright_controller() {
    let Some((spec, models)) = installed(MULTIPAK_DESK) else {
        eprintln!("skipping: no 3D assets installed");
        return;
    };
    let (scene, hidden) = route(&spec, &models);
    assert_routed(&spec, &scene);
    assert_eq!(hidden_count(&hidden, "Ribbon | conductor"), 34);
}
