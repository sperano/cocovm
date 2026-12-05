//! What a cartridge port holds, as the scene composition (`scene3d.rs`)
//! sees it: a model it mounts, or a cartridge with none yet.

use super::CartridgeKind;
use crate::machine_def::{CartridgeDTO, SlotDTO};

/// What one cartridge port (the computer's or a Multi-Pak slot) holds.
pub enum Occupant {
    Empty,
    FD502,
    MultiPak,
    /// A plain or banked ROM pak: [`super::Asset::PredatorCartridge`].
    ROMPak,
    Cartridge(CartridgeKind),
}

pub fn cartridge_occupant(cartridge: &CartridgeDTO) -> Occupant {
    match cartridge {
        CartridgeDTO::None => Occupant::Empty,
        CartridgeDTO::FD502 { .. } => Occupant::FD502,
        CartridgeDTO::MPI { .. } => Occupant::MultiPak,
        CartridgeDTO::ROMPak { .. } | CartridgeDTO::BankedROMPak { .. } => Occupant::ROMPak,
        CartridgeDTO::GamesMaster { .. } => Occupant::Cartridge(CartridgeKind::GamesMaster),
        CartridgeDTO::RTC => Occupant::Cartridge(CartridgeKind::RTC),
        CartridgeDTO::RS232 { .. } => Occupant::Cartridge(CartridgeKind::RS232),
        CartridgeDTO::Orch90 => Occupant::Cartridge(CartridgeKind::Orch90),
        CartridgeDTO::SoundSpeech => Occupant::Cartridge(CartridgeKind::SoundSpeech),
        CartridgeDTO::CoCoMax => Occupant::Cartridge(CartridgeKind::CoCoMax),
    }
}

pub fn slot_occupant(slot: &SlotDTO) -> Occupant {
    match slot {
        SlotDTO::Empty => Occupant::Empty,
        SlotDTO::FD502 { .. } => Occupant::FD502,
        SlotDTO::ROMPak { .. } | SlotDTO::BankedROMPak { .. } => Occupant::ROMPak,
        SlotDTO::GamesMaster { .. } => Occupant::Cartridge(CartridgeKind::GamesMaster),
        SlotDTO::RTC => Occupant::Cartridge(CartridgeKind::RTC),
        SlotDTO::RS232 { .. } => Occupant::Cartridge(CartridgeKind::RS232),
        SlotDTO::Orch90 => Occupant::Cartridge(CartridgeKind::Orch90),
        SlotDTO::SoundSpeech => Occupant::Cartridge(CartridgeKind::SoundSpeech),
        SlotDTO::CoCoMax => Occupant::Cartridge(CartridgeKind::CoCoMax),
    }
}
