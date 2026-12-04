use glam::{Mat4, Vec3};

use super::*;

const TOLERANCE: f32 = 1e-6;

fn assert_near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < TOLERANCE,
        "{actual} is not {expected}"
    );
}

fn with_persistence(persistence: Effect) -> CrtParams {
    CrtParams {
        persistence,
        ..CrtParams::default()
    }
}

const OFF: Effect = Effect {
    on: false,
    strength: 0.5,
};

#[test]
fn the_defaults_are_the_experiment_s_subtle_ones_all_on() {
    let on = Effect::on;
    assert_eq!(
        CrtParams::default(),
        CrtParams {
            barrel: on(0.10),
            scanlines: on(0.12),
            grille: on(0.08),
            persistence: on(0.30),
            bloom: on(0.12),
            reflection: on(0.08),
        }
    );
}

#[test]
fn an_effect_s_level_is_its_clamped_strength_or_zero_while_off() {
    assert_eq!(Effect::on(0.4).level(1.0), 0.4);
    assert_eq!(Effect::on(1.5).level(1.0), 1.0);
    assert_eq!(Effect::on(-0.2).level(1.0), 0.0);
    assert_eq!(OFF.level(1.0), 0.0);
}

#[test]
fn the_decay_is_the_persistence_kept_below_one() {
    assert_eq!(with_persistence(Effect::on(0.3)).decay(), 0.3);
    assert_eq!(with_persistence(Effect::on(1.5)).decay(), PERSISTENCE_MAX);
    assert_eq!(with_persistence(Effect::on(-0.2)).decay(), 0.0);
    assert_eq!(with_persistence(OFF).decay(), 0.0);
}

#[test]
fn the_glow_quad_draws_at_the_bloom_s_level_and_not_at_all_without_it() {
    let bloom = |bloom| CrtParams {
        bloom,
        ..CrtParams::default()
    };
    assert_eq!(bloom(Effect::on(0.5)).glow_strength(), Some(0.5));
    assert_eq!(bloom(Effect::on(2.0)).glow_strength(), Some(STRENGTH_MAX));
    assert_eq!(bloom(Effect::on(0.0)).glow_strength(), None);
    assert_eq!(bloom(OFF).glow_strength(), None);
}

#[test]
fn the_face_uniforms_carry_each_effect_s_level_and_the_scanline_count() {
    let params = CrtParams {
        barrel: Effect::on(0.1),
        scanlines: Effect::on(0.2),
        grille: Effect::on(0.3),
        persistence: Effect::on(0.9),
        bloom: Effect::on(0.4),
        reflection: Effect::on(0.5),
    };
    let face = FaceUniforms::new(params, 225.0);
    assert_eq!(face.strengths, [0.1, 0.2, 0.3, 0.4]);
    assert_eq!(face.glass, [0.5, 225.0, 0.0, 0.0]);
}

#[test]
fn the_face_uniforms_turn_off_effects_and_clamp_strengths() {
    let params = CrtParams {
        barrel: OFF,
        scanlines: Effect::on(3.0),
        grille: OFF,
        persistence: OFF,
        bloom: Effect::on(-1.0),
        reflection: OFF,
    };
    let face = FaceUniforms::new(params, 192.0);
    assert_eq!(face.strengths, [0.0, STRENGTH_MAX, 0.0, 0.0]);
    assert_eq!(face.glass, [0.0, 192.0, 0.0, 0.0]);
}

#[test]
fn the_face_uniforms_match_the_wgsl_struct_size() {
    // Two vec4<f32>.
    assert_eq!(size_of::<FaceUniforms>(), 32);
}

#[test]
fn the_phosphor_uniforms_carry_the_clamped_decay() {
    let params = with_persistence(Effect::on(2.0));
    assert_eq!(PhosphorUniforms::new(params).decay, PERSISTENCE_MAX);
}

/// The largest byte of the surfaces' 8-bit encoding.
const BYTE_MAX: f32 = 255.0;
/// The byte the fade without [`FADE_STEP`] stalls at, at the largest decay.
const STALLED_BYTE: u8 = 9;

/// `phosphor.wgsl`'s `srgb_to_linear`, on one channel.
fn srgb_to_linear(encoded: f32) -> f32 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// `phosphor.wgsl`'s `linear_to_srgb`, on one channel.
fn linear_to_srgb(linear: f32) -> f32 {
    if linear <= 0.0031308 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// One frame of `phosphor.wgsl`'s `fade` over a black frame, on a
/// surface channel holding `byte`, through the surface's 8-bit sRGB
/// round trip.
fn fade_byte(byte: u8, uniforms: &PhosphorUniforms) -> u8 {
    let previous = srgb_to_linear(f32::from(byte) / BYTE_MAX);
    let encoded = (linear_to_srgb(previous * uniforms.decay) - uniforms.fade_step).max(0.0);
    let stored = linear_to_srgb(srgb_to_linear(encoded));
    (stored * BYTE_MAX).round() as u8
}

#[test]
fn the_phosphor_uniforms_carry_one_encoded_step_of_fade() {
    let uniforms = PhosphorUniforms::new(CrtParams::default());
    assert_eq!(uniforms.fade_step, 1.0 / BYTE_MAX);
}

#[test]
fn at_the_largest_decay_a_white_surface_fades_to_black() {
    let uniforms = PhosphorUniforms::new(with_persistence(Effect::on(PERSISTENCE_MAX)));
    let mut byte = u8::MAX;
    // Each frame darkens by at least one byte, so 255 frames reach black.
    for _ in 0..u8::MAX {
        let faded = fade_byte(byte, &uniforms);
        assert!(faded < byte || faded == 0, "{byte} faded to {faded}");
        byte = faded;
    }
    assert_eq!(byte, 0);
}

#[test]
fn without_the_step_the_fade_stalls_above_black() {
    let uniforms = PhosphorUniforms {
        fade_step: 0.0,
        ..PhosphorUniforms::new(with_persistence(Effect::on(PERSISTENCE_MAX)))
    };
    assert_eq!(fade_byte(STALLED_BYTE, &uniforms), STALLED_BYTE);
    let with_step = PhosphorUniforms::new(with_persistence(Effect::on(PERSISTENCE_MAX)));
    assert!(fade_byte(STALLED_BYTE, &with_step) < STALLED_BYTE);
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
