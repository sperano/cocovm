use eframe::egui::{Shape, epaint::ClippedShape};

use super::*;
use crate::scene3d::drives::DRIVES;
use crate::scene3d::joystick::JoystickStates;
use crate::scene3d::test_scene::{host, upload_texture};

/// A definition from `[hardware]` keys, as `scene3d_test.rs` builds them.
fn def(hardware: &str) -> MachineDef {
    let text = format!(
        "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n{hardware}\n"
    );
    toml::from_str(&text).unwrap()
}

pub(super) fn coco3() -> MachineDef {
    def("variant = \"coco3\"\ndisplay = \"rgb\"")
}

/// A directory no model is in: decoding fails on its first file.
pub(super) fn no_models() -> &'static Path {
    Path::new("/nonexistent/cocovm-3d")
}

pub(super) fn open(def: &MachineDef, root: Option<&Path>, host: Option<&GpuHost>) -> View3D {
    let ctx = egui::Context::default();
    View3D::open(def, root, host, &ctx, egui::ViewportId::ROOT)
}

fn failed(view: &View3D) -> String {
    match &*view.status() {
        Status::Failed(message) => message.clone(),
        other => panic!("not failed: {other:?}"),
    }
}

/// How the view tests spell the Reset 3D view hotkey.
pub(super) const RESET_SHORTCUT: &str = "Cmd+0";

/// What one frame of `view.show` gave egui.
pub(super) struct Shown {
    shapes: Vec<ClippedShape>,
    rect: egui::Rect,
    /// What the pointer did to the parts.
    pub actions: Vec<Action>,
    /// The cursor egui was asked to show.
    pub cursor: egui::CursorIcon,
    /// Whether it asked for another frame right away.
    pub repaint: bool,
    /// The UI's scale egui ended the frame at.
    pub pixels_per_point: f32,
}

/// One frame of `view.show` in a 400×300 window on `ctx`, `screen` on
/// the glass.
fn show_on(ctx: &egui::Context, view: &mut View3D, screen: Option<ScreenImage<'_>>) -> Shown {
    show_input(ctx, view, screen, egui::RawInput::default())
}

/// The machine of the view tests: off, no key down, something other
/// than a ROM pak in its port, its drives empty and dark, no tape, the
/// joysticks centered.
pub(super) const MACHINE: MachineState = MachineState {
    keys: KeyMatrix::new([0; coco_core::keyboard::ROWS]),
    power: false,
    port: PortState::Other,
    drives: DriveStates {
        loaded: [false; DRIVES],
        lit: [false; DRIVES],
    },
    tape: TapeState {
        loaded: false,
        motor: false,
        recording: false,
        position: 0,
    },
    joysticks: JoystickStates::CENTERED,
};

/// [`show_on`] with `input`'s events and time.
pub(super) fn show_input(
    ctx: &egui::Context,
    view: &mut View3D,
    screen: Option<ScreenImage<'_>>,
    input: egui::RawInput,
) -> Shown {
    show_machine(ctx, view, screen, input, MACHINE)
}

/// [`show_input`] with the hardware as `machine` has it.
pub(super) fn show_machine(
    ctx: &egui::Context,
    view: &mut View3D,
    screen: Option<ScreenImage<'_>>,
    input: egui::RawInput,
    machine: MachineState,
) -> Shown {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400.0, 300.0),
        )),
        ..input
    };
    let mut shown3d = None;
    let mut output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                shown3d = Some(view.show(
                    ui,
                    crate::scene3d::DEFAULT_ROOM_STYLE,
                    crate::scene3d::CrtParams::default(),
                    screen,
                    machine,
                    RESET_SHORTCUT,
                ))
            });
    });
    let shapes = std::mem::take(&mut output.shapes);
    let repaint =
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay == std::time::Duration::ZERO;
    let pixels_per_point = output.pixels_per_point;
    let cursor = output.platform_output.cursor_icon;
    output.drop_without_applying_deltas();
    let Shown3D { rect, actions } = shown3d.expect("the panel shows the view");
    Shown {
        shapes,
        rect,
        actions,
        cursor,
        repaint,
        pixels_per_point,
    }
}

