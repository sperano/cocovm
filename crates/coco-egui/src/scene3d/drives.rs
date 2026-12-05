//! The FD-502's drives following the emulated drives: each drive's door
//! swings open while the drive is empty and shut over a disk, and its
//! activity lens glows while the drive is selected with its motor on.
//! The asset names a drive's own parts `Drive <n> | <part>`
//! (`tandy-fd502/drive.py` in cocovm-3d-assets): the door under its
//! `Drive <n> | door hinge — rotate local X` empty, pivoting at the
//! hinge, and the lens `Drive <n> | red activity lens`. The asset models
//! the door shut; the hinge's `open_rotation_x_deg` extra gives the turn
//! about its local X that opens it, and a hinge without one turns
//! [`DEFAULT_OPEN_ROTATION_DEG`] (bundle v1 has none). At upload the
//! renderer finds every door and lens node ([`DriveNodes::build`]); a
//! prepare whose [`DrivePose`] differs from the one drawn rewrites only
//! what changed.

use glam::{Mat4, Vec3};
use serde_json::{Map, Value};

use super::blender::local_axis;
use super::layout::DrawNode;
use super::model::Model;

/// How many drives the scene follows: those the app's menus mount.
pub const DRIVES: usize = crate::UI_DRIVES;
/// What starts a drive's own node name, before the drive's number.
pub const DRIVE_PREFIX: &str = "Drive ";
/// What follows the drive's number in its own node names.
pub const DRIVE_SEPARATOR: &str = " | ";
/// What starts the part of a drive's door hinge name after
/// [`DRIVE_SEPARATOR`].
pub const DOOR_HINGE: &str = "door hinge";
/// What starts the part of a drive's activity lens name after
/// [`DRIVE_SEPARATOR`].
pub const ACTIVITY_LENS: &str = "red activity lens";
/// The hinge's extra holding how far the door turns about its local X
/// from shut to open, in degrees.
pub const OPEN_ROTATION_EXTRA: &str = "open_rotation_x_deg";
/// How far a door turns open when its hinge has no
/// [`OPEN_ROTATION_EXTRA`]: from the asset's shut pose, hanging 18° out
/// of the face below the hinge (`latch` in `tandy-fd502/drive.py`), to
/// straight out of it. Negative turns the free edge out of the face.
pub const DEFAULT_OPEN_ROTATION_DEG: f32 = -72.0;
/// The Blender local axis the door turns about.
const HINGE_AXIS: Vec3 = Vec3::X;

/// What the machine's drives hold and show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DriveStates {
    /// Whether each drive holds a disk.
    pub loaded: [bool; DRIVES],
    /// Whether each drive is selected with its motor on: its LED.
    pub lit: [bool; DRIVES],
}

/// How the renderer draws the drives.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DrivePose {
    /// How far each door is open: 0 shut (as modeled), 1 open.
    pub open: [f32; DRIVES],
    /// Whether each drive's lens glows.
    pub lit: [bool; DRIVES],
}

/// The drive `name` belongs to and the rest of the name, when it is one
/// of a drive's own nodes (`Drive <n> | <part>`) for a drive the scene
/// follows.
pub fn drive_node(name: &str) -> Option<(usize, &str)> {
    let rest = name.strip_prefix(DRIVE_PREFIX)?;
    let (number, part) = rest.split_once(DRIVE_SEPARATOR)?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let drive: usize = number.parse().ok()?;
    (drive < DRIVES).then_some((drive, part))
}

/// One draw node under a drive's door.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoorNode {
    pub drive: usize,
    /// The node's slot in the renderer's node buffer.
    pub slot: usize,
    /// Its world transform with the door shut.
    pub shut: Mat4,
    /// The hinge's world frame.
    hinge: Mat4,
    /// How far the door turns open about the hinge's X, in radians.
    open_angle: f32,
}

impl DoorNode {
    /// The world transform with the door `open` (0 shut, 1 open).
    pub fn world(&self, open: f32) -> Mat4 {
        let turn = Mat4::from_axis_angle(local_axis(HINGE_AXIS), self.open_angle * open);
        self.hinge * turn * self.hinge.inverse() * self.shut
    }
}

