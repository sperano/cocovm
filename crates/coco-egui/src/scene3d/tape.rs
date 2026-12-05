//! The CCR-81's transport on the UI side: what the emulated cassette deck
//! does, as the recorder's keys, door, reels and counter show it
//! (`transport.rs` names the clips that pose them).
//!
//! The emulated deck has no keys: its tape moves whenever the motor runs,
//! as a real deck does with PLAY latched and the computer's REM relay
//! switching the motor. So, once its door is shut on a tape, PLAY stays
//! down, and RECORD with it while a recording is under way; the reels turn
//! while REM runs the motor. Ejecting the tape taps STOP/EJECT and swings
//! the door open (`Door eject`); the cassette goes once the door is open,
//! and a new one comes in as the door shuts. The counter reads the head's
//! position as play time ([`NOMINAL_BYTES_PER_SECOND`]) on the counter's
//! scale, so a rewound tape reads 000. The menus' rewind and seek move the
//! head at once; the counter winds to it instead, REWIND or FAST-F down
//! and the reels on their wind loops, at the deck's own speed or faster
//! for a long wind ([`WIND_SECONDS`]). Clips run at their own speed, and
//! the first frame draws everything where it belongs, with no motion.

use coco_core::cassette::NOMINAL_BYTES_PER_SECOND;

use super::transport::{
    FAST_FORWARD, KEYS, PLAY, RECORD, REELS, REWIND, ReelRates, TAKE_UP, TransportPose,
    TransportTimings,
};

/// About how long the counter takes to wind a long way: a wind that
/// would take longer at the deck's speed goes faster, so that what is
/// left takes this long.
pub const WIND_SECONDS: f64 = 2.0;

/// What the emulated cassette deck does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TapeState {
    /// Whether a tape is mounted.
    pub loaded: bool,
    /// Whether the REM relay runs the motor.
    pub motor: bool,
    /// Whether a recording is under way.
    pub recording: bool,
    /// The head's position on the tape, in bytes.
    pub position: usize,
}

/// Which way the counter winds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Rewind,
    FastForward,
}

/// A wind this frame: which way, and how many times the deck's own speed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Wind {
    way: Way,
    speedup: f32,
}

/// What the transport draws, once it has timings.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drawn {
    keys: [f32; KEYS],
    door: f32,
    /// Whether the door last moved open: its STOP/EJECT tap shows.
    opening: bool,
    reels: [f32; REELS],
    /// The play time the counter shows, in seconds of tape.
    shown: f64,
    /// Whether the tape ran last frame (the motor or a recording): the
    /// head's move since then is the tape's, and a finished recording
    /// settles the head where it landed, so neither winds.
    ran: bool,
}

/// The transport's motion.
#[derive(Debug, Default)]
pub struct Tape {
    /// `None` until a frame has timings (the scene loaded).
    drawn: Option<Drawn>,
    moving: bool,
}

impl Tape {
    /// Moves the transport `seconds` on toward what `state` shows, with
    /// clips that run as `timings` says (`None` before the scene loads:
    /// the rest pose); how the renderer draws it.
    pub fn advance(
        &mut self,
        seconds: f32,
        state: TapeState,
        timings: Option<&TransportTimings>,
    ) -> TransportPose {
        let Some(timings) = timings else {
            self.moving = false;
            return TransportPose::REST;
        };
        let first = self.drawn.is_none();
        let step = if first {
            f32::INFINITY
        } else {
            seconds.max(0.0)
        };
        let drawn = self.drawn.get_or_insert(Drawn {
            keys: [0.0; KEYS],
            door: 0.0,
            opening: false,
            reels: [0.0; REELS],
            shown: play_seconds(state.position),
            ran: false,
        });
        let door_target = if state.loaded { 0.0 } else { timings.door };
        swing_door(drawn, door_target, step, first);
        let ready = state.loaded && drawn.door == 0.0;
        let runs = state.motor || state.recording;
        let still = first || !ready || runs || drawn.ran;
        drawn.ran = runs;
        let wind = wind_counter(drawn, state.position, timings, step, still);
        let keys = key_targets(timings, ready, state.recording, wind);
        for (key, target) in drawn.keys.iter_mut().zip(keys) {
            *key = approach(*key, target, step);
        }
        let keys_moving = drawn.keys != keys;
        let rates = reel_rates(timings, ready, state.motor, wind);
        turn_reels(drawn, timings, rates, step);
        self.moving = keys_moving
            || drawn.door != door_target
            || wind.is_some()
            || rates.iter().any(|&rate| rate != 0.0);
        TransportPose {
            keys: drawn.keys,
            door: drawn.door,
            eject_tap: drawn.opening,
            reels: drawn.reels,
            counter: (drawn.shown * f64::from(timings.counts_per_play_second)) as f32,
            cassette: state.loaded || drawn.door < timings.door,
        }
    }

