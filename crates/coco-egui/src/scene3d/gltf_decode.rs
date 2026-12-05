//! Decodes a GLB into a [`Model`]: nodes, triangle meshes, materials,
//! their base-color textures (PNG, decoded with their mip chains) and the
//! animation clips (`gltf_anim.rs`). Only self-contained binary glTF is
//! read: the bundle's GLBs carry their buffers and images in the file.

use std::fmt;
use std::path::Path;

use glam::{Quat, Vec3};
use gltf::Gltf;
use gltf::Semantic;
use gltf::buffer::Source as BufferSource;
use gltf::image::Source as ImageSource;
use gltf::mesh::Mode;
use gltf::texture::{MagFilter, MinFilter, WrappingMode};
use image::imageops::{self, FilterType};
use serde_json::{Map, Value};

use super::blender;
use super::gltf_anim;
use super::model::{
    AlphaMode, Filter, Image, Material, Mesh, Model, Node, Primitive, Sampler, Texture, Transform,
    Vertex, Wrap,
};

/// The only image type the loader decodes; the bundle's textures are PNGs.
pub const PNG_MIME: &str = "image/png";
/// glTF's `alphaCutoff` default.
const DEFAULT_ALPHA_CUTOFF: f32 = 0.5;
const OPAQUE_WHITE: [f32; 4] = [1.0; 4];
/// The normal of a triangle without an area.
const FALLBACK_NORMAL: [f32; 3] = [0.0, 1.0, 0.0];

/// Why a GLB could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The file could not be read.
    Read(String),
    /// Not a glTF 2.0 file the `gltf` crate accepts.
    Gltf(String),
    /// A buffer or image outside the file (a URI); only self-contained GLBs
    /// are read.
    External,
    /// A buffer view past the end of the GLB's binary chunk, or data a
    /// primitive declares that cannot be read.
    Truncated,
    /// An image type other than [`PNG_MIME`].
    ImageType(String),
    /// An image that does not decode as PNG; holds the image name.
    Image(String, String),
    /// A primitive that is not a triangle list, strip or fan.
    Mode(String),
    /// An index past the primitive's vertices.
    Index(u32),
    /// The `TEXCOORD_<n>` set a primitive's base-color texture reads,
    /// absent from the primitive.
    NoUvSet(u32),
    /// A node listed as a child twice, or its own ancestor: the nodes do
    /// not form a tree.
    NodeGraph(usize),
    /// An animation channel (its index in its animation) whose keyframe
    /// times and values do not pair up, or whose times go backward.
    Animation(usize),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Read(error) => write!(f, "cannot read the model: {error}"),
            LoadError::Gltf(error) => write!(f, "not a glTF model: {error}"),
            LoadError::External => f.write_str("the model refers to data outside its file"),
            LoadError::Truncated => f.write_str("the model's binary data is truncated"),
            LoadError::ImageType(mime) => write!(f, "unsupported texture type {mime}"),
            LoadError::Image(name, error) => write!(f, "texture {name:?} does not decode: {error}"),
            LoadError::Mode(mode) => write!(f, "unsupported primitive mode {mode}"),
            LoadError::Index(index) => write!(f, "vertex index {index} is out of range"),
            LoadError::NoUvSet(set) => {
                write!(f, "a textured mesh primitive has no TEXCOORD_{set}")
            }
            LoadError::NodeGraph(node) => write!(f, "node {node} is not part of a node tree"),
            LoadError::Animation(channel) => {
                write!(
                    f,
                    "animation channel {channel} has keyframes that do not pair up or go backward"
                )
            }
        }
    }
}

impl std::error::Error for LoadError {}

/// Reads and decodes the GLB at `path`.
pub fn load(path: &Path) -> Result<Model, LoadError> {
    let glb = std::fs::read(path).map_err(|error| LoadError::Read(error.to_string()))?;
    decode(&glb)
}

/// Decodes a binary glTF.
pub fn decode(glb: &[u8]) -> Result<Model, LoadError> {
    let gltf = Gltf::from_slice(glb).map_err(|error| LoadError::Gltf(error.to_string()))?;
    let blob = gltf.blob.as_deref();
    let document = &gltf.document;
    for buffer in document.buffers() {
        if let BufferSource::Uri(_) = buffer.source() {
            return Err(LoadError::External);
        }
    }
    let images = document
        .images()
        .map(|image| decode_image(&image, blob))
        .collect::<Result<_, _>>()?;
    let meshes = document
        .meshes()
        .map(|mesh| decode_mesh(&mesh, blob))
        .collect::<Result<_, _>>()?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    Ok(Model {
        nodes: decode_nodes(document)?,
        roots: scene.map_or_else(Vec::new, |scene| scene.nodes().map(|n| n.index()).collect()),
        meshes,
        materials: document.materials().map(|m| decode_material(&m)).collect(),
        textures: document.textures().map(|t| decode_texture(&t)).collect(),
        images,
        clips: gltf_anim::decode_clips(document, blob)?,
    })
}

