//! Picking on the installed CoCo 3 model: every key of its keyboard and
//! its power switch are parts, and a ray onto each hits it. Skips when the
//! bundle is absent, as the other installed-asset tests do.

use std::collections::HashSet;

use coco_core::keyboard::{COLS, ROWS};
use glam::Mat4;

use super::*;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::layout::{Placed, draw_nodes};
use crate::scene3d::model_loader::model_path;
use crate::scene3d::{ASSETS_DIR_ENV, Asset, assets_root};

/// How far from a part's box the test rays start, in meters.
const RAY_START_M: f32 = 0.05;

/// The installed CoCo 3 alone, at the origin.
fn installed_coco3() -> Option<PickScene> {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    let path = model_path(&root, Asset::CoCo3);
    if !path.is_file() {
        return None;
    }
    let model = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let placed = [Placed {
        root: Mat4::IDENTITY,
        carried: None,
    }];
    let draws = draw_nodes(&[&model], &placed);
    Some(PickScene::build(&[&model], &draws))
}

/// The box around every node of `part`.
fn part_bounds(scene: &PickScene, part: Part) -> Option<(Vec3, Vec3)> {
    let nodes = scene.nodes.iter().filter(|node| node.part == Some(part));
    nodes
        .map(|node| node.bounds)
        .reduce(|(low, high), (min, max)| (low.min(min), high.max(max)))
}

#[test]
fn every_key_of_the_installed_coco3_is_hit_from_above() {
    let Some(scene) = installed_coco3() else {
        eprintln!("skipped: the CoCo 3 model is not installed");
        return;
    };
    // Node by node: the two SHIFT keys share one matrix position.
    let mut keys = HashSet::new();
    for node in &scene.nodes {
        let Some(part @ Part::Key(pos)) = node.part else {
            continue;
        };
        keys.insert(pos);
        let (low, high) = node.bounds;
        let center = (low + high) / 2.0;
        let above = Vec3::new(center.x, high.y + RAY_START_M, center.z);
        assert_eq!(scene.pick(above, Vec3::NEG_Y), Some(part));
    }
    assert_eq!(keys.len(), ROWS * COLS, "every matrix position has a key");
}

#[test]
fn the_installed_coco3_s_power_switch_is_hit_from_behind() {
    let Some(scene) = installed_coco3() else {
        eprintln!("skipped: the CoCo 3 model is not installed");
        return;
    };
    let (low, high) = part_bounds(&scene, Part::PowerSwitch).expect("a power switch");
    let center = (low + high) / 2.0;
    // Devices face +Z: the rear panel faces -Z.
    let behind = Vec3::new(center.x, center.y, low.z - RAY_START_M);
    assert_eq!(scene.pick(behind, Vec3::Z), Some(Part::PowerSwitch));
}
