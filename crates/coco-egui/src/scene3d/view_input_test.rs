//! Pointer input on the 3D view: orbiting, zooming, panning, the dolly
//! and the reset, and the keyboard staying with the machine.

use std::path::Path;

use eframe::egui;

use super::View3D;
use super::tests::{MACHINE, SETTLE_PASSES, Shown, coco3, no_models, open, show_machine};
use super::{MachineDef, MachineState};
use crate::scene3d::callback::GpuHost;
use crate::scene3d::camera::DEFAULT_YAW;
use crate::scene3d::interact::Action;
use crate::scene3d::orbit::{MIN_ZOOM, Orbit, RADIANS_PER_POINT, SceneGeometry, ZOOM_PER_POINT};
use crate::scene3d::pick::Part;
use crate::scene3d::test_scene::{host, key_wall_geometry};
use crate::scene3d::window::Status;

/// Seconds between the frames of [`Pointer`]: within a double-click.
const FRAME_SECONDS: f64 = 0.05;

/// Pointer frames on a loading view, its geometry `geometry`.
pub(crate) struct Pointer {
    ctx: egui::Context,
    /// Movable out and back in, so a test can hand it to the app.
    pub(crate) view: View3D,
    /// The hardware each frame shows.
    pub(super) machine: MachineState,
    time: f64,
    _host: GpuHost,
}

impl Pointer {
    fn new(geometry: SceneGeometry) -> Self {
        Self::opened(&coco3(), geometry)
    }

    /// A loading view of `def`, its geometry `geometry`.
    pub(super) fn opened(def: &MachineDef, geometry: SceneGeometry) -> Self {
        Self::opened_in(def, geometry, no_models())
    }

    /// [`Pointer::opened`], the models read under `root`.
    pub(super) fn opened_in(def: &MachineDef, geometry: SceneGeometry, root: &Path) -> Self {
        let (host, _, _) = host();
        let view = open(def, Some(root), Some(&host));
        publish(&host, &view, geometry);
        // As the app sets it up: the UI never zooms.
        let ctx = egui::Context::default();
        crate::ui_zoom::keep_ui_scale(&ctx);
        Pointer {
            ctx,
            view,
            machine: MACHINE,
            time: 0.0,
            _host: host,
        }
    }

    /// One frame with `events`.
    pub(super) fn frame(&mut self, events: Vec<egui::Event>) -> Shown {
        self.frame_after(FRAME_SECONDS, events)
    }

    /// One frame `seconds` after the last, with `events`.
    pub(super) fn frame_after(&mut self, seconds: f64, events: Vec<egui::Event>) -> Shown {
        self.time += seconds;
        let input = egui::RawInput {
            events,
            time: Some(self.time),
            predicted_dt: seconds as f32,
            ..Default::default()
        };
        show_machine(&self.ctx, &mut self.view, None, input, self.machine)
    }

    pub(super) fn moved(&mut self, x: f32, y: f32) -> Shown {
        self.frame(vec![egui::Event::PointerMoved(egui::pos2(x, y))])
    }

    pub(super) fn button(&mut self, x: f32, y: f32, pressed: bool) -> Shown {
        self.button_of(egui::PointerButton::Primary, x, y, pressed)
    }

    fn button_of(&mut self, button: egui::PointerButton, x: f32, y: f32, pressed: bool) -> Shown {
        self.frame(vec![egui::Event::PointerButton {
            pos: egui::pos2(x, y),
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }])
    }

    /// Drags `button` from `from` by `by` points, past egui's click
    /// distance first; the orbit once the drag started.
    pub(super) fn drag(
        &mut self,
        button: egui::PointerButton,
        from: (f32, f32),
        by: (f32, f32),
    ) -> Orbit {
        self.moved(from.0, from.1);
        self.button_of(button, from.0, from.1, true);
        self.moved(from.0 + 20.0, from.1);
        let started = self.orbit();
        let to = (from.0 + 20.0 + by.0, from.1 + by.1);
        self.moved(to.0, to.1);
        self.button_of(button, to.0, to.1, false);
        started
    }

    /// Two clicks within egui's double-click time, after any earlier.
    pub(super) fn double_click(&mut self, x: f32, y: f32) {
        self.time += 1.0;
        self.moved(x, y);
        self.click(x, y);
        self.click(x, y);
    }

