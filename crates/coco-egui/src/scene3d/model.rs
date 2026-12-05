//! One device model decoded from its GLB, ready for the GPU upload: the node
//! hierarchy with each node's name and extras (keys, moving parts and
//! `Port | …` empties stay addressable), triangle meshes with vertex colors,
//! the materials' base color, the base-color textures with their mip
//! chains, and the animation clips. Everything is in glTF axes and meters
//! (+Y up), the conversion from the Blender sources done once at load
//! (`blender.rs`).

use glam::{Mat4, Quat, Vec3};
use serde_json::{Map, Value};

use super::clip::Clip;

/// A model's node, in the GLB's order.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// The Blender object name; empty when the GLB has none.
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    /// The transform relative to the parent.
    pub local: Transform,
    pub mesh: Option<usize>,
    /// The node's glTF extras, lengths in meters (`blender.rs`).
    pub extras: Map<String, Value>,
}

/// A node transform: scale, then rotation, then translation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    pub primitives: Vec<Primitive>,
}

/// One draw: an indexed triangle list with one material.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Primitive {
    pub vertices: Vec<Vertex>,
    /// Triangle list, three per face.
    pub indices: Vec<u32>,
    /// Index into [`Model::materials`]; `None` is [`Material::DEFAULT`].
    pub material: Option<usize>,
}

/// A vertex as the GPU reads it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// The texture coordinates the material's base-color texture reads
    /// (its `texCoord` set; set 0 without a texture).
    pub uv: [f32; 2],
    /// Linear RGBA `COLOR_0`; opaque white without one.
    pub color: [f32; 4],
}

/// How a material's alpha is used (glTF `alphaMode`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AlphaMode {
    Opaque,
    /// Fragments below the cutoff are discarded.
    Mask(f32),
    Blend,
}

/// The material the renderer needs: base color, no PBR terms.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    /// Linear RGBA factor, multiplied by the texture and the vertex color.
    pub base_color: [f32; 4],
    /// Index into [`Model::textures`].
    pub base_color_texture: Option<usize>,
    pub alpha: AlphaMode,
    pub double_sided: bool,
}

impl Material {
    /// The glTF default material, for a primitive without one.
    pub const DEFAULT: Material = Material {
        name: String::new(),
        base_color: [1.0; 4],
        base_color_texture: None,
        alpha: AlphaMode::Opaque,
        double_sided: false,
    };
}

/// [`Material::DEFAULT`] with a `'static` address to lend out.
pub static DEFAULT_MATERIAL: Material = Material::DEFAULT;

/// A glTF texture: an image and how it is sampled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Texture {
    /// Index into [`Model::images`]; textures may share one.
    pub image: usize,
    pub sampler: Sampler,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    Repeat,
    MirroredRepeat,
    ClampToEdge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Nearest,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sampler {
    pub wrap_u: Wrap,
    pub wrap_v: Wrap,
    pub mag: Filter,
    pub min: Filter,
    /// Between mip levels; `None` samples the full-size level only.
    pub mipmap: Option<Filter>,
}

impl Sampler {
    /// The sampler of a texture without one. glTF leaves the filters to the
    /// implementation; trilinear keeps the small key legends readable from
    /// afar.
    pub const DEFAULT: Sampler = Sampler {
        wrap_u: Wrap::Repeat,
        wrap_v: Wrap::Repeat,
        mag: Filter::Linear,
        min: Filter::Linear,
        mipmap: Some(Filter::Linear),
    };
}

/// A decoded sRGB RGBA8 image and its mip chain, largest first, each level
/// half the size of the one before down to 1×1.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Level 0 is `width`×`height`. Emptied by [`Model::release_pixels`]
    /// once the GPU holds them.
    pub levels: Vec<Vec<u8>>,
}

/// A decoded GLB.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    pub nodes: Vec<Node>,
    /// The scene's root nodes (one for an asset that keeps the contract).
    pub roots: Vec<usize>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub textures: Vec<Texture>,
    pub images: Vec<Image>,
    /// The animation clips, in the GLB's order.
    pub clips: Vec<Clip>,
}

impl Model {
    /// The first node named `name`.
    pub fn node(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == name)
    }

    /// The first clip named `name`.
    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|clip| clip.name == name)
    }

    /// The `Port | …` empty whose `port` extra is `port`. Ports are looked
    /// up by that property, never by the node name, which Blender renames
    /// on a clash.
    pub fn port(&self, port: &str) -> Option<usize> {
        self.nodes
            .iter()
            .position(|node| node.extras.get("port").and_then(Value::as_str) == Some(port))
    }

    /// `node`'s transform relative to the model's root space.
    pub fn world(&self, node: usize) -> Mat4 {
        let mut matrix = self.nodes[node].local.matrix();
        let mut parent = self.nodes[node].parent;
        while let Some(index) = parent {
            matrix = self.nodes[index].local.matrix() * matrix;
            parent = self.nodes[index].parent;
        }
        matrix
    }

    /// The axis-aligned box around every vertex in root space, `None` for a
    /// model without geometry. Tests check decoded assets with it; the
    /// scene frames its drawn meshes (`layout::scene_bounds`) instead.
    #[cfg(test)]
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut bounds: Option<(Vec3, Vec3)> = None;
        for (index, node) in self.nodes.iter().enumerate() {
            let Some(mesh) = node.mesh else { continue };
            let world = self.world(index);
            let vertices = self.meshes[mesh]
                .primitives
                .iter()
                .flat_map(|p| &p.vertices);
            for vertex in vertices {
                let point = world.transform_point3(Vec3::from(vertex.position));
                let (min, max) = bounds.get_or_insert((point, point));
                *min = min.min(point);
                *max = max.max(point);
            }
        }
        bounds
    }

    /// The material `primitive` draws with.
    pub fn material(&self, primitive: &Primitive) -> &Material {
        primitive
            .material
            .and_then(|index| self.materials.get(index))
            .unwrap_or(&DEFAULT_MATERIAL)
    }

    /// Drops the image pixels, which only the GPU upload reads, keeping
    /// each image's name and size.
    pub fn release_pixels(&mut self) {
        for image in &mut self.images {
            image.levels = Vec::new();
        }
    }
}

#[cfg(test)]
#[path = "model_test.rs"]
mod tests;
