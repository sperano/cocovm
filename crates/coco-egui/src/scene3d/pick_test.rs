use glam::{Mat4, Vec3};
use serde_json::json;

use super::*;
use crate::scene3d::drives::DriveNodes;
use crate::scene3d::model::{Mesh, Node};
use crate::scene3d::test_door::{door, door_pick};
use crate::scene3d::test_scene::{mesh_node, modeled_draws, node, square};

const TOLERANCE: f32 = 1e-6;

/// A `key_<name>` node at `(row, col)` under `parent`, drawing `mesh`.
fn key(name: &str, (row, col): (u64, u64), parent: Option<usize>, mesh: Option<usize>) -> Node {
    let mut key = node(&format!("{KEY_PREFIX}{name}"), parent, Vec3::ZERO);
    key.extras.insert("matrix_row".to_string(), json!(row));
    key.extras.insert("matrix_col".to_string(), json!(col));
    key.mesh = mesh;
    key
}

fn scene(model: &Model) -> PickScene {
    PickScene::build(&[model], &modeled_draws(model))
}

/// A body at z = 0 and, on a root of its own, the key `A` (row 0, col
/// 1) at depth `key_z`.
fn body_and_key(key_z: f32) -> Model {
    Model {
        nodes: vec![
            mesh_node("body", None, Vec3::ZERO, 0),
            key("A", (0, 1), None, Some(1)),
        ],
        roots: vec![0, 1],
        meshes: vec![
            Mesh {
                primitives: vec![square(0.0)],
            },
            Mesh {
                primitives: vec![square(key_z)],
            },
        ],
        ..Model::default()
    }
}

#[test]
fn a_ray_crosses_a_triangle_from_either_side_at_its_distance() {
    let corners = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let inside = Vec3::new(0.25, 0.25, 0.0);
    let front = ray_triangle(inside + Vec3::Z * 2.0, Vec3::NEG_Z, corners).unwrap();
    assert!((front - 2.0).abs() < TOLERANCE, "{front}");
    let back = ray_triangle(inside - Vec3::Z * 3.0, Vec3::Z, corners).unwrap();
    assert!((back - 3.0).abs() < TOLERANCE, "{back}");
}

#[test]
fn a_ray_misses_a_triangle_beside_behind_or_along_it() {
    let corners = [Vec3::ZERO, Vec3::X, Vec3::Y];
    // Past the hypotenuse: u + v > 1.
    let beside = Vec3::new(0.75, 0.75, 1.0);
    assert_eq!(ray_triangle(beside, Vec3::NEG_Z, corners), None);
    // Left of the Y edge: u < 0.
    assert_eq!(
        ray_triangle(Vec3::new(-0.1, 0.5, 1.0), Vec3::NEG_Z, corners),
        None
    );
    let inside = Vec3::new(0.25, 0.25, 1.0);
    assert_eq!(ray_triangle(inside, Vec3::Z, corners), None, "behind");
    let along = Vec3::new(-1.0, 0.25, 0.0);
    assert_eq!(ray_triangle(along, Vec3::X, corners), None, "parallel");
}

#[test]
fn a_degenerate_triangle_is_never_hit() {
    let line = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0];
    assert_eq!(
        ray_triangle(Vec3::new(0.5, 0.0, 1.0), Vec3::NEG_Z, line),
        None
    );
}

#[test]
fn a_ray_enters_a_box_at_its_near_face_or_at_once_from_inside() {
    let unit = (Vec3::ZERO, Vec3::ONE);
    let entry = ray_box_entry(Vec3::new(0.5, 0.5, 3.0), Vec3::NEG_Z, unit).unwrap();
    assert!((entry - 2.0).abs() < TOLERANCE, "{entry}");
    assert_eq!(ray_box_entry(Vec3::splat(0.5), Vec3::X, unit), Some(0.0));
    assert_eq!(ray_box_entry(Vec3::new(0.5, 0.5, 3.0), Vec3::Z, unit), None);
    assert_eq!(
        ray_box_entry(Vec3::new(1.5, 0.5, 3.0), Vec3::NEG_Z, unit),
        None
    );
}