/// The shapes `view.show` paints with the machine off, and the area it
/// took.
fn shown(view: &mut View3D) -> (Vec<ClippedShape>, egui::Rect) {
    let shown = show_on(&egui::Context::default(), view, None);
    (shown.shapes, shown.rect)
}

impl Shown {
    /// The texts the frame painted, in order.
    pub(super) fn texts(&self) -> Vec<String> {
        texts(&self.shapes)
    }
}

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => Some(text.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

fn callbacks(shapes: &[ClippedShape]) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Callback(callback) => Some(callback.rect),
            _ => None,
        })
        .collect()
}

#[test]
fn without_wgpu_the_view_says_so() {
    let view = open(&coco3(), Some(no_models()), None);
    assert_eq!(failed(&view), NO_WGPU_TEXT);
}

#[test]
fn without_a_model_directory_the_view_says_so() {
    let (host, _, _) = host();
    let view = open(&coco3(), None, Some(&host));
    assert_eq!(failed(&view), NO_ASSETS_TEXT);
}

#[test]
fn an_unsupported_machine_names_what_has_no_model() {
    let (host, _, _) = host();
    let coco1 = def("variant = \"coco1\"");
    let view = open(&coco1, Some(no_models()), Some(&host));
    let unsupported = crate::scene3d::compose(&coco1).unwrap_err();
    assert_eq!(failed(&view), unsupported.to_string());
}

#[test]
fn opening_registers_the_window_and_dropping_frees_it() {
    let (host, _, _) = host();
    let windows = |host: &GpuHost| {
        let renderer = host.renderer().read();
        let resources = renderer
            .callback_resources
            .get::<super::super::window::Scene3DResources>()
            .unwrap();
        resources.windows.len()
    };
    let view = open(&coco3(), Some(no_models()), Some(&host));
    assert_eq!(*view.status(), Status::Loading);
    assert_eq!(windows(&host), 1);
    drop(view);
    assert_eq!(windows(&host), 0);
}

#[test]
fn a_loading_scene_fills_the_area_and_says_it_loads() {
    let (host, _, _) = host();
    let mut view = open(&coco3(), Some(no_models()), Some(&host));
    let (shapes, rect) = shown(&mut view);
    assert_eq!(rect.size(), egui::vec2(400.0, 300.0));
    assert_eq!(callbacks(&shapes), [rect]);
    assert_eq!(texts(&shapes), [LOADING_TEXT]);
}

#[test]
fn a_ready_scene_draws_only_the_camera_hint() {
    let (host, _, _) = host();
    let mut view = open(&coco3(), Some(no_models()), Some(&host));
    *view.status.lock().unwrap() = Status::Ready;
    let (shapes, rect) = shown(&mut view);
    assert_eq!(callbacks(&shapes), [rect]);
    let hint = crate::scene3d::hints::hint_text(RESET_SHORTCUT);
    assert_eq!(
        texts(&shapes),
        [hint, crate::scene3d::hints::BADGE_TEXT.to_string()]
    );
}

#[test]
fn a_failed_view_shows_its_reason_without_a_callback() {
    let mut view = open(&coco3(), Some(no_models()), None);
    let (shapes, _) = shown(&mut view);
    assert!(callbacks(&shapes).is_empty());
    assert_eq!(texts(&shapes), [NO_WGPU_TEXT]);
}

const FB_SIZE: [usize; 2] = [640, 225];
/// The magnification the app sets on a monitor's frame.
const NEAREST: egui::TextureOptions = egui::TextureOptions::NEAREST;
/// More passes than egui takes to settle after a change.
pub(super) const SETTLE_PASSES: usize = 4;
/// A TV's overscan crop, as `display::texture_uv` makes it.
const CROPPED: egui::Rect = egui::Rect {
    min: egui::pos2(0.05, 0.05),
    max: egui::pos2(0.95, 0.95),
};

