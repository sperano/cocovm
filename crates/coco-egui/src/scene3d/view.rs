//! A VM window's 3D view on the UI side: opened when the window switches
//! to 3D, it starts decoding the scene's models and registers the window
//! with the [`GpuHost`]; dropping it (the window closes or goes flat)
//! frees the window's GPU resources. Each frame, [`View3D::show`] steers
//! the camera with the pointer (`orbit.rs`: a primary drag turns it, a
//! secondary or middle drag pans it), picks the part under it
//! (`interact.rs`), fills the display area with the scene, the machine's
//! picture on the display glass, and writes what it waits for, or why
//! nothing is drawn, over it; once ready, the camera controls' hint
//! (`hints.rs`). Pressing and releasing a part become
//! [`Action`]s the app applies; the ROM pak in the computer's slot slides
//! out and in first (`cartridge.rs`). The FD-502's doors swing after
//! its drives' disks (`doors.rs`) and its LEDs follow the drives'
//! lights; the CCR-81's keys, door, reels and counter follow the
//! cassette deck (`tape.rs`); each joystick's stick and fire button,
//! its port (`joystick.rs`). The view never takes keyboard focus, so
//! the keys still go to the emulated machine.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu;

use super::RoomStyle;
use super::callback::{FrameState, GpuHost, WindowGuard};
use super::cartridge::{PortState, Slide};
use super::crt::CrtParams;
use super::doors::Doors;
use super::drives::{DRIVES, DrivePose, DriveStates};
use super::hints::CameraHint;
use super::interact::{Action, Interaction};
use super::joystick::JoystickStates;
use super::keys::KeyMatrix;
use super::model_loader::{SceneModels, model_path};
use super::orbit::OrbitControls;
use super::pick::Part;
use super::screen::ScreenFrame;
use super::tape::{Tape, TapeState};
use super::transport::TransportPose;
use super::window::{SharedGeometry, SharedStatus, Status};
use super::{Asset, SceneSpec};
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

/// What the machine shows on its hardware this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MachineState {
    /// The keys its matrix holds down, drawn down.
    pub keys: KeyMatrix,
    /// Whether it is on, its power switch drawn on.
    pub power: bool,
    /// What its own cartridge port holds.
    pub port: PortState,
    /// What its FD-502 drives hold and light.
    pub drives: DriveStates,
    /// What its cassette deck does.
    pub tape: TapeState,
    /// What its joystick ports read.
    pub joysticks: JoystickStates,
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
    /// The camera controls' hint, until the camera first moves.
    hint: CameraHint,
    interaction: Interaction,
    /// The slides of the ROM pak in the computer's slot; `None` when the
    /// scene has none there (none at all, or one inert in a Multi-Pak).
    slide: Option<Slide>,
    /// The FD-502 drive doors' swings.
    doors: Doors,
    /// The CCR-81's transport.
    tape: Tape,
}