/// The nodes with their parents. glTF's nodes form disjoint trees: a node
/// with two parents, or its own ancestor, is refused, so that walking up
/// from any node ends at a root.
fn decode_nodes(document: &gltf::Document) -> Result<Vec<Node>, LoadError> {
    let mut nodes: Vec<Node> = document.nodes().map(|node| decode_node(&node)).collect();
    for node in document.nodes() {
        for child in node.children() {
            let parent = &mut nodes[child.index()].parent;
            if parent.is_some() {
                return Err(LoadError::NodeGraph(child.index()));
            }
            *parent = Some(node.index());
        }
    }
    refuse_cycles(&nodes)?;
    Ok(nodes)
}

/// Refuses `nodes` (one parent at most each) when walking up from one
/// loops, naming the first node whose walk does. Each walk stops at a
/// node an earlier walk passed, which reached a root, so every node is
/// stepped on once.
fn refuse_cycles(nodes: &[Node]) -> Result<(), LoadError> {
    let mut walked_from: Vec<Option<usize>> = vec![None; nodes.len()];
    for start in 0..nodes.len() {
        let mut current = Some(start);
        while let Some(index) = current {
            match walked_from[index] {
                Some(walk) if walk == start => return Err(LoadError::NodeGraph(start)),
                Some(_) => break,
                None => {
                    walked_from[index] = Some(start);
                    current = nodes[index].parent;
                }
            }
        }
    }
    Ok(())
}

fn decode_node(node: &gltf::Node) -> Node {
    let (translation, rotation, scale) = node.transform().decomposed();
    let mut extras: Map<String, Value> = node
        .extras()
        .as_ref()
        .and_then(|raw| serde_json::from_str(raw.get()).ok())
        .unwrap_or_default();
    blender::convert_extras(&mut extras);
    Node {
        name: node.name().unwrap_or_default().to_string(),
        parent: None,
        children: node.children().map(|child| child.index()).collect(),
        local: Transform {
            translation: Vec3::from(translation),
            rotation: Quat::from_array(rotation),
            scale: Vec3::from(scale),
        },
        mesh: node.mesh().map(|mesh| mesh.index()),
        extras,
    }
}

fn decode_material(material: &gltf::Material) -> Material {
    let pbr = material.pbr_metallic_roughness();
    let alpha = match material.alpha_mode() {
        gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
        gltf::material::AlphaMode::Mask => {
            AlphaMode::Mask(material.alpha_cutoff().unwrap_or(DEFAULT_ALPHA_CUTOFF))
        }
        gltf::material::AlphaMode::Blend => AlphaMode::Blend,
    };
    Material {
        name: material.name().unwrap_or_default().to_string(),
        base_color: pbr.base_color_factor(),
        base_color_texture: pbr.base_color_texture().map(|info| info.texture().index()),
        alpha,
        double_sided: material.double_sided(),
    }
}

fn decode_texture(texture: &gltf::Texture) -> Texture {
    let sampler = texture.sampler();
    let wrap = |mode| match mode {
        WrappingMode::Repeat => Wrap::Repeat,
        WrappingMode::MirroredRepeat => Wrap::MirroredRepeat,
        WrappingMode::ClampToEdge => Wrap::ClampToEdge,
    };
    let (min, mipmap) = match sampler.min_filter() {
        None => (Sampler::DEFAULT.min, Sampler::DEFAULT.mipmap),
        Some(MinFilter::Nearest) => (Filter::Nearest, None),
        Some(MinFilter::Linear) => (Filter::Linear, None),
        Some(MinFilter::NearestMipmapNearest) => (Filter::Nearest, Some(Filter::Nearest)),
        Some(MinFilter::LinearMipmapNearest) => (Filter::Linear, Some(Filter::Nearest)),
        Some(MinFilter::NearestMipmapLinear) => (Filter::Nearest, Some(Filter::Linear)),
        Some(MinFilter::LinearMipmapLinear) => (Filter::Linear, Some(Filter::Linear)),
    };
    let mag = match sampler.mag_filter() {
        None => Sampler::DEFAULT.mag,
        Some(MagFilter::Nearest) => Filter::Nearest,
        Some(MagFilter::Linear) => Filter::Linear,
    };
    Texture {
        image: texture.source().index(),
        sampler: Sampler {
            wrap_u: wrap(sampler.wrap_s()),
            wrap_v: wrap(sampler.wrap_t()),
            mag,
            min,
            mipmap,
        },
    }
}

