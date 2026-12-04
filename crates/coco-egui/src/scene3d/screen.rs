//! The emulated frame on its way to the display glass. egui uploads the
//! `coco-fb` texture, as it does for the flat view; the 3D view looks that
//! upload up in egui_wgpu's renderer by its [`egui::TextureId`]
//! ([`ScreenFrame::lookup`]) and its CRT phosphor pass (`crt.rs`) samples
//! it, so the frame is never uploaded twice.
//!
//! The lookup runs in the UI pass: egui_wgpu holds the renderer locked
//! for writing while it prepares the callbacks, so `prepare` cannot read
//! its textures. The app updates the texture in place while its size
//! holds (`TextureHandle::set_partial`), which egui_wgpu writes into the
//! same wgpu texture before `prepare`, so the glass shows this frame's
//! pixels. A resized frame gets a new wgpu texture at the next paint, and
//! new texture options (a display switch at the same size) a new sampler,
//! one frame after the lookup: [`ScreenFrame::is_stale`] tells the UI to
//! ask for that frame.

use eframe::egui;
use eframe::egui_wgpu;
use eframe::wgpu;

use super::pipelines::Pipelines;

/// What the glass shows this frame, looked up in egui_wgpu's renderer.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenFrame {
    texture: wgpu::Texture,
    /// The part of the texture the glass spans, as the flat view's UVs.
    uv: egui::Rect,
    /// The sampler's magnification filter, egui's for the texture.
    pub(super) mag: wgpu::FilterMode,
}

impl ScreenFrame {
    /// The frame in egui texture `id`, its `uv` part on the glass; `None`
    /// while the renderer has no wgpu texture under `id` (before its first
    /// paint, or for a user bind group).
    pub fn lookup(
        renderer: &egui_wgpu::Renderer,
        id: egui::TextureId,
        uv: egui::Rect,
    ) -> Option<Self> {
        let texture = renderer.texture(&id)?;
        Some(ScreenFrame {
            texture: texture.texture.clone()?,
            uv,
            mag: mag_filter(texture.options?),
        })
    }

    /// How many of the frame's lines the glass spans: the texture holds
    /// one row per emulated scanline, of which the glass shows `uv`'s
    /// part. The CRT face draws its scanlines at this count.
    pub fn scanlines(&self) -> f32 {
        self.texture.size().height as f32 * self.uv.height()
    }

    /// Whether `frame`, the lookup of a texture whose handle says it is
    /// `size` (width × height), last set with `options`, predates that
    /// image: it is missing, a different size or magnified differently
    /// (a display switch at the same size, written in place) until the
    /// renderer's next paint.
    pub fn is_stale(frame: Option<&Self>, size: [usize; 2], options: egui::TextureOptions) -> bool {
        frame.is_none_or(|frame| {
            let extent = frame.texture.size();
            [extent.width as usize, extent.height as usize] != size
                || frame.mag != mag_filter(options)
        })
    }
}

/// The wgpu magnification filter of egui texture `options`.
fn mag_filter(options: egui::TextureOptions) -> wgpu::FilterMode {
    match options.magnification {
        egui::TextureFilter::Nearest => wgpu::FilterMode::Nearest,
        egui::TextureFilter::Linear => wgpu::FilterMode::Linear,
    }
}

/// `struct Screen` of `phosphor.wgsl`: the frame the phosphor pass reads.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ScreenUniforms {
    /// Min u, min v, max u, max v of the texture's visible part.
    pub uv_rect: [f32; 4],
    /// 1 while the machine is on, 0 for black glass.
    pub on: f32,
    pub _padding: [f32; 3],
}

impl ScreenUniforms {
    /// The glass showing the `uv` part of the frame.
    pub fn on(uv: egui::Rect) -> Self {
        ScreenUniforms {
            uv_rect: [uv.min.x, uv.min.y, uv.max.x, uv.max.y],
            on: 1.0,
            _padding: [0.0; 3],
        }
    }

    /// The glass of a machine that is off: black.
    pub const OFF: ScreenUniforms = ScreenUniforms {
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        on: 0.0,
        _padding: [0.0; 3],
    };
}

/// A window's bind group for the frame the phosphor pass reads, rebuilt
/// only when that frame changes (another texture, crop or filter, or on
/// and off).
#[derive(Default)]
pub struct ScreenBinding {
    bound: Option<(Option<ScreenFrame>, wgpu::BindGroup)>,
}

impl ScreenBinding {
    /// The bind group of the frame the phosphor pass reads, or black for
    /// `None`.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        pipelines: &Pipelines,
        frame: Option<&ScreenFrame>,
    ) -> &wgpu::BindGroup {
        let current = self
            .bound
            .as_ref()
            .is_some_and(|(bound, _)| bound.as_ref() == frame);
        if !current {
            let group = bind_group(device, pipelines, frame);
            self.bound = Some((frame.cloned(), group));
        }
        &self.bound.as_ref().expect("bound above").1
    }

    /// What the bind group shows: `None` before the first update,
    /// `Some(None)` for a black frame.
    #[cfg(test)]
    pub fn shown(&self) -> Option<Option<&ScreenFrame>> {
        self.bound.as_ref().map(|(frame, _)| frame.as_ref())
    }
}

fn bind_group(
    device: &wgpu::Device,
    pipelines: &Pipelines,
    frame: Option<&ScreenFrame>,
) -> wgpu::BindGroup {
    use wgpu::util::DeviceExt;
    let uniforms = frame.map_or(ScreenUniforms::OFF, |frame| ScreenUniforms::on(frame.uv));
    let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene3d screen"),
        contents: bytemuck::bytes_of(&uniforms),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let view;
    let sampler;
    let (view, sampler) = match frame {
        Some(frame) => {
            view = frame.texture.create_view(&Default::default());
            sampler = frame_sampler(device, frame.mag);
            (&view, &sampler)
        }
        None => (&pipelines.white, &pipelines.white_sampler),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene3d screen"),
        layout: &pipelines.screen_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// Clamped to the frame's edge, magnified as the flat view does it and
/// always minified linearly: the glass is usually smaller on screen than
/// the frame, where nearest sampling would drop whole rows.
fn frame_sampler(device: &wgpu::Device, mag: wgpu::FilterMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("scene3d screen"),
        mag_filter: mag,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

#[cfg(test)]
#[path = "screen_test.rs"]
mod tests;
