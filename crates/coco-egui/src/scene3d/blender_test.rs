use glam::Vec3;
use serde_json::{Map, Value, json};

use super::*;
use crate::scene3d::gltf_decode::load;
use crate::scene3d::model_loader::model_path;
use crate::scene3d::{ASSETS_DIR_ENV, Asset, assets_root};

fn extras(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

#[test]
fn millimeter_numbers_become_meters() {
    let mut map = extras(json!({ "insert_depth_mm": 64, "pressed_travel_mm": 2.5 }));
    convert_extras(&mut map);
    assert_eq!(
        map,
        extras(json!({ "insert_depth_m": 0.064, "pressed_travel_m": 0.0025 }))
    );
}

#[test]
fn millimeter_arrays_become_meters() {
    let mut map = extras(json!({ "slot_offsets_mm": [-15.0, 0.0, 5] }));
    convert_extras(&mut map);
    assert_eq!(
        map,
        extras(json!({ "slot_offsets_m": [-0.015, 0.0, 0.005] }))
    );
}

#[test]
fn an_existing_meter_extra_is_not_overwritten() {
    let original = json!({ "insert_depth_m": 0.05, "insert_depth_mm": 64 });
    let mut map = extras(original.clone());
    convert_extras(&mut map);
    assert_eq!(map, extras(original));
}

#[test]
fn other_extras_are_left_alone() {
    let original = json!({
        "travel_m": 0.004,
        "open_rotation_x_deg": 85,
        "usage": "Translate local -Z by pressed_travel_mm to press.",
        "label_mm": "not a length",
        "mixed_mm": [1, "two"],
    });
    let mut map = extras(original.clone());
    convert_extras(&mut map);
    assert_eq!(map, extras(original));
}

#[test]
fn blender_axes_map_to_the_gltf_frame() {
    assert_eq!(local_axis(Vec3::X), Vec3::X);
    assert_eq!(local_axis(Vec3::Y), Vec3::NEG_Z);
    assert_eq!(local_axis(Vec3::Z), Vec3::Y);
    assert_eq!(local_axis(Vec3::NEG_Z), Vec3::NEG_Y);
}

/// How closely a port's cable direction must line up with the rear.
const MIN_ALIGNMENT: f32 = 0.99;

/// The contract puts a port's Blender +Z out along the cable, so on the
/// CoCo 3's rear panel [`local_axis`] of it must point backwards (−Z).
#[test]
fn installed_coco3_rear_ports_point_back_along_blender_z() {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir());
    let Some(path) = root
        .map(|root| model_path(&root, Asset::CoCo3))
        .filter(|path| path.is_file())
    else {
        eprintln!("skipping: the CoCo 3 model is not installed");
        return;
    };
    let model = load(&path).unwrap();
    for port in ["cassette", "serial", "joystick left", "joystick right"] {
        let node = model.port(port).unwrap_or_else(|| panic!("no port {port}"));
        let out = model.world(node).transform_vector3(local_axis(Vec3::Z));
        assert!(out.dot(Vec3::NEG_Z) > MIN_ALIGNMENT, "{port}: {out}");
    }
}
