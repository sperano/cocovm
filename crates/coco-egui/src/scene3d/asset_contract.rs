//! The parts of the cocovm-3d-assets contract (that repository's
//! `CLAUDE.md`, "Conventions shared across models") the 3D view relies on,
//! checked against one GLB. Test-only: `asset_contract_test.rs` runs it on
//! every installed GLB of the bundle.

use std::collections::{BTreeMap, BTreeSet};

use coco_core::keyboard::{
    self, ALT, AT, BREAK, CLEAR, CTRL, DOWN, ENTER, F1, F2, LEFT, Pos, RIGHT, SHIFT, SPACE, UP,
};
use gltf::buffer::Source;
use gltf::{Document, Gltf, Node};
use serde_json::{Map, Value};

use super::joystick::{FIRE_BUTTON_NODE, STICK_NODE};
use super::{
    Asset, CARTRIDGE_EDGE_PORT, CARTRIDGE_SLOT_PORT, FD502_CONTROLLER_NODE, MULTIPAK_SLOT_PORTS,
};

/// Every asset the scene composes, to map a bundle directory back to one.
pub const ASSETS: [Asset; 9] = [
    Asset::CoCo3,
    Asset::CoCo2,
    Asset::CM8,
    Asset::AA121W,
    Asset::FD502,
    Asset::MultiPak,
    Asset::CCR81,
    Asset::DeluxeJoystick,
    Asset::PredatorCartridge,
];

pub use super::SCREEN_NODE;
/// The glTF attribute set the glass's `Screen UV` layer exports as.
pub const SCREEN_UV_SET: u32 = 0;
/// The `Screen UV` layer spans 0..1 on both axes.
const UV_RANGE: std::ops::RangeInclusive<f32> = 0.0..=1.0;
pub use super::pick::KEY_PREFIX;
/// Prefix of a connector empty.
pub const PORT_PREFIX: &str = "Port | ";
/// The `port_kind` values the contract defines.
pub const PORT_KINDS: [&str; 3] = ["socket", "plug", "lead"];
/// The CoCo 3 keys the CoCo 2 keyboard lacks (cocovm-3d-assets
/// `trs80-coco3/keymap.py`, `NEW_KEYS`).
pub const COCO3_ONLY_KEYS: [Pos; 4] = [ALT, CTRL, F1, F2];

/// One way a GLB breaks the contract.
#[derive(Debug, Clone, PartialEq)]
pub enum Breach {
    /// Not a glTF 2.0 file the loader accepts.
    Unreadable(String),
    /// The default scene does not hold exactly one root node.
    RootNodes(usize),
    /// A display without its screen glass.
    NoScreen,
    /// The screen glass has no `Screen UV` layer.
    NoScreenUv,
    /// A `Screen UV` coordinate outside 0..1.
    ScreenUvOutOfRange([f32; 2]),
    /// A `key_<NAME>` node whose name `keyboard.rs` has no key for.
    UnknownKey(String),
    /// A key whose `matrix_row`/`matrix_col` extras are missing or are not
    /// its `keyboard.rs` position.
    KeyMatrix {
        key: String,
        found: Option<(u64, u64)>,
        expected: Pos,
    },
    /// A key without a positive `travel_m` extra.
    KeyTravel(String),
    /// A matrix position of the computer's keyboard with no key node.
    MissingKey(Pos),
    /// A `Port | …` empty without string `port` and `port_kind` extras, or
    /// with a `port_kind` outside [`PORT_KINDS`]; holds the node name.
    PortExtras(String),
    /// Two empties share one `port` value, so a lookup by it is ambiguous.
    DuplicatePort(String),
    /// A `port` the scene composition mounts by, absent from the asset.
    MissingPort(&'static str),
    /// A node the scene composition moves by name, absent from the asset.
    MissingNode(&'static str),
}

/// The asset a bundle directory holds, `None` for one the scene does not
/// compose yet.
pub fn asset_for_dir(dir: &str) -> Option<Asset> {
    ASSETS.into_iter().find(|asset| asset.id() == dir)
}

/// Every breach of the contract in `glb`, a model of `asset` (`None`: only
/// the rules every asset follows).
pub fn check(asset: Option<Asset>, glb: &[u8]) -> Vec<Breach> {
    let gltf = match Gltf::from_slice(glb) {
        Ok(gltf) => gltf,
        Err(error) => return vec![Breach::Unreadable(error.to_string())],
    };
    let mut breaches = Vec::new();
    check_root(&gltf.document, &mut breaches);
    if matches!(asset, Some(Asset::CM8 | Asset::AA121W)) {
        check_screen(&gltf, &mut breaches);
    }
    check_keys(asset, &gltf.document, &mut breaches);
    let ports = check_ports(&gltf.document, &mut breaches);
    for port in composed_ports(asset) {
        if !ports.contains(port) {
            breaches.push(Breach::MissingPort(port));
        }
    }
    for node in moved_nodes(asset) {
        if named(&gltf.document, node).is_none() {
            breaches.push(Breach::MissingNode(node));
        }
    }
    breaches
}

fn check_root(document: &Document, breaches: &mut Vec<Breach>) {
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    let roots = scene.map_or(0, |scene| scene.nodes().count());
    if roots != 1 {
        breaches.push(Breach::RootNodes(roots));
    }
}

fn named<'a>(document: &'a Document, name: &str) -> Option<Node<'a>> {
    document.nodes().find(|node| node.name() == Some(name))
}

