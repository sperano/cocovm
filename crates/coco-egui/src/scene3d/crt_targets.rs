//! A window's CRT surfaces (`crt.rs`): the phosphor ping-pong pair, the
//! glow target, and the bind groups each pass and the glass read them
//! through. Every frame [`CrtTargets::run`] blends the frame into the
//! phosphor surface the previous frame did not write and blurs the
//! result into the glow target; the glass then shows that surface through
//! the face shader ([`CrtTargets::glass`], strengths from
//! [`CrtTargets::set_face`]) and the glow quad ([`CrtTargets::draw_quad`])
//! adds the glow onto the scene.

use eframe::wgpu;
use glam::Mat4;
use wgpu::util::DeviceExt;

use super::crt::{
    CrtParams, DEFAULT_SCANLINE_COUNT, FaceUniforms, GLOW_SIZE, GlowQuad, GlowQuadUniforms,
    PHOSPHOR_SIZE, PhosphorUniforms, PingPong,
};
use super::crt_pipelines::SURFACE_FORMAT;
use super::pipelines::Pipelines;

pub struct CrtTargets {
    phosphor: [wgpu::TextureView; 2],
    glow: wgpu::TextureView,
    ping_pong: PingPong,
    phosphor_uniforms: wgpu::Buffer,
    /// The phosphor pass's group 1 reading surface `i`.
    previous: [wgpu::BindGroup; 2],
    /// The blur's group reading surface `i`.
    blur_source: [wgpu::BindGroup; 2],
    /// The glass's groups, one set per magnification filter
    /// ([`filter_index`]).
    glass: [GlassGroups; 2],
    /// The magnification filter the glass shows the surface with.
    mag: wgpu::FilterMode,
    /// The face's strengths, which every glass group binds.
    face_uniforms: wgpu::Buffer,
    /// What [`Self::set_face`] wrote last.
    face: FaceUniforms,
    quad_uniforms: wgpu::Buffer,
    quad_group: wgpu::BindGroup,
    /// What [`Self::set_quad`] wrote last; `None` draws no quad.
    quad: Option<GlowQuadUniforms>,
}

