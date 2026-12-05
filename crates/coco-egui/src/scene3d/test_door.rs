//! The drive door fixture of the picking tests: drive 0's door hinged
//! at the origin, turning a quarter turn open.

use std::sync::Arc;

use glam::Vec3;
use serde_json::Value;

use super::drives::{DriveNodes, OPEN_ROTATION_EXTRA};
use super::model::{Mesh, Model};
use super::orbit::SceneGeometry;
use super::pick::PickScene;
use super::test_scene::{mesh_node, modeled_draws, node, square};

/// How far [`door`] turns open, in degrees: shut it faces +Z, open it
/// lies flat on the X-Z plane.
const QUARTER_TURN_DEG: f64 = 90.0;

/// Drive 0's hinge at the origin, holding a door covering -1..1 on X and
/// Y at z = 0, facing +Z; open, it covers -1..1 on X and Z at y = 0.
pub fn door() -> Model {
    let mut hinge = node("Drive 0 | door hinge — rotate local X", None, Vec3::ZERO);
    hinge.extras.insert(
        OPEN_ROTATION_EXTRA.to_string(),
        Value::from(QUARTER_TURN_DEG),
    );
    Model {
        nodes: vec![
            hinge,
            mesh_node("Drive 0 | broad locking door", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![Mesh {
            primitives: vec![square(0.0)],
        }],
        ..Model::default()
    }
}

/// [`door`]'s picking, its door turning about the hinge.
pub fn door_pick() -> PickScene {
    let model = door();
    let draws = modeled_draws(&model);
    let mut pick = PickScene::build(&[&model], &draws);
    pick.hinge_doors(DriveNodes::build(&[&model], &draws).doors());
    pick
}

/// The geometry the renderer publishes for [`door`]: its shut box, no
/// glass and its picking.
pub fn door_geometry() -> SceneGeometry {
    SceneGeometry {
        bounds: Some((Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0))),
        screen: None,
        pick: Some(Arc::new(door_pick())),
        transport: None,
    }
}
