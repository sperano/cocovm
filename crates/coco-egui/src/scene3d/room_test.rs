use glam::{Mat4, Quat, Vec3, Vec3Swizzles, Vec4Swizzles};

use super::*;
use crate::scene3d::test_scene::device;

const TOLERANCE: f32 = 1e-4;
const WIDE: f32 = 16.0 / 9.0;
const TALL: f32 = 0.5;

/// About the size of a CoCo 3 with its CM-8 and FD-502.
fn bounds() -> (Vec3, Vec3) {
    (Vec3::new(-0.45, 0.0, -0.55), Vec3::new(0.55, 0.45, 0.25))
}

/// `dir` from `camera`'s eye in normalized device coordinates; `None`
/// behind the eye, where the division would mirror it into view.
fn ndc_of_direction(camera: &Camera, aspect: f32, dir: Vec3) -> Option<Vec3> {
    let point = camera.eye() + dir.normalize() * camera.distance;
    let clip = camera.view_proj(aspect) * point.extend(1.0);
    (clip.w > 0.0).then(|| clip.xyz() / clip.w)
}

/// The ray through `ndc` that `uniforms` unproject to, the formula
/// `room.wgsl`'s `view_ray` uses. This checks the uniforms, not the WGSL.
fn unprojected_ray(uniforms: &RoomUniforms, ndc: [f32; 2]) -> Vec3 {
    let far = uniforms.inv_view_proj() * glam::Vec4::new(ndc[0], ndc[1], 1.0, 1.0);
    (far.xyz() / far.w - Vec3::from_slice(&uniforms.eye[..3])).normalize()
}

/// Whether `color` is mostly `channels` (r, g, b), the others dim.
fn dominated_by(color: Vec3, channels: [bool; 3]) -> bool {
    let strong = color.to_array();
    let lit = channels.iter().zip(strong).filter(|(on, _)| **on);
    let dim = channels.iter().zip(strong).filter(|(on, _)| !**on);
    let weakest_lit = lit.map(|(_, c)| c).fold(f32::INFINITY, f32::min);
    let brightest_dim = dim.map(|(_, c)| c).fold(0.0, f32::max);
    weakest_lit > 3.0 * brightest_dim
}

#[test]
fn neon_floor_is_a_cyan_grid_to_a_glowing_horizon_over_black() {
    let look = RoomStyle::NeonFloor.look();
    assert!(!look.walls);
    assert!(
        dominated_by(look.line, [false, true, true]),
        "{:?}",
        look.line
    );
    assert!(dominated_by(look.horizon_glow, [false, true, true]));
    assert_eq!(look.sky_top, Vec3::ZERO);
    assert_eq!(look.sun, None);
}

#[test]
fn vector_room_is_a_green_box_on_black() {
    let look = RoomStyle::VectorRoom.look();
    assert!(look.walls);
    assert!(
        dominated_by(look.line, [false, true, false]),
        "{:?}",
        look.line
    );
    assert_eq!(look.floor, Vec3::ZERO);
    assert_eq!(look.sun, None);
}

#[test]
fn sunset_grid_is_magenta_under_a_sun_on_a_purple_to_pink_sky() {
    let look = RoomStyle::SunsetGrid.look();
    assert!(!look.walls);
    assert!(
        dominated_by(look.line, [true, false, true]),
        "{:?}",
        look.line
    );
    // Purple: blue over red; pink: red over blue, both over green.
    let top = look.sky_top;
    assert!(top.z > top.x && top.x > top.y, "{top:?}");
    let horizon = look.sky_horizon;
    assert!(
        horizon.x > horizon.z && horizon.z > horizon.y,
        "{horizon:?}"
    );
    let sun = look.sun.expect("a sun");
    assert!(sun.top.y > sun.bottom.y, "yellow on top: {sun:?}");
}

#[test]
fn the_uniforms_carry_the_style_s_shape_and_colors() {
    let camera = Camera::framing(Some(bounds()), WIDE);
    for style in RoomStyle::ALL {
        let look = style.look();
        let uniforms = RoomUniforms::new(style, &camera, WIDE);
        let walls = if look.walls { 1.0 } else { 0.0 };
        assert_eq!(
            uniforms.grid,
            [GRID_SPACING, LINE_HALF_WIDTH, GLOW_WIDTH, walls]
        );
        assert_eq!(
            uniforms.fade,
            [FADE_START, FADE_END, SKY_GRADIENT_HEIGHT, HORIZON_SHARPNESS]
        );
        let colors = [
            (uniforms.line_color, look.line),
            (uniforms.glow_color, look.glow),
            (uniforms.floor_color, look.floor),
            (uniforms.sky_top, look.sky_top),
            (uniforms.sky_horizon, look.sky_horizon),
            (uniforms.horizon_glow, look.horizon_glow),
        ];
        for (field, color) in colors {
            assert_eq!(field, color.extend(0.0).to_array(), "{style:?}");
        }
        let (sun_top, sun_bottom) = look
            .sun
            .map_or((Vec3::ZERO, Vec3::ZERO), |sun| (sun.top, sun.bottom));
        assert_eq!(uniforms.sun_top, sun_top.extend(0.0).to_array());
        assert_eq!(uniforms.sun_bottom, sun_bottom.extend(0.0).to_array());
        let radius = if look.sun.is_some() { SUN_RADIUS } else { 0.0 };
        assert_eq!(uniforms.sun[3], radius, "{style:?}");
    }
    let sunset = RoomUniforms::new(RoomStyle::SunsetGrid, &camera, WIDE);
    assert!(Vec3::from_slice(&sunset.sun[..3]).abs_diff_eq(sun_direction(), TOLERANCE));
}

