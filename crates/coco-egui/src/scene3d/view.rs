//! A VM window's 3D view on the UI side: opened when the window switches
//! to 3D, it starts decoding the scene's models and registers the window
//! with the [`GpuHost`]; dropping it (the window closes or goes flat)
//! frees the window's GPU resources. Each frame, [`View3D::show`] steers
//! the camera with the pointer (`orbit.rs`), picks the part under it
//! (`interact.rs`), fills the display area with the scene, the machine's
//! picture on the display glass, and writes what it waits for, or why
//! nothing is drawn, over it. Pressing and releasing a part become
//! [`Action`]s the app applies. The view never takes keyboard focus, so
//! the keys still go to the emulated machine.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu;

use super::RoomStyle;
use super::callback::{FrameState, GpuHost, WindowGuard};
use super::crt::CrtParams;
use super::interact::{Action, Interaction};
use super::keys::KeyMatrix;
use super::model_loader::{SceneModels, model_path};
use super::orbit::OrbitControls;
use super::pick::Part;
use super::screen::ScreenFrame;
use super::window::{SharedGeometry, SharedStatus, Status};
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

/// What one frame of [`View3D::show`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown3D {
    /// The area the scene took.
    pub rect: egui::Rect,
    /// What the pointer did to the machine's parts, in order.
    pub actions: Vec<Action>,
}