    /// Whether the last [`Self::advance`] left something moving: the view
    /// asks for another frame meanwhile.
    pub fn moving(&self) -> bool {
        self.moving
    }
}

/// The play time, in seconds, of the tape up to `position`.
fn play_seconds(position: usize) -> f64 {
    position as f64 / NOMINAL_BYTES_PER_SECOND
}

/// `value` moved `step` toward `target`, not past it.
fn approach(value: f32, target: f32, step: f32) -> f32 {
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

/// Swings the door `step` seconds of its clip toward `target`; the first
/// frame puts it there with no tap, and the tap ends once the door is there.
fn swing_door(drawn: &mut Drawn, target: f32, step: f32, first: bool) {
    let opening = !first && drawn.door < target;
    drawn.door = approach(drawn.door, target, step);
    drawn.opening = opening && drawn.door != target;
}

/// Winds the counter `step` seconds toward the head at `position`; it
/// follows the head at once when `still` (the first frame, the door not
/// shut on a tape, the tape running this frame or the last) or when the
/// clips give no wind speed. The wind it made, if any.
fn wind_counter(
    drawn: &mut Drawn,
    position: usize,
    timings: &TransportTimings,
    step: f32,
    still: bool,
) -> Option<Wind> {
    let target = play_seconds(position);
    let gap = target - drawn.shown;
    if gap == 0.0 {
        return None;
    }
    let (way, rates) = if gap < 0.0 {
        (Way::Rewind, timings.rewind)
    } else {
        (Way::FastForward, timings.fast_forward)
    };
    let play = timings.play[TAKE_UP];
    let speed = f64::from((rates[TAKE_UP] / play).abs());
    if still || !speed.is_finite() || speed == 0.0 {
        drawn.shown = target;
        return None;
    }
    let fast = (gap.abs() / WIND_SECONDS).max(speed);
    let moved = (fast * f64::from(step)).min(gap.abs());
    drawn.shown += moved.copysign(gap);
    Some(Wind {
        way,
        speedup: (fast / speed) as f32,
    })
}

/// Each key's press clip time where it rests: PLAY down once the door
/// is shut on a tape (`ready`), RECORD with it while `recording`, and
/// REWIND or FAST-F alone during a `wind`.
fn key_targets(
    timings: &TransportTimings,
    ready: bool,
    recording: bool,
    wind: Option<Wind>,
) -> [f32; KEYS] {
    let mut down = [false; KEYS];
    match wind.map(|wind| wind.way) {
        Some(Way::Rewind) => down[REWIND] = true,
        Some(Way::FastForward) => down[FAST_FORWARD] = true,
        None => {
            down[PLAY] = ready;
            down[RECORD] = ready && recording;
        }
    }
    std::array::from_fn(|key| {
        if down[key] {
            timings.key_press[key]
        } else {
            0.0
        }
    })
}

/// How fast the reels turn, in turns a second: none until the door is
/// shut on a tape (`ready`), on their wind loops (sped up) during a
/// `wind`, else at play speed while the `motor` runs.
fn reel_rates(
    timings: &TransportTimings,
    ready: bool,
    motor: bool,
    wind: Option<Wind>,
) -> ReelRates {
    match wind {
        _ if !ready => [0.0; REELS],
        Some(Wind {
            way: Way::Rewind,
            speedup,
        }) => timings.rewind.map(|rate| rate * speedup),
        Some(Wind {
            way: Way::FastForward,
            speedup,
        }) => timings.fast_forward.map(|rate| rate * speedup),
        None if motor => timings.play,
        None => [0.0; REELS],
    }
}

/// Turns each reel `step` seconds on at `rates`, as a phase of its play
/// loop; a reel without a loop stays put.
fn turn_reels(drawn: &mut Drawn, timings: &TransportTimings, rates: ReelRates, step: f32) {
    if !step.is_finite() {
        return;
    }
    for reel in 0..REELS {
        let turns = timings.reel_loop_turns[reel];
        if turns != 0.0 {
            let phase = drawn.reels[reel] + rates[reel] * step / turns;
            drawn.reels[reel] = phase.rem_euclid(1.0);
        }
    }
}

#[cfg(test)]
#[path = "tape_test.rs"]
mod tests;
