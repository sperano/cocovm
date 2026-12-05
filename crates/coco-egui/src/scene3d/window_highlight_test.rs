use std::path::Path;

use super::tests::{Blocked, Gpu, SIZE, decoded, geometry};
use crate::scene3d::Asset;
use crate::scene3d::gltf_decode::LoadError;
use crate::scene3d::keys::{KeyMatrix, TRAVEL_EXTRA};
use crate::scene3d::lighting::highlight_bytes;
use crate::scene3d::model::Model;
use crate::scene3d::pick::Part;
use crate::scene3d::test_scene::by_path;

const KEY_A: Part = Part::Key((0, 1));
const KEY_B: Part = Part::Key((0, 2));

/// The node slot of the computer's body, [`KEY_A`]: the first drawn.
const KEY_A_SLOT: usize = 0;
/// The node slot of the FD-502's drive, [`KEY_B`]: after the computer's
/// body and the FD-502's controller.
const KEY_B_SLOT: usize = 2;
/// How far [`with_keys`]'s keys go down.
const TRAVEL: f32 = 0.004;
/// [`KEY_A`] held.
const A_HELD: KeyMatrix = KeyMatrix::new([0b10, 0, 0, 0, 0, 0, 0]);

/// The computer's body, the FD-502's controller and its drive.
const SLOTS: usize = 3;

/// [`by_path`]'s models, the computer's body [`KEY_A`] and the FD-502's
/// drive [`KEY_B`].
fn with_keys(path: &Path) -> Result<Model, LoadError> {
    let mut model = by_path(path)?;
    let (node, (row, col)) = if path == Path::new(Asset::CoCo3.id()) {
        ("body", (0, 1))
    } else if path == Path::new(Asset::FD502.id()) {
        ("drive", (0, 2))
    } else {
        return Ok(model);
    };
    let index = model.node(node).unwrap();
    let node = &mut model.nodes[index];
    node.name = "key_K".to_string();
    node.extras.insert("matrix_row".to_string(), row.into());
    node.extras.insert("matrix_col".to_string(), col.into());
    node.extras.insert(TRAVEL_EXTRA.to_string(), TRAVEL.into());
    Ok(model)
}

/// Every slot's highlight bytes with only `lit` on.
fn lit_only(lit: Option<usize>) -> Vec<[u8; 16]> {
    (0..SLOTS)
        .map(|slot| highlight_bytes(Some(slot) == lit))
        .collect()
}

#[test]
fn the_ready_scene_publishes_its_parts_for_picking() {
    let gpu = Gpu::new();
    let (mut window, _) = decoded(with_keys);
    gpu.prepare(&mut window, SIZE);
    let pick = geometry(&window).pick.expect("published once ready");
    let slots: Vec<usize> = pick.slots(KEY_A).collect();
    assert_eq!(slots, [KEY_A_SLOT]);
    let slots: Vec<usize> = pick.slots(KEY_B).collect();
    assert_eq!(slots, [KEY_B_SLOT]);
}

#[test]
fn the_highlight_waits_for_the_scene_then_lights_its_part_on_the_gpu() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::decoding(with_keys);
    blocked.window.set_highlight(Some(KEY_A));
    gpu.prepare(&mut blocked.window, SIZE);
    assert_eq!(blocked.window.highlighted(), None, "nothing to light yet");
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.highlighted(), Some(KEY_A));
    assert_eq!(
        window.node_highlights(&gpu.device, &gpu.queue),
        Some(lit_only(Some(KEY_A_SLOT)))
    );
}

#[test]
fn the_highlight_moves_between_parts_and_clears_on_the_gpu() {
    let gpu = Gpu::new();
    let (mut window, _) = decoded(with_keys);
    window.set_highlight(Some(KEY_A));
    gpu.prepare(&mut window, SIZE);
    assert_eq!(
        window.node_highlights(&gpu.device, &gpu.queue),
        Some(lit_only(Some(KEY_A_SLOT)))
    );
    window.set_highlight(Some(KEY_B));
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.highlighted(), Some(KEY_B));
    assert_eq!(
        window.node_highlights(&gpu.device, &gpu.queue),
        Some(lit_only(Some(KEY_B_SLOT)))
    );
    window.set_highlight(None);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.highlighted(), None);
    assert_eq!(
        window.node_highlights(&gpu.device, &gpu.queue),
        Some(lit_only(None))
    );
}

