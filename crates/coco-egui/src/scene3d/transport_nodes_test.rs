use glam::{Mat4, Vec3};

use super::*;
use crate::scene3d::test_recorder::*;
use crate::scene3d::test_scene::{computer, modeled_draws};
use crate::scene3d::transport::{FAST_FORWARD, PLAY, SUPPLY};

const EPSILON: f32 = 1e-5;

/// [`recorder_spec`] with its one device as `role`.
fn spec(role: Role) -> SceneSpec {
    let mut spec = recorder_spec();
    spec.devices[0].role = role;
    spec
}

fn nodes() -> TransportNodes {
    let model = recorder();
    TransportNodes::build(&spec(Role::Recorder), &[&model], &modeled_draws(&model)).unwrap()
}

fn at(x: f32, y: f32, z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z))
}

fn turned_x(degrees: f32) -> Mat4 {
    Mat4::from_rotation_x(degrees.to_radians())
}

/// The door frame and hinge with the door turned `degrees`.
fn hinge(degrees: f32) -> Mat4 {
    at(0.0, 0.04, -0.03) * turned_x(degrees)
}

/// The only slot of `changed`, which must be `slot`.
fn only(changed: Vec<(usize, Mat4)>, slot: usize) -> Mat4 {
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(changed[0].0, slot);
    changed[0].1
}

fn assert_mat(actual: Mat4, expected: Mat4) {
    assert!(
        actual.abs_diff_eq(expected, EPSILON),
        "{actual} is not {expected}"
    );
}

fn slots(changed: &[(usize, Mat4)]) -> Vec<usize> {
    changed.iter().map(|(slot, _)| *slot).collect()
}

#[test]
fn a_scene_without_a_recorder_has_no_transport() {
    let model = computer();
    let draws = modeled_draws(&model);
    assert!(TransportNodes::build(&spec(Role::Computer), &[&model], &draws).is_none());
}

#[test]
fn the_timings_come_from_the_clips_and_the_counter_s_extras() {
    let timings = nodes().timings();
    let mut keys = [0.0; KEYS];
    keys[PLAY] = KEY_PRESS_SECONDS;
    assert_eq!(timings.key_press, keys);
    assert_eq!(timings.door, DOOR_SECONDS);
    assert_eq!(timings.reel_loop_turns[SUPPLY], 0.0, "no supply reel");
    assert!((timings.reel_loop_turns[TAKE_UP] - PLAY_TURNS).abs() < EPSILON);
    assert!((timings.play[TAKE_UP] - PLAY_TURNS / PLAY_SECONDS).abs() < EPSILON);
    assert!((timings.rewind[TAKE_UP] - REWIND_TURNS).abs() < EPSILON);
    assert_eq!(timings.fast_forward, [0.0; REELS], "no fast-forward clip");
    let counts = PLAY_TURNS / PLAY_SECONDS * COUNTS_PER_TURN;
    assert!((timings.counts_per_play_second - counts).abs() < EPSILON);
    assert_eq!(timings.key_press[FAST_FORWARD], 0.0);
}

#[test]
fn the_rest_pose_changes_nothing() {
    let nodes = nodes();
    assert!(
        nodes
            .changed(&TransportPose::REST, &TransportPose::REST)
            .is_empty()
    );
}

#[test]
fn a_pressed_key_turns_only_its_own_nodes() {
    let mut pose = TransportPose::REST;
    pose.keys[PLAY] = KEY_PRESS_SECONDS;
    let world = only(nodes().changed(&TransportPose::REST, &pose), PLAY_SLOT);
    let expected = at(-0.03, 0.04, 0.08) * turned_x(KEY_DEGREES) * at(0.0, 0.0, 0.01);
    assert_mat(world, expected);
}

#[test]
fn the_door_turns_with_the_cassette_on_it_and_taps_eject_only_opening() {
    let shutting = TransportPose {
        door: (KEY_PRESS_SECONDS + DOOR_SECONDS) / 2.0,
        ..TransportPose::REST
    };
    let changed = nodes().changed(&TransportPose::REST, &shutting);
    assert_eq!(slots(&changed), [HUB_SLOT, FRAME_SLOT]);
    let door = hinge(DOOR_DEGREES / 2.0);
    assert_mat(changed[1].1, door * at(0.0, 0.0, 0.05));
    let hub = door * at(0.02, -0.01, 0.04) * at(0.01, 0.0, 0.0);
    assert_mat(changed[0].1, hub);
    let opening = TransportPose {
        door: KEY_PRESS_SECONDS,
        eject_tap: true,
        ..TransportPose::REST
    };
    let tap = only(nodes().changed(&TransportPose::REST, &opening), EJECT_SLOT);
    let expected = at(0.025, 0.04, 0.08) * turned_x(KEY_DEGREES) * at(0.0, 0.0, 0.01);
    assert_mat(tap, expected);
}

#[test]
fn a_reel_phase_picks_its_point_in_the_play_loop() {
    let pose = TransportPose {
        // A quarter of the loop: one second, half a turn.
        reels: [0.0, 0.25],
        ..TransportPose::REST
    };
    let world = only(nodes().changed(&TransportPose::REST, &pose), HUB_SLOT);
    let spin = Mat4::from_rotation_y(180f32.to_radians());
    let expected = hinge(0.0) * at(0.02, -0.01, 0.04) * spin * at(0.01, 0.0, 0.0);
    assert_mat(world, expected);
    let wrapped = TransportPose {
        reels: [0.0, 1.25],
        ..TransportPose::REST
    };
    let world = only(nodes().changed(&TransportPose::REST, &wrapped), HUB_SLOT);
    assert_mat(world, expected);
}

