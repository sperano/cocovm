use super::*;

/// A definition from `[hardware]` keys plus any further TOML sections.
fn def(hardware: &str, rest: &str) -> MachineDef {
    let text = format!(
        "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n{hardware}\n{rest}"
    );
    toml::from_str(&text).unwrap()
}

fn coco3_rgb(rest: &str) -> MachineDef {
    def("variant = \"coco3\"\ndisplay = \"rgb\"", rest)
}

fn coco2(rest: &str) -> MachineDef {
    def("variant = \"coco2\"", rest)
}

fn floor(role: Role, asset: Asset, spot: FloorSpot) -> Device {
    Device {
        role,
        asset,
        placement: Placement::Floor(spot),
    }
}

fn port(role: Role, port: &'static str) -> PortRef {
    PortRef { role, port }
}

fn controller_into(socket: PortRef) -> Mount {
    Mount {
        plug: port(Role::Drives, "cartridge edge"),
        socket,
        carries: Some("FD-502 Controller | move assembly"),
    }
}

fn unsupported(def: &MachineDef) -> Vec<Component> {
    compose(def).unwrap_err().components
}

const COMPUTER_SLOT: PortRef = PortRef {
    role: Role::Computer,
    port: "cartridge slot",
};

#[test]
fn bare_coco3_on_rgb_is_the_coco3_and_the_cm8() {
    let scene = compose(&coco3_rgb("")).unwrap();
    assert_eq!(
        scene,
        SceneSpec {
            devices: vec![
                floor(Role::Computer, Asset::CoCo3, COMPUTER_SPOT),
                floor(Role::Display, Asset::CM8, DISPLAY_SPOT),
            ],
            mounts: vec![],
        }
    );
}

#[test]
fn coco3_defaults_to_rgb_without_a_display_key() {
    let scene = compose(&def("variant = \"coco3\"", "")).unwrap();
    assert_eq!(scene.devices[1].asset, Asset::CM8);
}

#[test]
fn coco3_reads_the_legacy_monitor_key() {
    let def = def("variant = \"coco3\"\nmonitor = \"composite\"", "");
    assert_eq!(unsupported(&def), [Component::CompositeMonitor]);
}

#[test]
fn bare_coco2_is_the_coco2_and_the_tv() {
    let scene = compose(&coco2("")).unwrap();
    assert_eq!(
        scene.devices,
        vec![
            floor(Role::Computer, Asset::CoCo2, COMPUTER_SPOT),
            floor(Role::Display, Asset::AA121W, DISPLAY_SPOT),
        ]
    );
}

#[test]
fn coco2_on_a_color_tv_still_gets_the_tv_model() {
    let scene = compose(&def("variant = \"coco2\"\ndisplay = \"tv\"", "")).unwrap();
    assert_eq!(scene.devices[1].asset, Asset::AA121W);
}

#[test]
fn coco3_on_a_tv_gets_the_tv_model() {
    let scene = compose(&def("variant = \"coco3\"\ndisplay = \"tv-bw\"", "")).unwrap();
    assert_eq!(scene.devices[1].asset, Asset::AA121W);
}

#[test]
fn coco1_is_unsupported() {
    assert_eq!(
        unsupported(&def("variant = \"coco1\"", "")),
        [Component::CoCo1]
    );
}

#[test]
fn coco3_on_composite_is_unsupported() {
    let def = def("variant = \"coco3\"\ndisplay = \"cmp\"", "");
    assert_eq!(unsupported(&def), [Component::CompositeMonitor]);
}

#[test]
fn fd502_cartridge_seats_its_controller_in_the_computer() {
    let scene = compose(&coco3_rgb("[peripherals.cartridge]\nkind = \"fd502\"")).unwrap();
    assert_eq!(
        scene.devices[2],
        floor(Role::Drives, Asset::FD502, DRIVES_SPOT)
    );
    assert_eq!(scene.mounts, [controller_into(COMPUTER_SLOT)]);
}

#[test]
fn disks_without_a_controller_bring_the_fd502() {
    let scene = compose(&coco2("[media]\ndisk1 = \"a.dsk\"")).unwrap();
    assert_eq!(
        scene.devices[2],
        floor(Role::Drives, Asset::FD502, DRIVES_SPOT)
    );
    assert_eq!(scene.mounts, [controller_into(COMPUTER_SLOT)]);
}