    /// Frames with no input until the camera stops.
    fn settle(&mut self) {
        while self.view.controls().resetting() || self.orbit().dolly % 1.0 != 0.0 {
            assert!(self.frame(Vec::new()).repaint, "asks for each frame");
        }
    }

    fn click(&mut self, x: f32, y: f32) -> Shown {
        self.button(x, y, true);
        self.button(x, y, false)
    }

    pub(crate) fn orbit(&self) -> Orbit {
        self.view.controls().orbit()
    }

    /// A view on [`key_wall_geometry`] whose pointer pressed [`KEY`] and,
    /// still down, moved off it to [`CORNER`]: lit because held.
    pub(crate) fn holding_a_key() -> Self {
        let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
        pointer.moved(MIDDLE.0, MIDDLE.1);
        pointer.button(MIDDLE.0, MIDDLE.1, true);
        pointer.moved(CORNER.0, CORNER.1);
        assert_eq!(pointer.view.highlight(), Some(KEY));
        pointer
    }

    /// Marks the scene drawn, as the renderer does once its models load.
    pub(crate) fn ready(&mut self) {
        *self.view.status.lock().unwrap() = Status::Ready;
    }

    /// Drags on from [`CORNER`], the button still down.
    pub(crate) fn drag_on(&mut self) {
        self.moved(CORNER.0 + 40.0, CORNER.1 + 30.0);
        self.moved(CORNER.0 + 80.0, CORNER.1 + 60.0);
    }
}

/// Writes `geometry` where the renderer of `view`'s window publishes it,
/// as its prepare does, so the view reads what the renderer framed.
fn publish(host: &GpuHost, view: &View3D, geometry: SceneGeometry) {
    let key = view.window.as_ref().unwrap().key();
    let renderer = host.renderer().read();
    let resources = renderer
        .callback_resources
        .get::<crate::scene3d::window::Scene3DResources>()
        .unwrap();
    *resources.windows[&key].geometry().lock().unwrap() = geometry;
}

/// A scene whose glass is the whole scene, so the window's middle is on
/// it.
pub(super) fn all_glass() -> SceneGeometry {
    let bounds = (glam::Vec3::splat(-0.5), glam::Vec3::splat(0.5));
    SceneGeometry {
        bounds: Some(bounds),
        screen: Some(bounds),
        pick: None,
        transport: None,
    }
}

#[test]
fn dragging_the_view_orbits_the_camera() {
    let mut pointer = Pointer::new(all_glass());
    pointer.moved(100.0, 100.0);
    pointer.button(100.0, 100.0, true);
    // Past egui's click distance: the drag starts and moves from here.
    pointer.moved(120.0, 100.0);
    let started = pointer.orbit();
    pointer.moved(150.0, 120.0);
    let orbit = pointer.orbit();
    let yaw = started.yaw - 30.0 * RADIANS_PER_POINT;
    let pitch = started.pitch + 20.0 * RADIANS_PER_POINT;
    assert!((orbit.yaw - yaw).abs() < 1e-5, "{} is not {yaw}", orbit.yaw);
    assert!(
        (orbit.pitch - pitch).abs() < 1e-5,
        "{} is not {pitch}",
        orbit.pitch
    );
    pointer.button(150.0, 120.0, false);
    pointer.moved(200.0, 200.0);
    assert_eq!(pointer.orbit(), orbit, "a released pointer turns nothing");
}

#[test]
fn scrolling_over_the_view_zooms() {
    let mut pointer = Pointer::new(all_glass());
    pointer.moved(200.0, 150.0);
    pointer.frame(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 50.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    }]);
    // egui spreads a wheel step over a few frames.
    for _ in 0..SETTLE_PASSES * 10 {
        pointer.frame(Vec::new());
    }
    let zoom = pointer.orbit().zoom;
    let expected = (-50.0 * ZOOM_PER_POINT).exp();
    assert!((zoom - expected).abs() < 1e-4, "{zoom} is not {expected}");
}

/// The UI's scale in [`Pointer`]'s frames: egui's default.
const PIXELS_PER_POINT: f32 = 1.0;

