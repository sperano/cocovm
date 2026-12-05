//! A recorder for the transport tests, shaped like the CCR-81: a PLAY
//! key, STOP/EJECT, the cassette door with the cassette's take-up reel
//! riding on it, the counter's units wheel and a body, with the clips
//! that pose them.

use glam::{Quat, Vec3, Vec4};
use serde_json::json;

use super::clip::{Channel, Clip, Interpolation, Property};
use super::model::Model;
use super::test_scene::{mesh_node, node, unit_mesh};
use super::transport::{
    CLIP_COUNTS_PER_SECOND, COUNT_OFFSET, COUNTER_CLIP, COUNTER_NODE, COUNTS_PER_TAKE_UP_TURN,
    DOOR_CLIP, DOOR_HINGE_NODE, EJECT_KEY_NODE, REEL_NODES, REELS_PLAY_CLIP, REELS_REWIND_CLIP,
    TAKE_UP, key_clip,
};
use super::{Asset, Device, FloorSpot, Placement, Role, SceneSpec};

/// The draw slots of [`recorder`]'s mesh nodes, in node order: the PLAY
/// key's cap, the take-up hub, the door frame, STOP/EJECT's cap, the
/// counter's digits, the body.
pub const PLAY_SLOT: usize = 0;
pub const HUB_SLOT: usize = 1;
pub const FRAME_SLOT: usize = 2;
pub const EJECT_SLOT: usize = 3;
pub const DIGITS_SLOT: usize = 4;
pub const SLOTS: usize = 6;

pub const PLAY_HINGE: usize = 1;
pub const DOOR_HINGE: usize = 3;
pub const TAKE_UP_SPIN: usize = 4;
pub const EJECT_HINGE: usize = 7;
pub const COUNTER: usize = 9;
pub const UNITS_WHEEL: usize = 10;

/// How far a key turns down, and STOP/EJECT taps, in degrees.
pub const KEY_DEGREES: f32 = 9.0;
/// How far the door turns open, in degrees.
pub const DOOR_DEGREES: f32 = -24.0;
pub const KEY_PRESS_SECONDS: f32 = 0.125;
pub const DOOR_SECONDS: f32 = 0.5;
/// The play loop: two turns of the take-up reel in four seconds.
pub const PLAY_SECONDS: f32 = 4.0;
pub const PLAY_TURNS: f32 = 2.0;
/// The rewind loop: three turns back in one second.
pub const REWIND_TURNS: f32 = -3.0;
/// The counter's extras.
pub const CLIP_COUNTS: f32 = 24.0;
pub const COUNTS_PER_TURN: f32 = 0.5;
/// A wheel's turn per count, in degrees.
pub const DEGREES_PER_COUNT: f32 = 36.0;

/// A rotation about X by `degrees`, as a channel value.
pub fn turn_x(degrees: f32) -> Vec4 {
    Vec4::from(Quat::from_rotation_x(degrees.to_radians()))
}

/// A rotation about the reels' axis (glTF +Y) by `degrees`.
pub fn turn_reel(degrees: f32) -> Vec4 {
    Vec4::from(Quat::from_rotation_y(degrees.to_radians()))
}

fn rotation(node: usize, times: &[f32], values: Vec<Vec4>) -> Channel {
    Channel {
        node,
        property: Property::Rotation,
        interpolation: Interpolation::Linear,
        times: times.to_vec(),
        values,
    }
}

/// A clip `name` of `channels`.
fn clip(name: &str, channels: Vec<Channel>) -> Clip {
    Clip {
        name: name.to_string(),
        channels,
    }
}

/// `turns` turns of the take-up reel over `seconds`, in 120° steps.
fn reel_loop(name: &str, turns: f32, seconds: f32) -> Clip {
    let steps = (turns.abs() * 3.0) as usize;
    let times: Vec<f32> = (0..=steps)
        .map(|i| i as f32 * seconds / steps as f32)
        .collect();
    let step = 120f32.copysign(turns);
    let values = (0..=steps).map(|i| turn_reel(i as f32 * step)).collect();
    clip(name, vec![rotation(TAKE_UP_SPIN, &times, values)])
}