#[test]
fn hard_disk_images_add_no_device() {
    let scene = compose(&coco3_rgb("[media]\nvhd0 = \"a.vhd\"")).unwrap();
    assert_eq!(scene.devices.len(), 2);
    assert!(scene.mounts.is_empty());
}

#[test]
fn tape_brings_the_ccr81() {
    let scene = compose(&coco3_rgb("[media]\ntape = \"a.cas\"")).unwrap();
    assert_eq!(
        scene.devices[2],
        floor(Role::Recorder, Asset::CCR81, RECORDER_SPOT)
    );
}

const MPI_WITH_FD502_IN_SLOT_4: &str = "[peripherals.cartridge]\nkind = \"mpi\"\nslots = [\
    { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"fd502\" }]";

#[test]
fn multipak_mounts_in_the_computer_and_takes_the_controller() {
    let scene = compose(&coco3_rgb(MPI_WITH_FD502_IN_SLOT_4)).unwrap();
    let drives = FloorSpot {
        x: DRIVES_SPOT.x + MULTIPAK_WIDTH,
        z: DRIVES_SPOT.z,
    };
    assert_eq!(
        scene.devices[2..],
        [
            Device {
                role: Role::MultiPak,
                asset: Asset::MultiPak,
                placement: Placement::Mounted,
            },
            floor(Role::Drives, Asset::FD502, drives),
        ]
    );
    assert_eq!(
        scene.mounts,
        [
            Mount {
                plug: port(Role::MultiPak, "cartridge edge"),
                socket: COMPUTER_SLOT,
                carries: None,
            },
            controller_into(port(Role::MultiPak, "slot 4")),
        ]
    );
}

#[test]
fn empty_multipak_has_no_drives() {
    let scene = compose(&coco3_rgb(
        "[peripherals.cartridge]\nkind = \"mpi\"\nslots = [\
         { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"empty\" }]",
    ))
    .unwrap();
    assert_eq!(scene.devices[2].role, Role::MultiPak);
    assert_eq!(scene.devices.len(), 3);
    assert_eq!(scene.mounts.len(), 1);
}

#[test]
fn disks_with_an_fd502less_multipak_seat_the_controller_in_its_first_empty_slot() {
    let scene = compose(&coco3_rgb(
        "[media]\ndisk0 = \"a.dsk\"\n[peripherals.cartridge]\nkind = \"mpi\"\nslots = [\
         { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"empty\" }]",
    ))
    .unwrap();
    assert_eq!(
        scene.mounts[1],
        controller_into(port(Role::MultiPak, "slot 1"))
    );
    assert_eq!(scene.devices[3].role, Role::Drives);
}

#[test]
fn every_unmodeled_pak_in_the_multipak_is_listed_with_its_slot() {
    let def = coco3_rgb(
        "[peripherals.cartridge]\nkind = \"mpi\"\nslots = [\
         { kind = \"rompak\", path = \"a.ccc\" }, { kind = \"banked_rompak\", path = \"b.ccc\" }, \
         { kind = \"fd502\" }, { kind = \"fd502\" }]",
    );
    assert_eq!(
        unsupported(&def),
        [
            Component::Cartridge {
                kind: CartridgeKind::ExtraROMPak,
                mpi_slot: Some(2),
            },
            Component::Cartridge {
                kind: CartridgeKind::ExtraFD502,
                mpi_slot: Some(4),
            },
        ]
    );
}

fn rom_pak_into(socket: PortRef) -> Mount {
    Mount {
        plug: port(Role::Cartridge, "cartridge edge"),
        socket,
        carries: None,
    }
}

const ROM_PAK: Device = Device {
    role: Role::Cartridge,
    asset: Asset::PredatorCartridge,
    placement: Placement::Mounted,
};

#[test]
fn a_plain_or_banked_rom_pak_mounts_the_cartridge_in_the_computer_slot() {
    for kind in ["rompak", "banked_rompak"] {
        let def = coco3_rgb(&format!(
            "[peripherals.cartridge]\nkind = \"{kind}\"\npath = \"a.ccc\""
        ));
        let scene = compose(&def).unwrap();
        assert_eq!(scene.devices[2..], [ROM_PAK], "{kind}");
        assert_eq!(scene.mounts, [rom_pak_into(COMPUTER_SLOT)], "{kind}");
    }
}