/// The bytes of buffer view `view` in the GLB's binary chunk.
fn view_bytes<'a>(
    view: &gltf::buffer::View,
    blob: Option<&'a [u8]>,
) -> Result<&'a [u8], LoadError> {
    let blob = match view.buffer().source() {
        BufferSource::Bin => blob.ok_or(LoadError::Truncated)?,
        BufferSource::Uri(_) => return Err(LoadError::External),
    };
    let end = view.offset().checked_add(view.length());
    end.and_then(|end| blob.get(view.offset()..end))
        .ok_or(LoadError::Truncated)
}

fn decode_image(image: &gltf::Image, blob: Option<&[u8]>) -> Result<Image, LoadError> {
    let name = image.name().unwrap_or_default().to_string();
    let bytes = match image.source() {
        ImageSource::View { view, mime_type } if mime_type == PNG_MIME => view_bytes(&view, blob)?,
        ImageSource::View { mime_type, .. } => {
            return Err(LoadError::ImageType(mime_type.to_string()));
        }
        ImageSource::Uri { .. } => return Err(LoadError::External),
    };
    let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|error| LoadError::Image(name.clone(), error.to_string()))?
        .into_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Image {
        name,
        width,
        height,
        levels: mip_chain(rgba),
    })
}

/// `level0` and each half-size level below it, down to 1×1. Filtered in
/// sRGB space, which darkens fine detail slightly at distance; the legends
/// and labels are read up close.
pub fn mip_chain(level0: image::RgbaImage) -> Vec<Vec<u8>> {
    let mut levels = Vec::new();
    let mut current = level0;
    loop {
        let (width, height) = current.dimensions();
        if width <= 1 && height <= 1 {
            levels.push(current.into_raw());
            return levels;
        }
        let next = imageops::resize(
            &current,
            (width / 2).max(1),
            (height / 2).max(1),
            FilterType::Triangle,
        );
        levels.push(std::mem::replace(&mut current, next).into_raw());
    }
}

fn decode_mesh(mesh: &gltf::Mesh, blob: Option<&[u8]>) -> Result<Mesh, LoadError> {
    let primitives = mesh
        .primitives()
        .map(|primitive| decode_primitive(&primitive, blob))
        .collect::<Result<_, _>>()?;
    Ok(Mesh { primitives })
}

fn decode_primitive(
    primitive: &gltf::Primitive,
    blob: Option<&[u8]>,
) -> Result<Primitive, LoadError> {
    let reader = primitive.reader(|buffer| match buffer.source() {
        BufferSource::Bin => blob,
        BufferSource::Uri(_) => None,
    });
    let declares = |semantic| primitive.get(&semantic).is_some();
    // Validation already refused a primitive without POSITION.
    let positions: Vec<[f32; 3]> = reader
        .read_positions()
        .ok_or(LoadError::Truncated)?
        .collect();
    let indices = readable(primitive.indices().is_some(), reader.read_indices())?
        .map(|indices| indices.into_u32().collect());
    let indices = triangles(primitive.mode(), indices, positions.len())?;
    let normals: Option<Vec<[f32; 3]>> =
        readable(declares(Semantic::Normals), reader.read_normals())?.map(Iterator::collect);
    let material = primitive.material();
    let uv_set = material
        .pbr_metallic_roughness()
        .base_color_texture()
        .map(|info| info.tex_coord());
    let uvs: Option<Vec<[f32; 2]>> = match uv_set {
        Some(set) => {
            let coords = readable(
                declares(Semantic::TexCoords(set)),
                reader.read_tex_coords(set),
            )?;
            Some(coords.ok_or(LoadError::NoUvSet(set))?.into_f32().collect())
        }
        None => None,
    };
    let colors: Option<Vec<[f32; 4]>> =
        readable(declares(Semantic::Colors(0)), reader.read_colors(0))?
            .map(|colors| colors.into_rgba_f32().collect());
    let attributes = Attributes {
        normals: normals.as_deref(),
        uvs: uvs.as_deref(),
        colors: colors.as_deref(),
    };
    let vertices = attributes.vertices(&positions);
    let (vertices, indices) = match normals {
        Some(_) => (vertices, indices),
        None => flat_shaded(&vertices, &indices),
    };
    Ok(Primitive {
        vertices,
        indices,
        material: material.index(),
    })
}

