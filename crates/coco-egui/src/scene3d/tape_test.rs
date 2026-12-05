use super::*;
use crate::scene3d::transport::SUPPLY;

const EPSILON: f32 = 1e-5;
/// How close a counter reading must come: a whole byte of tape is 0.0014
/// counts, and the tests' head positions round to bytes.
const COUNTER_EPSILON: f32 = 2e-3;
/// One 60 Hz frame.
const FRAME: f32 = 1.0 / 60.0;
const KEY_PRESS: f32 = 0.125;
const DOOR: f32 = 0.5;
/// Counts per second of play, as the CCR-81's clips give it.
const COUNTS_PER_PLAY_SECOND: f32 = 0.25;
/// Bytes of tape a second (`NOMINAL_BYTES_PER_SECOND`): 894 886 Hz over
/// 4 992 cycles a byte.
const BYTES_PER_SECOND: f64 = 894_886.0 / 4_992.0;

/// Timings shaped like the CCR-81's: the take-up reel turns twice per
/// play loop, the supply reel once, and winding turns the take-up reel
/// six times as fast as play.
const TIMINGS: TransportTimings = TransportTimings {
    key_press: [KEY_PRESS; KEYS],
    door: DOOR,
    reel_loop_turns: [1.0, 2.0],
    play: [0.25, 0.5],
    rewind: [-2.0, -3.0],
    fast_forward: [2.0, 3.0],
    counts_per_play_second: COUNTS_PER_PLAY_SECOND,
};
/// How many times play speed winding runs (take-up rates 3 and 0.5).
const WIND_SPEED: f64 = 6.0;

/// A tape in the deck, motor off, the head `seconds` of play in.
fn loaded_at(seconds: f64) -> TapeState {
    TapeState {
        loaded: true,
        motor: false,
        recording: false,
        position: bytes(seconds),
    }
}

/// The tape bytes `seconds` of play take.
fn bytes(seconds: f64) -> usize {
    (seconds * BYTES_PER_SECOND).round() as usize
}

/// What the counter reads with the head at `position`.
fn reading(position: usize) -> f32 {
    (position as f64 / BYTES_PER_SECOND) as f32 * COUNTS_PER_PLAY_SECOND
}

fn advance(tape: &mut Tape, state: TapeState) -> TransportPose {
    tape.advance(FRAME, state, Some(&TIMINGS))
}

/// A tape whose first frame drew `state`.
fn started(state: TapeState) -> Tape {
    let mut tape = Tape::default();
    advance(&mut tape, state);
    tape
}

fn down(key: usize) -> [f32; KEYS] {
    let mut keys = [0.0; KEYS];
    keys[key] = KEY_PRESS;
    keys
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < EPSILON
}

fn close_reading(a: f32, b: f32) -> bool {
    (a - b).abs() < COUNTER_EPSILON
}

#[test]
fn before_the_scene_loads_the_transport_rests() {
    let mut tape = Tape::default();
    let pose = tape.advance(FRAME, loaded_at(10.0), None);
    assert_eq!(pose, TransportPose::REST);
    assert!(!tape.moving());
}

#[test]
fn the_first_frame_puts_a_loaded_deck_where_it_belongs() {
    let state = loaded_at(400.0);
    let mut tape = Tape::default();
    let pose = advance(&mut tape, state);
    assert_eq!(pose.keys, down(PLAY));
    assert_eq!(pose.door, 0.0);
    assert!(!pose.eject_tap);
    assert!(pose.cassette);
    assert_eq!(pose.reels, [0.0; REELS]);
    assert!(close(pose.counter, reading(state.position)));
    assert!(close_reading(pose.counter, 100.0), "{}", pose.counter);
    assert!(!tape.moving());
}

#[test]
fn the_first_frame_opens_an_empty_deck_without_a_cassette() {
    let mut tape = Tape::default();
    let pose = advance(&mut tape, TapeState::default());
    assert_eq!(pose.keys, [0.0; KEYS]);
    assert_eq!(pose.door, DOOR);
    assert!(!pose.eject_tap);
    assert!(!pose.cassette);
    assert!(!tape.moving());
}

#[test]
fn ejecting_taps_stop_eject_opens_the_door_then_drops_the_cassette() {
    let mut tape = started(loaded_at(0.0));
    let pose = advance(&mut tape, TapeState::default());
    assert!(close(pose.door, FRAME));
    assert!(pose.eject_tap, "the door's clip taps STOP/EJECT");
    assert!(close(pose.keys[PLAY], KEY_PRESS - FRAME), "PLAY comes up");
    assert!(pose.cassette, "the cassette rides out on the door");
    assert!(tape.moving());
    let pose = tape.advance(DOOR, TapeState::default(), Some(&TIMINGS));
    assert_eq!(pose.door, DOOR);
    assert!(!pose.eject_tap, "the tap ends as the door opens fully");
    assert_eq!(pose.keys, [0.0; KEYS]);
    assert!(!pose.cassette, "taken out once the door is open");
    assert!(!tape.moving());
    let pose = advance(&mut tape, TapeState::default());
    assert!(!pose.eject_tap, "the open door taps nothing");
}

