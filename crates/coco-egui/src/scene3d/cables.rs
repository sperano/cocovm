//! The cables between the devices of a [`SceneSpec`], as data: which
//! `Port | …` empties each one joins, the plug molded on each end, its
//! gauge, and the points it is routed through. `cable_mesh.rs` turns them
//! into geometry once the models are placed.
//!
//! The plug shapes and routes are those of the cocovm-3d-assets
//! `desk-scene/layout.json`. Its via points are absolute desk coordinates;
//! here each is anchored to the device it was laid out around (the point
//! minus that device's `layout.json` location), so a route follows its
//! devices wherever the scene puts them. The display, the drive and the
//! recorder sit relative to the computer as in `layout.json` (the recorder
//! mirrored to the computer's left, its jacks still on its own left side),
//! so those routes are the layout's. The joystick leads are invented:
//! `layout.json` has one joystick, beside the CoCo 2.

use super::{COMPUTER_SLOT, FD502_CONTROLLER_NODE, PortRef, Role, SceneSpec, Side};

/// The CM-8's captive RGB lead, where the scene cable replaces it.
pub const RGB_LEAD_PORT: &str = "RGB lead";
/// The CoCo 3's underside RGB header.
pub const RGB_PORT: &str = "RGB";
/// The computers' RF output.
pub const RF_OUT_PORT: &str = "RF out";
/// The TV's UHF antenna terminals.
pub const ANTENNA_PORT: &str = "antenna terminals";
/// The FD-502 ribbon's end at the controller (moves with it).
pub const RIBBON_CONTROLLER_PORT: &str = "ribbon at controller";
/// The FD-502 ribbon's end at the drive.
pub const RIBBON_DRIVE_PORT: &str = "ribbon at drive";
/// The computers' cassette DIN socket.
pub const CASSETTE_PORT: &str = "cassette";
/// The CCR-81's earphone, microphone and remote jacks.
pub const EAR_PORT: &str = "EAR";
pub const MIC_PORT: &str = "MIC";
pub const REM_PORT: &str = "REM";
/// Where the Deluxe Joystick's captive lead leaves its case.
pub const CABLE_EXIT_PORT: &str = "cable exit";
/// The computers' joystick sockets.
pub const JOYSTICK_LEFT_PORT: &str = "joystick left";
pub const JOYSTICK_RIGHT_PORT: &str = "joystick right";

/// A molded plug, in millimeters: its profile across the port's Blender
/// local X and Y, extruded `length` along the port's out axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Plug {
    Box {
        width: f32,
        height: f32,
        length: f32,
    },
    Round {
        radius: f32,
        length: f32,
    },
}

impl Plug {
    /// How far the plug stands out of its port, in millimeters.
    pub fn length(self) -> f32 {
        match self {
            Plug::Box { length, .. } | Plug::Round { length, .. } => length,
        }
    }
}

/// `layout.json` `plugs`.
pub const RGB_PLUG: Plug = Plug::Box {
    width: 27.0,
    height: 11.0,
    length: 5.0,
};
pub const DIN_PLUG: Plug = Plug::Round {
    radius: 7.0,
    length: 20.0,
};
pub const RCA_PLUG: Plug = Plug::Round {
    radius: 4.0,
    length: 18.0,
};
pub const SPADE_PLUG: Plug = Plug::Round {
    radius: 3.0,
    length: 12.0,
};
pub const MINI_PLUG: Plug = Plug::Round {
    radius: 3.0,
    length: 15.0,
};

/// A cable's cross-section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gauge {
    /// A round lead of this radius, in millimeters.
    Round(f32),
    /// The FD-502's flat 34-conductor ribbon.
    Ribbon,
}

/// What a [`Via`]'s offset is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// The device's root (devices on the floor are unrotated).
    Device(Role),
    /// Where the cable leaves its `from` port: the tip of the plug when
    /// it has one, so an offset behind it lies past the plug.
    From,
}

/// A point a cable passes through. `offset` is in millimeters on
/// `layout.json`'s Blender axes: X to the right and Y to the back of the
/// anchor, Z the height above the floor (not above the anchor).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Via {
    pub anchor: Anchor,
    pub offset: [f32; 3],
}

/// One end of a cable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    /// A port; the cable leaves it straight along its out axis, from the
    /// tip of `plug` when it has one.
    Port { port: PortRef, plug: Option<Plug> },
    /// A free point: where the cassette cable splits.
    Point(Via),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cable {
    /// `layout.json`'s name, also the drawn node's.
    pub name: &'static str,
    pub from: End,
    pub to: End,
    pub gauge: Gauge,
    pub via: Vec<Via>,
}

