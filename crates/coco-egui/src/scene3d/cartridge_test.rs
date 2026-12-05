use std::path::PathBuf;

use super::*;

const HALF: f32 = SLIDE_SECONDS / 2.0;

fn rom() -> PathBuf {
    PathBuf::from("game.ccc")
}

#[test]
fn between_slides_the_port_decides_the_pose() {
    let slide = Slide::default();
    assert_eq!(slide.pose(PortState::ROMPak), Pose::SEATED);
    assert_eq!(slide.pose(PortState::Empty), Pose::Hidden);
    assert_eq!(slide.pose(PortState::Other), Pose::Hidden);
}

#[test]
fn clicking_a_seated_pak_slides_it_out_then_ejects() {
    let mut slide = Slide::default();
    assert_eq!(slide.click(PortState::ROMPak), None);
    assert!(slide.moving());
    assert_eq!(slide.advance(HALF), None);
    // Smoothstep is half way at half time.
    assert_eq!(slide.pose(PortState::ROMPak), Pose::Out(0.5));
    assert_eq!(slide.advance(HALF), Some(Action::EjectCartridge));
    assert!(!slide.moving());
    // The frame the eject is applied after still draws it gone…
    assert_eq!(slide.pose(PortState::ROMPak), Pose::Hidden);
    // …and the next one reads the emptied port.
    assert_eq!(slide.advance(HALF), None);
    assert_eq!(slide.pose(PortState::Empty), Pose::Hidden);
}

#[test]
fn a_refused_eject_shows_the_pak_seated_again() {
    let mut slide = Slide::default();
    slide.click(PortState::ROMPak);
    slide.advance(SLIDE_SECONDS);
    slide.advance(0.0);
    assert_eq!(slide.pose(PortState::ROMPak), Pose::SEATED);
}

#[test]
fn clicking_the_empty_slot_asks_for_a_cartridge() {
    let mut slide = Slide::default();
    assert_eq!(slide.click(PortState::Empty), Some(Action::PickCartridge));
    assert!(!slide.moving());
}

#[test]
fn a_picked_pak_slides_in_then_is_inserted() {
    let mut slide = Slide::default();
    assert!(slide.insert(rom(), PortState::Empty));
    assert_eq!(slide.pose(PortState::Empty), Pose::Out(1.0));
    assert_eq!(slide.advance(HALF), None);
    assert_eq!(slide.pose(PortState::Empty), Pose::Out(0.5));
    assert_eq!(slide.advance(HALF), Some(Action::InsertCartridge(rom())));
    assert_eq!(slide.pose(PortState::Empty), Pose::SEATED);
    slide.advance(0.0);
    assert_eq!(slide.pose(PortState::ROMPak), Pose::SEATED);
}

#[test]
fn an_insert_the_machine_refused_leaves_the_slot_empty() {
    let mut slide = Slide::default();
    slide.insert(rom(), PortState::Empty);
    slide.advance(SLIDE_SECONDS);
    slide.advance(0.0);
    assert_eq!(slide.pose(PortState::Empty), Pose::Hidden);
}

#[test]
fn an_insert_needs_an_empty_still_slot() {
    let mut slide = Slide::default();
    assert!(!slide.insert(rom(), PortState::ROMPak));
    assert!(!slide.insert(rom(), PortState::Other));
    assert!(!slide.moving());
    slide.click(PortState::ROMPak);
    assert!(!slide.insert(rom(), PortState::Empty));
    assert_eq!(slide.advance(SLIDE_SECONDS), Some(Action::EjectCartridge));
}

#[test]
fn a_sliding_cartridge_takes_no_click() {
    let mut slide = Slide::default();
    slide.insert(rom(), PortState::Empty);
    assert!(!slide.clickable(PortState::Empty));
    assert_eq!(slide.click(PortState::Empty), None);
    assert_eq!(slide.advance(HALF), None);
}

#[test]
fn another_pak_in_the_port_takes_no_click() {
    let mut slide = Slide::default();
    assert!(!slide.clickable(PortState::Other));
    assert_eq!(slide.click(PortState::Other), None);
    assert!(!slide.moving());
}

#[test]
fn a_negative_step_does_not_wind_the_slide_back() {
    let mut slide = Slide::default();
    slide.click(PortState::ROMPak);
    slide.advance(HALF);
    slide.advance(-1.0);
    assert_eq!(slide.pose(PortState::ROMPak), Pose::Out(0.5));
}
