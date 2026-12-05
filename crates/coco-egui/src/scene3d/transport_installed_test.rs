//! The installed CCR-81's clips pose the transport as its README says:
//! keys go down in 0.125 s, the counter's wheels show the reading, the
//! cassette rides on the door. Skips when the bundle is absent, as the
//! other installed-asset tests do.

use glam::{Mat4, Quat, Vec3};

use super::*;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::layout::{Placed, draw_nodes};
use crate::scene3d::model_loader::model_path;
use crate::scene3d::transport::{DOOR_HINGE_NODE, SUPPLY};
use crate::scene3d::{ASSETS_DIR_ENV, Asset, Device, FloorSpot, Placement, assets_root};

const EPSILON: f32 = 1e-4;
/// A key's press clip length (`radioshack-ccr81/README.md`).
const KEY_PRESS_SECONDS: f32 = 0.125;
/// The counter's wheels (`Counter | <place> wheel spin`), lowest place
/// first, and their places.
const WHEELS: [(&str, f32); 3] = [
    ("Counter | units wheel spin", 1.0),
    ("Counter | tens wheel spin", 10.0),
    ("Counter | hundreds wheel spin", 100.0),
];
/// A wheel's turn per digit, in degrees.
const DEGREES_PER_DIGIT: f32 = 36.0;

/// The installed CCR-81 alone at the origin, and its transport.
fn installed_ccr81() -> Option<(Model, TransportNodes)> {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    let path = model_path(&root, Asset::CCR81);
    if !path.is_file() {
        return None;
    }
    let model = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let placed = [Placed {
        root: Mat4::IDENTITY,
        carried: None,
    }];
    let draws = draw_nodes(&[&model], &placed);
    let spec = SceneSpec {
        devices: vec![Device {
            role: Role::Recorder,
            asset: Asset::CCR81,
            placement: Placement::Floor(FloorSpot { x: 0.0, z: 0.0 }),
        }],
        mounts: Vec::new(),
    };
    let nodes = TransportNodes::build(&spec, &[&model], &draws)?;
    Some((model, nodes))
}

/// The README's wheel steps for reading `c` at place `p`.
fn wheel_steps(c: f32, p: f32) -> f32 {
    let whole = (c / p).floor();
    whole + (c - p * whole - (p - 1.0)).clamp(0.0, 1.0)
}

/// How far `local` turns its node about X from rest, in degrees within
/// one turn.
fn degrees_about_x(local: &Transform, rest: &Transform) -> f32 {
    let turn = local.rotation * rest.rotation.inverse();
    let (axis, angle) = turn.to_axis_angle();
    (angle.to_degrees() * axis.dot(Vec3::X).signum()).rem_euclid(360.0)
}

#[test]
fn the_installed_ccr81_clips_time_the_keys_door_reels_and_counter() {
    let Some((_, nodes)) = installed_ccr81() else {
        eprintln!("skipped: the CCR-81 model is not installed");
        return;
    };
    let timings = nodes.timings();
    assert_eq!(timings.key_press, [KEY_PRESS_SECONDS; KEYS]);
    assert!(
        timings.door > KEY_PRESS_SECONDS,
        "the door opens after the tap"
    );
    for reel in [SUPPLY, TAKE_UP] {
        assert!(timings.play[reel] > 0.0, "reel {reel} plays forward");
        assert!(
            timings.rewind[reel] < -timings.play[reel],
            "and rewinds faster"
        );
        assert!(timings.fast_forward[reel] > timings.play[reel]);
        assert!(timings.reel_loop_turns[reel] > 0.0);
    }
    assert!(
        timings.play[TAKE_UP] > timings.play[SUPPLY],
        "the smaller pack turns faster"
    );
    let counts = timings.play[TAKE_UP] * 0.5;
    assert!((timings.counts_per_play_second - counts).abs() < EPSILON);
}

#[test]
fn the_installed_counter_wheels_show_the_reading_as_the_readme_says() {
    let Some((model, nodes)) = installed_ccr81() else {
        eprintln!("skipped: the CCR-81 model is not installed");
        return;
    };
    for reading in [142.0, 199.5, 999.0] {
        let pose = TransportPose {
            counter: reading,
            ..TransportPose::REST
        };
        let locals = nodes.locals(&pose);
        for (name, place) in WHEELS {
            let node = model.node(name).unwrap_or_else(|| panic!("{name}"));
            let shown = degrees_about_x(&locals[node], &model.nodes[node].local);
            let expected = (wheel_steps(reading, place) * DEGREES_PER_DIGIT).rem_euclid(360.0);
            let off = (shown - expected).abs();
            assert!(
                off < 0.1 || (360.0 - off) < 0.1,
                "{name} at {reading}: {shown}° not {expected}°"
            );
        }
    }
}

#[test]
fn the_installed_cassette_hides_with_its_reels_and_the_door_stays() {
    let Some((model, nodes)) = installed_ccr81() else {
        eprintln!("skipped: the CCR-81 model is not installed");
        return;
    };
    let hidden = TransportPose {
        cassette: false,
        ..TransportPose::REST
    };
    let changed = nodes.changed(&TransportPose::REST, &hidden);
    assert!(!changed.is_empty());
    assert!(changed.iter().all(|(_, world)| *world == Mat4::ZERO));
    let draws = draw_nodes(
        &[&model],
        &[Placed {
            root: Mat4::IDENTITY,
            carried: None,
        }],
    );
    for (slot, _) in &changed {
        let name = &model.nodes[draws[*slot].node].name;
        assert!(name.starts_with(CASSETTE_PREFIX), "{name} hides");
    }
    let door = model.node("Cassette door | smoked window").unwrap();
    assert!(changed.iter().all(|(slot, _)| draws[*slot].node != door));
}

#[test]
fn the_installed_door_opens_by_its_extra_and_takes_the_cassette() {
    let Some((model, nodes)) = installed_ccr81() else {
        eprintln!("skipped: the CCR-81 model is not installed");
        return;
    };
    let timings = nodes.timings();
    let open = TransportPose {
        door: timings.door,
        ..TransportPose::REST
    };
    let locals = nodes.locals(&open);
    let hinge = model.node(DOOR_HINGE_NODE).unwrap();
    let expected = model.nodes[hinge].extras["open_rotation_x_deg"]
        .as_f64()
        .unwrap() as f32;
    let turn = locals[hinge].rotation * model.nodes[hinge].local.rotation.inverse();
    let want = Quat::from_rotation_x(expected.to_radians());
    assert!(turn.abs_diff_eq(want, EPSILON), "{turn} is not {want}");
    let reel = model.node(REEL_NODES[TAKE_UP]).unwrap();
    assert_eq!(
        model.nodes[reel].parent,
        Some(hinge),
        "the reels ride the door"
    );
}
