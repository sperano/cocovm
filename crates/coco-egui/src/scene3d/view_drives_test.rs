//! The FD-502's drives under the pointer and in time: a click on a
//! drive's front presses that drive, and a door swings once its drive's
//! disk goes in or out.

use std::sync::Arc;

use glam::Vec3;

use super::input_tests::{MIDDLE, Pointer};
use super::tests::coco3;
use crate::scene3d::doors::SWING_SECONDS;
use crate::scene3d::interact::Action;
use crate::scene3d::model::{Mesh, Model};
use crate::scene3d::orbit::SceneGeometry;
use crate::scene3d::pick::{Part, PickScene};
use crate::scene3d::test_scene::{mesh_node, modeled_draws, square};

/// A frame past the end of a swing.
const PAST_A_SWING: f64 = SWING_SECONDS as f64 * 1.5;

/// A wall across the middle of the window that is drive 1's front.
fn drive_wall() -> SceneGeometry {
    let model = Model {
        nodes: vec![mesh_node("Drive 1 | lower bezel", None, Vec3::ZERO, 0)],
        roots: vec![0],
        meshes: vec![Mesh {
            primitives: vec![square(0.0)],
        }],
        ..Model::default()
    };
    let pick = PickScene::build(&[&model], &modeled_draws(&model));
    SceneGeometry {
        bounds: Some((Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0))),
        screen: None,
        pick: Some(Arc::new(pick)),
        transport: None,
    }
}

fn pointer() -> Pointer {
    let mut pointer = Pointer::opened(&coco3(), drive_wall());
    // egui hit-tests against the widgets of the frame before.
    pointer.frame(Vec::new());
    pointer
}

#[test]
fn clicking_a_drive_presses_and_releases_that_drive() {
    let mut pointer = pointer();
    pointer.moved(MIDDLE.0, MIDDLE.1);
    assert_eq!(pointer.view.highlight(), Some(Part::Drive(1)));
    let pressed = pointer.button(MIDDLE.0, MIDDLE.1, true);
    assert_eq!(pressed.actions, [Action::Press(Part::Drive(1))]);
    let released = pointer.button(MIDDLE.0, MIDDLE.1, false);
    assert_eq!(released.actions, [Action::Release(Part::Drive(1))]);
}

#[test]
fn a_disk_going_in_swings_the_door_until_it_is_shut() {
    let mut pointer = pointer();
    let empty = pointer.machine.drives.loaded;
    assert!(!pointer.view.doors.swinging(empty), "empty and open");
    pointer.machine.drives.loaded[0] = true;
    let loaded = pointer.machine.drives.loaded;
    pointer.frame(Vec::new());
    assert!(pointer.view.doors.swinging(loaded));
    pointer.frame_after(PAST_A_SWING, Vec::new());
    assert!(!pointer.view.doors.swinging(loaded), "shut");
}
