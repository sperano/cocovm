use std::f32::consts::PI;

use glam::Vec2;

use super::*;

const TOLERANCE: f32 = 1e-5;
const ASPECT: f32 = 4.0 / 3.0;
/// Every drive door shut.
const SHUT: [f32; DRIVES] = [0.0; DRIVES];
/// The viewport's height, in points.
const HEIGHT: f32 = 300.0;
/// The top-left corner: the room, above the scene.
const ROOM: Vec2 = Vec2::new(-0.95, 0.95);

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
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT, SHUT);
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
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT, SHUT);
    assert!(controls.toward_screen());
}

#[test]
fn double_clicking_off_the_glass_does_not_head_for_it() {
    let mut controls = OrbitControls::default();
    controls.double_click(ROOM, &geometry(), ASPECT, SHUT);
    assert!(!controls.toward_screen());
    // A scene without a glass has nothing to head for.
    let no_glass = SceneGeometry {
        screen: None,
        ..geometry()
    };
    controls.double_click(glass_center(controls.orbit()), &no_glass, ASPECT, SHUT);
    assert!(!controls.toward_screen());
}

#[test]
fn the_dolly_takes_its_time_both_ways() {
    let mut controls = OrbitControls::default();
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT, SHUT);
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
    controls.double_click(Vec2::new(0.9, -0.9), &geometry(), ASPECT, SHUT);
    assert!(!controls.toward_screen());
    assert!(controls.advance(step));
    assert!((controls.orbit().dolly - (1.0 - step / DOLLY_SECONDS)).abs() < TOLERANCE);
}

#[test]
fn a_long_frame_moves_the_dolly_one_capped_step() {
    let mut controls = OrbitControls::default();
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT, SHUT);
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
    controls.pan(Vec2::new(5.0, -5.0), &geometry(), HEIGHT, ASPECT);
    let left = controls.orbit();
    assert_ne!(left.pan, Vec3::ZERO);
    controls.double_click(glass_center(left), &geometry(), ASPECT, SHUT);
    while controls.advance(MAX_STEP_SECONDS) {}
    controls.double_click(Vec2::ZERO, &geometry(), ASPECT, SHUT);
    while controls.advance(MAX_STEP_SECONDS) {}
    assert_eq!(controls.orbit(), left);
}

/// Controls turned, zoomed and panned off the framing.
fn moved() -> OrbitControls {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(-200.0, 60.0));
    controls.scroll(-150.0);
    controls.pan(Vec2::new(20.0, 10.0), &geometry(), HEIGHT, ASPECT);
    controls
}

/// Advances `controls` until nothing moves; how many steps it took.
fn settle(controls: &mut OrbitControls) -> usize {
    let mut steps = 1;
    while controls.advance(MAX_STEP_SECONDS) {
        steps += 1;
    }
    steps
}

#[test]
fn the_pan_moves_the_target_off_the_framing() {
    let orbit = Orbit {
        pan: Vec3::new(0.1, -0.05, 0.2),
        ..Orbit::default()
    };
    let framing = Camera::framing(geometry().bounds, ASPECT);
    let camera = orbit.camera(&geometry(), ASPECT);
    assert!(
        camera
            .target
            .abs_diff_eq(framing.target + orbit.pan, TOLERANCE)
    );
    assert_eq!(camera.distance, framing.distance);
}

#[test]
fn panning_drags_the_point_looked_at_with_the_pointer() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(-100.0, 40.0));
    let start = controls.orbit();
    let grabbed = start.camera(&geometry(), ASPECT).target;
    let (dx, dy) = (12.0, -8.0);
    controls.pan(Vec2::new(dx, dy), &geometry(), HEIGHT, ASPECT);
    let orbit = controls.orbit();
    assert_eq!(
        (orbit.yaw, orbit.pitch, orbit.zoom),
        (start.yaw, start.pitch, start.zoom)
    );
    let camera = orbit.camera(&geometry(), ASPECT);
    let clip = camera.view_proj(ASPECT) * grabbed.extend(1.0);
    let ndc = Vec2::new(clip.x, clip.y) / clip.w;
    // Points to NDC: 2 per viewport width or height, +Y up.
    let expected = Vec2::new(2.0 * dx / (HEIGHT * ASPECT), -2.0 * dy / HEIGHT);
    assert!(
        ndc.abs_diff_eq(expected, TOLERANCE),
        "{ndc} is not {expected}"
    );
    // In the view plane: the camera's distance to the target holds.
    assert!((camera.distance - start.camera(&geometry(), ASPECT).distance).abs() < TOLERANCE);
}

