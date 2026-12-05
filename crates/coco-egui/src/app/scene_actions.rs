//! What the 3D view's pointer does to the machine
//! ([`crate::scene3d::Action`]): a key pressed with the mouse goes down in
//! the keyboard matrix until the button comes up, a press on the power
//! switch turns the machine off or on, the slot's ROM pak is ejected
//! or inserted once it slid out or in, and a click on an FD-502 drive
//! opens the disk picker for it. The view never touches the machine
//! itself.

use std::path::PathBuf;

use coco_core::cart::Cart;
use coco_core::keyboard::Pos;

use crate::CocoApp;
use crate::scene3d::{Action, DriveStates, JoystickStates, Part, PortState, TapeState};

impl CocoApp {
    /// Applies the 3D view's `actions`, in order.
    pub(crate) fn apply_scene_actions(&mut self, actions: &[Action]) {
        for action in actions {
            match action {
                Action::Press(Part::Key(pos)) => self.press_scene_key(*pos),
                Action::Release(Part::Key(pos)) => self.release_scene_key(*pos),
                Action::Press(Part::PowerSwitch) => self.flip_power_switch(),
                Action::Press(Part::Drive(drive)) => {
                    if let Some(path) = crate::new_vm::disk_file_dialog().pick_file() {
                        self.insert_disk(*drive, path);
                    }
                }
                // The switch stays where the press put it; the view
                // handles the cartridge's clicks itself.
                Action::Release(Part::PowerSwitch)
                | Action::Release(Part::Drive(_))
                | Action::Press(Part::Cartridge)
                | Action::Release(Part::Cartridge) => {}
                Action::PickCartridge => {
                    if let Some(path) = crate::new_vm::cartridge_rom_file_dialog().pick_file() {
                        self.slide_in_cartridge(path);
                    }
                }
                Action::EjectCartridge => self.eject_scene_cartridge(),
                Action::InsertCartridge(path) => self.insert_scene_cartridge(path.clone()),
            }
        }
    }

    /// What the computer's own cartridge port holds, for the 3D view.
    pub(crate) fn scene_port(&self) -> PortState {
        match &self.machine.bus.cart {
            Cart::Empty(_) => PortState::Empty,
            Cart::ROMPak(_) | Cart::BankedROMPak(_) => PortState::ROMPak,
            _ => PortState::Other,
        }
    }

    /// What the FD-502's drives hold and light, for the 3D view; all
    /// empty and dark without a controller.
    pub(crate) fn scene_drives(&mut self) -> DriveStates {
        let Some(cart) = self.machine.bus.cart.as_disk_cart() else {
            return DriveStates::default();
        };
        DriveStates {
            loaded: std::array::from_fn(|drive| cart.disk(drive).is_some()),
            lit: std::array::from_fn(|drive| cart.drive_active(drive)),
        }
    }

    /// What the cassette deck does, for the 3D view: the REM relay
    /// (PIA1 CA2) runs its motor.
    pub(crate) fn scene_tape(&self) -> TapeState {
        let cassette = &self.machine.bus.cassette;
        TapeState {
            loaded: cassette.has_tape(),
            motor: self.machine.bus.pia1.a.c2_output(),
            recording: !cassette.capture().is_empty(),
            position: cassette.position().0,
        }
    }

    /// What the joystick ports read, for the 3D view: the pots and the
    /// fire button the emulated machine sees, whatever drives them.
    pub(crate) fn scene_joysticks(&self) -> JoystickStates {
        use crate::scene3d::FIRE_BUTTON;
        use coco_core::joystick::{AXIS_X, AXIS_Y};
        let joysticks = &self.machine.bus.joysticks;
        JoystickStates {
            pots: std::array::from_fn(|stick| {
                [joysticks.pot(stick, AXIS_X), joysticks.pot(stick, AXIS_Y)]
            }),
            fire: std::array::from_fn(|stick| joysticks.button(stick, FIRE_BUTTON)),
        }
    }

    /// Hands the ROM pak at `path`, picked for the empty slot, to the 3D
    /// view to slide in; it is inserted when it is in.
    pub(crate) fn slide_in_cartridge(&mut self, path: PathBuf) {
        let port = self.scene_port();
        if let Some(scene) = &mut self.scene_3d {
            scene.insert_cartridge(path, port);
        }
    }

    /// Empties the port once the slot's ROM pak slid out, if a ROM pak is
    /// still what it holds (the control protocol may have swapped it
    /// meanwhile). Like every cartridge swap, it power-cycles.
    fn eject_scene_cartridge(&mut self) {
        if self.scene_port() == PortState::ROMPak {
            self.eject_cartridge();
        }
    }

    /// Inserts the ROM pak at `path` once it slid in, if the port is
    /// still empty. A file the machine refuses lands in `cart_error`, and
    /// the view shows the slot empty again.
    fn insert_scene_cartridge(&mut self, path: PathBuf) {
        if self.scene_port() == PortState::Empty {
            self.insert_cartridge(path);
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
