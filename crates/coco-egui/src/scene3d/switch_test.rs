use std::f32::consts::FRAC_PI_2;

use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

use super::*;
use crate::scene3d::blender::convert_extras;
use crate::scene3d::pick::POWER_SWITCH_NODE;
use crate::scene3d::test_scene::{mesh_node, modeled_draws, node, unit_mesh};

/// The extra [`TRAVEL_STEM`] names once loaded, in meters.
const TRAVEL_M: &str = "on_travel_m";
/// How far the switch slides to on, in meters.
const TRAVEL: f32 = 0.003;
/// How far the switch turns to on, in degrees.
const QUARTER_TURN_DEG: f32 = 90.0;
/// Where the switch sits on its body.
const SWITCH_AT: Vec3 = Vec3::new(0.1, 0.02, 0.03);
/// Where the switch's knob sits under it.
const KNOB_AT: Vec3 = Vec3::new(0.0, 0.005, 0.0);
/// Where the device stands in the world.
const ROOT_AT: Vec3 = Vec3::new(1.0, 0.0, -2.0);
/// A finite f64 that turns infinite as an f32.
const PAST_F32: f64 = 1e39;
/// The slots of the switch's own mesh and of its knob.
const SWITCH_SLOTS: [usize; 2] = [0, 1];

/// A body turned a quarter turn about Z (its −Y is the world's +X, its
/// +X the world's +Y), the power switch on it drawing its own mesh and a
/// knob child, and a plain mesh beside it. `extras` go on the switch.
fn computer(extras: &[(&str, Value)]) -> Model {
    let mut body = node("body", None, Vec3::ZERO);
    body.local.rotation = Quat::from_rotation_z(FRAC_PI_2);
    let mut switch = mesh_node(POWER_SWITCH_NODE, Some(0), SWITCH_AT, 0);
    for (key, value) in extras {
        switch.extras.insert((*key).to_string(), value.clone());
    }
    Model {
        nodes: vec![
            body,
            switch,
            mesh_node("knob", Some(1), KNOB_AT, 0),
            mesh_node("plain", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        ..Model::default()
    }
}

/// [`modeled_draws`] with the device standing at [`ROOT_AT`].
fn placed_draws(model: &Model) -> Vec<DrawNode> {
    let root = Mat4::from_translation(ROOT_AT);
    modeled_draws(model)
        .into_iter()
        .map(|draw| DrawNode {
            world: root * draw.world,
            root,
            ..draw
        })
        .collect()
}

fn build(model: &Model) -> (Vec<DrawNode>, Vec<SwitchNode>) {
    let draws = placed_draws(model);
    let nodes = SwitchNodes::build(&[model], &draws)
        .iter()
        .copied()
        .collect();
    (draws, nodes)
}

/// Where the switch's pivot stands in the world: the body turns its
/// offset (x, y) to (−y, x).
fn pivot() -> Vec3 {
    ROOT_AT + Vec3::new(-SWITCH_AT.y, SWITCH_AT.x, SWITCH_AT.z)
}

fn assert_close(actual: Vec3, expected: Vec3) {
    assert!(
        actual.abs_diff_eq(expected, 1e-6),
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn the_switch_and_its_knob_slide_its_travel_along_its_local_minus_y() {
    let model = computer(&[(TRAVEL_M, TRAVEL.into())]);
    let (draws, nodes) = build(&model);
    let slots: Vec<usize> = nodes.iter().map(|node| node.slot).collect();
    assert_eq!(slots, SWITCH_SLOTS, "not the plain mesh");
    // The switch's −Y is the body's, the world's +X.
    let slide = Mat4::from_translation(Vec3::X * TRAVEL);
    for node in &nodes {
        assert_eq!(node.off, draws[node.slot].world);
        assert_eq!(node.world(false), node.off);
        assert_eq!(node.world(true), node.on);
        assert!(
            node.on.abs_diff_eq(slide * node.off, 1e-6),
            "slot {}",
            node.slot
        );
    }
}

#[test]
fn the_knob_turns_about_the_switchs_local_x_around_its_pivot() {
    let model = computer(&[(ROTATION_EXTRA, QUARTER_TURN_DEG.into())]);
    let (_, nodes) = build(&model);
    let [switch, knob] = nodes[..] else {
        panic!("two switch nodes: {nodes:?}")
    };
    assert_close(switch.on.w_axis.truncate(), pivot());
    // The knob hangs off the pivot along the world's −X; a quarter turn
    // about the switch's X (the world's +Y) takes it to the world's +Z.
    assert_close(
        knob.off.w_axis.truncate(),
        pivot() + Vec3::NEG_X * KNOB_AT.y,
    );
    assert_close(knob.on.w_axis.truncate(), pivot() + Vec3::Z * KNOB_AT.y);
}

#[test]
fn a_switch_that_turns_and_slides_turns_first_then_slides_along_its_unturned_axis() {
    let model = computer(&[
        (ROTATION_EXTRA, QUARTER_TURN_DEG.into()),
        (TRAVEL_M, TRAVEL.into()),
    ]);
    let (_, nodes) = build(&model);
    let knob = nodes[1];
    let expected = pivot() + Vec3::Z * KNOB_AT.y + Vec3::X * TRAVEL;
    assert_close(knob.on.w_axis.truncate(), expected);
}

#[test]
fn the_modelers_millimeters_load_as_the_travel() {
    const TRAVEL_MM: f64 = 3.0;
    let mut model = computer(&[("on_travel_mm", TRAVEL_MM.into())]);
    convert_extras(&mut model.nodes[1].extras);
    let (draws, nodes) = build(&model);
    let slide = Mat4::from_translation(Vec3::X * TRAVEL);
    assert!(nodes[0].on.abs_diff_eq(slide * draws[0].world, 1e-6));
}

#[test]
fn a_switch_whose_extras_move_it_nowhere_does_not_move() {
    let cases: [&[(&str, Value)]; 7] = [
        &[],
        &[(TRAVEL_M, 0.0.into()), (ROTATION_EXTRA, 0.0.into())],
        &[(TRAVEL_M, PAST_F32.into())],
        &[(ROTATION_EXTRA, PAST_F32.into())],
        &[(TRAVEL_M, "3 mm".into())],
        // One bad extra spoils the other.
        &[(TRAVEL_M, TRAVEL.into()), (ROTATION_EXTRA, "90".into())],
        &[
            (ROTATION_EXTRA, QUARTER_TURN_DEG.into()),
            (TRAVEL_M, Value::Null),
        ],
    ];
    for extras in cases {
        let (_, nodes) = build(&computer(extras));
        assert_eq!(nodes, [], "extras {extras:?}");
    }
}

#[test]
fn a_negative_travel_slides_the_other_way() {
    let model = computer(&[(TRAVEL_M, (-TRAVEL).into())]);
    let (draws, nodes) = build(&model);
    let slide = Mat4::from_translation(Vec3::NEG_X * TRAVEL);
    assert!(nodes[0].on.abs_diff_eq(slide * draws[0].world, 1e-6));
}

#[test]
fn a_model_without_a_power_switch_has_no_switch_nodes() {
    let mut model = computer(&[(TRAVEL_M, TRAVEL.into())]);
    model.nodes[1].name = "Rear | reset button".to_string();
    let (_, nodes) = build(&model);
    assert_eq!(nodes, []);
}
