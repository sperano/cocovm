//! The General tab's 3D room-style combo saves `room_style` into
//! `config.toml` and shows the saved pick when the dialog reopens.

use egui_kittest::kittest::Queryable;

use crate::machine_def::tests::TempDir;
use crate::scene3d::{DEFAULT_ROOM_STYLE, RoomStyle};
use crate::*;

use super::harness::*;
use super::manager_settings::settings_harness;
use super::manager_settings_layout_test::scroll_to_end;

/// Open the Settings dialog and scroll to the General tab's 3D view section.
fn open_room_style(harness: &mut ManagerHarness) {
    click(harness, "Settings");
    scroll_to_end(harness);
}

#[test]
fn picking_a_room_style_saves_it_and_reopening_shows_it() {
    let dir = TempDir::new("settings-room-style");
    let path = dir.path().join("config.toml");
    let mut harness = settings_harness(path.clone());

    open_room_style(&mut harness);
    select_combo_at(
        &mut harness,
        DEFAULT_ROOM_STYLE.label(),
        0,
        RoomStyle::SunsetGrid.label(),
    );
    click(&mut harness, "Save");

    let saved = config::load(Some(&path)).expect("saved config");
    assert_eq!(saved.room_style, Some(RoomStyle::SunsetGrid));

    open_room_style(&mut harness);
    assert_eq!(
        harness
            .get_all_by_value(RoomStyle::SunsetGrid.label())
            .count(),
        1,
        "reopening the dialog must show the saved room style"
    );
}

#[test]
fn picking_the_default_room_style_removes_the_key() {
    let dir = TempDir::new("settings-room-style-default");
    let path = dir.path().join("config.toml");
    config::save_file(
        &path,
        &config::FileConfig {
            room_style: Some(RoomStyle::VectorRoom),
            ..config::FileConfig::default()
        },
    )
    .expect("seed room style");
    let mut harness = settings_harness(path.clone());

    open_room_style(&mut harness);
    select_combo_at(
        &mut harness,
        RoomStyle::VectorRoom.label(),
        0,
        DEFAULT_ROOM_STYLE.label(),
    );
    click(&mut harness, "Save");

    let saved = std::fs::read_to_string(&path).expect("saved config");
    assert!(
        !saved.lines().any(|l| l.starts_with("room_style")),
        "the default must not be pinned into the file: {saved}"
    );
}