impl CrtTargets {
    /// Black surfaces (wgpu zeroes new textures).
    pub fn new(device: &wgpu::Device, pipelines: &Pipelines) -> Self {
        let phosphor = [0, 1].map(|_| surface(device, PHOSPHOR_SIZE, "scene3d phosphor"));
        let glow = surface(device, GLOW_SIZE, "scene3d glow");
        let phosphor_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene3d phosphor"),
            size: size_of::<PhosphorUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let crt = &pipelines.crt;
        let previous = [0, 1].map(|i| {
            let layout = &crt.phosphor_layout;
            surface_group(
                device,
                layout,
                &phosphor_uniforms,
                &phosphor[i],
                &crt.sampler,
            )
        });
        let blur_source = [0, 1].map(|i| texture_group(device, pipelines, &phosphor[i]));
        let face = FaceUniforms::new(CrtParams::default(), DEFAULT_SCANLINE_COUNT);
        let face_uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene3d glass"),
            contents: bytemuck::bytes_of(&face),
            // COPY_SRC: tests read it back.
            usage: wgpu::BufferUsages::UNIFORM
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
        });
        let surfaces = GlassSurfaces {
            face: &face_uniforms,
            phosphor: &phosphor,
            glow: &glow,
        };
        let glass = GLASS_FILTERS
            .map(|mag| GlassGroups::new(device, pipelines, &surfaces, crt.sampler_for(mag)));
        let quad_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene3d glow quad"),
            size: size_of::<GlowQuadUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let quad_group = surface_group(
            device,
            &crt.glow_quad_layout,
            &quad_uniforms,
            &glow,
            &crt.sampler,
        );
        CrtTargets {
            phosphor,
            glow,
            ping_pong: PingPong::default(),
            phosphor_uniforms,
            previous,
            blur_source,
            glass,
            mag: wgpu::FilterMode::Linear,
            face_uniforms,
            face,
            quad_uniforms,
            quad_group,
            quad: None,
        }
    }

    /// Records this frame's passes into `encoder`: `frame` (the
    /// `screen::ScreenBinding` group) over the latest phosphor surface
    /// faded by `params`' decay, into the other surface, then that
    /// surface blurred into the glow target.
    pub fn run(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &Pipelines,
        frame: &wgpu::BindGroup,
        params: CrtParams,
    ) {
        let uniforms = PhosphorUniforms::new(params);
        queue.write_buffer(&self.phosphor_uniforms, 0, bytemuck::bytes_of(&uniforms));
        let read_write = self.ping_pong.advance();
        let surfaces = self.surfaces(read_write);
        let crt = &pipelines.crt;
        {
            let mut pass = begin(encoder, surfaces.target, "scene3d phosphor");
            pass.set_pipeline(&crt.phosphor);
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, surfaces.previous, &[]);
            pass.draw(0..3, 0..1);
        }
        let mut pass = begin(encoder, &self.glow, "scene3d glow blur");
        pass.set_pipeline(&crt.blur);
        pass.set_bind_group(0, surfaces.blur_source, &[]);
        pass.draw(0..3, 0..1);
    }

    /// What a run reading phosphor surface `read` and writing `write`
    /// (`PingPong::advance`) binds.
    fn surfaces(&self, (read, write): (usize, usize)) -> PassSurfaces<'_> {
        PassSurfaces {
            target: &self.phosphor[write],
            previous: &self.previous[read],
            blur_source: &self.blur_source[write],
        }
    }

    /// The glass's group 2: the surface the last [`Self::run`] wrote,
    /// magnified as [`Self::set_filter`] set.
    pub fn glass(&self) -> &wgpu::BindGroup {
        &self.glass[filter_index(self.mag)].shows[self.ping_pong.latest()]
    }

    /// Magnifies the surface on the glass with `mag`, the frame's filter,
    /// so the glass looks as egui shows the frame. `None` (no frame)
    /// keeps the last filter, so a fading image keeps its look.
    pub fn set_filter(&mut self, mag: Option<wgpu::FilterMode>) {
        if let Some(mag) = mag {
            self.mag = mag;
        }
    }

    /// Shows the face with `params`' strengths over a frame of
    /// `scanlines` lines; `None` (no frame) keeps the last count, so a
    /// fading image keeps its lines.
    pub fn set_face(&mut self, queue: &wgpu::Queue, params: CrtParams, scanlines: Option<f32>) {
        let face = FaceUniforms::new(params, scanlines.unwrap_or(self.face.glass[1]));
        if face != self.face {
            self.face = face;
            queue.write_buffer(&self.face_uniforms, 0, bytemuck::bytes_of(&face));
        }
    }

    /// Places the glow quad for this frame, `quad` seen through
    /// `view_proj` at `strength`, or draws none for `None`.
    pub fn set_quad(&mut self, queue: &wgpu::Queue, quad: Option<(&GlowQuad, Mat4, f32)>) {
        self.quad = quad
            .map(|(quad, view_proj, strength)| GlowQuadUniforms::new(quad, view_proj, strength));
        if let Some(uniforms) = &self.quad {
            queue.write_buffer(&self.quad_uniforms, 0, bytemuck::bytes_of(uniforms));
        }
    }

    /// Records the glow quad into the scene's `pass`, if one is placed.
    pub fn draw_quad(&self, pass: &mut wgpu::RenderPass<'_>, pipelines: &Pipelines) {
        if self.quad.is_none() {
            return;
        }
        pass.set_pipeline(&pipelines.crt.glow_quad);
        pass.set_bind_group(0, &self.quad_group, &[]);
        pass.draw(0..4, 0..1);
    }

    /// The surface the glass shows.
    #[cfg(test)]
    pub fn latest(&self) -> usize {
        self.ping_pong.latest()
    }

    /// The magnification filter the glass shows the surface with.
    #[cfg(test)]
    pub fn mag(&self) -> wgpu::FilterMode {
        self.mag
    }

    /// The sampler bound in the groups [`Self::glass`] picks.
    #[cfg(test)]
    pub fn glass_sampler(&self) -> &wgpu::Sampler {
        &self.glass[filter_index(self.mag)].sampler
    }

    /// The face's uniforms [`Self::set_face`] wrote last.
    #[cfg(test)]
    pub fn face(&self) -> &FaceUniforms {
        &self.face
    }

    /// The glow quad's uniforms this frame, `None` when none is drawn.
    #[cfg(test)]
    pub fn quad(&self) -> Option<&GlowQuadUniforms> {
        self.quad.as_ref()
    }
}