#[test]
fn pinching_over_the_view_zooms_by_its_ratio_and_not_the_ui() {
    let mut pointer = Pointer::new(all_glass());
    pointer.moved(200.0, 150.0);
    let shown = pointer.frame(vec![egui::Event::Zoom(1.25)]);
    let zoom = pointer.orbit().zoom;
    assert!((zoom - 0.8).abs() < 1e-5, "{zoom} is not 0.8");
    assert_eq!(shown.pixels_per_point, PIXELS_PER_POINT);
    pointer.frame(vec![egui::Event::Zoom(100.0)]);
    assert_eq!(pointer.orbit().zoom, MIN_ZOOM);
    let shown = pointer.frame(Vec::new());
    assert_eq!(shown.pixels_per_point, PIXELS_PER_POINT);
    assert_eq!(pointer.ctx.zoom_factor(), 1.0);
}

#[test]
fn pinching_off_the_view_does_nothing() {
    let mut pointer = Pointer::new(all_glass());
    pointer.moved(200.0, 150.0);
    pointer.frame(vec![egui::Event::PointerGone]);
    pointer.frame(vec![egui::Event::Zoom(1.25)]);
    assert_eq!(pointer.orbit(), Orbit::default());
}

#[test]
fn ctrl_scrolling_over_the_view_zooms_the_camera_and_not_the_ui() {
    let mut pointer = Pointer::new(all_glass());
    pointer.moved(200.0, 150.0);
    pointer.frame(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 50.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::COMMAND,
    }]);
    let mut shown = Vec::new();
    for _ in 0..SETTLE_PASSES * 10 {
        shown.push(pointer.frame(Vec::new()).pixels_per_point);
    }
    // egui turns the whole step into a zoom ratio, none of it a scroll.
    let speed = pointer
        .ctx
        .options(|options| options.input_options.scroll_zoom_speed);
    let zoom = pointer.orbit().zoom;
    let expected = (-50.0 * speed).exp();
    assert!((zoom - expected).abs() < 1e-4, "{zoom} is not {expected}");
    assert!(shown.iter().all(|&scale| scale == PIXELS_PER_POINT));
    assert_eq!(pointer.ctx.zoom_factor(), 1.0);
}

#[test]
fn double_clicking_the_glass_dollies_and_again_comes_back() {
    let mut pointer = Pointer::new(all_glass());
    pointer.moved(200.0, 150.0);
    pointer.click(200.0, 150.0);
    pointer.button(200.0, 150.0, true);
    pointer.button(200.0, 150.0, false);
    assert!(pointer.view.controls().toward_screen());
    let mut dolly = pointer.orbit().dolly;
    assert!(dolly > 0.0);
    // With no input, the view alone asks for each frame of the move…
    while dolly < 1.0 {
        assert!(pointer.frame(Vec::new()).repaint, "at {dolly}");
        assert!(pointer.orbit().dolly > dolly, "moves on each frame");
        dolly = pointer.orbit().dolly;
    }
    // …and stops asking once there.
    assert!(
        (0..SETTLE_PASSES).any(|_| !pointer.frame(Vec::new()).repaint),
        "still repaints at the glass"
    );
    // Well apart from the first pair, so not a triple click.
    pointer.time += 1.0;
    pointer.click(20.0, 20.0);
    pointer.button(20.0, 20.0, true);
    pointer.button(20.0, 20.0, false);
    assert!(!pointer.view.controls().toward_screen());
}

#[test]
fn double_clicking_before_the_scene_is_framed_does_nothing() {
    let mut pointer = Pointer::new(SceneGeometry::default());
    pointer.moved(200.0, 150.0);
    pointer.click(200.0, 150.0);
    pointer.button(200.0, 150.0, true);
    pointer.button(200.0, 150.0, false);
    assert!(!pointer.view.controls().toward_screen());
    assert_eq!(pointer.orbit(), Orbit::default());
}