/// One draw node of a drive's activity lens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LensNode {
    pub drive: usize,
    pub slot: usize,
}

/// Every door and lens node of a scene's drives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DriveNodes {
    doors: Vec<DoorNode>,
    lenses: Vec<LensNode>,
}

impl DriveNodes {
    /// The nodes of `draws` (the [`super::layout::draw_nodes`] of
    /// `models`, in slot order) under a drive's door that turns, or its
    /// lens.
    pub fn build(models: &[&Model], draws: &[DrawNode]) -> Self {
        let mut nodes = DriveNodes::default();
        for (slot, draw) in draws.iter().enumerate() {
            let model = models[draw.model];
            if let Some(door) = door_node(model, draw, slot) {
                nodes.doors.push(door);
            }
            if let Some((_, drive)) = owner(model, draw.node, ACTIVITY_LENS) {
                nodes.lenses.push(LensNode { drive, slot });
            }
        }
        nodes
    }

    /// The door nodes whose drive's door `to` draws elsewhere than
    /// `from`, with how far open `to` draws it.
    pub fn doors_changed(
        &self,
        from: DrivePose,
        to: DrivePose,
    ) -> impl Iterator<Item = (&DoorNode, f32)> + '_ {
        let doors = self.doors.iter();
        doors
            .filter(move |door| from.open[door.drive] != to.open[door.drive])
            .map(move |door| (door, to.open[door.drive]))
    }

    /// The lens nodes whose drive `to` lights otherwise than `from`, with
    /// whether `to` lights it.
    pub fn lenses_changed(
        &self,
        from: DrivePose,
        to: DrivePose,
    ) -> impl Iterator<Item = (LensNode, bool)> + '_ {
        let lenses = self.lenses.iter();
        lenses
            .filter(move |lens| from.lit[lens.drive] != to.lit[lens.drive])
            .map(move |lens| (*lens, to.lit[lens.drive]))
    }

    /// Every door node.
    #[cfg(test)]
    pub fn doors(&self) -> &[DoorNode] {
        &self.doors
    }

    /// Every lens node.
    #[cfg(test)]
    pub fn lenses(&self) -> &[LensNode] {
        &self.lenses
    }
}

/// `draw` as a [`DoorNode`] at `slot`, when it lies under a drive's door
/// hinge whose door turns.
fn door_node(model: &Model, draw: &DrawNode, slot: usize) -> Option<DoorNode> {
    let (hinge, drive) = owner(model, draw.node, DOOR_HINGE)?;
    let degrees = open_degrees(&model.nodes[hinge].extras)?;
    Some(DoorNode {
        drive,
        slot,
        shut: draw.world,
        hinge: draw.root * model.world(hinge),
        open_angle: degrees.to_radians(),
    })
}

/// The first of `node` and its ancestors that is a drive's own node
/// whose part name starts with `part`, and that drive.
fn owner(model: &Model, node: usize, part: &str) -> Option<(usize, usize)> {
    let mut current = Some(node);
    while let Some(index) = current {
        let named = &model.nodes[index];
        if let Some((drive, rest)) = drive_node(&named.name)
            && rest.starts_with(part)
        {
            return Some((index, drive));
        }
        current = named.parent;
    }
    None
}

/// How far the hinge with `extras` turns its door open, in degrees:
/// [`DEFAULT_OPEN_ROTATION_DEG`] without [`OPEN_ROTATION_EXTRA`]; `None`
/// when that is 0, or not a number that stays finite as an f32.
fn open_degrees(extras: &Map<String, Value>) -> Option<f32> {
    let Some(value) = extras.get(OPEN_ROTATION_EXTRA) else {
        return Some(DEFAULT_OPEN_ROTATION_DEG);
    };
    // Checked after the narrowing: a finite f64 past `f32::MAX` turns
    // infinite.
    let degrees = value.as_f64()? as f32;
    (degrees.is_finite() && degrees != 0.0).then_some(degrees)
}

#[cfg(test)]
#[path = "drives_test.rs"]
mod tests;

#[cfg(test)]
#[path = "drives_installed_test.rs"]
mod installed_tests;
