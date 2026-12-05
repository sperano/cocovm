use coco_core::joystick::{LEFT, POT_CENTER, POT_MAX, RIGHT};
use glam::{Mat4, Vec3};
use serde_json::json;

use super::*;
use crate::scene3d::layout::DrawNode;
use crate::scene3d::test_joystick::{
    BUTTON_SLOT, CASE_SLOT, GRIP_RISE, GRIP_SLOT, PIVOT_AT, TILT_DEG, TRAVEL_M, asset_joystick,
    joystick,
};
use crate::scene3d::test_scene::{mesh_node, modeled_draws, node, unit_mesh};
use crate::scene3d::{Asset, Device, FloorSpot, Placement};

/// Where the device stands in the world.
const ROOT_AT: Vec3 = Vec3::new(-0.18, 0.0, 0.4);
/// A finite f64 that turns infinite as an f32.
const PAST_F32: f64 = 1e39;
const EPS: f32 = 1e-5;

fn spec_with(roles: &[Role]) -> SceneSpec {
    let devices = roles.iter().map(|&role| Device {
        role,
        asset: Asset::DeluxeJoystick,
        placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
    });
    SceneSpec {
        devices: devices.collect(),
        mounts: Vec::new(),
    }
}

/// `model`'s meshes drawn as device `device`, standing at [`ROOT_AT`].
fn draws_of(model: &Model, device: usize) -> Vec<DrawNode> {
    let root = Mat4::from_translation(ROOT_AT);
    modeled_draws(model)
        .into_iter()
        .map(|draw| DrawNode {
            model: device,
            world: root * draw.world,
            root,
            ..draw
        })
        .collect()
}

/// [`JoystickNodes::build`] of one `model` on `side`'s port.
fn build_one(model: &Model, side: Side) -> JoystickNodes {
    let spec = spec_with(&[Role::Joystick(side)]);
    JoystickNodes::build(&spec, &[model], &draws_of(model, 0))
}

/// Where the grip's origin goes for `pots`, in world space.
fn grip_at(nodes: &JoystickNodes, pots: [u16; 2]) -> Vec3 {
    let [stick] = nodes.sticks() else {
        panic!("one stick node: {:?}", nodes.sticks())
    };
    stick.world(pots).w_axis.truncate()
}

#[test]
fn deflection_spans_minus_one_to_one_with_the_center_at_zero() {
    assert_eq!(deflection(0), -1.0);
    assert_eq!(deflection(POT_CENTER), 0.0);
    assert_eq!(deflection(POT_MAX), 1.0);
    assert_eq!(deflection(u16::MAX), 1.0, "past the end counts as the end");
    assert_eq!(deflection(POT_CENTER / 2), -0.5);
}

#[test]
fn the_states_default_to_centered_sticks_and_buttons_up() {
    let states = JoystickStates::default();
    assert_eq!(states, JoystickStates::CENTERED);
    assert_eq!(states.pots, [[POT_CENTER; 2]; PORTS]);
    assert_eq!(states.fire, [false; PORTS]);
}

#[test]
fn each_side_plugs_into_its_core_port() {
    assert_eq!(port(Side::Left), LEFT);
    assert_eq!(port(Side::Right), RIGHT);
}

#[test]
fn a_centered_stick_stays_where_it_is_modeled() {
    let nodes = build_one(&asset_joystick(), Side::Left);
    let rest = ROOT_AT + PIVOT_AT + Vec3::Y * GRIP_RISE;
    assert!(grip_at(&nodes, [POT_CENTER; 2]).abs_diff_eq(rest, EPS));
}

#[test]
fn right_tilts_the_grip_right_and_down_tilts_it_toward_the_player() {
    let nodes = build_one(&asset_joystick(), Side::Left);
    let pivot = ROOT_AT + PIVOT_AT;
    let tilt = (TILT_DEG as f32).to_radians();
    let sideways = Vec3::new(tilt.sin(), tilt.cos(), 0.0) * GRIP_RISE;
    let toward = Vec3::new(0.0, tilt.cos(), tilt.sin()) * GRIP_RISE;
    let cases = [
        ([POT_MAX, POT_CENTER], pivot + sideways, "right"),
        (
            [0, POT_CENTER],
            pivot + sideways * Vec3::new(-1.0, 1.0, 1.0),
            "left",
        ),
        (
            [POT_CENTER, POT_MAX],
            pivot + toward,
            "down: toward the player, +Z",
        ),
        (
            [POT_CENTER, 0],
            pivot + toward * Vec3::new(1.0, 1.0, -1.0),
            "up",
        ),
    ];
    for (pots, expected, what) in cases {
        let at = grip_at(&nodes, pots);
        assert!(at.abs_diff_eq(expected, EPS), "{what}: {at} != {expected}");
    }
}

#[test]
fn a_diagonal_tilts_toward_the_player_after_turning_right() {
    let nodes = build_one(&asset_joystick(), Side::Left);
    let pivot = ROOT_AT + PIVOT_AT;
    let (sin, cos) = (TILT_DEG as f32).to_radians().sin_cos();
    // Right first turns the grip to (sin, cos, 0); down then turns that
    // about X, toward the player at +Z.
    let expected = pivot + Vec3::new(sin, cos * cos, cos * sin) * GRIP_RISE;
    let at = grip_at(&nodes, [POT_MAX, POT_MAX]);
    assert!(at.abs_diff_eq(expected, EPS), "{at} != {expected}");
}

