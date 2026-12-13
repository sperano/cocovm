use std::f32::consts::PI;

use glam::Vec2;

use super::*;

const TOLERANCE: f32 = 1e-5;
const ASPECT: f32 = 4.0 / 3.0;

/// A scene 1 m wide whose glass, 0.3 × 0.2 m, faces the viewer in its
/// middle.
fn geometry() -> SceneGeometry {
    SceneGeometry {
        bounds: Some((Vec3::new(-0.5, 0.0, -0.4), Vec3::new(0.5, 0.5, 0.4))),
        screen: Some((Vec3::new(-0.15, 0.2, 0.0), Vec3::new(0.15, 0.4, 0.05))),
        pick: None,
        transport: None,
    }
}

/// Where the glass's center is on screen, in normalized device
/// coordinates, seen from `orbit`.
fn glass_center(orbit: Orbit) -> Vec2 {
    let camera = orbit.camera(&geometry(), ASPECT);
    let (min, max) = geometry().screen.unwrap();
    let clip = camera.view_proj(ASPECT) * ((min + max) / 2.0).extend(1.0);
    Vec2::new(clip.x, clip.y) / clip.w
}

/// Controls double-clicked onto the glass and moved all the way there.
fn at_screen() -> OrbitControls {
    let mut controls = OrbitControls::default();
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT);
    assert!(controls.toward_screen());
    while controls.advance(MAX_STEP_SECONDS) {}
    controls
}

#[test]
fn controls_open_on_the_framing() {
    let controls = OrbitControls::default();
    let orbit = controls.orbit();
    assert_eq!((orbit.yaw, orbit.pitch), (DEFAULT_YAW, DEFAULT_PITCH));
    assert_eq!((orbit.zoom, orbit.dolly), (1.0, 0.0));
    assert!(!controls.toward_screen());
    let framing = Camera::framing(geometry().bounds, ASPECT);
    assert_eq!(orbit.camera(&geometry(), ASPECT), framing);
}

#[test]
fn dragging_right_turns_the_scene_right_and_down_tips_it_forward() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(10.0, 0.0));
    let orbit = controls.orbit();
    assert!((orbit.yaw - (DEFAULT_YAW - 10.0 * RADIANS_PER_POINT)).abs() < TOLERANCE);
    assert_eq!(orbit.pitch, DEFAULT_PITCH);
    controls.drag(Vec2::new(0.0, 20.0));
    let orbit = controls.orbit();
    assert!((orbit.pitch - (DEFAULT_PITCH + 20.0 * RADIANS_PER_POINT)).abs() < TOLERANCE);
}

#[test]
fn the_pitch_stops_at_its_limits() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(0.0, 1.0e4));
    assert_eq!(controls.orbit().pitch, MAX_PITCH);
    controls.drag(Vec2::new(0.0, -1.0e4));
    assert_eq!(controls.orbit().pitch, MIN_PITCH);
    // Above the target, so above the floor.
    let camera = controls.orbit().camera(&geometry(), ASPECT);
    assert!(camera.eye().y > camera.target.y);
}

#[test]
fn the_yaw_turns_freely_and_stays_within_half_a_turn() {
    let mut controls = OrbitControls::default();
    let turn = 2.0 * PI / RADIANS_PER_POINT;
    controls.drag(Vec2::new(-3.25 * turn, 0.0));
    let yaw = controls.orbit().yaw;
    assert!((-PI..PI).contains(&yaw), "{yaw}");
    // Three and a quarter turns left of the start: a quarter turn.
    let expected = DEFAULT_YAW + PI / 2.0;
    assert!((yaw - expected).abs() < 1e-3, "{yaw} is not {expected}");
}

#[test]
fn scrolling_up_zooms_in_by_a_constant_ratio() {
    let mut controls = OrbitControls::default();
    controls.scroll(50.0);
    let zoom = controls.orbit().zoom;
    assert!((zoom - (-50.0 * ZOOM_PER_POINT).exp()).abs() < TOLERANCE);
    controls.scroll(-100.0);
    let zoom = controls.orbit().zoom;
    assert!((zoom - (50.0 * ZOOM_PER_POINT).exp()).abs() < TOLERANCE);
    let framing = Camera::framing(geometry().bounds, ASPECT);
    let camera = controls.orbit().camera(&geometry(), ASPECT);
    assert!((camera.distance - framing.distance * zoom).abs() < TOLERANCE);
}

#[test]
fn the_zoom_stops_at_its_limits() {
    let mut controls = OrbitControls::default();
    controls.scroll(1.0e5);
    assert_eq!(controls.orbit().zoom, MIN_ZOOM);
    controls.scroll(-1.0e5);
    assert_eq!(controls.orbit().zoom, MAX_ZOOM);
}

#[test]
fn magnifying_divides_the_distance_by_the_ratio() {
    let mut controls = OrbitControls::default();
    controls.magnify(1.25);
    assert!((controls.orbit().zoom - 0.8).abs() < TOLERANCE);
    controls.magnify(0.5);
    assert!((controls.orbit().zoom - 1.6).abs() < TOLERANCE);
}

#[test]
fn magnifying_stops_at_the_zoom_limits() {
    let mut controls = OrbitControls::default();
    controls.magnify(100.0);
    assert_eq!(controls.orbit().zoom, MIN_ZOOM);
    controls.magnify(0.01);
    assert_eq!(controls.orbit().zoom, MAX_ZOOM);
}

