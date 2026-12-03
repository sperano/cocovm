use glam::{Mat4, Vec3};

use super::*;

const TOLERANCE: f32 = 1e-6;

fn assert_near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < TOLERANCE,
        "{actual} is not {expected}"
    );
}

fn with(persistence: f32, glow: f32) -> CrtParams {
    CrtParams { persistence, glow }
}

#[test]
fn the_defaults_are_the_experiment_s_subtle_ones() {
    assert_eq!(CrtParams::default(), with(0.30, 0.12));
}

#[test]
fn the_decay_is_the_persistence_kept_below_one() {
    assert_eq!(with(0.3, 0.0).decay(), 0.3);
    assert_eq!(with(1.5, 0.0).decay(), PERSISTENCE_MAX);
    assert_eq!(with(-0.2, 0.0).decay(), 0.0);
}

#[test]
fn the_phosphor_uniforms_carry_the_clamped_decay() {
    assert_eq!(PhosphorUniforms::new(with(2.0, 0.0)).decay, PERSISTENCE_MAX);
}

#[test]
fn a_glow_of_zero_or_less_draws_nothing() {
    assert_eq!(with(0.3, 0.0).glow_strength(), None);
    assert_eq!(with(0.3, -1.0).glow_strength(), None);
}

#[test]
fn the_glow_strength_stays_within_one() {
    assert_eq!(with(0.3, 0.12).glow_strength(), Some(0.12));
    assert_eq!(with(0.3, 2.0).glow_strength(), Some(1.0));
}

#[test]
fn the_pass_reads_the_latest_surface_and_writes_the_other() {
    let mut ping_pong = PingPong::default();
    assert_eq!(ping_pong.latest(), 0);
    assert_eq!(ping_pong.advance(), (0, 1));
    assert_eq!(ping_pong.latest(), 1);
    assert_eq!(ping_pong.advance(), (1, 0));
    assert_eq!(ping_pong.latest(), 0);
}

/// The CM-8's glass as the installed bundle places it.
const GLASS: (Vec3, Vec3) = (
    Vec3::new(-0.125, 0.086, -0.25),
    Vec3::new(0.125, 0.276, -0.237),
);

#[test]
fn the_footprint_is_the_glass_grown_about_its_center() {
    let ([low_x, low_y], [high_x, high_y]) = GlowQuad::footprint(GLASS);
    assert_near(low_x, -0.1875);
    assert_near(high_x, 0.1875);
    assert_near(low_y, 0.181 - 0.1425);
    assert_near(high_y, 0.181 + 0.1425);
}

#[test]
fn the_quad_floats_in_front_of_the_bezel() {
    let quad = GlowQuad::over(GLASS, -0.224);
    assert!(
        quad.center
            .abs_diff_eq(Vec3::new(0.0, 0.181, -0.22), TOLERANCE)
    );
    assert_near(quad.half_extent[0], 0.1875);
    assert_near(quad.half_extent[1], 0.1425);
}

#[test]
fn the_quad_never_sits_behind_the_glass() {
    let quad = GlowQuad::over(GLASS, -0.3);
    assert_near(quad.center.z, -0.237 + GLOW_QUAD_LIFT);
}

#[test]
fn the_quad_uniforms_carry_the_quad_its_strength_and_the_camera() {
    let quad = GlowQuad::over(GLASS, -0.224);
    let view_proj = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
    let uniforms = GlowQuadUniforms::new(&quad, view_proj, 0.5);
    assert_eq!(uniforms.view_proj, view_proj.to_cols_array_2d());
    let c = quad.center;
    assert_eq!(uniforms.center_strength, [c.x, c.y, c.z, 0.5]);
    let [half_x, half_y] = quad.half_extent;
    assert_eq!(uniforms.half_extent, [half_x, half_y, 0.0, 0.0]);
}