#[test]
fn a_rom_pak_in_the_multipak_mounts_in_its_slot() {
    let def = coco3_rgb(
        "[peripherals.cartridge]\nkind = \"mpi\"\nslots = [{ kind = \"empty\" }, \
         { kind = \"empty\" }, { kind = \"banked_rompak\", path = \"a.ccc\" }, { kind = \"empty\" }]",
    );
    let scene = compose(&def).unwrap();
    assert_eq!(scene.devices[3..], [ROM_PAK]);
    assert_eq!(
        scene.mounts[1..],
        [rom_pak_into(port(Role::MultiPak, "slot 3"))]
    );
}

#[test]
fn each_unmodeled_pak_kind_in_the_computer_slot_is_unsupported() {
    let cases = [
        (
            "kind = \"gmc\"\npath = \"a.ccc\"",
            CartridgeKind::GamesMaster,
        ),
        ("kind = \"rtc\"", CartridgeKind::RTC),
        ("kind = \"rs232\"", CartridgeKind::RS232),
        ("kind = \"orch90\"", CartridgeKind::Orch90),
        ("kind = \"ssc\"", CartridgeKind::SoundSpeech),
        ("kind = \"cocomax\"", CartridgeKind::CoCoMax),
    ];
    for (cartridge, kind) in cases {
        let def = coco3_rgb(&format!("[peripherals.cartridge]\n{cartridge}"));
        assert_eq!(
            unsupported(&def),
            [Component::Cartridge {
                kind,
                mpi_slot: None,
            }],
            "{cartridge}"
        );
    }
}

#[test]
fn each_unmodeled_multipak_slot_pak_kind_is_unsupported() {
    let cases = [
        (
            "kind = \"gmc\", path = \"a.ccc\"",
            CartridgeKind::GamesMaster,
        ),
        ("kind = \"rtc\"", CartridgeKind::RTC),
        ("kind = \"rs232\"", CartridgeKind::RS232),
        ("kind = \"orch90\"", CartridgeKind::Orch90),
        ("kind = \"cocomax\"", CartridgeKind::CoCoMax),
    ];
    for (slot, kind) in cases {
        let def = coco3_rgb(&format!(
            "[peripherals.cartridge]\nkind = \"mpi\"\nslots = [{{ {slot} }}, \
             {{ kind = \"empty\" }}, {{ kind = \"empty\" }}, {{ kind = \"empty\" }}]"
        ));
        assert_eq!(
            unsupported(&def),
            [Component::Cartridge {
                kind,
                mpi_slot: Some(1),
            }],
            "{slot}"
        );
    }
}

#[test]
fn each_joystick_source_brings_a_deluxe_joystick_on_its_side() {
    let scene = compose(&coco3_rgb(
        "[ui]\njoy_left = \"mouse\"\njoy_right = \"keys\"",
    ))
    .unwrap();
    assert_eq!(
        scene.devices[2..],
        [
            floor(
                Role::Joystick(Side::Left),
                Asset::DeluxeJoystick,
                JOYSTICK_LEFT_SPOT
            ),
            floor(
                Role::Joystick(Side::Right),
                Asset::DeluxeJoystick,
                JOYSTICK_RIGHT_SPOT
            ),
        ]
    );
    assert!(scene.mounts.is_empty());
}

#[test]
fn one_joystick_source_brings_one_joystick() {
    let scene = compose(&coco2("[ui]\njoy_right = \"gamepad\"")).unwrap();
    assert_eq!(
        scene.devices[2..],
        [floor(
            Role::Joystick(Side::Right),
            Asset::DeluxeJoystick,
            JOYSTICK_RIGHT_SPOT
        )]
    );
}

#[test]
fn hires_drivewire_and_printer_are_listed_in_order() {
    let def = coco3_rgb(
        "[ui]\njoy_left = \"mouse\"\nhires_left = \"tandy\"\njoy_right = \"keys\"\n\
         hires_right = \"cocomax3\"\n[drivewire]\nenabled = true\n[ports]\nserial = \"dmp130\"",
    );
    assert_eq!(
        unsupported(&def),
        [
            Component::HiResInterface(Side::Left),
            Component::HiResInterface(Side::Right),
            Component::DriveWire,
            Component::Printer(Printer::DMP130),
        ]
    );
}

