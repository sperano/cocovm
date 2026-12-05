//! The CCR-81's transport in time: the view poses it from the timings
//! the renderer published, and asks for frames while it moves.

use glam::Vec3;

use super::input_tests::Pointer;
use super::tests::coco3;
use crate::scene3d::orbit::SceneGeometry;
use crate::scene3d::transport::{KEYS, REELS, TransportTimings};

/// A frame past every clip.
const PAST_THE_CLIPS: f64 = 2.0;

/// Timings whose reels turn while the motor runs.
const TIMINGS: TransportTimings = TransportTimings {
    key_press: [0.125; KEYS],
    door: 0.5,
    reel_loop_turns: [1.0; REELS],
    play: [0.5; REELS],
    rewind: [-3.0; REELS],
    fast_forward: [3.0; REELS],
    counts_per_play_second: 0.25,
};

fn geometry(transport: Option<TransportTimings>) -> SceneGeometry {
    SceneGeometry {
        bounds: Some((Vec3::splat(-1.0), Vec3::splat(1.0))),
        screen: None,
        pick: None,
        transport,
    }
}

/// A view on a scene with `transport`, its tape loaded and settled.
fn pointer(transport: Option<TransportTimings>) -> Pointer {
    let mut pointer = Pointer::opened(&coco3(), geometry(transport));
    pointer.machine.tape.loaded = true;
    pointer.frame(Vec::new());
    pointer.frame_after(PAST_THE_CLIPS, Vec::new());
    pointer
}

#[test]
fn the_transport_moves_while_rem_runs_the_motor_and_rests_after() {
    let mut pointer = pointer(Some(TIMINGS));
    assert!(!pointer.view.tape.moving(), "settled with PLAY down");
    pointer.machine.tape.motor = true;
    pointer.frame(Vec::new());
    assert!(pointer.view.tape.moving(), "the reels turn");
    pointer.machine.tape.motor = false;
    pointer.frame(Vec::new());
    assert!(!pointer.view.tape.moving());
}

#[test]
fn before_the_renderer_publishes_timings_nothing_moves() {
    let mut pointer = pointer(None);
    pointer.machine.tape.motor = true;
    pointer.frame(Vec::new());
    assert!(!pointer.view.tape.moving());
}