#[test]
fn the_pan_keeps_the_target_within_the_scene_box() {
    let (min, max) = geometry().bounds.unwrap();
    let half = (max - min) / 2.0;
    let mut controls = OrbitControls::default();
    controls.pan(Vec2::new(1.0e5, 1.0e5), &geometry(), HEIGHT, ASPECT);
    let far = controls.orbit().pan;
    controls.pan(Vec2::new(-1.0e5, -1.0e5), &geometry(), HEIGHT, ASPECT);
    let other_way = controls.orbit().pan;
    for pan in [far, other_way] {
        let target = pan + (min + max) / 2.0;
        assert!(pan.abs().cmple(half + TOLERANCE).all(), "{pan} past {half}");
        assert!(target.cmpge(min - TOLERANCE).all() && target.cmple(max + TOLERANCE).all());
    }
    // Pushed to the box's left and right faces at the default yaw.
    assert!((far.x + half.x).abs() < TOLERANCE, "{far}");
    assert!((other_way.x - half.x).abs() < TOLERANCE, "{other_way}");
}

#[test]
fn panning_needs_the_scene_box_and_a_viewport() {
    let mut controls = OrbitControls::default();
    let unframed = SceneGeometry::default();
    controls.pan(Vec2::new(10.0, 10.0), &unframed, HEIGHT, ASPECT);
    controls.pan(Vec2::new(10.0, 10.0), &geometry(), 0.0, ASPECT);
    assert_eq!(controls.orbit(), Orbit::default());
}

#[test]
fn at_the_glass_panning_does_nothing() {
    let mut controls = at_screen();
    let before = controls.orbit();
    controls.pan(Vec2::new(40.0, 40.0), &geometry(), HEIGHT, ASPECT);
    assert_eq!(controls.orbit(), before);
}

#[test]
fn leaving_the_glass_panning_waits_for_the_dolly_to_end() {
    let mut controls = at_screen();
    controls.double_click(ROOM, &geometry(), ASPECT, SHUT);
    assert!(controls.advance(MAX_STEP_SECONDS));
    let before = controls.orbit();
    controls.pan(Vec2::new(40.0, 40.0), &geometry(), HEIGHT, ASPECT);
    assert_eq!(controls.orbit(), before);
    settle(&mut controls);
    assert_eq!(controls.orbit().dolly, 0.0);
    controls.pan(Vec2::new(40.0, 40.0), &geometry(), HEIGHT, ASPECT);
    assert_ne!(controls.orbit().pan, before.pan);
}

#[test]
fn a_reset_eases_back_to_the_framing_in_the_dolly_time() {
    let mut controls = moved();
    let from = controls.orbit();
    controls.reset();
    assert!(controls.resetting());
    assert!(controls.advance(MAX_STEP_SECONDS));
    let first = controls.orbit();
    let t = MAX_STEP_SECONDS / DOLLY_SECONDS;
    let eased = t * t * (3.0 - 2.0 * t);
    assert!((first.pitch - (from.pitch + (DEFAULT_PITCH - from.pitch) * eased)).abs() < TOLERANCE);
    assert!(first.pan.abs_diff_eq(from.pan * (1.0 - eased), TOLERANCE));
    let took = (settle(&mut controls) + 1) as f32 * MAX_STEP_SECONDS;
    assert!(
        (DOLLY_SECONDS..DOLLY_SECONDS + 1.5 * MAX_STEP_SECONDS).contains(&took),
        "{took} s"
    );
    assert_eq!(controls.orbit(), Orbit::default());
    assert!(!controls.resetting());
    assert!(!controls.advance(MAX_STEP_SECONDS), "and stays");
}

#[test]
fn a_reset_turns_the_short_way_round() {
    let mut controls = OrbitControls::default();
    // Just past half a turn left: back the short way is on round left.
    let turn = (PI + 0.2) / RADIANS_PER_POINT;
    controls.drag(Vec2::new(-turn, 0.0));
    let from = controls.orbit().yaw;
    controls.reset();
    let mut previous = from;
    while controls.advance(MAX_STEP_SECONDS) {
        let yaw = controls.orbit().yaw;
        let step = wrap_angle(yaw - previous);
        assert!(step > 0.0 && step < 0.5, "{previous} to {yaw}");
        previous = yaw;
    }
    assert_eq!(controls.orbit().yaw, DEFAULT_YAW);
}

#[test]
fn halfway_through_a_reset_the_zoom_is_the_geometric_mean() {
    let mut controls = OrbitControls::default();
    controls.scroll(-1.0e5);
    controls.reset();
    let half_steps = (DOLLY_SECONDS / 2.0 / MAX_STEP_SECONDS).round() as usize;
    for _ in 0..half_steps {
        controls.advance(MAX_STEP_SECONDS);
    }
    // The ease is symmetric: half the time, half the way, at a constant
    // rate of change.
    let zoom = controls.orbit().zoom;
    assert!((zoom - MAX_ZOOM.sqrt()).abs() < 1e-3, "{zoom}");
}

