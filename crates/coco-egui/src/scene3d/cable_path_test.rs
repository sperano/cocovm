use glam::Vec3;

use super::*;
use crate::scene3d::Role;
use crate::scene3d::cables::Anchor;

/// Points equal within float rounding of millimeter arithmetic.
const EPSILON: f32 = 1e-6;

fn close(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < EPSILON
}

#[test]
fn via_offset_turns_from_blender_to_gltf_axes() {
    let via = Via {
        anchor: Anchor::Device(Role::Computer),
        offset: [100.0, 200.0, 5.0],
    };
    // X stays, Blender back (+Y) is glTF −Z, the height is absolute.
    let point = via_point(&via, Vec3::new(1.0, 0.7, 2.0));
    assert!(close(point, Vec3::new(1.1, 0.005, 1.8)), "{point}");
}

#[test]
fn path_leaves_each_port_straight_out() {
    let start = EndPoint {
        position: Vec3::new(0.0, 0.05, 0.0),
        direction: Some(Vec3::NEG_Z),
    };
    let end = EndPoint {
        position: Vec3::new(1.0, 0.0, 0.0),
        direction: Some(Vec3::X),
    };
    let via = [Vec3::new(0.5, 0.0, -0.2)];
    assert_eq!(
        path(start, end, &via),
        [
            start.position,
            Vec3::new(0.0, 0.05, -LEAD_OUT),
            via[0],
            Vec3::new(1.0 + LEAD_OUT, 0.0, 0.0),
            end.position,
        ]
    );
}

#[test]
fn path_from_a_free_point_has_no_lead_out() {
    let free = EndPoint {
        position: Vec3::ZERO,
        direction: None,
    };
    assert_eq!(path(free, free, &[]), [Vec3::ZERO, Vec3::ZERO]);
}

#[test]
fn catmull_passes_through_every_point() {
    let points = [
        Vec3::ZERO,
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(3.0, 1.0, 2.0),
    ];
    let samples = catmull(&points);
    assert_eq!(samples.len(), (points.len() - 1) * PATH_SAMPLES + 1);
    for (index, point) in points.iter().enumerate() {
        assert!(
            close(samples[index * PATH_SAMPLES], *point),
            "point {index}"
        );
    }
}

#[test]
fn catmull_of_nothing_is_nothing() {
    assert_eq!(catmull(&[]), []);
}

#[test]
fn resting_lifts_what_dips_under_the_floor() {
    // A sharp drop into a floor run overshoots below it unclamped.
    let points = [
        Vec3::new(0.0, 0.1, 0.0),
        Vec3::new(0.0, 0.003, 0.01),
        Vec3::new(0.5, 0.003, 0.01),
    ];
    assert!(catmull(&points).iter().any(|p| p.y < 0.003));
    let samples = resting(&points, 0.003);
    assert!(samples.iter().all(|p| p.y >= 0.003));
    assert_eq!(samples.first(), Some(&points[0]));
    assert_eq!(samples.last(), Some(&points[2]));
}

#[test]
fn resting_drops_repeated_points() {
    let point = Vec3::new(0.0, 0.01, 0.0);
    assert_eq!(resting(&[point, point], 0.001), [point]);
}
