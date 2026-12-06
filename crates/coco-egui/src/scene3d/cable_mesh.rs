//! Cable geometry: a 2D profile swept along a center line, capped at both
//! ends. A round lead is a circle carried along by parallel transport (no
//! twist); the FD-502 ribbon is a flat band kept lying flat where it can
//! (its width horizontal), as `desk-scene/cables.py` `strip` builds it; a
//! plug is its profile extruded straight out of the port.

use glam::{Quat, Vec2, Vec3};

use super::model::{Primitive, Vertex};

/// Segments around a round lead or plug (`cables.py` `PLUG_SEGMENTS`).
pub const ROUND_SEGMENTS: usize = 24;
/// A tangent shorter than this is no direction.
const DEGENERATE: f32 = 1e-9;
const WHITE: [f32; 4] = [1.0; 4];

/// A point on a center line and the axes the profile is laid out on:
/// profile (x, y) goes to `origin + across * x + up * y`. `across`,
/// `up` and `tangent` are unit length and right-handed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub origin: Vec3,
    pub tangent: Vec3,
    pub across: Vec3,
    pub up: Vec3,
}

/// The direction of the center line at each of `centers`, from its
/// neighbors (one-sided at the ends); the previous one where they meet.
fn tangents(centers: &[Vec3]) -> Vec<Vec3> {
    let last = centers.len().saturating_sub(1);
    let mut previous = Vec3::X;
    (0..centers.len())
        .map(|i| {
            let step = centers[(i + 1).min(last)] - centers[i.saturating_sub(1)];
            previous = step.try_normalize().unwrap_or(previous);
            previous
        })
        .collect()
}

/// Any unit vector square to `tangent`, preferring a horizontal one.
fn square_to(tangent: Vec3) -> Vec3 {
    tangent
        .cross(Vec3::Y)
        .try_normalize()
        .unwrap_or_else(|| tangent.cross(Vec3::X).normalize())
}

/// Frames along `centers` that turn no more than the line does
/// (parallel transport), for a round lead.
pub fn round_frames(centers: &[Vec3]) -> Vec<Frame> {
    let tangents = tangents(centers);
    let mut across = tangents.first().map_or(Vec3::X, |&t| square_to(t));
    let mut previous = tangents.first().copied().unwrap_or(Vec3::Z);
    centers
        .iter()
        .zip(tangents)
        .map(|(&origin, tangent)| {
            across = (Quat::from_rotation_arc(previous, tangent) * across)
                .reject_from(tangent)
                .try_normalize()
                .unwrap_or_else(|| square_to(tangent));
            previous = tangent;
            Frame {
                origin,
                tangent,
                across,
                up: tangent.cross(across),
            }
        })
        .collect()
}

/// Frames along `centers` whose `across` stays horizontal (tangent × up),
/// keeping the last one through a vertical run, for the ribbon.
pub fn flat_frames(centers: &[Vec3]) -> Vec<Frame> {
    let mut across = Vec3::X;
    centers
        .iter()
        .zip(tangents(centers))
        .map(|(&origin, tangent)| {
            across = tangent.cross(Vec3::Y).try_normalize().unwrap_or(across);
            Frame {
                origin,
                tangent,
                across,
                up: tangent.cross(across),
            }
        })
        .collect()
}

/// A circle of `radius` around the origin, [`ROUND_SEGMENTS`] points.
pub fn circle(radius: f32) -> Vec<Vec2> {
    (0..ROUND_SEGMENTS)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / ROUND_SEGMENTS as f32;
            Vec2::new(angle.cos(), angle.sin()) * radius
        })
        .collect()
}

/// A `width` × `height` rectangle centered on (`offset`, 0).
pub fn rectangle(width: f32, height: f32, offset: f32) -> Vec<Vec2> {
    let (w, h) = (width / 2.0, height / 2.0);
    [(-w, -h), (w, -h), (w, h), (-w, h)]
        .into_iter()
        .map(|(x, y)| Vec2::new(x + offset, y))
        .collect()
}