#[test]
fn neither_a_click_nor_tab_focuses_the_view_so_keys_reach_the_machine() {
    let mut pointer = Pointer::new(all_glass());
    pointer.moved(200.0, 150.0);
    pointer.click(200.0, 150.0);
    pointer.frame(Vec::new());
    assert!(!pointer.ctx.egui_wants_keyboard_input());
    // Tab focuses the next focusable widget; the view is not one.
    for pressed in [true, false] {
        pointer.frame(vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    pointer.frame(Vec::new());
    assert!(!pointer.ctx.egui_wants_keyboard_input());
}

/// The key under the middle of the window, in front of [`Pointer`]'s
/// camera ([`key_wall_geometry`]).
pub(crate) const KEY_POS: (u8, u8) = (2, 5);
pub(crate) const KEY: Part = Part::Key(KEY_POS);
/// The middle of the 400×300 window, on the key…
pub(super) const MIDDLE: (f32, f32) = (200.0, 150.0);
/// …and a corner, past it.
pub(super) const CORNER: (f32, f32) = (10.0, 10.0);

#[test]
fn hovering_a_part_lights_it_and_shows_a_hand() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    // egui hit-tests against the widgets of the frame before.
    pointer.frame(Vec::new());
    let on = pointer.moved(MIDDLE.0, MIDDLE.1);
    assert_eq!(pointer.view.hovered(), Some(KEY));
    assert_eq!(pointer.view.highlight(), Some(KEY));
    assert_eq!(on.cursor, egui::CursorIcon::PointingHand);
    let off = pointer.moved(CORNER.0, CORNER.1);
    assert_eq!(pointer.view.highlight(), None);
    assert_eq!(off.cursor, egui::CursorIcon::Default);
}

#[test]
fn pressing_and_releasing_a_part_are_actions_for_the_app() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.moved(MIDDLE.0, MIDDLE.1);
    let pressed = pointer.button(MIDDLE.0, MIDDLE.1, true);
    assert_eq!(pressed.actions, [Action::Press(KEY)]);
    assert!(
        pointer.frame(Vec::new()).actions.is_empty(),
        "held, not repeated"
    );
    // Released off the key: still the key's release.
    pointer.moved(CORNER.0, CORNER.1);
    let released = pointer.button(CORNER.0, CORNER.1, false);
    assert_eq!(released.actions, [Action::Release(KEY)]);
}

#[test]
fn a_press_and_release_in_one_frame_are_both_applied_in_order() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.moved(MIDDLE.0, MIDDLE.1);
    let button = |pressed| egui::Event::PointerButton {
        pos: egui::pos2(MIDDLE.0, MIDDLE.1),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let shown = pointer.frame(vec![button(true), button(false)]);
    assert_eq!(shown.actions, [Action::Press(KEY), Action::Release(KEY)]);
}

#[test]
fn clicking_off_the_parts_does_nothing_to_the_machine() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.moved(CORNER.0, CORNER.1);
    assert!(pointer.button(CORNER.0, CORNER.1, true).actions.is_empty());
    assert!(pointer.button(CORNER.0, CORNER.1, false).actions.is_empty());
}

#[test]
fn dragging_from_a_part_keeps_it_held_and_turns_nothing() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.moved(MIDDLE.0, MIDDLE.1);
    pointer.button(MIDDLE.0, MIDDLE.1, true);
    pointer.moved(MIDDLE.0 + 40.0, MIDDLE.1 + 30.0);
    pointer.moved(MIDDLE.0 + 80.0, MIDDLE.1 + 60.0);
    assert_eq!(pointer.orbit(), Orbit::default());
    assert_eq!(pointer.view.highlight(), Some(KEY));
    let released = pointer.button(MIDDLE.0 + 80.0, MIDDLE.1 + 60.0, false);
    assert_eq!(released.actions, [Action::Release(KEY)]);
}

#[test]
fn letting_go_unlights_the_held_part_and_its_release_does_nothing() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.moved(MIDDLE.0, MIDDLE.1);
    pointer.button(MIDDLE.0, MIDDLE.1, true);
    pointer.moved(CORNER.0, CORNER.1);
    assert_eq!(pointer.view.highlight(), Some(KEY));
    pointer.view.let_go();
    assert_eq!(pointer.view.highlight(), None);
    let released = pointer.button(CORNER.0, CORNER.1, false);
    assert!(released.actions.is_empty());
}

