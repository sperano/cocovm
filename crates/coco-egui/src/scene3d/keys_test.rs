use std::f32::consts::FRAC_PI_2;

use glam::{Mat4, Quat, Vec3};
use serde_json::Value;

use super::*;
use crate::scene3d::layout::{DrawNode, Placed, draw_nodes};
use crate::scene3d::model::{Model, Node};
use crate::scene3d::test_scene::{mesh_node, modeled_draws, node, unit_mesh};

/// The assets' key travel (`KEY_TRAVEL_METERS` in cocovm-3d-assets).
const TRAVEL: f64 = 0.004;
const A: Pos = (0, 1);
const SHIFT: Pos = (6, 7);
/// [`A`] and [`SHIFT`] held.
const A_AND_SHIFT: KeyMatrix = KeyMatrix::new([0b10, 0, 0, 0, 0, 0, 0b1000_0000]);
/// Where the key sits on its body.
const KEY_AT: Vec3 = Vec3::new(0.1, 0.02, 0.03);
/// Where the key's cap mesh sits under the key.
const CAP_AT: Vec3 = Vec3::new(0.0, 0.005, 0.0);
/// Where the device stands in the world.
const ROOT_AT: Vec3 = Vec3::new(1.0, 0.0, -2.0);
/// A finite f64 travel that turns infinite as an f32.
const PAST_F32: f64 = 1e39;

/// `node` made the key at `pos`, with `travel` as its `travel_m`.
fn make_key(node: &mut Node, (row, col): Pos, travel: Option<Value>) {
    node.name = "key_K".to_string();
    node.extras.insert("matrix_row".to_string(), row.into());
    node.extras.insert("matrix_col".to_string(), col.into());
    if let Some(travel) = travel {
        node.extras.insert(TRAVEL_EXTRA.to_string(), travel);
    }
}

/// A body turned a quarter turn about Z (its −Y is the world's +X), a
/// key on it whose own mesh draws under a cap child, and a plain mesh
/// beside it.
fn keyboard(travel: Option<Value>) -> Model {
    let mut body = node("body", None, Vec3::ZERO);
    body.local.rotation = Quat::from_rotation_z(FRAC_PI_2);
    let mut key = mesh_node("k", Some(0), KEY_AT, 0);
    make_key(&mut key, A, travel);
    Model {
        nodes: vec![
            body,
            key,
            mesh_node("cap", Some(1), CAP_AT, 0),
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

fn assert_close(actual: Mat4, expected: Mat4) {
    assert!(
        actual.abs_diff_eq(expected, 1e-6),
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn a_held_key_is_down_and_others_are_not() {
    assert!(A_AND_SHIFT.is_down(A));
    assert!(A_AND_SHIFT.is_down(SHIFT));
    assert!(!A_AND_SHIFT.is_down((0, 2)));
    assert!(!A_AND_SHIFT.is_down((1, 1)));
    assert!(!KeyMatrix::default().is_down(A));
}

#[test]
fn a_position_off_the_matrix_is_never_down() {
    let all = KeyMatrix::new([u8::MAX; ROWS]);
    assert!(all.is_down((6, 7)));
    assert!(!all.is_down((7, 0)), "no eighth row");
    assert!(!all.is_down((0, 8)), "no ninth column");
}

#[test]
fn a_key_and_the_meshes_under_it_go_down_its_travel_along_its_parents_minus_y() {
    let model = keyboard(Some(Value::from(TRAVEL)));
    let draws = placed_draws(&model);
    let keys = KeyNodes::build(&[&model], &draws);
    // The body's −Y is the world's +X; the device's translation moves no
    // direction.
    let press = Mat4::from_translation(Vec3::X * TRAVEL as f32);
    let slots: Vec<usize> = keys.nodes().iter().map(|node| node.slot).collect();
    assert_eq!(
        slots,
        [0, 1],
        "the key's own mesh and its cap, not the plain mesh"
    );
    for node in keys.nodes() {
        assert_eq!(node.pos, A);
        assert_eq!(node.up, draws[node.slot].world);
        assert_eq!(node.world(false), node.up);
        assert_eq!(node.world(true), node.down);
        assert_close(node.down, press * draws[node.slot].world);
    }
}

#[test]
fn the_device_roots_turn_carries_the_press_direction() {
    let model = keyboard(Some(Value::from(TRAVEL)));
    let root = Mat4::from_rotation_z(-FRAC_PI_2);
    let placed = Placed {
        root,
        carried: None,
    };
    let draws = draw_nodes(&[&model], &[placed]);
    let keys = KeyNodes::build(&[&model], &draws);
    // Turned back by the root, the body's −Y is the world's −Y again.
    let press = Mat4::from_translation(Vec3::NEG_Y * TRAVEL as f32);
    let key = keys.nodes()[0];
    assert_close(key.down, press * draws[key.slot].world);
}

#[test]
fn a_key_on_the_root_goes_down_the_worlds_minus_y() {
    let mut model = keyboard(Some(Value::from(TRAVEL)));
    model.nodes[1].parent = None;
    model.roots.push(1);
    let draws = placed_draws(&model);
    let keys = KeyNodes::build(&[&model], &draws);
    let press = Mat4::from_translation(Vec3::NEG_Y * TRAVEL as f32);
    let key = keys.nodes()[0];
    assert_close(key.down, press * draws[key.slot].world);
}

#[test]
fn a_key_without_a_positive_finite_travel_does_not_move() {
    for travel in [
        None,
        Some(Value::from(0.0)),
        Some(Value::from(-TRAVEL)),
        Some(Value::from(PAST_F32)),
        Some(Value::from("4 mm")),
    ] {
        let model = keyboard(travel.clone());
        let keys = KeyNodes::build(&[&model], &placed_draws(&model));
        assert_eq!(keys.nodes(), [], "travel {travel:?}");
    }
}

#[test]
fn a_key_off_the_matrix_does_not_move() {
    let mut model = keyboard(Some(Value::from(TRAVEL)));
    model.nodes[1]
        .extras
        .insert("matrix_row".to_string(), Value::from(7));
    let keys = KeyNodes::build(&[&model], &placed_draws(&model));
    assert_eq!(keys.nodes(), []);
}

#[test]
fn only_the_nodes_whose_key_changed_are_listed() {
    let mut model = keyboard(Some(Value::from(TRAVEL)));
    make_key(&mut model.nodes[3], SHIFT, Some(Value::from(TRAVEL)));
    let keys = KeyNodes::build(&[&model], &placed_draws(&model));
    let changed = |from, to| -> Vec<(usize, bool)> {
        let changed = keys.changed(from, to);
        changed.map(|(node, down)| (node.slot, down)).collect()
    };
    let none = KeyMatrix::default();
    let shift = KeyMatrix::new([0, 0, 0, 0, 0, 0, 0b1000_0000]);
    assert_eq!(
        changed(none, A_AND_SHIFT),
        [(0, true), (1, true), (2, true)]
    );
    assert_eq!(changed(A_AND_SHIFT, shift), [(0, false), (1, false)]);
    assert_eq!(changed(shift, shift), []);
    assert_eq!(changed(shift, none), [(2, false)]);
}
