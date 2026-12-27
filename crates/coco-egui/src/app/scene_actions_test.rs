use coco_core::keyboard::{self as kbd, Pos};
use eframe::egui;

use crate::rom_load::load_default_rom;
use crate::scene3d::{
    Action, DriveStates, JoystickStates, Part, PortState, TEST_KEY, TapeState, TestPointer,
};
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

/// One frame pressing the Reset 3D view hotkey's default, ⌘0.
fn reset_view_pressed() -> egui::RawInput {
    egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::Num0,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
        ..Default::default()
    }
}

#[test]
fn the_reset_view_hotkey_resets_the_3d_camera_and_not_the_machine() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut pointer = TestPointer::holding_a_key();
    // Let go, the drag turns the camera off the framing.
    pointer.view.let_go();
    let framed = pointer.orbit();
    pointer.drag_on();
    assert_ne!(pointer.orbit(), framed);
    pointer.ready();
    assert!(!pointer.view.hint().dismissed(), "turned while loading");
    app.scene_3d = Some(pointer.view);
    let output =
        crate::test_frame::run_pass(&ctx, reset_view_pressed(), |ctx| app.handle_input(ctx));
    pointer.view = app.scene_3d.take().expect("the view stays open");
    assert!(pointer.view.controls().resetting());
    assert!(pointer.view.hint().dismissed());
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .repaint_delay
            .is_zero()
    );
    let zero = kbd::char_key('0').unwrap().0;
    assert!(!down(&app, zero), "consumed before the matrix");
}

#[test]
fn the_reset_view_hotkey_in_the_flat_view_does_not_reach_the_machine() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.scene_3d = None;
    let _ = crate::test_frame::run_pass(&ctx, reset_view_pressed(), |ctx| app.handle_input(ctx));
    let zero = kbd::char_key('0').unwrap().0;
    assert!(!down(&app, zero));
}

/// A RAM byte the ROM leaves alone before the switch is flipped.
const MARK_ADDR: u16 = 0x0600;
const MARK: u8 = 0xA5;

#[test]
fn the_power_switch_turns_a_running_machine_off_and_its_release_changes_nothing() {
    let mut app = test_app();
    app.set_running(true);
    app.poke_bytes(MARK_ADDR, &[MARK]).unwrap();
    app.apply_scene_actions(&[Action::Press(Part::PowerSwitch)]);
    assert!(!app.is_running());
    app.apply_scene_actions(&[Action::Release(Part::PowerSwitch)]);
    assert!(!app.is_running());
    assert_eq!(app.peek_bytes(MARK_ADDR, 1)[0], MARK, "off keeps RAM");
}

#[test]
fn the_power_switch_turns_a_stopped_machine_on_from_cold() {
    let mut app = test_app();
    app.set_running(false);
    app.poke_bytes(MARK_ADDR, &[MARK]).unwrap();
    app.apply_scene_actions(&[
        Action::Press(Part::PowerSwitch),
        Action::Release(Part::PowerSwitch),
    ]);
    assert!(app.is_running());
    assert_eq!(app.peek_bytes(MARK_ADDR, 1)[0], 0, "on clears RAM");
}

#[test]
fn the_power_switch_leaves_a_suspended_machine_alone() {
    let mut app = test_app();
    app.set_running(false);
    app.suspended = true;
    app.poke_bytes(MARK_ADDR, &[MARK]).unwrap();
    app.apply_scene_actions(&[Action::Press(Part::PowerSwitch)]);
    assert!(!app.is_running());
    assert_eq!(app.peek_bytes(MARK_ADDR, 1)[0], MARK);
}

/// A 2K ROM pak image in a scratch directory named `name`.
fn rom_pak(name: &str) -> (crate::machine_def::tests::TempDir, std::path::PathBuf) {
    /// A ROM pak's smallest common size.
    const ROM_PAK_LEN: usize = 2048;
    let dir = crate::machine_def::tests::TempDir::new(name);
    let path = dir.path().join("game.ccc");
    std::fs::write(&path, vec![0x39u8; ROM_PAK_LEN]).unwrap();
    (dir, path)
}

#[test]
fn the_scene_port_reads_what_the_machine_s_port_holds() {
    let mut app = test_app();
    assert_eq!(app.scene_port(), PortState::Empty);
    let (_dir, path) = rom_pak("scene-port");
    app.insert_cartridge(path);
    assert_eq!(app.scene_port(), PortState::ROMPak);
    app.insert_multipak();
    assert_eq!(app.scene_port(), PortState::Other);
}

#[test]
fn a_slid_in_pak_is_inserted_into_the_empty_port() {
    let mut app = test_app();
    let (_dir, path) = rom_pak("scene-insert");
    app.apply_scene_actions(&[Action::InsertCartridge(path.clone())]);
    assert_eq!(app.scene_port(), PortState::ROMPak);
    assert_eq!(app.cart_path, Some(path));
}

#[test]
fn a_slid_in_pak_leaves_a_port_filled_meanwhile_alone() {
    let mut app = test_app();
    app.insert_multipak();
    let (_dir, path) = rom_pak("scene-insert-taken");
    app.apply_scene_actions(&[Action::InsertCartridge(path)]);
    assert_eq!(app.scene_port(), PortState::Other);
    assert_eq!(app.cart_path, None);
}

