//! Mostly validation: the noop device draws nothing to read back, but it
//! copies and maps buffers.

use eframe::wgpu;
use glam::{Mat4, Vec3};

use super::*;
use crate::scene3d::screen::ScreenBinding;
use crate::scene3d::target::Target;
use crate::scene3d::test_scene::{device, pipelines, screen_frame};

const GLASS: (Vec3, Vec3) = (Vec3::new(-0.1, 0.1, -0.2), Vec3::new(0.1, 0.25, -0.19));

/// Runs the passes once over `frame` (black for `None`) and submits them.
fn run(
    targets: &mut CrtTargets,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &Pipelines,
    binding: &mut ScreenBinding,
    frame: Option<&crate::scene3d::screen::ScreenFrame>,
) {
    let frame = binding.update(device, pipelines, frame);
    let mut encoder = device.create_command_encoder(&Default::default());
    targets.run(queue, &mut encoder, pipelines, frame, CrtParams::default());
    queue.submit([encoder.finish()]);
}

#[test]
fn each_run_flips_the_latest_surface_and_the_glass_shows_it() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut targets = CrtTargets::new(&device, &pipelines);
    let mut binding = ScreenBinding::default();
    let frame = screen_frame(&device, &queue, [640, 225]);
    assert_eq!(targets.latest(), 0);
    run(
        &mut targets,
        &device,
        &queue,
        &pipelines,
        &mut binding,
        Some(&frame),
    );
    assert_eq!(targets.latest(), 1);
    assert_eq!(targets.glass(), &targets.glass[0].shows[1]);
    run(
        &mut targets,
        &device,
        &queue,
        &pipelines,
        &mut binding,
        None,
    );
    assert_eq!(targets.latest(), 0);
    assert_eq!(targets.glass(), &targets.glass[0].shows[0]);
}

#[test]
fn a_run_writes_one_surface_and_reads_the_other() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let targets = CrtTargets::new(&device, &pipelines);
    for (read, write) in [(0, 1), (1, 0)] {
        let surfaces = targets.surfaces((read, write));
        assert_eq!(surfaces.target, &targets.phosphor[write]);
        assert_ne!(surfaces.target, &targets.phosphor[read]);
        assert_eq!(surfaces.previous, &targets.previous[read]);
        assert_eq!(surfaces.blur_source, &targets.blur_source[write]);
    }
}

#[test]
fn a_placed_quad_writes_its_uniforms_and_none_clears_them() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut targets = CrtTargets::new(&device, &pipelines);
    let quad = GlowQuad::over(GLASS, -0.18);
    let view_proj = Mat4::from_scale(Vec3::splat(2.0));
    targets.set_quad(&queue, Some((&quad, view_proj, 0.25)));
    assert_eq!(
        targets.quad(),
        Some(&GlowQuadUniforms::new(&quad, view_proj, 0.25))
    );
    targets.set_quad(&queue, None);
    assert_eq!(targets.quad(), None);
}

#[test]
fn the_glow_quad_records_into_the_scene_target() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut targets = CrtTargets::new(&device, &pipelines);
    let mut binding = ScreenBinding::default();
    run(
        &mut targets,
        &device,
        &queue,
        &pipelines,
        &mut binding,
        None,
    );
    let quad = GlowQuad::over(GLASS, -0.18);
    targets.set_quad(&queue, Some((&quad, Mat4::IDENTITY, 0.5)));
    let target = Target::new(&device, &pipelines, [64, 48]);
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = target.begin(&mut encoder, wgpu::Color::BLACK);
        targets.draw_quad(&mut pass, &pipelines);
    }
    queue.submit([encoder.finish()]);
}

#[test]
fn the_glass_magnifies_as_the_last_frame_did() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let crt = &pipelines.crt;
    let mut targets = CrtTargets::new(&device, &pipelines);
    assert_eq!(targets.mag(), wgpu::FilterMode::Linear);
    assert_eq!(targets.glass_sampler(), &crt.sampler);
    assert_eq!(targets.glass(), &targets.glass[0].shows[0]);
    targets.set_filter(Some(wgpu::FilterMode::Nearest));
    assert_eq!(targets.glass_sampler(), &crt.nearest_sampler);
    assert_eq!(targets.glass(), &targets.glass[1].shows[0]);
    // No frame: the fading image keeps its filter.
    targets.set_filter(None);
    assert_eq!(targets.mag(), wgpu::FilterMode::Nearest);
    assert_eq!(targets.glass_sampler(), &crt.nearest_sampler);
    assert_eq!(targets.glass(), &targets.glass[1].shows[0]);
    targets.set_filter(Some(wgpu::FilterMode::Linear));
    assert_eq!(targets.glass_sampler(), &crt.sampler);
    assert_eq!(targets.glass(), &targets.glass[0].shows[0]);
}

#[test]
fn each_filter_has_its_own_sampler() {
    let (device, queue) = device();
    let crt = pipelines(&device, &queue).crt;
    assert_eq!(crt.sampler_for(wgpu::FilterMode::Linear), &crt.sampler);
    assert_eq!(
        crt.sampler_for(wgpu::FilterMode::Nearest),
        &crt.nearest_sampler
    );
    assert_ne!(crt.sampler, crt.nearest_sampler);
}

#[test]
fn the_face_writes_the_params_and_keeps_the_count_without_a_frame() {
    use crate::scene3d::crt::{DEFAULT_SCANLINE_COUNT, Effect, FaceUniforms};
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut targets = CrtTargets::new(&device, &pipelines);
    let defaults = CrtParams::default();
    assert_eq!(
        targets.face(),
        &FaceUniforms::new(defaults, DEFAULT_SCANLINE_COUNT)
    );
    let params = CrtParams {
        barrel: Effect::on(0.6),
        ..defaults
    };
    targets.set_face(&queue, params, Some(192.0));
    assert_eq!(targets.face(), &FaceUniforms::new(params, 192.0));
    assert_eq!(
        read_face(&device, &queue, &targets),
        FaceUniforms::new(params, 192.0)
    );
    targets.set_face(&queue, defaults, None);
    assert_eq!(targets.face(), &FaceUniforms::new(defaults, 192.0));
    assert_eq!(
        read_face(&device, &queue, &targets),
        FaceUniforms::new(defaults, 192.0)
    );
}

/// What the face's uniform buffer holds on the GPU: the noop device runs
/// buffer copies and maps its buffers' memory.
fn read_face(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    targets: &CrtTargets,
) -> crate::scene3d::crt::FaceUniforms {
    let size = std::mem::size_of::<crate::scene3d::crt::FaceUniforms>() as wgpu::BufferAddress;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(&targets.face_uniforms, 0, &staging, 0, size);
    queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    slice.map_async(wgpu::MapMode::Read, |mapped| mapped.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    bytemuck::pod_read_unaligned(&slice.get_mapped_range().unwrap())
}
