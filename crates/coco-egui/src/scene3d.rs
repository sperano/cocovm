//! The 3D view. This file is its scene composition: which device models a
//! machine definition puts on the floor, and how they mount into each other.
//! Pure data, no GPU: the renderer (`layout.rs`) resolves each [`PortRef`]
//! against the `Port | <name>` empties of the loaded models (looked up by
//! their `port` extra), so placements come from the assets, not from
//! coordinates here. Only the floor spots of the free-standing devices are
//! set here. The renderer draws through egui_wgpu (`callback.rs`, `view.rs`).
//!
//! The asset ids and port names are those of the cocovm-3d-assets
//! repository; the floor spots start from its `desk-scene/layout.json`,
//! rescaled from two machines to one.

use coco_core::MonitorType;

use crate::display::Display;
use crate::machine_def::{
    CartridgeDTO, HiResInterfaceDTO, JoySourceDTO, MachineDef, MachineVariantDTO, SerialDTO,
    SlotDTO,
};

mod asset;
#[cfg(test)]
mod asset_contract;
mod blender;
mod callback;
mod camera;
mod cartridge;
mod cartridge_nodes;
mod clip;
mod crt;
mod crt_pipelines;
mod crt_settings;
mod crt_targets;
mod doors;
mod drives;
mod gltf_anim;
mod gltf_decode;
mod gpu_model;
mod gpu_scene;
mod interact;
mod keys;
mod launch_check;
mod layout;
mod lighting;
mod model;
mod model_loader;
mod orbit;
mod pick;
mod pipelines;
mod room;
mod room_style;
mod screen;
mod switch;
mod tape;
mod target;
#[cfg(test)]
mod test_cartridge;
#[cfg(test)]
mod test_door;
#[cfg(test)]
mod test_glb;
#[cfg(test)]
mod test_recorder;
#[cfg(test)]
mod test_scene;
mod transport;
mod transport_nodes;
#[cfg(test)]
pub(crate) use cartridge::Pose as TestPose;
#[cfg(test)]
pub(crate) use test_scene::host as test_host;
#[cfg(test)]
pub(crate) use test_scene::prepared_cartridge as test_prepared_cartridge;
#[cfg(test)]
pub(crate) use test_scene::prepared_crt_params as test_prepared_crt_params;
#[cfg(test)]
pub(crate) use test_scene::prepared_drives as test_prepared_drives;
#[cfg(test)]
pub(crate) use test_scene::prepared_keys as test_prepared_keys;
#[cfg(test)]
pub(crate) use test_scene::prepared_power as test_prepared_power;
mod unsupported;
mod view;
mod window;

pub use asset::Asset;
pub(crate) use callback::GpuHost;
pub(crate) use cartridge::PortState;
pub(crate) use crt::CrtParams;
pub(crate) use crt_settings::window as crt_settings_window;
pub(crate) use drives::DriveStates;
pub(crate) use interact::Action;
pub(crate) use keys::KeyMatrix;
pub(crate) use launch_check::asset_installed;
pub use launch_check::{ASSETS_DIR_ENV, ASSETS_SUBDIR, LaunchError, assets_root, check_launch};
pub(crate) use pick::Part;
pub(crate) use room_style::{DEFAULT_ROOM_STYLE, RoomStyle};
pub(crate) use tape::TapeState;
pub use unsupported::{CartridgeKind, Component, Printer, Side, Unsupported};
pub(crate) use view::{MachineState, ScreenImage, View3D};
#[cfg(test)]
pub(crate) use view::{TEST_KEY, TestPointer};

/// What a device is in the scene; a scene holds at most one of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Computer,
    Display,
    Drives,
    MultiPak,
    Recorder,
    /// A ROM pak.
    Cartridge,
}

/// A point on the floor, in glTF axes and meters: +X to the right, +Z
/// toward the viewer. A device on the floor faces +Z, unrotated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloorSpot {
    pub x: f32,
    pub z: f32,
}

/// A `Port | <name>` empty on one device, named by its `port` extra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortRef {
    pub role: Role,
    pub port: &'static str,
}