impl View3D {
    /// Opens the 3D view of `def` with the models under `assets_root`.
    /// An empty cartridge slot gets the cartridge model, hidden until a
    /// ROM pak goes in, when it is installed (bundle v1 lacks it: the
    /// empty slot then takes no click). Decoding repaints `viewport` (the VM window) when it finishes, and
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
            hint: CameraHint::default(),
            interaction: Interaction::default(),
            slide: None,
            doors: Doors::default(),
            tape: Tape::default(),
        };
        let Some(host) = host else {
            return failed(NO_WGPU_TEXT.to_string());
        };
        let Some(root) = assets_root else {
            return failed(NO_ASSETS_TEXT.to_string());
        };
        let spec = match super::compose(def) {
            Ok(spec) => with_spare_cartridge(spec, root),
            Err(unsupported) => return failed(unsupported.to_string()),
        };
        let slide = spec.slot_cartridge().then(Slide::default);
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
            hint: CameraHint::default(),
            interaction: Interaction::default(),
            slide,
            doors: Doors::default(),
            tape: Tape::default(),
        }
    }

    /// Fills the rest of `ui` with the scene in `room`, `screen` on the
    /// display glass through the CRT effects of `crt` (fading to black for
    /// `None`: no frame uploaded yet), the held part, else the part under
    /// the pointer, lit up, and the hardware as `machine` has it; returns
    /// the area it took and what the pointer did to the parts. While the
    /// renderer has yet to upload the image last set on `screen` (it is
    /// new, resized or set with other options), the camera dollies, the
    /// cartridge slides, a drive door swings or the recorder's transport
    /// moves, it asks for another frame. The hint spells the Reset 3D
    /// view hotkey `reset_shortcut`.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        room: RoomStyle,
        crt: CrtParams,
        screen: Option<ScreenImage<'_>>,
        machine: MachineState,
        reset_shortcut: &str,
    ) -> Shown3D {
        let rect = ui.available_rect_before_wrap();
        // Not focusable: a click must not take the keys from the machine.
        let response = ui.allocate_rect(rect, egui::Sense::CLICK | egui::Sense::DRAG);
        // Before the presses: a click meets each door where it is drawn.
        let drives = self.swing_doors(ui, machine.drives);
        // Before the presses: the frame that releases a held part does
        // not turn the camera either.
        self.steer(ui, &response, drives.open);
        let transport = self.run_tape(ui, machine.tape);
        let mut actions = self.interact(ui, &response, machine.port, drives.open);
        actions.extend(self.slide_on(ui));
        let cartridge = self
            .slide
            .as_ref()
            .map_or(super::cartridge::Pose::SEATED, |slide| {
                slide.pose(machine.port)
            });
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
                keys: machine.keys,
                power: machine.power,
                cartridge,
                drives,
                transport,
                joysticks: machine.joysticks,
            };
            let callback = window.callback(rect, state);
            ui.painter()
                .add(egui_wgpu::Callback::new_paint_callback(rect, callback));
        }
        let status = self.status().clone();
        let (text, color) = match &status {
            Status::Ready => {
                self.hint.show(ui, rect, reset_shortcut);
                return Shown3D { rect, actions };
            }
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

    /// Applies this frame's pointer input over `response` to the camera,
    /// each drive door as far open as `doors` draws it: a primary drag
    /// turns it, a secondary or middle one pans it. A drag that started on
    /// a part turns nothing. Any turn, zoom, pan or focus on a ready view
    /// dismisses the hint: one while it loads moves a camera not yet shown.
    fn steer(&mut self, ui: &egui::Ui, response: &egui::Response, doors: [f32; DRIVES]) {
        let before = self.controls.course();
        let delta = response.drag_delta();
        let delta = glam::Vec2::new(delta.x, delta.y);
        if response.dragged_by(egui::PointerButton::Primary) && !self.interaction.holding() {
            self.controls.drag(delta);
        }
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let rect = response.rect;
            let geometry = self.geometry();
            self.controls
                .pan(delta, &geometry, rect.height(), rect.aspect_ratio());
        }
        if response.hovered() {
            let (points, ratio) =
                ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta()));
            self.controls.scroll(points);
            self.controls.magnify(ratio);
        }
        let rect = response.rect;
        if response.double_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let geometry = self.geometry();
            let ndc = to_ndc(rect, pos);
            self.controls
                .double_click(ndc, &geometry, rect.aspect_ratio(), doors);
        }
        if self.controls.course() != before && self.ready() {
            self.hint.dismiss();
        }
        if self.controls.advance(ui.input(|input| input.stable_dt)) {
            ui.ctx().request_repaint();
        }
    }

    /// Moves the slot cartridge's slide on by this frame's time; the
    /// action for the machine when it ends.
    fn slide_on(&mut self, ui: &egui::Ui) -> Option<Action> {
        let slide = self.slide.as_mut()?;
        let action = slide.advance(ui.input(|input| input.stable_dt));
        if slide.moving() {
            ui.ctx().request_repaint();
        }
        action
    }

    /// Swings the drive doors on by this frame's time toward what
    /// `drives` holds; how the renderer draws the drives.
    fn swing_doors(&mut self, ui: &egui::Ui, drives: DriveStates) -> DrivePose {
        let seconds = ui.input(|input| input.stable_dt);
        let open = self.doors.advance(seconds, drives.loaded);
        if self.doors.swinging(drives.loaded) {
            ui.ctx().request_repaint();
        }
        DrivePose {
            open,
            lit: drives.lit,
        }
    }

    /// Moves the CCR-81's transport on by this frame's time toward what
    /// the cassette deck does (`tape`); how the renderer poses it.
    fn run_tape(&mut self, ui: &egui::Ui, tape: TapeState) -> TransportPose {
        let seconds = ui.input(|input| input.stable_dt);
        let timings = self.geometry().transport;
        let pose = self.tape.advance(seconds, tape, timings.as_ref());
        if self.tape.moving() {
            ui.ctx().request_repaint();
        }
        pose
    }

    /// Slides the ROM pak at `path` into the computer's empty slot (the
    /// app picked it after [`Action::PickCartridge`]); the port holds
    /// `port`. Whether it started: not without a slot cartridge, nor while
    /// the slot is taken or the cartridge slides.
    pub fn insert_cartridge(&mut self, path: PathBuf, port: PortState) -> bool {
        self.slide
            .as_mut()
            .is_some_and(|slide| slide.insert(path, port))
    }

    /// Applies this frame's primary button presses and releases, in
    /// order, to the parts under them, and finds the part the pointer
    /// hovers, showing a hand over it; what the presses did. The slot
    /// cartridge counts as a part only while a click on it does something
    /// with the port holding `port`; each drive door is as far open as
    /// `doors` draws it.
    fn interact(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        port: PortState,
        doors: [f32; DRIVES],
    ) -> Vec<Action> {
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
            let action = if pressed {
                let part = (over_view && rect.contains(pos))
                    .then(|| self.part_at(&geometry, rect, pos, port, doors))
                    .flatten();
                self.interaction.press(part)
            } else {
                self.interaction.release()
            };
            actions.extend(action.and_then(|action| self.cartridge_action(action, port)));
        }
        // While the camera turns, the pointer stays on the scene, not a part.
        let turning = response.dragged() && !self.interaction.holding();
        let hovered = response
            .hover_pos()
            .filter(|_| over_view && !turning)
            .and_then(|pos| self.part_at(&geometry, rect, pos, port, doors));
        self.interaction.hover(hovered);
        if hovered.is_some() || self.interaction.holding() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        actions
    }

    /// The part at `pos` of the view filling `rect`, the port holding
    /// `port` and the drive doors as far open as `doors`: the slot
    /// cartridge only while it takes a click.
    fn part_at(
        &mut self,
        geometry: &super::orbit::SceneGeometry,
        rect: egui::Rect,
        pos: egui::Pos2,
        port: PortState,
        doors: [f32; DRIVES],
    ) -> Option<Part> {
        let orbit = self.controls.orbit();
        let ndc = to_ndc(rect, pos);
        let part = self
            .interaction
            .part_at(geometry, orbit, rect.aspect_ratio(), ndc, doors)?;
        let clickable = self
            .slide
            .as_ref()
            .is_some_and(|slide| slide.clickable(port));
        (part != Part::Cartridge || clickable).then_some(part)
    }

    /// What `action` asks of the app once the slot cartridge had its say:
    /// pressing it starts its slide out or asks for a pak to slide in, and
    /// its release does nothing; any other part's action passes on.
    fn cartridge_action(&mut self, action: Action, port: PortState) -> Option<Action> {
        match action {
            Action::Press(Part::Cartridge) => self.slide.as_mut()?.click(port),
            Action::Release(Part::Cartridge) => None,
            other => Some(other),
        }
    }

    /// Eases the camera back to its opening framing, out of the glass's
    /// close-up too (the Reset 3D view hotkey); dismisses the hint on a
    /// ready view.
    pub fn reset_camera(&mut self) {
        self.controls.reset();
        if self.ready() {
            self.hint.dismiss();
        }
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

    /// The camera controls' hint.
    #[cfg(test)]
    pub fn hint(&self) -> CameraHint {
        self.hint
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

    /// Whether the scene is drawn, the hint with it.
    fn ready(&self) -> bool {
        matches!(*self.status(), Status::Ready)
    }
}

/// `spec` with the cartridge model in its free computer slot when the
/// model is installed under `root`.
fn with_spare_cartridge(spec: SceneSpec, root: &Path) -> SceneSpec {
    if super::asset_installed(root, Asset::PredatorCartridge) {
        spec.with_spare_cartridge()
    } else {
        spec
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

#[cfg(test)]
#[path = "view_cartridge_test.rs"]
mod cartridge_tests;

#[cfg(test)]
#[path = "view_drives_test.rs"]
mod drives_tests;

#[cfg(test)]
#[path = "view_tape_test.rs"]
mod tape_tests;

#[cfg(test)]
#[path = "view_hint_test.rs"]
mod hint_tests;
