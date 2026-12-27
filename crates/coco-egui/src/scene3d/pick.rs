//! Which part of the scene is under the pointer. At upload the renderer
//! copies every drawn triangle into world space, grouped by mesh node
//! with the node's box ([`PickScene::build`]); a pick casts the
//! pointer's ray, skips the nodes whose box it misses or meets beyond
//! the nearest hit so far, and tests the triangles of the rest. The
//! nearest surface wins, so a key behind the display stays hidden. Each
//! node knows the [`Part`] it belongs to, found by walking up from it to
//! the first node the asset contract names: a `key_<NAME>` with its
//! matrix extras, the computer's power switch, or one of an FD-502
//! drive's own nodes (`Drive <n> | …`, `drives.rs`). The ROM pak in the
//! computer's slot is a part as a whole device ([`PickScene::assign`]),
//! and so is a box over the slot's mouth ([`PickScene::add_box`]), which
//! has no mesh of its own to click. A drive door's nodes keep their
//! triangles shut, as modeled ([`PickScene::hinge_doors`]); a pick turns
//! the ray the other way about the hinge instead, so it meets the door
//! where it is drawn.

use coco_core::keyboard::{COLS, Pos, ROWS};
use glam::Vec3;
use serde_json::Value;

use super::cartridge_nodes::CartridgeNodes;
use super::drives::{DRIVES, DoorNode, DriveNodes, drive_node};
use super::layout::DrawNode;
use super::model::Model;

/// Prefix of a keyboard key node; the rest is the key's name.
pub const KEY_PREFIX: &str = "key_";
/// The CoCo 3's rear power switch (cocovm-3d-assets bundle v1,
/// `trs80_coco3_keys.glb`); the CoCo 2 model has none.
pub const POWER_SWITCH_NODE: &str = "Rear | power switch";

/// Something in the scene the user can hover and click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// A keyboard key, at its `matrix_row`/`matrix_col` extras.
    Key(Pos),
    /// The computer's power switch ([`POWER_SWITCH_NODE`]).
    PowerSwitch,
    /// The ROM pak in the computer's cartridge slot, or the slot itself.
    Cartridge,
    /// The front of the FD-502 drive with this number: its door, slot
    /// and LED ([`super::drives::drive_node`]).
    Drive(usize),
}

impl Part {
    /// The part `node` of `model` is, itself or through an ancestor.
    pub fn of(model: &Model, node: usize) -> Option<Part> {
        Part::owner(model, node).map(|(_, part)| part)
    }

    /// The node naming the part `node` of `model` is (`node` itself or an
    /// ancestor), and that part.
    pub fn owner(model: &Model, node: usize) -> Option<(usize, Part)> {
        let mut current = Some(node);
        while let Some(index) = current {
            if let Some(part) = own_part(model, index) {
                return Some((index, part));
            }
            current = model.nodes[index].parent;
        }
        None
    }
}

/// The part node `index` itself names, not counting its ancestors.
fn own_part(model: &Model, index: usize) -> Option<Part> {
    let node = &model.nodes[index];
    if node.name == POWER_SWITCH_NODE {
        return Some(Part::PowerSwitch);
    }
    if let Some((drive, _)) = drive_node(&node.name) {
        return Some(Part::Drive(drive));
    }
    if !node.name.starts_with(KEY_PREFIX) {
        return None;
    }
    let field = |name: &str| {
        let value = node.extras.get(name).and_then(Value::as_u64)?;
        u8::try_from(value).ok()
    };
    let (row, col) = field("matrix_row").zip(field("matrix_col"))?;
    (usize::from(row) < ROWS && usize::from(col) < COLS).then_some(Part::Key((row, col)))
}

/// One mesh node's triangles in world space.
#[derive(Debug, Clone, PartialEq)]
struct PickNode {
    /// The node's slot in the renderer's node buffer (its index among
    /// the draw nodes); `None` for a box that draws nothing.
    slot: Option<usize>,
    part: Option<Part>,
    /// The drive door it turns with, when it is under one.
    door: Option<DoorNode>,
    /// Low and high corners around `triangles`.
    bounds: (Vec3, Vec3),
    triangles: Vec<[Vec3; 3]>,
}

