//! A 3D window's offscreen render target: color and depth at the size, in
//! pixels, of the window area the scene fills. With MSAA the scene draws
//! into multisampled attachments and resolves into the single-sample
//! texture the composite pass samples.

use eframe::wgpu;

use super::pipelines::{COLOR_FORMAT, DEPTH_FORMAT, Pipelines};

pub struct Target {
    pub size: [u32; 2],
    /// The multisampled color attachment; `None` without MSAA.
    multisampled: Option<wgpu::TextureView>,
    /// What the composite samples: the resolve target with MSAA, else the
    /// color attachment itself.
    resolved: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// Binds `resolved` for the composite pass.
    pub composite: wgpu::BindGroup,
}

impl Target {
    /// A target `size` pixels wide and high, both non-zero.
    pub fn new(device: &wgpu::Device, pipelines: &Pipelines, size: [u32; 2]) -> Self {
        let samples = pipelines.samples;
        let resolved = attachment(device, size, COLOR_FORMAT, 1, "scene3d color");
        let multisampled = (samples > 1)
            .then(|| attachment(device, size, COLOR_FORMAT, samples, "scene3d color (MSAA)"));
        let depth = attachment(device, size, DEPTH_FORMAT, samples, "scene3d depth");
        let composite = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene3d composite"),
            layout: &pipelines.composite_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&resolved),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipelines.composite_sampler),
                },
            ],
        });
        Target {
            size,
            multisampled,
            resolved,
            depth,
            composite,
        }
    }

    /// A render pass clearing the target to `clear` and its depth to the
    /// far plane.
    pub fn begin<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        clear: wgpu::Color,
    ) -> wgpu::RenderPass<'e> {
        let (view, resolve_target) = match &self.multisampled {
            Some(multisampled) => (multisampled, Some(&self.resolved)),
            None => (&self.resolved, None),
        };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene3d"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    // The multisampled samples are not read after the resolve.
                    store: if resolve_target.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// The width over the height.
    pub fn aspect(&self) -> f32 {
        self.size[0] as f32 / self.size[1] as f32
    }
}

fn attachment(
    device: &wgpu::Device,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    samples: u32,
    label: &str,
) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if samples == 1 && !format.is_depth_stencil_format() {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}
