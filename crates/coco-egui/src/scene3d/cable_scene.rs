//! The scene's cables as one generated model, in world space: each
//! [`Cable`] of the scene routed between its ports once the devices are
//! placed, with its plugs. The captive cables a scene cable replaces
//! (nodes whose `replaced_by_port` extra names a port it plugs into, on
//! that port's device) are left out of the draw list, as the assets'
//! `desk-scene/devices.py` `remove_replaced` deletes them.
//!
//! The cables are rebuilt with the scene: every device they join stands
//! still once placed (the mounts are fixed and the ROM pak, the only part
//! that slides out, has no cable), so a tube sampled at load is the rope.

use glam::{Mat4, Vec3};
use serde_json::Value;

use super::blender::local_axis;
use super::cable_mesh::{self, Frame, Shading, circle, rectangle, sweep};
use super::cable_path::{EndPoint, path, resting, via_point};
use super::cables::{Anchor, Cable, End, Gauge, Plug, cables};
use super::layout::{DrawNode, Placed, node_world, out_of};
use super::model::{AlphaMode, Material, Mesh, Model, Node, Primitive, Transform};
use super::{PortRef, SceneSpec};

const MM: f32 = 0.001;
/// The extra naming the port whose scene cable replaces a captive one.
pub const REPLACED_BY_PORT: &str = "replaced_by_port";
/// Prefix of a cable's node name.
pub const CABLE_PREFIX: &str = "Cable | ";
/// The FD-502 ribbon (`cables.py`), in millimeters.
const RIBBON_CONDUCTORS: f32 = 34.0;
const RIBBON_PITCH: f32 = 1.27;
const RIBBON_THICKNESS: f32 = 1.3;
const RIBBON_STRIPE_WIDTH: f32 = 1.27;
const RIBBON_STRIPE_RAISE: f32 = 0.05;

/// The materials of the cable model (`cables.py` `materials`), in its
/// order.
const CABLE: usize = 0;
const PLUG: usize = 1;
const RIBBON: usize = 2;
const STRIPE: usize = 3;
const MATERIALS: [(&str, [f32; 3]); 4] = [
    ("Desk cable black PVC", [0.012, 0.014, 0.014]),
    ("Desk molded plug", [0.02, 0.022, 0.022]),
    ("Desk ribbon insulation", [0.37, 0.4, 0.39]),
    ("Desk ribbon pin-1 stripe", [0.45, 0.02, 0.02]),
];

/// The cables of a placed scene.
#[derive(Debug, Clone, PartialEq)]
pub struct CableScene {
    /// One node per cable, its mesh in world space.
    pub model: Model,
    /// The ports a cable plugs into: device (model) index and port name.
    cabled: Vec<(usize, &'static str)>,
}

/// A cable end placed in the world.
struct Located {
    point: EndPoint,
    /// The port, `None` at a free point.
    port: Option<PortEnd>,
    plug: Option<Plug>,
}

/// A port a cable end plugs into.
struct PortEnd {
    /// The device (model) index.
    device: usize,
    name: &'static str,
    /// The port's world transform, scale dropped.
    world: Mat4,
}

impl CableScene {
    /// Routes `spec`'s cables between its devices, `models` placed as
    /// `placed` (one per device, in its order). A cable whose device or
    /// port is missing is left out, and the captive cable stays.
    pub fn build(spec: &SceneSpec, models: &[&Model], placed: &[Placed]) -> Self {
        let mut scene = CableScene {
            model: Model {
                materials: MATERIALS.map(|(name, rgb)| material(name, rgb)).to_vec(),
                ..Model::default()
            },
            cabled: Vec::new(),
        };
        for cable in cables(spec) {
            let Some(from) = resolve(spec, models, placed, cable.from, None) else {
                continue;
            };
            let Some(to) = resolve(spec, models, placed, cable.to, Some(from.point.position))
            else {
                continue;
            };
            scene.add(&cable, spec, placed, &from, &to);
        }
        scene
    }

    /// Whether `draw` is part of a captive cable a scene cable replaces.
    pub fn replaces(&self, models: &[&Model], draw: &DrawNode) -> bool {
        let model = models[draw.model];
        let mut current = Some(draw.node);
        while let Some(index) = current {
            let replaced = model.nodes[index].extras.get(REPLACED_BY_PORT);
            if let Some(port) = replaced.and_then(Value::as_str)
                && self.cabled.contains(&(draw.model, port))
            {
                return true;
            }
            current = model.nodes[index].parent;
        }
        false
    }

