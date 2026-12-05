use glam::{Quat, Vec3, Vec4};

use super::*;

const EPSILON: f32 = 1e-5;

fn translation(interpolation: Interpolation) -> Channel {
    Channel {
        node: 0,
        property: Property::Translation,
        interpolation,
        times: vec![1.0, 2.0, 4.0],
        values: vec![
            Vec4::new(0.0, 0.0, 0.0, 0.0),
            Vec4::new(2.0, 0.0, 0.0, 0.0),
            Vec4::new(2.0, 4.0, 0.0, 0.0),
        ],
    }
}

/// A turn about +Y by `degrees`, as a channel value.
fn turn_y(degrees: f32) -> Vec4 {
    Vec4::from(Quat::from_rotation_y(degrees.to_radians()))
}

fn rotation(degrees: &[f32]) -> Channel {
    Channel {
        node: 1,
        property: Property::Rotation,
        interpolation: Interpolation::Linear,
        times: (0..degrees.len()).map(|i| i as f32).collect(),
        values: degrees.iter().map(|&d| turn_y(d)).collect(),
    }
}

#[test]
fn linear_channels_interpolate_and_hold_outside_their_keys() {
    let channel = translation(Interpolation::Linear);
    assert_eq!(channel.sample(0.0), Some(Vec4::ZERO));
    assert_eq!(channel.sample(1.5), Some(Vec4::new(1.0, 0.0, 0.0, 0.0)));
    assert_eq!(channel.sample(3.0), Some(Vec4::new(2.0, 2.0, 0.0, 0.0)));
    assert_eq!(channel.sample(9.0), Some(Vec4::new(2.0, 4.0, 0.0, 0.0)));
    assert_eq!(channel.duration(), 4.0);
}

#[test]
fn step_channels_hold_each_key_until_the_next() {
    let channel = translation(Interpolation::Step);
    assert_eq!(channel.sample(1.9), Some(Vec4::ZERO));
    assert_eq!(channel.sample(2.0), Some(Vec4::new(2.0, 0.0, 0.0, 0.0)));
}

#[test]
fn a_channel_without_keys_samples_nothing() {
    let channel = Channel {
        times: Vec::new(),
        values: Vec::new(),
        ..translation(Interpolation::Linear)
    };
    assert_eq!(channel.sample(1.0), None);
    assert_eq!(channel.duration(), 0.0);
}

#[test]
fn rotations_interpolate_spherically() {
    let channel = rotation(&[0.0, 90.0]);
    let halfway = Quat::from_vec4(channel.sample(0.5).unwrap());
    assert!(halfway.abs_diff_eq(Quat::from_rotation_y(45f32.to_radians()), EPSILON));
}

#[test]
fn applying_a_channel_sets_only_its_property() {
    let mut local = Transform {
        translation: Vec3::new(5.0, 6.0, 7.0),
        ..Transform::IDENTITY
    };
    rotation(&[0.0, 90.0]).apply(1.0, &mut local);
    assert_eq!(local.translation, Vec3::new(5.0, 6.0, 7.0));
    assert!(
        local
            .rotation
            .abs_diff_eq(Quat::from_rotation_y(90f32.to_radians()), EPSILON)
    );
    let scale = Channel {
        property: Property::Scale,
        ..translation(Interpolation::Linear)
    };
    scale.apply(4.0, &mut local);
    assert_eq!(local.scale, Vec3::new(2.0, 4.0, 0.0));
}

#[test]
fn turns_add_up_each_step_the_short_way_with_the_axis_sign() {
    // Two full turns counterclockwise about +Y, in 120° steps.
    let degrees: Vec<f32> = (0..=6).map(|i| i as f32 * 120.0).collect();
    let channel = rotation(&degrees);
    assert!((channel.turns(Vec3::Y) - 2.0).abs() < EPSILON);
    assert!((channel.turns(Vec3::NEG_Y) + 2.0).abs() < EPSILON);
    let backward: Vec<f32> = degrees.iter().map(|d| -d).collect();
    assert!((rotation(&backward).turns(Vec3::Y) + 2.0).abs() < EPSILON);
    // A 270° step counterclockwise is a 90° step clockwise the short way.
    assert!((rotation(&[0.0, 270.0]).turns(Vec3::Y) + 0.25).abs() < EPSILON);
    assert!((rotation(&[0.0, -270.0]).turns(Vec3::Y) - 0.25).abs() < EPSILON);
}

#[test]
fn a_translation_makes_no_turns() {
    assert_eq!(translation(Interpolation::Linear).turns(Vec3::Y), 0.0);
}

#[test]
fn clips_apply_the_channels_they_are_asked_for_to_their_nodes() {
    let clip = Clip {
        name: "move".to_string(),
        channels: vec![translation(Interpolation::Linear), rotation(&[0.0, 90.0])],
    };
    assert_eq!(clip.duration(), 4.0);
    assert!(clip.channel(1, Property::Rotation).is_some());
    assert!(clip.channel(1, Property::Translation).is_none());
    let mut locals = [Transform::IDENTITY; 2];
    clip.apply(2.0, &mut locals, |channel| channel.node == 0);
    assert_eq!(locals[0].translation, Vec3::new(2.0, 0.0, 0.0));
    assert_eq!(locals[1], Transform::IDENTITY);
    clip.apply(2.0, &mut locals, |_| true);
    assert!(
        locals[1]
            .rotation
            .abs_diff_eq(Quat::from_rotation_y(90f32.to_radians()), EPSILON)
    );
}

#[test]
fn a_channel_on_a_node_past_the_locals_is_ignored() {
    let clip = Clip {
        name: String::new(),
        channels: vec![Channel {
            node: 7,
            ..translation(Interpolation::Linear)
        }],
    };
    let mut locals = [Transform::IDENTITY; 2];
    clip.apply(2.0, &mut locals, |_| true);
    assert_eq!(locals, [Transform::IDENTITY; 2]);
}