/// A primitive's optional vertex attributes, as read.
struct Attributes<'a> {
    normals: Option<&'a [[f32; 3]]>,
    uvs: Option<&'a [[f32; 2]]>,
    colors: Option<&'a [[f32; 4]]>,
}

impl Attributes<'_> {
    /// One vertex per position; an attribute the primitive lacks takes its
    /// glTF default.
    fn vertices(&self, positions: &[[f32; 3]]) -> Vec<Vertex> {
        positions
            .iter()
            .enumerate()
            .map(|(i, &position)| Vertex {
                position,
                normal: at(self.normals, i).unwrap_or(FALLBACK_NORMAL),
                uv: at(self.uvs, i).unwrap_or_default(),
                color: at(self.colors, i).unwrap_or(OPAQUE_WHITE),
            })
            .collect()
    }
}

/// Item `i` of `values`, if there are any.
fn at<T: Copy>(values: Option<&[T]>, i: usize) -> Option<T> {
    values.and_then(|values| values.get(i).copied())
}

/// `read`, an attribute or the indices of a primitive, which `declared`
/// says the primitive has: declared data the reader cannot reach (a view
/// past the binary chunk) is truncated, not absent.
fn readable<T>(declared: bool, read: Option<T>) -> Result<Option<T>, LoadError> {
    match read {
        None if declared => Err(LoadError::Truncated),
        read => Ok(read),
    }
}

/// A primitive's `indices` (sequential when it has none) over `count`
/// vertices, checked and as a triangle list.
fn triangles(mode: Mode, indices: Option<Vec<u32>>, count: usize) -> Result<Vec<u32>, LoadError> {
    let indices = indices.unwrap_or_else(|| (0..count as u32).collect());
    if let Some(&bad) = indices.iter().find(|&&index| index as usize >= count) {
        return Err(LoadError::Index(bad));
    }
    triangle_list(mode, indices)
}

/// `indices` as a triangle list. Strips and fans are unrolled; a trailing
/// partial triangle is dropped, as glTF ignores it.
fn triangle_list(mode: Mode, indices: Vec<u32>) -> Result<Vec<u32>, LoadError> {
    let triangles = indices.len().saturating_sub(2);
    match mode {
        Mode::Triangles => {
            let whole = indices.len() - indices.len() % 3;
            Ok(indices[..whole].to_vec())
        }
        Mode::TriangleStrip => Ok((0..triangles)
            .flat_map(|i| {
                // glTF's strip order: every other triangle swaps its last
                // two vertices to keep the winding.
                let odd = i % 2;
                [indices[i], indices[i + 1 + odd], indices[i + 2 - odd]]
            })
            .collect()),
        Mode::TriangleFan => Ok((0..triangles)
            .flat_map(|i| [indices[i + 1], indices[i + 2], indices[0]])
            .collect()),
        other => Err(LoadError::Mode(format!("{other:?}"))),
    }
}

/// glTF's flat normals, for a primitive that has none: each triangle gets
/// its own three vertices (copies of the shared ones), all with the
/// triangle's normal.
fn flat_shaded(vertices: &[Vertex], indices: &[u32]) -> (Vec<Vertex>, Vec<u32>) {
    let (faces, _) = indices.as_chunks::<3>();
    let flat: Vec<Vertex> = faces
        .iter()
        .flat_map(|face| {
            let corners = face.map(|index| vertices[index as usize]);
            let [a, b, c] = corners.map(|vertex| Vec3::from(vertex.position));
            let normal = (b - a)
                .cross(c - a)
                .try_normalize()
                .map_or(FALLBACK_NORMAL, |n| n.to_array());
            corners.map(|vertex| Vertex { normal, ..vertex })
        })
        .collect();
    let indices = (0..flat.len() as u32).collect();
    (flat, indices)
}

#[cfg(test)]
#[path = "gltf_decode_test.rs"]
mod tests;

#[cfg(test)]
#[path = "gltf_decode_checks_test.rs"]
mod checks_tests;