/// A plug seated in a socket, plug-to-socket as `layout.json`'s `mounts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mount {
    pub plug: PortRef,
    pub socket: PortRef,
    /// The plug device's sub-assembly the mount moves, by node name; `None`
    /// moves the whole device.
    pub carries: Option<&'static str>,
}

/// Where a device's root goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    Floor(FloorSpot),
    /// Placed by the [`Mount`] whose plug is on this device and carries
    /// the whole device.
    Mounted,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Device {
    pub role: Role,
    pub asset: Asset,
    pub placement: Placement,
}

/// The devices of one machine and their mounts. `mounts` is in resolution
/// order: a socket's device is placed before anything mounts into it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneSpec {
    pub devices: Vec<Device>,
    pub mounts: Vec<Mount>,
}

impl SceneSpec {
    /// Whether a ROM pak sits in the computer's own cartridge slot, where
    /// it ejects and inserts (one in a Multi-Pak slot is inert).
    pub fn slot_cartridge(&self) -> bool {
        self.mounts
            .iter()
            .any(|mount| mount.plug.role == Role::Cartridge && mount.socket == COMPUTER_SLOT)
    }

    /// This scene with a ROM pak mounted in the computer's slot when the
    /// slot is free: the cartridge a click on the empty slot slides in.
    /// The view hides it until the machine holds a pak.
    pub fn with_spare_cartridge(mut self) -> Self {
        let slot_taken = self
            .mounts
            .iter()
            .any(|mount| mount.socket == COMPUTER_SLOT);
        let has_computer = self.devices.iter().any(|d| d.role == Role::Computer);
        let has_cartridge = self.devices.iter().any(|d| d.role == Role::Cartridge);
        if has_computer && !slot_taken && !has_cartridge {
            let mut composer = Composer {
                scene: self,
                missing: Vec::new(),
            };
            composer.rom_pak_into(COMPUTER_SLOT);
            self = composer.scene;
        }
        self
    }
}

/// The computers' cartridge port (`trs80-coco2/ports.py`, inherited by the
/// CoCo 3).
pub const CARTRIDGE_SLOT_PORT: &str = "cartridge slot";
/// The computer's own cartridge slot.
const COMPUTER_SLOT: PortRef = PortRef {
    role: Role::Computer,
    port: CARTRIDGE_SLOT_PORT,
};
/// The card edge of the FD-502 controller, the Multi-Pak and the ROM pak.
pub const CARTRIDGE_EDGE_PORT: &str = "cartridge edge";
/// The Multi-Pak's sockets, slot 1 first.
pub const MULTIPAK_SLOT_PORTS: [&str; crate::MPI_SLOT_COUNT] =
    ["slot 1", "slot 2", "slot 3", "slot 4"];
/// The display glass the emulated frame is mapped onto, through its
/// `Screen UV` layer (`TEXCOORD_0` in the GLB).
pub const SCREEN_NODE: &str = "CRT Screen | UV mapped curved glass";
/// The FD-502 sub-assembly that goes into a slot; the drive stays put.
pub const FD502_CONTROLLER_NODE: &str = "FD-502 Controller | move assembly";

const MM: f32 = 0.001;
/// The computer, front-center.
pub const COMPUTER_SPOT: FloorSpot = FloorSpot { x: 0.0, z: 0.0 };
/// The display, behind the computer (`layout.json`: CM-8 and TV 420 mm
/// behind their CoCo).
pub const DISPLAY_SPOT: FloorSpot = FloorSpot {
    x: 0.0,
    z: -420.0 * MM,
};
/// The FD-502 drive, right of the computer (`layout.json`: 440 mm right of
/// and 120 mm behind the CoCo 3).
pub const DRIVES_SPOT: FloorSpot = FloorSpot {
    x: 440.0 * MM,
    z: -120.0 * MM,
};
/// The drive moves right by this much when a Multi-Pak, 12" wide (service
/// manual 26-3024), sits in the computer's right-side slot.
pub const MULTIPAK_WIDTH: f32 = 304.8 * MM;
/// The CCR-81, left of the computer (`layout.json` puts it 350 mm right of
/// and 20 mm behind the CoCo 2; mirrored, as the drive takes the right).
pub const RECORDER_SPOT: FloorSpot = FloorSpot {
    x: -350.0 * MM,
    z: -20.0 * MM,
};

