use glam::{Quat, Vec3};
use serde_json::Value;

use super::*;
use crate::scene3d::cable_mesh::ROUND_SEGMENTS;
use crate::scene3d::cables::{
    CASSETTE_PORT, EAR_PORT, RGB_LEAD_PORT, RGB_PORT, RIBBON_CONTROLLER_PORT, RIBBON_DRIVE_PORT,
};
use crate::scene3d::gpu_scene::GpuScene;
use crate::scene3d::layout::{self, place};
use crate::scene3d::model::Node;
use crate::scene3d::model_loader::LoadedModel;
use crate::scene3d::test_scene::{
    self, computer, fd502, mesh_node, multipak, node, turned_port, unit_mesh,
};
use crate::scene3d::{Asset, Device, FloorSpot, Placement, Role, SceneSpec};

/// Positions equal within float rounding.
const EPSILON: f32 = 1e-5;
const DISPLAY_AT: FloorSpot = FloorSpot { x: 0.0, z: -0.42 };
const RECORDER_AT: FloorSpot = FloorSpot { x: -0.35, z: -0.02 };
/// The computer's RGB header on its underside, plugged from below.
const RGB_AT: Vec3 = Vec3::new(0.13, 0.01, -0.09);
/// The monitor's lead port, at its back, out toward −Z.
const LEAD_AT: Vec3 = Vec3::new(-0.07, 0.061, -0.199);
/// Out along world −Y (Blender +Z down).
fn facing_down() -> Quat {
    Quat::from_rotation_x(std::f32::consts::PI)
}
/// Out along world −Z, to the back.
fn facing_back() -> Quat {
    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
}

fn captive(name: &str, parent: usize, port: &str) -> Node {
    let mut node = mesh_node(name, Some(parent), Vec3::ZERO, 0);
    node.extras.insert(
        REPLACED_BY_PORT.to_string(),
        Value::String(port.to_string()),
    );
    node
}

fn model(nodes: Vec<Node>) -> Model {
    Model {
        nodes,
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        ..Model::default()
    }
}

/// A CoCo 3 with its RGB header, a captive ribbon on it and a body.
fn coco3() -> Model {
    model(vec![
        node("coco", None, Vec3::ZERO),
        turned_port(RGB_PORT, 0, RGB_AT, facing_down()),
        captive("RGB | ribbon", 0, RGB_PORT),
        mesh_node("body", Some(0), Vec3::ZERO, 0),
        turned_port(
            CASSETTE_PORT,
            0,
            Vec3::new(0.005, 0.041, -0.178),
            facing_back(),
        ),
    ])
}

/// A CM-8 with its captive lead under a group that carries the
/// `replaced_by_port` extra (the lead itself has none), and a bezel.
fn cm8() -> Model {
    let mut group = captive("lead group", 0, RGB_LEAD_PORT);
    group.mesh = None;
    model(vec![
        node("cm8", None, Vec3::ZERO),
        turned_port(RGB_LEAD_PORT, 0, LEAD_AT, facing_back()),
        group,
        mesh_node("Captive RGB lead", Some(2), Vec3::ZERO, 0),
        mesh_node("bezel", Some(0), Vec3::ZERO, 0),
    ])
}

fn floor(role: Role, asset: Asset, spot: FloorSpot) -> Device {
    Device {
        role,
        asset,
        placement: Placement::Floor(spot),
    }
}

fn desk() -> SceneSpec {
    SceneSpec {
        devices: vec![
            floor(Role::Computer, Asset::CoCo3, FloorSpot { x: 0.0, z: 0.0 }),
            floor(Role::Display, Asset::CM8, DISPLAY_AT),
        ],
        mounts: Vec::new(),
    }
}