#[test]
fn a_key_node_with_its_matrix_extras_is_that_key() {
    let model = Model {
        nodes: vec![key("A", (0, 1), None, None)],
        ..Model::default()
    };
    assert_eq!(Part::of(&model, 0), Some(Part::Key((0, 1))));
}

#[test]
fn a_node_under_a_key_is_the_key() {
    let model = Model {
        nodes: vec![
            key("ENTER", (6, 0), None, None),
            node("cap", Some(0), Vec3::ZERO),
        ],
        ..Model::default()
    };
    assert_eq!(Part::of(&model, 1), Some(Part::Key((6, 0))));
}

#[test]
fn the_power_switch_node_is_the_power_switch() {
    let model = Model {
        nodes: vec![
            node("CoCo3_body", None, Vec3::ZERO),
            node(POWER_SWITCH_NODE, Some(0), Vec3::ZERO),
        ],
        ..Model::default()
    };
    assert_eq!(Part::of(&model, 1), Some(Part::PowerSwitch));
    assert_eq!(Part::of(&model, 0), None);
}

#[test]
fn a_key_without_a_matrix_position_on_the_keyboard_is_no_part() {
    let mut missing = node("key_A", None, Vec3::ZERO);
    missing.extras.insert("matrix_row".to_string(), json!(0));
    let off_rows = key("X", (ROWS as u64, 0), None, None);
    let off_cols = key("Y", (0, COLS as u64), None, None);
    let past_u8 = key("Z", (256, 0), None, None);
    let named_alike = key("A", (0, 1), None, None);
    let mut renamed = named_alike.clone();
    renamed.name = "Key A".to_string();
    for node in [missing, off_rows, off_cols, past_u8, renamed] {
        let name = node.name.clone();
        let model = Model {
            nodes: vec![node],
            ..Model::default()
        };
        assert_eq!(Part::of(&model, 0), None, "{name}");
    }
}

#[test]
fn the_pick_is_the_part_in_front() {
    let scene = scene(&body_and_key(0.5));
    let part = scene.pick(Vec3::new(0.2, 0.3, 5.0), Vec3::NEG_Z);
    assert_eq!(part, Some(Part::Key((0, 1))));
}

#[test]
fn a_surface_in_front_of_a_part_hides_it() {
    let scene = scene(&body_and_key(-0.5));
    assert_eq!(scene.pick(Vec3::new(0.2, 0.3, 5.0), Vec3::NEG_Z), None);
    // From behind, the key is in front again.
    let behind = scene.pick(Vec3::new(0.2, 0.3, -5.0), Vec3::Z);
    assert_eq!(behind, Some(Part::Key((0, 1))));
}

#[test]
fn a_ray_past_every_surface_picks_nothing() {
    let scene = scene(&body_and_key(0.5));
    assert_eq!(scene.pick(Vec3::new(3.0, 0.0, 5.0), Vec3::NEG_Z), None);
}

#[test]
fn a_ray_hits_the_scene_on_any_surface_a_part_or_not() {
    let scene = scene(&body_and_key(-0.5));
    let shut = [0.0; DRIVES];
    // The body, in front of the key: no part, still a hit.
    let on_body = Vec3::new(0.2, 0.3, 5.0);
    assert_eq!(scene.pick(on_body, Vec3::NEG_Z), None);
    assert!(scene.hits(on_body, Vec3::NEG_Z, shut));
    assert!(!scene.hits(Vec3::new(3.0, 0.0, 5.0), Vec3::NEG_Z, shut));
}