    fn add(
        &mut self,
        cable: &Cable,
        spec: &SceneSpec,
        placed: &[Placed],
        from: &Located,
        to: &Located,
    ) {
        let via: Vec<Vec3> = cable
            .via
            .iter()
            .filter_map(|via| {
                let anchor = match via.anchor {
                    Anchor::From => from.point.position,
                    Anchor::Device(role) => device_origin(spec, placed, role)?,
                };
                Some(via_point(via, anchor))
            })
            .collect();
        let points = path(from.point, to.point, &via);
        let mut primitives = lead(cable.gauge, &points);
        for end in [from, to] {
            let Some(port) = &end.port else { continue };
            self.cabled.push((port.device, port.name));
            primitives.extend(end.plug.map(|plug| plug_mesh(port.world, plug)));
        }
        let mesh = self.model.meshes.len();
        self.model.meshes.push(Mesh { primitives });
        self.model.roots.push(self.model.nodes.len());
        self.model.nodes.push(Node {
            name: format!("{CABLE_PREFIX}{}", cable.name),
            parent: None,
            children: Vec::new(),
            local: Transform::IDENTITY,
            mesh: Some(mesh),
            extras: serde_json::Map::new(),
        });
    }
}

/// Where `end` is: a port of a placed device, or a point anchored to a
/// device (or to `from`, the other end already placed).
fn resolve(
    spec: &SceneSpec,
    models: &[&Model],
    placed: &[Placed],
    end: End,
    from: Option<Vec3>,
) -> Option<Located> {
    match end {
        End::Port { port, plug } => {
            let (device, world) = port_world(spec, models, placed, port)?;
            let direction = out_of(world);
            let tip = plug.map_or(0.0, |plug| plug.length() * MM);
            Some(Located {
                point: EndPoint {
                    position: world.w_axis.truncate() + direction * tip,
                    direction: Some(direction),
                },
                port: Some(PortEnd {
                    device,
                    name: port.port,
                    world,
                }),
                plug,
            })
        }
        End::Point(via) => {
            let anchor = match via.anchor {
                Anchor::From => from?,
                Anchor::Device(role) => device_origin(spec, placed, role)?,
            };
            Some(Located {
                point: EndPoint {
                    position: via_point(&via, anchor),
                    direction: None,
                },
                port: None,
                plug: None,
            })
        }
    }
}

fn device_index(spec: &SceneSpec, role: super::Role) -> Option<usize> {
    spec.devices.iter().position(|device| device.role == role)
}

fn device_origin(spec: &SceneSpec, placed: &[Placed], role: super::Role) -> Option<Vec3> {
    Some(placed[device_index(spec, role)?].root.w_axis.truncate())
}

/// The device holding `port` and the port's world transform, scale
/// dropped.
fn port_world(
    spec: &SceneSpec,
    models: &[&Model],
    placed: &[Placed],
    port: PortRef,
) -> Option<(usize, Mat4)> {
    let device = device_index(spec, port.role)?;
    let node = models[device].port(port.port)?;
    let (_, rotation, origin) =
        node_world(models[device], &placed[device], node).to_scale_rotation_translation();
    Some((device, Mat4::from_rotation_translation(rotation, origin)))
}

/// The lead along `points`, as its gauge draws it.
fn lead(gauge: Gauge, points: &[Vec3]) -> Vec<Primitive> {
    match gauge {
        Gauge::Round(radius) => {
            let centers = resting(points, radius * MM);
            let frames = cable_mesh::round_frames(&centers);
            vec![sweep(&circle(radius * MM), Shading::Smooth, &frames, CABLE)]
        }
        Gauge::Ribbon => {
            let half = (RIBBON_THICKNESS / 2.0 + RIBBON_STRIPE_RAISE) * MM;
            let frames = cable_mesh::flat_frames(&resting(points, half));
            let width = RIBBON_CONDUCTORS * RIBBON_PITCH;
            let edge = (width - RIBBON_STRIPE_WIDTH) / 2.0;
            let band = rectangle(width * MM, RIBBON_THICKNESS * MM, 0.0);
            let stripe = rectangle(
                RIBBON_STRIPE_WIDTH * MM,
                (RIBBON_THICKNESS + RIBBON_STRIPE_RAISE) * MM,
                -edge * MM,
            );
            vec![
                sweep(&band, Shading::Flat, &frames, RIBBON),
                sweep(&stripe, Shading::Flat, &frames, STRIPE),
            ]
        }
    }
}

/// `plug` extruded out of the port whose world transform is `port`: its
/// profile on the port's Blender local X and Y, along its Blender +Z.
fn plug_mesh(port: Mat4, plug: Plug) -> Primitive {
    let axis = |blender: Vec3| port.transform_vector3(local_axis(blender));
    let origin = port.w_axis.truncate();
    let (across, up, tangent) = (axis(Vec3::X), axis(Vec3::Y), axis(Vec3::Z));
    let (profile, shading) = match plug {
        Plug::Box { width, height, .. } => (rectangle(width * MM, height * MM, 0.0), Shading::Flat),
        Plug::Round { radius, .. } => (circle(radius * MM), Shading::Smooth),
    };
    let frames = [0.0, plug.length() * MM].map(|along| Frame {
        origin: origin + tangent * along,
        tangent,
        across,
        up,
    });
    sweep(&profile, shading, &frames, PLUG)
}

fn material(name: &str, [r, g, b]: [f32; 3]) -> Material {
    Material {
        name: name.to_string(),
        base_color: [r, g, b, 1.0],
        base_color_texture: None,
        alpha: AlphaMode::Opaque,
        double_sided: false,
    }
}

#[cfg(test)]
#[path = "cable_scene_test.rs"]
mod tests;

#[cfg(test)]
#[path = "cable_scene_installed_test.rs"]
mod installed_tests;