#[test]
fn inserting_shuts_the_door_with_the_cassette_then_presses_play() {
    let mut tape = started(TapeState::default());
    let pose = advance(&mut tape, loaded_at(0.0));
    assert!(close(pose.door, DOOR - FRAME));
    assert!(!pose.eject_tap, "shutting taps nothing");
    assert!(pose.cassette);
    assert_eq!(pose.keys, [0.0; KEYS], "PLAY waits for the door");
    let pose = tape.advance(DOOR - 2.0 * FRAME, loaded_at(0.0), Some(&TIMINGS));
    assert!(close(pose.door, FRAME));
    assert_eq!(pose.keys, [0.0; KEYS], "the door still swings");
    let pose = advance(&mut tape, loaded_at(0.0));
    assert_eq!(pose.door, 0.0);
    assert!(close(pose.keys[PLAY], FRAME), "pressed as the door shuts");
    assert!(tape.moving());
    let pose = tape.advance(KEY_PRESS, loaded_at(0.0), Some(&TIMINGS));
    assert_eq!(pose.keys, down(PLAY));
    assert!(!tape.moving());
}

#[test]
fn a_door_turned_back_mid_swing_shuts_from_where_it_was() {
    let mut tape = started(loaded_at(0.0));
    tape.advance(0.2, TapeState::default(), Some(&TIMINGS));
    let pose = tape.advance(0.05, loaded_at(0.0), Some(&TIMINGS));
    assert!(close(pose.door, 0.15));
    assert!(!pose.eject_tap);
}

#[test]
fn the_reels_turn_at_play_speed_while_rem_runs_the_motor() {
    let state = TapeState {
        motor: true,
        ..loaded_at(0.0)
    };
    let mut tape = started(state);
    let pose = tape.advance(1.0, state, Some(&TIMINGS));
    // A quarter turn of the one-turn loop; half a turn of the two-turn one.
    assert!(close(pose.reels[SUPPLY], 0.25));
    assert!(close(pose.reels[TAKE_UP], 0.25));
    assert!(tape.moving());
    let pose = tape.advance(1.0, loaded_at(0.0), Some(&TIMINGS));
    assert!(close(pose.reels[SUPPLY], 0.25), "the motor stopped");
    assert!(!tape.moving());
}

#[test]
fn reel_phases_wrap_around_their_loop() {
    let state = TapeState {
        motor: true,
        ..loaded_at(0.0)
    };
    let mut tape = started(state);
    let pose = tape.advance(5.0, state, Some(&TIMINGS));
    assert!(close(pose.reels[SUPPLY], 0.25));
    assert!(close(pose.reels[TAKE_UP], 0.25));
}

#[test]
fn the_motor_turns_nothing_without_a_tape() {
    let state = TapeState {
        motor: true,
        ..TapeState::default()
    };
    let mut tape = started(state);
    let pose = tape.advance(1.0, state, Some(&TIMINGS));
    assert_eq!(pose.reels, [0.0; REELS]);
    assert!(!tape.moving());
}

#[test]
fn record_goes_down_with_play_while_recording() {
    let recording = TapeState {
        motor: true,
        recording: true,
        ..loaded_at(0.0)
    };
    let mut tape = started(loaded_at(0.0));
    let pose = tape.advance(KEY_PRESS, recording, Some(&TIMINGS));
    let mut keys = down(PLAY);
    keys[RECORD] = KEY_PRESS;
    assert_eq!(pose.keys, keys);
}

#[test]
fn a_rewind_winds_the_counter_back_with_rewind_down() {
    let mut tape = started(loaded_at(12.0));
    let pose = tape.advance(1.0, loaded_at(0.0), Some(&TIMINGS));
    let wound = 6.0 * COUNTS_PER_PLAY_SECOND;
    assert!(close_reading(pose.counter, wound), "{}", pose.counter);
    assert_eq!(pose.keys[REWIND], KEY_PRESS);
    assert_eq!(pose.keys[PLAY], 0.0);
    // The rewind loop's rates: −2 and −3 turns a second.
    assert!(close(pose.reels[SUPPLY], 0.0));
    assert!(close(pose.reels[TAKE_UP], 0.5));
    assert!(tape.moving());
    let pose = tape.advance(1.0, loaded_at(0.0), Some(&TIMINGS));
    assert_eq!(pose.counter, 0.0, "the wind reached the head");
    assert_eq!(pose.keys[REWIND], KEY_PRESS, "this frame still wound");
    let pose = tape.advance(1.0, loaded_at(0.0), Some(&TIMINGS));
    assert_eq!(pose.keys, down(PLAY));
    assert!(!tape.moving());
}

