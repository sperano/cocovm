//! Where each device of a [`SceneSpec`] sits once its model is loaded: the
//! free-standing devices on their floor spots, the rest plug-to-socket
//! through the `Port | …` empties named by the scene's [`Mount`]s. Every
//! device faces +Z unrotated (`super::FloorSpot`), so a mount is a
//! translation that brings the plug's origin onto the socket's.

use std::fmt;

use glam::{Mat4, Vec3};

use super::model::Model;
use super::{Asset, Placement, PortRef, Role, SceneSpec};

/// One device's place in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// The device root's world transform.
    pub root: Mat4,
    /// A sub-assembly moved apart from the rest of the device (the FD-502
    /// controller seated in a slot while its drive stays on the floor).
    pub carried: Option<Carried>,
}

/// A node, and everything under it, moved by `offset` in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Carried {
    pub node: usize,
    pub offset: Vec3,
}

/// Why a scene's models cannot be laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// A mount names a device the scene does not hold.
    NoDevice(Role),
    /// A mount names a port the device's model has no `Port | …` for.
    NoPort { asset: Asset, port: &'static str },
    /// A mount carries a sub-assembly the model has no node for.
    NoNode { asset: Asset, node: &'static str },
    /// A mounted device is the socket of a mount before it is placed
    /// itself, or no mount carries it at all.
    Unplaced(Role),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::NoDevice(role) => write!(f, "the scene has no {role:?}"),
            LayoutError::NoPort { asset, port } => {
                write!(f, "3D model {} has no port \"{port}\"", asset.id())
            }
            LayoutError::NoNode { asset, node } => {
                write!(f, "3D model {} has no node \"{node}\"", asset.id())
            }
            LayoutError::Unplaced(role) => write!(f, "nothing places the {role:?}"),
        }
    }
}

impl std::error::Error for LayoutError {}

/// Places every device of `spec`. `models` holds each device's model, in
/// the order of `spec.devices`.
pub fn place(spec: &SceneSpec, models: &[&Model]) -> Result<Vec<Placed>, LayoutError> {
    let mut roots: Vec<Option<Mat4>> = spec
        .devices
        .iter()
        .map(|device| match device.placement {
            Placement::Floor(spot) => Some(Mat4::from_translation(Vec3::new(spot.x, 0.0, spot.z))),
            Placement::Mounted => None,
        })
        .collect();
    let mut carried = vec![None; spec.devices.len()];
    for mount in &spec.mounts {
        let socket_at = port_position(spec, models, &roots, mount.socket)?;
        let plug = device_index(spec, mount.plug.role)?;
        let plug_local = port_local(spec, models, plug, mount.plug.port)?;
        match mount.carries {
            None => roots[plug] = Some(Mat4::from_translation(socket_at - plug_local)),
            Some(name) => {
                let asset = spec.devices[plug].asset;
                let node = models[plug]
                    .node(name)
                    .ok_or(LayoutError::NoNode { asset, node: name })?;
                let root = roots[plug].ok_or(LayoutError::Unplaced(mount.plug.role))?;
                let offset = socket_at - root.transform_point3(plug_local);
                carried[plug] = Some(Carried { node, offset });
            }
        }
    }
    roots
        .into_iter()
        .zip(carried)
        .zip(&spec.devices)
        .map(|((root, carried), device)| {
            let root = root.ok_or(LayoutError::Unplaced(device.role))?;
            Ok(Placed { root, carried })
        })
        .collect()
}

fn device_index(spec: &SceneSpec, role: Role) -> Result<usize, LayoutError> {
    spec.devices
        .iter()
        .position(|device| device.role == role)
        .ok_or(LayoutError::NoDevice(role))
}

/// The origin of `port` on `device`'s model, in the model's root space.
fn port_local(
    spec: &SceneSpec,
    models: &[&Model],
    device: usize,
    port: &'static str,
) -> Result<Vec3, LayoutError> {
    let model = models[device];
    let node = model.port(port).ok_or(LayoutError::NoPort {
        asset: spec.devices[device].asset,
        port,
    })?;
    Ok(model.world(node).transform_point3(Vec3::ZERO))
}

/// The world position of the socket's port; its device must already be
/// placed.
fn port_position(
    spec: &SceneSpec,
    models: &[&Model],
    roots: &[Option<Mat4>],
    socket: PortRef,
) -> Result<Vec3, LayoutError> {
    let device = device_index(spec, socket.role)?;
    let root = roots[device].ok_or(LayoutError::Unplaced(socket.role))?;
    let local = port_local(spec, models, device, socket.port)?;
    Ok(root.transform_point3(local))
}

