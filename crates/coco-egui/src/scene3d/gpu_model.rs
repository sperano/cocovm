//! Uploads a decoded [`Model`] to the GPU: a vertex and an index buffer per
//! primitive, and a texture with its full mip chain per image. Bind groups
//! are left to the renderer, whose pipeline owns their layout.

use eframe::wgpu;
use wgpu::util::{BufferInitDescriptor, DeviceExt, TextureDataOrder};

use super::model::{Filter, Image, Model, Sampler, Wrap};

/// The texture format of every base-color image: glTF stores them in sRGB.
pub const TEXTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// One primitive on the GPU.
#[derive(Debug)]
pub struct GpuPrimitive {
    pub vertices: wgpu::Buffer,
    /// `u32` indices (`IndexFormat::Uint32`).
    pub indices: wgpu::Buffer,
    pub index_count: u32,
    /// Index into [`Model::materials`], as on the CPU side.
    pub material: Option<usize>,
}

/// One glTF texture on the GPU: a view of its image and its sampler.
#[derive(Debug)]
pub struct GpuTexture {
    pub view: wgpu::TextureView,
    // Read by the renderer's bind groups only; no test can read a sampler.
    #[cfg_attr(test, allow(dead_code))]
    pub sampler: wgpu::Sampler,
}

/// A model's GPU resources, indexed as the model's meshes and textures.
#[derive(Debug)]
pub struct GpuModel {
    /// Per mesh, its primitives.
    pub meshes: Vec<Vec<GpuPrimitive>>,
    pub textures: Vec<GpuTexture>,
    /// The images the texture views look at, one per [`Model::images`].
    pub images: Vec<wgpu::Texture>,
}

impl GpuModel {
    /// Uploads `model`. Its images must still hold their pixels
    /// ([`Model::release_pixels`] not yet called).
    pub fn upload(device: &wgpu::Device, queue: &wgpu::Queue, model: &Model) -> Self {
        let meshes = model
            .meshes
            .iter()
            .map(|mesh| {
                let primitives = mesh.primitives.iter();
                primitives
                    .map(|primitive| upload_primitive(device, primitive))
                    .collect()
            })
            .collect();
        let images: Vec<wgpu::Texture> = model
            .images
            .iter()
            .map(|image| upload_image(device, queue, image))
            .collect();
        let textures = model
            .textures
            .iter()
            .map(|texture| GpuTexture {
                view: images[texture.image].create_view(&wgpu::TextureViewDescriptor::default()),
                sampler: device.create_sampler(&sampler_descriptor(&texture.sampler)),
            })
            .collect();
        GpuModel {
            meshes,
            textures,
            images,
        }
    }
}

fn upload_primitive(device: &wgpu::Device, primitive: &super::model::Primitive) -> GpuPrimitive {
    let vertices = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("scene3d vertices"),
        contents: bytemuck::cast_slice(&primitive.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let indices = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("scene3d indices"),
        contents: bytemuck::cast_slice(&primitive.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    GpuPrimitive {
        vertices,
        indices,
        index_count: u32::try_from(primitive.indices.len()).expect("index count fits u32"),
        material: primitive.material,
    }
}

fn upload_image(device: &wgpu::Device, queue: &wgpu::Queue, image: &Image) -> wgpu::Texture {
    let descriptor = wgpu::TextureDescriptor {
        label: Some(&image.name),
        size: wgpu::Extent3d {
            width: image.width,
            height: image.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: u32::try_from(image.levels.len()).expect("mip count fits u32"),
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TEXTURE_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    };
    let data = image.levels.concat();
    device.create_texture_with_data(queue, &descriptor, TextureDataOrder::LayerMajor, &data)
}

/// The wgpu sampler for a glTF one.
pub fn sampler_descriptor(sampler: &Sampler) -> wgpu::SamplerDescriptor<'static> {
    let address = |wrap| match wrap {
        Wrap::Repeat => wgpu::AddressMode::Repeat,
        Wrap::MirroredRepeat => wgpu::AddressMode::MirrorRepeat,
        Wrap::ClampToEdge => wgpu::AddressMode::ClampToEdge,
    };
    let filter = |filter| match filter {
        Filter::Nearest => wgpu::FilterMode::Nearest,
        Filter::Linear => wgpu::FilterMode::Linear,
    };
    let mipmap_filter = |filter| match filter {
        Filter::Nearest => wgpu::MipmapFilterMode::Nearest,
        Filter::Linear => wgpu::MipmapFilterMode::Linear,
    };
    let defaults = wgpu::SamplerDescriptor::default();
    wgpu::SamplerDescriptor {
        label: Some("scene3d sampler"),
        address_mode_u: address(sampler.wrap_u),
        address_mode_v: address(sampler.wrap_v),
        mag_filter: filter(sampler.mag),
        min_filter: filter(sampler.min),
        mipmap_filter: mipmap_filter(sampler.mipmap.unwrap_or(Filter::Nearest)),
        // Without mipmapping, sample the full-size level only.
        lod_max_clamp: if sampler.mipmap.is_some() {
            defaults.lod_max_clamp
        } else {
            defaults.lod_min_clamp
        },
        ..defaults
    }
}

#[cfg(test)]
#[path = "gpu_model_test.rs"]
mod tests;