#[test]
fn a_reset_on_the_framing_does_nothing() {
    let mut controls = OrbitControls::default();
    controls.reset();
    assert!(!controls.resetting());
    assert!(!controls.advance(MAX_STEP_SECONDS));
}

#[test]
fn a_reset_at_the_glass_leaves_it_and_frames_the_scene() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(50.0, 0.0));
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT, SHUT);
    settle(&mut controls);
    controls.reset();
    assert!(!controls.toward_screen());
    settle(&mut controls);
    assert_eq!(controls.orbit(), Orbit::default());
}

#[test]
fn turning_zooming_or_panning_stops_a_reset_where_it_is() {
    type Steer = fn(&mut OrbitControls);
    let steers: [(&str, Steer); 4] = [
        ("drag", |c| c.drag(Vec2::new(5.0, 0.0))),
        ("scroll", |c| c.scroll(10.0)),
        ("magnify", |c| c.magnify(1.1)),
        ("pan", |c| {
            c.pan(Vec2::new(3.0, 0.0), &geometry(), HEIGHT, ASPECT)
        }),
    ];
    for (name, steer) in steers {
        let mut controls = moved();
        controls.reset();
        controls.advance(MAX_STEP_SECONDS);
        steer(&mut controls);
        assert!(!controls.resetting(), "{name}");
        let stopped = controls.orbit();
        assert!(!controls.advance(MAX_STEP_SECONDS), "{name}");
        assert_eq!(controls.orbit(), stopped, "{name}");
    }
}

#[test]
fn panning_on_the_way_back_from_the_glass_stops_the_reset() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(50.0, 0.0));
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT, SHUT);
    settle(&mut controls);
    controls.reset();
    assert!(controls.resetting());
    assert!(controls.advance(MAX_STEP_SECONDS));
    assert!(controls.orbit().dolly > 0.0);
    let before = controls.orbit();
    controls.pan(Vec2::new(40.0, 40.0), &geometry(), HEIGHT, ASPECT);
    assert!(!controls.resetting());
    assert_eq!(controls.orbit().pan, before.pan);
    settle(&mut controls);
    assert_eq!(
        controls.orbit(),
        Orbit {
            dolly: 0.0,
            ..before
        }
    );
}

#[test]
fn no_scroll_or_pinch_leaves_a_reset_going() {
    let mut controls = moved();
    controls.reset();
    // The view feeds both every frame the pointer hovers it.
    controls.scroll(0.0);
    controls.magnify(1.0);
    controls.drag(Vec2::ZERO);
    controls.pan(Vec2::ZERO, &geometry(), HEIGHT, ASPECT);
    assert!(controls.resetting());
}

#[test]
fn double_clicking_the_empty_room_resets() {
    let mut controls = moved();
    controls.double_click(ROOM, &geometry(), ASPECT, SHUT);
    assert!(controls.resetting());
    assert!(!controls.toward_screen());
    settle(&mut controls);
    assert_eq!(controls.orbit(), Orbit::default());
}

#[test]
fn double_clicking_the_machine_off_the_glass_does_not_reset() {
    let mut controls = OrbitControls::default();
    let before = controls.orbit();
    // Under the glass, inside the scene's box (no triangles published).
    let ndc = glass_center(before) - Vec2::new(0.0, 0.4);
    controls.double_click(ndc, &geometry(), ASPECT, SHUT);
    controls.drag(Vec2::new(10.0, 0.0));
    let moved = controls.orbit();
    controls.double_click(ndc, &geometry(), ASPECT, SHUT);
    assert!(!controls.resetting() && !controls.toward_screen());
    assert_eq!(controls.orbit(), moved);
}

#[test]
fn double_clicking_the_glass_during_a_reset_heads_for_it_from_where_it_is() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(30.0, 0.0));
    controls.reset();
    controls.advance(MAX_STEP_SECONDS);
    let left = controls.orbit();
    controls.double_click(glass_center(left), &geometry(), ASPECT, SHUT);
    assert!(controls.toward_screen());
    assert!(!controls.resetting());
    settle(&mut controls);
    controls.double_click(ROOM, &geometry(), ASPECT, SHUT);
    settle(&mut controls);
    assert_eq!(controls.orbit(), Orbit { dolly: 0.0, ..left });
}

#[test]
fn double_clicking_at_the_glass_only_leaves_it() {
    let mut controls = OrbitControls::default();
    controls.drag(Vec2::new(30.0, 0.0));
    controls.double_click(glass_center(controls.orbit()), &geometry(), ASPECT, SHUT);
    settle(&mut controls);
    // On the room: the close-up's way back, not a reset.
    controls.double_click(ROOM, &geometry(), ASPECT, SHUT);
    assert!(!controls.toward_screen());
    assert!(!controls.resetting());
}
