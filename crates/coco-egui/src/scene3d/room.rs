//! The procedural room around the devices, drawn in the shader with no
//! assets (`shaders/room.wgsl`): each style ([`RoomStyle`]) is a [`Look`],
//! the colors and shape [`RoomUniforms`] hands the shader each frame. It
//! is drawn first, over the whole target, without depth: the devices
//! stand on its floor and the camera stays above it, so the models drawn
//! after it always cover it where they are.

use eframe::wgpu;
use glam::{Mat4, Vec3};

use super::RoomStyle;
use super::camera::{Camera, DEFAULT_YAW};
use super::pipelines::{COLOR_FORMAT, DEPTH_FORMAT};

const ROOM_SHADER: &str = include_str!("shaders/room.wgsl");

/// The floor's height: the layout stands every device at Y = 0
/// (`layout::place`).
pub const FLOOR_Y: f32 = 0.0;
/// One grid cell, in meters.
pub const GRID_SPACING: f32 = 0.25;
/// Half a grid line's width, in cells (4 mm, for an 8 mm line, at 0.25 m
/// cells).
pub const LINE_HALF_WIDTH: f32 = 0.016;
/// How wide the glow around a line spreads, in cells.
pub const GLOW_WIDTH: f32 = 0.08;
/// The grid starts fading this far from the eye, in meters…
pub const FADE_START: f32 = 3.0;
/// …and is gone, into the horizon, this far.
pub const FADE_END: f32 = 14.0;
/// The sky reaches its top color this high, in ray-direction Y.
pub const SKY_GRADIENT_HEIGHT: f32 = 0.15;
/// How fast the horizon glow falls off above and below it.
pub const HORIZON_SHARPNESS: f32 = 30.0;
/// The vector room's smallest half-width and height, in meters; it grows
/// to keep the eye [`ROOM_EYE_MARGIN`] inside its walls and ceiling.
pub const ROOM_HALF_WIDTH: f32 = 3.0;
pub const ROOM_HEIGHT: f32 = 2.5;
pub const ROOM_EYE_MARGIN: f32 = 0.5;
/// The sun's center, above the horizon (radians), behind the scene seen
/// from the opening view (`camera::DEFAULT_YAW`).
pub const SUN_ELEVATION: f32 = 0.06;
/// The sun's angular radius, small enough for the opening view to show
/// its whole disc; being larger than [`SUN_ELEVATION`], the disc's bottom
/// dips just under the horizon.
pub const SUN_RADIUS: f32 = 0.07;

/// A style's colors (linear RGB) and shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// A box gridded on every face, in place of a floor under a sky.
    pub walls: bool,
    pub line: Vec3,
    pub glow: Vec3,
    /// Between the lines.
    pub floor: Vec3,
    pub sky_top: Vec3,
    /// The sky at the horizon, which the floor fades into.
    pub sky_horizon: Vec3,
    /// Added in a band along the horizon, above and below it.
    pub horizon_glow: Vec3,
    pub sun: Option<Sun>,
}

/// A striped sun's gradient, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sun {
    pub top: Vec3,
    pub bottom: Vec3,
}

const BLACK: Vec3 = Vec3::ZERO;

/// A cyan grid reaching to a glowing horizon over black.
const NEON_FLOOR: Look = Look {
    walls: false,
    line: Vec3::new(0.0, 0.85, 1.0),
    glow: Vec3::new(0.0, 0.22, 0.32),
    floor: Vec3::new(0.0, 0.003, 0.006),
    sky_top: BLACK,
    sky_horizon: Vec3::new(0.0, 0.05, 0.08),
    horizon_glow: Vec3::new(0.0, 0.45, 0.65),
    sun: None,
};

/// A green wireframe box: floor, walls and ceiling all gridded.
const VECTOR_ROOM: Look = Look {
    walls: true,
    line: Vec3::new(0.08, 1.0, 0.18),
    glow: Vec3::new(0.01, 0.22, 0.03),
    floor: BLACK,
    sky_top: BLACK,
    sky_horizon: BLACK,
    horizon_glow: BLACK,
    sun: None,
};

/// A magenta grid under a striped sun on a purple-to-pink sky.
const SUNSET_GRID: Look = Look {
    walls: false,
    line: Vec3::new(1.0, 0.08, 0.8),
    glow: Vec3::new(0.35, 0.01, 0.28),
    floor: Vec3::new(0.012, 0.0, 0.025),
    sky_top: Vec3::new(0.06, 0.0, 0.16),
    sky_horizon: Vec3::new(0.9, 0.18, 0.4),
    horizon_glow: Vec3::new(0.3, 0.04, 0.12),
    sun: Some(Sun {
        top: Vec3::new(1.0, 0.85, 0.12),
        bottom: Vec3::new(1.0, 0.12, 0.42),
    }),
};

impl RoomStyle {
    pub fn look(self) -> Look {
        match self {
            RoomStyle::NeonFloor => NEON_FLOOR,
            RoomStyle::VectorRoom => VECTOR_ROOM,
            RoomStyle::SunsetGrid => SUNSET_GRID,
        }
    }
}

/// `struct Room` of `room.wgsl`: every `vec3` padded to a `vec4`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RoomUniforms {
    pub inv_view_proj: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub box_min: [f32; 4],
    pub box_max: [f32; 4],
    /// Cell size, line half-width, glow width, 1 for a box (else 0).
    pub grid: [f32; 4],
    /// Fade start and end, sky gradient height, horizon sharpness.
    pub fade: [f32; 4],
    pub line_color: [f32; 4],
    pub glow_color: [f32; 4],
    pub floor_color: [f32; 4],
    pub sky_top: [f32; 4],
    pub sky_horizon: [f32; 4],
    pub horizon_glow: [f32; 4],
    /// Toward the sun, its angular radius in `w` (0: no sun).
    pub sun: [f32; 4],
    pub sun_top: [f32; 4],
    pub sun_bottom: [f32; 4],
}

