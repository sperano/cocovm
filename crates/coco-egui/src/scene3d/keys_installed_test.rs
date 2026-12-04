//! Key travel on the installed CoCo 3 model: every matrix position has a
//! key that moves, and each goes down by the assets' travel. Skips when
//! the bundle is absent, as the other installed-asset tests do.

use std::collections::HashSet;

use coco_core::keyboard::{COLS, ROWS};
use glam::Mat4;

use super::*;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::layout::{Placed, draw_nodes};
use crate::scene3d::model_loader::model_path;
use crate::scene3d::{ASSETS_DIR_ENV, Asset, assets_root};

/// The assets' key travel (`KEY_TRAVEL_METERS` in cocovm-3d-assets).
const TRAVEL_M: f32 = 0.004;
/// How far a pressed key may stray from straight down, in meters: the
/// keyboard is flat on the case.
const TOLERANCE_M: f32 = 1e-6;

/// The key nodes of the installed CoCo 3 alone, at the origin.
fn installed_coco3() -> Option<KeyNodes> {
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
    Some(KeyNodes::build(&[&model], &draws))
}

#[test]
fn every_key_of_the_installed_coco3_goes_straight_down_its_travel() {
    let Some(keys) = installed_coco3() else {
        eprintln!("skipped: the CoCo 3 model is not installed");
        return;
    };
    let mut positions = HashSet::new();
    for node in keys.nodes() {
        positions.insert(node.pos);
        let moved = node.down.w_axis - node.up.w_axis;
        assert!(
            moved.abs_diff_eq(glam::Vec4::NEG_Y * TRAVEL_M, TOLERANCE_M),
            "key {:?} moves by {moved}",
            node.pos
        );
        assert_eq!(node.down.x_axis, node.up.x_axis);
        assert_eq!(node.down.y_axis, node.up.y_axis);
        assert_eq!(node.down.z_axis, node.up.z_axis);
    }
    assert_eq!(positions.len(), ROWS * COLS, "every matrix position moves");
}