/// Every drawn triangle of a scene, for picking.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PickScene {
    nodes: Vec<PickNode>,
}

impl PickScene {
    /// The picking of `draws` (the [`super::layout::draw_nodes`] of
    /// `models`): the slot cartridge, when there is one, is a part, and
    /// so is its slot's mouth; a drive door's nodes turn with the door.
    pub fn for_scene(
        models: &[&Model],
        draws: &[DrawNode],
        cartridge: Option<&CartridgeNodes>,
        drives: &DriveNodes,
    ) -> PickScene {
        let mut pick = PickScene::build(models, draws);
        pick.hinge_doors(drives.doors());
        if let Some(cartridge) = cartridge {
            pick.assign(Part::Cartridge, &cartridge.slots());
            pick.add_box(Part::Cartridge, cartridge.slot_box());
        }
        pick
    }

    /// The triangles `draws` draw (the [`super::layout::draw_nodes`] of
    /// `models`), in world space. A primitive without indices is not
    /// drawn, so it is not picked either.
    pub fn build(models: &[&Model], draws: &[DrawNode]) -> Self {
        let nodes = draws
            .iter()
            .enumerate()
            .filter_map(|(slot, draw)| pick_node(models[draw.model], draw, slot))
            .collect();
        PickScene { nodes }
    }

    /// [`PickScene::pick_with_doors`] with every door shut, as modeled.
    #[cfg(test)]
    pub fn pick(&self, origin: Vec3, direction: Vec3) -> Option<Part> {
        self.pick_with_doors(origin, direction, [0.0; DRIVES])
    }

    /// The part whose surface the ray from `origin` along `direction`
    /// meets first, if the first surface it meets is a part's, with each
    /// drive's door as far `open` as it is drawn (0 shut, 1 open).
    pub fn pick_with_doors(
        &self,
        origin: Vec3,
        direction: Vec3,
        open: [f32; DRIVES],
    ) -> Option<Part> {
        self.nearest(origin, direction, open)
            .and_then(|(_, part)| part)
    }

    /// Whether the ray from `origin` along `direction` meets any surface,
    /// a part's or not, with each drive's door as far `open` as it is
    /// drawn.
    pub fn hits(&self, origin: Vec3, direction: Vec3, open: [f32; DRIVES]) -> bool {
        self.nearest(origin, direction, open).is_some()
    }

    /// The distance to the first surface the ray meets and its part.
    fn nearest(
        &self,
        origin: Vec3,
        direction: Vec3,
        open: [f32; DRIVES],
    ) -> Option<(f32, Option<Part>)> {
        let mut nearest: Option<(f32, Option<Part>)> = None;
        for node in &self.nodes {
            // The ray in the shut door's frame. An affine map keeps the
            // distance along the ray, so hits stay comparable.
            let (origin, direction) = match node.door {
                Some(door) if open[door.drive] != 0.0 => {
                    let unturn = door.shut * door.world(open[door.drive]).inverse();
                    (
                        unturn.transform_point3(origin),
                        unturn.transform_vector3(direction),
                    )
                }
                _ => (origin, direction),
            };
            let Some(entry) = ray_box_entry(origin, direction, node.bounds) else {
                continue;
            };
            if nearest.is_some_and(|(distance, _)| entry > distance) {
                continue;
            }
            let hits = node.triangles.iter();
            let hit = hits
                .filter_map(|&triangle| ray_triangle(origin, direction, triangle))
                .reduce(f32::min);
            if let Some(distance) = hit
                && nearest.is_none_or(|(best, _)| distance < best)
            {
                nearest = Some((distance, node.part));
            }
        }
        nearest
    }

    /// Makes the nodes at the `doors`' slots turn with their door.
    pub fn hinge_doors(&mut self, doors: &[DoorNode]) {
        for node in &mut self.nodes {
            node.door = doors
                .iter()
                .find(|door| node.slot == Some(door.slot))
                .copied();
        }
    }

