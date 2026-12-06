//! A hand-built Deluxe Joystick for the joystick tests: the stick's
//! pivot over a grip mesh, the fire button's slide over its cap, and a
//! case mesh that never moves.

use glam::Vec3;
use serde_json::{Value, json};

use super::joystick::{FIRE_BUTTON_NODE, STICK_NODE, TILT_X_EXTRA, TILT_Y_EXTRA};
use super::model::Model;
use super::test_scene::{mesh_node, node, unit_mesh};

/// Where the pivot sits on the joystick.
pub const PIVOT_AT: Vec3 = Vec3::new(0.01, 0.06, 0.01);
/// How far above the pivot the grip's mesh sits.
pub const GRIP_RISE: f32 = 0.05;
/// Where the fire button's slide sits.
pub const BUTTON_AT: Vec3 = Vec3::new(-0.04, 0.04, 0.03);
/// The asset's limits: 18° each way about both axes.
pub const TILT_DEG: f64 = 18.0;
/// The asset's button travel, in meters (2.5 mm).
pub const TRAVEL_M: f64 = 0.0025;
/// The slots [`joystick`] gives its meshes, in node order.
pub const GRIP_SLOT: usize = 0;
pub const BUTTON_SLOT: usize = 1;
pub const CASE_SLOT: usize = 2;

/// A joystick: the stick's pivot with a grip mesh above it, the fire
/// button's slide with its cap, and a case mesh. `stick` and `button`
/// are the pivot's and the slide's extras.
pub fn joystick(stick: &[(&str, Value)], button: &[(&str, Value)]) -> Model {
    let mut pivot = node(STICK_NODE, Some(0), PIVOT_AT);
    for (key, value) in stick {
        pivot.extras.insert((*key).to_string(), value.clone());
    }
    let mut slide = node(FIRE_BUTTON_NODE, Some(0), BUTTON_AT);
    for (key, value) in button {
        slide.extras.insert((*key).to_string(), value.clone());
    }
    Model {
        nodes: vec![
            node("Tandy Deluxe Joystick | move assembly", None, Vec3::ZERO),
            pivot,
            mesh_node("Stick | grip top", Some(1), Vec3::Y * GRIP_RISE, 0),
            slide,
            mesh_node("Fire | red button", Some(3), Vec3::ZERO, 0),
            mesh_node("Case | upper cover", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        ..Model::default()
    }
}

/// The asset's extras, after the loader's millimeter conversion.
pub fn asset_joystick() -> Model {
    joystick(
        &[
            (TILT_X_EXTRA, json!(TILT_DEG)),
            (TILT_Y_EXTRA, json!(TILT_DEG)),
        ],
        &[("pressed_travel_m", json!(TRAVEL_M))],
    )
}