#[test]
fn the_uniform_matrix_inverts_the_view_projection() {
    let camera = Camera::framing(Some(bounds()), WIDE);
    let uniforms = RoomUniforms::new(RoomStyle::NeonFloor, &camera, WIDE);
    assert_eq!(uniforms.eye, camera.eye().extend(1.0).to_array());
    let product = uniforms.inv_view_proj() * camera.view_proj(WIDE);
    assert!(product.abs_diff_eq(Mat4::IDENTITY, TOLERANCE), "{product}");
    let center = (camera.target - camera.eye()).normalize();
    assert!(unprojected_ray(&uniforms, [0.0, 0.0]).abs_diff_eq(center, TOLERANCE));
    // Unprojected through it, the top edge looks up by half the field of view.
    let up = unprojected_ray(&uniforms, [0.0, 1.0]);
    assert!((up.angle_between(center) - crate::scene3d::camera::FOV_Y / 2.0).abs() < TOLERANCE);
}

#[test]
fn the_box_holds_the_eye_and_its_edges_are_grid_lines() {
    let cases = [
        Vec3::new(0.5, 0.6, 2.0),
        Vec3::new(-4.1, 3.3, 0.2),
        Vec3::new(0.0, 0.1, -6.03),
    ];
    for eye in cases {
        let (min, max) = room_box(eye);
        assert_eq!(min.y, FLOOR_Y, "on the floor");
        assert_eq!(min.xz(), -max.xz(), "centered: {min} {max}");
        assert!(max.x >= ROOM_HALF_WIDTH && max.z >= ROOM_HALF_WIDTH);
        assert!(max.y - min.y >= ROOM_HEIGHT);
        // Clear of the walls and the ceiling; the floor stays put.
        let walls = (eye - min).min(max - eye).xz().min_element();
        let ceiling = max.y - eye.y;
        assert!(walls.min(ceiling) >= ROOM_EYE_MARGIN - TOLERANCE, "{eye}");
        for side in [max.x, max.y - min.y, max.z] {
            let cells = side / GRID_SPACING;
            assert!((cells - cells.round()).abs() < TOLERANCE, "{side}");
        }
    }
    // A near eye gets the smallest box.
    let (min, max) = room_box(Vec3::new(0.3, 0.5, 1.0));
    assert_eq!(min, Vec3::new(-ROOM_HALF_WIDTH, FLOOR_Y, -ROOM_HALF_WIDTH));
    assert_eq!(
        max,
        Vec3::new(ROOM_HALF_WIDTH, ROOM_HEIGHT, ROOM_HALF_WIDTH)
    );
}

#[test]
fn the_opening_view_frames_the_horizon_and_the_sun_s_disc() {
    let sun = sun_direction();
    assert!((sun.y.asin() - SUN_ELEVATION).abs() < TOLERANCE);
    // Above and below the center, at the sun's radius.
    let side = sun.cross(Vec3::Y).normalize();
    let edge = |angle: f32| Quat::from_axis_angle(side, angle) * sun;
    for aspect in [WIDE, 1.0, TALL] {
        let camera = Camera::framing(Some(bounds()), aspect);
        let forward = camera.target - camera.eye();
        let horizon = Vec3::new(forward.x, 0.0, forward.z);
        assert!(sun.dot(forward) > 0.0, "sun ahead at aspect {aspect}");
        let in_view = |dir: Vec3| {
            ndc_of_direction(&camera, aspect, dir)
                .is_some_and(|p| p.x.abs() < 1.0 && p.y.abs() < 1.0)
        };
        assert!(in_view(horizon), "horizon at aspect {aspect}");
        assert!(in_view(sun), "sun at aspect {aspect}");
        for angle in [-SUN_RADIUS, SUN_RADIUS] {
            assert!(in_view(edge(angle)), "sun edge {angle} at aspect {aspect}");
        }
    }
}

#[test]
fn the_room_pipeline_validates_with_and_without_msaa() {
    // The noop device validates the WGSL against the layout and panics
    // on an error.
    let (device, _queue) = device();
    for samples in [1, crate::scene3d::pipelines::MSAA_SAMPLES] {
        let _pipeline = RoomPipeline::new(&device, samples);
    }
}
