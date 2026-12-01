//! A VM window's 3D view on the UI side: opened when the window switches
//! to 3D, it starts decoding the scene's models and registers the window
//! with the [`GpuHost`]; dropping it (the window closes or goes flat)
//! frees the window's GPU resources. Each frame, [`View3D::show`] fills
//! the display area with the scene and writes what it waits for, or why
//! nothing is drawn, over it.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu;

use super::callback::{GpuHost, WindowGuard};
use super::model_loader::{SceneModels, model_path};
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

    /// Fills the rest of `ui` with the scene; returns the area it took.
    pub fn show(&self, ui: &mut egui::Ui) -> egui::Rect {
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, egui::Sense::hover());
        if let Some(window) = &self.window {
            let callback = window.callback(rect);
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
