use glam::{Vec3, Vec4Swizzles};

use super::*;

const TOLERANCE: f32 = 1e-5;
const WIDE: f32 = 16.0 / 9.0;
const TALL: f32 = 0.5;

/// A box 0.8 m wide, 0.3 m high and 0.6 m deep, off the origin.
fn bounds() -> (Vec3, Vec3) {
    (Vec3::new(-0.2, 0.0, -0.5), Vec3::new(0.6, 0.3, 0.1))
}

fn corners((min, max): (Vec3, Vec3)) -> Vec<Vec3> {
    (0..8)
        .map(|i| {
            Vec3::new(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            )
        })
        .collect()
}

/// `point` in normalized device coordinates.
fn ndc(camera: &Camera, aspect: f32, point: Vec3) -> Vec3 {
    let clip = camera.view_proj(aspect) * point.extend(1.0);
    clip.xyz() / clip.w
}

#[test]
fn framing_looks_at_the_center_of_the_bounds() {
    let camera = Camera::framing(Some(bounds()), WIDE);
    assert!(
        camera
            .target
            .abs_diff_eq(Vec3::new(0.2, 0.15, -0.2), TOLERANCE)
    );
    assert_eq!((camera.yaw, camera.pitch), (DEFAULT_YAW, DEFAULT_PITCH));
}

#[test]
fn every_corner_of_the_scene_is_in_view_wide_or_tall() {
    for aspect in [WIDE, 1.0, TALL] {
        let camera = Camera::framing(Some(bounds()), aspect);
        for corner in corners(bounds()) {
            let p = ndc(&camera, aspect, corner);
            assert!(
                p.x.abs() < 1.0 && p.y.abs() < 1.0,
                "{corner} at {p} (aspect {aspect})"
            );
            assert!((0.0..1.0).contains(&p.z), "{corner} depth {}", p.z);
        }
    }
}

#[test]
fn framing_fills_the_narrower_field_of_view() {
    // The bounding sphere's radius over the half-angle's sine, plus margin.
    let radius = (bounds().1 - bounds().0).length() / 2.0;
    let wide = Camera::framing(Some(bounds()), WIDE);
    let expected = radius * FRAME_MARGIN / (FOV_Y / 2.0).sin();
    assert!((wide.distance - expected).abs() < TOLERANCE);
    // Half as wide as high: the horizontal half-angle is atan(tan(fov/2)/2).
    let tall = Camera::framing(Some(bounds()), TALL);
    let half = ((FOV_Y / 2.0).tan() * TALL).atan();
    assert!((tall.distance - radius * FRAME_MARGIN / half.sin()).abs() < TOLERANCE);
    assert!(tall.distance > wide.distance);
}

#[test]
fn an_empty_scene_gets_the_default_view_of_the_origin() {
    let camera = Camera::framing(None, WIDE);
    assert_eq!(
        camera,
        Camera {
            target: Vec3::ZERO,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            distance: EMPTY_SCENE_DISTANCE,
        }
    );
}

#[test]
fn the_eye_orbits_from_in_front_toward_the_right_and_up() {
    let mut camera = Camera {
        target: Vec3::new(1.0, 0.0, 0.0),
        yaw: 0.0,
        pitch: 0.0,
        distance: 2.0,
    };
    assert!(
        camera
            .eye()
            .abs_diff_eq(Vec3::new(1.0, 0.0, 2.0), TOLERANCE)
    );
    camera.yaw = std::f32::consts::FRAC_PI_2;
    assert!(
        camera
            .eye()
            .abs_diff_eq(Vec3::new(3.0, 0.0, 0.0), TOLERANCE)
    );
    camera.pitch = std::f32::consts::FRAC_PI_2;
    assert!(
        camera
            .eye()
            .abs_diff_eq(Vec3::new(1.0, 2.0, 0.0), TOLERANCE)
    );
}

#[test]
fn the_target_projects_to_the_center_and_up_stays_up() {
    let camera = Camera::framing(Some(bounds()), WIDE);
    let center = ndc(&camera, WIDE, camera.target);
    assert!(center.x.abs() < TOLERANCE && center.y.abs() < TOLERANCE);
    let above = ndc(&camera, WIDE, camera.target + Vec3::Y * 0.01);
    assert!(above.y > center.y);
}
