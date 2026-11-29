//! One headless egui pass for unit tests that drive a bare `egui::Context`.

use crate::egui;

/// [`egui::Context::run_pass`], dropping the texture deltas: egui
/// debug-asserts that a dropped [`egui::FullOutput`] has none left.
pub(crate) fn run_pass(
    ctx: &egui::Context,
    input: egui::RawInput,
    run: impl FnMut(&egui::Context),
) -> egui::FullOutput {
    discard_textures(ctx.run_pass(input, run))
}

/// [`egui::Context::run_ui`], dropping the texture deltas like [`run_pass`].
pub(crate) fn run_ui(
    ctx: &egui::Context,
    input: egui::RawInput,
    run: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    discard_textures(ctx.run_ui(input, run))
}

/// Runs the passes a fresh context needs before its repaint delay reflects
/// only the code under test: egui's first pass sends a theme command, which
/// requests two immediate repaints.
pub(crate) fn settle(ctx: &egui::Context) {
    const SETTLING_PASSES: usize = 2;
    for _ in 0..SETTLING_PASSES {
        run_pass(ctx, egui::RawInput::default(), |_| {});
    }
}

fn discard_textures(mut output: egui::FullOutput) -> egui::FullOutput {
    output.textures_delta.clear();
    output
}
