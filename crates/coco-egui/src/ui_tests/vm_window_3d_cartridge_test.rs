//! What the machine holds in its cartridge port reaches the 3D view's
//! renderer as its slot cartridge's pose each frame (`gpu_scene_test`
//! covers the renderer moving it), and a pak picked for the empty slot
//! slides in.

use crate::machine_def::MachineDef;
use crate::scene3d::TestPose as Pose;

use super::harness::*;

/// A CoCo 3 with a ROM pak in its slot: the 3D view has a slot cartridge.
fn with_rom_pak() -> MachineDef {
    let text = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n\
        variant = \"coco3\"\ndisplay = \"rgb\"\n\
        [peripherals.cartridge]\nkind = \"rompak\"\npath = \"a.ccc\"\n";
    toml::from_str(text).unwrap()
}

/// Where the 3D view's window is asked to draw its slot cartridge, once
/// the last frame's callbacks are prepared.
fn rendered_cartridge(harness: &AppHarness, (host, device, queue): &Gpu) -> Vec<Pose> {
    let shapes = harness.output().shapes.clone();
    crate::scene3d::test_prepared_cartridge(host, device, queue, &harness.ctx, shapes)
}

/// A 2K ROM pak image in a scratch directory.
fn rom_pak(dir: &crate::machine_def::tests::TempDir) -> std::path::PathBuf {
    /// A ROM pak's smallest common size.
    const ROM_PAK_LEN: usize = 2048;
    let path = dir.path().join("game.ccc");
    std::fs::write(&path, vec![0x39u8; ROM_PAK_LEN]).unwrap();
    path
}

#[test]
fn the_slot_cartridge_shows_only_while_the_port_holds_a_pak() {
    let mut harness = boot_harness();
    let gpu = open_3d_of(&mut harness, &with_rom_pak());
    assert_eq!(
        rendered_cartridge(&harness, &gpu),
        [Pose::Hidden],
        "booted empty"
    );
    let dir = crate::machine_def::tests::TempDir::new("ui-3d-cartridge-shows");
    harness.state_mut().insert_cartridge(rom_pak(&dir));
    harness.step();
    assert_eq!(rendered_cartridge(&harness, &gpu), [Pose::SEATED]);
    harness.state_mut().eject_cartridge();
    harness.step();
    assert_eq!(rendered_cartridge(&harness, &gpu), [Pose::Hidden]);
}

#[test]
fn a_pak_picked_for_the_empty_slot_starts_sliding_in() {
    let mut harness = boot_harness();
    let gpu = open_3d_of(&mut harness, &with_rom_pak());
    let dir = crate::machine_def::tests::TempDir::new("ui-3d-cartridge-slides");
    harness.state_mut().slide_in_cartridge(rom_pak(&dir));
    harness.step();
    let poses = rendered_cartridge(&harness, &gpu);
    assert!(
        matches!(poses[..], [Pose::Out(out)] if out > 0.0),
        "sliding in from out: {poses:?}"
    );
    assert!(
        harness.state().cart_path.is_none(),
        "inserted only once it is in"
    );
}