#[test]
fn the_pick_follows_the_draw_node_s_world_transform() {
    let model = body_and_key(0.5);
    let mut draws = modeled_draws(&model);
    // The key moved 10 to the right of where it is modeled.
    draws[1].world = Mat4::from_translation(Vec3::X * 10.0);
    let scene = PickScene::build(&[&model], &draws);
    let moved = scene.pick(Vec3::new(10.2, 0.3, 5.0), Vec3::NEG_Z);
    assert_eq!(moved, Some(Part::Key((0, 1))));
    // Where it was modeled, only the body is left.
    assert_eq!(scene.pick(Vec3::new(0.2, 0.3, 5.0), Vec3::NEG_Z), None);
}

#[test]
fn a_part_s_slots_are_its_draw_nodes() {
    let mut model = body_and_key(0.5);
    // A second mesh node under the key: the key's legend.
    model
        .nodes
        .push(mesh_node("legend", Some(1), Vec3::ZERO, 1));
    let scene = scene(&model);
    let slots: Vec<usize> = scene.slots(Part::Key((0, 1))).collect();
    assert_eq!(slots, [1, 2]);
    assert_eq!(scene.slots(Part::PowerSwitch).count(), 0);
}

#[test]
fn undrawn_and_out_of_range_triangles_are_not_picked() {
    let mut model = body_and_key(0.5);
    // The body draws nothing; the key's only face points past its vertices.
    model.meshes[0].primitives[0].indices.clear();
    model.meshes[1].primitives[0].indices = vec![0, 1, 9];
    let scene = scene(&model);
    assert_eq!(scene, PickScene::default());
    assert_eq!(scene.pick(Vec3::new(0.2, 0.3, 5.0), Vec3::NEG_Z), None);
}

#[test]
fn assigned_nodes_become_the_part_and_light_up_with_it() {
    let front = Vec3::new(0.2, 0.3, 5.0);
    let mut body = scene(&body_and_key(0.5));
    body.assign(Part::Cartridge, &[0]);
    // The key still stands in front of the body.
    assert_eq!(body.pick(front, Vec3::NEG_Z), Some(Part::Key((0, 1))));
    assert_eq!(body.slots(Part::Cartridge).collect::<Vec<_>>(), [0]);
    let mut both = body.clone();
    both.assign(Part::Cartridge, &[1]);
    assert_eq!(both.pick(front, Vec3::NEG_Z), Some(Part::Cartridge));
    assert_eq!(both.slots(Part::Cartridge).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(both.slots(Part::Key((0, 1))).count(), 0);
}

#[test]
fn an_added_box_is_picked_on_every_face_and_lights_nothing() {
    let mut scene = PickScene::default();
    let bounds = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(2.0, 4.0, 6.0));
    scene.add_box(Part::Cartridge, bounds);
    let center = (bounds.0 + bounds.1) / 2.0;
    for axis in [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::NEG_X,
        Vec3::NEG_Y,
        Vec3::NEG_Z,
    ] {
        let origin = center + axis * 10.0;
        assert_eq!(scene.pick(origin, -axis), Some(Part::Cartridge), "{axis}");
    }
    assert_eq!(scene.pick(Vec3::new(2.5, 3.0, 10.0), Vec3::NEG_Z), None);
    assert_eq!(scene.slots(Part::Cartridge).count(), 0);
}

#[test]
fn an_added_box_in_front_of_a_part_hides_it() {
    let mut scene = scene(&body_and_key(0.5));
    let in_front = (Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 1.0, 1.5));
    scene.add_box(Part::Cartridge, in_front);
    let part = scene.pick(Vec3::new(0.2, 0.3, 5.0), Vec3::NEG_Z);
    assert_eq!(part, Some(Part::Cartridge));
}