/// Composes the 3D scene for `def`, or lists every configured component
/// with no model. Hard-disk images (`vhd0`/`vhd1`) attach to no physical
/// device and are not part of the scene.
pub fn compose(def: &MachineDef) -> Result<SceneSpec, Unsupported> {
    let mut scene = Composer::default();
    scene.computer(def.hardware.variant);
    scene.display(def.hardware.variant, def.display());
    scene.cartridges(def);
    if def.media.tape.is_some() {
        scene.floor(Role::Recorder, Asset::CCR81, RECORDER_SPOT);
    }
    scene.unmodeled_ports(def);
    scene.finish()
}

#[derive(Default)]
struct Composer {
    scene: SceneSpec,
    missing: Vec<Component>,
}

/// What one cartridge port (the computer's or a Multi-Pak slot) holds.
enum Occupant {
    Empty,
    FD502,
    MultiPak,
    /// A plain or banked ROM pak: [`Asset::PredatorCartridge`].
    ROMPak,
    Cartridge(CartridgeKind),
}

impl Composer {
    fn floor(&mut self, role: Role, asset: Asset, spot: FloorSpot) {
        self.push(role, asset, Placement::Floor(spot));
    }

    fn push(&mut self, role: Role, asset: Asset, placement: Placement) {
        self.scene.devices.push(Device {
            role,
            asset,
            placement,
        });
    }

    fn computer(&mut self, variant: MachineVariantDTO) {
        match variant {
            MachineVariantDTO::Coco3 => self.floor(Role::Computer, Asset::CoCo3, COMPUTER_SPOT),
            MachineVariantDTO::Coco2 => self.floor(Role::Computer, Asset::CoCo2, COMPUTER_SPOT),
            MachineVariantDTO::Coco1 => self.missing.push(Component::CoCo1),
        }
    }

    /// A CoCo 3 drives what its display setting names; a CoCo 1/2 has only
    /// the RF output, so it always gets the TV.
    fn display(&mut self, variant: MachineVariantDTO, display: Display) {
        let asset = match (variant, display) {
            (MachineVariantDTO::Coco3, Display::Monitor(MonitorType::RGB)) => Asset::CM8,
            (MachineVariantDTO::Coco3, Display::Monitor(MonitorType::Composite)) => {
                self.missing.push(Component::CompositeMonitor);
                return;
            }
            (MachineVariantDTO::Coco3, Display::TV(_))
            | (MachineVariantDTO::Coco1 | MachineVariantDTO::Coco2, _) => Asset::AA121W,
        };
        self.floor(Role::Display, asset, DISPLAY_SPOT);
    }

    fn cartridges(&mut self, def: &MachineDef) {
        let computer_slot = COMPUTER_SLOT;
        let mut free_socket = None;
        let mut has_fd502 = false;
        let mut has_multipak = false;
        match cartridge_occupant(&def.peripherals.cartridge) {
            Occupant::Empty => free_socket = Some(computer_slot),
            Occupant::FD502 => {
                self.controller_into(computer_slot);
                has_fd502 = true;
            }
            Occupant::MultiPak => {
                has_multipak = true;
                self.multipak(computer_slot);
                if let CartridgeDTO::MPI { slots, .. } = &def.peripherals.cartridge {
                    (has_fd502, free_socket) = self.multipak_slots(slots);
                }
            }
            Occupant::ROMPak => self.rom_pak_into(computer_slot),
            Occupant::Cartridge(kind) => self.missing.push(Component::Cartridge {
                kind,
                mpi_slot: None,
            }),
        }
        let has_disks = def.media.disk0.is_some() || def.media.disk1.is_some();
        if !has_fd502 && has_disks {
            // Disks with no controller configured: seat one in the first
            // free socket. With none free, there is nowhere to show one
            // (a launch refuses disks without a controller anyway).
            let Some(socket) = free_socket else { return };
            self.controller_into(socket);
            has_fd502 = true;
        }
        if has_fd502 {
            self.drives(has_multipak);
        }
    }

