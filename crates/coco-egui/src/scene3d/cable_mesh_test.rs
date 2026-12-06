use glam::{Vec2, Vec3};

use super::*;

/// Unit vectors and right angles within float rounding.
const EPSILON: f32 = 1e-5;

fn line(points: &[[f32; 3]]) -> Vec<Vec3> {
    points.iter().map(|&p| Vec3::from(p)).collect()
}

fn assert_orthonormal(frame: &Frame) {
    for axis in [frame.tangent, frame.across, frame.up] {
        assert!((axis.length() - 1.0).abs() < EPSILON, "{frame:?}");
    }
    assert!(frame.tangent.dot(frame.across).abs() < EPSILON, "{frame:?}");
    // Right-handed: across × up is the tangent.
    assert!(
        frame.across.cross(frame.up).distance(frame.tangent) < EPSILON,
        "{frame:?}"
    );
}

/// An L: along +X, then up +Y.
const BEND: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 1.0, 0.0],
    [1.0, 2.0, 0.0],
];

#[test]
fn round_frames_are_orthonormal_and_follow_the_line() {
    let frames = round_frames(&line(&BEND));
    for frame in &frames {
        assert_orthonormal(frame);
    }
    assert!(frames[0].tangent.distance(Vec3::X) < EPSILON);
    assert!(frames[3].tangent.distance(Vec3::Y) < EPSILON);
}

#[test]
fn round_frames_do_not_twist_on_a_straight_line() {
    let frames = round_frames(&line(&[[0.0; 3], [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]]));
    assert!(
        frames
            .iter()
            .all(|f| f.across.distance(frames[0].across) < EPSILON)
    );
}

#[test]
fn flat_frames_keep_the_width_horizontal() {
    let frames = flat_frames(&line(&[[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 1.0]]));
    for frame in &frames {
        assert_orthonormal(frame);
        assert!(frame.across.y.abs() < EPSILON, "{frame:?}");
    }
}

#[test]
fn flat_frames_keep_the_last_width_through_a_vertical_drop() {
    let frames = flat_frames(&line(&[[0.0, 1.0, 0.0], [0.0, 0.0, 0.0]]));
    // Straight down: tangent × up is zero, so the default stays.
    assert_eq!(frames[0].across, Vec3::X);
    assert_eq!(frames[1].across, Vec3::X);
}

#[test]
fn circle_and_rectangle_profiles() {
    let round = circle(2.0);
    assert_eq!(round.len(), ROUND_SEGMENTS);
    assert!(round.iter().all(|p| (p.length() - 2.0).abs() < EPSILON));
    assert_eq!(
        rectangle(4.0, 2.0, 1.0),
        [
            Vec2::new(-1.0, -1.0),
            Vec2::new(3.0, -1.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(-1.0, 1.0)
        ]
    );
}

/// Every triangle of `primitive`, as positions.
fn triangles(primitive: &Primitive) -> Vec<[Vec3; 3]> {
    primitive
        .indices
        .chunks(3)
        .map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(primitive.vertices[i as usize].position)))
        .collect()
}

#[test]
fn a_swept_tube_faces_outward_and_is_capped() {
    let frames = round_frames(&line(&[[0.0; 3], [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]]));
    let tube = sweep(&circle(0.1), Shading::Smooth, &frames, 7);
    assert_eq!(tube.material, Some(7));
    // Two quads per edge per span, a fan of n − 2 per cap.
    let n = ROUND_SEGMENTS;
    assert_eq!(tube.indices.len() / 3, 2 * n * 2 + 2 * (n - 2));
    for [a, b, c] in triangles(&tube) {
        let face = (b - a).cross(c - a);
        let center = (a + b + c) / 3.0;
        // Out of the tube's axis (Z) on the side, out of the end on a cap.
        let outward = if (center.z - 1.0).abs() > 1.0 - EPSILON {
            Vec3::new(0.0, 0.0, center.z - 1.0)
        } else {
            Vec3::new(center.x, center.y, 0.0)
        };
        assert!(face.dot(outward) > 0.0, "{a} {b} {c}");
    }
    for vertex in &tube.vertices {
        assert!((Vec3::from(vertex.normal).length() - 1.0).abs() < EPSILON);
    }
}

#[test]
fn a_flat_box_has_one_normal_per_side() {
    let frames = round_frames(&line(&[[0.0; 3], [0.0, 0.0, 1.0]]));
    let slab = sweep(&rectangle(2.0, 1.0, 0.0), Shading::Flat, &frames, 0);
    let mut normals: Vec<[i32; 3]> = slab
        .vertices
        .iter()
        .map(|v| v.normal.map(|n| n.round() as i32))
        .collect();
    normals.sort_unstable();
    normals.dedup();
    // Four sides and two caps.
    assert_eq!(normals.len(), 6);
}

#[test]
fn too_short_a_line_draws_nothing() {
    let frames = round_frames(&line(&[[0.0; 3]]));
    let empty = sweep(&circle(0.1), Shading::Smooth, &frames, 0);
    assert_eq!((empty.vertices.len(), empty.indices.len()), (0, 0));
}
