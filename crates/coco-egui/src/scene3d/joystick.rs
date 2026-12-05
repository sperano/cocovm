//! The Deluxe Joysticks following the emulated ports: each stick tilts
//! as far as its port's pots read, and its fire button goes down while
//! the port's first button is held. The asset (`tandy-deluxe-joystick`
//! in cocovm-3d-assets) models the stick centered and the button up.
//! The stick's meshes hang under [`STICK_NODE`], whose `tilt_x_degrees`
//! and `tilt_y_degrees` extras give the most it turns about its Blender
//! local X and Y; the button's under [`FIRE_BUTTON_NODE`], whose
//! `pressed_travel_mm` extra gives how far it slides along its local −Z.
//! At upload the renderer finds both under each joystick
//! ([`JoystickNodes::build`]); a prepare whose [`JoystickStates`] differ
//! from those drawn rewrites only the nodes of the ports that changed.

use coco_core::joystick::{AXIS_X, AXIS_Y, LEFT, POT_CENTER, POT_MAX, RIGHT};
use glam::{Mat4, Vec3};
use serde_json::{Map, Value};

use super::blender::{M_SUFFIX, local_axis};
use super::layout::{DrawNode, is_under};
use super::model::Model;
use super::switch::finite;
use super::{Role, SceneSpec, Side};

/// The joystick ports, as `coco_core::joystick` numbers them.
pub const PORTS: usize = 2;
/// The pivot every mesh of the stick hangs under.
pub const STICK_NODE: &str = "Joystick | tilt around local X and Y";
/// The slide every mesh of the fire button hangs under.
pub const FIRE_BUTTON_NODE: &str = "Fire button | press local -Z";
/// The pivot's extra holding the most the stick turns about its local X,
/// in degrees: toward the player and away.
pub const TILT_X_EXTRA: &str = "tilt_x_degrees";
/// The pivot's extra holding the most the stick turns about its local Y,
/// in degrees: right and left.
pub const TILT_Y_EXTRA: &str = "tilt_y_degrees";
/// Stem of the button's extra holding how far it goes down; the modeler
/// writes it in millimeters, the loader turns it into meters
/// (`blender::convert_extras`).
pub const PRESS_TRAVEL_STEM: &str = "pressed_travel";
/// The port's button the Deluxe Joystick's one fire button drives.
pub const FIRE_BUTTON: usize = 0;
/// The Blender local axis the button slides along when pressed.
const PRESS_AXIS: Vec3 = Vec3::NEG_Z;

/// What the machine's joystick ports read, indexed by port as
/// `coco_core::joystick` numbers them ([`RIGHT`], [`LEFT`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JoystickStates {
    /// Each port's pots, `[AXIS_X, AXIS_Y]`, 0 to `POT_MAX`: 0 is left or
    /// up, the far end right or down.
    pub pots: [[u16; 2]; PORTS],
    /// Whether each port's [`FIRE_BUTTON`] is held.
    pub fire: [bool; PORTS],
}

impl JoystickStates {
    /// Both sticks centered and their buttons up: the modeled pose.
    pub const CENTERED: Self = JoystickStates {
        pots: [[POT_CENTER; 2]; PORTS],
        fire: [false; PORTS],
    };
}

impl Default for JoystickStates {
    fn default() -> Self {
        Self::CENTERED
    }
}

/// The `coco_core::joystick` port a joystick on `side` plugs into.
pub const fn port(side: Side) -> usize {
    match side {
        Side::Left => LEFT,
        Side::Right => RIGHT,
    }
}

/// How far a pot reading `pot` puts the stick off center: −1 at 0 (left
/// or up), 0 at `POT_CENTER`, 1 at `POT_MAX` (right or down); a reading
/// past `POT_MAX` counts as `POT_MAX`.
pub fn deflection(pot: u16) -> f32 {
    let pot = pot.min(POT_MAX);
    if pot >= POT_CENTER {
        f32::from(pot - POT_CENTER) / f32::from(POT_MAX - POT_CENTER)
    } else {
        -f32::from(POT_CENTER - pot) / f32::from(POT_CENTER)
    }
}

/// The stick's turn in the pivot's own glTF frame for `pots`, within
/// `max` (the most it turns about its Blender local X and Y, in radians).
/// Right turns its top toward Blender +X (a positive turn about +Y);
/// down, toward the player at Blender −Y (a positive turn about +X).
pub fn tilt(pots: [u16; 2], max: [f32; 2]) -> Mat4 {
    let about_x = deflection(pots[AXIS_Y]) * max[0];
    let about_y = deflection(pots[AXIS_X]) * max[1];
    let toward = Mat4::from_axis_angle(local_axis(Vec3::X), about_x);
    let sideways = Mat4::from_axis_angle(local_axis(Vec3::Y), about_y);
    toward * sideways
}