#[test]
fn the_button_goes_down_its_travel_and_back_up() {
    let nodes = build_one(&asset_joystick(), Side::Right);
    let [button] = nodes.buttons() else {
        panic!("one button node: {:?}", nodes.buttons())
    };
    assert_eq!(button.port, RIGHT);
    assert_eq!(button.slot, BUTTON_SLOT);
    // Blender local −Z is glTF −Y: straight down for an upright slide.
    let moved = button.world(true).w_axis - button.world(false).w_axis;
    let expected = Vec3::NEG_Y * TRAVEL_M as f32;
    assert!(moved.truncate().abs_diff_eq(expected, EPS), "{moved}");
    assert_eq!(button.world(false), button.up);
}

#[test]
fn only_the_stick_and_button_meshes_are_found() {
    let nodes = build_one(&asset_joystick(), Side::Left);
    let sticks: Vec<(usize, usize)> = nodes.sticks().iter().map(|s| (s.port, s.slot)).collect();
    assert_eq!(sticks, [(LEFT, GRIP_SLOT)]);
    let buttons: Vec<usize> = nodes.buttons().iter().map(|b| b.slot).collect();
    assert_eq!(buttons, [BUTTON_SLOT]);
    let found = |slot| sticks.iter().any(|s| s.1 == slot) || buttons.contains(&slot);
    assert!(!found(CASE_SLOT), "the case does not move");
}

#[test]
fn other_devices_are_not_joysticks() {
    let model = asset_joystick();
    let spec = SceneSpec {
        devices: vec![Device {
            role: Role::Computer,
            asset: Asset::CoCo3,
            placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
        }],
        mounts: Vec::new(),
    };
    let nodes = JoystickNodes::build(&spec, &[&model], &draws_of(&model, 0));
    assert_eq!(nodes, JoystickNodes::default());
}

#[test]
fn each_joystick_follows_its_own_port() {
    let model = asset_joystick();
    let spec = spec_with(&[Role::Joystick(Side::Left), Role::Joystick(Side::Right)]);
    let mut draws = draws_of(&model, 0);
    let second: Vec<DrawNode> = draws_of(&model, 1);
    draws.extend(second);
    let nodes = JoystickNodes::build(&spec, &[&model, &model], &draws);
    let mut to = JoystickStates::CENTERED;
    to.pots[RIGHT] = [POT_MAX, POT_CENTER];
    let changed: Vec<(usize, bool)> = nodes
        .changed(JoystickStates::CENTERED, to)
        .map(|(slot, _, turns)| (slot, turns))
        .collect();
    let right_grip = draws.len() / 2 + GRIP_SLOT;
    assert_eq!(changed, [(right_grip, true)], "only the right port's stick");
    let mut fire = JoystickStates::CENTERED;
    fire.fire[LEFT] = true;
    let pressed: Vec<(usize, Mat4, bool)> = nodes.changed(JoystickStates::CENTERED, fire).collect();
    let [(slot, world, turns)] = pressed[..] else {
        panic!("only the left button: {pressed:?}")
    };
    assert_eq!((slot, turns), (BUTTON_SLOT, false));
    assert_eq!(world, nodes.buttons()[0].down);
}

#[test]
fn nothing_changes_between_equal_states() {
    let nodes = build_one(&asset_joystick(), Side::Left);
    let mut states = JoystickStates::CENTERED;
    states.pots[LEFT] = [0, POT_MAX];
    states.fire[LEFT] = true;
    assert_eq!(nodes.changed(states, states).count(), 0);
}

#[test]
fn a_stick_without_both_limits_tilts_only_on_the_one_it_has() {
    let model = joystick(&[(TILT_Y_EXTRA, json!(TILT_DEG))], &[]);
    let nodes = build_one(&model, Side::Left);
    let rest = grip_at(&nodes, [POT_CENTER; 2]);
    assert_eq!(grip_at(&nodes, [POT_CENTER, POT_MAX]), rest, "no X limit");
    assert_ne!(grip_at(&nodes, [POT_MAX, POT_CENTER]), rest);
}

#[test]
fn a_part_with_no_usable_motion_does_not_move() {
    let cases = [
        ("no extras", joystick(&[], &[])),
        (
            "zero",
            joystick(
                &[(TILT_X_EXTRA, json!(0.0)), (TILT_Y_EXTRA, json!(0))],
                &[("pressed_travel_m", json!(0.0))],
            ),
        ),
        (
            "negative",
            joystick(&[], &[("pressed_travel_m", json!(-TRAVEL_M))]),
        ),
        (
            "not a number",
            joystick(
                &[(TILT_X_EXTRA, json!("18")), (TILT_Y_EXTRA, json!(TILT_DEG))],
                &[("pressed_travel_m", json!("2.5"))],
            ),
        ),
        (
            "infinite as an f32",
            joystick(
                &[(TILT_X_EXTRA, json!(PAST_F32))],
                &[("pressed_travel_m", json!(PAST_F32))],
            ),
        ),
    ];
    for (what, model) in cases {
        assert_eq!(
            build_one(&model, Side::Left),
            JoystickNodes::default(),
            "{what}"
        );
    }
}

#[test]
fn a_joystick_without_the_named_nodes_has_nothing_to_move() {
    let model = Model {
        nodes: vec![
            node("Tandy Deluxe Joystick | move assembly", None, Vec3::ZERO),
            mesh_node("Case | upper cover", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        ..Model::default()
    };
    assert_eq!(build_one(&model, Side::Left), JoystickNodes::default());
}
