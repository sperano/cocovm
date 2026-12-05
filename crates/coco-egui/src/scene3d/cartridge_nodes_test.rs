use glam::{Mat4, Vec3};

use super::*;
use crate::scene3d::Device;
use crate::scene3d::layout::{draw_nodes, place};
use crate::scene3d::test_cartridge::{CARTRIDGE_DEPTH_M, cartridge, cartridge_spec};
use crate::scene3d::test_scene::{computer, spec as multipak_spec};

const TOLERANCE: f32 = 1e-6;

fn assert_near(actual: Vec3, expected: Vec3) {
    assert!(
        actual.abs_diff_eq(expected, TOLERANCE),
        "{actual} is not {expected}"
    );
}

/// The slot cartridge of [`cartridge_spec`] and its draw nodes.
fn built() -> (CartridgeNodes, Vec<DrawNode>) {
    let models = [computer(), cartridge()];
    let models: Vec<&Model> = models.iter().collect();
    let spec = cartridge_spec();
    let placed = place(&spec, &models).unwrap();
    let draws = draw_nodes(&models, &placed);
    let nodes = CartridgeNodes::build(&spec, &models, &draws).expect("a slot cartridge");
    (nodes, draws)
}

#[test]
fn the_nodes_are_the_cartridge_s_draw_nodes_seated() {
    let (nodes, draws) = built();
    // The computer's body is slot 0, the cartridge's shell slot 1.
    assert_eq!(nodes.slots(), [1]);
    let node = nodes.iter().next().unwrap();
    assert_eq!(node.seated, draws[1].world);
    assert_eq!(nodes.world(node, Pose::SEATED), draws[1].world);
}

#[test]
fn it_slides_out_of_the_slot_s_face_past_its_insert_depth() {
    let (nodes, _) = built();
    // The slot faces right (+X).
    let travel = CARTRIDGE_DEPTH_M + EJECT_CLEARANCE_M;
    assert_near(nodes.travel(), Vec3::X * travel);
    let node = nodes.iter().next().unwrap();
    let half = nodes.world(node, Pose::Out(0.5));
    let moved = half.transform_point3(Vec3::ZERO) - node.seated.transform_point3(Vec3::ZERO);
    assert_near(moved, Vec3::X * travel / 2.0);
}

#[test]
fn a_hidden_cartridge_collapses_to_a_point() {
    let (nodes, _) = built();
    let node = nodes.iter().next().unwrap();
    assert_eq!(nodes.world(node, Pose::Hidden), Mat4::ZERO);
}

#[test]
fn the_slot_box_spans_the_mouth_with_the_cartridge_s_width() {
    let (nodes, _) = built();
    let (low, high) = nodes.slot_box();
    // The slot's face is at x 0.2; the seated shell spans z 0.07 to 0.13
    // at y 0.05 (lying flat, its tip pointing left into the slot).
    assert_near(low, Vec3::new(0.2 - SLOT_INSET_M, 0.05, 0.07));
    assert_near(high, Vec3::new(0.2 + SLOT_REACH_M, 0.05, 0.13));
}

#[test]
fn a_scene_without_a_slot_cartridge_has_none() {
    let models = [computer()];
    let models: Vec<&Model> = models.iter().collect();
    let mut spec = cartridge_spec();
    spec.devices.truncate(1);
    spec.mounts.clear();
    let placed = place(&spec, &models).unwrap();
    let draws = draw_nodes(&models, &placed);
    assert_eq!(CartridgeNodes::build(&spec, &models, &draws), None);
}

#[test]
fn a_rom_pak_in_a_multipak_slot_is_not_built() {
    let models = [
        computer(),
        crate::scene3d::test_scene::multipak(),
        crate::scene3d::test_scene::fd502(),
        cartridge(),
    ];
    let models: Vec<&Model> = models.iter().collect();
    let mut spec = multipak_spec();
    spec.devices.push(Device {
        role: Role::Cartridge,
        asset: crate::scene3d::Asset::PredatorCartridge,
        placement: crate::scene3d::Placement::Mounted,
    });
    let mut into_mpi = cartridge_spec().mounts[0];
    into_mpi.socket = crate::scene3d::PortRef {
        role: Role::MultiPak,
        port: "slot 1",
    };
    // The FD-502 controller leaves slot 1 to the pak.
    spec.mounts[1] = into_mpi;
    let placed = place(&spec, &models).unwrap();
    let draws = draw_nodes(&models, &placed);
    assert_eq!(CartridgeNodes::build(&spec, &models, &draws), None);
}

/// The cartridge's seated box for the [`slot_box`] cuts: 0.1 to 0.3 on
/// every axis.
const SEATED_BOX: (Vec3, Vec3) = (Vec3::splat(0.1), Vec3::splat(0.3));

#[test]
fn a_slot_facing_minus_x_reaches_out_toward_minus_x() {
    let face = Vec3::new(0.15, 0.2, 0.2);
    let (low, high) = slot_box(SEATED_BOX, face, Vec3::NEG_X);
    assert_near(low, Vec3::new(0.15 - SLOT_REACH_M, 0.1, 0.1));
    assert_near(high, Vec3::new(0.15 + SLOT_INSET_M, 0.3, 0.3));
}

/// The slab is cut along the axis nearest the way out, here Z for a slot
/// facing mostly +Z.
#[test]
fn a_slot_facing_mostly_plus_z_is_cut_along_z() {
    let face = Vec3::new(0.2, 0.2, 0.25);
    let leaving = Vec3::new(0.3, 0.0, 1.0).normalize();
    let (low, high) = slot_box(SEATED_BOX, face, leaving);
    assert_near(low, Vec3::new(0.1, 0.1, 0.25 - SLOT_INSET_M));
    assert_near(high, Vec3::new(0.3, 0.3, 0.25 + SLOT_REACH_M));
}
