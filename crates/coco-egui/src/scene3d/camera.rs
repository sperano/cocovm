//! The view the scene is drawn from: a camera orbiting a target point,
//! framed so the whole scene fits the window. Only that fixed framing
//! exists for now; orbit and zoom controls will drive the same yaw, pitch
//! and distance.

use glam::{Mat4, Vec3, camera};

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
