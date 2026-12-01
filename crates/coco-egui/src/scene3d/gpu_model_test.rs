use eframe::wgpu;

use super::*;
use crate::scene3d::gltf_decode::decode;
use crate::scene3d::model::{Image, Mesh, Primitive, Texture, Vertex};
use crate::scene3d::test_glb::{Bin, png};

/// A device that validates every call and draws nothing.
fn device() -> (wgpu::Device, wgpu::Queue) {
    wgpu::Device::noop(&wgpu::DeviceDescriptor::default())
}

fn vertex(x: f32) -> Vertex {
    Vertex {
        position: [x, 0.0, 0.0],
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        color: [1.0; 4],
    }
}

/// Two meshes (one with two primitives), and two textures sharing one 4×2
/// image with its mip chain.
fn model() -> Model {
    let primitive = |count: u32, material| Primitive {
        vertices: (0..count).map(|i| vertex(i as f32)).collect(),
        indices: (0..count).collect(),
        material,
    };
    let levels = vec![vec![0; 32], vec![0; 8], vec![0; 4]];
    Model {
        meshes: vec![
            Mesh {
                primitives: vec![primitive(3, Some(0)), primitive(6, None)],
            },
            Mesh {
                primitives: vec![primitive(3, Some(1))],
            },
        ],
        textures: vec![
            Texture {
                image: 0,
                sampler: Sampler::DEFAULT,
            },
            Texture {
                image: 0,
                sampler: Sampler {
                    mipmap: None,
                    ..Sampler::DEFAULT
                },
            },
        ],
        images: vec![Image {
            name: "TEXTURA_x".to_string(),
            width: 4,
            height: 2,
            levels,
        }],
        ..Model::default()
    }
}

#[test]
fn buffers_follow_the_meshes_and_their_primitives() {
    let (device, queue) = device();
    let gpu = GpuModel::upload(&device, &queue, &model());
    let shape: Vec<Vec<(u32, Option<usize>)>> = gpu
        .meshes
        .iter()
        .map(|mesh| mesh.iter().map(|p| (p.index_count, p.material)).collect())
        .collect();
    assert_eq!(shape, [vec![(3, Some(0)), (6, None)], vec![(3, Some(1))]]);
    let primitive = &gpu.meshes[0][1];
    let vertex_size = std::mem::size_of::<Vertex>() as u64;
    assert_eq!(primitive.vertices.size(), 6 * vertex_size);
    assert_eq!(primitive.indices.size(), 6 * 4);
}

#[test]
fn images_upload_once_with_their_mip_chain_in_srgb() {
    let (device, queue) = device();
    let gpu = GpuModel::upload(&device, &queue, &model());
    assert_eq!(gpu.images.len(), 1);
    assert_eq!(gpu.textures.len(), 2);
    let image = &gpu.images[0];
    assert_eq!((image.width(), image.height()), (4, 2));
    assert_eq!(image.mip_level_count(), 3);
    assert_eq!(image.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
    for texture in &gpu.textures {
        assert_eq!(texture.view.texture(), image);
    }
}

#[test]
fn a_decoded_glb_uploads() {
    let mut bin = Bin::default();
    let image = bin.view(&png(3, 5, &[9; 3 * 5 * 4]));
    let glb = bin.finish(serde_json::json!({
        "asset": { "version": "2.0" },
        "textures": [{ "source": 0 }],
        "images": [{ "bufferView": image, "mimeType": "image/png" }],
    }));
    let (device, queue) = device();
    let gpu = GpuModel::upload(&device, &queue, &decode(&glb).unwrap());
    // 3×5, 1×2, 1×1.
    assert_eq!(gpu.images[0].mip_level_count(), 3);
}

#[test]
fn samplers_map_wrap_and_filters() {
    let sampler = Sampler {
        wrap_u: Wrap::ClampToEdge,
        wrap_v: Wrap::MirroredRepeat,
        mag: Filter::Nearest,
        min: Filter::Linear,
        mipmap: Some(Filter::Nearest),
    };
    let descriptor = sampler_descriptor(&sampler);
    assert_eq!(descriptor.address_mode_u, wgpu::AddressMode::ClampToEdge);
    assert_eq!(descriptor.address_mode_v, wgpu::AddressMode::MirrorRepeat);
    assert_eq!(descriptor.mag_filter, wgpu::FilterMode::Nearest);
    assert_eq!(descriptor.min_filter, wgpu::FilterMode::Linear);
    assert_eq!(descriptor.mipmap_filter, wgpu::MipmapFilterMode::Nearest);
    assert_eq!(
        descriptor.lod_max_clamp,
        wgpu::SamplerDescriptor::default().lod_max_clamp
    );
    let repeat = sampler_descriptor(&Sampler::DEFAULT);
    assert_eq!(repeat.address_mode_u, wgpu::AddressMode::Repeat);
    assert_eq!(repeat.mipmap_filter, wgpu::MipmapFilterMode::Linear);
}

#[test]
fn a_sampler_without_mipmaps_reads_the_full_size_level_only() {
    let sampler = Sampler {
        mipmap: None,
        ..Sampler::DEFAULT
    };
    let descriptor = sampler_descriptor(&sampler);
    assert_eq!(descriptor.lod_max_clamp, 0.0);
    assert_eq!(descriptor.lod_min_clamp, 0.0);
}
