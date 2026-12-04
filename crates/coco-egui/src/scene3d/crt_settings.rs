//! The CRT Settings window (Display → CRT Settings…): a toggle and a
//! strength slider per CRT effect ([`CrtParams`]), edited live, and a
//! button back to the subtle defaults. The VM window keeps the
//! parameters and hands them to its 3D view every frame, so a change
//! shows on the glass at the next paint.

use eframe::egui;

use super::crt::{CrtParams, Effect, PERSISTENCE_MAX, STRENGTH_MAX};

/// The window's title.
pub const TITLE: &str = "CRT Settings";
/// The button that puts every effect back to [`CrtParams::default`].
pub const RESET_LABEL: &str = "Reset to Defaults";
pub const BARREL_LABEL: &str = "Barrel distortion";
pub const SCANLINES_LABEL: &str = "Scanlines";
pub const GRILLE_LABEL: &str = "Aperture grille";
pub const PERSISTENCE_LABEL: &str = "Phosphor persistence";
pub const BLOOM_LABEL: &str = "Bloom";
pub const REFLECTION_LABEL: &str = "Glass reflection";

/// Shows the window while `open` is set (its close button clears it),
/// editing `params` in place.
pub fn window(ctx: &egui::Context, open: &mut bool, params: &mut CrtParams) {
    egui::Window::new(crate::window_title(ctx, TITLE))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| controls(ui, params));
}

/// One row per effect, then the reset button.
fn controls(ui: &mut egui::Ui, params: &mut CrtParams) {
    egui::Grid::new("crt_settings")
        .num_columns(2)
        .show(ui, |ui| {
            for (effect, label, max) in rows(params) {
                effect_row(ui, effect, label, max);
            }
        });
    if ui.button(RESET_LABEL).clicked() {
        *params = CrtParams::default();
    }
}

/// Every effect of `params`, its label and its largest strength, in the
/// order the window lists them.
fn rows(params: &mut CrtParams) -> [(&mut Effect, &'static str, f32); 6] {
    let CrtParams {
        barrel,
        scanlines,
        grille,
        persistence,
        bloom,
        reflection,
    } = params;
    [
        (barrel, BARREL_LABEL, STRENGTH_MAX),
        (scanlines, SCANLINES_LABEL, STRENGTH_MAX),
        (grille, GRILLE_LABEL, STRENGTH_MAX),
        (persistence, PERSISTENCE_LABEL, PERSISTENCE_MAX),
        (bloom, BLOOM_LABEL, STRENGTH_MAX),
        (reflection, REFLECTION_LABEL, STRENGTH_MAX),
    ]
}

/// The effect's toggle, then its strength, disabled while it is off and
/// named by the toggle for screen readers.
fn effect_row(ui: &mut egui::Ui, effect: &mut Effect, label: &str, max: f32) {
    let toggle = ui.checkbox(&mut effect.on, label);
    ui.add_enabled(
        effect.on,
        egui::Slider::new(&mut effect.strength, 0.0..=max),
    )
    .labelled_by(toggle.id);
    ui.end_row();
}

#[cfg(test)]
#[path = "crt_settings_test.rs"]
mod tests;
