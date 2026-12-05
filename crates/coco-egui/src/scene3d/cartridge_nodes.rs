//! The ROM pak in the computer's own slot, on the GPU side: at upload the
//! renderer records each of its draw nodes' seated transform and how far,
//! and which way, it slides out ([`CartridgeNodes::build`]); a prepare
//! whose [`Pose`] differs from the one drawn rewrites their transforms. A
//! hidden cartridge's nodes get a zero transform, which collapses every
//! triangle to a point, so nothing of it is rasterized. The slot's mouth
//! has no mesh to click, so the build also works out a box over it for the
//! picking.

use glam::{Mat4, Vec3};

use super::cartridge::Pose;
use super::layout::{self, DrawNode};
use super::model::Model;
use super::{CARTRIDGE_EDGE_PORT, Role, SceneSpec};

/// How far beyond its insert depth the cartridge slides before it is
/// gone: its card edge clears the slot by this much.
pub const EJECT_CLEARANCE_M: f32 = 0.06;
/// How far the slot's click box reaches out of the socket's face…
pub const SLOT_REACH_M: f32 = 0.012;
/// …and back into the computer, past the slot's painted recess.
pub const SLOT_INSET_M: f32 = 0.003;

/// One draw node of the slot cartridge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CartridgeNode {
    /// The node's slot in the renderer's node buffer.
    pub slot: usize,
    /// Its world transform with the cartridge seated.
    pub seated: Mat4,
}

/// The draw nodes of the ROM pak seated in the computer's slot.
#[derive(Debug, Clone, PartialEq)]
pub struct CartridgeNodes {
    nodes: Vec<CartridgeNode>,
    /// The world move from seated to all the way out.
    travel: Vec3,
    /// Low and high corners of the click box over the slot's mouth.
    slot_box: (Vec3, Vec3),
}

impl CartridgeNodes {
    /// The slot cartridge's nodes among `draws` (the
    /// [`super::layout::draw_nodes`] of `models`, laid out as `spec`, in
    /// slot order); `None` when no ROM pak sits in the computer's slot
    /// (none at all, or one in a Multi-Pak) or it draws nothing.
    pub fn build(spec: &SceneSpec, models: &[&Model], draws: &[DrawNode]) -> Option<Self> {
        if !spec.slot_cartridge() {
            return None;
        }
        let device = spec
            .devices
            .iter()
            .position(|device| device.role == Role::Cartridge)?;
        let model = models[device];
        let port = model.port(CARTRIDGE_EDGE_PORT)?;
        let own: Vec<DrawNode> = draws
            .iter()
            .filter(|draw| draw.model == device)
            .copied()
            .collect();
        let plug = own.first()?.root * model.world(port);
        let depth = layout::insert_depth(model, port);
        // A plug's out axis points the way it goes in.
        let leaving = -layout::out_of(plug);
        let face = plug.transform_point3(Vec3::ZERO) + leaving * depth;
        let bounds = layout::scene_bounds(models, &own)?;
        let nodes = draws
            .iter()
            .enumerate()
            .filter(|(_, draw)| draw.model == device)
            .map(|(slot, draw)| CartridgeNode {
                slot,
                seated: draw.world,
            })
            .collect();
        Some(CartridgeNodes {
            nodes,
            travel: leaving * (depth + EJECT_CLEARANCE_M),
            slot_box: slot_box(bounds, face, leaving),
        })
    }

    /// Every node of the cartridge.
    pub fn iter(&self) -> impl Iterator<Item = &CartridgeNode> + '_ {
        self.nodes.iter()
    }

    /// The node-buffer slots of the cartridge's nodes.
    pub fn slots(&self) -> Vec<usize> {
        self.nodes.iter().map(|node| node.slot).collect()
    }

    /// The click box over the slot's mouth.
    pub fn slot_box(&self) -> (Vec3, Vec3) {
        self.slot_box
    }

    /// The world move from seated to all the way out.
    #[cfg(test)]
    pub fn travel(&self) -> Vec3 {
        self.travel
    }

    /// `node`'s world transform with the cartridge at `pose`.
    pub fn world(&self, node: &CartridgeNode, pose: Pose) -> Mat4 {
        match pose {
            Pose::Hidden => Mat4::ZERO,
            Pose::Out(fraction) => Mat4::from_translation(self.travel * fraction) * node.seated,
        }
    }
}

/// The seated cartridge's box `bounds` cut down, along the axis nearest
/// its way out `leaving`, to a slab from [`SLOT_INSET_M`] inside the
/// socket's `face` to [`SLOT_REACH_M`] out of it: the slot's mouth, the
/// cartridge's size across.
fn slot_box((low, high): (Vec3, Vec3), face: Vec3, leaving: Vec3) -> (Vec3, Vec3) {
    let axis = leaving.abs().max_position();
    let sign = leaving[axis].signum();
    let inner = face[axis] - sign * SLOT_INSET_M;
    let outer = face[axis] + sign * SLOT_REACH_M;
    let (mut low, mut high) = (low, high);
    low[axis] = inner.min(outer);
    high[axis] = inner.max(outer);
    (low, high)
}

#[cfg(test)]
#[path = "cartridge_nodes_test.rs"]
mod tests;
