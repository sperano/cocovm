use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::machine_def::tests::TempDir;
use crate::scene3d::{ASSETS_DIR_ENV, assets_root};

/// The keyboard matrix, row by row from PA0, column by column from PB0, as
/// the assets name the keys (cocovm-3d-assets `trs80-coco3/keymap.py`,
/// `MATRIX_ROWS`), written out here so the fixtures do not come from
/// [`key_position`].
const MATRIX: [[&str; 8]; 7] = [
    ["AT", "A", "B", "C", "D", "E", "F", "G"],
    ["H", "I", "J", "K", "L", "M", "N", "O"],
    ["P", "Q", "R", "S", "T", "U", "V", "W"],
    ["X", "Y", "Z", "UP", "DOWN", "LEFT", "RIGHT", "SPACE"],
    ["0", "1", "2", "3", "4", "5", "6", "7"],
    [
        "8",
        "9",
        "COLON",
        "SEMICOLON",
        "COMMA",
        "MINUS",
        "PERIOD",
        "SLASH",
    ],
    [
        "ENTER", "CLEAR", "BREAK", "ALT", "CTRL", "F1", "F2", "SHIFT",
    ],
];
/// The keys the CoCo 2 lacks, by name.
const COCO3_ONLY: [&str; 4] = ["ALT", "CTRL", "F1", "F2"];
const TRAVEL_M: f64 = 0.004;
const GLB_VERSION: u32 = 2;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;
const GLB_HEADER_LEN: usize = 12;
const CHUNK_HEADER_LEN: usize = 8;
const FLOAT: u32 = 5126;

/// A binary glTF with `json` and an optional binary chunk.
fn glb(json: &Value, bin: &[u8]) -> Vec<u8> {
    let mut text = serde_json::to_vec(json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut bin = bin.to_vec();
    bin.resize(bin.len().next_multiple_of(4), 0);
    let bin_chunk = if bin.is_empty() {
        0
    } else {
        CHUNK_HEADER_LEN + bin.len()
    };
    let total = GLB_HEADER_LEN + CHUNK_HEADER_LEN + text.len() + bin_chunk;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    for word in [GLB_VERSION, total as u32, text.len() as u32, JSON_CHUNK] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&text);
    if !bin.is_empty() {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&BIN_CHUNK.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    out
}

/// A model: `children` (name and extras) under one root node.
fn model(children: &[(&str, Value)]) -> Value {
    let mut nodes: Vec<Value> = children
        .iter()
        .map(|(name, extras)| json!({ "name": name, "extras": extras }))
        .collect();
    let root = nodes.len();
    nodes
        .push(json!({ "name": "Root | move assembly", "children": (0..root).collect::<Vec<_>>() }));
    json!({ "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": [root] }], "nodes": nodes })
}

fn port(name: &str, kind: &str) -> (String, Value) {
    (
        format!("Port | {name}"),
        json!({ "port": name, "port_kind": kind }),
    )
}

fn key(name: &str, row: u64, col: u64) -> (String, Value) {
    let extras =
        json!({ "coco_key": name, "matrix_row": row, "matrix_col": col, "travel_m": TRAVEL_M });
    (format!("key_{name}"), extras)
}

/// Every key of the matrix, both shifts for `SHIFT`, less `skip`.
fn keyboard(skip: &[&str]) -> Vec<(String, Value)> {
    let mut keys = Vec::new();
    for (row, names) in (0u64..).zip(MATRIX) {
        for (col, name) in (0u64..).zip(names) {
            match name {
                _ if skip.contains(&name) => {}
                "SHIFT" => keys.extend([key("SHIFT_L", row, col), key("SHIFT_R", row, col)]),
                _ => keys.push(key(name, row, col)),
            }
        }
    }
    keys
}

fn check_nodes(asset: Option<Asset>, nodes: &[(String, Value)]) -> Vec<Breach> {
    let borrowed: Vec<(&str, Value)> = nodes.iter().map(|(n, e)| (n.as_str(), e.clone())).collect();
    check(asset, &glb(&model(&borrowed), &[]))
}

fn computer(skip: &[&str]) -> Vec<(String, Value)> {
    let mut nodes = keyboard(skip);
    nodes.push(port(CARTRIDGE_SLOT_PORT, "socket"));
    nodes
}

