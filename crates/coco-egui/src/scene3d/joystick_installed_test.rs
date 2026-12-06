//! The installed Deluxe Joystick model: its stick tilts right and toward
//! the player as its pots read right and down, and its fire button goes
//! straight down. Skips when the bundle is absent, as the other
//! installed-asset tests do.

use coco_core::joystick::{LEFT, POT_CENTER, POT_MAX};
use glam::{Mat4, Vec3};

use super::*;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::layout::{Placed, draw_nodes};
use crate::scene3d::model_loader::model_path;
use crate::scene3d::{
    ASSETS_DIR_ENV, Asset, Device, FloorSpot, Placement, Role, SceneSpec, Side, assets_root,
};

/// How far a grip mesh's origin must move at full tilt, in meters: the
/// grip stands tens of millimeters above the pivot and tilts 18°.
const MIN_TILT_MOVE_M: f32 = 0.005;
/// The asset's button travel (`pressed_travel_mm`, 2.5 mm), in meters.
const BUTTON_TRAVEL_M: f32 = 0.0025;
const EPS: f32 = 1e-5;

/// The joystick nodes of the installed joystick alone, on the left port,
/// at the origin.
fn installed_joystick() -> Option<JoystickNodes> {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    let path = model_path(&root, Asset::DeluxeJoystick);
    if !path.is_file() {
        return None;
    }
    let model = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let placed = [Placed {
        root: Mat4::IDENTITY,
        carried: None,
    }];
    let draws = draw_nodes(&[&model], &placed);
    let spec = SceneSpec {
        devices: vec![Device {
            role: Role::Joystick(Side::Left),
            asset: Asset::DeluxeJoystick,
            placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
        }],
        mounts: Vec::new(),
    };
    Some(JoystickNodes::build(&spec, &[&model], &draws))
}

#[test]
fn the_installed_stick_tilts_after_the_pots() {
    let Some(nodes) = installed_joystick() else {
        eprintln!("skipped: the Deluxe Joystick model is not installed");
        return;
    };
    assert!(!nodes.sticks().is_empty(), "the stick's meshes tilt");
    for stick in nodes.sticks() {
        assert_eq!(stick.port, LEFT);
        let rest = stick.world(JoystickStates::CENTERED.pots[LEFT]);
        assert!(
            rest.abs_diff_eq(stick.rest, EPS),
            "centered is the modeled pose"
        );
        let at = |pots: [u16; 2]| stick.world(pots).w_axis.truncate();
        let rest = at([POT_CENTER; 2]);
        let right = at([POT_MAX, POT_CENTER]) - rest;
        let down = at([POT_CENTER, POT_MAX]) - rest;
        assert!(
            right.x > MIN_TILT_MOVE_M,
            "slot {} right: {right}",
            stick.slot
        );
        assert!(down.z > MIN_TILT_MOVE_M, "slot {} down: {down}", stick.slot);
    }
}

#[test]
fn the_installed_fire_button_goes_straight_down() {
    let Some(nodes) = installed_joystick() else {
        eprintln!("skipped: the Deluxe Joystick model is not installed");
        return;
    };
    assert!(!nodes.buttons().is_empty(), "the button's meshes move");
    for button in nodes.buttons() {
        let moved = (button.down.w_axis - button.up.w_axis).truncate();
        let expected = Vec3::NEG_Y * BUTTON_TRAVEL_M;
        assert!(
            moved.abs_diff_eq(expected, EPS),
            "slot {}: {moved}",
            button.slot
        );
    }
}
