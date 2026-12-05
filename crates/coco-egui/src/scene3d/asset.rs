//! [`Asset`]: the device models of the 3D asset bundle, by directory and
//! file.

/// A device model in the 3D asset bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asset {
    CoCo3,
    CoCo2,
    CM8,
    AA121W,
    FD502,
    MultiPak,
    CCR81,
    /// The Tandy Deluxe Joystick, one per configured joystick port.
    DeluxeJoystick,
    /// The ROM pak, modeled on an Activision *Predator* cartridge.
    PredatorCartridge,
}

impl Asset {
    /// Every model the 3D asset bundle carries. Bundle v1 has no
    /// [`Asset::PredatorCartridge`]: only a machine that shows a ROM pak
    /// needs it, and the bundle download cannot provide it.
    pub const ALL: [Asset; 8] = [
        Asset::CoCo3,
        Asset::CoCo2,
        Asset::CM8,
        Asset::AA121W,
        Asset::FD502,
        Asset::MultiPak,
        Asset::CCR81,
        Asset::DeluxeJoystick,
    ];

    /// The asset's directory name in the bundle.
    pub const fn id(self) -> &'static str {
        match self {
            Asset::CoCo3 => "trs80-coco3",
            Asset::CoCo2 => "trs80-coco2",
            Asset::CM8 => "tandy-cm8",
            Asset::AA121W => "rca-tv-bw-AA121W",
            Asset::FD502 => "tandy-fd502",
            Asset::MultiPak => "tandy-multipak",
            Asset::CCR81 => "radioshack-ccr81",
            Asset::DeluxeJoystick => "tandy-deluxe-joystick",
            Asset::PredatorCartridge => "predator-cartridge",
        }
    }

    /// The model file the 3D view loads from the asset's directory: the
    /// bundle's default variant where it ships two (the Multi-Pak's 26-3024
    /// case and the CCR-81's silver colorway are the others).
    pub const fn model_file(self) -> &'static str {
        match self {
            Asset::CoCo3 => "trs80_coco3_keys.glb",
            Asset::CoCo2 => "trs80_coco2_keys.glb",
            Asset::CM8 => "tandy_cm8.glb",
            Asset::AA121W => "rca_aa121w.glb",
            Asset::FD502 => "tandy_fd502.glb",
            Asset::MultiPak => "tandy_multipak.glb",
            Asset::CCR81 => "radioshack_ccr81.glb",
            Asset::DeluxeJoystick => "tandy_deluxe_joystick.glb",
            Asset::PredatorCartridge => "predator_cartridge.glb",
        }
    }
}
