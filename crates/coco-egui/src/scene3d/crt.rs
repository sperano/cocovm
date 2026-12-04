//! The CRT's offscreen passes, ported from the experiment's `view3d/crt.rs`
//! and `view3d/gl.rs`: each frame, the emulated frame is blended with the
//! decayed previous one into a phosphor surface (a ping-pong pair, so the
//! pass reads last frame's surface while it writes this frame's), the
//! glass shows that surface through the face shader (`screen.wgsl`:
//! barrel, scanlines, aperture grille, bloom and reflection), and a small
//! blurred copy of it feeds the face's bloom and lights an additive quad
//! over the glass that spills the tube's glow onto the bezel. This module
//! holds the sizes, the strengths and the geometry;
//! `crt_targets.rs` holds a window's textures and records the passes.

use glam::{Mat4, Vec3, Vec4};

/// The phosphor surface, 4:3 like the tube and finer than any CoCo mode,
/// so the glass resamples the frame once, from here.
pub const PHOSPHOR_SIZE: [u32; 2] = [640, 480];
/// The blurred copy lighting the glow quad.
pub const GLOW_SIZE: [u32; 2] = [160, 120];
/// The glow quad spans this many times the glass's width and height, so
/// the light falls past the glass onto the bezel. `glow_quad.wgsl`
/// reads it as its `QUAD_SCALE` override.
pub const GLOW_QUAD_SCALE: f32 = 1.5;
/// How far in front of the display's frontmost surface under it the glow
/// quad floats, in meters, so the bezel never pokes through it.
pub const GLOW_QUAD_LIFT: f32 = 0.004;
/// The largest persistence: a decay of 1 would never fade.
pub const PERSISTENCE_MAX: f32 = 0.95;
/// The CRT face's defaults, from the experiment: each effect barely
/// visible on its own, so the tube reads as a tube, not as a filter.
pub const DEFAULT_BARREL: f32 = 0.10;
pub const DEFAULT_SCANLINES: f32 = 0.12;
pub const DEFAULT_GRILLE: f32 = 0.08;
/// The persistence the experiment settled on: a moving image leaves a
/// faint trail, a still one is unchanged.
pub const DEFAULT_PERSISTENCE: f32 = 0.30;
/// The bloom the experiment settled on, on the face and the glow quad.
pub const DEFAULT_BLOOM: f32 = 0.12;
pub const DEFAULT_REFLECTION: f32 = 0.08;
/// The largest strength of every effect but persistence.
pub const STRENGTH_MAX: f32 = 1.0;
/// The scanline count the face assumes before the first frame: the
/// emulated canvas's height.
pub const DEFAULT_SCANLINE_COUNT: f32 = coco_core::raster::CANVAS_H as f32;
/// The least the fade darkens a surface each frame: one step of its
/// 8-bit sRGB encoding. Near black, `previous × decay` re-encodes to the
/// same byte (up to 9/255 at [`PERSISTENCE_MAX`]), so without the step a
/// faded image never reaches black.
pub const FADE_STEP: f32 = 1.0 / 255.0;

/// One CRT effect: whether it is on, and how strong it is when it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effect {
    pub on: bool,
    pub strength: f32,
}

impl Effect {
    /// The effect on at `strength`.
    pub const fn on(strength: f32) -> Self {
        Effect { on: true, strength }
    }

    /// The strength the shaders get: 0 while off, else the strength
    /// within 0..=`max`.
    pub fn level(self, max: f32) -> f32 {
        if self.on {
            self.strength.clamp(0.0, max)
        } else {
            0.0
        }
    }
}

/// How strong the CRT effects are, each with its own toggle, edited live
/// in the CRT Settings window (`crt_settings.rs`). Every strength runs
/// from 0 to [`STRENGTH_MAX`] except persistence, a decay factor capped
/// at [`PERSISTENCE_MAX`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrtParams {
    /// The face's bulge: the image curves in from the glass's corners.
    pub barrel: Effect,
    /// Dark gaps between the emulated frame's lines.
    pub scanlines: Effect,
    /// The aperture grille's red, green and blue stripes.
    pub grille: Effect,
    /// How much of the previous phosphor surface survives each frame.
    pub persistence: Effect,
    /// The blurred tube light, on the face and spilling onto the bezel
    /// (the glow quad).
    pub bloom: Effect,
    /// The room light's streak on the glass.
    pub reflection: Effect,
}

impl Default for CrtParams {
    fn default() -> Self {
        CrtParams {
            barrel: Effect::on(DEFAULT_BARREL),
            scanlines: Effect::on(DEFAULT_SCANLINES),
            grille: Effect::on(DEFAULT_GRILLE),
            persistence: Effect::on(DEFAULT_PERSISTENCE),
            bloom: Effect::on(DEFAULT_BLOOM),
            reflection: Effect::on(DEFAULT_REFLECTION),
        }
    }
}

