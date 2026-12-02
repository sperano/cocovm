//! Pointer input on the 3D view: orbiting, zooming and the dolly, and
//! the keyboard staying with the machine.

use eframe::egui;

use super::View3D;
use super::tests::{SETTLE_PASSES, Shown, coco3, no_models, open, show_input};
use crate::scene3d::callback::GpuHost;
use crate::scene3d::orbit::{Orbit, RADIANS_PER_POINT, SceneGeometry, ZOOM_PER_POINT};
use crate::scene3d::test_scene::host;

/// Seconds between the frames of [`Pointer`]: within a double-click.
const FRAME_SECONDS: f64 = 0.05;

/// Pointer frames on a loading view, its geometry `geometry`.
struct Pointer {
    ctx: egui::Context,
    view: View3D,
    time: f64,
    _host: GpuHost,
}

impl Pointer {
    fn new(geometry: SceneGeometry) -> Self {
        let (host, _, _) = host();
        let view = open(&coco3(), Some(no_models()), Some(&host));
        publish(&host, &view, geometry);
        Pointer {
            ctx: egui::Context::default(),
            view,
            time: 0.0,
            _host: host,
        }
    }

    /// One frame with `events`.
    fn frame(&mut self, events: Vec<egui::Event>) -> Shown {
        self.time += FRAME_SECONDS;
        let input = egui::RawInput {
            events,
            time: Some(self.time),
            ..Default::default()
        };
        show_input(&self.ctx, &mut self.view, None, input)
    }

    fn moved(&mut self, x: f32, y: f32) -> Shown {
        self.frame(vec![egui::Event::PointerMoved(egui::pos2(x, y))])
    }

    fn button(&mut self, x: f32, y: f32, pressed: bool) -> Shown {
        self.frame(vec![egui::Event::PointerButton {
            pos: egui::pos2(x, y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }])
    }

    fn click(&mut self, x: f32, y: f32) -> Shown {
        self.button(x, y, true);
        self.button(x, y, false)
    }

    fn orbit(&self) -> Orbit {
        self.view.controls().orbit()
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
fn all_glass() -> SceneGeometry {
    let bounds = (glam::Vec3::splat(-0.5), glam::Vec3::splat(0.5));
    SceneGeometry {
        bounds: Some(bounds),
        screen: Some(bounds),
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
