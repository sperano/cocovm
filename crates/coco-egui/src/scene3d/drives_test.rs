use glam::{Mat4, Vec3};
use serde_json::Value;

use super::*;
use crate::scene3d::test_scene::{mesh_node, modeled_draws, node, unit_mesh};

/// The asset's hinge name for drive 0 (`tandy-fd502/drive.py`).
const HINGE_0: &str = "Drive 0 | door hinge — rotate local X";
/// The asset's lens name for drive 0.
const LENS_0: &str = "Drive 0 | red activity lens";
/// Where the hinge sits on the drive.
const HINGE_AT: Vec3 = Vec3::new(0.02, 0.03, 0.15);
/// How far below the hinge the door's mesh hangs.
const DOOR_DROP: f32 = 0.01;
/// Where the device stands in the world.
const ROOT_AT: Vec3 = Vec3::new(0.4, 0.0, -0.1);
/// A finite f64 that turns infinite as an f32.
const PAST_F32: f64 = 1e39;
/// A quarter turn, in degrees.
const QUARTER_TURN_DEG: f32 = 90.0;
/// The slots [`fd502`] gives its nodes, in node order.
const DOOR_SLOT: usize = 0;
const LENS_0_SLOT: usize = 1;
const LENS_1_SLOT: usize = 2;
const PLAIN_SLOT: usize = 3;

