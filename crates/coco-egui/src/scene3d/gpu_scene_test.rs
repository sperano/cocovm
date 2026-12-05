use eframe::wgpu;

use super::*;
use crate::scene3d::Asset;
use crate::scene3d::model::Mesh;
use crate::scene3d::target::Target;
use crate::scene3d::test_scene::{
    computer, device, fd502, material, mesh_node, multipak, pipelines, spec, triangle,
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

/// `computer` with a display glass (node 3) drawing its first mesh.
fn with_glass(mut computer: Model) -> Model {
    computer
        .nodes
        .push(mesh_node(SCREEN_NODE, Some(0), Vec3::ZERO, 0));
    computer
}

#[test]
fn only_the_glass_is_flagged_as_the_screen() {
    let scene = upload(&loaded(with_glass(computer()))).unwrap();
    let screens: Vec<(usize, u32, bool)> = scene
        .draws
        .iter()
        .map(|draw| (draw.model, draw.node_offset / scene_stride(), draw.screen))
        .collect();
    // The computer's body and glass, the FD-502's controller and drive.
    assert_eq!(
        screens,
        [(0, 0, false), (0, 1, true), (2, 2, false), (2, 3, false)]
    );
}

#[test]
fn the_glass_records_with_the_screen_pipeline_and_group() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let models = loaded(with_glass(computer()));
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    let crt = crate::scene3d::crt_targets::CrtTargets::new(&device, &pipelines);
    let screen = crt.glass();
    let glass = scene.draws.iter().find(|draw| draw.screen).unwrap();
    assert_eq!(
        scene.surface(glass, &pipelines, screen),
        (pipelines.screen(glass.key), screen)
    );
    let body = scene.draws.iter().find(|draw| !draw.screen).unwrap();
    let material = &scene.materials[body.model][body.material];
    assert_eq!(
        scene.surface(body, &pipelines, screen),
        (pipelines.scene(body.key), material)
    );
}

fn scene_stride() -> u32 {
    let (device, _) = device();
    u32::try_from(node_stride(&device)).unwrap()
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
fn the_geometry_holds_the_scene_s_and_the_glass_s_bounds() {
    let plain = upload(&loaded(computer())).unwrap();
    assert_eq!(
        plain.geometry().screen,
        None,
        "no glass, nothing to dolly to"
    );
    // The glass draws the computer's unit triangle at the computer's root.
    let scene = upload(&loaded(with_glass(computer()))).unwrap();
    let geometry = scene.geometry();
    assert_eq!(geometry.bounds, scene.bounds);
    assert_eq!(
        geometry.screen,
        Some((Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0)))
    );
    assert!(Arc::ptr_eq(&geometry.pick.unwrap(), &scene.pick));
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
    let models = with_mirrored_drive(with_glass(textured_computer()));
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    // The computer's five non-empty primitives on its body and as many on
    // its glass, and the FD-502's two meshes.
    assert_eq!(scene.draws.len(), 12);
    assert!(scene.draws.iter().any(|draw| draw.key.mirrored));
    // The glass's blended primitive too: a screen pipeline per key.
    assert!(scene.draws.iter().any(|draw| draw.screen && draw.key.blend));
    let crt = crate::scene3d::crt_targets::CrtTargets::new(&device, &pipelines);
    let target = Target::new(&device, &pipelines, [64, 48]);
    let camera = crate::scene3d::camera::Camera::framing(scene.bounds, target.aspect());
    scene.update(&queue, &camera, target.aspect());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = target.begin(&mut encoder, wgpu::Color::BLACK);
        scene.draw(&mut pass, &pipelines, crt.glass());
    }
    queue.submit([encoder.finish()]);
}

#[test]
fn a_scene_without_glass_has_no_glow_quad() {
    let scene = upload(&loaded(computer())).unwrap();
    assert_eq!(scene.glow_quad, None);
}