pub struct View3D {
    /// `None` when nothing can be drawn; `status` says why.
    window: Option<WindowGuard>,
    status: SharedStatus,
    /// What the renderer last framed, for the double-click test and the
    /// picking.
    geometry: SharedGeometry,
    controls: OrbitControls,
    interaction: Interaction,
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
            geometry: SharedGeometry::default(),
            controls: OrbitControls::default(),
            interaction: Interaction::default(),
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
        let geometry = SharedGeometry::default();
        let on_status_change = Box::new(repaint);
        let window = host.open(
            spec,
            models,
            status.clone(),
            on_status_change,
            geometry.clone(),
        );
        View3D {
            window: Some(window),
            status,
            geometry,
            controls: OrbitControls::default(),
            interaction: Interaction::default(),
        }
    }

    /// Fills the rest of `ui` with the scene in `room`, `screen` on the
    /// display glass through the CRT effects of `crt` (fading to black for
    /// `None`: no frame uploaded yet), the held part, else the part under
    /// the pointer, lit up, the keys `keys` holds down drawn down, and the
    /// power switch drawn on while `power` is;
    /// returns the area it took and what the pointer did to the parts. While the renderer has yet to upload the image last set on
    /// `screen` (it is new, resized or set with other options), or the
    /// camera dollies, it asks for another frame.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        room: RoomStyle,
        crt: CrtParams,
        screen: Option<ScreenImage<'_>>,
        keys: KeyMatrix,
        power: bool,
    ) -> Shown3D {
        let rect = ui.available_rect_before_wrap();
        // Not focusable: a click must not take the keys from the machine.
        let response = ui.allocate_rect(rect, egui::Sense::CLICK | egui::Sense::DRAG);
        // Before the presses: the frame that releases a held part does
        // not turn the camera either.
        self.steer(ui, &response);
        let actions = self.interact(ui, &response);
        if let Some(window) = &self.window {
            let frame = screen.and_then(|image| window.screen_frame(image.texture.id(), image.uv));
            if let Some(image) = screen
                && ScreenFrame::is_stale(frame.as_ref(), image.texture.size(), image.options)
            {
                ui.ctx().request_repaint();
            }
            let state = FrameState {
                room,
                orbit: self.controls.orbit(),
                crt,
                screen: frame,
                highlight: self.interaction.highlight(),
                keys,
                power,
            };
            let callback = window.callback(rect, state);
            ui.painter()
                .add(egui_wgpu::Callback::new_paint_callback(rect, callback));
        }
        let status = self.status().clone();
        let (text, color) = match &status {
            Status::Ready => return Shown3D { rect, actions },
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
        Shown3D { rect, actions }
    }

    /// Applies this frame's pointer input over `response` to the camera.
    /// A drag that started on a part turns nothing.
    fn steer(&mut self, ui: &egui::Ui, response: &egui::Response) {
        if response.dragged_by(egui::PointerButton::Primary) && !self.interaction.holding() {
            let delta = response.drag_delta();
            self.controls.drag(glam::Vec2::new(delta.x, delta.y));
        }
        if response.hovered() {
            self.controls
                .scroll(ui.input(|input| input.smooth_scroll_delta.y));
        }
        let rect = response.rect;
        if response.double_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let geometry = self.geometry();
            let ndc = to_ndc(rect, pos);
            self.controls
                .double_click(ndc, &geometry, rect.aspect_ratio());
        }
        if self.controls.advance(ui.input(|input| input.stable_dt)) {
            ui.ctx().request_repaint();
        }
    }

    /// Applies this frame's primary button presses and releases, in
    /// order, to the parts under them, and finds the part the pointer
    /// hovers, showing a hand over it; what the presses did.
    fn interact(&mut self, ui: &egui::Ui, response: &egui::Response) -> Vec<Action> {
        let geometry = self.geometry();
        let rect = response.rect;
        let over_view = response.contains_pointer();
        let buttons: Vec<(egui::Pos2, bool)> = ui.input(|input| {
            let events = input.events.iter();
            events
                .filter_map(|event| match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        ..
                    } => Some((*pos, *pressed)),
                    _ => None,
                })
                .collect()
        });
        let mut actions = Vec::new();
        for (pos, pressed) in buttons {
            if pressed {
                let part = (over_view && rect.contains(pos))
                    .then(|| self.part_at(&geometry, rect, pos))
                    .flatten();
                actions.extend(self.interaction.press(part));
            } else {
                actions.extend(self.interaction.release());
            }
        }
        // While the camera turns, the pointer stays on the scene, not a part.
        let turning = response.dragged() && !self.interaction.holding();
        let hovered = response
            .hover_pos()
            .filter(|_| over_view && !turning)
            .and_then(|pos| self.part_at(&geometry, rect, pos));
        self.interaction.hover(hovered);
        if hovered.is_some() || self.interaction.holding() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        actions
    }

    /// The part at `pos` of the view filling `rect`.
    fn part_at(
        &mut self,
        geometry: &super::orbit::SceneGeometry,
        rect: egui::Rect,
        pos: egui::Pos2,
    ) -> Option<Part> {
        let orbit = self.controls.orbit();
        let ndc = to_ndc(rect, pos);
        self.interaction
            .part_at(geometry, orbit, rect.aspect_ratio(), ndc)
    }

    /// Forgets the held part without an action, after the app let go of
    /// its key (focus loss): it no longer stays lit or stops the camera.
    pub fn let_go(&mut self) {
        self.interaction.let_go();
    }

    /// What the renderer last published.
    fn geometry(&self) -> super::orbit::SceneGeometry {
        self.geometry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The part under the pointer last frame.
    #[cfg(test)]
    pub fn hovered(&self) -> Option<Part> {
        self.interaction.hovered()
    }

    /// The part lit up last frame.
    #[cfg(test)]
    pub fn highlight(&self) -> Option<Part> {
        self.interaction.highlight()
    }

    /// Where the camera is and where it heads.
    #[cfg(test)]
    pub fn controls(&self) -> &OrbitControls {
        &self.controls
    }

    /// What the view waits for, or why it draws nothing.
    pub fn status(&self) -> std::sync::MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `pos` in `rect` as normalized device coordinates: -1 to 1, +Y up.
fn to_ndc(rect: egui::Rect, pos: egui::Pos2) -> glam::Vec2 {
    let unit = (pos - rect.min) / rect.size();
    glam::Vec2::new(unit.x * 2.0 - 1.0, 1.0 - unit.y * 2.0)
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;

#[cfg(test)]
#[path = "view_input_test.rs"]
mod input_tests;
#[cfg(test)]
pub(crate) use input_tests::{KEY as TEST_KEY, Pointer as TestPointer};
