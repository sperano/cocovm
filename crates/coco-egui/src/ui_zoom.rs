//! The whole UI keeps the system's scale: pinching and Ctrl/Cmd+scroll
//! zoom the 3D view's camera (`scene3d::orbit`), never the UI.
//!
//! In egui 0.37 the one input path that changes `Context::zoom_factor`
//! (and with it `pixels_per_point`) is `gui_zoom::zoom_with_keyboard`,
//! run at the end of every pass while `Options::zoom_with_keyboard` is
//! on: Cmd+Plus, Cmd+Equals, Cmd+Minus and Cmd+0. A pinch
//! (`Event::Zoom`) and Ctrl/Cmd+scroll only feed `InputState::zoom_delta`
//! for the widgets to read, and eframe's native runner leaves the zoom
//! factor alone.

use eframe::egui;

/// Turns egui's built-in UI zoom off on `ctx`; called once at startup.
pub(crate) fn keep_ui_scale(ctx: &egui::Context) {
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
}

#[cfg(test)]
#[path = "ui_zoom_test.rs"]
mod tests;
