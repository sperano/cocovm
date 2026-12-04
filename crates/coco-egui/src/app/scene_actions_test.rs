use coco_core::keyboard::{self as kbd, Pos};
use eframe::egui;

use crate::rom_load::load_default_rom;
use crate::scene3d::{Action, Part, TEST_KEY, TestPointer};
use crate::{AppParams, CocoApp, MachineConfig};

fn test_app() -> CocoApp {
    let roms_dir = test_assets::roms_dir();
    let (rom, source) = load_default_rom(coco_core::MachineVariant::Coco3, &roms_dir)
        .expect("coco3.rom is required in the cocovm XDG data directory");
    CocoApp::new(
        MachineConfig::default(),
        rom,
        source,
        AppParams::default(),
        crate::joy::SharedGamepad::without_backend(),
    )
}

/// Whether `pos` is down in `app`'s keyboard matrix: its row senses low
/// with only its column strobed.
fn down(app: &CocoApp, (row, col): Pos) -> bool {
    let sense = app.machine.bus.keyboard.sense(!(1 << col));
    sense & (1 << row) == 0
}

/// One positional keyboard pass with no key event and no modifier held.
fn idle_input_frame(ctx: &egui::Context, app: &mut CocoApp) {
    let _ =
        crate::test_frame::run_pass(ctx, egui::RawInput::default(), |ctx| app.handle_input(ctx));
}

/// A frame where the window loses focus.
fn lost_focus() -> egui::RawInput {
    egui::RawInput {
        focused: false,
        events: vec![egui::Event::WindowFocused(false)],
        ..Default::default()
    }
}

#[test]
fn a_pressed_key_is_down_until_its_release() {
    let mut app = test_app();
    let a = kbd::char_key('A').unwrap().0;
    app.apply_scene_actions(&[Action::Press(Part::Key(a))]);
    assert!(down(&app, a));
    app.apply_scene_actions(&[Action::Release(Part::Key(a))]);
    assert!(!down(&app, a));
    assert_eq!(app.scene_key, None);
}

#[test]
fn a_held_modifier_outlasts_the_positional_pass() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.apply_scene_actions(&[Action::Press(Part::Key(kbd::SHIFT))]);
    // The pass writes SHIFT from the host's modifiers, here up.
    idle_input_frame(&ctx, &mut app);
    assert!(down(&app, kbd::SHIFT));
    app.apply_scene_actions(&[Action::Release(Part::Key(kbd::SHIFT))]);
    idle_input_frame(&ctx, &mut app);
    assert!(!down(&app, kbd::SHIFT));
}

#[test]
fn closing_the_view_lets_go_of_the_held_key() {
    let mut app = test_app();
    app.apply_scene_actions(&[Action::Press(Part::Key(kbd::ENTER))]);
    assert!(down(&app, kbd::ENTER));
    app.drop_scene_key();
    assert!(!down(&app, kbd::ENTER));
    assert_eq!(app.scene_key, None);
}

#[test]
fn focus_loss_lets_go_of_the_held_key() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.apply_scene_actions(&[Action::Press(Part::Key(kbd::ENTER))]);
    let _ = crate::test_frame::run_pass(&ctx, lost_focus(), |ctx| app.handle_input(ctx));
    assert!(!down(&app, kbd::ENTER));
    assert_eq!(app.scene_key, None);
    // Focus back, the button still down: the key stays up.
    idle_input_frame(&ctx, &mut app);
    assert!(!down(&app, kbd::ENTER));
}

#[test]
fn focus_loss_lets_the_3d_view_go_of_the_held_part() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut pointer = TestPointer::holding_a_key();
    app.apply_scene_actions(&[Action::Press(TEST_KEY)]);
    app.scene_3d = Some(pointer.view);
    let _ = crate::test_frame::run_pass(&ctx, lost_focus(), |ctx| app.handle_input(ctx));
    pointer.view = app.scene_3d.take().expect("the view stays open");
    assert_eq!(pointer.view.highlight(), None);
    // The button still down, the drag now turns the camera.
    let before = pointer.orbit();
    pointer.drag_on();
    assert_ne!(pointer.orbit(), before);
}

#[test]
fn a_host_key_tapped_in_the_same_frame_does_not_lift_the_held_key() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.apply_scene_actions(&[Action::Press(Part::Key(kbd::ENTER))]);
    let key = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let tapped = egui::RawInput {
        events: vec![key(true), key(false)],
        ..Default::default()
    };
    let _ = crate::test_frame::run_pass(&ctx, tapped, |ctx| app.handle_input(ctx));
    assert!(down(&app, kbd::ENTER));
}

#[test]
fn the_power_switch_changes_nothing_yet() {
    let mut app = test_app();
    let running = app.running;
    app.apply_scene_actions(&[
        Action::Press(Part::PowerSwitch),
        Action::Release(Part::PowerSwitch),
    ]);
    assert_eq!(app.running, running);
    assert_eq!(app.scene_key, None);
}
