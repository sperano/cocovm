//! The GPU state every 3D window shares: the bind group layouts, the scene
//! pipelines (one per culling, blending and winding combination) drawing into the
//! offscreen target, the same set for the display glass showing the
//! CRT's phosphor surface, the CRT passes (`crt_pipelines.rs`), the
//! procedural room (`room.rs`), and the composite pipeline copying that target into
//! egui's render pass. Built once, when the app starts on wgpu.

use std::num::NonZeroU64;

use eframe::wgpu;

use super::crt::FaceUniforms;
use super::crt_pipelines::CrtPipelines;
use super::lighting::{FrameUniforms, MaterialUniforms, NodeUniforms};
use super::model::Vertex;
use super::room::RoomPipeline;
use super::screen::ScreenUniforms;

/// The offscreen color target. sRGB, so the scene shader writes linear
/// color and the hardware encodes it.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The offscreen target's MSAA sample count where the adapter supports it
/// for both formats; 1 elsewhere.
pub const MSAA_SAMPLES: u32 = 4;

/// The vertex stage and the bind groups every surface shares, which each
/// surface's fragment stage is appended to.
macro_rules! surface_shader {
    ($fragment:literal) => {
        concat!(
            include_str!("shaders/common.wgsl"),
            include_str!(concat!("shaders/", $fragment))
        )
    };
}
const SCENE_SHADER: &str = surface_shader!("scene.wgsl");
const SCREEN_SHADER: &str = surface_shader!("screen.wgsl");
const COMPOSITE_SHADER: &str = include_str!("shaders/composite.wgsl");

const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];

/// How a primitive is drawn, from its material and its node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    /// Both faces drawn (glTF `doubleSided`); otherwise back faces culled.
    pub double_sided: bool,
    /// Alpha-blended, without depth writes (glTF `BLEND`).
    pub blend: bool,
    /// The node's world matrix mirrors (negative determinant), which
    /// reverses the triangles' winding: glTF then has the front faces
    /// wind clockwise.
    pub mirrored: bool,
}

impl PipelineKey {
    /// Every key, each at its [`Self::index`].
    pub(super) const ALL: [PipelineKey; 8] = [
        PipelineKey::from_index(0),
        PipelineKey::from_index(1),
        PipelineKey::from_index(2),
        PipelineKey::from_index(3),
        PipelineKey::from_index(4),
        PipelineKey::from_index(5),
        PipelineKey::from_index(6),
        PipelineKey::from_index(7),
    ];
    const DOUBLE_SIDED_BIT: usize = 1;
    const BLEND_BIT: usize = 1 << 1;
    const MIRRORED_BIT: usize = 1 << 2;

    const fn from_index(index: usize) -> Self {
        PipelineKey {
            double_sided: index & Self::DOUBLE_SIDED_BIT != 0,
            blend: index & Self::BLEND_BIT != 0,
            mirrored: index & Self::MIRRORED_BIT != 0,
        }
    }

    /// The key's slot among the scene pipelines.
    pub(super) const fn index(self) -> usize {
        let mut index = 0;
        if self.double_sided {
            index |= Self::DOUBLE_SIDED_BIT;
        }
        if self.blend {
            index |= Self::BLEND_BIT;
        }
        if self.mirrored {
            index |= Self::MIRRORED_BIT;
        }
        index
    }

    /// The winding of the faces the pipeline treats as front.
    pub(super) const fn front_face(self) -> wgpu::FrontFace {
        if self.mirrored {
            wgpu::FrontFace::Cw
        } else {
            wgpu::FrontFace::Ccw
        }
    }
}

/// The shared GPU state.
pub struct Pipelines {
    pub frame_layout: wgpu::BindGroupLayout,
    pub node_layout: wgpu::BindGroupLayout,
    pub material_layout: wgpu::BindGroupLayout,
    /// Group 0 of the phosphor pass (the emulated frame):
    /// [`ScreenUniforms`] and the texture.
    pub screen_layout: wgpu::BindGroupLayout,
    /// Group 2 of the glass, the CRT face ([`glass_layout`]).
    pub glass_layout: wgpu::BindGroupLayout,
    pub composite_layout: wgpu::BindGroupLayout,
    scene: Vec<wgpu::RenderPipeline>,
    screen: Vec<wgpu::RenderPipeline>,
    /// The room behind the models.
    pub room: RoomPipeline,
    /// The phosphor and glow passes of the display glass.
    pub crt: CrtPipelines,
    pub composite: wgpu::RenderPipeline,
    /// Samples the offscreen target at its own size.
    pub composite_sampler: wgpu::Sampler,
    /// The texture of a material without one: 1×1 opaque white.
    pub white: wgpu::TextureView,
    pub white_sampler: wgpu::Sampler,
    /// The offscreen target's sample count.
    pub samples: u32,
}

