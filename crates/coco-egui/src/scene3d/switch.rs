//! The computer's power switch moving with the machine's power. The
//! asset models the switch off; its node's extras give how far it moves
//! to on, in the assets' vocabulary for moving parts (a named node with
//! its pivot at the hinge or slide origin): `on_travel_mm`, a slide along
//! the node's Blender local −Z (as the CCR-81 counter reset's
//! `pressed_travel_mm`), and `on_rotation_x_deg`, a turn about its local
//! X (as the hinges' `pressed_rotation_x_deg`). Either or both; a switch
//! with neither does not move. At upload the renderer works out where
//! each draw node under the switch is drawn either way
//! ([`SwitchNodes::build`]); a prepare whose power differs from the one
//! drawn rewrites their transforms.

use glam::{Mat4, Vec3};
use serde_json::{Map, Value};

use super::blender::{M_SUFFIX, local_axis};
use super::layout::DrawNode;
use super::model::Model;
use super::pick::Part;

/// Stem of the extra holding how far the switch slides to on; the
/// modeler writes it in millimeters (`on_travel_mm`), the loader turns it
/// into meters (`blender::convert_extras`).
pub const TRAVEL_STEM: &str = "on_travel";
/// The extra holding how far the switch turns about its local X to on,
/// in degrees.
pub const ROTATION_EXTRA: &str = "on_rotation_x_deg";
/// The Blender local axis the switch slides along to on.
const TRAVEL_AXIS: Vec3 = Vec3::NEG_Z;
/// The Blender local axis the switch turns about to on.
const ROTATION_AXIS: Vec3 = Vec3::X;

/// One draw node of the switch, with its world transform either way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwitchNode {
    /// The node's slot in the renderer's node buffer.
    pub slot: usize,
    pub off: Mat4,
    pub on: Mat4,
}

impl SwitchNode {
    /// The world transform for the switch `on` or off.
    pub fn world(&self, on: bool) -> Mat4 {
        if on { self.on } else { self.off }
    }
}

/// Every draw node of a scene that the power switch moves.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SwitchNodes {
    nodes: Vec<SwitchNode>,
}

impl SwitchNodes {
    /// The nodes of `draws` (the [`super::layout::draw_nodes`] of
    /// `models`, in slot order) under a power switch that moves.
    pub fn build(models: &[&Model], draws: &[DrawNode]) -> Self {
        let nodes = draws
            .iter()
            .enumerate()
            .filter_map(|(slot, draw)| switch_node(models[draw.model], draw, slot))
            .collect();
        SwitchNodes { nodes }
    }

    /// Every node the switch moves.
    pub fn iter(&self) -> impl Iterator<Item = &SwitchNode> + '_ {
        self.nodes.iter()
    }
}

/// `draw` as a [`SwitchNode`] at `slot`, when it lies under a power
/// switch that moves.
fn switch_node(model: &Model, draw: &DrawNode, slot: usize) -> Option<SwitchNode> {
    let (switch, Part::PowerSwitch) = Part::owner(model, draw.node)? else {
        return None;
    };
    let motion = on_motion(&model.nodes[switch].extras)?;
    // The motion is in the switch's own frame: the same move of
    // everything under it, conjugated into world space.
    let frame = draw.root * model.world(switch);
    Some(SwitchNode {
        slot,
        off: draw.world,
        on: frame * motion * frame.inverse() * draw.world,
    })
}

/// The switch's move from off to on in its own glTF frame: the turn
/// about its pivot, then the slide; `None` when its extras move it
/// nowhere, or one of them is not a finite number.
fn on_motion(extras: &Map<String, Value>) -> Option<Mat4> {
    let travel = finite(extras, &format!("{TRAVEL_STEM}{M_SUFFIX}"))?;
    let degrees = finite(extras, ROTATION_EXTRA)?;
    if travel == 0.0 && degrees == 0.0 {
        return None;
    }
    let slide = Mat4::from_translation(local_axis(TRAVEL_AXIS) * travel);
    let turn = Mat4::from_axis_angle(local_axis(ROTATION_AXIS), degrees.to_radians());
    Some(slide * turn)
}

/// The f32 extra `key`, 0 when absent; `None` when it is there but not a
/// number that stays finite as an f32.
pub(super) fn finite(extras: &Map<String, Value>, key: &str) -> Option<f32> {
    let Some(value) = extras.get(key) else {
        return Some(0.0);
    };
    // Checked after the narrowing: a finite f64 past `f32::MAX` turns
    // infinite.
    let value = value.as_f64()? as f32;
    value.is_finite().then_some(value)
}

#[cfg(test)]
#[path = "switch_test.rs"]
mod tests;