#[test]
fn a_drive_s_own_nodes_and_their_children_are_that_drive() {
    let model = Model {
        nodes: vec![
            node("FD-502 Drive | move assembly", None, Vec3::ZERO),
            node("Drive 1 | door hinge — rotate local X", Some(0), Vec3::ZERO),
            mesh_node("Drive 1 | broad locking door", Some(1), Vec3::ZERO, 0),
            mesh_node("latch knob", Some(2), Vec3::ZERO, 0),
            mesh_node("Drive | front surround", Some(0), Vec3::ZERO, 0),
            mesh_node("Drive 7 | red activity lens", Some(0), Vec3::ZERO, 0),
        ],
        roots: vec![0],
        ..Model::default()
    };
    assert_eq!(Part::of(&model, 2), Some(Part::Drive(1)));
    assert_eq!(Part::of(&model, 3), Some(Part::Drive(1)), "under the door");
    assert_eq!(Part::of(&model, 4), None, "the cabinet is no drive's");
    assert_eq!(Part::of(&model, 5), None, "past the drives the app mounts");
}

#[test]
fn a_shut_door_is_picked_where_it_is_modeled() {
    let scene = door_pick();
    let part = scene.pick_with_doors(Vec3::new(0.2, 0.5, 5.0), Vec3::NEG_Z, [0.0; DRIVES]);
    assert_eq!(part, Some(Part::Drive(0)));
    let past_door = scene.pick_with_doors(Vec3::new(0.2, 5.0, 0.5), Vec3::NEG_Y, [0.0; DRIVES]);
    assert_eq!(past_door, None);
}

#[test]
fn an_open_door_is_picked_where_it_is_drawn_not_where_it_was_shut() {
    let scene = door_pick();
    let mut open = [0.0; DRIVES];
    open[0] = 1.0;
    let swung_out = scene.pick_with_doors(Vec3::new(0.2, 5.0, 0.5), Vec3::NEG_Y, open);
    assert_eq!(swung_out, Some(Part::Drive(0)));
    let where_shut = scene.pick_with_doors(Vec3::new(0.2, 0.5, 5.0), Vec3::NEG_Z, open);
    assert_eq!(where_shut, None);
}

#[test]
fn an_open_door_is_hit_where_it_is_drawn() {
    let scene = door_pick();
    let mut open = [0.0; DRIVES];
    open[0] = 1.0;
    assert!(scene.hits(Vec3::new(0.2, 5.0, 0.5), Vec3::NEG_Y, open));
    assert!(!scene.hits(Vec3::new(0.2, 0.5, 5.0), Vec3::NEG_Z, open));
}

#[test]
fn an_open_door_is_hit_at_its_turned_distance() {
    // A body at y = 1 over the open door at y = 0: from above the body is
    // nearer, from below the door is.
    let mut model = door();
    model.nodes.push(mesh_node("body", None, Vec3::Y, 1));
    model.roots.push(2);
    let mut flat = square(0.0);
    for vertex in &mut flat.vertices {
        // The square on X and Z, at the node's y.
        vertex.position = [vertex.position[0], 0.0, vertex.position[1]];
    }
    model.meshes.push(Mesh {
        primitives: vec![flat],
    });
    let draws = modeled_draws(&model);
    let mut scene = PickScene::build(&[&model], &draws);
    scene.hinge_doors(DriveNodes::build(&[&model], &draws).doors());
    let mut open = [0.0; DRIVES];
    open[0] = 1.0;
    let above = scene.pick_with_doors(Vec3::new(0.2, 5.0, 0.5), Vec3::NEG_Y, open);
    assert_eq!(above, None, "the body at y = 1 is nearer and no part");
    let below = scene.pick_with_doors(Vec3::new(0.2, -5.0, 0.5), Vec3::Y, open);
    assert_eq!(below, Some(Part::Drive(0)), "the door at y = 0 is nearer");
}

#[test]
fn hinging_doors_again_unhinges_nodes_no_longer_listed() {
    let mut scene = door_pick();
    scene.hinge_doors(&[]);
    let mut open = [0.0; DRIVES];
    open[0] = 1.0;
    let where_shut = scene.pick_with_doors(Vec3::new(0.2, 0.5, 5.0), Vec3::NEG_Z, open);
    assert_eq!(where_shut, Some(Part::Drive(0)));
}
