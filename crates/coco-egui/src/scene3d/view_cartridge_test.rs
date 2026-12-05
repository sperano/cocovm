//! The ROM pak in the computer's slot under the pointer: sliding out
//! before the eject, asking for a pak at the empty slot, sliding a picked
//! one in, and staying inert when the slot cannot act.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use glam::Vec3;

use super::input_tests::{CORNER, MIDDLE, Pointer};
use super::tests::coco3;
use crate::machine_def::MachineDef;
use crate::scene3d::Asset;
use crate::scene3d::cartridge::{PortState, Pose, SLIDE_SECONDS};
use crate::scene3d::interact::Action;
use crate::scene3d::orbit::SceneGeometry;
use crate::scene3d::pick::{Part, PickScene};
use crate::scene3d::test_scene::{key_wall, modeled_draws};

/// A frame past the end of a slide.
const PAST_A_SLIDE: f64 = SLIDE_SECONDS as f64 * 1.5;

/// A CoCo 3 with a ROM pak in its slot: the slot cartridge.
fn with_rom_pak() -> MachineDef {
    let text = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n\
        variant = \"coco3\"\ndisplay = \"rgb\"\n\
        [peripherals.cartridge]\nkind = \"rompak\"\npath = \"a.ccc\"\n";
    toml::from_str(text).unwrap()
}

/// A wall across the middle of the window that is the cartridge.
fn cartridge_wall() -> SceneGeometry {
    let model = key_wall((0, 0));
    let mut pick = PickScene::build(&[&model], &modeled_draws(&model));
    pick.assign(Part::Cartridge, &[0]);
    SceneGeometry {
        bounds: Some((Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0))),
        screen: None,
        pick: Some(Arc::new(pick)),
        transport: None,
    }
}

/// A pointer on [`cartridge_wall`] of [`with_rom_pak`], the port holding
/// `port`.
fn pointer(port: PortState) -> Pointer {
    let mut pointer = Pointer::opened(&with_rom_pak(), cartridge_wall());
    pointer.machine.port = port;
    // egui hit-tests against the widgets of the frame before.
    pointer.frame(Vec::new());
    pointer
}

fn pose(pointer: &Pointer) -> Pose {
    let port = pointer.machine.port;
    pointer
        .view
        .slide
        .as_ref()
        .expect("a slot cartridge")
        .pose(port)
}

fn rom() -> PathBuf {
    PathBuf::from("game.ccc")
}

#[test]
fn clicking_the_seated_pak_slides_it_out_then_ejects_it() {
    let mut pointer = pointer(PortState::ROMPak);
    pointer.moved(MIDDLE.0, MIDDLE.1);
    assert_eq!(pointer.view.highlight(), Some(Part::Cartridge));
    let pressed = pointer.button(MIDDLE.0, MIDDLE.1, true);
    assert!(pressed.actions.is_empty(), "no eject before it is out");
    let released = pointer.button(MIDDLE.0, MIDDLE.1, false);
    assert!(released.actions.is_empty());
    assert!(released.repaint, "the slide asks for its frames");
    assert!(matches!(pose(&pointer), Pose::Out(out) if out > 0.0 && out < 1.0));
    let out = pointer.frame_after(PAST_A_SLIDE, Vec::new());
    assert_eq!(out.actions, [Action::EjectCartridge]);
    assert_eq!(pose(&pointer), Pose::Hidden);
}

#[test]
fn clicking_the_empty_slot_asks_for_a_pak_that_then_slides_in() {
    let mut pointer = pointer(PortState::Empty);
    pointer.moved(MIDDLE.0, MIDDLE.1);
    let pressed = pointer.button(MIDDLE.0, MIDDLE.1, true);
    assert_eq!(pressed.actions, [Action::PickCartridge]);
    pointer.button(MIDDLE.0, MIDDLE.1, false);
    assert_eq!(pose(&pointer), Pose::Hidden, "nothing picked yet");
    assert!(pointer.view.insert_cartridge(rom(), PortState::Empty));
    assert_eq!(pose(&pointer), Pose::Out(1.0));
    let sliding = pointer.frame(Vec::new());
    assert!(sliding.actions.is_empty());
    let seated = pointer.frame_after(PAST_A_SLIDE, Vec::new());
    assert_eq!(seated.actions, [Action::InsertCartridge(rom())]);
    assert_eq!(pose(&pointer), Pose::SEATED);
}