#[test]
fn while_the_camera_turns_no_part_is_hovered() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.moved(CORNER.0, CORNER.1);
    pointer.button(CORNER.0, CORNER.1, true);
    // The drag sweeps across the middle, over the key.
    pointer.moved(CORNER.0 + 20.0, CORNER.1);
    let over = pointer.moved(MIDDLE.0, MIDDLE.1);
    assert_ne!(pointer.orbit(), Orbit::default(), "the camera turns");
    assert_eq!(pointer.view.hovered(), None);
    assert_eq!(over.cursor, egui::CursorIcon::Default);
}

/// The buttons that pan.
const PANNING: [egui::PointerButton; 2] =
    [egui::PointerButton::Secondary, egui::PointerButton::Middle];

#[test]
fn a_secondary_or_middle_drag_pans_and_turns_nothing() {
    for button in PANNING {
        let mut pointer = Pointer::new(all_glass());
        let started = pointer.drag(button, MIDDLE, (30.0, 0.0));
        let orbit = pointer.orbit();
        assert_eq!(
            (orbit.yaw, orbit.pitch, orbit.zoom),
            (started.yaw, started.pitch, started.zoom)
        );
        // Dragged right: the target goes left of the camera's right.
        let right = glam::Vec3::new(DEFAULT_YAW.cos(), 0.0, -DEFAULT_YAW.sin());
        assert!(orbit.pan.dot(right) < 0.0, "{button:?}: {}", orbit.pan);
        assert!(pointer.view.highlight().is_none(), "{button:?}");
    }
}

#[test]
fn a_pan_stays_within_the_scene_box() {
    let mut pointer = Pointer::new(all_glass());
    pointer.drag(egui::PointerButton::Secondary, CORNER, (1.0e4, 1.0e4));
    let pan = pointer.orbit().pan;
    // all_glass's box: half a meter each way.
    assert!(
        pan.abs().cmple(glam::Vec3::splat(0.5 + 1e-5)).all(),
        "{pan}"
    );
    assert_ne!(pan, glam::Vec3::ZERO);
}

#[test]
fn in_the_close_up_a_pan_does_nothing() {
    let mut pointer = Pointer::new(all_glass());
    pointer.double_click(MIDDLE.0, MIDDLE.1);
    pointer.settle();
    let at_glass = pointer.orbit();
    for button in PANNING {
        pointer.drag(button, MIDDLE, (40.0, 30.0));
    }
    assert_eq!(pointer.orbit(), at_glass);
    assert!(pointer.view.controls().toward_screen());
}

#[test]
fn double_clicking_the_empty_room_eases_the_camera_back_to_the_framing() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.drag(egui::PointerButton::Primary, CORNER, (60.0, 20.0));
    pointer.drag(egui::PointerButton::Secondary, CORNER, (10.0, 10.0));
    let moved = pointer.orbit();
    assert_ne!(moved, Orbit::default());
    pointer.double_click(CORNER.0, CORNER.1);
    assert!(pointer.view.controls().resetting());
    assert_ne!(pointer.orbit(), Orbit::default(), "eased, not cut");
    pointer.settle();
    assert_eq!(pointer.orbit(), Orbit::default());
}

#[test]
fn double_clicking_a_part_presses_it_and_keeps_the_camera() {
    let mut pointer = Pointer::new(key_wall_geometry(KEY_POS));
    pointer.drag(egui::PointerButton::Secondary, CORNER, (5.0, 5.0));
    let moved = pointer.orbit();
    pointer.time += 1.0;
    pointer.moved(MIDDLE.0, MIDDLE.1);
    pointer.click(MIDDLE.0, MIDDLE.1);
    let second = pointer.button(MIDDLE.0, MIDDLE.1, true);
    assert_eq!(second.actions, [Action::Press(KEY)]);
    pointer.button(MIDDLE.0, MIDDLE.1, false);
    assert!(!pointer.view.controls().resetting());
    assert_eq!(pointer.orbit(), moved);
}

#[test]
fn reset_camera_eases_out_of_the_close_up_to_the_framing() {
    let mut pointer = Pointer::new(all_glass());
    pointer.drag(egui::PointerButton::Primary, CORNER, (50.0, 0.0));
    pointer.double_click(MIDDLE.0, MIDDLE.1);
    pointer.settle();
    pointer.view.reset_camera();
    assert!(!pointer.view.controls().toward_screen());
    pointer.settle();
    assert_eq!(pointer.orbit(), Orbit::default());
}
