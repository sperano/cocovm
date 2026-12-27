//! The orbit camera's controls. Dragging turns the camera around the
//! scene's framing ([`Camera::framing`]) with its pitch clamped, scrolling
//! zooms in and out by a constant ratio per point and pinching (or
//! Ctrl/Cmd+scroll) by the gesture's ratio, both clamped too, panning
//! slides the target in the view plane within the scene's box, and
//! double-clicking the display glass dollies to [`Camera::facing`] it; a
//! second double-click goes back. Double-clicking the empty room, or
//! [`OrbitControls::reset`], eases the camera back to the framing. The
//! UI keeps an [`OrbitControls`] and
//! hands its [`Orbit`] to the renderer each frame, which makes the camera
//! of it with the scene's [`SceneGeometry`]; the renderer publishes that
//! geometry back for the UI's double-click test and its picking.

use std::sync::Arc;

use glam::{Vec2, Vec3};

use super::camera::{Camera, DEFAULT_PITCH, DEFAULT_YAW, FOV_Y, ray_hits_box};
use super::drives::DRIVES;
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
/// How long the dolly to or from the glass takes, and the reset to the
/// framing.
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
    /// How far the target is panned from the framing's, in meters.
    pub pan: Vec3,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit {
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            zoom: 1.0,
            dolly: 0.0,
            pan: Vec3::ZERO,
        }
    }
}

impl Orbit {
    /// The camera for a scene of `geometry` in a viewport `aspect` wide.
    pub fn camera(&self, geometry: &SceneGeometry, aspect: f32) -> Camera {
        let framing = Camera::framing(geometry.bounds, aspect);
        let orbiting = Camera {
            target: framing.target + self.pan,
            yaw: self.yaw,
            pitch: self.pitch,
            distance: framing.distance * self.zoom,
        };
        match geometry.screen {
            Some(screen) if self.dolly > 0.0 => {
                orbiting.blend(&Camera::facing(screen, aspect), ease(self.dolly))
            }
            _ => orbiting,
        }
    }

    /// `t` of the way (0 to 1) from `self`'s yaw, pitch, zoom and pan to
    /// `other`'s, as [`Camera::blend`] moves them; the dolly stays.
    fn blend(&self, other: &Orbit, t: f32) -> Orbit {
        Orbit {
            yaw: wrap_angle(self.yaw + wrap_angle(other.yaw - self.yaw) * t),
            pitch: self.pitch + (other.pitch - self.pitch) * t,
            zoom: self.zoom * (other.zoom / self.zoom).powf(t),
            pan: self.pan.lerp(other.pan, t),
            dolly: self.dolly,
        }
    }

    /// Whether the yaw, pitch, zoom and pan are the framing's.
    fn framed(&self) -> bool {
        Orbit {
            dolly: 0.0,
            ..*self
        } == Orbit::default()
    }
}

/// Slow at both ends of the dolly.
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// The UI's side: the [`Orbit`], where the dolly is headed and the
/// reset under way.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OrbitControls {
    orbit: Orbit,
    toward_screen: bool,
    reset: Option<Reset>,
}

/// A reset easing the camera back to the framing.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reset {
    /// The orbit it started from.
    from: Orbit,
    /// How far along: 0 at `from`, 1 on the framing.
    progress: f32,
}

impl OrbitControls {
    pub fn orbit(&self) -> Orbit {
        self.orbit
    }

    /// Whether the camera is at the glass or on its way there.
    pub fn toward_screen(&self) -> bool {
        self.toward_screen
    }

    /// Whether the camera is on its way back to the framing.
    pub fn resetting(&self) -> bool {
        self.reset.is_some()
    }

    /// Where the camera is, whether it heads for the glass and whether it
    /// resets: what any turn, zoom, pan, focus or reset changes.
    pub fn course(&self) -> (Orbit, bool, bool) {
        (self.orbit, self.toward_screen, self.resetting())
    }

    /// Whether the camera takes the pointer's turns, zooms and pans: not
    /// at the glass. Taking one stops a reset where it is.
    fn steerable(&mut self) -> bool {
        if self.toward_screen {
            return false;
        }
        self.reset = None;
        true
    }

    /// Eases the camera back to the framing over [`DOLLY_SECONDS`], out of
    /// the glass too.
    pub fn reset(&mut self) {
        self.toward_screen = false;
        self.reset = (!self.orbit.framed()).then_some(Reset {
            from: self.orbit,
            progress: 0.0,
        });
    }

