//! A VM window's 3D view on the UI side: opened when the window switches
//! to 3D, it starts decoding the scene's models and registers the window
//! with the [`GpuHost`]; dropping it (the window closes or goes flat)
//! frees the window's GPU resources. Each frame, [`View3D::show`] fills
//! the display area with the scene, the machine's picture on the display
//! glass, and writes what it waits for, or why nothing is drawn, over it.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu;

use super::RoomStyle;
use super::callback::{GpuHost, WindowGuard};
use super::model_loader::{SceneModels, model_path};
use super::screen::ScreenFrame;
use super::window::{SharedStatus, Status};
use crate::machine_def::MachineDef;

/// Shown while the models decode.
pub const LOADING_TEXT: &str = "Loading 3D models…";
/// Shown when the app runs without the wgpu renderer.
pub const NO_WGPU_TEXT: &str = "The 3D view needs the wgpu renderer.";
/// Shown when the 3D model directory is unknown.
pub const NO_ASSETS_TEXT: &str = "The 3D models are not installed.";
const STATUS_TEXT_SIZE: f32 = 16.0;
const STATUS_COLOR: egui::Color32 = egui::Color32::from_gray(200);
const ERROR_COLOR: egui::Color32 = egui::Color32::from_rgb(230, 110, 100);

/// The machine's picture: the flat view's texture (`coco-fb`), the part
/// of it the flat view shows and the options its image was last set with.
#[derive(Clone, Copy)]
pub struct ScreenImage<'a> {
    pub texture: &'a egui::TextureHandle,
    pub uv: egui::Rect,
    pub options: egui::TextureOptions,
}

pub struct View3D {
    /// `None` when nothing can be drawn; `status` says why.
    window: Option<WindowGuard>,
    status: SharedStatus,
}

impl View3D {
    /// Opens the 3D view of `def` with the models under `assets_root`.
    /// Decoding repaints `viewport` (the VM window) when it finishes, and
    /// the renderer again when it changes the status, so the text the
    /// previous frame drew does not stay up.
    pub fn open(
        def: &MachineDef,
        assets_root: Option<&Path>,
        host: Option<&GpuHost>,
        ctx: &egui::Context,
        viewport: egui::ViewportId,
    ) -> Self {
        let status = Arc::new(Mutex::new(Status::Loading));
        let failed = |message: String| View3D {
            window: None,
            status: Arc::new(Mutex::new(Status::Failed(message))),
        };
        let Some(host) = host else {
            return failed(NO_WGPU_TEXT.to_string());
        };
        let Some(root) = assets_root else {
            return failed(NO_ASSETS_TEXT.to_string());
        };
        let spec = match super::compose(def) {
            Ok(spec) => spec,
            Err(unsupported) => return failed(unsupported.to_string()),
        };
        let requests = spec
            .devices
            .iter()
            .map(|device| (device.asset, model_path(root, device.asset)))
            .collect();
        let repaint = {
            let ctx = ctx.clone();
            move || ctx.request_repaint_of(viewport)
        };
        let models = SceneModels::spawn(requests, repaint.clone());
        View3D {
            window: Some(host.open(spec, models, status.clone(), Box::new(repaint))),
            status,
        }
    }

    /// Fills the rest of `ui` with the scene in `room`, `screen` on the
    /// display glass (black for `None`: no frame uploaded yet); returns the
    /// area it took. While the renderer has yet to upload the image last set on
    /// `screen` (it is new, resized or set with other options), it asks
    /// for another frame.
    pub fn show(
        &self,
        ui: &mut egui::Ui,
        room: RoomStyle,
        screen: Option<ScreenImage<'_>>,
    ) -> egui::Rect {
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, egui::Sense::hover());
        if let Some(window) = &self.window {
            let frame = screen.and_then(|image| window.screen_frame(image.texture.id(), image.uv));
            if let Some(image) = screen
                && ScreenFrame::is_stale(frame.as_ref(), image.texture.size(), image.options)
            {
                ui.ctx().request_repaint();
            }
            let callback = window.callback(rect, room, frame);
            ui.painter()
                .add(egui_wgpu::Callback::new_paint_callback(rect, callback));
        }
        let status = self.status().clone();
        let (text, color) = match &status {
            Status::Ready => return rect,
            Status::Loading => (LOADING_TEXT, STATUS_COLOR),
            Status::Failed(message) => (message.as_str(), ERROR_COLOR),
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(STATUS_TEXT_SIZE),
            color,
        );
        rect
    }

    /// What the view waits for, or why it draws nothing.
    pub fn status(&self) -> std::sync::MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