fn check_screen(gltf: &Gltf, breaches: &mut Vec<Breach>) {
    let Some(mesh) = named(&gltf.document, SCREEN_NODE).and_then(|node| node.mesh()) else {
        breaches.push(Breach::NoScreen);
        return;
    };
    let blob = gltf.blob.as_deref();
    let buffers = |buffer: gltf::Buffer| match buffer.source() {
        Source::Bin => blob,
        Source::Uri(_) => None,
    };
    let mut layers = 0;
    for primitive in mesh.primitives() {
        let reader = primitive.reader(buffers);
        let Some(coords) = reader.read_tex_coords(SCREEN_UV_SET) else {
            continue;
        };
        layers += 1;
        let outside = coords
            .into_f32()
            .find(|uv| !uv.iter().all(|c| UV_RANGE.contains(c)));
        if let Some(uv) = outside {
            breaches.push(Breach::ScreenUvOutOfRange(uv));
        }
    }
    if layers == 0 {
        breaches.push(Breach::NoScreenUv);
    }
}

/// `node`'s extras as a JSON object; empty when it has none.
fn extras(node: &Node) -> Map<String, Value> {
    node.extras()
        .as_ref()
        .and_then(|raw| serde_json::from_str(raw.get()).ok())
        .unwrap_or_default()
}

/// The `keyboard.rs` position of the key a `key_<NAME>` node names.
pub fn key_position(name: &str) -> Option<Pos> {
    let named = match name {
        "AT" => AT,
        "UP" => UP,
        "DOWN" => DOWN,
        "LEFT" => LEFT,
        "RIGHT" => RIGHT,
        "SPACE" => SPACE,
        "ENTER" => ENTER,
        "CLEAR" => CLEAR,
        "BREAK" => BREAK,
        "ALT" => ALT,
        "CTRL" => CTRL,
        "F1" => F1,
        "F2" => F2,
        "SHIFT" | "SHIFT_L" | "SHIFT_R" => SHIFT,
        _ => return glyph_key(name),
    };
    Some(named)
}

/// A letter, digit or punctuation key, through `keyboard::char_key`.
fn glyph_key(name: &str) -> Option<Pos> {
    let glyph = match name {
        "COLON" => ':',
        "SEMICOLON" => ';',
        "COMMA" => ',',
        "MINUS" => '-',
        "PERIOD" => '.',
        "SLASH" => '/',
        _ => {
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_uppercase() || c.is_ascii_digit() => c,
                _ => return None,
            }
        }
    };
    keyboard::char_key(glyph).map(|(pos, _)| pos)
}

