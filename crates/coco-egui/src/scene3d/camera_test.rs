use glam::{Vec3, Vec3Swizzles, Vec4Swizzles};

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

/// A display glass 0.3 m wide, 0.2 m high and 0.05 m deep, curved toward
/// the viewer.
fn glass() -> (Vec3, Vec3) {
    (Vec3::new(0.1, 0.3, -0.4), Vec3::new(0.4, 0.5, -0.35))
}

/// The largest |x| and |y| of the glass's front corners on screen.
fn front_extent(camera: &Camera, aspect: f32) -> (f32, f32) {
    let (min, max) = glass();
    corners((Vec3::new(min.x, min.y, max.z), max))
        .into_iter()
        .map(|corner| ndc(camera, aspect, corner))
        .fold((0.0, 0.0), |(x, y), p| (p.x.abs().max(x), p.y.abs().max(y)))
}

#[test]
fn facing_looks_square_at_the_glass_from_in_front() {
    let camera = Camera::facing(glass(), WIDE);
    let (min, max) = glass();
    assert!(camera.target.abs_diff_eq((min + max) / 2.0, TOLERANCE));
    assert_eq!((camera.yaw, camera.pitch), (0.0, 0.0));
    assert!(camera.eye().z > max.z, "in front of the glass");
}

#[test]
fn facing_fills_the_window_with_the_glass_without_cropping_it() {
    // Wide: the glass is taller than the window's shape, so its height
    // fills it.
    let wide = Camera::facing(glass(), WIDE);
    let (x, y) = front_extent(&wide, WIDE);
    assert!((y - 1.0).abs() < TOLERANCE, "height {y}");
    assert!(x < 1.0, "width {x}");
    // Tall: the width fills it.
    let tall = Camera::facing(glass(), TALL);
    let (x, y) = front_extent(&tall, TALL);
    assert!((x - 1.0).abs() < TOLERANCE, "width {x}");
    assert!(y < 1.0, "height {y}");
}

fn blend_ends() -> (Camera, Camera) {
    let from = Camera {
        target: Vec3::ZERO,
        yaw: 170.0_f32.to_radians(),
        pitch: 0.4,
        distance: 1.0,
    };
    let to = Camera {
        target: Vec3::new(2.0, 1.0, -1.0),
        yaw: -170.0_f32.to_radians(),
        pitch: 0.0,
        distance: 4.0,
    };
    (from, to)
}

#[test]
fn a_blend_starts_and_ends_on_its_cameras() {
    let (from, to) = blend_ends();
    assert_eq!(from.blend(&to, 0.0), from);
    let end = from.blend(&to, 1.0);
    assert!(end.target.abs_diff_eq(to.target, TOLERANCE));
    assert!((end.pitch - to.pitch).abs() < TOLERANCE);
    assert!((end.distance - to.distance).abs() < TOLERANCE);
    // The same heading, a turn later.
    let turned = (end.yaw - to.yaw).rem_euclid(std::f32::consts::TAU);
    assert!(turned.abs() < TOLERANCE || (turned - std::f32::consts::TAU).abs() < TOLERANCE);
}

#[test]
fn halfway_the_blend_turns_the_short_way_and_scales_the_distance_evenly() {
    let (from, to) = blend_ends();
    let half = from.blend(&to, 0.5);
    assert!(
        half.target
            .abs_diff_eq(Vec3::new(1.0, 0.5, -0.5), TOLERANCE)
    );
    // 170° to -170° crosses 180°, not 0°.
    assert!(
        (half.yaw - std::f32::consts::PI).abs() < TOLERANCE,
        "{}",
        half.yaw
    );
    assert!((half.pitch - 0.2).abs() < TOLERANCE);
    // The geometric mean: each half multiplies the distance by 2.
    assert!((half.distance - 2.0).abs() < TOLERANCE);
}

#[test]
fn the_ray_through_a_point_s_projection_passes_through_it() {
    let camera = Camera::framing(Some(bounds()), WIDE);
    for corner in corners(bounds()) {
        let (origin, direction) = camera.ray(WIDE, ndc(&camera, WIDE, corner).xy());
        let offset = corner - origin;
        let off_ray = offset - direction * offset.dot(direction);
        assert!(off_ray.length() < 1e-4, "{corner} misses by {off_ray}");
        assert!(offset.dot(direction) > 0.0, "{corner} is ahead");
        assert!((direction.length() - 1.0).abs() < TOLERANCE);
    }
}

#[test]
fn a_ray_hits_a_box_ahead_of_it_or_around_it_only() {
    let unit = (Vec3::ZERO, Vec3::ONE);
    let from_front = Vec3::new(0.5, 0.5, 3.0);
    assert!(ray_hits_box(from_front, Vec3::NEG_Z, unit));
    // Facing away.
    assert!(!ray_hits_box(from_front, Vec3::Z, unit));
    // Passing beside it.
    assert!(!ray_hits_box(Vec3::new(1.5, 0.5, 3.0), Vec3::NEG_Z, unit));
    // Slanted onto it.
    let slant = (Vec3::new(1.0, 1.0, 0.5) - Vec3::new(3.0, 3.0, 3.0)).normalize();
    assert!(ray_hits_box(Vec3::new(3.0, 3.0, 3.0), slant, unit));
    // From inside.
    assert!(ray_hits_box(Vec3::splat(0.5), Vec3::X, unit));
}