/// A loading view on a host, and the egui context its frames run on.
struct Rig {
    host: GpuHost,
    device: eframe::wgpu::Device,
    queue: eframe::wgpu::Queue,
    ctx: egui::Context,
    view: View3D,
}

impl Rig {
    fn new() -> Self {
        let (host, device, queue) = host();
        let view = open(&coco3(), Some(no_models()), Some(&host));
        let mut rig = Rig {
            host,
            device,
            queue,
            ctx: egui::Context::default(),
            view,
        };
        rig.settle();
        rig
    }

    /// The `coco-fb` texture as the app creates it, `size` big.
    fn framebuffer(&mut self, size: [usize; 2]) -> egui::TextureHandle {
        let image = egui::ColorImage::filled(size, egui::Color32::BLACK);
        let options = egui::TextureOptions::NEAREST;
        let texture = self.ctx.load_texture("coco-fb", image, options);
        self.settle();
        texture
    }

    /// Runs the view with the machine off until egui stops asking for
    /// frames of its own (after texture changes, a new layout), which
    /// would hide the view's request.
    fn settle(&mut self) {
        for _ in 0..SETTLE_PASSES {
            if !show_on(&self.ctx, &mut self.view, None).repaint {
                return;
            }
        }
        panic!("egui still repaints after {SETTLE_PASSES} passes");
    }

    /// What egui_wgpu does when it paints `texture`'s last image, set
    /// with `options`.
    fn upload(&self, texture: &egui::TextureHandle, options: egui::TextureOptions) {
        let mut renderer = self.host.renderer().write();
        let (device, queue) = (&self.device, &self.queue);
        upload_texture(
            &mut renderer,
            device,
            queue,
            texture.id(),
            texture.size(),
            options,
        );
    }

    /// One frame of the view, its callbacks prepared as egui_wgpu does;
    /// whether it asked for another frame.
    fn frame(&mut self, screen: Option<ScreenImage<'_>>) -> bool {
        let shown = show_on(&self.ctx, &mut self.view, screen);
        let primitives = self.ctx.tessellate(shown.shapes, shown.pixels_per_point);
        let descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [400, 300],
            pixels_per_point: shown.pixels_per_point,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut renderer = self.host.renderer().write();
        let (device, queue) = (&self.device, &self.queue);
        renderer.update_buffers(device, queue, &mut encoder, &primitives, &descriptor);
        drop(renderer);
        self.queue.submit([encoder.finish()]);
        shown.repaint
    }

    /// What the window's glass shows after the last frame: `None` for
    /// black.
    fn glass(&self) -> Option<ScreenFrame> {
        let key = self.view.window.as_ref().unwrap().key();
        let renderer = self.host.renderer().read();
        let resources = renderer
            .callback_resources
            .get::<super::super::window::Scene3DResources>()
            .unwrap();
        let shown = resources.windows[&key].screen().shown();
        shown.expect("prepared").cloned()
    }

    /// The renderer's current upload of `texture`, `uv` on the glass.
    fn uploaded(&self, texture: &egui::TextureHandle, uv: egui::Rect) -> ScreenFrame {
        let renderer = self.host.renderer().read();
        ScreenFrame::lookup(&renderer, texture.id(), uv).unwrap()
    }
}

#[test]
fn with_the_machine_off_the_glass_is_black_and_nothing_waits() {
    let mut rig = Rig::new();
    assert!(!rig.frame(None));
    assert_eq!(rig.glass(), None);
}