    /// The node-buffer slots of `part`'s nodes.
    pub fn slots(&self, part: Part) -> impl Iterator<Item = usize> + '_ {
        self.nodes
            .iter()
            .filter(move |node| node.part == Some(part))
            .filter_map(|node| node.slot)
    }

    /// Makes the nodes at node-buffer `slots` part of `part`, whatever
    /// part they were.
    pub fn assign(&mut self, part: Part, slots: &[usize]) {
        let nodes = self.nodes.iter_mut();
        for node in nodes.filter(|node| node.slot.is_some_and(|slot| slots.contains(&slot))) {
            node.part = Some(part);
        }
    }

    /// Adds the box `(low, high)` as a surface of `part` that draws
    /// nothing, so nothing lights up over it.
    pub fn add_box(&mut self, part: Part, bounds: (Vec3, Vec3)) {
        self.nodes.push(PickNode {
            slot: None,
            part: Some(part),
            door: None,
            bounds,
            triangles: box_triangles(bounds),
        });
    }
}

/// `draw`'s triangles in world space, or `None` when it draws none.
fn pick_node(model: &Model, draw: &DrawNode, slot: usize) -> Option<PickNode> {
    let mut triangles = Vec::new();
    let primitives = model.meshes[draw.mesh].primitives.iter();
    for primitive in primitives {
        let corner = |index: u32| {
            let vertex = primitive.vertices.get(index as usize)?;
            Some(draw.world.transform_point3(Vec3::from(vertex.position)))
        };
        let (faces, _) = primitive.indices.as_chunks::<3>();
        for &[a, b, c] in faces {
            // A face with an index past the vertices is not drawn.
            if let (Some(a), Some(b), Some(c)) = (corner(a), corner(b), corner(c)) {
                triangles.push([a, b, c]);
            }
        }
    }
    let first = triangles.first()?[0];
    let bounds = triangles
        .iter()
        .flatten()
        .fold((first, first), |(low, high), &point| {
            (low.min(point), high.max(point))
        });
    Some(PickNode {
        slot: Some(slot),
        part: Part::of(model, draw.node),
        door: None,
        bounds,
        triangles,
    })
}

/// The twelve triangles of the box `(low, high)`'s six faces.
fn box_triangles((low, high): (Vec3, Vec3)) -> Vec<[Vec3; 3]> {
    let corner = |index: usize| {
        Vec3::select(
            glam::BVec3::new(index & 1 != 0, index & 2 != 0, index & 4 != 0),
            high,
            low,
        )
    };
    // Each face by its corners' indices (bit 0: X high, 1: Y, 2: Z).
    const FACES: [[usize; 4]; 6] = [
        [0, 2, 6, 4],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 1, 3, 2],
        [4, 5, 7, 6],
    ];
    FACES
        .iter()
        .flat_map(|&[a, b, c, d]| {
            [
                [corner(a), corner(b), corner(c)],
                [corner(a), corner(c), corner(d)],
            ]
        })
        .collect()
}

/// How far along the ray from `origin` along `direction` it enters the
/// box `(min, max)`: 0 from inside it, `None` when it misses it or the
/// box is behind the origin.
pub fn ray_box_entry(origin: Vec3, direction: Vec3, (min, max): (Vec3, Vec3)) -> Option<f32> {
    let inverse = direction.recip();
    let to_min = (min - origin) * inverse;
    let to_max = (max - origin) * inverse;
    let enter = to_min.min(to_max).max_element();
    let leave = to_min.max(to_max).min_element();
    (enter <= leave && leave >= 0.0).then_some(enter.max(0.0))
}

/// How far along the ray from `origin` along `direction` it crosses
/// `triangle`, from either side (Möller–Trumbore); `None` when it misses
/// it, runs parallel to it, the triangle is degenerate or behind the
/// origin.
pub fn ray_triangle(origin: Vec3, direction: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let edge1 = b - a;
    let edge2 = c - a;
    let normal_cross = direction.cross(edge2);
    let inverse = edge1.dot(normal_cross).recip();
    if !inverse.is_finite() {
        return None;
    }
    let from_a = origin - a;
    let u = from_a.dot(normal_cross) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let edge_cross = from_a.cross(edge1);
    let v = direction.dot(edge_cross) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let distance = edge2.dot(edge_cross) * inverse;
    (distance >= 0.0).then_some(distance)
}

#[cfg(test)]
#[path = "pick_test.rs"]
mod tests;

#[cfg(test)]
#[path = "pick_installed_test.rs"]
mod installed_tests;
