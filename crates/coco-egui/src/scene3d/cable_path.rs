//! A cable's center line, in glTF axes and meters: straight out of each
//! port end for [`LEAD_OUT`], through its via points, sampled as a
//! Catmull-Rom spline and lifted wherever it would cut into the floor
//! (the assets' `desk-scene/cables.py` `path` and `resting`). A Bezier
//! with automatic handles overshoots at a sharp turn into a floor run and
//! dips under the floor; a Catmull-Rom path through the same points, its
//! height clamped, does not.

use glam::Vec3;

use super::cables::Via;

const MM: f32 = 0.001;
/// How far a cable runs straight out of a port before it bends.
pub const LEAD_OUT: f32 = 25.0 * MM;
/// Samples per spline segment between two path points.
pub const PATH_SAMPLES: usize = 24;
/// Consecutive samples closer than this are one (a via on a lead-out).
const SAME_POINT: f32 = 1e-5;

/// A resolved cable end: where the cable leaves it and, at a port, the
/// world direction it leaves by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndPoint {
    pub position: Vec3,
    pub direction: Option<Vec3>,
}

/// `via` in world space, its anchor at world `anchor`: the offset's
/// Blender X, Y (back) and Z (height above the floor) become glTF X, −Z
/// and Y.
pub fn via_point(via: &Via, anchor: Vec3) -> Vec3 {
    let [x, back, height] = via.offset;
    Vec3::new(anchor.x + x * MM, height * MM, anchor.z - back * MM)
}

/// The control points from `start` to `end` through `via`, leaving each
/// port end straight along its direction.
pub fn path(start: EndPoint, end: EndPoint, via: &[Vec3]) -> Vec<Vec3> {
    let mut points = vec![start.position];
    points.extend(start.direction.map(|d| start.position + d * LEAD_OUT));
    points.extend_from_slice(via);
    points.extend(end.direction.map(|d| end.position + d * LEAD_OUT));
    points.push(end.position);
    points
}

/// The Catmull-Rom spline through `points`, [`PATH_SAMPLES`] per segment,
/// its height kept at least `half_thickness` so the cable lies on the
/// floor instead of passing through it. Repeated points are dropped.
pub fn resting(points: &[Vec3], half_thickness: f32) -> Vec<Vec3> {
    let mut samples: Vec<Vec3> = Vec::new();
    for mut point in catmull(points) {
        point.y = point.y.max(half_thickness);
        if samples
            .last()
            .is_none_or(|last| last.distance(point) > SAME_POINT)
        {
            samples.push(point);
        }
    }
    samples
}

/// The uniform Catmull-Rom spline through every point of `points`, the
/// ends repeated as their own outer control points.
pub fn catmull(points: &[Vec3]) -> Vec<Vec3> {
    let Some(&last) = points.last() else {
        return Vec::new();
    };
    let mut control = Vec::with_capacity(points.len() + 2);
    control.push(points[0]);
    control.extend_from_slice(points);
    control.push(last);
    let mut result = Vec::new();
    for window in control.windows(4) {
        let [a, b, c, d] = [window[0], window[1], window[2], window[3]];
        for step in 0..PATH_SAMPLES {
            let t = step as f32 / PATH_SAMPLES as f32;
            let (t2, t3) = (t * t, t * t * t);
            result.push(
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                    + (3.0 * b - a - 3.0 * c + d) * t3),
            );
        }
    }
    result.push(last);
    result
}

#[cfg(test)]
#[path = "cable_path_test.rs"]
mod tests;