/// One draw node of a stick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickNode {
    pub port: usize,
    /// The node's slot in the renderer's node buffer.
    pub slot: usize,
    /// Its world transform with the stick centered.
    rest: Mat4,
    /// The pivot's world frame.
    pivot: Mat4,
    /// The most the stick turns about the pivot's X and Y, in radians.
    max: [f32; 2],
}

impl StickNode {
    /// The world transform with the port's pots at `pots`.
    pub fn world(&self, pots: [u16; 2]) -> Mat4 {
        self.pivot * tilt(pots, self.max) * self.pivot.inverse() * self.rest
    }
}

/// One draw node of a fire button, with its world transform either way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonNode {
    pub port: usize,
    pub slot: usize,
    pub up: Mat4,
    pub down: Mat4,
}

impl ButtonNode {
    /// The world transform with the button `down` or up.
    pub fn world(&self, down: bool) -> Mat4 {
        if down { self.down } else { self.up }
    }
}

/// Every stick and button node of a scene's joysticks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JoystickNodes {
    sticks: Vec<StickNode>,
    buttons: Vec<ButtonNode>,
}

impl JoystickNodes {
    /// The nodes of `draws` (the [`super::layout::draw_nodes`] of
    /// `models`, in `spec`'s device order) under a joystick's stick that
    /// tilts or its button that goes down.
    pub fn build(spec: &SceneSpec, models: &[&Model], draws: &[DrawNode]) -> Self {
        let mut nodes = JoystickNodes::default();
        for (device_index, device) in spec.devices.iter().enumerate() {
            let Role::Joystick(side) = device.role else {
                continue;
            };
            let model = models[device_index];
            let stick = model.node(STICK_NODE);
            let button = model.node(FIRE_BUTTON_NODE);
            let max = stick.and_then(|pivot| tilt_limits(&model.nodes[pivot].extras));
            let travel = button.and_then(|slide| press_travel(&model.nodes[slide].extras));
            let own = draws
                .iter()
                .enumerate()
                .filter(|(_, draw)| draw.model == device_index);
            for (slot, draw) in own {
                let port = port(side);
                let frame = |node: usize| draw.root * model.world(node);
                if let (Some(pivot), Some(max)) = (stick, max)
                    && is_under(model, draw.node, pivot)
                {
                    nodes.sticks.push(StickNode {
                        port,
                        slot,
                        rest: draw.world,
                        pivot: frame(pivot),
                        max,
                    });
                }
                if let (Some(slide), Some(travel)) = (button, travel)
                    && is_under(model, draw.node, slide)
                {
                    let frame = frame(slide);
                    let press = Mat4::from_translation(local_axis(PRESS_AXIS) * travel);
                    nodes.buttons.push(ButtonNode {
                        port,
                        slot,
                        up: draw.world,
                        down: frame * press * frame.inverse() * draw.world,
                    });
                }
            }
        }
        nodes
    }

    /// The slots `to` draws otherwise than `from`, with their world
    /// transform in `to` and whether it turns (a stick: its normals
    /// change too) rather than slides.
    pub fn changed(
        &self,
        from: JoystickStates,
        to: JoystickStates,
    ) -> impl Iterator<Item = (usize, Mat4, bool)> + '_ {
        let sticks = self.sticks.iter();
        let sticks = sticks
            .filter(move |stick| from.pots[stick.port] != to.pots[stick.port])
            .map(move |stick| (stick.slot, stick.world(to.pots[stick.port]), true));
        let buttons = self.buttons.iter();
        let buttons = buttons
            .filter(move |button| from.fire[button.port] != to.fire[button.port])
            .map(move |button| (button.slot, button.world(to.fire[button.port]), false));
        sticks.chain(buttons)
    }

    /// Every stick node.
    #[cfg(test)]
    pub fn sticks(&self) -> &[StickNode] {
        &self.sticks
    }

    /// Every button node.
    #[cfg(test)]
    pub fn buttons(&self) -> &[ButtonNode] {
        &self.buttons
    }
}

/// The most the stick with pivot `extras` turns about its local X and Y,
/// in radians; an axis without its extra does not turn. `None` when
/// neither turns, or one is not a number that stays finite as an f32.
fn tilt_limits(extras: &Map<String, Value>) -> Option<[f32; 2]> {
    let x = finite(extras, TILT_X_EXTRA)?;
    let y = finite(extras, TILT_Y_EXTRA)?;
    (x != 0.0 || y != 0.0).then(|| [x.to_radians(), y.to_radians()])
}

/// How far the button with slide `extras` goes down, in meters; `None`
/// when it does not move, or its extra is not a finite number. A
/// negative travel counts as none: it would raise the button when
/// pressed.
fn press_travel(extras: &Map<String, Value>) -> Option<f32> {
    let travel = finite(extras, &format!("{PRESS_TRAVEL_STEM}{M_SUFFIX}"))?;
    (travel > 0.0).then_some(travel)
}

#[cfg(test)]
#[path = "joystick_test.rs"]
mod tests;

#[cfg(test)]
#[path = "joystick_installed_test.rs"]
mod installed_tests;
