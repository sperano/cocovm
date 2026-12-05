//! What the FD-502's drives hold and light reaches the 3D view's renderer
//! each frame: a door swings shut over a disk going in and open again
//! once it is ejected, and a drive's LED follows its motor
//! (`window_highlight_test` covers the renderer drawing them).

use coco_core::cart::Cartridge;
use coco_core::fdc::{JVCDisk, dskreg};

use super::harness::*;

/// The FD-502's drive-select latch (`DSKREG`, `$FF40`).
const DSKREG: u16 = 0xFF40;
/// More frames than any door swing takes at the harness's frame rate.
const MAX_SWING_FRAMES: usize = 240;

/// A CoCo 3 with the FD-502 in its slot: the 3D view has the drives.
fn with_fd502() -> crate::machine_def::MachineDef {
    let text = "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n\
        variant = \"coco3\"\ndisplay = \"rgb\"\n\
        [peripherals.cartridge]\nkind = \"fd502\"\n";
    toml::from_str(text).unwrap()
}

/// How far open drive 0's door is drawn and whether drive 0 and drive 1
/// are lit, once the last frame's callbacks are prepared.
fn rendered(harness: &AppHarness, (host, device, queue): &Gpu) -> (f32, [bool; 2]) {
    let shapes = harness.output().shapes.clone();
    let poses = crate::scene3d::test_prepared_drives(host, device, queue, &harness.ctx, shapes);
    let [pose] = poses[..] else {
        panic!("one 3D window: {poses:?}")
    };
    (pose.open[0], [pose.lit[0], pose.lit[1]])
}

/// Steps until drive 0's door is drawn `open`; panics if it never is.
fn step_until_door(harness: &mut AppHarness, gpu: &Gpu, open: f32) {
    for _ in 0..MAX_SWING_FRAMES {
        if rendered(harness, gpu).0 == open {
            return;
        }
        harness.step();
    }
    panic!(
        "the door never reached {open}: {:?}",
        rendered(harness, gpu)
    );
}

#[test]
fn a_disk_going_in_swings_the_door_shut_and_its_eject_swings_it_open() {
    let mut harness = harness_with_fd502();
    let gpu = open_3d_of(&mut harness, &with_fd502());
    assert_eq!(
        rendered(&harness, &gpu),
        (1.0, [false, false]),
        "empty: open"
    );
    let cart = harness.state_mut().machine.bus.cart.as_disk_cart().unwrap();
    cart.insert_disk(0, JVCDisk::from_bytes(Vec::new()).unwrap());
    harness.step();
    let (swinging, _) = rendered(&harness, &gpu);
    assert!(swinging > 0.0 && swinging < 1.0, "mid-swing: {swinging}");
    step_until_door(&mut harness, &gpu, 0.0);
    harness.state_mut().eject_disk(0);
    harness.step();
    let (swinging, _) = rendered(&harness, &gpu);
    assert!(swinging > 0.0 && swinging < 1.0, "mid-swing: {swinging}");
    step_until_door(&mut harness, &gpu, 1.0);
}

#[test]
fn the_selected_drive_lights_while_its_motor_runs() {
    let mut harness = harness_with_fd502();
    let gpu = open_3d_of(&mut harness, &with_fd502());
    // Paused, so the ROM does not rewrite the latch between frames.
    harness.state_mut().set_running(false);
    let cart = harness.state_mut().machine.bus.cart.as_disk_cart().unwrap();
    cart.write(DSKREG, dskreg::DRIVE1 | dskreg::MOTOR_ON);
    harness.step();
    assert_eq!(rendered(&harness, &gpu).1, [false, true]);
    let cart = harness.state_mut().machine.bus.cart.as_disk_cart().unwrap();
    cart.write(DSKREG, dskreg::DRIVE1);
    harness.step();
    assert_eq!(rendered(&harness, &gpu).1, [false, false], "motor off");
}
