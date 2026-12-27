//! The camera controls' hint on a ready 3D view: one line along its
//! bottom edge naming what the pointer does to the camera (`orbit.rs`,
//! steered by `view.rs`), until the user first turns, zooms, pans, focuses
//! or resets it, then fading out. A "?" badge in the view's top-right
//! corner keeps the same text as its tooltip, so it can be found again.

use eframe::egui;

/// How long the hint takes to fade out once the camera was first moved.
pub const FADE_SECONDS: f32 = 1.0;
/// The badge that keeps the hint as its tooltip.
pub const BADGE_TEXT: &str = "?";
const HINT_TEXT_SIZE: f32 = 14.0;
const BADGE_TEXT_SIZE: f32 = 13.0;
/// The badge's circle, in points.
const BADGE_RADIUS: f32 = 10.0;
/// Between the view's edges and the hint or the badge, in points.
const MARGIN: f32 = 12.0;
/// Around the hint's text, inside its backdrop, in points.
const PADDING: egui::Vec2 = egui::vec2(10.0, 5.0);
const CORNER_RADIUS: f32 = 6.0;
const TEXT_COLOR: egui::Color32 = egui::Color32::from_gray(220);
/// Translucent, so the scene shows through.
const BACKDROP_COLOR: egui::Color32 = egui::Color32::from_black_alpha(150);
const SEPARATOR: &str = " · ";

/// The hint, the Reset 3D view hotkey spelled `reset_shortcut`.
pub fn hint_text(reset_shortcut: &str) -> String {
    let reset = format!("Double-click the room or press {reset_shortcut} to reset");
    [
        "Drag to rotate",
        "Right-drag to pan",
        "Scroll or pinch to zoom",
        "Double-click the screen to focus",
        &reset,
    ]
    .join(SEPARATOR)
}

/// Whether the hint still shows, and how much of its fade is left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CameraHint {
    /// `None` until the camera first moves; then the seconds of the fade
    /// left.
    fading: Option<f32>,
}

impl CameraHint {
    /// The user moved the camera: the hint starts fading, unless it
    /// already does or is gone.
    pub fn dismiss(&mut self) {
        self.fading.get_or_insert(FADE_SECONDS);
    }

    /// Runs the fade on by `seconds`; whether it still fades.
    pub fn advance(&mut self, seconds: f32) -> bool {
        let Some(left) = &mut self.fading else {
            return false;
        };
        *left = (*left - seconds).max(0.0);
        *left > 0.0
    }

    /// Whether the camera moved since the hint first showed.
    #[cfg(test)]
    pub fn dismissed(&self) -> bool {
        self.fading.is_some()
    }

    /// How opaque the hint is drawn: 1 until dismissed, down to 0 once
    /// the fade ends.
    pub fn opacity(&self) -> f32 {
        self.fading.map_or(1.0, |left| left / FADE_SECONDS)
    }

    /// Draws the hint over `rect`, the Reset 3D view hotkey spelled
    /// `reset_shortcut`, while it has not faded out, and the badge
    /// carrying it as its tooltip; runs the fade on by this frame's time,
    /// asking for the next frame while it fades.
    pub fn show(&mut self, ui: &egui::Ui, rect: egui::Rect, reset_shortcut: &str) {
        let text = hint_text(reset_shortcut);
        if self.advance(ui.input(|input| input.stable_dt)) {
            ui.ctx().request_repaint();
        }
        let opacity = self.opacity();
        if opacity > 0.0 {
            paint_hint(ui, rect, &text, opacity);
        }
        badge(ui, rect, &text);
    }
}

/// `text` centered along the bottom of `rect`, wrapped to its width, on
/// a backdrop, both at `opacity`.
fn paint_hint(ui: &egui::Ui, rect: egui::Rect, text: &str, opacity: f32) {
    let painter = ui.painter();
    let wrap = (rect.width() - 2.0 * (MARGIN + PADDING.x)).max(0.0);
    let font = egui::FontId::proportional(HINT_TEXT_SIZE);
    let galley = painter.layout(
        text.to_string(),
        font,
        TEXT_COLOR.gamma_multiply(opacity),
        wrap,
    );
    let size = galley.size() + 2.0 * PADDING;
    let backdrop = egui::Rect::from_min_size(
        egui::pos2(
            rect.center().x - size.x / 2.0,
            rect.bottom() - MARGIN - size.y,
        ),
        size,
    );
    painter.rect_filled(
        backdrop,
        CORNER_RADIUS,
        BACKDROP_COLOR.gamma_multiply(opacity),
    );
    painter.galley(backdrop.min + PADDING, galley, TEXT_COLOR);
}

/// The "?" badge in `rect`'s top-right corner, `text` its tooltip. It
/// only senses hover, so a drag that starts on it still turns the camera.
fn badge(ui: &egui::Ui, rect: egui::Rect, text: &str) {
    let center = egui::pos2(
        rect.right() - MARGIN - BADGE_RADIUS,
        rect.top() + MARGIN + BADGE_RADIUS,
    );
    let area = egui::Rect::from_center_size(center, egui::Vec2::splat(2.0 * BADGE_RADIUS));
    let response = ui.interact(
        area,
        ui.scope_id().with("camera_hint"),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    painter.circle_filled(center, BADGE_RADIUS, BACKDROP_COLOR);
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        BADGE_TEXT,
        egui::FontId::proportional(BADGE_TEXT_SIZE),
        TEXT_COLOR,
    );
    response.on_hover_text(text);
}

#[cfg(test)]
#[path = "hints_test.rs"]
mod tests;
