//! The 3D launch error dialog: Start on a machine set to launch in 3D whose
//! configuration has no model opens it, and OK closes it with the machine
//! still off. A bulk Start lists every machine it refused in the one dialog.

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