    fn multipak(&mut self, socket: PortRef) {
        self.push(Role::MultiPak, Asset::MultiPak, Placement::Mounted);
        self.scene.mounts.push(Mount {
            plug: PortRef {
                role: Role::MultiPak,
                port: CARTRIDGE_EDGE_PORT,
            },
            socket,
            carries: None,
        });
    }

    /// Seats the slot occupants; returns whether an FD-502 controller went
    /// in, and the first empty slot. The scene holds one of each model, so
    /// a second controller or ROM pak is listed as missing.
    fn multipak_slots(&mut self, slots: &[SlotDTO]) -> (bool, Option<PortRef>) {
        let mut has_fd502 = false;
        let mut has_rom_pak = false;
        let mut free_socket = None;
        for (index, (slot, port)) in slots.iter().zip(MULTIPAK_SLOT_PORTS).enumerate() {
            let socket = PortRef {
                role: Role::MultiPak,
                port,
            };
            let mpi_slot = Some(index + 1);
            match slot_occupant(slot) {
                Occupant::Empty => {
                    free_socket = free_socket.or(Some(socket));
                }
                Occupant::FD502 if !has_fd502 => {
                    self.controller_into(socket);
                    has_fd502 = true;
                }
                Occupant::FD502 => self.missing.push(Component::Cartridge {
                    kind: CartridgeKind::ExtraFD502,
                    mpi_slot,
                }),
                Occupant::ROMPak if !has_rom_pak => {
                    self.rom_pak_into(socket);
                    has_rom_pak = true;
                }
                Occupant::ROMPak => self.missing.push(Component::Cartridge {
                    kind: CartridgeKind::ExtraROMPak,
                    mpi_slot,
                }),
                Occupant::Cartridge(kind) => {
                    self.missing.push(Component::Cartridge { kind, mpi_slot })
                }
                // A Multi-Pak can't hold another; `SlotDTO` has no such kind.
                Occupant::MultiPak => {}
            }
        }
        (has_fd502, free_socket)
    }

    fn controller_into(&mut self, socket: PortRef) {
        self.scene.mounts.push(Mount {
            plug: PortRef {
                role: Role::Drives,
                port: CARTRIDGE_EDGE_PORT,
            },
            socket,
            carries: Some(FD502_CONTROLLER_NODE),
        });
    }

    fn rom_pak_into(&mut self, socket: PortRef) {
        self.push(
            Role::Cartridge,
            Asset::PredatorCartridge,
            Placement::Mounted,
        );
        self.scene.mounts.push(Mount {
            plug: PortRef {
                role: Role::Cartridge,
                port: CARTRIDGE_EDGE_PORT,
            },
            socket,
            carries: None,
        });
    }

    fn drives(&mut self, beside_multipak: bool) {
        let mut spot = DRIVES_SPOT;
        if beside_multipak {
            spot.x += MULTIPAK_WIDTH;
        }
        self.floor(Role::Drives, Asset::FD502, spot);
    }

    fn unmodeled_ports(&mut self, def: &MachineDef) {
        for (side, joy, hires) in [
            (Side::Left, def.ui.joy_left, def.ui.hires_left),
            (Side::Right, def.ui.joy_right, def.ui.hires_right),
        ] {
            if joy != JoySourceDTO::None {
                self.missing.push(Component::Joystick(side));
            }
            if hires != HiResInterfaceDTO::None {
                self.missing.push(Component::HiResInterface(side));
            }
        }
        if def.drivewire.enabled {
            self.missing.push(Component::DriveWire);
        }
        match def.ports.serial {
            Some(SerialDTO::Printer) => self.missing.push(Component::Printer(Printer::DMP105)),
            Some(SerialDTO::Dmp130) => self.missing.push(Component::Printer(Printer::DMP130)),
            // A host capture file is no device on the floor.
            Some(SerialDTO::File) | None => {}
        }
    }

    fn finish(self) -> Result<SceneSpec, Unsupported> {
        if self.missing.is_empty() {
            Ok(self.scene)
        } else {
            Err(Unsupported {
                components: self.missing,
            })
        }
    }
}

fn cartridge_occupant(cartridge: &CartridgeDTO) -> Occupant {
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

fn slot_occupant(slot: &SlotDTO) -> Occupant {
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

#[cfg(test)]
#[path = "scene3d_test.rs"]
mod tests;