/// One node with a mesh, and where it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawNode {
    /// Index into the scene's models (and devices).
    pub model: usize,
    /// Index into the model's nodes.
    pub node: usize,
    pub mesh: usize,
    pub world: Mat4,
    /// The device root's world transform ([`Placed::root`]).
    pub root: Mat4,
}

/// Every mesh node of every model, with its world transform: the device
/// root, then the carried offset for the nodes under a carried node.
pub fn draw_nodes(models: &[&Model], placed: &[Placed]) -> Vec<DrawNode> {
    let mut draws = Vec::new();
    for (index, (model, placed)) in models.iter().zip(placed).enumerate() {
        for (node_index, node) in model.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh else { continue };
            let mut world = placed.root * model.world(node_index);
            if let Some(carried) = placed.carried
                && is_under(model, node_index, carried.node)
            {
                world = Mat4::from_translation(carried.offset) * world;
            }
            draws.push(DrawNode {
                model: index,
                node: node_index,
                mesh,
                world,
                root: placed.root,
            });
        }
    }
    draws
}

/// Whether `node` is `ancestor` or lies under it.
fn is_under(model: &Model, node: usize, ancestor: usize) -> bool {
    let mut current = Some(node);
    while let Some(index) = current {
        if index == ancestor {
            return true;
        }
        current = model.nodes[index].parent;
    }
    false
}

/// The world-space box around every drawn vertex, `None` when nothing is
/// drawn. Each mesh goes through its draw node's world matrix, so a
/// carried sub-assembly counts where it was moved to; a primitive without
/// indices is not drawn, so its vertices do not count.
pub fn scene_bounds(models: &[&Model], draws: &[DrawNode]) -> Option<(Vec3, Vec3)> {
    bounds_of(models, draws)
}

/// The world-space box around the drawn vertices of the nodes named
/// `name` (the display glass, [`super::SCREEN_NODE`]), as
/// [`scene_bounds`] counts them; `None` when no such node is drawn.
pub fn node_bounds(models: &[&Model], draws: &[DrawNode], name: &str) -> Option<(Vec3, Vec3)> {
    let named = draws
        .iter()
        .filter(|draw| models[draw.model].nodes[draw.node].name == name);
    bounds_of(models, named)
}

/// The model drawing the node named `name`; the first, if several do.
pub fn node_model(models: &[&Model], draws: &[DrawNode], name: &str) -> Option<usize> {
    draws
        .iter()
        .find(|draw| models[draw.model].nodes[draw.node].name == name)
        .map(|draw| draw.model)
}

/// The largest world Z of model `model`'s drawn vertices whose X and Y
/// fall within `footprint` (low and high corners, inclusive): what of
/// the model stands frontmost there, devices facing +Z. `None` when no
/// vertex does.
pub fn front_z(
    models: &[&Model],
    draws: &[DrawNode],
    model: usize,
    footprint: ([f32; 2], [f32; 2]),
) -> Option<f32> {
    let ([low_x, low_y], [high_x, high_y]) = footprint;
    draws
        .iter()
        .filter(|draw| draw.model == model)
        .flat_map(|draw| {
            models[model].meshes[draw.mesh]
                .primitives
                .iter()
                .filter(|primitive| !primitive.indices.is_empty())
                .flat_map(|primitive| &primitive.vertices)
                .map(|vertex| draw.world.transform_point3(Vec3::from(vertex.position)))
        })
        .filter(|point| (low_x..=high_x).contains(&point.x) && (low_y..=high_y).contains(&point.y))
        .map(|point| point.z)
        .reduce(f32::max)
}

fn bounds_of<'a>(
    models: &[&Model],
    draws: impl IntoIterator<Item = &'a DrawNode>,
) -> Option<(Vec3, Vec3)> {
    let mut bounds: Option<(Vec3, Vec3)> = None;
    for draw in draws {
        let vertices = models[draw.model].meshes[draw.mesh]
            .primitives
            .iter()
            .filter(|primitive| !primitive.indices.is_empty())
            .flat_map(|primitive| &primitive.vertices);
        for vertex in vertices {
            let point = draw.world.transform_point3(Vec3::from(vertex.position));
            let (low, high) = bounds.get_or_insert((point, point));
            *low = low.min(point);
            *high = high.max(point);
        }
    }
    bounds
}

#[cfg(test)]
#[path = "layout_test.rs"]
mod tests;

#[cfg(test)]
#[path = "layout_installed_test.rs"]
mod installed_tests;