#[test]
fn a_sliding_cartridge_is_neither_lit_nor_clicked() {
    let mut pointer = pointer(PortState::ROMPak);
    pointer.moved(MIDDLE.0, MIDDLE.1);
    pointer.button(MIDDLE.0, MIDDLE.1, true);
    pointer.button(MIDDLE.0, MIDDLE.1, false);
    let hovered = pointer.moved(MIDDLE.0 + 1.0, MIDDLE.1);
    assert_eq!(pointer.view.hovered(), None);
    assert_eq!(hovered.cursor, egui::CursorIcon::Default);
    assert!(
        pointer
            .button(MIDDLE.0 + 1.0, MIDDLE.1, true)
            .actions
            .is_empty()
    );
    assert!(!pointer.view.insert_cartridge(rom(), PortState::Empty));
}

#[test]
fn another_pak_in_the_port_leaves_the_slot_inert() {
    let mut pointer = pointer(PortState::Other);
    let hovered = pointer.moved(MIDDLE.0, MIDDLE.1);
    assert_eq!(pointer.view.hovered(), None);
    assert_eq!(hovered.cursor, egui::CursorIcon::Default);
    assert!(pointer.button(MIDDLE.0, MIDDLE.1, true).actions.is_empty());
    assert!(pointer.button(MIDDLE.0, MIDDLE.1, false).actions.is_empty());
    assert_eq!(pose(&pointer), Pose::Hidden);
    assert!(!pointer.view.insert_cartridge(rom(), PortState::Other));
}

#[test]
fn a_press_on_the_cartridge_then_dragged_off_turns_nothing() {
    let mut pointer = pointer(PortState::Empty);
    pointer.moved(MIDDLE.0, MIDDLE.1);
    pointer.button(MIDDLE.0, MIDDLE.1, true);
    pointer.moved(CORNER.0, CORNER.1);
    let orbit = pointer.view.controls().orbit();
    assert_eq!(orbit, crate::scene3d::orbit::Orbit::default());
    let released = pointer.button(CORNER.0, CORNER.1, false);
    assert!(released.actions.is_empty(), "the release does nothing");
}

#[test]
fn without_a_slot_cartridge_the_cartridge_part_is_inert() {
    // No pak configured, and no cartridge model to spare.
    let mut pointer = Pointer::opened(&coco3(), cartridge_wall());
    pointer.machine.port = PortState::Empty;
    pointer.frame(Vec::new());
    pointer.moved(MIDDLE.0, MIDDLE.1);
    assert_eq!(pointer.view.hovered(), None);
    assert!(pointer.button(MIDDLE.0, MIDDLE.1, true).actions.is_empty());
    assert!(pointer.view.slide.is_none());
    assert!(!pointer.view.insert_cartridge(rom(), PortState::Empty));
}

#[test]
fn a_rom_pak_in_a_multipak_has_no_slide() {
    let text = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n\
        variant = \"coco3\"\ndisplay = \"rgb\"\n[peripherals.cartridge]\nkind = \"mpi\"\n\
        slots = [{ kind = \"rompak\", path = \"a\" }, { kind = \"empty\" }, \
        { kind = \"empty\" }, { kind = \"empty\" }]\n";
    let def: MachineDef = toml::from_str(text).unwrap();
    let pointer = Pointer::opened(&def, cartridge_wall());
    assert!(pointer.view.slide.is_none());
}

/// With the cartridge model installed, a CoCo 3 with a free slot gets the
/// pak hidden, ready to slide in, and its empty slot asks for one.
#[test]
fn an_installed_cartridge_model_spares_a_hidden_pak_for_the_free_slot() {
    let root = crate::machine_def::tests::TempDir::new("view-spare-cartridge");
    let dir = root.path().join(Asset::PredatorCartridge.id());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cartridge.glb"), b"glTF").unwrap();
    let mut pointer = Pointer::opened_in(&coco3(), cartridge_wall(), root.path());
    pointer.machine.port = PortState::Empty;
    pointer.frame(Vec::new());
    assert_eq!(pose(&pointer), Pose::Hidden);
    pointer.moved(MIDDLE.0, MIDDLE.1);
    let pressed = pointer.button(MIDDLE.0, MIDDLE.1, true);
    assert_eq!(pressed.actions, [Action::PickCartridge]);
}