#[test]
fn the_glow_quad_floats_in_front_of_the_display_s_lip() {
    use crate::scene3d::crt::{GLOW_QUAD_LIFT, GLOW_QUAD_SCALE};
    // The glass spans x 0..1, z 0..1 at y = 0; a lip of the same model
    // stands 0.5 further forward, over it.
    let mut model = with_glass(computer());
    model
        .nodes
        .push(mesh_node("lip", Some(0), Vec3::new(0.0, 0.0, 0.5), 0));
    let scene = upload(&loaded(model)).unwrap();
    let (low, high) = scene.screen_bounds.unwrap();
    let quad = scene.glow_quad.unwrap();
    assert_eq!(quad.center.z, 1.5 + GLOW_QUAD_LIFT);
    assert_eq!(quad.center.x, (low.x + high.x) * 0.5);
    assert_eq!(
        quad.half_extent[0],
        (high.x - low.x) * 0.5 * GLOW_QUAD_SCALE
    );
}

const KEY_A: Part = Part::Key((0, 1));
const KEY_B: Part = Part::Key((0, 2));

/// `node` made the key at `(row, col)`.
fn make_key(node: &mut crate::scene3d::model::Node, (row, col): (u8, u8)) {
    node.name = "key_K".to_string();
    node.extras.insert("matrix_row".to_string(), row.into());
    node.extras.insert("matrix_col".to_string(), col.into());
}

/// The computer, its body [`KEY_A`], then a [`KEY_B`] node and a plain
/// one; the FD-502's two plain nodes follow.
fn two_key_computer() -> Model {
    let mut model = computer();
    make_key(&mut model.nodes[2], (0, 1));
    let mut key_b = mesh_node("b", Some(0), Vec3::ZERO, 0);
    make_key(&mut key_b, (0, 2));
    model.nodes.push(key_b);
    model.nodes.push(mesh_node("plain", Some(0), Vec3::ZERO, 0));
    model
}

/// Every slot of [`two_key_computer`]'s scene with only `lit` on.
fn lit_only(lit: Option<usize>) -> Vec<[u8; 16]> {
    const SLOTS: usize = 5;
    (0..SLOTS)
        .map(|slot| highlight_bytes(Some(slot) == lit))
        .collect()
}

#[test]
fn the_highlight_moves_between_the_parts_slots_and_clears() {
    const KEY_A_SLOT: usize = 0;
    const KEY_B_SLOT: usize = 1;
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let models = loaded(two_key_computer());
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    assert_eq!(scene.pick.slots(KEY_A).collect::<Vec<_>>(), [KEY_A_SLOT]);
    assert_eq!(scene.pick.slots(KEY_B).collect::<Vec<_>>(), [KEY_B_SLOT]);
    assert_eq!(scene.highlights(&device, &queue), lit_only(None));
    scene.set_highlight(&queue, None, Some(KEY_A));
    assert_eq!(
        scene.highlights(&device, &queue),
        lit_only(Some(KEY_A_SLOT))
    );
    scene.set_highlight(&queue, Some(KEY_A), Some(KEY_B));
    assert_eq!(
        scene.highlights(&device, &queue),
        lit_only(Some(KEY_B_SLOT))
    );
    scene.set_highlight(&queue, Some(KEY_B), None);
    assert_eq!(scene.highlights(&device, &queue), lit_only(None));
}

#[test]
fn a_scene_with_no_draw_nodes_has_no_highlight_slots() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut models = loaded(computer());
    for node in models.iter_mut().flat_map(|loaded| &mut loaded.model.nodes) {
        node.mesh = None;
    }
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    assert!(scene.draws.is_empty());
    assert_eq!(scene.highlights(&device, &queue), Vec::<[u8; 16]>::new());
}

/// How far [`two_key_computer`]'s keys go down.
const TRAVEL: f32 = 0.004;

