use eframe::egui::TextureOptions;
use eframe::egui_wgpu::{Renderer, RendererOptions};

use super::*;
use crate::scene3d::test_scene::{EGUI_FORMAT, device, pipelines, upload_texture};

const FB: egui::TextureId = egui::TextureId::Managed(7);
const FB_SIZE: [usize; 2] = [640, 225];
/// A TV's overscan crop, as `display::texture_uv` makes it.
const CROPPED: egui::Rect = egui::Rect {
    min: egui::pos2(0.05, 0.05),
    max: egui::pos2(0.95, 0.95),
};
const UNCROPPED: egui::Rect = egui::Rect {
    min: egui::Pos2::ZERO,
    max: egui::pos2(1.0, 1.0),
};

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

impl Gpu {
    fn new() -> Self {
        let (device, queue) = device();
        let renderer = Renderer::new(&device, EGUI_FORMAT, RendererOptions::default());
        Gpu {
            device,
            queue,
            renderer,
        }
    }

    fn upload(&mut self, size: [usize; 2], options: TextureOptions) {
        let Gpu {
            device,
            queue,
            renderer,
        } = self;
        upload_texture(renderer, device, queue, FB, size, options);
    }

    fn frame(&self, uv: egui::Rect) -> ScreenFrame {
        ScreenFrame::lookup(&self.renderer, FB, uv).expect("uploaded")
    }
}

#[test]
fn the_lookup_takes_the_renderer_s_own_texture_and_filter() {
    let mut gpu = Gpu::new();
    gpu.upload(FB_SIZE, TextureOptions::NEAREST);
    let frame = gpu.frame(CROPPED);
    let uploaded = gpu.renderer.texture(&FB).unwrap().texture.clone().unwrap();
    assert_eq!(frame.texture, uploaded);
    assert_eq!(frame.uv, CROPPED);
    assert_eq!(frame.mag, wgpu::FilterMode::Nearest);
    gpu.upload(FB_SIZE, TextureOptions::LINEAR);
    assert_eq!(gpu.frame(CROPPED).mag, wgpu::FilterMode::Linear);
}

#[test]
fn there_is_no_frame_before_the_upload_or_for_a_native_texture() {
    let gpu = Gpu::new();
    assert_eq!(ScreenFrame::lookup(&gpu.renderer, FB, UNCROPPED), None);
    let mut gpu = Gpu::new();
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 4,
            height: 4,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let native = gpu
        .renderer
        .register_native_texture(&gpu.device, &view, wgpu::FilterMode::Linear);
    assert_eq!(ScreenFrame::lookup(&gpu.renderer, native, UNCROPPED), None);
}

#[test]
fn a_frame_is_stale_until_the_renderer_has_the_image_s_size() {
    const NEAREST: TextureOptions = TextureOptions::NEAREST;
    let mut gpu = Gpu::new();
    assert!(ScreenFrame::is_stale(None, FB_SIZE, NEAREST));
    gpu.upload(FB_SIZE, NEAREST);
    let frame = gpu.frame(UNCROPPED);
    assert!(!ScreenFrame::is_stale(Some(&frame), FB_SIZE, NEAREST));
    // A TV's scanlines double the height: a new image the renderer has
    // yet to paint.
    assert!(ScreenFrame::is_stale(Some(&frame), [640, 450], NEAREST));
    assert!(ScreenFrame::is_stale(Some(&frame), [320, 225], NEAREST));
}

#[test]
fn a_frame_is_stale_until_the_renderer_has_the_image_s_filter() {
    let mut gpu = Gpu::new();
    gpu.upload(FB_SIZE, TextureOptions::NEAREST);
    let frame = gpu.frame(UNCROPPED);
    // A switch from a monitor to a TV at the same size: set in place with
    // linear magnification, which the renderer has yet to paint.
    assert!(ScreenFrame::is_stale(
        Some(&frame),
        FB_SIZE,
        TextureOptions::LINEAR
    ));
    gpu.upload(FB_SIZE, TextureOptions::LINEAR);
    let frame = gpu.frame(UNCROPPED);
    assert!(!ScreenFrame::is_stale(
        Some(&frame),
        FB_SIZE,
        TextureOptions::LINEAR
    ));
}

#[test]
fn the_uniforms_span_the_crop_or_turn_the_glass_black() {
    let on = ScreenUniforms::on(CROPPED);
    assert_eq!(on.uv_rect, [0.05, 0.05, 0.95, 0.95]);
    assert_eq!(on.on, 1.0);
    assert_eq!(ScreenUniforms::OFF.on, 0.0);
    // `struct Screen` of `screen.wgsl`: a vec4 and an f32, rounded up to
    // the vec4's alignment.
    assert_eq!(size_of::<ScreenUniforms>(), 32);
}

#[test]
fn the_bind_group_is_rebuilt_only_when_the_shown_frame_changes() {
    let mut gpu = Gpu::new();
    let pipelines = pipelines(&gpu.device, &gpu.queue);
    let mut binding = ScreenBinding::default();
    assert_eq!(binding.shown(), None);
    let off = binding.update(&gpu.device, &pipelines, None).clone();
    assert_eq!(binding.shown(), Some(None));
    assert_eq!(binding.update(&gpu.device, &pipelines, None), &off);

    gpu.upload(FB_SIZE, TextureOptions::NEAREST);
    let cropped = gpu.frame(CROPPED);
    let on = binding
        .update(&gpu.device, &pipelines, Some(&cropped))
        .clone();
    assert_ne!(on, off);
    assert_eq!(binding.shown(), Some(Some(&cropped)));
    assert_eq!(binding.update(&gpu.device, &pipelines, Some(&cropped)), &on);

    let uncropped = gpu.frame(UNCROPPED);
    let recropped = binding
        .update(&gpu.device, &pipelines, Some(&uncropped))
        .clone();
    assert_ne!(recropped, on);

    // A resize: egui_wgpu allocates another texture under the same id.
    gpu.upload([640, 450], TextureOptions::NEAREST);
    let resized = gpu.frame(UNCROPPED);
    assert_ne!(
        binding.update(&gpu.device, &pipelines, Some(&resized)),
        &recropped
    );
    assert_eq!(binding.shown(), Some(Some(&resized)));

    binding.update(&gpu.device, &pipelines, None);
    assert_eq!(binding.shown(), Some(None));
}

#[test]
fn the_glass_spans_the_scanlines_of_the_frame_s_visible_part() {
    let mut gpu = Gpu::new();
    gpu.upload(FB_SIZE, TextureOptions::NEAREST);
    assert_eq!(gpu.frame(UNCROPPED).scanlines(), 225.0);
    // 90 % of 225 lines.
    assert!((gpu.frame(CROPPED).scanlines() - 202.5).abs() < 1e-3);
}
