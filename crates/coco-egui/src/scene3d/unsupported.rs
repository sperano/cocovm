//! [`Unsupported`]: the configured components [`super::compose`] has no 3D
//! model for.

use std::fmt;

/// Which of the two joystick ports a [`Component`] sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    const fn label(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// A printer on the bit-banger serial port (`[ports].serial`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Printer {
    DMP105,
    DMP130,
}

/// A cartridge with no 3D model yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CartridgeKind {
    GamesMaster,
    RTC,
    RS232,
    Orch90,
    SoundSpeech,
    CoCoMax,
    /// An FD-502 controller beyond the first: the FD-502 model has one.
    ExtraFD502,
    /// A ROM pak beyond the first: the scene holds one cartridge model.
    ExtraROMPak,
}

impl CartridgeKind {
    const fn label(self) -> &'static str {
        match self {
            CartridgeKind::GamesMaster => "Games Master Cartridge",
            CartridgeKind::RTC => "Disto 4-N-1 RTC",
            CartridgeKind::RS232 => "Deluxe RS-232 Pak",
            CartridgeKind::Orch90 => "Orchestra-90/CC",
            CartridgeKind::SoundSpeech => "Sound/Speech Cartridge",
            CartridgeKind::CoCoMax => "CoCo Max Hi-Res Input Module",
            CartridgeKind::ExtraFD502 => "second FD-502 controller",
            CartridgeKind::ExtraROMPak => "second ROM Pak",
        }
    }
}

/// One configured component with no 3D model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    CoCo1,
    CompositeMonitor,
    /// `mpi_slot` is the 1-based Multi-Pak slot, `None` for the computer's
    /// own cartridge port.
    Cartridge {
        kind: CartridgeKind,
        mpi_slot: Option<usize>,
    },
    Joystick(Side),
    HiResInterface(Side),
    DriveWire,
    Printer(Printer),
}

impl fmt::Display for Component {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Component::CoCo1 => f.write_str("CoCo 1"),
            Component::CompositeMonitor => f.write_str("composite monitor"),
            Component::Cartridge {
                kind,
                mpi_slot: None,
            } => f.write_str(kind.label()),
            Component::Cartridge {
                kind,
                mpi_slot: Some(slot),
            } => write!(f, "{} in Multi-Pak slot {slot}", kind.label()),
            Component::Joystick(side) => write!(f, "{} joystick", side.label()),
            Component::HiResInterface(side) => {
                write!(f, "hi-res joystick interface ({})", side.label())
            }
            Component::DriveWire => f.write_str("DriveWire"),
            Component::Printer(Printer::DMP105) => f.write_str("DMP-105 printer"),
            Component::Printer(Printer::DMP130) => f.write_str("DMP-130 printer"),
        }
    }
}

/// Every configured component without a 3D model, in configuration order
/// (computer, display, cartridges, joysticks, DriveWire, printer). Never
/// empty when [`super::compose`] returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub components: Vec<Component>,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the 3D view has no model for: ")?;
        for (index, component) in self.components.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{component}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Unsupported {}
