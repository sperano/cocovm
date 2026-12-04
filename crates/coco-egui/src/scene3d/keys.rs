//! The keyboard keys moving with the emulated matrix. At upload the
//! renderer finds every draw node under a `key_<NAME>` node
//! ([`KeyNodes::build`]) and works out where it is drawn with the key up
//! and down: down is the key node moved by its `travel_m` extra along its
//! parent's −Y, the glTF form of the assets' Blender `location.z -=
//! travel_m` (`trs80-coco2/render_keys.py`). Each prepare, the nodes whose
//! key changed between the [`KeyMatrix`] drawn and the one asked for get
//! their transform rewritten.

use coco_core::keyboard::{COLS, Pos, ROWS};
use glam::{Mat4, Vec3};
use serde_json::Value;

use super::layout::DrawNode;
use super::model::Model;
use super::pick::Part;

/// The extra holding how far a key goes down when pressed, in meters.
pub const TRAVEL_EXTRA: &str = "travel_m";

/// Which keys the emulated matrix holds down: bit `c` of row `r` for key
/// `(r, c)`, as [`coco_core::keyboard::Keyboard::rows`] gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyMatrix([u8; ROWS]);

impl KeyMatrix {
    pub const fn new(rows: [u8; ROWS]) -> Self {
        KeyMatrix(rows)
    }

    /// Whether key `pos` is down; a position off the matrix never is.
    pub fn is_down(&self, (row, col): Pos) -> bool {
        usize::from(col) < COLS
            && self
                .0
                .get(usize::from(row))
                .is_some_and(|bits| bits & (1 << col) != 0)
    }
}

/// One draw node of a key, with its world transform either way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyNode {
    pub pos: Pos,
    /// The node's slot in the renderer's node buffer.
    pub slot: usize,
    pub up: Mat4,
    pub down: Mat4,
}

impl KeyNode {
    /// The world transform for the key `down` or not.
    pub fn world(&self, down: bool) -> Mat4 {
        if down { self.down } else { self.up }
    }
}

/// Every draw node of a scene that a key moves.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KeyNodes {
    nodes: Vec<KeyNode>,
}

impl KeyNodes {
    /// The nodes of `draws` (the [`super::layout::draw_nodes`] of
    /// `models`, in slot order) under a key. A key without a positive,
    /// finite `travel_m` does not move, so it has none.
    pub fn build(models: &[&Model], draws: &[DrawNode]) -> Self {
        let nodes = draws
            .iter()
            .enumerate()
            .filter_map(|(slot, draw)| key_node(models[draw.model], draw, slot))
            .collect();
        KeyNodes { nodes }
    }

    /// The nodes whose key is down in one of `from` and `to` but not in
    /// the other, with whether it is down in `to`.
    pub fn changed(
        &self,
        from: KeyMatrix,
        to: KeyMatrix,
    ) -> impl Iterator<Item = (&KeyNode, bool)> + '_ {
        self.nodes.iter().filter_map(move |node| {
            let down = to.is_down(node.pos);
            (from.is_down(node.pos) != down).then_some((node, down))
        })
    }

    #[cfg(test)]
    pub fn nodes(&self) -> &[KeyNode] {
        &self.nodes
    }
}

/// `draw` as a [`KeyNode`] at `slot`, when it lies under a key that moves.
fn key_node(model: &Model, draw: &DrawNode, slot: usize) -> Option<KeyNode> {
    let (key, Part::Key(pos)) = Part::owner(model, draw.node)? else {
        return None;
    };
    let travel = model.nodes[key]
        .extras
        .get(TRAVEL_EXTRA)
        .and_then(Value::as_f64)
        // Checked after the narrowing: a finite f64 past `f32::MAX` turns
        // infinite.
        .map(|travel| travel as f32)
        .filter(|travel| travel.is_finite() && *travel > 0.0)?;
    let parent = model.nodes[key]
        .parent
        .map_or(Mat4::IDENTITY, |parent| model.world(parent));
    // A move in the key's parent space is the same move of everything
    // under the key; in world space it goes through the device root
    // too (a carried offset is a translation, so it changes nothing).
    let offset = (draw.root * parent).transform_vector3(Vec3::NEG_Y * travel);
    Some(KeyNode {
        pos,
        slot,
        up: draw.world,
        down: Mat4::from_translation(offset) * draw.world,
    })
}

#[cfg(test)]
#[path = "keys_test.rs"]
mod tests;

#[cfg(test)]
#[path = "keys_installed_test.rs"]
mod installed_tests;