#[test]
fn the_glass_shows_the_renderer_s_upload_of_the_framebuffer() {
    let mut rig = Rig::new();
    let texture = rig.framebuffer(FB_SIZE);
    rig.upload(&texture, NEAREST);
    let screen = ScreenImage {
        texture: &texture,
        uv: CROPPED,
        options: NEAREST,
    };
    assert!(!rig.frame(Some(screen)));
    assert_eq!(rig.glass(), Some(rig.uploaded(&texture, CROPPED)));
}

#[test]
fn a_framebuffer_not_uploaded_yet_leaves_the_glass_black_for_one_frame() {
    let mut rig = Rig::new();
    let texture = rig.framebuffer(FB_SIZE);
    let screen = ScreenImage {
        texture: &texture,
        uv: CROPPED,
        options: NEAREST,
    };
    assert!(
        rig.frame(Some(screen)),
        "asks for the frame after the upload"
    );
    assert_eq!(rig.glass(), None);
    rig.upload(&texture, NEAREST);
    rig.settle();
    assert!(!rig.frame(Some(screen)));
    assert_eq!(rig.glass(), Some(rig.uploaded(&texture, CROPPED)));
}

#[test]
fn a_resized_framebuffer_asks_for_the_frame_that_uploads_it() {
    let mut rig = Rig::new();
    let mut texture = rig.framebuffer(FB_SIZE);
    rig.upload(&texture, NEAREST);
    let before = rig.uploaded(&texture, CROPPED);
    // A TV's scanlines double the height; the renderer has the old size
    // until the next paint.
    let doubled = egui::ColorImage::filled([640, 450], egui::Color32::BLACK);
    texture.set(doubled, NEAREST);
    rig.settle();
    let screen = |texture| ScreenImage {
        texture,
        uv: CROPPED,
        options: NEAREST,
    };
    assert!(rig.frame(Some(screen(&texture))));
    assert_eq!(rig.glass(), Some(before.clone()));
    rig.upload(&texture, NEAREST);
    rig.settle();
    assert!(!rig.frame(Some(screen(&texture))));
    let after = rig.uploaded(&texture, CROPPED);
    assert_ne!(after, before);
    assert_eq!(rig.glass(), Some(after));
}

#[test]
fn a_same_size_filter_change_asks_for_the_frame_that_uploads_it() {
    const LINEAR: egui::TextureOptions = egui::TextureOptions::LINEAR;
    let mut rig = Rig::new();
    let mut texture = rig.framebuffer(FB_SIZE);
    rig.upload(&texture, NEAREST);
    let before = rig.uploaded(&texture, CROPPED);
    // A switch from a monitor to a TV at the same size: written in place
    // with linear magnification, which the renderer has yet to paint.
    let image = egui::ColorImage::filled(FB_SIZE, egui::Color32::BLACK);
    texture.set_partial([0, 0], image, LINEAR);
    rig.settle();
    let screen = ScreenImage {
        texture: &texture,
        uv: CROPPED,
        options: LINEAR,
    };
    assert!(rig.frame(Some(screen)));
    assert_eq!(rig.glass(), Some(before));
    rig.upload(&texture, LINEAR);
    rig.settle();
    assert!(!rig.frame(Some(screen)));
    let after = rig.uploaded(&texture, CROPPED);
    assert_eq!(after.mag, eframe::wgpu::FilterMode::Linear);
    assert_eq!(rig.glass(), Some(after));
}

#[test]
fn to_ndc_maps_the_corners_of_the_view_with_y_up() {
    let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 300.0));
    assert_eq!(to_ndc(rect, rect.left_top()), glam::Vec2::new(-1.0, 1.0));
    assert_eq!(
        to_ndc(rect, rect.right_bottom()),
        glam::Vec2::new(1.0, -1.0)
    );
    assert_eq!(to_ndc(rect, rect.center()), glam::Vec2::ZERO);
    assert_eq!(
        to_ndc(rect, egui::pos2(200.0, 125.0)),
        glam::Vec2::new(-0.5, 0.5)
    );
}
