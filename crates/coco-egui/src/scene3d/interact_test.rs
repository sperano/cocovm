use super::*;
use crate::scene3d::orbit::MIN_PITCH;
use crate::scene3d::test_door::door_geometry;
use crate::scene3d::test_scene::key_wall_geometry;

const A: Part = Part::Key((0, 1));
const B: Part = Part::Key((0, 2));
const ASPECT: f32 = 4.0 / 3.0;
/// Every drive door shut.
const SHUT: [f32; DRIVES] = [0.0; DRIVES];

#[test]
fn pressing_a_part_holds_it_until_the_button_comes_up() {
    let mut interaction = Interaction::default();
    interaction.hover(Some(A));
    assert_eq!(interaction.press(Some(A)), Some(Action::Press(A)));
    assert!(interaction.holding());
    // Wherever the pointer goes, the held part stays lit…
    interaction.hover(Some(B));
    assert_eq!(interaction.highlight(), Some(A));
    // …and the release is the held part's.
    assert_eq!(interaction.release(), Some(Action::Release(A)));
    assert!(!interaction.holding());
    assert_eq!(interaction.highlight(), Some(B));
}

#[test]
fn letting_go_drops_the_held_part_without_a_release() {
    let mut interaction = Interaction::default();
    interaction.press(Some(A));
    interaction.hover(Some(B));
    interaction.let_go();
    assert!(!interaction.holding());
    assert_eq!(interaction.highlight(), Some(B));
    assert_eq!(interaction.release(), None);
}

#[test]
fn a_second_press_while_holding_presses_nothing() {
    let mut interaction = Interaction::default();
    interaction.press(Some(A));
    assert_eq!(interaction.press(Some(B)), None);
    assert_eq!(interaction.release(), Some(Action::Release(A)));
}

#[test]
fn pressing_off_the_parts_holds_nothing_and_releases_nothing() {
    let mut interaction = Interaction::default();
    assert_eq!(interaction.press(None), None);
    assert!(!interaction.holding());
    assert_eq!(interaction.release(), None);
}

#[test]
fn the_hovered_part_lights_up_while_none_is_held() {
    let mut interaction = Interaction::default();
    assert_eq!(interaction.highlight(), None);
    interaction.hover(Some(B));
    assert_eq!(interaction.highlight(), Some(B));
    interaction.hover(None);
    assert_eq!(interaction.highlight(), None);
}

#[test]
fn the_part_at_the_middle_is_the_one_the_camera_looks_at() {
    let mut interaction = Interaction::default();
    let geometry = key_wall_geometry((0, 1));
    let orbit = Orbit::default();
    assert_eq!(
        interaction.part_at(&geometry, orbit, ASPECT, Vec2::ZERO, SHUT),
        Some(A)
    );
    // The corner looks past the key.
    let corner = Vec2::new(-0.95, 0.95);
    assert_eq!(
        interaction.part_at(&geometry, orbit, ASPECT, corner, SHUT),
        None
    );
}

#[test]
fn nothing_is_picked_before_the_scene_is_ready() {
    let mut interaction = Interaction::default();
    let geometry = SceneGeometry {
        pick: None,
        ..key_wall_geometry((0, 1))
    };
    let part = interaction.part_at(&geometry, Orbit::default(), ASPECT, Vec2::ZERO, SHUT);
    assert_eq!(part, None);
}

#[test]
fn a_new_scene_is_picked_afresh_at_the_same_spot() {
    let mut interaction = Interaction::default();
    let orbit = Orbit::default();
    let first = key_wall_geometry((0, 1));
    interaction.part_at(&first, orbit, ASPECT, Vec2::ZERO, SHUT);
    // Equal bounds, same pointer and camera: only the scene differs.
    let second = key_wall_geometry((0, 2));
    let part = interaction.part_at(&second, orbit, ASPECT, Vec2::ZERO, SHUT);
    assert_eq!(part, Some(B));
}

#[test]
fn a_turned_camera_is_picked_afresh() {
    let mut interaction = Interaction::default();
    let geometry = key_wall_geometry((0, 1));
    let ndc = Vec2::new(0.0, 0.8);
    let orbit = Orbit::default();
    assert_eq!(
        interaction.part_at(&geometry, orbit, ASPECT, ndc, SHUT),
        None
    );
    // Zoomed in, the same spot of the window lands on the key.
    let closer = Orbit { zoom: 0.5, ..orbit };
    assert_eq!(
        interaction.part_at(&geometry, closer, ASPECT, ndc, SHUT),
        Some(A)
    );
}

#[test]
fn a_door_swung_open_is_picked_afresh_at_the_same_spot() {
    let mut interaction = Interaction::default();
    let geometry = door_geometry();
    // Nearly level, the ray below the middle meets the shut door below
    // its hinge; it crosses the hinge's height far in front of the open
    // door, which lies flat there.
    let orbit = Orbit {
        yaw: 0.0,
        pitch: MIN_PITCH,
        ..Orbit::default()
    };
    let ndc = Vec2::new(0.0, -0.5);
    let shut = interaction.part_at(&geometry, orbit, ASPECT, ndc, SHUT);
    assert_eq!(shut, Some(Part::Drive(0)));
    let mut open = SHUT;
    open[0] = 1.0;
    let part = interaction.part_at(&geometry, orbit, ASPECT, ndc, open);
    assert_eq!(part, None);
}