fn build(spec: &SceneSpec, models: &[Model]) -> (CableScene, Vec<&'static str>) {
    let models: Vec<&Model> = models.iter().collect();
    let placed = place(spec, &models).unwrap();
    let scene = CableScene::build(spec, &models, &placed);
    let draws = layout::draw_nodes(&models, &placed);
    let hidden = draws
        .iter()
        .filter(|draw| scene.replaces(&models, draw))
        .map(|draw| leak(&models[draw.model].nodes[draw.node].name))
        .collect();
    (scene, hidden)
}

fn leak(name: &str) -> &'static str {
    Box::leak(name.to_string().into_boxed_str())
}

fn cable<'a>(scene: &'a CableScene, name: &str) -> &'a [Primitive] {
    let model = &scene.model;
    let node = model.node(&format!("{CABLE_PREFIX}{name}")).unwrap();
    &model.meshes[model.nodes[node].mesh.unwrap()].primitives
}

/// The centers of a swept primitive's start and end caps: its last
/// `2 × points` vertices hold both, `points` each, the start cap first.
fn caps(primitive: &Primitive, points: usize) -> (Vec3, Vec3) {
    let len = primitive.vertices.len();
    let center = |range: std::ops::Range<usize>| {
        primitive.vertices[range]
            .iter()
            .map(|v| Vec3::from(v.position))
            .sum::<Vec3>()
            / points as f32
    };
    (
        center(len - 2 * points..len - points),
        center(len - points..len),
    )
}

fn floor_vec(spot: FloorSpot) -> Vec3 {
    Vec3::new(spot.x, 0.0, spot.z)
}

#[test]
fn rgb_lead_runs_from_the_monitor_port_to_the_plug_tip() {
    let (scene, _) = build(&desk(), &[coco3(), cm8()]);
    assert_eq!(scene.model.nodes.len(), 1);
    assert_eq!(scene.model.materials.len(), MATERIALS.len());
    let [lead, plug] = cable(&scene, "CM-8 RGB lead") else {
        panic!("a lead and one plug")
    };
    assert_eq!((lead.material, plug.material), (Some(CABLE), Some(PLUG)));
    let (start, end) = caps(lead, ROUND_SEGMENTS);
    let lead_port = floor_vec(DISPLAY_AT) + LEAD_AT;
    assert!(start.distance(lead_port) < EPSILON, "{start}");
    // The RGB plug stands 5 mm down out of the header.
    let tip = RGB_AT - Vec3::Y * 0.005;
    assert!(end.distance(tip) < EPSILON, "{end}");
}

#[test]
fn rgb_plug_is_the_layout_box_out_of_the_header() {
    let (scene, _) = build(&desk(), &[coco3(), cm8()]);
    let plug = &cable(&scene, "CM-8 RGB lead")[1];
    let (low, high) = plug.vertices.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(low, high), v| (low.min(v.position.into()), high.max(v.position.into())),
    );
    // 27 × 11 mm across the header's Blender X and Y, 5 mm out of it.
    let size = high - low;
    assert!(
        (size - Vec3::new(0.027, 0.005, 0.011)).length() < EPSILON,
        "{size}"
    );
    assert!((high.y - RGB_AT.y).abs() < EPSILON);
}

#[test]
fn no_cable_vertex_is_under_the_floor() {
    let (scene, _) = build(&desk(), &[coco3(), cm8()]);
    let lowest = cable(&scene, "CM-8 RGB lead")[0]
        .vertices
        .iter()
        .map(|v| v.position[1])
        .fold(f32::MAX, f32::min);
    // The route's floor run rests on the floor at its 3 mm radius.
    assert!(lowest.abs() < EPSILON, "{lowest}");
}

#[test]
fn the_captive_cables_at_both_ends_are_hidden() {
    let (_, hidden) = build(&desk(), &[coco3(), cm8()]);
    assert_eq!(hidden, ["RGB | ribbon", "Captive RGB lead"]);
}

#[test]
fn a_missing_port_leaves_the_cable_out_and_the_captive_in() {
    let mut monitor = cm8();
    monitor.nodes[1].extras.remove("port");
    let (scene, hidden) = build(&desk(), &[coco3(), monitor]);
    assert_eq!(scene.model.nodes, []);
    assert_eq!(hidden, Vec::<&str>::new());
}

