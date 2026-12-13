//! The orbit camera's controls. Dragging turns the camera around the
//! scene's framing ([`Camera::framing`]) with its pitch clamped, scrolling
//! zooms in and out by a constant ratio per point and pinching (or
//! Ctrl/Cmd+scroll) by the gesture's ratio, both clamped too, and
//! double-clicking the display glass dollies to [`Camera::facing`] it; a
//! second double-click goes back. The UI keeps an [`OrbitControls`] and
//! hands its [`Orbit`] to the renderer each frame, which makes the camera
//! of it with the scene's [`SceneGeometry`]; the renderer publishes that
//! geometry back for the UI's double-click test and its picking.

use std::sync::Arc;

use glam::{Vec2, Vec3};

use super::camera::{Camera, DEFAULT_PITCH, DEFAULT_YAW, ray_hits_box};
use super::pick::PickScene;
use super::transport::TransportTimings;

const DEGREE: f32 = std::f32::consts::PI / 180.0;
/// How far a drag of one point turns the camera, in radians.
pub const RADIANS_PER_POINT: f32 = 0.3 * DEGREE;
/// The lowest pitch, just above the target's height: the camera never
/// looks up at the scene nor sinks under the floor.
pub const MIN_PITCH: f32 = 2.0 * DEGREE;
/// The highest pitch, short of straight down, where the yaw would flip.
pub const MAX_PITCH: f32 = 80.0 * DEGREE;
/// How much a point of scrolling scales the distance, as a power of e: a
/// mouse wheel's notch (50 points in egui) is about 10%.
pub const ZOOM_PER_POINT: f32 = 0.002;
/// The distance's limits, as multiples of the framing's.
pub const MIN_ZOOM: f32 = 0.3;
pub const MAX_ZOOM: f32 = 3.0;
/// How long the dolly to or from the glass takes.
pub const DOLLY_SECONDS: f32 = 0.6;
/// The longest step the dolly takes in one frame, so a frame after an idle
/// spell still shows the move.
pub const MAX_STEP_SECONDS: f32 = 1.0 / 30.0;

/// What the camera frames, in world space; `None` where there is nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneGeometry {
    /// Every drawn mesh.
    pub bounds: Option<(Vec3, Vec3)>,
    /// The display glass ([`super::SCREEN_NODE`]).
    pub screen: Option<(Vec3, Vec3)>,
    /// Every drawn triangle, for the pointer's picking (`pick.rs`).
    pub pick: Option<Arc<PickScene>>,
    /// The CCR-81's clip timings, for the view to pose its transport
    /// (`tape.rs`); `None` without a recorder.
    pub transport: Option<TransportTimings>,
}

/// Where the camera is, relative to the scene: what the renderer needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    /// The distance, as a multiple of the framing's.
    pub zoom: f32,
    /// How far along the dolly to the glass: 0 orbiting, 1 facing it.
    pub dolly: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            zoom: 1.0,
            dolly: 0.0,
        }
    }
}

impl Orbit {
    /// The camera for a scene of `geometry` in a viewport `aspect` wide.
    pub fn camera(&self, geometry: &SceneGeometry, aspect: f32) -> Camera {
        let framing = Camera::framing(geometry.bounds, aspect);
        let orbiting = Camera {
            yaw: self.yaw,
            pitch: self.pitch,
            distance: framing.distance * self.zoom,
            ..framing
        };
        match geometry.screen {
            Some(screen) if self.dolly > 0.0 => {
                orbiting.blend(&Camera::facing(screen, aspect), ease(self.dolly))
            }
            _ => orbiting,
        }
    }
}

/// Slow at both ends of the dolly.
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// The UI's side: the [`Orbit`] and where the dolly is headed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OrbitControls {
    orbit: Orbit,
    toward_screen: bool,
}

impl OrbitControls {
    pub fn orbit(&self) -> Orbit {
        self.orbit
    }

    /// Whether the camera is at the glass or on its way there.
    pub fn toward_screen(&self) -> bool {
        self.toward_screen
    }

    /// Turns the camera by a drag of `delta` points (+Y down), as if the
    /// scene were grabbed: right turns it right, down tips its top toward
    /// the viewer. Ignored at the glass.
    pub fn drag(&mut self, delta: Vec2) {
        if self.toward_screen {
            return;
        }
        let orbit = &mut self.orbit;
        orbit.yaw = wrap_angle(orbit.yaw - delta.x * RADIANS_PER_POINT);
        orbit.pitch = (orbit.pitch + delta.y * RADIANS_PER_POINT).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Zooms by `points` of scrolling: positive (scrolling up) moves in.
    /// Ignored at the glass.
    pub fn scroll(&mut self, points: f32) {
        if self.toward_screen {
            return;
        }
        let zoom = self.orbit.zoom * (-points * ZOOM_PER_POINT).exp();
        self.orbit.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// Zooms by a pinch or Ctrl/Cmd+scroll's `ratio` (egui's
    /// `zoom_delta`): above 1 (spreading) moves in by that ratio, below 1
    /// moves out. Ignored at the glass, and when `ratio` is not a positive
    /// finite number.
    pub fn magnify(&mut self, ratio: f32) {
        if self.toward_screen || !(ratio.is_finite() && ratio > 0.0) {
            return;
        }
        let zoom = self.orbit.zoom / ratio;
        self.orbit.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// A double-click at `ndc` (normalized device coordinates, +Y up) of
    /// a viewport `aspect` wide: on the glass, heads there; at the glass,
    /// anywhere, heads back.
    pub fn double_click(&mut self, ndc: Vec2, geometry: &SceneGeometry, aspect: f32) {
        if self.toward_screen {
            self.toward_screen = false;
            return;
        }
        let Some(screen) = geometry.screen else {
            return;
        };
        let (origin, direction) = self.orbit.camera(geometry, aspect).ray(aspect, ndc);
        self.toward_screen = ray_hits_box(origin, direction, screen);
    }

    /// Moves the dolly on by `seconds` (at most [`MAX_STEP_SECONDS`]);
    /// whether it is still moving.
    pub fn advance(&mut self, seconds: f32) -> bool {
        let goal = if self.toward_screen { 1.0 } else { 0.0 };
        let step = seconds.clamp(0.0, MAX_STEP_SECONDS) / DOLLY_SECONDS;
        let dolly = &mut self.orbit.dolly;
        *dolly = if goal > *dolly {
            (*dolly + step).min(goal)
        } else {
            (*dolly - step).max(goal)
        };
        *dolly != goal
    }
}

/// `angle` in -π..π.
fn wrap_angle(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
#[path = "orbit_test.rs"]
mod tests;
