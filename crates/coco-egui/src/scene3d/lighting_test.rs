use glam::{Mat4, Quat, Vec3, Vec4Swizzles};

use super::*;

const TOLERANCE: f32 = 1e-6;

#[test]
fn frame_uniforms_carry_the_matrix_and_unit_light_directions() {
    let view_proj = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0));
    let uniforms = FrameUniforms::new(view_proj);
    assert_eq!(uniforms.view_proj, view_proj.to_cols_array_2d());
    for (direction, expected) in [
        (uniforms.key_direction, KEY_DIRECTION),
        (uniforms.fill_direction, FILL_DIRECTION),
    ] {
        let direction = glam::Vec4::from_array(direction);
        assert_eq!(direction.w, 0.0);
        assert!((direction.xyz().length() - 1.0).abs() < TOLERANCE);
        assert!(direction.xyz().cross(expected).length() < TOLERANCE);
        assert!(direction.xyz().dot(expected) > 0.0);
    }
    assert_eq!(uniforms.key_color, [0.85, 0.82, 0.76, 0.0]);
    assert_eq!(uniforms.fill_color, [0.26, 0.28, 0.32, 0.0]);
    assert_eq!(uniforms.ambient, [0.22, 0.22, 0.24, 0.0]);
}

#[test]
fn normals_stay_perpendicular_under_a_non_uniform_scale() {
    let world = Mat4::from_scale_rotation_translation(
        Vec3::new(4.0, 1.0, 1.0),
        Quat::from_rotation_y(0.3),
        Vec3::new(5.0, 0.0, 0.0),
    );
    let uniforms = NodeUniforms::new(world);
    assert_eq!(uniforms.model, world.to_cols_array_2d());
    let normal_matrix = Mat4::from_cols_array_2d(&uniforms.normal);
    // A surface along (1, 1, 0) with normal (1, -1, 0).
    let tangent = world.transform_vector3(Vec3::new(1.0, 1.0, 0.0));
    let normal = normal_matrix.transform_vector3(Vec3::new(1.0, -1.0, 0.0));
    assert!(tangent.dot(normal).abs() < 1e-5);
    // The world matrix itself would tilt it.
    let wrong = world.transform_vector3(Vec3::new(1.0, -1.0, 0.0));
    assert!(tangent.dot(wrong).abs() > 1.0);
}

#[test]
fn a_tiny_but_invertible_scale_still_gets_the_inverse_transpose() {
    // Determinant 1e-8, under f32::EPSILON, yet nothing collapses.
    let world = Mat4::from_scale(Vec3::new(1e-4, 1e-4, 1.0)) * Mat4::from_rotation_y(0.3);
    let uniforms = NodeUniforms::new(world);
    let normal_matrix = Mat4::from_cols_array_2d(&uniforms.normal);
    assert_eq!(normal_matrix, world.inverse().transpose());
    assert_ne!(normal_matrix, world);
}

#[test]
fn a_subnormal_determinant_keeps_its_world_matrix_for_normals() {
    // Determinant 1e-42 is subnormal: its inverse overflows to infinity
    // though the axes stay in proportion.
    let world = Mat4::from_scale(Vec3::splat(1e-14));
    assert!(!world.inverse().is_finite());
    let uniforms = NodeUniforms::new(world);
    assert_eq!(uniforms.normal, world.to_cols_array_2d());
}

#[test]
fn a_node_scaled_to_nothing_keeps_its_world_matrix_for_normals() {
    let world = Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0));
    let uniforms = NodeUniforms::new(world);
    assert_eq!(uniforms.normal, world.to_cols_array_2d());
}

#[test]
fn uniform_sizes_match_the_wgsl_structs() {
    // Frame: a mat4x4 and five vec4s; Node: two mat4x4s and two vec4s
    // after them; Material: a vec4
    // and an f32, rounded up to the struct's 16-byte alignment.
    assert_eq!(size_of::<FrameUniforms>(), 64 + 5 * 16);
    assert_eq!(size_of::<NodeUniforms>(), 2 * 64 + 2 * 16);
    assert_eq!(HIGHLIGHT_OFFSET, 2 * 64);
    assert_eq!(EMISSIVE_OFFSET, 2 * 64 + 16);
    assert_eq!(TRANSFORM_BYTES, 2 * 64);
    assert_eq!(size_of::<MaterialUniforms>(), 32);
}

#[test]
fn a_new_node_is_not_highlighted() {
    assert_eq!(NodeUniforms::new(Mat4::IDENTITY).highlight, [0.0; 4]);
}

#[test]
fn highlight_bytes_carry_the_highlight_color_or_nothing() {
    let on: [f32; 4] = bytemuck::cast(highlight_bytes(true));
    assert_eq!(on, [0.16, 0.13, 0.05, 0.0]);
    assert_eq!(highlight_bytes(false), [0; 16]);
}

#[test]
fn a_new_node_gives_off_no_light() {
    assert_eq!(NodeUniforms::new(Mat4::IDENTITY).emissive, [0.0; 4]);
}

#[test]
fn emissive_bytes_carry_the_led_color_or_nothing() {
    let lit: [f32; 4] = bytemuck::cast(emissive_bytes(true));
    assert_eq!(lit, [0.9, 0.04, 0.02, 0.0]);
    assert_eq!(emissive_bytes(false), [0; 16]);
}

#[test]
fn transform_bytes_are_the_model_then_the_normal_matrix() {
    let world = Mat4::from_scale_rotation_translation(
        Vec3::new(1.0, 2.0, 0.5),
        Quat::from_rotation_x(0.7),
        Vec3::new(0.1, 0.2, 0.3),
    );
    let bytes = transform_bytes(world);
    let (model, normal) = bytes.split_at(MODEL_BYTES);
    let as_matrix = |half: &[u8]| {
        let array: [u8; MODEL_BYTES] = half.try_into().unwrap();
        Mat4::from_cols_array_2d(&bytemuck::cast(array))
    };
    assert_eq!(as_matrix(model), world);
    assert_eq!(as_matrix(normal), world.inverse().transpose());
}