#[test]
fn a_refused_pak_reports_and_leaves_the_port_empty() {
    let mut app = test_app();
    let (dir, _) = rom_pak("scene-insert-refused");
    let missing = dir.path().join("missing.ccc");
    app.apply_scene_actions(&[Action::InsertCartridge(missing.clone())]);
    assert_eq!(app.scene_port(), PortState::Empty);
    let error = app.cart_error.clone().expect("the failed load is reported");
    assert!(
        error.starts_with(&format!("could not read {}", missing.display())),
        "{error}"
    );
}

#[test]
fn a_slid_out_pak_is_ejected() {
    let mut app = test_app();
    let (_dir, path) = rom_pak("scene-eject");
    app.insert_cartridge(path);
    app.apply_scene_actions(&[Action::EjectCartridge]);
    assert_eq!(app.scene_port(), PortState::Empty);
    assert_eq!(app.cart_path, None);
}

#[test]
fn a_slid_out_pak_leaves_a_port_swapped_meanwhile_alone() {
    let mut app = test_app();
    app.insert_multipak();
    app.apply_scene_actions(&[Action::EjectCartridge]);
    assert_eq!(app.scene_port(), PortState::Other);
}

#[test]
fn a_pak_picked_without_a_3d_view_goes_nowhere() {
    let mut app = test_app();
    let (_dir, path) = rom_pak("scene-pick-flat");
    app.slide_in_cartridge(path);
    assert_eq!(app.scene_port(), PortState::Empty);
}

#[test]
fn without_a_controller_the_drives_are_empty_and_dark() {
    let mut app = test_app();
    assert_eq!(app.scene_drives(), DriveStates::default());
}

#[test]
fn the_drives_show_their_disks_and_the_selected_drive_s_motor() {
    use coco_core::cart::Cartridge;
    use coco_core::fdc::{JVCDisk, dskreg};
    /// The FD-502's drive-select latch (`DSKREG`).
    const DSKREG: u16 = 0xFF40;
    let mut app = test_app();
    app.insert_disk_controller(Default::default()).unwrap();
    let cart = app.machine.bus.cart.as_disk_cart().unwrap();
    cart.insert_disk(1, JVCDisk::from_bytes(Vec::new()).unwrap());
    cart.write(DSKREG, dskreg::DRIVE0 | dskreg::MOTOR_ON);
    let mut expected = DriveStates::default();
    expected.loaded[1] = true;
    expected.lit[0] = true;
    assert_eq!(app.scene_drives(), expected);
    // Selected with its motor off, the drive stays dark.
    let cart = app.machine.bus.cart.as_disk_cart().unwrap();
    cart.write(DSKREG, dskreg::DRIVE0);
    expected.lit[0] = false;
    assert_eq!(app.scene_drives(), expected);
}

#[test]
fn without_a_tape_the_deck_is_empty_and_its_motor_off() {
    let app = test_app();
    assert_eq!(app.scene_tape(), TapeState::default());
}

#[test]
fn the_deck_shows_its_tape_head_rem_motor_and_recording() {
    /// PIA1's side A control register, whose CA2 is the REM relay.
    const CRA: u8 = 1;
    /// CA2 a set/reset output, raised (`pia_test.rs`).
    const CA2_HIGH: u8 = 0x3C;
    /// A DAC level away from the deck's idle one.
    const DAC_LEVEL: u8 = 40;
    let mut app = test_app();
    app.machine.bus.cassette.insert_tape(vec![0x55; 10]);
    app.machine.bus.cassette.seek(4);
    let expected = TapeState {
        loaded: true,
        motor: false,
        recording: false,
        position: 4,
    };
    assert_eq!(app.scene_tape(), expected);
    app.machine.bus.pia1.write(CRA, CA2_HIGH);
    app.machine.bus.cassette.record_dac(DAC_LEVEL, true);
    let tape = app.scene_tape();
    assert!(tape.motor, "REM runs the motor");
    assert!(tape.recording, "a capture is under way");
}

#[test]
fn the_joysticks_start_centered_with_their_buttons_up() {
    let app = test_app();
    assert_eq!(app.scene_joysticks(), JoystickStates::CENTERED);
}

#[test]
fn the_joysticks_show_each_port_s_pots_and_first_button() {
    use coco_core::joystick::{AXIS_X, AXIS_Y, LEFT, POT_MAX, RIGHT};
    /// A pot reading off center and off either end.
    const POT: u16 = 300;
    let mut app = test_app();
    let joysticks = &mut app.machine.bus.joysticks;
    joysticks.set_pot(LEFT, AXIS_X, POT);
    joysticks.set_pot(LEFT, AXIS_Y, POT_MAX);
    joysticks.set_button(LEFT, 0, true);
    // The second button is no Deluxe Joystick's: it shows nothing.
    joysticks.set_button(RIGHT, 1, true);
    let mut expected = JoystickStates::CENTERED;
    expected.pots[LEFT] = [POT, POT_MAX];
    expected.fire[LEFT] = true;
    assert_eq!(app.scene_joysticks(), expected);
}