/// How far behind a rear port's plug tip ([`Anchor::From`]) a lead reaches
/// the floor, past its 25 mm lead-out. `layout.json` drops the RF lead
/// 38 mm and the cassette cable 42 mm behind the computer; one rounded
/// value serves both, so these two drops depart from it by 2 mm.
const DROP_BEHIND_MM: f32 = 40.0;
/// The height a round lead's route runs at on the floor (`layout.json`);
/// the mesh lifts it to its own radius where that is more.
const FLOOR_RUN_MM: f32 = 5.0;
/// How far forward of a computer's rear port a joystick lead runs under
/// the case before it heads for the joystick (invented).
const UNDER_CASE_MM: f32 = 150.0;
/// How far behind the joystick's origin its lead comes down to the floor:
/// past the cable exit (64 mm behind, 38 mm up) and its 25 mm lead-out,
/// so the lead rises off the floor only into the exit (invented).
const BEHIND_JOYSTICK_MM: f32 = 130.0;

const fn at(role: Role, x: f32, y: f32, z: f32) -> Via {
    Via {
        anchor: Anchor::Device(role),
        offset: [x, y, z],
    }
}

/// Where a lead from a computer's rear port drops to the floor.
const DROP: Via = Via {
    anchor: Anchor::From,
    offset: [0.0, DROP_BEHIND_MM, FLOOR_RUN_MM],
};

/// The CM-8's RGB lead, back from the monitor, round the CoCo 3's left and
/// beneath it to its underside header (`layout.json` minus the CoCo 3's
/// location).
const RGB_LEAD_VIA: [Via; 6] = [
    at(Role::Computer, -70.0, 650.0, FLOOR_RUN_MM),
    at(Role::Computer, -205.0, 650.0, FLOOR_RUN_MM),
    at(Role::Computer, -205.0, 216.0, FLOOR_RUN_MM),
    at(Role::Computer, 215.0, 216.0, FLOOR_RUN_MM),
    at(Role::Computer, 215.0, 90.0, FLOOR_RUN_MM),
    at(Role::Computer, 130.0, 90.0, FLOOR_RUN_MM),
];

/// The RF lead after its drop, out left of the computer and back to the
/// TV's terminals (`layout.json` minus the CoCo 2's, then the TV's,
/// location).
const RF_LEAD_VIA: [Via; 4] = [
    DROP,
    at(Role::Computer, -220.0, 216.0, FLOOR_RUN_MM),
    at(Role::Display, -220.0, 260.0, FLOOR_RUN_MM),
    at(Role::Display, -134.0, 240.0, 100.0),
];

/// The ribbon from the controller in the computer's slot to the drive's
/// rear (`layout.json` minus the FD-502's location).
const RIBBON_VIA: [Via; 4] = [
    at(Role::Drives, -155.0, -30.0, 8.0),
    at(Role::Drives, -140.0, 40.0, 4.0),
    at(Role::Drives, -140.0, 190.0, 4.0),
    at(Role::Drives, -60.0, 210.0, 18.0),
];

/// Where the cassette cable splits, behind the recorder's left side
/// (`layout.json` minus the CCR-81's location).
const CASSETTE_SPLIT: Via = at(Role::Recorder, -150.0, 180.0, FLOOR_RUN_MM);

/// The cassette cable's three tails, each from the split to its jack.
const CASSETTE_TAILS: [(&str, &str, f32, &[Via]); 3] = [
    (
        "Cassette cable EAR",
        EAR_PORT,
        2.0,
        &[at(Role::Recorder, -122.0, 145.0, FLOOR_RUN_MM)],
    ),
    (
        "Cassette cable MIC",
        MIC_PORT,
        2.0,
        &[
            at(Role::Recorder, -130.0, 140.0, FLOOR_RUN_MM),
            at(Role::Recorder, -128.0, 60.0, FLOOR_RUN_MM),
        ],
    ),
    (
        "Cassette cable REM",
        REM_PORT,
        1.6,
        &[
            at(Role::Recorder, -138.0, 140.0, FLOOR_RUN_MM),
            at(Role::Recorder, -136.0, 70.0, FLOOR_RUN_MM),
        ],
    ),
];

/// The radii of the leads, in millimeters (`layout.json`).
const RGB_LEAD_RADIUS: f32 = 3.0;
const RF_LEAD_RADIUS: f32 = 2.5;
const CASSETTE_RADIUS: f32 = 3.0;
/// The joystick lead's radius, in millimeters (invented, as its route:
/// the RF lead's).
const JOYSTICK_LEAD_RADIUS: f32 = 2.5;

