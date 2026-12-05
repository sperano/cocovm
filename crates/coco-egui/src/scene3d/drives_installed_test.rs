//! The drive front of the installed FD-502 model: drive 0's door turns
//! open out of the face, and drive 0 has a lens to light. Skips when the
//! bundle is absent, as the other installed-asset tests do.

use glam::Mat4;

use super::*;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::layout::{Placed, draw_nodes};
use crate::scene3d::model_loader::model_path;
use crate::scene3d::{ASSETS_DIR_ENV, Asset, assets_root};

/// How far out of the face (glTF +Z) the open door's mesh origin must
/// come, in meters: the latch is 19 mm long (`LATCH_LENGTH` in
/// `tandy-fd502/drive.py`), and its origin sits about halfway down it.
const MIN_SWING_OUT_M: f32 = 0.005;

/// The drive nodes of the installed FD-502 alone, at the origin.
fn installed_fd502() -> Option<DriveNodes> {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    let path = model_path(&root, Asset::FD502);
    if !path.is_file() {
        return None;
    }
    let model = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let placed = [Placed {
        root: Mat4::IDENTITY,
        carried: None,
    }];
    let draws = draw_nodes(&[&model], &placed);
    Some(DriveNodes::build(&[&model], &draws))
}

#[test]
fn the_installed_fd502_door_swings_out_of_the_face_and_drive_0_has_a_lens() {
    let Some(nodes) = installed_fd502() else {
        eprintln!("skipped: the FD-502 model is not installed");
        return;
    };
    assert!(!nodes.doors().is_empty(), "drive 0's door turns");
    for door in nodes.doors() {
        assert_eq!(door.drive, 0);
        let shut = door.world(0.0).w_axis;
        let open = door.world(1.0).w_axis;
        assert!(
            open.z - shut.z > MIN_SWING_OUT_M,
            "slot {} goes from {shut} to {open}",
            door.slot
        );
    }
    let lenses: Vec<usize> = nodes.lenses().iter().map(|lens| lens.drive).collect();
    assert_eq!(lenses, [0], "one lens, drive 0's");
}
