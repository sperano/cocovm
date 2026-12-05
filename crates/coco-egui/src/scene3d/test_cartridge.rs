//! The ROM pak fixture of the renderer's tests: a cartridge model and
//! the computer with it in its slot.

use glam::Vec3;

use super::model::{Mesh, Model};
use super::test_scene::{EDGE_POINTING_FORWARD, mesh_node, node, triangle, turned_port};
use super::{
    Asset, CARTRIDGE_EDGE_PORT, CARTRIDGE_SLOT_PORT, Device, FloorSpot, Mount, Placement, PortRef,
    Role, SceneSpec,
};

/// How deep [`cartridge`]'s edge goes into a slot.
pub const CARTRIDGE_DEPTH_M: f32 = 0.011;

/// The ROM pak: its card edge at (0, 0.01, 0.05), lying flat and
/// pointing forward as the installed Predator cartridge's does, going
/// [`CARTRIDGE_DEPTH_M`] deep; one triangle (node 2) spanning ±0.03 on X
/// and ±0.05 on Z at y = 0.01.
pub fn cartridge() -> Model {
    let mut edge = turned_port(
        CARTRIDGE_EDGE_PORT,
        0,
        Vec3::new(0.0, 0.01, 0.05),
        EDGE_POINTING_FORWARD,
    );
    edge.extras.insert(
        "insert_depth_m".to_string(),
        serde_json::json!(CARTRIDGE_DEPTH_M),
    );
    let shell = triangle(
        [[-0.03, 0.01, -0.05], [0.03, 0.01, -0.05], [0.0, 0.01, 0.05]],
        None,
    );
    Model {
        nodes: vec![
            node("pak", None, Vec3::ZERO),
            edge,
            mesh_node("shell", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![Mesh {
            primitives: vec![shell],
        }],
        ..Model::default()
    }
}

/// The computer on the origin with [`cartridge`] in its slot; the models
/// of [`computer`] and [`cartridge`], in that order.
pub fn cartridge_spec() -> SceneSpec {
    SceneSpec {
        devices: vec![
            Device {
                role: Role::Computer,
                asset: Asset::CoCo3,
                placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
            },
            Device {
                role: Role::Cartridge,
                asset: Asset::PredatorCartridge,
                placement: Placement::Mounted,
            },
        ],
        mounts: vec![Mount {
            plug: PortRef {
                role: Role::Cartridge,
                port: CARTRIDGE_EDGE_PORT,
            },
            socket: PortRef {
                role: Role::Computer,
                port: CARTRIDGE_SLOT_PORT,
            },
            carries: None,
        }],
    }
}