/// Every cable `spec`'s devices take, between ports of devices it holds.
pub fn cables(spec: &SceneSpec) -> Vec<Cable> {
    let mut cables = Vec::new();
    let has = |role| spec.devices.iter().any(|device| device.role == role);
    let display = spec
        .devices
        .iter()
        .find(|device| device.role == Role::Display)
        .map(|device| device.asset);
    if has(Role::Computer) {
        match display {
            Some(super::Asset::CM8) => cables.push(rgb_lead()),
            Some(super::Asset::AA121W) => cables.push(rf_lead()),
            _ => {}
        }
    }
    if let Some(ribbon) = ribbon(spec) {
        cables.push(ribbon);
    }
    if has(Role::Computer) && has(Role::Recorder) {
        cables.extend(cassette_cables());
    }
    for side in [Side::Left, Side::Right] {
        if has(Role::Computer) && has(Role::Joystick(side)) {
            cables.push(joystick_lead(side));
        }
    }
    cables
}

fn port(role: Role, port: &'static str, plug: Option<Plug>) -> End {
    End::Port {
        port: PortRef { role, port },
        plug,
    }
}

fn rgb_lead() -> Cable {
    Cable {
        name: "CM-8 RGB lead",
        from: port(Role::Display, RGB_LEAD_PORT, None),
        to: port(Role::Computer, RGB_PORT, Some(RGB_PLUG)),
        gauge: Gauge::Round(RGB_LEAD_RADIUS),
        via: RGB_LEAD_VIA.to_vec(),
    }
}

fn rf_lead() -> Cable {
    Cable {
        name: "RF lead",
        from: port(Role::Computer, RF_OUT_PORT, Some(RCA_PLUG)),
        to: port(Role::Display, ANTENNA_PORT, Some(SPADE_PLUG)),
        gauge: Gauge::Round(RF_LEAD_RADIUS),
        via: RF_LEAD_VIA.to_vec(),
    }
}

/// The FD-502 ribbon, when the drive is on the floor and its controller
/// seated. The layout's route fits the controller in the computer's own
/// slot; from a Multi-Pak slot the ribbon runs straight between the two
/// lead-outs.
fn ribbon(spec: &SceneSpec) -> Option<Cable> {
    let mount = spec.mounts.iter().find(|mount| {
        mount.plug.role == Role::Drives && mount.carries == Some(FD502_CONTROLLER_NODE)
    })?;
    let via = if mount.socket == COMPUTER_SLOT {
        RIBBON_VIA.to_vec()
    } else {
        Vec::new()
    };
    Some(Cable {
        name: "FD-502 ribbon",
        from: port(Role::Drives, RIBBON_CONTROLLER_PORT, None),
        to: port(Role::Drives, RIBBON_DRIVE_PORT, None),
        gauge: Gauge::Ribbon,
        via,
    })
}

fn cassette_cables() -> Vec<Cable> {
    let trunk = Cable {
        name: "Cassette cable",
        from: port(Role::Computer, CASSETTE_PORT, Some(DIN_PLUG)),
        to: End::Point(CASSETTE_SPLIT),
        gauge: Gauge::Round(CASSETTE_RADIUS),
        via: vec![DROP],
    };
    let tails = CASSETTE_TAILS
        .iter()
        .map(|&(name, jack, radius, via)| Cable {
            name,
            from: End::Point(CASSETTE_SPLIT),
            to: port(Role::Recorder, jack, Some(MINI_PLUG)),
            gauge: Gauge::Round(radius),
            via: via.to_vec(),
        });
    std::iter::once(trunk).chain(tails).collect()
}

/// A joystick's lead: dropped behind the computer's rear socket, run
/// forward beneath the case (as the CM-8's RGB lead runs beneath the
/// CoCo 3), then along the floor to the back of the joystick in front.
fn joystick_lead(side: Side) -> Cable {
    let (name, socket) = match side {
        Side::Left => ("Joystick lead left", JOYSTICK_LEFT_PORT),
        Side::Right => ("Joystick lead right", JOYSTICK_RIGHT_PORT),
    };
    let floor = JOYSTICK_LEAD_RADIUS;
    Cable {
        name,
        from: port(Role::Computer, socket, Some(DIN_PLUG)),
        to: port(Role::Joystick(side), CABLE_EXIT_PORT, None),
        gauge: Gauge::Round(JOYSTICK_LEAD_RADIUS),
        via: vec![
            Via {
                anchor: Anchor::From,
                offset: [0.0, DROP_BEHIND_MM, floor],
            },
            Via {
                anchor: Anchor::From,
                offset: [0.0, -UNDER_CASE_MM, floor],
            },
            at(Role::Joystick(side), 0.0, BEHIND_JOYSTICK_MM, floor),
        ],
    }
}

#[cfg(test)]
#[path = "cables_test.rs"]
mod tests;