#[test]
fn the_counter_holds_its_clip_at_the_reading_and_wraps_at_a_thousand() {
    let digits = |reading: f32| {
        let pose = TransportPose {
            counter: reading,
            ..TransportPose::REST
        };
        only(nodes().changed(&TransportPose::REST, &pose), DIGITS_SLOT)
    };
    let wheel = |degrees: f32| {
        at(-0.05, 0.04, 0.06) * at(0.005, 0.0, 0.0) * turned_x(degrees) * at(0.0, 0.0, 0.002)
    };
    assert_mat(digits(1.5), wheel(1.5 * DEGREES_PER_COUNT));
    assert_mat(digits(1001.5), wheel(1.5 * DEGREES_PER_COUNT));
    assert_mat(digits(-998.5), wheel(1.5 * DEGREES_PER_COUNT));
}

#[test]
fn the_counter_offset_adds_to_the_reading() {
    let mut model = recorder();
    model.nodes[COUNTER].extras[COUNT_OFFSET] = serde_json::json!(1.0);
    let draws = modeled_draws(&model);
    let nodes = TransportNodes::build(&spec(Role::Recorder), &[&model], &draws).unwrap();
    let pose = TransportPose {
        counter: 0.5,
        ..TransportPose::REST
    };
    let world = only(nodes.changed(&TransportPose::REST, &pose), DIGITS_SLOT);
    let wheel = at(-0.05, 0.04, 0.06) * at(0.005, 0.0, 0.0) * turned_x(1.5 * DEGREES_PER_COUNT);
    assert_mat(world, wheel * at(0.0, 0.0, 0.002));
}

#[test]
fn a_counter_without_a_clip_rate_stays_put() {
    let mut model = recorder();
    model.nodes[COUNTER].extras[CLIP_COUNTS_PER_SECOND] = serde_json::json!(0.0);
    let draws = modeled_draws(&model);
    let nodes = TransportNodes::build(&spec(Role::Recorder), &[&model], &draws).unwrap();
    let pose = TransportPose {
        counter: 1.0,
        ..TransportPose::REST
    };
    assert!(nodes.changed(&TransportPose::REST, &pose).is_empty());
}

/// [`TransportNodes`] of the recorder after `edit` changes its take-up
/// reel's play loop channel.
fn with_play_loop(edit: impl FnOnce(&mut Channel)) -> TransportNodes {
    let mut model = recorder();
    let clip = model
        .clips
        .iter_mut()
        .find(|clip| clip.name == REELS_PLAY_CLIP)
        .unwrap();
    edit(&mut clip.channels[0]);
    let draws = modeled_draws(&model);
    TransportNodes::build(&spec(Role::Recorder), &[&model], &draws).unwrap()
}

/// A reel phase of half its loop moves nothing on `nodes`.
fn assert_reel_rests(nodes: &TransportNodes) {
    let pose = TransportPose {
        reels: [0.0, 0.5],
        ..TransportPose::REST
    };
    assert!(nodes.changed(&TransportPose::REST, &pose).is_empty());
}

#[test]
fn a_play_loop_without_turns_leaves_the_reel_at_rest() {
    let nodes = with_play_loop(|channel| channel.values.fill(turn_reel(0.0)));
    let timings = nodes.timings();
    assert_eq!(timings.reel_loop_turns[TAKE_UP], 0.0);
    assert_eq!(timings.play[TAKE_UP], 0.0);
    assert_reel_rests(&nodes);
}

#[test]
fn a_play_loop_without_length_leaves_the_reel_at_rest() {
    let nodes = with_play_loop(|channel| channel.times.fill(0.0));
    let timings = nodes.timings();
    assert_eq!(timings.reel_loop_turns[TAKE_UP], 0.0);
    assert_eq!(timings.play[TAKE_UP], 0.0);
    assert_reel_rests(&nodes);
}

#[test]
fn a_hidden_cassette_draws_zero_and_comes_back_where_it_was() {
    let hidden = TransportPose {
        cassette: false,
        ..TransportPose::REST
    };
    let nodes = nodes();
    let world = only(nodes.changed(&TransportPose::REST, &hidden), HUB_SLOT);
    assert_eq!(world, Mat4::ZERO);
    let world = only(nodes.changed(&hidden, &TransportPose::REST), HUB_SLOT);
    assert_mat(
        world,
        hinge(0.0) * at(0.02, -0.01, 0.04) * at(0.01, 0.0, 0.0),
    );
    let turning = TransportPose {
        reels: [0.0, 0.25],
        ..hidden
    };
    let world = only(nodes.changed(&hidden, &turning), HUB_SLOT);
    assert_eq!(world, Mat4::ZERO, "a hidden reel stays hidden");
}

#[test]
fn the_recorder_s_root_places_what_moves() {
    let model = recorder();
    let root = at(1.0, 0.0, 0.0);
    let draws: Vec<DrawNode> = modeled_draws(&model)
        .into_iter()
        .map(|draw| DrawNode {
            root,
            world: root * draw.world,
            ..draw
        })
        .collect();
    let nodes = TransportNodes::build(&spec(Role::Recorder), &[&model], &draws).unwrap();
    let mut pose = TransportPose::REST;
    pose.keys[PLAY] = KEY_PRESS_SECONDS;
    let world = only(nodes.changed(&TransportPose::REST, &pose), PLAY_SLOT);
    let expected = root * at(-0.03, 0.04, 0.08) * turned_x(KEY_DEGREES) * at(0.0, 0.0, 0.01);
    assert_mat(world, expected);
}
