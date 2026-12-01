use eframe::wgpu;

use super::*;
use crate::scene3d::Asset;
use crate::scene3d::model::Mesh;
use crate::scene3d::target::Target;
use crate::scene3d::test_scene::{
    computer, device, fd502, material, multipak, pipelines, spec, triangle,
};

const POINTS: [[f32; 3]; 3] = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];

/// The computer with three materials (blended and double-sided, opaque,
/// masked) and one mesh drawing each, the default, an out-of-range index,
/// and an empty primitive.
fn textured_computer() -> Model {
    let mut model = computer();
    model.materials = vec![
        material(true, AlphaMode::Blend),
        material(false, AlphaMode::Opaque),
        material(false, AlphaMode::Mask(0.4)),
    ];
    let mut empty = triangle(POINTS, Some(1));
    empty.indices.clear();
    model.meshes = vec![Mesh {
        primitives: vec![
            triangle(POINTS, Some(0)),
            triangle(POINTS, Some(1)),
            triangle(POINTS, Some(2)),
            triangle(POINTS, None),
            triangle(POINTS, Some(7)),
            empty,
        ],
    }];
    model
}

fn loaded(computer: Model) -> Vec<LoadedModel> {
    [
        (Asset::CoCo3, computer),
        (Asset::MultiPak, multipak()),
        (Asset::FD502, fd502()),
    ]
    .into_iter()
    .map(|(asset, model)| LoadedModel { asset, model })
    .collect()
}

fn upload(models: &[LoadedModel]) -> Result<GpuScene, LayoutError> {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    GpuScene::upload(&device, &queue, &pipelines, &spec(), models)
}

fn key(double_sided: bool, blend: bool) -> PipelineKey {
    PipelineKey {
        double_sided,
        blend,
        mirrored: false,
    }
}

/// [`loaded`] with the FD-502's drive (node 4) mirrored on X.
fn with_mirrored_drive(computer: Model) -> Vec<LoadedModel> {
    let mut models = loaded(computer);
    models[2].model.nodes[4].local.scale = Vec3::new(-1.0, 1.0, 1.0);
    models
}

#[test]
fn a_mirrored_node_draws_with_a_mirrored_key() {
    let scene = upload(&with_mirrored_drive(computer())).unwrap();
    let mirrored: Vec<(usize, bool)> = scene
        .draws
        .iter()
        .map(|draw| (draw.model, draw.key.mirrored))
        .collect();
    // The computer's body, the FD-502's controller, then its drive.
    assert_eq!(mirrored, [(0, false), (2, false), (2, true)]);
}

#[test]
fn draws_follow_the_materials_with_blending_last() {
    let scene = upload(&loaded(textured_computer())).unwrap();
    let computer: Vec<(usize, usize, PipelineKey)> = scene
        .draws
        .iter()
        .filter(|draw| draw.model == 0)
        .map(|draw| (draw.primitive, draw.material, draw.key))
        .collect();
    // The default material is the fourth bind group (index 3); the empty
    // primitive is not drawn.
    assert_eq!(
        computer,
        [
            (1, 1, key(false, false)),
            (2, 2, key(false, false)),
            (3, 3, key(false, false)),
            (4, 3, key(false, false)),
            (0, 0, key(true, true)),
        ]
    );
    assert_eq!(scene.draws.last().unwrap().key, key(true, true));
}

#[test]
fn each_mesh_node_gets_its_own_aligned_slot() {
    let (device, _) = device();
    let stride = node_stride(&device);
    let scene = upload(&loaded(computer())).unwrap();
    let offsets: Vec<(usize, u32)> = scene
        .draws
        .iter()
        .map(|draw| (draw.model, draw.node_offset))
        .collect();
    let stride = u32::try_from(stride).unwrap();
    assert_eq!(offsets, [(0, 0), (2, stride), (2, 2 * stride)]);
}

#[test]
fn the_node_stride_rounds_up_to_the_device_alignment() {
    let (device, _) = device();
    let align = u64::from(device.limits().min_uniform_buffer_offset_alignment);
    let stride = node_stride(&device);
    assert_eq!(stride % align, 0);
    assert!(stride >= size_of::<NodeUniforms>() as u64);
    assert!(stride < size_of::<NodeUniforms>() as u64 + align);
}

#[test]
fn bounds_cover_the_placed_models() {
    let scene = upload(&loaded(computer())).unwrap();
    let (min, max) = scene.bounds.unwrap();
    assert!(min.abs_diff_eq(Vec3::new(0.0, 0.0, -0.12), 1e-6));
    assert!(max.abs_diff_eq(Vec3::new(1.44, 0.06, 1.0), 1e-6));
}

#[test]
fn a_layout_error_fails_the_upload() {
    let mut models = loaded(computer());
    models[1].model.nodes.truncate(1);
    let error = upload(&models).err().unwrap();
    assert_eq!(
        error,
        LayoutError::NoPort {
            asset: Asset::MultiPak,
            port: "cartridge edge"
        }
    );
}

#[test]
fn material_uniforms_discard_only_below_a_mask_cutoff() {
    let mut masked = material(false, AlphaMode::Mask(0.4));
    masked.base_color = [0.1, 0.2, 0.3, 0.5];
    let uniforms = material_uniforms(&masked);
    assert_eq!(uniforms.base_color, [0.1, 0.2, 0.3, 0.5]);
    assert_eq!(uniforms.alpha_cutoff, 0.4);
    for alpha in [AlphaMode::Opaque, AlphaMode::Blend] {
        assert_eq!(material_uniforms(&material(false, alpha)).alpha_cutoff, 0.0);
    }
}

#[test]
fn the_draw_list_records_into_the_offscreen_target() {
    // Validation (bind groups, offsets, pipelines against the pass, the
    // mirrored drive's clockwise pipeline included) panics on the noop
    // device if anything mismatches; it draws nothing to read back.
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let models = with_mirrored_drive(textured_computer());
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    // The computer's five non-empty primitives and the FD-502's two meshes.
    assert_eq!(scene.draws.len(), 7);
    assert!(scene.draws.iter().any(|draw| draw.key.mirrored));
    let target = Target::new(&device, &pipelines, [64, 48]);
    scene.update(&queue, target.aspect());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = target.begin(&mut encoder, wgpu::Color::BLACK);
        scene.draw(&mut pass, &pipelines);
    }
    queue.submit([encoder.finish()]);
}