#[test]
fn keys_go_down_and_up_in_the_node_buffer_keeping_their_highlight() {
    use crate::scene3d::keys::{KeyMatrix, TRAVEL_EXTRA};
    const KEY_A_SLOT: usize = 0;
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut computer = two_key_computer();
    for node in &mut computer.nodes {
        node.extras.insert(TRAVEL_EXTRA.to_string(), TRAVEL.into());
    }
    let models = loaded(computer);
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    let up = scene.transforms(&device, &queue);
    let a_held = KeyMatrix::new([0b10, 0, 0, 0, 0, 0, 0]);
    scene.set_highlight(&queue, None, Some(KEY_A));
    scene.set_keys(&queue, KeyMatrix::default(), a_held);
    let mut down = up.clone();
    down[KEY_A_SLOT] = glam::Mat4::from_translation(Vec3::NEG_Y * TRAVEL) * up[KEY_A_SLOT];
    assert_eq!(scene.transforms(&device, &queue), down);
    assert_eq!(
        scene.highlights(&device, &queue),
        lit_only(Some(KEY_A_SLOT))
    );
    scene.set_keys(&queue, a_held, KeyMatrix::default());
    assert_eq!(scene.transforms(&device, &queue), up);
}

#[test]
fn the_power_switch_goes_on_and_off_in_the_node_buffer() {
    use crate::scene3d::pick::POWER_SWITCH_NODE;
    /// The switch's on travel, in meters, along its local −Y.
    const SWITCH_TRAVEL: f32 = 0.003;
    const SWITCH_SLOT: usize = 0;
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut computer = computer();
    let switch = &mut computer.nodes[2];
    switch.name = POWER_SWITCH_NODE.to_string();
    switch
        .extras
        .insert("on_travel_m".to_string(), SWITCH_TRAVEL.into());
    let models = loaded(computer);
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    let off = scene.transforms(&device, &queue);
    scene.set_power(&queue, true);
    let mut on = off.clone();
    on[SWITCH_SLOT] = glam::Mat4::from_translation(Vec3::NEG_Y * SWITCH_TRAVEL) * off[SWITCH_SLOT];
    assert_eq!(scene.transforms(&device, &queue), on);
    scene.set_power(&queue, false);
    assert_eq!(scene.transforms(&device, &queue), off);
}

#[test]
fn the_slot_cartridge_slides_and_hides_in_the_node_buffer() {
    use crate::scene3d::cartridge::Pose;
    use crate::scene3d::cartridge_nodes::EJECT_CLEARANCE_M;
    use crate::scene3d::test_cartridge::{CARTRIDGE_DEPTH_M, cartridge, cartridge_spec};
    /// The cartridge's shell, after the computer's body.
    const SHELL_SLOT: usize = 1;
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let models: Vec<LoadedModel> = [
        (Asset::CoCo3, computer()),
        (Asset::PredatorCartridge, cartridge()),
    ]
    .into_iter()
    .map(|(asset, model)| LoadedModel { asset, model })
    .collect();
    let scene = GpuScene::upload(&device, &queue, &pipelines, &cartridge_spec(), &models).unwrap();
    let seated = scene.transforms(&device, &queue);
    scene.set_cartridge(&queue, Pose::Hidden);
    let mut hidden = seated.clone();
    hidden[SHELL_SLOT] = glam::Mat4::ZERO;
    assert_eq!(scene.transforms(&device, &queue), hidden);
    scene.set_cartridge(&queue, Pose::Out(1.0));
    let out = scene.transforms(&device, &queue);
    let moved = out[SHELL_SLOT].transform_point3(Vec3::ZERO)
        - seated[SHELL_SLOT].transform_point3(Vec3::ZERO);
    let travel = CARTRIDGE_DEPTH_M + EJECT_CLEARANCE_M;
    assert!(moved.abs_diff_eq(Vec3::X * travel, 1e-6), "{moved}");
    assert_eq!(out[0], seated[0], "the computer stays put");
    scene.set_cartridge(&queue, Pose::SEATED);
    assert_eq!(scene.transforms(&device, &queue), seated);
}