/// The matrix positions `asset`'s keyboard has; empty for a non-computer.
pub fn keyboard_positions(asset: Option<Asset>) -> BTreeSet<Pos> {
    let all = (0..keyboard::ROWS as u8)
        .flat_map(|row| (0..keyboard::COLS as u8).map(move |col| (row, col)));
    match asset {
        Some(Asset::CoCo3) => all.collect(),
        Some(Asset::CoCo2) => all.filter(|pos| !COCO3_ONLY_KEYS.contains(pos)).collect(),
        _ => BTreeSet::new(),
    }
}

fn check_keys(asset: Option<Asset>, document: &Document, breaches: &mut Vec<Breach>) {
    let mut covered = BTreeSet::new();
    for node in document.nodes() {
        let Some(key) = node.name().and_then(|name| name.strip_prefix(KEY_PREFIX)) else {
            continue;
        };
        let Some(expected) = key_position(key) else {
            breaches.push(Breach::UnknownKey(key.to_string()));
            continue;
        };
        let extras = extras(&node);
        let field = |name: &str| extras.get(name).and_then(Value::as_u64);
        let found = field("matrix_row").zip(field("matrix_col"));
        if found == Some((u64::from(expected.0), u64::from(expected.1))) {
            covered.insert(expected);
        } else {
            let key = key.to_string();
            breaches.push(Breach::KeyMatrix {
                key,
                found,
                expected,
            });
        }
        let travel = extras.get("travel_m").and_then(Value::as_f64);
        if !travel.is_some_and(|travel| travel.is_finite() && travel > 0.0) {
            breaches.push(Breach::KeyTravel(key.to_string()));
        }
    }
    let missing = keyboard_positions(asset)
        .into_iter()
        .filter(|pos| !covered.contains(pos));
    breaches.extend(missing.map(Breach::MissingKey));
}

/// Checks every `Port | …` empty and returns their `port` values.
fn check_ports(document: &Document, breaches: &mut Vec<Breach>) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for node in document.nodes() {
        let Some(name) = node.name().filter(|name| name.starts_with(PORT_PREFIX)) else {
            continue;
        };
        let extras = extras(&node);
        let text = |field: &str| extras.get(field).and_then(Value::as_str);
        match (text("port"), text("port_kind")) {
            (Some(port), Some(kind)) if PORT_KINDS.contains(&kind) => {
                *seen.entry(port.to_string()).or_default() += 1;
            }
            _ => breaches.push(Breach::PortExtras(name.to_string())),
        }
    }
    let duplicates = seen.iter().filter(|(_, count)| **count > 1);
    breaches.extend(duplicates.map(|(port, _)| Breach::DuplicatePort(port.clone())));
    seen.into_keys().collect()
}

/// The nodes the scene moves `asset` by, by name: the FD-502 controller
/// into its slot, the joystick's stick and fire button after its port.
pub fn moved_nodes(asset: Option<Asset>) -> &'static [&'static str] {
    match asset {
        Some(Asset::FD502) => &[FD502_CONTROLLER_NODE],
        Some(Asset::DeluxeJoystick) => &[STICK_NODE, FIRE_BUTTON_NODE],
        _ => &[],
    }
}

/// The `port` values the scene composition (`scene3d.rs`) mounts `asset` by.
pub fn composed_ports(asset: Option<Asset>) -> Vec<&'static str> {
    match asset {
        Some(Asset::CoCo3 | Asset::CoCo2) => vec![CARTRIDGE_SLOT_PORT],
        Some(Asset::FD502 | Asset::PredatorCartridge) => vec![CARTRIDGE_EDGE_PORT],
        Some(Asset::MultiPak) => std::iter::once(CARTRIDGE_EDGE_PORT)
            .chain(MULTIPAK_SLOT_PORTS)
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "asset_contract_test.rs"]
mod tests;