#[test]
fn a_complete_coco3_keeps_the_contract() {
    assert_eq!(check_nodes(Some(Asset::CoCo3), &computer(&[])), []);
}

#[test]
fn a_coco2_needs_no_alt_ctrl_or_function_keys() {
    assert_eq!(check_nodes(Some(Asset::CoCo2), &computer(&COCO3_ONLY)), []);
}

#[test]
fn a_coco2_without_a_shared_key_misses_it() {
    let skip = [COCO3_ONLY.as_slice(), &["A"]].concat();
    let breaches = check_nodes(Some(Asset::CoCo2), &computer(&skip));
    assert_eq!(breaches, [Breach::MissingKey((0, 1))]);
}

#[test]
fn a_coco3_without_its_own_keys_misses_them() {
    let breaches = check_nodes(Some(Asset::CoCo3), &computer(&COCO3_ONLY));
    let missing = [(6, 3), (6, 4), (6, 5), (6, 6)].map(Breach::MissingKey);
    assert_eq!(breaches, missing);
}

#[test]
fn every_matrix_name_maps_to_its_keyboard_rs_position() {
    for (row, names) in (0u8..).zip(MATRIX) {
        for (col, name) in (0u8..).zip(names) {
            assert_eq!(key_position(name), Some((row, col)), "{name}");
        }
    }
    assert_eq!(key_position("SHIFT_L"), Some((6, 7)));
    assert_eq!(key_position("SHIFT_R"), Some((6, 7)));
    for unknown in ["a", "@", "ESC", "AB", ""] {
        assert_eq!(key_position(unknown), None, "{unknown:?}");
    }
}

#[test]
fn a_key_with_the_wrong_matrix_position_is_a_breach() {
    let breaches = check_nodes(None, &[key("A", 0, 2)]);
    let expected = Breach::KeyMatrix {
        key: "A".into(),
        found: Some((0, 2)),
        expected: (0, 1),
    };
    assert_eq!(breaches, [expected]);
}

#[test]
fn a_key_without_matrix_extras_is_a_breach() {
    let nodes = [(
        "key_Q".to_string(),
        json!({ "matrix_row": 2, "travel_m": TRAVEL_M }),
    )];
    let expected = Breach::KeyMatrix {
        key: "Q".into(),
        found: None,
        expected: (2, 1),
    };
    assert_eq!(check_nodes(None, &nodes), [expected]);
}

#[test]
fn a_key_without_positive_travel_is_a_breach() {
    let flat = json!({ "matrix_row": 0, "matrix_col": 1, "travel_m": 0.0 });
    let unset = json!({ "matrix_row": 0, "matrix_col": 2 });
    let nodes = [("key_A".to_string(), flat), ("key_B".to_string(), unset)];
    let expected = [Breach::KeyTravel("A".into()), Breach::KeyTravel("B".into())];
    assert_eq!(check_nodes(None, &nodes), expected);
}

#[test]
fn a_key_keyboard_rs_does_not_have_is_a_breach() {
    let breaches = check_nodes(None, &[key("ESC", 0, 0)]);
    assert_eq!(breaches, [Breach::UnknownKey("ESC".into())]);
}

#[test]
fn ports_need_string_port_and_a_known_port_kind() {
    let nodes = [
        port("good", "lead"),
        port("odd kind", "jack"),
        ("Port | no kind".to_string(), json!({ "port": "no kind" })),
        (
            "Port | numeric".to_string(),
            json!({ "port": 1, "port_kind": "plug" }),
        ),
    ];
    let expected = ["Port | odd kind", "Port | no kind", "Port | numeric"]
        .map(|name| Breach::PortExtras(name.into()));
    assert_eq!(check_nodes(None, &nodes), expected);
}

#[test]
fn two_empties_with_one_port_value_are_a_breach() {
    let mut twin = port("RGB", "socket");
    twin.0 = "Port | RGB.001".into();
    let breaches = check_nodes(None, &[port("RGB", "socket"), twin]);
    assert_eq!(breaches, [Breach::DuplicatePort("RGB".into())]);
}