#[test]
fn dmp105_printer_is_unsupported() {
    let def = coco3_rgb("[ports]\nserial = \"printer\"");
    assert_eq!(unsupported(&def), [Component::Printer(Printer::DMP105)]);
}

#[test]
fn serial_file_capture_adds_nothing() {
    assert!(compose(&coco3_rgb("[ports]\nserial = \"file\"")).is_ok());
}

#[test]
fn unsupported_lists_every_component_in_its_message() {
    let def = def(
        "variant = \"coco1\"",
        "[ui]\nhires_right = \"tandy\"\n[peripherals.cartridge]\nkind = \"orch90\"",
    );
    assert_eq!(
        compose(&def).unwrap_err().to_string(),
        "the 3D view has no model for: CoCo 1, Orchestra-90/CC, hi-res joystick interface (right)"
    );
}

#[test]
fn component_labels() {
    let cases = [
        (Component::CompositeMonitor, "composite monitor"),
        (
            Component::Cartridge {
                kind: CartridgeKind::ExtraROMPak,
                mpi_slot: Some(2),
            },
            "second ROM Pak in Multi-Pak slot 2",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::GamesMaster,
                mpi_slot: None,
            },
            "Games Master Cartridge",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::RTC,
                mpi_slot: None,
            },
            "Disto 4-N-1 RTC",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::RS232,
                mpi_slot: None,
            },
            "Deluxe RS-232 Pak",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::Orch90,
                mpi_slot: None,
            },
            "Orchestra-90/CC",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::SoundSpeech,
                mpi_slot: None,
            },
            "Sound/Speech Cartridge",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::CoCoMax,
                mpi_slot: None,
            },
            "CoCo Max Hi-Res Input Module",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::ExtraFD502,
                mpi_slot: None,
            },
            "second FD-502 controller",
        ),
        (
            Component::Cartridge {
                kind: CartridgeKind::ExtraFD502,
                mpi_slot: Some(3),
            },
            "second FD-502 controller in Multi-Pak slot 3",
        ),
        (
            Component::HiResInterface(Side::Left),
            "hi-res joystick interface (left)",
        ),
        (Component::DriveWire, "DriveWire"),
        (Component::Printer(Printer::DMP105), "DMP-105 printer"),
    ];
    for (component, label) in cases {
        assert_eq!(component.to_string(), label);
    }
}

#[test]
fn asset_ids_match_the_bundle_directories() {
    let cases = [
        (Asset::CoCo3, "trs80-coco3"),
        (Asset::CoCo2, "trs80-coco2"),
        (Asset::CM8, "tandy-cm8"),
        (Asset::AA121W, "rca-tv-bw-AA121W"),
        (Asset::FD502, "tandy-fd502"),
        (Asset::MultiPak, "tandy-multipak"),
        (Asset::CCR81, "radioshack-ccr81"),
        (Asset::DeluxeJoystick, "tandy-deluxe-joystick"),
        (Asset::PredatorCartridge, "predator-cartridge"),
    ];
    for (asset, id) in cases {
        assert_eq!(asset.id(), id);
    }
}

#[test]
fn a_free_slot_gets_a_spare_cartridge() {
    let scene = compose(&coco3_rgb("")).unwrap().with_spare_cartridge();
    assert_eq!(scene.devices[2..], [ROM_PAK]);
    assert_eq!(scene.mounts, [rom_pak_into(COMPUTER_SLOT)]);
    assert!(scene.slot_cartridge());
}

#[test]
fn a_taken_slot_gets_no_spare_cartridge() {
    for cartridge in [
        "[peripherals.cartridge]\nkind = \"rompak\"\npath = \"a.ccc\"",
        "[peripherals.cartridge]\nkind = \"fd502\"",
        MPI_WITH_FD502_IN_SLOT_4,
    ] {
        let scene = compose(&coco3_rgb(cartridge)).unwrap();
        assert_eq!(scene.clone().with_spare_cartridge(), scene, "{cartridge}");
    }
}

#[test]
fn a_rom_pak_in_the_multipak_is_not_the_slot_cartridge() {
    let def = coco3_rgb(
        "[peripherals.cartridge]\nkind = \"mpi\"\nslots = [{ kind = \"rompak\", path = \"a\" }, \
         { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"empty\" }]",
    );
    let scene = compose(&def).unwrap();
    assert!(!scene.slot_cartridge());
    assert!(!compose(&coco3_rgb("")).unwrap().slot_cartridge());
}
