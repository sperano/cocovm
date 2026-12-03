//! The pipelines of the CRT passes (`crt.rs`), shared by every window:
//! the phosphor blend and the glow blur, each drawing one triangle over
//! its offscreen surface, and the additive glow quad drawn into the
//! scene's target after the models.

use eframe::wgpu;

use super::crt::{GLOW_QUAD_SCALE, GLOW_SIZE, GlowQuadUniforms, PhosphorUniforms};
use super::pipelines::{COLOR_FORMAT, DEPTH_FORMAT, surface_layout};

/// The phosphor surfaces and the glow target: sRGB, like the scene's
/// target, so the passes blend linear color.
pub const SURFACE_FORMAT: wgpu::TextureFormat = COLOR_FORMAT;

const PHOSPHOR_SHADER: &str = concat!(
    include_str!("shaders/fullscreen.wgsl"),
    include_str!("shaders/phosphor.wgsl")
);
const BLUR_SHADER: &str = concat!(
    include_str!("shaders/fullscreen.wgsl"),
    include_str!("shaders/glow_blur.wgsl")
);
const GLOW_QUAD_SHADER: &str = include_str!("shaders/glow_quad.wgsl");

/// Light adds up: the quad's color goes onto the scene's, alpha untouched.
const ADDITIVE: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

pub struct CrtPipelines {
    /// Group 1 of the phosphor pass: [`PhosphorUniforms`] and the
    /// previous surface.
    pub phosphor_layout: wgpu::BindGroupLayout,
    pub phosphor: wgpu::RenderPipeline,
    pub blur: wgpu::RenderPipeline,
    /// The glow quad's group: [`GlowQuadUniforms`] and the glow target.
    pub glow_quad_layout: wgpu::BindGroupLayout,
    pub glow_quad: wgpu::RenderPipeline,
    /// Linear and clamped to the edge, for every surface the passes read.
    pub sampler: wgpu::Sampler,
    /// [`Self::sampler`] magnifying with the nearest texel, for the glass
    /// of a frame egui magnifies so (`screen::ScreenFrame::mag`).
    pub nearest_sampler: wgpu::Sampler,
}

impl CrtPipelines {
    /// The pipelines, the phosphor pass reading the frame through
    /// `screen_layout` (`screen::ScreenBinding`), the blur its source
    /// through `texture_layout` (a texture and its sampler), and the glow
    /// quad drawing into a scene target with `samples` samples.
    pub fn new(
        device: &wgpu::Device,
        screen_layout: &wgpu::BindGroupLayout,
        texture_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let phosphor_layout =
            surface_layout(device, "scene3d phosphor", size_of::<PhosphorUniforms>());
        let glow_quad_layout =
            surface_layout(device, "scene3d glow quad", size_of::<GlowQuadUniforms>());
        let phosphor = Pass {
            label: "scene3d phosphor",
            source: PHOSPHOR_SHADER,
            fragment: "fs_phosphor",
            constants: &[],
        }
        .pipeline(device, &[screen_layout, &phosphor_layout]);
        let [width, height] = GLOW_SIZE;
        let texel = [
            ("TEXEL_U", 1.0 / f64::from(width)),
            ("TEXEL_V", 1.0 / f64::from(height)),
        ];
        let blur = Pass {
            label: "scene3d glow blur",
            source: BLUR_SHADER,
            fragment: "fs_blur",
            constants: &texel,
        }
        .pipeline(device, &[texture_layout]);
        CrtPipelines {
            glow_quad: glow_quad_pipeline(device, &glow_quad_layout, samples),
            phosphor_layout,
            phosphor,
            blur,
            glow_quad_layout,
            sampler: crt_sampler(device, wgpu::FilterMode::Linear),
            nearest_sampler: crt_sampler(device, wgpu::FilterMode::Nearest),
        }
    }
}

impl CrtPipelines {
    /// The sampler magnifying with `mag`, for the glass.
    pub fn sampler_for(&self, mag: wgpu::FilterMode) -> &wgpu::Sampler {
        match mag {
            wgpu::FilterMode::Linear => &self.sampler,
            wgpu::FilterMode::Nearest => &self.nearest_sampler,
        }
    }
}

/// Clamped to the edge, minifying linearly and magnifying with `mag`.
fn crt_sampler(device: &wgpu::Device, mag: wgpu::FilterMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("scene3d crt"),
        mag_filter: mag,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// One offscreen pass: [`Pass::fragment`] of `source` over one triangle.
struct Pass<'a> {
    label: &'static str,
    source: &'static str,
    fragment: &'static str,
    constants: &'a [(&'a str, f64)],
}

impl Pass<'_> {
    fn pipeline(
        &self,
        device: &wgpu::Device,
        groups: &[&wgpu::BindGroupLayout],
    ) -> wgpu::RenderPipeline {
        let groups: Vec<_> = groups.iter().copied().map(Some).collect();
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(self.label),
            bind_group_layouts: &groups,
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(self.label),
            source: wgpu::ShaderSource::Wgsl(self.source.into()),
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_fullscreen"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: self.constants,
                    ..Default::default()
                },
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(self.fragment),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: self.constants,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: SURFACE_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// The glow quad: a triangle strip of four corners from the vertex index,
/// both faces drawn, depth-tested without writing, added onto the target.
fn glow_quad_pipeline(
    device: &wgpu::Device,
    group: &wgpu::BindGroupLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let label = Some("scene3d glow quad");
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label,
        bind_group_layouts: &[Some(group)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label,
        source: wgpu::ShaderSource::Wgsl(GLOW_QUAD_SHADER.into()),
    });
    let constants = [("QUAD_SCALE", f64::from(GLOW_QUAD_SCALE))];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label,
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_quad"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_quad"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: Some(ADDITIVE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