impl RoomUniforms {
    /// The room of `style` seen by `camera` in a target `aspect` wide.
    pub fn new(style: RoomStyle, camera: &Camera, aspect: f32) -> Self {
        let look = style.look();
        let eye = camera.eye();
        let (box_min, box_max) = room_box(eye);
        let rgb = |color: Vec3| color.extend(0.0).to_array();
        let (sun, sun_top, sun_bottom) = match look.sun {
            Some(sun) => (sun_direction().extend(SUN_RADIUS), sun.top, sun.bottom),
            None => (Vec3::Y.extend(0.0), BLACK, BLACK),
        };
        RoomUniforms {
            inv_view_proj: camera.view_proj(aspect).inverse().to_cols_array_2d(),
            eye: eye.extend(1.0).to_array(),
            box_min: box_min.extend(0.0).to_array(),
            box_max: box_max.extend(0.0).to_array(),
            grid: [
                GRID_SPACING,
                LINE_HALF_WIDTH,
                GLOW_WIDTH,
                if look.walls { 1.0 } else { 0.0 },
            ],
            fade: [FADE_START, FADE_END, SKY_GRADIENT_HEIGHT, HORIZON_SHARPNESS],
            line_color: rgb(look.line),
            glow_color: rgb(look.glow),
            floor_color: rgb(look.floor),
            sky_top: rgb(look.sky_top),
            sky_horizon: rgb(look.sky_horizon),
            horizon_glow: rgb(look.horizon_glow),
            sun: sun.to_array(),
            sun_top: rgb(sun_top),
            sun_bottom: rgb(sun_bottom),
        }
    }

    /// The clip-to-world matrix the shader casts its rays with.
    pub fn inv_view_proj(&self) -> Mat4 {
        Mat4::from_cols_array_2d(&self.inv_view_proj)
    }
}

/// The vector room's corners: centered on the origin over the floor,
/// at least [`ROOM_HALF_WIDTH`] by [`ROOM_HEIGHT`] and grown to hold
/// `eye` with [`ROOM_EYE_MARGIN`] to spare, every side a whole number of
/// cells so the box's edges are grid lines.
pub fn room_box(eye: Vec3) -> (Vec3, Vec3) {
    let cells = |meters: f32| (meters / GRID_SPACING).ceil() * GRID_SPACING;
    let half_x = cells(ROOM_HALF_WIDTH.max(eye.x.abs() + ROOM_EYE_MARGIN));
    let half_z = cells(ROOM_HALF_WIDTH.max(eye.z.abs() + ROOM_EYE_MARGIN));
    let height = cells(ROOM_HEIGHT.max(eye.y - FLOOR_Y + ROOM_EYE_MARGIN));
    (
        Vec3::new(-half_x, FLOOR_Y, -half_z),
        Vec3::new(half_x, FLOOR_Y + height, half_z),
    )
}

/// Toward the sun's center: [`SUN_ELEVATION`] up, straight ahead of the
/// opening view, behind the scene.
pub fn sun_direction() -> Vec3 {
    let (sin_yaw, cos_yaw) = DEFAULT_YAW.sin_cos();
    let (sin_up, cos_up) = SUN_ELEVATION.sin_cos();
    Vec3::new(-sin_yaw * cos_up, sin_up, -cos_yaw * cos_up)
}

/// The room's pipeline and its bind group layout (the uniforms alone),
/// shared by every window.
pub struct RoomPipeline {
    pub layout: wgpu::BindGroupLayout,
    pub pipeline: wgpu::RenderPipeline,
}

impl RoomPipeline {
    /// Draws into the offscreen target, `samples` samples, without
    /// testing or writing depth.
    pub fn new(device: &wgpu::Device, samples: u32) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene3d room"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(size_of::<RoomUniforms>() as u64),
                },
                count: None,
            }],
        });
        let pipeline = room_pipeline(device, &layout, samples);
        RoomPipeline { layout, pipeline }
    }
}

fn room_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene3d room"),
        source: wgpu::ShaderSource::Wgsl(ROOM_SHADER.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene3d room"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene3d room"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_room"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// A window's room uniforms on the GPU.
pub struct RoomBinding {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    /// The uniforms [`Self::update`] wrote last.
    #[cfg(test)]
    written: Option<RoomUniforms>,
}

impl RoomBinding {
    pub fn new(device: &wgpu::Device, room: &RoomPipeline) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene3d room"),
            size: size_of::<RoomUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene3d room"),
            layout: &room.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        RoomBinding {
            buffer,
            group,
            #[cfg(test)]
            written: None,
        }
    }

    /// Writes this frame's `uniforms`.
    pub fn update(&mut self, queue: &wgpu::Queue, uniforms: &RoomUniforms) {
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(uniforms));
        #[cfg(test)]
        {
            self.written = Some(*uniforms);
        }
    }

    #[cfg(test)]
    pub fn written(&self) -> Option<&RoomUniforms> {
        self.written.as_ref()
    }

    /// Records the room into `pass`, over the whole target.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, room: &RoomPipeline) {
        pass.set_pipeline(&room.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
#[path = "room_test.rs"]
mod tests;