impl CrtParams {
    /// The phosphor pass's decay factor: the persistence within
    /// 0..=[`PERSISTENCE_MAX`], 0 while it is off.
    pub fn decay(self) -> f32 {
        self.persistence.level(PERSISTENCE_MAX)
    }

    /// The glow quad's strength, the bloom's level; `None` when it draws
    /// nothing, so the quad is not drawn.
    pub fn glow_strength(self) -> Option<f32> {
        let glow = self.bloom.level(STRENGTH_MAX);
        (glow > 0.0).then_some(glow)
    }
}

/// `struct Face` of `screen.wgsl`: the face shader's strengths, each 0
/// while its effect is off.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FaceUniforms {
    /// Barrel, scanlines, grille and bloom.
    pub strengths: [f32; 4],
    /// The reflection, the frame's scanline count, and padding.
    pub glass: [f32; 4],
}

impl FaceUniforms {
    /// The face of `params` over a frame of `scanlines` lines.
    pub fn new(params: CrtParams, scanlines: f32) -> Self {
        let level = |effect: Effect| effect.level(STRENGTH_MAX);
        FaceUniforms {
            strengths: [
                level(params.barrel),
                level(params.scanlines),
                level(params.grille),
                level(params.bloom),
            ],
            glass: [level(params.reflection), scanlines, 0.0, 0.0],
        }
    }
}

/// Which of the two phosphor surfaces holds the latest frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PingPong {
    latest: usize,
}

impl PingPong {
    /// The surface the next pass reads (the latest) and the one it
    /// writes, which becomes the latest.
    pub fn advance(&mut self) -> (usize, usize) {
        let read = self.latest;
        self.latest = 1 - read;
        (read, self.latest)
    }

    /// The surface the glass shows.
    pub fn latest(self) -> usize {
        self.latest
    }
}

/// `struct Phosphor` of `phosphor.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PhosphorUniforms {
    /// The share of the previous surface kept, [`CrtParams::decay`].
    pub decay: f32,
    /// What the fade takes off the encoded value at least, [`FADE_STEP`].
    pub fade_step: f32,
    pub _padding: [f32; 2],
}

impl PhosphorUniforms {
    pub fn new(params: CrtParams) -> Self {
        PhosphorUniforms {
            decay: params.decay(),
            fade_step: FADE_STEP,
            _padding: [0.0; 2],
        }
    }
}

/// The glow quad, in world space: the plane of the glass, scaled about
/// its center, floating in front of the display. Devices face +Z
/// unrotated (`super::FloorSpot`), so the quad lies in an XY plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlowQuad {
    pub center: Vec3,
    /// Half the quad's width and height.
    pub half_extent: [f32; 2],
}

impl GlowQuad {
    /// The quad over a glass whose world box is `glass`, its X and Y
    /// extent grown by [`GLOW_QUAD_SCALE`], [`GLOW_QUAD_LIFT`] in front of
    /// the larger of `front_z` (the display's frontmost Z under the quad)
    /// and the glass's own front Z.
    pub fn over(glass: (Vec3, Vec3), front_z: f32) -> Self {
        let (low, high) = glass;
        let center = (low + high) * 0.5;
        let half = (high - low) * 0.5 * GLOW_QUAD_SCALE;
        GlowQuad {
            center: Vec3::new(center.x, center.y, front_z.max(high.z) + GLOW_QUAD_LIFT),
            half_extent: [half.x, half.y],
        }
    }

    /// The quad's X and Y footprint, low and high corners.
    pub fn footprint(glass: (Vec3, Vec3)) -> ([f32; 2], [f32; 2]) {
        let (low, high) = glass;
        let center = (low + high) * 0.5;
        let half = (high - low) * 0.5 * GLOW_QUAD_SCALE;
        (
            [center.x - half.x, center.y - half.y],
            [center.x + half.x, center.y + half.y],
        )
    }
}

/// `struct GlowQuad` of `glow_quad.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GlowQuadUniforms {
    pub view_proj: [[f32; 4]; 4],
    /// The quad's center (xyz) and its strength (w).
    pub center_strength: [f32; 4],
    /// Half the quad's width and height (xy).
    pub half_extent: [f32; 4],
}

impl GlowQuadUniforms {
    pub fn new(quad: &GlowQuad, view_proj: Mat4, strength: f32) -> Self {
        let [half_x, half_y] = quad.half_extent;
        GlowQuadUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            center_strength: quad.center.extend(strength).to_array(),
            half_extent: Vec4::new(half_x, half_y, 0.0, 0.0).to_array(),
        }
    }
}

#[cfg(test)]
#[path = "crt_test.rs"]
mod tests;