    /// Turns the camera by a drag of `delta` points (+Y down), as if the
    /// scene were grabbed: right turns it right, down tips its top toward
    /// the viewer. Ignored at the glass.
    pub fn drag(&mut self, delta: Vec2) {
        if delta == Vec2::ZERO || !self.steerable() {
            return;
        }
        let orbit = &mut self.orbit;
        orbit.yaw = wrap_angle(orbit.yaw - delta.x * RADIANS_PER_POINT);
        orbit.pitch = (orbit.pitch + delta.y * RADIANS_PER_POINT).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Zooms by `points` of scrolling: positive (scrolling up) moves in.
    /// Ignored at the glass.
    pub fn scroll(&mut self, points: f32) {
        if points == 0.0 || !self.steerable() {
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
        if ratio == 1.0 || !(ratio.is_finite() && ratio > 0.0) || !self.steerable() {
            return;
        }
        let zoom = self.orbit.zoom / ratio;
        self.orbit.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// Pans by a drag of `delta` points (+Y down) over a viewport
    /// `height` points tall and `aspect` wide, as if the scene were
    /// grabbed at the target's depth: it follows the pointer. The target
    /// stays within the scene's box, so the camera keeps looking at the
    /// machine. Ignored at the glass, on the way back from it (the
    /// camera drawn is then nearer than the orbit, so the grabbed point
    /// would slip off the pointer) and before the scene is framed. Off
    /// the glass, it stops a reset even while the dolly holds the pan.
    pub fn pan(&mut self, delta: Vec2, geometry: &SceneGeometry, height: f32, aspect: f32) {
        let Some((min, max)) = geometry.bounds else {
            return;
        };
        if delta == Vec2::ZERO
            || !(height.is_finite() && height > 0.0)
            || !self.steerable()
            || self.orbit.dolly > 0.0
        {
            return;
        }
        let distance = Camera::framing(geometry.bounds, aspect).distance * self.orbit.zoom;
        let meters_per_point = 2.0 * distance * (FOV_Y / 2.0).tan() / height;
        let (right, up) = view_plane(self.orbit.yaw, self.orbit.pitch);
        let moved = (up * delta.y - right * delta.x) * meters_per_point;
        let half = (max - min) / 2.0;
        self.orbit.pan = (self.orbit.pan + moved).clamp(-half, half);
    }

    /// A double-click at `ndc` (normalized device coordinates, +Y up) of
    /// a viewport `aspect` wide, each drive door as far open as `doors`
    /// draws it: on the glass, heads there; on the empty room
    /// ([`hits_machine`]), resets; at the glass, anywhere, heads back.
    pub fn double_click(
        &mut self,
        ndc: Vec2,
        geometry: &SceneGeometry,
        aspect: f32,
        doors: [f32; DRIVES],
    ) {
        if self.toward_screen {
            self.toward_screen = false;
            return;
        }
        let (origin, direction) = self.orbit.camera(geometry, aspect).ray(aspect, ndc);
        if geometry
            .screen
            .is_some_and(|screen| ray_hits_box(origin, direction, screen))
        {
            self.toward_screen = true;
            self.reset = None;
        } else if !hits_machine(geometry, origin, direction, doors) {
            self.reset();
        }
    }

    /// Moves the dolly and the reset on by `seconds` (at most
    /// [`MAX_STEP_SECONDS`]); whether either is still moving.
    pub fn advance(&mut self, seconds: f32) -> bool {
        let step = seconds.clamp(0.0, MAX_STEP_SECONDS) / DOLLY_SECONDS;
        let resetting = self.advance_reset(step);
        let goal = if self.toward_screen { 1.0 } else { 0.0 };
        let dolly = &mut self.orbit.dolly;
        *dolly = if goal > *dolly {
            (*dolly + step).min(goal)
        } else {
            (*dolly - step).max(goal)
        };
        *dolly != goal || resetting
    }

    /// Moves the reset on by `step` of its way; whether it goes on.
    fn advance_reset(&mut self, step: f32) -> bool {
        let Some(reset) = &mut self.reset else {
            return false;
        };
        reset.progress = (reset.progress + step).min(1.0);
        let framing = Orbit {
            dolly: self.orbit.dolly,
            ..Orbit::default()
        };
        let from = Orbit {
            dolly: self.orbit.dolly,
            ..reset.from
        };
        if reset.progress < 1.0 {
            self.orbit = from.blend(&framing, ease(reset.progress));
            return true;
        }
        self.orbit = framing;
        self.reset = None;
        false
    }
}

/// Whether the ray from `origin` along `direction` meets the machine:
/// any drawn triangle, each drive door as far open as `doors`, or, before
/// the triangles are published, the scene's box.
fn hits_machine(
    geometry: &SceneGeometry,
    origin: Vec3,
    direction: Vec3,
    doors: [f32; DRIVES],
) -> bool {
    match (&geometry.pick, geometry.bounds) {
        (Some(pick), _) => pick.hits(origin, direction, doors),
        (None, Some(bounds)) => ray_hits_box(origin, direction, bounds),
        (None, None) => false,
    }
}

/// The view plane's right and up unit vectors seen from `yaw` and
/// `pitch` ([`Camera::eye`]).
fn view_plane(yaw: f32, pitch: f32) -> (Vec3, Vec3) {
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let back = Vec3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch);
    let right = Vec3::new(cos_yaw, 0.0, -sin_yaw);
    (right, back.cross(right))
}

/// `angle` in -π..π.
fn wrap_angle(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
#[path = "orbit_test.rs"]
mod tests;