#[test]
fn the_cassette_cable_splits_and_a_missing_jack_drops_only_its_tail() {
    let mut spec = desk();
    spec.devices
        .push(floor(Role::Recorder, Asset::CCR81, RECORDER_AT));
    let recorder = model(vec![
        node("ccr81", None, Vec3::ZERO),
        turned_port(EAR_PORT, 0, Vec3::new(-0.072, 0.024, -0.086), facing_down()),
    ]);
    let (scene, _) = build(&spec, &[coco3(), cm8(), recorder]);
    let names: Vec<&str> = scene.model.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Cable | CM-8 RGB lead",
            "Cable | Cassette cable",
            "Cable | Cassette cable EAR"
        ]
    );
    // layout.json's split point, anchored to the recorder: 150 mm left,
    // 180 mm behind, 5 mm up (the lead's center rests at its 3 mm radius).
    let split = floor_vec(RECORDER_AT) + Vec3::new(-0.15, 0.005, -0.18);
    let (_, trunk_end) = caps(&cable(&scene, "Cassette cable")[0], ROUND_SEGMENTS);
    let (tail_start, _) = caps(&cable(&scene, "Cassette cable EAR")[0], ROUND_SEGMENTS);
    assert!(trunk_end.distance(split) < EPSILON, "{trunk_end}");
    assert!(tail_start.distance(split) < EPSILON, "{tail_start}");
}

/// [`test_scene::spec`]'s models, the FD-502's ribbon ports added: one on
/// the controller (node 1), one on the drive.
fn ribbon_models() -> (Vec<Model>, usize) {
    let mut drives = fd502();
    let controller_port = drives.nodes.len();
    drives.nodes.push(turned_port(
        RIBBON_CONTROLLER_PORT,
        1,
        Vec3::new(0.0, 0.014, -0.1),
        facing_back(),
    ));
    drives.nodes.push(turned_port(
        RIBBON_DRIVE_PORT,
        0,
        Vec3::new(-0.022, 0.047, -0.158),
        facing_back(),
    ));
    (vec![computer(), multipak(), drives], controller_port)
}

#[test]
fn the_ribbon_starts_where_the_controller_was_carried() {
    let spec = test_scene::spec();
    let (models, controller_port) = ribbon_models();
    let (scene, _) = build(&spec, &models);
    let [band, stripe] = cable(&scene, "FD-502 ribbon") else {
        panic!("a band and its stripe")
    };
    assert_eq!(
        (band.material, stripe.material),
        (Some(RIBBON), Some(STRIPE))
    );
    let refs: Vec<&Model> = models.iter().collect();
    let placed = place(&spec, &refs).unwrap();
    let expected = layout::node_world(&models[2], &placed[2], controller_port).w_axis;
    let (start, _) = caps(band, 4);
    assert!(start.distance(expected.truncate()) < EPSILON, "{start}");
    // Not where the model put it: the mount carried it into the slot.
    let modeled = (placed[2].root * models[2].world(controller_port)).w_axis;
    assert!(start.distance(modeled.truncate()) > 0.01);
}

#[test]
fn the_upload_draws_the_cables_and_leaves_the_captives_out() {
    let (device, queue) = test_scene::device();
    let pipelines = test_scene::pipelines(&device, &queue);
    let loaded = [(Asset::CoCo3, coco3()), (Asset::CM8, cm8())]
        .map(|(asset, model)| LoadedModel { asset, model });
    let scene = GpuScene::upload(&device, &queue, &pipelines, &desk(), &loaded).unwrap();
    let draws_of = |model| scene.draws.iter().filter(|d| d.model == model).count();
    // The CoCo 3's body and the CM-8's bezel, not their captives; then
    // the cable model, after the devices': the lead and its RGB plug.
    assert_eq!([draws_of(0), draws_of(1), draws_of(2)], [1, 1, 2]);
}
