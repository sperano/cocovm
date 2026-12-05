//! What the 3D view's pointer does to the machine
//! ([`crate::scene3d::Action`]): a key pressed with the mouse goes down in
//! the keyboard matrix until the button comes up, and a press on the power
//! switch turns the machine off or on. The view never touches the machine
//! itself.

use coco_core::keyboard::Pos;

use crate::CocoApp;
use crate::scene3d::{Action, Part};

impl CocoApp {
    /// Applies the 3D view's `actions`, in order.
    pub(crate) fn apply_scene_actions(&mut self, actions: &[Action]) {
        for &action in actions {
            match action {
                Action::Press(Part::Key(pos)) => self.press_scene_key(pos),
                Action::Release(Part::Key(pos)) => self.release_scene_key(pos),
                Action::Press(Part::PowerSwitch) => self.flip_power_switch(),
                // The switch stays where the press put it.
                Action::Release(Part::PowerSwitch) => {}
            }
        }
    }

    /// Turns the machine off, or on from cold. Power is whether emulation
    /// runs (the Run/Pause path), so a machine paused any other way is
    /// off to the switch too; on is a power cycle (the hard reset path),
    /// RAM cleared. A suspended machine is the manager's to resume, so
    /// the switch leaves it alone.
    fn flip_power_switch(&mut self) {
        if self.suspended {
            return;
        }
        if !self.running {
            self.power_cycle();
        }
        self.set_running(!self.running);
    }

    /// Holds `pos` down for the mouse; the positional keyboard pass
    /// keeps it down while it rewrites the modifiers each frame
    /// (`app/input.rs`).
    fn press_scene_key(&mut self, pos: Pos) {
        self.machine.bus.keyboard.set(pos, true);
        self.scene_key = Some(pos);
    }

    fn release_scene_key(&mut self, pos: Pos) {
        self.machine.bus.keyboard.set(pos, false);
        if self.scene_key == Some(pos) {
            self.scene_key = None;
        }
    }

    /// Lets go of the key the mouse holds, if any: the 3D view closed
    /// before its button came up.
    pub(crate) fn drop_scene_key(&mut self) {
        if let Some(pos) = self.scene_key.take() {
            self.machine.bus.keyboard.set(pos, false);
        }
    }
}

#[cfg(test)]
#[path = "scene_actions_test.rs"]
mod tests;