#[test]
fn the_slot_cartridge_and_its_slot_are_picked_as_the_cartridge() {
    use crate::scene3d::test_cartridge::{cartridge, cartridge_spec};
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let models: Vec<LoadedModel> = [
        (Asset::CoCo3, computer()),
        (Asset::PredatorCartridge, cartridge()),
    ]
    .into_iter()
    .map(|(asset, model)| LoadedModel { asset, model })
    .collect();
    let scene = GpuScene::upload(&device, &queue, &pipelines, &cartridge_spec(), &models).unwrap();
    // The seated shell, a triangle from its tip at (0.189, 0.05, 0.1) to
    // its base at x 0.289, z 0.07 to 0.13; the slot's box x 0.197 to
    // 0.212 at the slot's face, z 0.07 to 0.13, both above the body.
    let shell = scene.pick.pick(Vec3::new(0.26, 1.0, 0.1), Vec3::NEG_Y);
    assert_eq!(shell, Some(Part::Cartridge));
    // Beside the shell's narrow tip, only the box is there.
    let mouth = scene.pick.pick(Vec3::new(0.205, 1.0, 0.075), Vec3::NEG_Y);
    assert_eq!(mouth, Some(Part::Cartridge));
    let body = scene.pick.pick(Vec3::new(0.5, 1.0, 0.5), Vec3::NEG_Y);
    assert_eq!(body, None);
    assert_eq!(scene.pick.slots(Part::Cartridge).collect::<Vec<_>>(), [1]);
}

#[test]
fn a_scene_without_a_slot_cartridge_ignores_its_pose() {
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let models = loaded(computer());
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    let before = scene.transforms(&device, &queue);
    scene.set_cartridge(&queue, crate::scene3d::cartridge::Pose::Hidden);
    assert_eq!(scene.transforms(&device, &queue), before);
    assert_eq!(scene.pick.slots(Part::Cartridge).count(), 0);
}

/// The FD-502 of [`fd502`] with drive 0's door hinge over a door mesh at
/// its front, and its drive mesh drive 0's activity lens.
fn fd502_with_drive_front() -> Model {
    use crate::scene3d::test_scene::node;
    /// Where the hinge sits on the drive, and the door below it.
    const HINGE_AT: Vec3 = Vec3::new(0.02, 0.03, 0.15);
    const DOOR_AT: Vec3 = Vec3::new(0.0, -0.01, 0.0);
    let mut model = fd502();
    let lens = model.node("drive").unwrap();
    model.nodes[lens].name = "Drive 0 | red activity lens".to_string();
    let hinge = model.nodes.len();
    model.nodes.push(node(
        "Drive 0 | door hinge — rotate local X",
        Some(0),
        HINGE_AT,
    ));
    model.nodes.push(mesh_node(
        "Drive 0 | broad locking door",
        Some(hinge),
        DOOR_AT,
        0,
    ));
    model.nodes[0].children.push(hinge);
    model.nodes[hinge].children.push(hinge + 1);
    model
}

