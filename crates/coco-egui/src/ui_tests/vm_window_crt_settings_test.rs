//! The Display menu's "CRT Settings…" item: disabled in the flat view,
//! and in 3D it opens the CRT Settings window, whose edits land in the
//! window's `crt_params`. The window disappears when the view goes flat.

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};

use crate::*;

use super::harness::*;

const CRT_SETTINGS: &str = "CRT Settings…";
/// A checkbox of the CRT Settings window.
const SCANLINES: &str = "Scanlines";
const RESET: &str = "Reset to Defaults";

/// Puts the harness's window in 3D. With no GPU host, the view draws only
/// its reason, but it is open, as the manager opens it.
fn open_3d(harness: &mut AppHarness) {
    let def = sample_entry("crt", "CRT").def;
    let ctx = harness.ctx.clone();
    let view = crate::scene3d::View3D::open(&def, None, None, &ctx, egui::ViewportId::ROOT);
    harness.state_mut().view_3d = true;
    harness.state_mut().scene_3d = Some(view);
    harness.step();
}

#[test]
fn crt_settings_is_disabled_in_the_flat_view() {
    let mut harness = boot_harness();
    click(&mut harness, "Display menu");
    assert!(
        harness
            .get_by_label(CRT_SETTINGS)
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn crt_settings_opens_the_window_whose_edits_reach_the_view() {
    let mut harness = boot_harness();
    open_3d(&mut harness);
    click(&mut harness, "Display menu");
    click(&mut harness, CRT_SETTINGS);
    assert!(harness.state().show_crt_settings);
    show_new_window(&mut harness);
    // The checkbox, not the slider it names.
    harness
        .get_by_role_and_label(Role::CheckBox, SCANLINES)
        .hover();
    harness.step();
    harness
        .get_by_role_and_label(Role::CheckBox, SCANLINES)
        .click();
    harness.run_steps(2);
    let mut expected = crate::scene3d::CrtParams::default();
    expected.scanlines.on = false;
    assert_eq!(harness.state().crt_params, expected);

    click(&mut harness, RESET);
    assert_eq!(
        harness.state().crt_params,
        crate::scene3d::CrtParams::default()
    );

    click(&mut harness, "Display menu");
    click(&mut harness, CRT_SETTINGS);
    assert!(!harness.state().show_crt_settings, "the item toggles");
}

#[test]
fn the_window_hides_in_the_flat_view() {
    let mut harness = boot_harness();
    open_3d(&mut harness);
    harness.state_mut().show_crt_settings = true;
    show_new_window(&mut harness);
    assert!(harness.query_by_label(RESET).is_some());
    harness.state_mut().view_3d = false;
    harness.state_mut().scene_3d = None;
    harness.step();
    assert!(harness.query_by_label(RESET).is_none());
}