#[test]
fn a_seek_ahead_fast_forwards_the_counter() {
    let mut tape = started(loaded_at(0.0));
    // Short enough to wind at the deck's own speed.
    let pose = advance(&mut tape, loaded_at(10.0));
    let wound = (WIND_SPEED * f64::from(FRAME)) as f32 * COUNTS_PER_PLAY_SECOND;
    assert!(close_reading(pose.counter, wound), "{}", pose.counter);
    assert_eq!(pose.keys[FAST_FORWARD], FRAME);
    assert_eq!(pose.keys[PLAY], KEY_PRESS - FRAME);
}

#[test]
fn a_long_wind_speeds_up_to_end_in_about_the_wind_time() {
    let gap = 2_000.0;
    let mut tape = started(loaded_at(gap));
    let pose = tape.advance(0.5, loaded_at(0.0), Some(&TIMINGS));
    let shown = gap - gap / WIND_SECONDS * 0.5;
    let expected = shown as f32 * COUNTS_PER_PLAY_SECOND;
    assert!((pose.counter - expected).abs() < 0.01, "{}", pose.counter);
    // The reels speed up as much as the counter.
    let speedup = gap / WIND_SECONDS / WIND_SPEED;
    let take_up = (-3.0 * speedup * 0.5 / 2.0).rem_euclid(1.0) as f32;
    assert!((pose.reels[TAKE_UP] - take_up).abs() < 1e-3);
}

#[test]
fn the_head_s_move_while_the_motor_ran_last_frame_does_not_wind() {
    let running = TapeState {
        motor: true,
        ..loaded_at(10.0)
    };
    let mut tape = started(running);
    let stopped = loaded_at(10.5);
    let pose = advance(&mut tape, stopped);
    assert!(close(pose.counter, reading(stopped.position)));
    assert_eq!(pose.keys, down(PLAY));
}

#[test]
fn a_finished_recording_settles_without_a_wind() {
    let recording = TapeState {
        recording: true,
        ..loaded_at(10.0)
    };
    let mut tape = started(recording);
    let landed = loaded_at(9.9);
    let pose = advance(&mut tape, landed);
    assert!(close(pose.counter, reading(landed.position)));
    assert_eq!(pose.keys[REWIND], 0.0);
    assert!(
        close(pose.keys[RECORD], KEY_PRESS - FRAME),
        "RECORD comes up"
    );
    let pose = tape.advance(KEY_PRESS, landed, Some(&TIMINGS));
    assert_eq!(pose.keys, down(PLAY), "PLAY stays down alone");
}

#[test]
fn without_a_play_rate_the_counter_jumps_to_the_head() {
    let timings = TransportTimings {
        play: [0.0; REELS],
        ..TIMINGS
    };
    let mut tape = Tape::default();
    tape.advance(FRAME, loaded_at(10.0), Some(&timings));
    let pose = tape.advance(FRAME, loaded_at(0.0), Some(&timings));
    assert_eq!(pose.counter, 0.0);
    assert_eq!(pose.keys[REWIND], 0.0);
}

#[test]
fn without_a_wind_rate_the_counter_jumps_to_the_head() {
    let timings = TransportTimings {
        rewind: [0.0; REELS],
        ..TIMINGS
    };
    let mut tape = Tape::default();
    tape.advance(FRAME, loaded_at(10.0), Some(&timings));
    let pose = tape.advance(FRAME, loaded_at(0.0), Some(&timings));
    assert_eq!(pose.counter, 0.0);
    assert_eq!(pose.keys[REWIND], 0.0);
    assert_eq!(pose.reels, [0.0; REELS]);
}

#[test]
fn an_open_door_lets_the_counter_follow_the_head() {
    let mut tape = started(TapeState::default());
    let state = TapeState {
        position: bytes(40.0),
        ..TapeState::default()
    };
    let pose = advance(&mut tape, state);
    assert!(close(pose.counter, reading(state.position)));
    assert!(!pose.eject_tap, "the open door taps nothing");
}

#[test]
fn a_negative_frame_time_moves_nothing() {
    let mut tape = started(loaded_at(0.0));
    let pose = tape.advance(-1.0, TapeState::default(), Some(&TIMINGS));
    assert_eq!(pose.door, 0.0);
    assert_eq!(pose.keys, down(PLAY));
}