#[test]
fn a_computer_without_its_cartridge_slot_is_a_breach() {
    let coco2 = check_nodes(Some(Asset::CoCo2), &keyboard(&COCO3_ONLY));
    assert_eq!(coco2, [Breach::MissingPort(CARTRIDGE_SLOT_PORT)]);
    let coco3 = check_nodes(Some(Asset::CoCo3), &keyboard(&[]));
    assert_eq!(coco3, [Breach::MissingPort(CARTRIDGE_SLOT_PORT)]);
}

#[test]
fn a_multipak_needs_its_edge_and_every_slot() {
    let nodes = [
        port("cartridge edge", "plug"),
        port("slot 1", "socket"),
        port("slot 3", "socket"),
    ];
    let breaches = check_nodes(Some(Asset::MultiPak), &nodes);
    assert_eq!(
        breaches,
        [Breach::MissingPort("slot 2"), Breach::MissingPort("slot 4")]
    );

    let edgeless = MULTIPAK_SLOT_PORTS.map(|slot| port(slot, "socket"));
    let breaches = check_nodes(Some(Asset::MultiPak), &edgeless);
    assert_eq!(breaches, [Breach::MissingPort(CARTRIDGE_EDGE_PORT)]);
}

#[test]
fn an_fd502_needs_its_edge_and_its_controller_assembly() {
    let bare = check_nodes(Some(Asset::FD502), &[]);
    let expected = [
        Breach::MissingPort(CARTRIDGE_EDGE_PORT),
        Breach::MissingNode(FD502_CONTROLLER_NODE),
    ];
    assert_eq!(bare, expected);

    let whole = [
        port(CARTRIDGE_EDGE_PORT, "plug"),
        (FD502_CONTROLLER_NODE.to_string(), Value::Null),
    ];
    assert_eq!(check_nodes(Some(Asset::FD502), &whole), []);
}

#[test]
fn a_model_needs_exactly_one_root() {
    let mut two = model(&[("a", Value::Null)]);
    two["scenes"][0]["nodes"] = json!([0, 1]);
    assert_eq!(check(None, &glb(&two, &[])), [Breach::RootNodes(2)]);

    let none = json!({ "asset": { "version": "2.0" } });
    assert_eq!(check(None, &glb(&none, &[])), [Breach::RootNodes(0)]);
}

#[test]
fn a_model_without_a_default_scene_is_checked_on_its_first() {
    let mut one = model(&[("a", Value::Null)]);
    one.as_object_mut().unwrap().remove("scene");
    assert_eq!(check(None, &glb(&one, &[])), []);

    one["scenes"][0]["nodes"] = json!([0, 1]);
    assert_eq!(check(None, &glb(&one, &[])), [Breach::RootNodes(2)]);
}

#[test]
fn a_file_that_is_not_gltf_is_unreadable() {
    let breaches = check(None, b"not a model");
    assert!(
        matches!(breaches.as_slice(), [Breach::Unreadable(_)]),
        "{breaches:?}"
    );
}

/// A display whose screen glass carries `uvs` as `TEXCOORD_0`, or no UV
/// layer when `uvs` is `None`.
fn display(uvs: Option<&[[f32; 2]]>) -> Vec<u8> {
    let count = uvs.map_or(1, <[_]>::len);
    let positions_len = count * 3 * size_of::<f32>();
    let mut bin = vec![0u8; positions_len];
    let mut attributes = json!({ "POSITION": 0 });
    let mut accessors = vec![json!({
        "bufferView": 0, "componentType": FLOAT, "count": count, "type": "VEC3",
        "min": [0.0, 0.0, 0.0], "max": [0.0, 0.0, 0.0],
    })];
    let mut views = vec![json!({ "buffer": 0, "byteLength": positions_len })];
    if let Some(uvs) = uvs {
        let start = bin.len();
        bin.extend(uvs.iter().flatten().flat_map(|c| c.to_le_bytes()));
        attributes["TEXCOORD_0"] = json!(1);
        accessors.push(
            json!({ "bufferView": 1, "componentType": FLOAT, "count": count, "type": "VEC2" }),
        );
        views.push(json!({ "buffer": 0, "byteOffset": start, "byteLength": bin.len() - start }));
    }
    let mut doc = model(&[]);
    doc["nodes"] = json!([{ "name": SCREEN_NODE, "mesh": 0 }, { "name": "Root", "children": [0] }]);
    doc["scenes"][0]["nodes"] = json!([1]);
    doc["meshes"] = json!([{ "primitives": [{ "attributes": attributes }] }]);
    doc["accessors"] = Value::Array(accessors);
    doc["bufferViews"] = Value::Array(views);
    doc["buffers"] = json!([{ "byteLength": bin.len().next_multiple_of(4) }]);
    glb(&doc, &bin)
}

