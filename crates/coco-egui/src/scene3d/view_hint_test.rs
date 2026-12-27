//! The camera controls' hint on a ready view: it stays until the camera
//! first moves, fades out, and stays in the badge's tooltip.

use eframe::egui;

use super::input_tests::{CORNER, Pointer, all_glass};
use super::tests::{RESET_SHORTCUT, coco3};
use crate::scene3d::hints::{BADGE_TEXT, FADE_SECONDS, hint_text};

/// The middle of [`Pointer`]'s 400×300 window: on [`all_glass`]'s glass.
const MIDDLE: (f32, f32) = (200.0, 150.0);
/// On the badge, in the window's top-right corner.
const BADGE: (f32, f32) = (378.0, 22.0);
/// Longer than egui waits before it shows a tooltip.
const TOOLTIP_WAIT: f64 = 2.0;

/// A ready view on [`all_glass`], the pointer over its middle.
fn ready() -> Pointer {
    let mut pointer = Pointer::opened(&coco3(), all_glass());
    pointer.ready();
    pointer.moved(MIDDLE.0, MIDDLE.1);
    pointer
}

fn hint() -> String {
    hint_text(RESET_SHORTCUT)
}

/// Frames on until the hint faded out; what the last one painted.
fn fade_out(pointer: &mut Pointer) -> Vec<String> {
    pointer
        .frame_after(f64::from(FADE_SECONDS), Vec::new())
        .texts()
}

#[test]
fn the_hint_stays_while_the_pointer_only_moves_and_clicks() {
    let mut pointer = ready();
    pointer.moved(MIDDLE.0 + 30.0, MIDDLE.1 + 20.0);
    pointer.button(MIDDLE.0, MIDDLE.1, true);
    pointer.button(MIDDLE.0, MIDDLE.1, false);
    let shown = pointer.frame_after(f64::from(FADE_SECONDS) * 2.0, Vec::new());
    assert_eq!(pointer.view.hint().opacity(), 1.0);
    assert_eq!(shown.texts(), [hint(), BADGE_TEXT.to_string()]);
}

#[test]
fn rotating_fades_the_hint_out_and_leaves_the_badge() {
    let mut pointer = ready();
    pointer.drag(egui::PointerButton::Primary, MIDDLE, (30.0, 0.0));
    let opacity = pointer.view.hint().opacity();
    assert!(opacity > 0.0 && opacity < 1.0, "fading: {opacity}");
    assert!(
        pointer.frame(Vec::new()).repaint,
        "asks for each fade frame"
    );
    assert_eq!(fade_out(&mut pointer), [BADGE_TEXT]);
    assert!(!pointer.frame(Vec::new()).repaint, "faded out, it rests");
}

#[test]
fn panning_dismisses_the_hint() {
    let mut pointer = ready();
    pointer.drag(egui::PointerButton::Secondary, MIDDLE, (30.0, 10.0));
    assert_eq!(fade_out(&mut pointer), [BADGE_TEXT]);
}

#[test]
fn pinching_dismisses_the_hint() {
    let mut pointer = ready();
    pointer.frame(vec![egui::Event::Zoom(1.25)]);
    assert_eq!(fade_out(&mut pointer), [BADGE_TEXT]);
}

#[test]
fn scrolling_dismisses_the_hint() {
    let mut pointer = ready();
    pointer.frame(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 50.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    }]);
    pointer.frame(Vec::new());
    assert!(pointer.view.hint().opacity() < 1.0, "fading");
}

#[test]
fn focusing_the_screen_dismisses_the_hint() {
    let mut pointer = ready();
    pointer.double_click(MIDDLE.0, MIDDLE.1);
    assert!(pointer.view.controls().toward_screen(), "it focused");
    assert!(pointer.view.hint().opacity() < 1.0, "fading");
}

#[test]
fn resetting_the_camera_dismisses_the_hint() {
    let mut pointer = ready();
    pointer.view.reset_camera();
    assert_eq!(fade_out(&mut pointer), [BADGE_TEXT]);
}

#[test]
fn moves_while_the_view_loads_leave_the_hint_for_when_it_shows() {
    let mut pointer = Pointer::opened(&coco3(), all_glass());
    pointer.drag(egui::PointerButton::Primary, MIDDLE, (30.0, 0.0));
    pointer.view.reset_camera();
    assert!(!pointer.view.hint().dismissed());
    pointer.ready();
    let shown = pointer.frame_after(f64::from(FADE_SECONDS) * 2.0, Vec::new());
    assert_eq!(shown.texts(), [hint(), BADGE_TEXT.to_string()]);
}

#[test]
fn double_clicking_the_room_dismisses_the_hint() {
    // Turned while loading, so the hint is still up and the reset moves.
    let mut pointer = Pointer::opened(&coco3(), all_glass());
    pointer.drag(egui::PointerButton::Primary, CORNER, (30.0, 0.0));
    pointer.ready();
    pointer.double_click(CORNER.0, CORNER.1);
    assert!(pointer.view.controls().resetting(), "the room's reset");
    assert_eq!(fade_out(&mut pointer), [BADGE_TEXT]);
}

#[test]
fn a_drag_from_the_badge_turns_the_camera_and_dismisses_the_hint() {
    let mut pointer = ready();
    let before = pointer.orbit();
    pointer.drag(egui::PointerButton::Primary, BADGE, (-30.0, 0.0));
    assert_ne!(pointer.orbit(), before);
    assert_eq!(fade_out(&mut pointer), [BADGE_TEXT]);
}

#[test]
fn the_badge_shows_the_hint_again_as_its_tooltip() {
    let mut pointer = ready();
    pointer.view.reset_camera();
    fade_out(&mut pointer);
    pointer.moved(BADGE.0, BADGE.1);
    pointer.frame_after(TOOLTIP_WAIT, Vec::new());
    let shown = pointer.frame(Vec::new());
    let texts = shown.texts();
    assert!(texts.contains(&hint()), "no tooltip in {texts:?}");
    assert_eq!(pointer.view.hint().opacity(), 0.0, "the hint stays gone");
}
