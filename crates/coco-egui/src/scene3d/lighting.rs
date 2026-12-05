//! The scene's lights and the per-frame uniforms the scene shader reads:
//! a warm key light from the upper front left, a cool dimmer fill from the
//! right and a flat ambient term. Surfaces are lit Lambert-style, base
//! color (material × texture × vertex color) times the summed light; no
//! PBR terms.

use glam::{Mat3, Mat4, Vec3};

/// Toward the key light, from the upper front left (world space).
pub const KEY_DIRECTION: Vec3 = Vec3::new(-0.5, 1.0, 0.7);
/// Linear RGB, slightly warm.
pub const KEY_COLOR: Vec3 = Vec3::new(0.85, 0.82, 0.76);
/// Toward the fill light, low on the right, softening the key's shadows.
pub const FILL_DIRECTION: Vec3 = Vec3::new(0.8, 0.3, 0.4);
/// Linear RGB, slightly cool and about a third of the key.
pub const FILL_COLOR: Vec3 = Vec3::new(0.26, 0.28, 0.32);
/// Linear RGB, so faces turned from both lights keep their color.
pub const AMBIENT_COLOR: Vec3 = Vec3::new(0.22, 0.22, 0.24);
/// Added to the lit color of the part under the pointer (linear RGB): a
/// warm lift that shows on the dark keys and the light case alike.
pub const HIGHLIGHT_COLOR: Vec3 = Vec3::new(0.16, 0.13, 0.05);
/// Added to the lit color of a drive's activity lens while the drive is
/// selected with its motor on (linear RGB): a red that glows over the
/// lens's own dark red.
pub const LED_LIT_COLOR: Vec3 = Vec3::new(0.9, 0.04, 0.02);
/// A matrix whose determinant is at most this fraction of the volume its
/// axes would span at right angles is treated as singular: the ratio does
/// not depend on the scale, so a tiny but sound node still inverts.
const SINGULAR_RATIO: f32 = f32::EPSILON;

/// `struct Frame` of `common.wgsl`: every `vec3` padded to a `vec4`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FrameUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub key_direction: [f32; 4],
    pub key_color: [f32; 4],
    pub fill_direction: [f32; 4],
    pub fill_color: [f32; 4],
    pub ambient: [f32; 4],
}

impl FrameUniforms {
    /// This frame's uniforms for a camera's `view_proj`; the lights are
    /// fixed in the world, their directions normalized here once.
    pub fn new(view_proj: Mat4) -> Self {
        FrameUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            key_direction: KEY_DIRECTION.normalize().extend(0.0).to_array(),
            key_color: KEY_COLOR.extend(0.0).to_array(),
            fill_direction: FILL_DIRECTION.normalize().extend(0.0).to_array(),
            fill_color: FILL_COLOR.extend(0.0).to_array(),
            ambient: AMBIENT_COLOR.extend(0.0).to_array(),
        }
    }
}

/// `struct Node` of `common.wgsl`: a mesh node's world transform, the
/// matrix its normals go through, the light its surface adds while
/// hovered and the light it gives off (a lit LED).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct NodeUniforms {
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 4],
    /// Linear RGB added to the lit color; 0 when not highlighted.
    pub highlight: [f32; 4],
    /// Linear RGB the surface gives off, added like the highlight; 0
    /// unless it is a lit LED.
    pub emissive: [f32; 4],
}

/// Where [`NodeUniforms::model`] starts in a node's slot.
pub const MODEL_OFFSET: u64 = std::mem::offset_of!(NodeUniforms, model) as u64;

/// How long [`NodeUniforms::model`] is.
pub const MODEL_BYTES: usize = size_of::<[[f32; 4]; 4]>();

/// The bytes of [`NodeUniforms::model`] for `world`. A key moving only
/// translates its nodes, so their normal matrix stays as it is.
pub fn model_bytes(world: Mat4) -> [u8; MODEL_BYTES] {
    bytemuck::cast(world.to_cols_array_2d())
}

/// How long a node's transforms are: [`NodeUniforms::model`] and, right
/// after it, [`NodeUniforms::normal`].
pub const TRANSFORM_BYTES: usize = std::mem::offset_of!(NodeUniforms, highlight);

const _: () = assert!(
    std::mem::offset_of!(NodeUniforms, normal) == MODEL_BYTES && MODEL_OFFSET == 0,
    "the normal matrix follows the model matrix at the slot's start"
);

/// The bytes of [`NodeUniforms::model`] and [`NodeUniforms::normal`] for
/// `world`, written at [`MODEL_OFFSET`]: a node that turns needs its
/// normals turned too.
pub fn transform_bytes(world: Mat4) -> [u8; TRANSFORM_BYTES] {
    let uniforms = NodeUniforms::new(world);
    bytemuck::bytes_of(&uniforms)[..TRANSFORM_BYTES]
        .try_into()
        .expect("the transforms lead the slot")
}

/// Where [`NodeUniforms::highlight`] starts in a node's slot.
pub const HIGHLIGHT_OFFSET: u64 = std::mem::offset_of!(NodeUniforms, highlight) as u64;

/// The bytes of [`NodeUniforms::highlight`]: [`HIGHLIGHT_COLOR`] when
/// `on`, else none.
pub fn highlight_bytes(on: bool) -> [u8; 16] {
    let color = if on { HIGHLIGHT_COLOR } else { Vec3::ZERO };
    bytemuck::cast(color.extend(0.0).to_array())
}

/// Where [`NodeUniforms::emissive`] starts in a node's slot.
pub const EMISSIVE_OFFSET: u64 = std::mem::offset_of!(NodeUniforms, emissive) as u64;

/// The bytes of [`NodeUniforms::emissive`]: [`LED_LIT_COLOR`] when `lit`,
/// else none.
pub fn emissive_bytes(lit: bool) -> [u8; 16] {
    let color = if lit { LED_LIT_COLOR } else { Vec3::ZERO };
    bytemuck::cast(color.extend(0.0).to_array())
}

impl NodeUniforms {
    /// The inverse transpose carries normals through a non-uniform scale;
    /// a singular matrix (a node scaled to nothing), or one whose inverse
    /// overflows (a subnormal determinant), keeps `world` itself.
    pub fn new(world: Mat4) -> Self {
        let inverse = world.inverse();
        let normal = if is_singular(world) || !inverse.is_finite() {
            world
        } else {
            inverse.transpose()
        };
        NodeUniforms {
            model: world.to_cols_array_2d(),
            normal: normal.to_cols_array_2d(),
            highlight: [0.0; 4],
            emissive: [0.0; 4],
        }
    }
}

/// Whether `world`'s linear part collapses space: its determinant measured
/// against the product of its axes' lengths (Hadamard's bound), not
/// against a fixed epsilon that a small scale alone would fall under.
fn is_singular(world: Mat4) -> bool {
    let linear = Mat3::from_mat4(world);
    let volume = linear.x_axis.length() * linear.y_axis.length() * linear.z_axis.length();
    linear.determinant().abs() <= volume * SINGULAR_RATIO
}

/// `struct Material` of `scene.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaterialUniforms {
    /// Linear RGBA factor.
    pub base_color: [f32; 4],
    /// Fragments with less alpha are discarded; 0 discards nothing.
    pub alpha_cutoff: f32,
    pub _padding: [f32; 3],
}

#[cfg(test)]
#[path = "lighting_test.rs"]
mod tests;