/// The recorder's clips.
fn clips() -> Vec<Clip> {
    let press = rotation(
        PLAY_HINGE,
        &[0.0, KEY_PRESS_SECONDS],
        vec![turn_x(0.0), turn_x(KEY_DEGREES)],
    );
    let door = rotation(
        DOOR_HINGE,
        &[0.0, KEY_PRESS_SECONDS, DOOR_SECONDS],
        vec![turn_x(0.0), turn_x(0.0), turn_x(DOOR_DEGREES)],
    );
    let tap = rotation(
        EJECT_HINGE,
        &[0.0, KEY_PRESS_SECONDS, 2.0 * KEY_PRESS_SECONDS],
        vec![turn_x(0.0), turn_x(KEY_DEGREES), turn_x(0.0)],
    );
    let count_times = [0.0, 1.0 / CLIP_COUNTS, 2.0 / CLIP_COUNTS];
    let counts = (0..3)
        .map(|i| turn_x(i as f32 * DEGREES_PER_COUNT))
        .collect();
    vec![
        clip(&key_clip("PLAY"), vec![press]),
        clip(DOOR_CLIP, vec![door, tap]),
        reel_loop(REELS_PLAY_CLIP, PLAY_TURNS, PLAY_SECONDS),
        reel_loop(REELS_REWIND_CLIP, REWIND_TURNS, 1.0),
        clip(
            COUNTER_CLIP,
            vec![rotation(UNITS_WHEEL, &count_times, counts)],
        ),
    ]
}

/// The recorder, its root at the origin.
pub fn recorder() -> Model {
    let mut counter = node(COUNTER_NODE, Some(0), Vec3::new(-0.05, 0.04, 0.06));
    counter.extras = json!({
        CLIP_COUNTS_PER_SECOND: CLIP_COUNTS,
        COUNTS_PER_TAKE_UP_TURN: COUNTS_PER_TURN,
        COUNT_OFFSET: 0.0,
    })
    .as_object()
    .unwrap()
    .clone();
    let nodes = vec![
        node("CCR-81 | move assembly", None, Vec3::ZERO),
        node("Key PLAY | hinge", Some(0), Vec3::new(-0.03, 0.04, 0.08)),
        mesh_node(
            "Key PLAY | cap",
            Some(PLAY_HINGE),
            Vec3::new(0.0, 0.0, 0.01),
            0,
        ),
        node(DOOR_HINGE_NODE, Some(0), Vec3::new(0.0, 0.04, -0.03)),
        node(
            REEL_NODES[TAKE_UP],
            Some(DOOR_HINGE),
            Vec3::new(0.02, -0.01, 0.04),
        ),
        mesh_node(
            "Cassette | take-up hub",
            Some(TAKE_UP_SPIN),
            Vec3::new(0.01, 0.0, 0.0),
            0,
        ),
        mesh_node(
            "Cassette door | frame",
            Some(DOOR_HINGE),
            Vec3::new(0.0, 0.0, 0.05),
            0,
        ),
        node(EJECT_KEY_NODE, Some(0), Vec3::new(0.025, 0.04, 0.08)),
        mesh_node(
            "Key STOP-EJECT | cap",
            Some(EJECT_HINGE),
            Vec3::new(0.0, 0.0, 0.01),
            0,
        ),
        counter,
        node(
            "Counter | units wheel spin",
            Some(COUNTER),
            Vec3::new(0.005, 0.0, 0.0),
        ),
        mesh_node(
            "Counter | units digits",
            Some(UNITS_WHEEL),
            Vec3::new(0.0, 0.0, 0.002),
            0,
        ),
        mesh_node("Body", Some(0), Vec3::ZERO, 0),
    ];
    Model {
        nodes,
        roots: vec![0],
        meshes: vec![unit_mesh(None)],
        clips: clips(),
        ..Model::default()
    }
}

/// A scene of the recorder alone, on the origin.
pub fn recorder_spec() -> SceneSpec {
    SceneSpec {
        devices: vec![Device {
            role: Role::Recorder,
            asset: Asset::CCR81,
            placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
        }],
        mounts: Vec::new(),
    }
}
