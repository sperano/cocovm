use glam::{Mat4, Vec3};

use super::*;
use crate::scene3d::test_scene::{DRIVES_AT, computer, fd502, multipak, spec, triangle};
use crate::scene3d::{Device, Mount, Placement};

const TOLERANCE: f32 = 1e-6;

fn models() -> [Model; 3] {
    [computer(), multipak(), fd502()]
}

fn refs(models: &[Model]) -> Vec<&Model> {
    models.iter().collect()
}

fn translation(matrix: Mat4) -> Vec3 {
    matrix.transform_point3(Vec3::ZERO)
}

fn assert_near(actual: Vec3, expected: Vec3) {
    assert!(
        actual.abs_diff_eq(expected, TOLERANCE),
        "{actual} is not {expected}"
    );
}

#[test]
fn floor_devices_stand_on_their_spots() {
    let models = models();
    let placed = place(&spec(), &refs(&models)).unwrap();
    assert_eq!(placed[0].root, Mat4::IDENTITY);
    assert_near(translation(placed[2].root), Vec3::new(0.44, 0.0, -0.12));
}

#[test]
fn a_mounted_device_brings_its_plug_onto_the_socket() {
    let models = models();
    let placed = place(&spec(), &refs(&models)).unwrap();
    // The slot at (0.2, 0.05, 0.1) less the edge at (-0.1, 0, 0).
    assert_near(translation(placed[1].root), Vec3::new(0.3, 0.05, 0.1));
    assert_eq!(placed[1].carried, None);
}

#[test]
fn a_carried_assembly_moves_from_its_floor_spot_into_the_socket() {
    let models = models();
    let placed = place(&spec(), &refs(&models)).unwrap();
    let carried = placed[2].carried.unwrap();
    assert_eq!(carried.node, 1);
    // Slot 1 is at (0.35, 0.07, 0.0) in the world; the edge sits at
    // (0.44 - 0.3, 0.01, -0.12) before the move.
    assert_near(carried.offset, Vec3::new(0.21, 0.06, 0.12));
}

#[test]
fn draw_nodes_move_only_the_carried_subtree() {
    let models = models();
    let models = refs(&models);
    let placed = place(&spec(), &models).unwrap();
    let draws = draw_nodes(&models, &placed);
    let at: Vec<(usize, Vec3)> = draws
        .iter()
        .map(|draw| (draw.model, translation(draw.world)))
        .collect();
    assert_eq!(
        at.len(),
        3,
        "the computer's body and the FD-502's two meshes"
    );
    assert_eq!(at[0], (0, Vec3::ZERO));
    // The controller's mesh lands where the edge's assembly went: slot 1
    // less the edge's 0.01 height.
    assert_eq!(at[1].0, 2);
    assert_near(at[1].1, Vec3::new(0.35, 0.06, 0.0));
    // The drive stays on its floor spot.
    assert_eq!(at[2].0, 2);
    assert_near(at[2].1, Vec3::new(DRIVES_AT.x, 0.0, DRIVES_AT.z));
    assert!(draws.iter().all(|draw| draw.mesh == 0));
    for draw in &draws {
        assert_eq!(draw.root, placed[draw.model].root, "model {}", draw.model);
    }
}

#[test]
fn a_missing_port_is_named_with_its_asset() {
    let mut models = models();
    models[0].nodes.truncate(1);
    models[0]
        .nodes
        .push(crate::scene3d::test_scene::node("x", Some(0), Vec3::ZERO));
    let error = place(&spec(), &refs(&models)).unwrap_err();
    assert_eq!(
        error,
        LayoutError::NoPort {
            asset: Asset::CoCo3,
            port: "cartridge slot"
        }
    );
    assert_eq!(
        error.to_string(),
        "3D model trs80-coco3 has no port \"cartridge slot\""
    );
}