/// A drive cabinet: drive 0's hinge holding its door mesh, drive 0's and
/// drive 1's lenses, and a plain mesh. `extras` go on the hinge.
fn fd502(extras: &[(&str, Value)]) -> Model {
    let mut hinge = node(HINGE_0, Some(0), HINGE_AT);
    for (key, value) in extras {
        hinge.extras.insert((*key).to_string(), value.clone());
    }
    Model {
        nodes: vec![
            node("FD-502 Drive | move assembly", None, Vec3::ZERO),
            hinge,
            mesh_node(
                "Drive 0 | broad locking door",
                Some(1),
                Vec3::NEG_Y * DOOR_DROP,
                0,
            ),
            mesh_node(LENS_0, Some(0), Vec3::ZERO, 0),
            mesh_node("Drive 1 | red activity lens", Some(0), Vec3::ZERO, 0),
            mesh_node("Drive | front surround", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        ..Model::default()
    }
}

/// [`modeled_draws`] with the device standing at [`ROOT_AT`].
fn build(model: &Model) -> DriveNodes {
    let root = Mat4::from_translation(ROOT_AT);
    let draws: Vec<DrawNode> = modeled_draws(model)
        .into_iter()
        .map(|draw| DrawNode {
            world: root * draw.world,
            root,
            ..draw
        })
        .collect();
    DriveNodes::build(&[model], &draws)
}

fn assert_close(actual: Vec3, expected: Vec3) {
    assert!(
        actual.abs_diff_eq(expected, 1e-6),
        "{actual:?} != {expected:?}"
    );
}

/// Where drive 0's door mesh origin is with the door `open`.
fn door_at(nodes: &DriveNodes, open: f32) -> Vec3 {
    let [door] = nodes.doors() else {
        panic!("one door node: {:?}", nodes.doors())
    };
    door.world(open).w_axis.truncate()
}

#[test]
fn a_drive_node_is_named_by_its_number_then_the_separator() {
    assert_eq!(
        drive_node(HINGE_0),
        Some((0, "door hinge — rotate local X"))
    );
    assert_eq!(drive_node("Drive 1 | lens"), Some((1, "lens")));
}

#[test]
fn names_without_a_followed_drive_number_are_no_drive_nodes() {
    let past = format!("Drive {DRIVES} | lens");
    for name in [
        "Drive | front surround",
        "Drive 0 lens",
        "Drive x | lens",
        "Drive -1 | lens",
        "Drive +1 | lens",
        "Drives 0 | lens",
        "Drive 99999999999999999999999 | lens",
        past.as_str(),
    ] {
        assert_eq!(drive_node(name), None, "{name}");
    }
}

#[test]
fn the_door_and_each_drives_lens_are_found_but_not_the_cabinet() {
    let nodes = build(&fd502(&[]));
    let doors: Vec<(usize, usize)> = nodes.doors().iter().map(|d| (d.drive, d.slot)).collect();
    assert_eq!(doors, [(0, DOOR_SLOT)]);
    assert_eq!(
        nodes.lenses(),
        [
            LensNode {
                drive: 0,
                slot: LENS_0_SLOT
            },
            LensNode {
                drive: 1,
                slot: LENS_1_SLOT
            },
        ]
    );
    assert!(
        nodes.doors().iter().all(|door| door.slot != PLAIN_SLOT),
        "the cabinet does not move"
    );
}

#[test]
fn a_shut_door_is_drawn_as_modeled() {
    let nodes = build(&fd502(&[]));
    let door = nodes.doors()[0];
    assert_eq!(door.world(0.0), door.shut);
    assert_close(
        door.shut.w_axis.truncate(),
        ROOT_AT + HINGE_AT + Vec3::NEG_Y * DOOR_DROP,
    );
}

#[test]
fn without_the_extra_the_door_turns_the_default_about_the_hinge() {
    let nodes = build(&fd502(&[]));
    // −72° about X takes the hanging −Y to (0, −cos 72°, sin 72°): out
    // of the face (+Z) and up toward the hinge.
    let angle = DEFAULT_OPEN_ROTATION_DEG.to_radians();
    let swung = Vec3::new(0.0, -angle.cos(), -angle.sin()) * DOOR_DROP;
    assert_close(door_at(&nodes, 1.0), ROOT_AT + HINGE_AT + swung);
    assert!(swung.z > 0.0, "the free edge comes out of the face");
}

#[test]
fn the_extra_sets_how_far_the_door_turns_and_partway_turns_partway() {
    let nodes = build(&fd502(&[(OPEN_ROTATION_EXTRA, (-QUARTER_TURN_DEG).into())]));
    let pivot = ROOT_AT + HINGE_AT;
    assert_close(door_at(&nodes, 1.0), pivot + Vec3::Z * DOOR_DROP);
    let half = std::f32::consts::FRAC_PI_4;
    assert_close(
        door_at(&nodes, 0.5),
        pivot + Vec3::new(0.0, -half.cos(), half.sin()) * DOOR_DROP,
    );
}

#[test]
fn a_zero_or_unreadable_extra_leaves_the_door_where_it_is() {
    for value in [
        Value::from(0.0),
        Value::from("open"),
        Value::from(PAST_F32),
        Value::Null,
    ] {
        let nodes = build(&fd502(&[(OPEN_ROTATION_EXTRA, value.clone())]));
        assert!(nodes.doors().is_empty(), "{value}");
        assert_eq!(nodes.lenses().len(), 2, "the lenses still light: {value}");
    }
}

#[test]
fn only_the_doors_and_lenses_whose_drive_changed_are_rewritten() {
    let nodes = build(&fd502(&[]));
    let from = DrivePose::default();
    let mut to = from;
    to.lit[1] = true;
    let lenses: Vec<(LensNode, bool)> = nodes.lenses_changed(from, to).collect();
    assert_eq!(
        lenses,
        [(
            LensNode {
                drive: 1,
                slot: LENS_1_SLOT
            },
            true
        )]
    );
    assert_eq!(nodes.doors_changed(from, to).count(), 0);
    to.open[0] = 0.25;
    let doors: Vec<(usize, f32)> = nodes
        .doors_changed(from, to)
        .map(|(door, open)| (door.slot, open))
        .collect();
    assert_eq!(doors, [(DOOR_SLOT, 0.25)]);
    // Drive 1 has no door: its door moving rewrites nothing.
    let mut other = from;
    other.open[1] = 1.0;
    assert_eq!(nodes.doors_changed(from, other).count(), 0);
}
