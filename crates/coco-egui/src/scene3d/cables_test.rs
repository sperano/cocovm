use super::*;
use crate::machine_def::MachineDef;
use crate::scene3d::compose;

/// A definition from `[hardware]` keys plus any further TOML sections.
fn def(hardware: &str, rest: &str) -> MachineDef {
    let text = format!(
        "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n{hardware}\n{rest}"
    );
    toml::from_str(&text).unwrap()
}

const COCO3_RGB: &str = "variant = \"coco3\"\ndisplay = \"rgb\"";
const COCO2: &str = "variant = \"coco2\"";
const FD502: &str = "[peripherals.cartridge]\nkind = \"fd502\"";
const MPI_WITH_FD502: &str = "[peripherals.cartridge]\nkind = \"mpi\"\nslots = [\
    { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"empty\" }, { kind = \"fd502\" }]";

fn composed(hardware: &str, rest: &str) -> Vec<Cable> {
    cables(&compose(&def(hardware, rest)).unwrap())
}

fn names(cables: &[Cable]) -> Vec<&'static str> {
    cables.iter().map(|cable| cable.name).collect()
}

fn find<'a>(cables: &'a [Cable], name: &str) -> &'a Cable {
    cables.iter().find(|cable| cable.name == name).unwrap()
}

fn port_end(role: Role, port: &'static str, plug: Option<Plug>) -> End {
    End::Port {
        port: PortRef { role, port },
        plug,
    }
}

#[test]
fn coco3_on_its_cm8_takes_the_rgb_lead_from_monitor_to_header() {
    let cables = composed(COCO3_RGB, "");
    assert_eq!(names(&cables), ["CM-8 RGB lead"]);
    let lead = &cables[0];
    assert_eq!(lead.from, port_end(Role::Display, RGB_LEAD_PORT, None));
    assert_eq!(lead.to, port_end(Role::Computer, RGB_PORT, Some(RGB_PLUG)));
    assert_eq!(lead.gauge, Gauge::Round(3.0));
    // layout.json's first via, (-570, 530, 5), minus the CoCo 3's
    // location (-500, -120).
    assert_eq!(lead.via[0], at(Role::Computer, -70.0, 650.0, 5.0));
    assert_eq!(lead.via.len(), 6);
}

#[test]
fn a_tv_takes_the_rf_lead_on_either_computer() {
    for hardware in [COCO2, "variant = \"coco3\"\ndisplay = \"tv-bw\""] {
        let cables = composed(hardware, "");
        assert_eq!(names(&cables), ["RF lead"], "{hardware}");
        let lead = &cables[0];
        assert_eq!(
            lead.from,
            port_end(Role::Computer, RF_OUT_PORT, Some(RCA_PLUG))
        );
        assert_eq!(
            lead.to,
            port_end(Role::Display, ANTENNA_PORT, Some(SPADE_PLUG))
        );
        assert_eq!(lead.gauge, Gauge::Round(2.5));
        // Dropped behind the port, then layout.json's route; its last
        // via, (366, 540, 100), minus the TV's location (500, 300).
        assert_eq!(lead.via.first(), Some(&DROP));
        assert_eq!(
            lead.via.last(),
            Some(&at(Role::Display, -134.0, 240.0, 100.0))
        );
    }
}

#[test]
fn ribbon_takes_the_layout_route_from_the_computers_slot() {
    let cables = composed(COCO3_RGB, FD502);
    let ribbon = find(&cables, "FD-502 ribbon");
    assert_eq!(
        ribbon.from,
        port_end(Role::Drives, RIBBON_CONTROLLER_PORT, None)
    );
    assert_eq!(ribbon.to, port_end(Role::Drives, RIBBON_DRIVE_PORT, None));
    assert_eq!(ribbon.gauge, Gauge::Ribbon);
    // layout.json's (-215, -30, 8) minus the FD-502's location (-60, 0).
    assert_eq!(ribbon.via[0], at(Role::Drives, -155.0, -30.0, 8.0));
    assert_eq!(ribbon.via.len(), 4);
}

#[test]
fn ribbon_from_a_multipak_slot_runs_straight() {
    let cables = composed(COCO3_RGB, MPI_WITH_FD502);
    assert_eq!(find(&cables, "FD-502 ribbon").via, []);
}

#[test]
fn no_controller_no_ribbon() {
    assert_eq!(names(&composed(COCO3_RGB, "")), ["CM-8 RGB lead"]);
}

#[test]
fn tape_splits_the_cassette_cable_to_the_three_jacks() {
    let cables = composed(COCO2, "[media]\ntape = \"a.cas\"");
    assert_eq!(
        names(&cables),
        [
            "RF lead",
            "Cassette cable",
            "Cassette cable EAR",
            "Cassette cable MIC",
            "Cassette cable REM"
        ]
    );
    let split = End::Point(at(Role::Recorder, -150.0, 180.0, 5.0));
    let trunk = find(&cables, "Cassette cable");
    assert_eq!(
        trunk.from,
        port_end(Role::Computer, CASSETTE_PORT, Some(DIN_PLUG))
    );
    assert_eq!(trunk.to, split);
    assert_eq!(trunk.via, [DROP]);
    for (name, jack, radius) in [
        ("Cassette cable EAR", EAR_PORT, 2.0),
        ("Cassette cable MIC", MIC_PORT, 2.0),
        ("Cassette cable REM", REM_PORT, 1.6),
    ] {
        let tail = find(&cables, name);
        assert_eq!(tail.from, split, "{name}");
        assert_eq!(
            tail.to,
            port_end(Role::Recorder, jack, Some(MINI_PLUG)),
            "{name}"
        );
        assert_eq!(tail.gauge, Gauge::Round(radius), "{name}");
    }
}

#[test]
fn each_joystick_takes_a_lead_from_its_own_socket() {
    let cables = composed(
        COCO3_RGB,
        "[ui]\njoy_left = \"mouse\"\njoy_right = \"keys\"",
    );
    for (name, side, socket) in [
        ("Joystick lead left", Side::Left, JOYSTICK_LEFT_PORT),
        ("Joystick lead right", Side::Right, JOYSTICK_RIGHT_PORT),
    ] {
        let lead = find(&cables, name);
        assert_eq!(lead.from, port_end(Role::Computer, socket, Some(DIN_PLUG)));
        assert_eq!(
            lead.to,
            port_end(Role::Joystick(side), CABLE_EXIT_PORT, None)
        );
        assert_eq!(lead.gauge, Gauge::Round(2.5));
        let behind = lead.via.iter().map(|via| (via.anchor, via.offset[1]));
        assert_eq!(
            behind.collect::<Vec<_>>(),
            [
                (Anchor::From, 40.0),
                (Anchor::From, -150.0),
                (Anchor::Device(Role::Joystick(side)), 130.0)
            ]
        );
        assert!(
            lead.via.iter().all(|via| via.offset[2] == 2.5),
            "on the floor"
        );
    }
}

#[test]
fn one_joystick_one_lead() {
    let cables = composed(COCO3_RGB, "[ui]\njoy_right = \"keys\"");
    assert_eq!(names(&cables), ["CM-8 RGB lead", "Joystick lead right"]);
}

#[test]
fn no_computer_no_cables() {
    let mut spec = compose(&def(COCO3_RGB, "[media]\ntape = \"a.cas\"")).unwrap();
    spec.devices.retain(|device| device.role != Role::Computer);
    assert_eq!(cables(&spec), []);
}

#[test]
fn plug_length_is_its_extrusion() {
    assert_eq!(RGB_PLUG.length(), 5.0);
    assert_eq!(DIN_PLUG.length(), 20.0);
}