/// Each slot's 128 bytes of transforms (model, then normal matrix).
fn transform_slots(scene: &GpuScene, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<Vec<u8>> {
    let bytes = crate::scene3d::test_scene::read_buffer(device, queue, &scene.nodes);
    (0..scene.slots as u64)
        .map(|slot| {
            let start = (slot * scene.stride + MODEL_OFFSET) as usize;
            bytes[start..start + crate::scene3d::lighting::TRANSFORM_BYTES].to_vec()
        })
        .collect()
}

#[test]
fn the_drive_door_turns_and_its_led_lights_in_the_node_buffer() {
    use crate::scene3d::drives::{DEFAULT_OPEN_ROTATION_DEG, DrivePose};
    use crate::scene3d::lighting::{emissive_bytes, transform_bytes};
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut models = loaded(computer());
    models[2].model = fd502_with_drive_front();
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    let shut = scene.transforms(&device, &queue);
    let dark = scene.emissives(&device, &queue);
    assert!(dark.iter().all(|bytes| *bytes == [0; 16]), "uploaded dark");
    let mut open = DrivePose::default();
    open.open[0] = 1.0;
    open.lit[0] = true;
    scene.set_drives(&queue, DrivePose::default(), open);
    let turned = scene.transforms(&device, &queue);
    let moved: Vec<usize> = (0..shut.len()).filter(|&i| turned[i] != shut[i]).collect();
    let [door] = moved[..] else {
        panic!("only the door moves: {moved:?}")
    };
    // The drives stand unturned, so the door turns about the world's X.
    let turn = glam::Mat3::from_mat4(turned[door]) * glam::Mat3::from_mat4(shut[door]).inverse();
    let expected = glam::Mat3::from_rotation_x(DEFAULT_OPEN_ROTATION_DEG.to_radians());
    assert!(turn.abs_diff_eq(expected, 1e-5), "{turn:?}");
    assert_eq!(
        transform_slots(&scene, &device, &queue)[door],
        transform_bytes(turned[door]),
        "its normals turn with it"
    );
    let lit = scene.emissives(&device, &queue);
    let glowing: Vec<usize> = (0..lit.len()).filter(|&i| lit[i] != [0; 16]).collect();
    let [lens] = glowing[..] else {
        panic!("only the lens glows: {glowing:?}")
    };
    assert_eq!(lit[lens], emissive_bytes(true));
    scene.set_drives(&queue, open, DrivePose::default());
    assert_eq!(scene.transforms(&device, &queue), shut);
    assert_eq!(scene.emissives(&device, &queue), dark);
}

#[test]
fn the_built_scene_picks_a_drive_door_where_it_is_drawn() {
    use crate::scene3d::drives::{DRIVES, DrivePose};
    /// A spot on the door mesh's triangle, in the door's own frame.
    const ON_DOOR: Vec3 = Vec3::new(0.25, 0.0, 0.25);
    /// How far from the door each ray starts, nearer than any other
    /// surface of the scene.
    const RAY_START_M: f32 = 0.001;
    let (device, queue) = device();
    let pipelines = pipelines(&device, &queue);
    let mut models = loaded(computer());
    models[2].model = fd502_with_drive_front();
    let scene = GpuScene::upload(&device, &queue, &pipelines, &spec(), &models).unwrap();
    let shut = scene.transforms(&device, &queue);
    let mut open = DrivePose::default();
    open.open[0] = 1.0;
    scene.set_drives(&queue, DrivePose::default(), open);
    let turned = scene.transforms(&device, &queue);
    let door = (0..shut.len())
        .find(|&i| turned[i] != shut[i])
        .expect("the door turns");
    // A ray straight at the door's face (its mesh lies on its X-Z plane)
    // from just off it, in its world frame `world`.
    let at_door = |world: glam::Mat4| {
        let normal = world.transform_vector3(Vec3::Y).normalize();
        let origin = world.transform_point3(ON_DOOR) - normal * RAY_START_M;
        (origin, normal)
    };
    let mut doors_open = [0.0; DRIVES];
    doors_open[0] = 1.0;
    let (origin, direction) = at_door(turned[door]);
    let drawn = scene.pick.pick_with_doors(origin, direction, doors_open);
    assert_eq!(drawn, Some(Part::Drive(0)), "picked where it is drawn");
    let (origin, direction) = at_door(shut[door]);
    let where_shut = scene.pick.pick_with_doors(origin, direction, doors_open);
    assert_eq!(where_shut, None, "not where it was shut");
    assert_eq!(
        scene.pick.pick(origin, direction),
        Some(Part::Drive(0)),
        "shut, it is picked where it is modeled"
    );
}
