//! The view the scene is drawn from: a camera orbiting a target point.
//! [`Camera::framing`] fits the whole scene in the window and
//! [`Camera::facing`] a display glass; the orbit controls
//! (`orbit.rs`) steer the camera between and around them.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3, camera};

/// Vertical field of view: a moderate lens, little perspective distortion.
pub const FOV_Y: f32 = std::f32::consts::FRAC_PI_4;
/// The opening view looks from the right of center…
pub const DEFAULT_YAW: f32 = 20.0 * std::f32::consts::PI / 180.0;
/// …and from above, down onto the keyboard, low enough for the room's
/// horizon to show along the top of the view (under half of [`FOV_Y`]).
pub const DEFAULT_PITCH: f32 = 14.0 * std::f32::consts::PI / 180.0;
/// Room left around the scene's bounding sphere when framing it.
pub const FRAME_MARGIN: f32 = 1.1;
/// The near plane, as a fraction of the camera's distance to its target.
pub const NEAR_FRACTION: f32 = 0.01;
/// The far plane, as a multiple of that distance.
pub const FAR_MULTIPLE: f32 = 10.0;
/// The distance used for a scene without geometry, in meters.
pub const EMPTY_SCENE_DISTANCE: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// The point looked at, in world space.
    pub target: Vec3,
    /// Around +Y, from +Z (in front of the scene) toward +X.
    pub yaw: f32,
    /// Above the floor plane.
    pub pitch: f32,
    /// From the target, in meters.
    pub distance: f32,
}

impl Camera {
    /// The opening view of a scene within `bounds` (`None`: no geometry):
    /// the bounding sphere fills the narrower of the two fields of view.
    pub fn framing(bounds: Option<(Vec3, Vec3)>, aspect: f32) -> Camera {
        let Some((min, max)) = bounds else {
            return Camera {
                target: Vec3::ZERO,
                yaw: DEFAULT_YAW,
                pitch: DEFAULT_PITCH,
                distance: EMPTY_SCENE_DISTANCE,
            };
        };
        let radius = (max - min).length() / 2.0;
        let half_fov = narrower_half_fov(aspect);
        Camera {
            target: (min + max) / 2.0,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            distance: (radius * FRAME_MARGIN / half_fov.sin()).max(f32::EPSILON),
        }
    }

    /// Squarely in front of a display glass within `screen`, at the
    /// distance where the glass fills the window as far as it can without
    /// being cropped. Every device faces +Z (`super::FloorSpot`), so the
    /// camera looks down -Z.
    pub fn facing((min, max): (Vec3, Vec3), aspect: f32) -> Camera {
        let center = (min + max) / 2.0;
        let half = (max - min) / 2.0;
        let tan_vertical = (FOV_Y / 2.0).tan();
        let fit = (half.y / tan_vertical).max(half.x / (tan_vertical * aspect));
        Camera {
            target: center,
            yaw: 0.0,
            pitch: 0.0,
            // From the front of the glass, not its middle.
            distance: (fit + half.z).max(f32::EPSILON),
        }
    }

    /// `t` of the way (0 to 1) from `self` to `other`: the target in a
    /// line, the yaw the short way round, the distance at a constant
    /// rate of change.
    pub fn blend(&self, other: &Camera, t: f32) -> Camera {
        let turn = (other.yaw - self.yaw + PI).rem_euclid(TAU) - PI;
        Camera {
            target: self.target.lerp(other.target, t),
            yaw: self.yaw + turn * t,
            pitch: self.pitch + (other.pitch - self.pitch) * t,
            distance: self.distance * (other.distance / self.distance).powf(t),
        }
    }

    /// The ray through `ndc` (normalized device coordinates, +Y up) of a
    /// viewport `aspect` wide: its origin on the near plane and its unit
    /// direction.
    pub fn ray(&self, aspect: f32, ndc: Vec2) -> (Vec3, Vec3) {
        let inverse = self.view_proj(aspect).inverse();
        let near = inverse.project_point3(ndc.extend(0.0));
        let far = inverse.project_point3(ndc.extend(1.0));
        (near, (far - near).normalize())
    }

    /// The camera's position in world space.
    pub fn eye(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let direction = Vec3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch);
        self.target + direction * self.distance
    }

    /// World to clip space for a viewport `aspect` (width / height) wide,
    /// with wgpu's 0..1 depth range.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = camera::rh::view::look_at_mat4(self.eye(), self.target, Vec3::Y);
        let near = self.distance * NEAR_FRACTION;
        let far = self.distance * FAR_MULTIPLE;
        // DirectX's convention is wgpu's: Z in 0..1, Y up.
        camera::rh::proj::directx::perspective(FOV_Y, aspect, near, far) * view
    }
}

/// Whether the ray from `origin` along `direction` meets the box
/// `(min, max)` ahead of its origin (or from inside it).
pub fn ray_hits_box(origin: Vec3, direction: Vec3, (min, max): (Vec3, Vec3)) -> bool {
    let inverse = direction.recip();
    let to_min = (min - origin) * inverse;
    let to_max = (max - origin) * inverse;
    let enter = to_min.min(to_max).max_element();
    let leave = to_min.max(to_max).min_element();
    enter <= leave && leave >= 0.0
}

/// Half the narrower field of view: the vertical one, or the horizontal one
/// of a window taller than wide.
fn narrower_half_fov(aspect: f32) -> f32 {
    let half_vertical = FOV_Y / 2.0;
    if aspect >= 1.0 {
        half_vertical
    } else {
        (half_vertical.tan() * aspect).atan()
    }
}

#[cfg(test)]
#[path = "camera_test.rs"]
mod tests;