/// The bind groups and target of one phosphor run ([`CrtTargets::surfaces`]).
struct PassSurfaces<'a> {
    /// The phosphor surface the run writes.
    target: &'a wgpu::TextureView,
    /// The phosphor pass's group 1, reading the other surface.
    previous: &'a wgpu::BindGroup,
    /// The blur's group, reading the surface the run writes.
    blur_source: &'a wgpu::BindGroup,
}

/// What every glass group binds but the sampler.
struct GlassSurfaces<'a> {
    face: &'a wgpu::Buffer,
    phosphor: &'a [wgpu::TextureView; 2],
    glow: &'a wgpu::TextureView,
}

/// The glass's group 2 showing each phosphor surface through `sampler`.
struct GlassGroups {
    /// The sampler every group in `shows` binds.
    sampler: wgpu::Sampler,
    shows: [wgpu::BindGroup; 2],
}

impl GlassGroups {
    fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        surfaces: &GlassSurfaces<'_>,
        sampler: &wgpu::Sampler,
    ) -> Self {
        let sampler = sampler.clone();
        let shows = [0, 1].map(|i| glass_group(device, pipelines, surfaces, i, &sampler));
        GlassGroups { sampler, shows }
    }
}

/// The filters the glass has groups for, at [`filter_index`].
const GLASS_FILTERS: [wgpu::FilterMode; 2] = [wgpu::FilterMode::Linear, wgpu::FilterMode::Nearest];

/// A pass over all of `view`, which it clears first.
fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    label: &str,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

fn surface(device: &wgpu::Device, size: [u32; 2], label: &str) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SURFACE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// A uniform buffer, a texture and its sampler, at bindings 0, 1 and 2.
fn surface_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene3d crt"),
        layout,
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

/// The blur's source: `view` and the CRT sampler.
fn texture_group(
    device: &wgpu::Device,
    pipelines: &Pipelines,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene3d glow blur"),
        layout: &pipelines.composite_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&pipelines.crt.sampler),
            },
        ],
    })
}

/// Index of the glass's bind groups magnifying with `mag`.
fn filter_index(mag: wgpu::FilterMode) -> usize {
    match mag {
        wgpu::FilterMode::Linear => 0,
        wgpu::FilterMode::Nearest => 1,
    }
}

/// The face showing phosphor surface `index` through `sampler`, its
/// bloom from the glow target through the CRT sampler.
fn glass_group(
    device: &wgpu::Device,
    pipelines: &Pipelines,
    surfaces: &GlassSurfaces<'_>,
    index: usize,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let texture = |binding, view| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    };
    let sampler_entry = |binding, sampler| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Sampler(sampler),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene3d glass"),
        layout: &pipelines.glass_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: surfaces.face.as_entire_binding(),
            },
            texture(1, &surfaces.phosphor[index]),
            sampler_entry(2, sampler),
            texture(3, surfaces.glow),
            sampler_entry(4, &pipelines.crt.sampler),
        ],
    })
}

#[cfg(test)]
#[path = "crt_targets_test.rs"]
mod tests;