/// How a swept profile is shaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shading {
    /// Normals point away from the profile's center (a circle).
    Smooth,
    /// Each profile edge is a flat face (a rectangle).
    Flat,
}

/// `profile` swept through `frames`, both ends capped, as one primitive
/// of `material`. Triangles wind counter-clockwise seen from outside.
pub fn sweep(profile: &[Vec2], shading: Shading, frames: &[Frame], material: usize) -> Primitive {
    let mut out = Builder::default();
    if frames.len() < 2 || profile.len() < 3 {
        return out.finish(material);
    }
    let center = profile.iter().copied().sum::<Vec2>() / profile.len() as f32;
    let n = profile.len();
    for edge in 0..n {
        let (a, b) = (profile[edge], profile[(edge + 1) % n]);
        let flat = (Vec2::new(b.y - a.y, a.x - b.x)).normalize_or_zero();
        let flat = if flat.dot((a + b) / 2.0 - center) < 0.0 {
            -flat
        } else {
            flat
        };
        let normal_of = |p: Vec2| match shading {
            Shading::Smooth => (p - center).normalize_or_zero(),
            Shading::Flat => flat,
        };
        for pair in frames.windows(2) {
            let quad = [(pair[0], a), (pair[0], b), (pair[1], b), (pair[1], a)]
                .map(|(frame, p)| out.vertex(place(&frame, p), lay(&frame, normal_of(p))));
            out.quad(quad);
        }
    }
    let first = &frames[0];
    let last = &frames[frames.len() - 1];
    out.cap(profile, first, -first.tangent);
    out.cap(profile, last, last.tangent);
    out.finish(material)
}

fn place(frame: &Frame, p: Vec2) -> Vec3 {
    frame.origin + frame.across * p.x + frame.up * p.y
}

fn lay(frame: &Frame, n: Vec2) -> Vec3 {
    (frame.across * n.x + frame.up * n.y).normalize_or_zero()
}

#[derive(Default)]
struct Builder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

impl Builder {
    fn vertex(&mut self, position: Vec3, normal: Vec3) -> u32 {
        let index = u32::try_from(self.vertices.len()).expect("a cable fits u32 indices");
        self.vertices.push(Vertex {
            position: position.to_array(),
            normal: normal.to_array(),
            uv: [0.0; 2],
            color: WHITE,
        });
        index
    }

    /// Two triangles over `quad`, wound to face along its normals.
    fn quad(&mut self, [a, b, c, d]: [u32; 4]) {
        self.triangle(a, b, c);
        self.triangle(a, c, d);
    }

    /// A triangle wound counter-clockwise seen from the side its vertex
    /// normals point to; a degenerate one is dropped.
    fn triangle(&mut self, a: u32, b: u32, c: u32) {
        let at = |i: u32| Vec3::from(self.vertices[i as usize].position);
        let face = (at(b) - at(a)).cross(at(c) - at(a));
        if face.length_squared() < DEGENERATE * DEGENERATE {
            return;
        }
        let normal: Vec3 = [a, b, c]
            .iter()
            .map(|&i| Vec3::from(self.vertices[i as usize].normal))
            .sum();
        let order = if face.dot(normal) < 0.0 {
            [a, c, b]
        } else {
            [a, b, c]
        };
        self.indices.extend(order);
    }

    /// A flat fan over `profile` laid on `frame`, facing `normal`.
    fn cap(&mut self, profile: &[Vec2], frame: &Frame, normal: Vec3) {
        let ring: Vec<u32> = profile
            .iter()
            .map(|&p| self.vertex(place(frame, p), normal))
            .collect();
        for i in 1..ring.len() - 1 {
            self.triangle(ring[0], ring[i], ring[i + 1]);
        }
    }

    fn finish(self, material: usize) -> Primitive {
        Primitive {
            vertices: self.vertices,
            indices: self.indices,
            material: Some(material),
        }
    }
}

#[cfg(test)]
#[path = "cable_mesh_test.rs"]
mod tests;