impl Pipelines {
    /// Builds the pipelines for egui's `target_format` (its render pass
    /// has `egui_samples` samples and no depth attachment, eframe's
    /// default) and an offscreen target with `samples` samples.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        egui_samples: u32,
        samples: u32,
    ) -> Self {
        let frame_layout =
            uniform_layout(device, "scene3d frame", size_of::<FrameUniforms>(), false);
        let node_layout = uniform_layout(device, "scene3d node", size_of::<NodeUniforms>(), true);
        let material_layout =
            surface_layout(device, "scene3d material", size_of::<MaterialUniforms>());
        let screen_layout = surface_layout(device, "scene3d screen", size_of::<ScreenUniforms>());
        let glass_layout = glass_layout(device);
        let composite_layout = composite_layout(device);
        let shared = [&frame_layout, &node_layout];
        let scene = SurfaceShader {
            label: "scene3d scene",
            source: SCENE_SHADER,
            fragment: "fs_main",
        }
        .pipelines(device, shared, &material_layout, samples);
        let screen = SurfaceShader {
            label: "scene3d screen",
            source: SCREEN_SHADER,
            fragment: "fs_screen",
        }
        .pipelines(device, shared, &glass_layout, samples);
        let composite = composite_pipeline(device, &composite_layout, target_format, egui_samples);
        let crt = CrtPipelines::new(device, &screen_layout, &composite_layout, samples);
        Pipelines {
            frame_layout,
            node_layout,
            material_layout,
            screen_layout,
            glass_layout,
            composite_layout,
            scene,
            screen,
            room: RoomPipeline::new(device, samples),
            crt,
            composite,
            composite_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("scene3d composite"),
                ..Default::default()
            }),
            white: white_texture(device, queue),
            white_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("scene3d white"),
                ..Default::default()
            }),
            samples,
        }
    }

    pub fn scene(&self, key: PipelineKey) -> &wgpu::RenderPipeline {
        &self.scene[key.index()]
    }

    /// The pipeline drawing the display glass with `key`.
    pub fn screen(&self, key: PipelineKey) -> &wgpu::RenderPipeline {
        &self.screen[key.index()]
    }
}

/// One surface's shader: [`SurfaceShader::fragment`] in `source`, over
/// the shared vertex stage.
struct SurfaceShader {
    label: &'static str,
    source: &'static str,
    fragment: &'static str,
}

impl SurfaceShader {
    /// A pipeline per [`PipelineKey`], at its index, with the frame and
    /// node groups `shared` and the surface's group 2 `surface`.
    fn pipelines(
        &self,
        device: &wgpu::Device,
        shared: [&wgpu::BindGroupLayout; 2],
        surface: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Vec<wgpu::RenderPipeline> {
        let [frame, node] = shared;
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(self.label),
            bind_group_layouts: &[Some(frame), Some(node), Some(surface)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(self.label),
            source: wgpu::ShaderSource::Wgsl(self.source.into()),
        });
        PipelineKey::ALL
            .iter()
            .map(|&key| self.pipeline(device, &layout, &module, key, samples))
            .collect()
    }

    fn pipeline(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        module: &wgpu::ShaderModule,
        key: PipelineKey,
        samples: u32,
    ) -> wgpu::RenderPipeline {
        let blend = if key.blend {
            wgpu::BlendState::ALPHA_BLENDING
        } else {
            wgpu::BlendState::REPLACE
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &VERTEX_ATTRIBUTES,
                })],
            },
            primitive: wgpu::PrimitiveState {
                front_face: key.front_face(),
                cull_mode: (!key.double_sided).then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(!key.blend),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(self.fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// [`MSAA_SAMPLES`] when the adapter can multisample both offscreen
/// formats with it, else 1.
pub fn supported_samples(adapter: &wgpu::Adapter) -> u32 {
    let flags = |format| adapter.get_texture_format_features(format).flags;
    samples_for(flags(COLOR_FORMAT), flags(DEPTH_FORMAT))
}

/// [`supported_samples`] from the color and depth formats' features.
pub fn samples_for(
    color: wgpu::TextureFormatFeatureFlags,
    depth: wgpu::TextureFormatFeatureFlags,
) -> u32 {
    if color.sample_count_supported(MSAA_SAMPLES) && depth.sample_count_supported(MSAA_SAMPLES) {
        MSAA_SAMPLES
    } else {
        1
    }
}

fn uniform_layout(
    device: &wgpu::Device,
    label: &str,
    size: usize,
    dynamic: bool,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[uniform_entry(0, size, dynamic)],
    })
}

fn uniform_entry(binding: u32, size: usize, dynamic: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: NonZeroU64::new(size as u64),
        },
        count: None,
    }
}

pub(super) fn texture_entries(first: u32) -> [wgpu::BindGroupLayoutEntry; 2] {
    [
        wgpu::BindGroupLayoutEntry {
            binding: first,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: first + 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ]
}

/// A surface's bind group (group 2 of a material, groups 0 and 1 of the
/// phosphor pass, group 0 of the glow quad): its uniforms of `uniform_size` bytes,
/// a texture and its sampler.
pub(super) fn surface_layout(
    device: &wgpu::Device,
    label: &str,
    uniform_size: usize,
) -> wgpu::BindGroupLayout {
    let [texture, sampler] = texture_entries(1);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[uniform_entry(0, uniform_size, false), texture, sampler],
    })
}

/// The CRT face's group (`screen.wgsl`): [`FaceUniforms`], the phosphor
/// surface and its sampler, and the glow target and its sampler.
fn glass_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let [phosphor, phosphor_sampler] = texture_entries(1);
    let [glow, glow_sampler] = texture_entries(3);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene3d glass"),
        entries: &[
            uniform_entry(0, size_of::<FaceUniforms>(), false),
            phosphor,
            phosphor_sampler,
            glow,
            glow_sampler,
        ],
    })
}

fn composite_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene3d composite"),
        entries: &texture_entries(0),
    })
}

fn composite_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
    egui_samples: u32,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene3d composite"),
        source: wgpu::ShaderSource::Wgsl(COMPOSITE_SHADER.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene3d composite"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let encode_srgb = if target_format.is_srgb() { 0.0 } else { 1.0 };
    let constants = [("ENCODE_SRGB", encode_srgb)];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene3d composite"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: egui_samples.max(1),
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn white_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    use wgpu::util::DeviceExt;
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("scene3d white"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: super::gpu_model::TEXTURE_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &[u8::MAX; 4],
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
#[path = "pipelines_test.rs"]
mod tests;
