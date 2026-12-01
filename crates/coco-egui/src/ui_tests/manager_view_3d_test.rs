//! The 3D launch error dialog: Start on a machine set to launch in 3D whose
//! configuration has no model opens it, and OK closes it with the machine
//! still off. A bulk Start lists every machine it refused in the one dialog.
//! A running machine's switch to 3D that the check refuses opens the dialog
//! too, with the machine still running flat.

use egui_kittest::kittest::Queryable;

use crate::*;

use super::harness::*;

#[test]
fn starting_an_unsupported_3d_machine_shows_the_error_dialog() {
    let mut entry = sample_entry("composite-3d", "Composite 3D");
    entry.def.hardware.display = Some(machine_def::DisplayDTO::Composite);
    entry.def.ui.view_3d = true;
    let mut harness = manager_harness(None, vec![entry]);

    click(&mut harness, "Composite 3D");
    click(&mut harness, "Start");

    assert!(harness.state().entries[0].vm.is_none());
    assert!(label_exists(&harness, "Cannot launch in 3D"));
    assert!(label_exists(
        &harness,
        "\"Composite 3D\" is set to launch in the 3D view, which cannot show it yet."
    ));
    assert!(label_exists(
        &harness,
        "the 3D view has no model for: composite monitor"
    ));
    assert!(label_exists(
        &harness,
        "Turn off \"3D view\" on the Display tab to launch it in the flat view."
    ));

    click(&mut harness, "OK");

    assert!(harness.state().view_3d_errors.is_empty());
    assert!(harness.state().entries[0].vm.is_none());
    assert!(label_exists(
        &harness,
        "Cannot launch in 3D: the 3D view has no model for: composite monitor"
    ));
}

/// A bulk Start over two refused 3D machines names both, each with its
/// own error, in the one dialog.
#[test]
fn a_bulk_start_dialog_names_every_refused_machine() {
    let mut composite = sample_entry("composite-3d", "Composite 3D");
    composite.def.hardware.display = Some(machine_def::DisplayDTO::Composite);
    composite.def.ui.view_3d = true;
    let mut rgb = sample_entry("rgb-3d", "RGB 3D");
    rgb.def.ui.view_3d = true;
    let mut harness = manager_harness(None, vec![composite, rgb]);

    click(&mut harness, "Composite 3D");
    click_modifiers(&mut harness, "RGB 3D", egui::Modifiers::COMMAND);
    click(&mut harness, "Start");

    assert!(label_exists(
        &harness,
        "\"Composite 3D\" is set to launch in the 3D view, which cannot show it yet."
    ));
    assert!(label_exists(
        &harness,
        "the 3D view has no model for: composite monitor"
    ));
    assert!(label_exists(
        &harness,
        "\"RGB 3D\" is set to launch in the 3D view, which cannot show it yet."
    ));
    assert!(label_exists(
        &harness,
        "the 3D assets are not installed: trs80-coco3, tandy-cm8 \
         (no asset directory; set COCOVM_3D_ASSETS_DIR)"
    ));
}

/// The VM window's Display menu is unreachable under kittest (headless VM
/// viewports render chrome-less), so this drives `pending_view_3d` directly.
#[test]
fn a_refused_switch_to_3d_shows_the_switch_dialog() {
    let mut entry = sample_entry("composite-3d", "Composite 3D");
    entry.def.hardware.display = Some(machine_def::DisplayDTO::Composite);
    let mut harness = manager_harness(None, vec![entry]);
    click(&mut harness, "Composite 3D");
    click(&mut harness, "Start");

    harness.state_mut().entries[0]
        .vm
        .as_mut()
        .unwrap()
        .pending_view_3d = Some(true);
    // The first frame records the refusal after the dialog's turn to draw;
    // the modal reaches the accessibility tree two frames later.
    harness.step();
    harness.step();
    harness.step();

    let entry = &harness.state().entries[0];
    assert!(entry.vm.as_ref().is_some_and(|vm| vm.is_running()));
    assert!(!entry.def.ui.view_3d);
    assert_eq!(entry.vm.as_ref().unwrap().pending_view_3d, None);
    assert!(label_exists(&harness, "Cannot switch to 3D"));
    assert!(harness.query_by_label("Cannot launch in 3D").is_none());
    assert!(label_exists(
        &harness,
        "\"Composite 3D\" stays in the flat view: the 3D view cannot show it yet."
    ));
    assert!(label_exists(
        &harness,
        "the 3D view has no model for: composite monitor"
    ));
    assert!(
        harness
            .query_by_label(
                "Turn off \"3D view\" on the Display tab to launch it in the flat view."
            )
            .is_none()
    );
}

/// The window's Display-menu checkbox (`vm.view_3d`) follows the saved
/// definition: on after a passing switch to 3D, off after the switch back.
#[test]
fn the_window_checkbox_follows_a_switch() {
    let assets = machine_def::tests::TempDir::new("ui-switch-assets");
    for asset in [scene3d::Asset::CoCo3, scene3d::Asset::CM8] {
        let dir = assets.path().join(asset.id());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.glb"), b"glTF").unwrap();
    }
    let mut harness = manager_harness(None, vec![sample_entry("rgb-3d", "RGB 3D")]);
    harness.state_mut().assets_3d_dir = Some(assets.path().to_path_buf());
    click(&mut harness, "RGB 3D");
    click(&mut harness, "Start");

    for on in [true, false] {
        harness.state_mut().entries[0]
            .vm
            .as_mut()
            .unwrap()
            .pending_view_3d = Some(on);
        // The first frame runs the switch after the mirror; the second
        // mirrors the saved definition into the window.
        harness.step();
        harness.step();

        let entry = &harness.state().entries[0];
        assert_eq!(entry.def.ui.view_3d, on);
        assert_eq!(entry.vm.as_ref().unwrap().view_3d, on);
    }
}

/// A switch to 3D opens the window's scene view, its GPU resources in the
/// renderer; the switch back drops them, and so does closing the window.
#[test]
fn the_scene_view_lives_while_the_window_is_in_3d() {
    let assets = machine_def::tests::TempDir::new("ui-scene-assets");
    for asset in [scene3d::Asset::CoCo3, scene3d::Asset::CM8] {
        let dir = assets.path().join(asset.id());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.glb"), b"glTF").unwrap();
    }
    let (host, _device, _queue) = scene3d::test_host();
    let mut harness = manager_harness(None, vec![sample_entry("rgb-3d", "RGB 3D")]);
    harness.state_mut().assets_3d_dir = Some(assets.path().to_path_buf());
    harness.state_mut().gpu_3d = Some(host.clone());
    click(&mut harness, "RGB 3D");
    click(&mut harness, "Start");
    let scene_open = |harness: &ManagerHarness| {
        harness.state().entries[0]
            .vm
            .as_ref()
            .is_some_and(|vm| vm.scene_3d.is_some())
    };
    assert!(!scene_open(&harness));

    for on in [true, false, true] {
        harness.state_mut().entries[0]
            .vm
            .as_mut()
            .unwrap()
            .pending_view_3d = Some(on);
        // The switch, then the frame that mirrors it into the window.
        harness.step();
        harness.step();
        assert_eq!(scene_open(&harness), on);
        assert_eq!(host.open_windows(), usize::from(on));
    }

    harness.state_mut().close_vm_window(0);
    assert_eq!(host.open_windows(), 0);
}