#[test]
fn a_missing_carried_node_is_named_with_its_asset() {
    let mut models = models();
    models[2].nodes[1].name = "renamed".to_string();
    let error = place(&spec(), &refs(&models)).unwrap_err();
    assert_eq!(
        error,
        LayoutError::NoNode {
            asset: Asset::FD502,
            node: "FD-502 Controller | move assembly"
        }
    );
    assert_eq!(
        error.to_string(),
        "3D model tandy-fd502 has no node \"FD-502 Controller | move assembly\""
    );
}

#[test]
fn a_mount_into_an_absent_device_fails() {
    let models = models();
    let mut spec = spec();
    spec.mounts[0].socket.role = Role::Display;
    let error = place(&spec, &refs(&models)).unwrap_err();
    assert_eq!(error, LayoutError::NoDevice(Role::Display));
    assert_eq!(error.to_string(), "the scene has no Display");
}

#[test]
fn a_mounted_device_no_mount_places_fails() {
    let models = models();
    let mut spec = spec();
    spec.mounts.clear();
    let error = place(&spec, &refs(&models)).unwrap_err();
    assert_eq!(error, LayoutError::Unplaced(Role::MultiPak));
    assert_eq!(error.to_string(), "nothing places the MultiPak");
}

#[test]
fn a_socket_used_before_its_device_is_placed_fails() {
    let models = models();
    let mut spec = spec();
    spec.mounts.reverse();
    assert_eq!(
        place(&spec, &refs(&models)),
        Err(LayoutError::Unplaced(Role::MultiPak))
    );
}

#[test]
fn carrying_from_a_device_not_on_the_floor_fails() {
    let models = models();
    let mut spec = spec();
    spec.devices[2].placement = Placement::Mounted;
    assert_eq!(
        place(&spec, &refs(&models)),
        Err(LayoutError::Unplaced(Role::Drives))
    );
}

#[test]
fn a_floor_only_scene_has_no_mounts_to_resolve() {
    let models = [computer()];
    let spec = SceneSpec {
        devices: vec![Device {
            role: Role::Computer,
            asset: Asset::CoCo3,
            placement: Placement::Floor(crate::scene3d::FloorSpot { x: 1.0, z: 2.0 }),
        }],
        mounts: Vec::<Mount>::new(),
    };
    let placed = place(&spec, &refs(&models)).unwrap();
    assert_near(translation(placed[0].root), Vec3::new(1.0, 0.0, 2.0));
}

#[test]
fn scene_bounds_cover_every_drawn_mesh_where_it_is_drawn() {
    let models = models();
    let models = refs(&models);
    let placed = place(&spec(), &models).unwrap();
    let (min, max) = scene_bounds(&models, &draw_nodes(&models, &placed)).unwrap();
    // The computer's unit triangle at the origin, the FD-502's drive on
    // its floor spot, and its controller carried up to slot 1 at y 0.06
    // (counted at its modeled height, 0, the top would be 0).
    assert_near(min, Vec3::new(0.0, 0.0, -0.12));
    assert_near(max, Vec3::new(1.44, 0.06, 1.0));
}

#[test]
fn a_scene_without_geometry_has_no_bounds() {
    let models = [multipak()];
    let models = refs(&models);
    let placed = [Placed {
        root: Mat4::IDENTITY,
        carried: None,
    }];
    assert_eq!(scene_bounds(&models, &draw_nodes(&models, &placed)), None);
}

#[test]
fn scene_bounds_skip_primitives_that_are_not_drawn() {
    let mut model = computer();
    let mut far = triangle([[5.0, 5.0, 5.0], [6.0, 5.0, 5.0], [5.0, 5.0, 6.0]], None);
    far.indices.clear();
    model.meshes[0].primitives.push(far);
    let models = [model];
    let models = refs(&models);
    let placed = [Placed {
        root: Mat4::IDENTITY,
        carried: None,
    }];
    let bounds = scene_bounds(&models, &draw_nodes(&models, &placed));
    assert_eq!(bounds, Some((Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0))));
}