#[test]
fn a_display_with_a_unit_screen_uv_keeps_the_contract() {
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    assert_eq!(check(Some(Asset::CM8), &display(Some(&uvs))), []);
}

#[test]
fn a_screen_uv_outside_the_unit_square_is_a_breach() {
    let uvs = [[0.0, 0.0], [1.5, 0.25], [1.0, 1.0]];
    let breaches = check(Some(Asset::AA121W), &display(Some(&uvs)));
    assert_eq!(breaches, [Breach::ScreenUvOutOfRange([1.5, 0.25])]);
}

#[test]
fn a_screen_without_a_uv_layer_is_a_breach() {
    assert_eq!(
        check(Some(Asset::CM8), &display(None)),
        [Breach::NoScreenUv]
    );
}

#[test]
fn a_display_without_its_screen_is_a_breach() {
    assert_eq!(check_nodes(Some(Asset::AA121W), &[]), [Breach::NoScreen]);
    assert_eq!(check_nodes(Some(Asset::CCR81), &[]), []);
}

#[test]
fn bundle_directories_map_back_to_their_assets() {
    let dirs = [
        ("trs80-coco3", Asset::CoCo3),
        ("trs80-coco2", Asset::CoCo2),
        ("tandy-cm8", Asset::CM8),
        ("rca-tv-bw-AA121W", Asset::AA121W),
        ("tandy-fd502", Asset::FD502),
        ("tandy-multipak", Asset::MultiPak),
        ("radioshack-ccr81", Asset::CCR81),
    ];
    assert_eq!(dirs.map(|(_, asset)| asset), ASSETS);
    for (dir, asset) in dirs {
        assert_eq!(asset_for_dir(dir), Some(asset), "{dir}");
    }
    assert_eq!(asset_for_dir("tandy-deluxe-joystick"), None);
}

/// Every `<root>/<dir>/*.glb`, sorted, with the asset its directory holds.
fn installed_glbs(root: &Path) -> Vec<(Option<Asset>, PathBuf)> {
    let Ok(dirs) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut glbs = Vec::new();
    for dir in dirs
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
    {
        let asset = dir
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(asset_for_dir);
        let Ok(files) = fs::read_dir(&dir) else {
            continue;
        };
        let models = files.flatten().map(|entry| entry.path()).filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
        });
        glbs.extend(models.map(|path| (asset, path)));
    }
    glbs.sort_by(|a, b| a.1.cmp(&b.1));
    glbs
}

#[test]
fn installed_glbs_are_listed_per_asset_directory() {
    let root = TempDir::new("asset-contract-listing");
    let write = |rel: &str| {
        let path = root.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    };
    write("tandy-cm8/tandy_cm8.glb");
    write("tandy-cm8/preview.png");
    write("tandy-deluxe-joystick/STICK.GLB");
    write("NOTICE.glb");
    let found = installed_glbs(root.path());
    let expected = [
        (
            Some(Asset::CM8),
            root.path().join("tandy-cm8/tandy_cm8.glb"),
        ),
        (None, root.path().join("tandy-deluxe-joystick/STICK.GLB")),
    ];
    assert_eq!(found, expected);
}

/// The contract test proper: every GLB of the installed bundle, or of the
/// `COCOVM_3D_ASSETS_DIR` checkout. Skips when there is none.
#[test]
fn every_installed_glb_keeps_the_contract() {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir());
    let glbs = root.as_deref().map(installed_glbs).unwrap_or_default();
    if glbs.is_empty() {
        eprintln!("skipping every_installed_glb_keeps_the_contract: no 3D assets in {root:?}");
        return;
    }
    let failures: Vec<String> = glbs
        .iter()
        .filter_map(|(asset, path)| {
            let breaches = check(*asset, &fs::read(path).unwrap());
            (!breaches.is_empty()).then(|| format!("{}: {breaches:?}", path.display()))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "asset contract breached:\n{}",
        failures.join("\n")
    );
}
