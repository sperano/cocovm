//! The FD-502 drive doors on the UI side: each door follows whether its
//! drive holds a disk, swinging open over [`SWING_SECONDS`] once the disk
//! is ejected and shut once one is inserted, from whatever mounted or
//! ejected it (the 3D view's disk picker, the menus, the control
//! protocol). The first frame draws every door where it belongs, with no
//! swing.

use super::drives::DRIVES;

/// How long a door takes to swing open or shut.
pub const SWING_SECONDS: f32 = 0.6;

/// The drive doors' swings.
#[derive(Debug, Default)]
pub struct Doors {
    /// How far each door has swung open, linearly: 0 shut, 1 open;
    /// `None` before the first frame.
    progress: Option<[f32; DRIVES]>,
}

impl Doors {
    /// Swings each door `seconds` further toward open for an empty drive
    /// and shut for a `loaded` one; how far open each door is drawn,
    /// eased in and out (smoothstep).
    pub fn advance(&mut self, seconds: f32, loaded: [bool; DRIVES]) -> [f32; DRIVES] {
        let target = targets(loaded);
        let progress = self.progress.get_or_insert(target);
        let step = seconds.max(0.0) / SWING_SECONDS;
        for (door, goal) in progress.iter_mut().zip(target) {
            *door = if *door < goal {
                (*door + step).min(goal)
            } else {
                (*door - step).max(goal)
            };
        }
        progress.map(ease)
    }

    /// Whether a door still swings toward where `loaded` puts it: the
    /// view asks for another frame meanwhile.
    pub fn swinging(&self, loaded: [bool; DRIVES]) -> bool {
        self.progress
            .is_some_and(|progress| progress != targets(loaded))
    }
}

/// Where each door ends: open (1) for an empty drive, shut (0) for a
/// `loaded` one.
fn targets(loaded: [bool; DRIVES]) -> [f32; DRIVES] {
    loaded.map(|disk| if disk { 0.0 } else { 1.0 })
}

/// `t` (0 to 1) eased in and out (smoothstep).
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
#[path = "doors_test.rs"]
mod tests;