#[test]
fn a_ratio_that_is_not_positive_and_finite_is_ignored() {
    let mut controls = OrbitControls::default();
    for ratio in [0.0, -2.0, f32::NAN, f32::INFINITY] {
        controls.magnify(ratio);
        assert_eq!(controls.orbit(), Orbit::default(), "{ratio}");
    }
}

#[test]
fn double_clicking_the_glass_heads_for_it() {
    let mut controls = OrbitControls::default();
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT);
    assert!(controls.toward_screen());
}

#[test]
fn double_clicking_off_the_glass_does_nothing() {
    let mut controls = OrbitControls::default();
    // The top-left corner: the room, above the scene.
    controls.double_click(Vec2::new(-0.95, 0.95), &geometry(), ASPECT);
    assert!(!controls.toward_screen());
    // A scene without a glass has nothing to head for.
    let no_glass = SceneGeometry {
        screen: None,
        ..geometry()
    };
    controls.double_click(glass_center(controls.orbit()), &no_glass, ASPECT);
    assert!(!controls.toward_screen());
}

#[test]
fn the_dolly_takes_its_time_both_ways() {
    let mut controls = OrbitControls::default();
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT);
    let step = MAX_STEP_SECONDS;
    assert!(controls.advance(step));
    assert!((controls.orbit().dolly - step / DOLLY_SECONDS).abs() < TOLERANCE);
    let mut steps = 1;
    while controls.advance(step) {
        steps += 1;
    }
    steps += 1;
    let took = steps as f32 * step;
    assert!(
        (DOLLY_SECONDS..DOLLY_SECONDS + 1.5 * step).contains(&took),
        "{took} s"
    );
    assert_eq!(controls.orbit().dolly, 1.0);
    assert!(!controls.advance(step), "and stays");
    // Anywhere, the second double-click heads back.
    controls.double_click(Vec2::new(0.9, -0.9), &geometry(), ASPECT);
    assert!(!controls.toward_screen());
    assert!(controls.advance(step));
    assert!((controls.orbit().dolly - (1.0 - step / DOLLY_SECONDS)).abs() < TOLERANCE);
}

#[test]
fn a_long_frame_moves_the_dolly_one_capped_step() {
    let mut controls = OrbitControls::default();
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT);
    controls.advance(10.0);
    let dolly = controls.orbit().dolly;
    assert!((dolly - MAX_STEP_SECONDS / DOLLY_SECONDS).abs() < TOLERANCE);
    // A negative time (a clock going back) moves nothing.
    controls.advance(-1.0);
    assert_eq!(controls.orbit().dolly, dolly);
}

#[test]
fn at_the_glass_the_camera_faces_it() {
    let controls = at_screen();
    let camera = controls.orbit().camera(&geometry(), ASPECT);
    let facing = Camera::facing(geometry().screen.unwrap(), ASPECT);
    assert!(camera.target.abs_diff_eq(facing.target, TOLERANCE));
    assert!(camera.yaw.abs() < TOLERANCE && camera.pitch.abs() < TOLERANCE);
    assert!((camera.distance - facing.distance).abs() < TOLERANCE);
}

#[test]
fn halfway_the_camera_is_between_the_orbit_and_the_glass() {
    let orbit = Orbit {
        dolly: 0.5,
        ..Orbit::default()
    };
    let orbiting = Orbit::default().camera(&geometry(), ASPECT);
    let facing = Camera::facing(geometry().screen.unwrap(), ASPECT);
    let half = orbit.camera(&geometry(), ASPECT);
    // The ease is symmetric: half the time, half the way.
    assert_eq!(half, orbiting.blend(&facing, 0.5));
}

#[test]
fn a_quarter_into_the_dolly_the_camera_has_eased_less_than_a_quarter_of_the_way() {
    let orbit = Orbit {
        dolly: 0.25,
        ..Orbit::default()
    };
    let orbiting = Orbit::default().camera(&geometry(), ASPECT);
    let facing = Camera::facing(geometry().screen.unwrap(), ASPECT);
    // Smoothstep: 0.25² × (3 − 2 × 0.25).
    const EASED_QUARTER: f32 = 0.15625;
    assert_eq!(
        orbit.camera(&geometry(), ASPECT),
        orbiting.blend(&facing, EASED_QUARTER)
    );
}

#[test]
fn without_a_glass_a_dollied_orbit_stays_on_the_framing() {
    let orbit = Orbit {
        dolly: 1.0,
        ..Orbit::default()
    };
    let no_glass = SceneGeometry {
        screen: None,
        ..geometry()
    };
    let orbiting = Orbit::default().camera(&no_glass, ASPECT);
    assert_eq!(orbit.camera(&no_glass, ASPECT), orbiting);
}

#[test]
fn at_the_glass_dragging_scrolling_and_magnifying_do_nothing() {
    let mut controls = at_screen();
    let before = controls.orbit();
    controls.drag(Vec2::new(40.0, 40.0));
    controls.scroll(200.0);
    controls.magnify(2.0);
    assert_eq!(controls.orbit(), before);
}

#[test]
fn the_orbit_left_for_the_glass_is_where_the_camera_comes_back_to() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(30.0, 10.0));
    controls.scroll(40.0);
    let left = controls.orbit();
    controls.double_click(glass_center(left), &geometry(), ASPECT);
    while controls.advance(MAX_STEP_SECONDS) {}
    controls.double_click(Vec2::ZERO, &geometry(), ASPECT);
    while controls.advance(MAX_STEP_SECONDS) {}
    assert_eq!(controls.orbit(), left);
}
