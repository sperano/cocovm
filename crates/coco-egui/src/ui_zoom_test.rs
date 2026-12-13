//! egui's UI zoom shortcuts stay off.

use eframe::egui;

use super::keep_ui_scale;

/// The display's scale the tests run at: anything but 1, so a zoom
/// factor and the native scale cannot be told apart by accident.
const NATIVE_PIXELS_PER_POINT: f32 = 2.0;

/// One pass of `ctx` with `events`; the scale it ends at.
fn pass(ctx: &egui::Context, events: Vec<egui::Event>) -> f32 {
    let mut input = egui::RawInput {
        events,
        ..Default::default()
    };
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(NATIVE_PIXELS_PER_POINT);
    ctx.run_ui(input, |_| {}).drop_without_applying_deltas();
    ctx.pixels_per_point()
}

/// A press and release of `key` with Cmd (Ctrl off macOS) held.
fn command(key: egui::Key) -> Vec<egui::Event> {
    [true, false]
        .into_iter()
        .map(|pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        })
        .collect()
}

const ZOOM_KEYS: [egui::Key; 4] = [
    egui::Key::Plus,
    egui::Key::Equals,
    egui::Key::Minus,
    egui::Key::Num0,
];

#[test]
fn egui_zooms_the_ui_on_cmd_plus_unless_told_not_to() {
    // The control: the key events below do reach egui's shortcut.
    let ctx = egui::Context::default();
    pass(&ctx, Vec::new());
    pass(&ctx, Vec::new());
    assert_eq!(
        pass(&ctx, command(egui::Key::Plus)),
        NATIVE_PIXELS_PER_POINT
    );
    assert_ne!(pass(&ctx, Vec::new()), NATIVE_PIXELS_PER_POINT);
}

#[test]
fn cmd_plus_minus_and_zero_leave_the_ui_scale_alone() {
    let ctx = egui::Context::default();
    keep_ui_scale(&ctx);
    pass(&ctx, Vec::new());
    for key in ZOOM_KEYS {
        pass(&ctx, command(key));
        assert_eq!(pass(&ctx, Vec::new()), NATIVE_PIXELS_PER_POINT, "{key:?}");
        assert_eq!(ctx.zoom_factor(), 1.0, "{key:?}");
    }
}