#[test]
fn held_keys_wait_for_the_scene_then_go_down_and_back_up_on_the_gpu() {
    let gpu = Gpu::new();
    let mut blocked = Blocked::decoding(with_keys);
    blocked.window.set_keys(A_HELD);
    gpu.prepare(&mut blocked.window, SIZE);
    let nothing_down = KeyMatrix::default();
    assert_eq!(
        blocked.window.keys_drawn(),
        nothing_down,
        "nothing to move yet"
    );
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.keys_drawn(), A_HELD);
    let down = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    window.set_keys(nothing_down);
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.keys_drawn(), nothing_down);
    let up = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    let mut expected = up.clone();
    let press = glam::Mat4::from_translation(glam::Vec3::NEG_Y * TRAVEL);
    expected[KEY_A_SLOT] = press * up[KEY_A_SLOT];
    assert_eq!(down, expected);
}

/// How far [`with_switch`]'s power switch slides to on, along its local −Y.
const SWITCH_TRAVEL: f32 = 0.003;

/// [`by_path`]'s models, the computer's body its power switch.
fn with_switch(path: &Path) -> Result<Model, LoadError> {
    let mut model = by_path(path)?;
    if path == Path::new(Asset::CoCo3.id()) {
        let index = model.node("body").unwrap();
        let node = &mut model.nodes[index];
        node.name = crate::scene3d::pick::POWER_SWITCH_NODE.to_string();
        node.extras
            .insert("on_travel_m".to_string(), SWITCH_TRAVEL.into());
    }
    Ok(model)
}

#[test]
fn the_power_switch_waits_for_the_scene_then_goes_on_and_back_off_on_the_gpu() {
    const SWITCH_SLOT: usize = 0;
    let gpu = Gpu::new();
    let mut blocked = Blocked::decoding(with_switch);
    blocked.window.set_power(true);
    gpu.prepare(&mut blocked.window, SIZE);
    assert!(!blocked.window.power_drawn(), "nothing to move yet");
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert!(window.power_drawn());
    let on = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    window.set_power(false);
    gpu.prepare(&mut window, SIZE);
    assert!(!window.power_drawn());
    let off = window.node_transforms(&gpu.device, &gpu.queue).unwrap();
    let mut expected = off.clone();
    let slide = glam::Mat4::from_translation(glam::Vec3::NEG_Y * SWITCH_TRAVEL);
    expected[SWITCH_SLOT] = slide * off[SWITCH_SLOT];
    assert_eq!(on, expected);
}

#[test]
fn the_cartridge_pose_is_recorded_once_the_scene_is_ready() {
    use crate::scene3d::cartridge::Pose;
    let gpu = Gpu::new();
    let mut blocked = Blocked::decoding(by_path);
    blocked.window.set_cartridge(Pose::Hidden);
    gpu.prepare(&mut blocked.window, SIZE);
    assert_eq!(
        blocked.window.cartridge_drawn(),
        Pose::SEATED,
        "nothing to move yet"
    );
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.cartridge_drawn(), Pose::Hidden);
    window.set_cartridge(Pose::Out(0.5));
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.cartridge_drawn(), Pose::Out(0.5));
}

/// [`by_path`]'s models, the FD-502's drive mesh drive 0's activity lens.
fn with_lens(path: &Path) -> Result<Model, LoadError> {
    let mut model = by_path(path)?;
    if path == Path::new(Asset::FD502.id()) {
        let index = model.node("drive").unwrap();
        model.nodes[index].name = "Drive 0 | red activity lens".to_string();
    }
    Ok(model)
}

#[test]
fn the_drive_led_waits_for_the_scene_then_lights_and_goes_dark_on_the_gpu() {
    use crate::scene3d::drives::DrivePose;
    use crate::scene3d::lighting::emissive_bytes;
    /// The FD-502's drive, after the computer's body and its controller.
    const LENS_SLOT: usize = 2;
    let lit_only = |lit: bool| -> Vec<[u8; 16]> {
        (0..SLOTS)
            .map(|slot| emissive_bytes(lit && slot == LENS_SLOT))
            .collect()
    };
    let gpu = Gpu::new();
    let mut blocked = Blocked::decoding(with_lens);
    let mut lit = DrivePose::default();
    lit.lit[0] = true;
    blocked.window.set_drives(lit);
    gpu.prepare(&mut blocked.window, SIZE);
    assert_eq!(
        blocked.window.drives_drawn(),
        DrivePose::default(),
        "nothing to light yet"
    );
    let (mut window, _, _) = blocked.finish_decoding();
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.drives_drawn(), lit);
    let emissives = window.node_emissives(&gpu.device, &gpu.queue).unwrap();
    assert_eq!(emissives, lit_only(true));
    window.set_drives(DrivePose::default());
    gpu.prepare(&mut window, SIZE);
    assert_eq!(window.drives_drawn(), DrivePose::default());
    let emissives = window.node_emissives(&gpu.device, &gpu.queue).unwrap();
    assert_eq!(emissives, lit_only(false));
}