#[test]
fn node_bounds_cover_only_the_named_nodes_where_they_are_drawn() {
    let models = models();
    let models = refs(&models);
    let placed = place(&spec(), &models).unwrap();
    let draws = draw_nodes(&models, &placed);
    // The FD-502's drive alone, on its floor spot.
    let (min, max) = node_bounds(&models, &draws, "drive").unwrap();
    assert_near(min, Vec3::new(0.44, 0.0, -0.12));
    assert_near(max, Vec3::new(1.44, 0.0, 0.88));
    assert_eq!(node_bounds(&models, &draws, "no such node"), None);
}

/// The computer (model 0) with a mesh at the origin and another, its
/// triangle spanning 0..1 on X and Z, raised to `z` (node 3).
fn computer_with_mesh_at(z: f32) -> Model {
    let mut model = computer();
    model.nodes.push(crate::scene3d::test_scene::mesh_node(
        "lip",
        Some(0),
        Vec3::new(0.0, 0.0, z),
        0,
    ));
    model
}

#[test]
fn node_model_finds_the_model_drawing_the_node() {
    let models = models();
    let refs = refs(&models);
    let placed = place(&spec(), &refs).unwrap();
    let draws = draw_nodes(&refs, &placed);
    assert_eq!(node_model(&refs, &draws, "drive"), Some(2));
    assert_eq!(node_model(&refs, &draws, "body"), Some(0));
    assert_eq!(node_model(&refs, &draws, "absent"), None);
}

#[test]
fn front_z_is_the_model_s_frontmost_vertex_inside_the_footprint() {
    let models = [computer_with_mesh_at(0.5), multipak(), fd502()];
    let refs = refs(&models);
    let placed = place(&spec(), &refs).unwrap();
    let draws = draw_nodes(&refs, &placed);
    // Both computer meshes span z 0..1 at y = 0; the raised one 0.5..1.5.
    assert_eq!(
        front_z(&refs, &draws, 0, ([0.0, 0.0], [1.0, 0.0])),
        Some(1.5)
    );
    // Only the vertices at x = 0 fall inside: (0, 0, 0)/(0, 0, 1) and the
    // raised (0, 0, 0.5)/(0, 0, 1.5).
    assert_eq!(
        front_z(&refs, &draws, 0, ([-0.1, -0.1], [0.1, 0.1])),
        Some(1.5)
    );
    assert_eq!(front_z(&refs, &draws, 0, ([2.0, 2.0], [3.0, 3.0])), None);
}

#[test]
fn front_z_ignores_the_other_models() {
    let models = models();
    let refs = refs(&models);
    let placed = place(&spec(), &refs).unwrap();
    let draws = draw_nodes(&refs, &placed);
    // Over the FD-502 drive's near corners, (x, z) (0.44, -0.12) and
    // (0.44, 0.88): no vertex of the computer (x 0 or 1) falls there.
    let x = DRIVES_AT.x;
    let footprint = ([x - 0.01, -0.01], [x + 0.01, 0.01]);
    assert_eq!(
        front_z(&refs, &draws, 2, footprint),
        Some(DRIVES_AT.z + 1.0)
    );
    assert_eq!(front_z(&refs, &draws, 0, footprint), None);
}

#[test]
fn front_z_skips_primitives_that_are_not_drawn() {
    let mut model = computer();
    let mut near = triangle([[0.0, 0.0, 3.0], [1.0, 0.0, 3.0], [0.0, 0.0, 3.0]], None);
    near.indices.clear();
    model.meshes[0].primitives.push(near);
    let models = [model];
    let models = refs(&models);
    let placed = [Placed {
        root: Mat4::IDENTITY,
        carried: None,
    }];
    let draws = draw_nodes(&models, &placed);
    // The drawn triangle spans z 0..1; the undrawn one at z 3 is ignored.
    assert_eq!(
        front_z(&models, &draws, 0, ([-0.1, -0.1], [1.1, 0.1])),
        Some(1.0)
    );
}
