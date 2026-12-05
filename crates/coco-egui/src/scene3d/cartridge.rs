//! The ROM pak in the computer's own cartridge slot, on the UI side.
//! Clicking it slides it out, and the eject reaches the machine only once
//! it is out ([`Action::EjectCartridge`]); clicking the empty slot asks the
//! app for a cartridge ([`Action::PickCartridge`]), and the one picked
//! slides in before it is inserted ([`Action::InsertCartridge`]). Between
//! slides, what the machine holds decides whether the cartridge shows
//! ([`PortState`]), so an insert the machine refuses leaves the slot
//! empty. A ROM pak in a Multi-Pak slot is inert: it never moves.

use std::path::PathBuf;

use super::interact::Action;

/// How long the cartridge takes to slide out of the slot, or into it.
pub const SLIDE_SECONDS: f32 = 0.6;

/// What the machine holds in the computer's own cartridge port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortState {
    Empty,
    /// A plain or banked ROM pak: the cartridge model.
    ROMPak,
    /// Anything else (a Multi-Pak, the FD-502, another pak): the
    /// cartridge model does not show, and the slot neither ejects nor
    /// takes a cartridge.
    Other,
}

/// Where the renderer draws the slot's cartridge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pose {
    Hidden,
    /// Slid out of its seat by this fraction of its travel: 0 seated, 1
    /// all the way out.
    Out(f32),
}

impl Pose {
    pub const SEATED: Pose = Pose::Out(0.0);
}

#[derive(Debug, Clone, PartialEq)]
enum Motion {
    Ejecting { elapsed: f32 },
    Inserting { elapsed: f32, path: PathBuf },
}

/// The slot cartridge's slides.
#[derive(Debug, Default)]
pub struct Slide {
    motion: Option<Motion>,
    /// The pose the slide that ended in the last [`Self::advance`] left,
    /// held for that one frame: the app applies the action after the
    /// frame is drawn, so [`PortState`] only shows it on the next.
    ended: Option<Pose>,
}

impl Slide {
    /// Whether the cartridge is sliding: it takes no click meanwhile.
    pub fn moving(&self) -> bool {
        self.motion.is_some()
    }

    /// Whether a click on the cartridge or the slot does something while
    /// the port holds `port`.
    pub fn clickable(&self, port: PortState) -> bool {
        !self.moving() && port != PortState::Other
    }

    /// The cartridge or the slot was clicked while the port holds
    /// `port`: a seated ROM pak starts sliding out; an empty slot asks
    /// for a cartridge.
    pub fn click(&mut self, port: PortState) -> Option<Action> {
        if !self.clickable(port) {
            return None;
        }
        match port {
            PortState::ROMPak => {
                self.motion = Some(Motion::Ejecting { elapsed: 0.0 });
                None
            }
            PortState::Empty => Some(Action::PickCartridge),
            PortState::Other => None,
        }
    }

    /// Slides the ROM pak at `path` into the slot, which must still be
    /// empty and still; whether it started.
    pub fn insert(&mut self, path: PathBuf, port: PortState) -> bool {
        let start = !self.moving() && port == PortState::Empty;
        if start {
            self.motion = Some(Motion::Inserting { elapsed: 0.0, path });
        }
        start
    }

    /// Moves the slide on by `seconds`; the action for the machine when
    /// it ends.
    pub fn advance(&mut self, seconds: f32) -> Option<Action> {
        self.ended = None;
        let elapsed = match self.motion.as_mut()? {
            Motion::Ejecting { elapsed } | Motion::Inserting { elapsed, .. } => elapsed,
        };
        *elapsed += seconds.max(0.0);
        if *elapsed < SLIDE_SECONDS {
            return None;
        }
        match self.motion.take()? {
            Motion::Ejecting { .. } => {
                self.ended = Some(Pose::Hidden);
                Some(Action::EjectCartridge)
            }
            Motion::Inserting { path, .. } => {
                self.ended = Some(Pose::SEATED);
                Some(Action::InsertCartridge(path))
            }
        }
    }

    /// Where the cartridge is drawn while the port holds `port`.
    pub fn pose(&self, port: PortState) -> Pose {
        if let Some(pose) = self.ended {
            return pose;
        }
        match &self.motion {
            Some(Motion::Ejecting { elapsed }) => Pose::Out(ease(*elapsed)),
            Some(Motion::Inserting { elapsed, .. }) => Pose::Out(1.0 - ease(*elapsed)),
            None if port == PortState::ROMPak => Pose::SEATED,
            None => Pose::Hidden,
        }
    }
}

/// How far along a slide `elapsed` seconds in is, eased in and out
/// (smoothstep).
fn ease(elapsed: f32) -> f32 {
    let t = (elapsed / SLIDE_SECONDS).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
#[path = "cartridge_test.rs"]
mod tests;
