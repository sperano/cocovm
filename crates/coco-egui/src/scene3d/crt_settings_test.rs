//! The CRT Settings window: each effect's checkbox turns it off and
//! disables its slider, Reset brings back the defaults, and a closed
//! window draws nothing.

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::*;
use crate::scene3d::crt::DEFAULT_PERSISTENCE;

/// The window drawn over `params`, open while the flag is set.
fn harness(params: CrtParams, open: bool) -> Harness<'static, (CrtParams, bool)> {
    let mut harness = Harness::new_ui_state(
        |ui, (params, open): &mut (CrtParams, bool)| window(ui.ctx(), open, params),
        (params, open),
    );
    harness.run_steps(2);
    harness
}

/// Whether each strength slider is enabled, in the window's order
/// (each named by its effect's checkbox).
fn sliders_enabled(harness: &Harness<'static, (CrtParams, bool)>) -> Vec<bool> {
    harness
        .query_all_by_role(Role::Slider)
        .map(|slider| !slider.accesskit_node().is_disabled())
        .collect()
}

#[test]
fn every_effect_has_a_checked_box_and_a_live_slider_by_default() {
    let harness = harness(CrtParams::default(), true);
    for label in [
        BARREL_LABEL,
        SCANLINES_LABEL,
        GRILLE_LABEL,
        PERSISTENCE_LABEL,
        BLOOM_LABEL,
        REFLECTION_LABEL,
    ] {
        let checkbox = harness.get_by_role_and_label(Role::CheckBox, label);
        assert_eq!(
            checkbox.accesskit_node().toggled(),
            Some(eframe::egui::accesskit::Toggled::True),
            "{label}"
        );
    }
    assert_eq!(sliders_enabled(&harness), [true; 6]);
    let slider = harness.get_by_role_and_label(Role::Slider, PERSISTENCE_LABEL);
    let persistence = f64::from(DEFAULT_PERSISTENCE);
    let value = slider.accesskit_node().numeric_value().expect("a value");
    assert!((value - persistence).abs() < 1e-6, "{value}");
}

#[test]
fn unticking_an_effect_turns_it_off_and_disables_its_slider() {
    let mut harness = harness(CrtParams::default(), true);
    harness
        .get_by_role_and_label(Role::CheckBox, SCANLINES_LABEL)
        .click();
    harness.run_steps(2);
    let (params, _) = harness.state();
    let expected = CrtParams {
        scanlines: Effect {
            on: false,
            ..CrtParams::default().scanlines
        },
        ..CrtParams::default()
    };
    assert_eq!(*params, expected);
    assert_eq!(
        sliders_enabled(&harness),
        [true, false, true, true, true, true]
    );
}

#[test]
fn reset_brings_back_the_defaults() {
    let mut edited = CrtParams {
        barrel: Effect {
            on: false,
            strength: 0.9,
        },
        ..CrtParams::default()
    };
    edited.persistence.strength = PERSISTENCE_MAX;
    let mut harness = harness(edited, true);
    harness.get_by_label(RESET_LABEL).click();
    harness.run_steps(2);
    assert_eq!(harness.state().0, CrtParams::default());
}

#[test]
fn a_closed_window_draws_nothing() {
    let harness = harness(CrtParams::default(), false);
    assert!(harness.query_by_label(RESET_LABEL).is_none());
}
