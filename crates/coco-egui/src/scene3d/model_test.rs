use std::f32::consts::FRAC_PI_2;

use glam::{Quat, Vec3};
use serde_json::{Map, Value, json};

use super::*;

fn node(name: &str, parent: Option<usize>, local: Transform) -> Node {
    Node {
        name: name.to_string(),
        parent,
        children: Vec::new(),
        local,
        mesh: None,
        extras: Map::new(),
    }
}

fn moved(translation: Vec3) -> Transform {
    Transform {
        translation,
        ..Transform::IDENTITY
    }
}

fn vertex(position: [f32; 3]) -> Vertex {
    Vertex {
        position,
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        color: [1.0; 4],
    }
}

/// A root moved +X, turned a quarter around +Y under it, and a child of
/// that moved +Z holding a one-triangle mesh. Each step moves along a
/// different axis, so composing in the wrong order lands elsewhere.
fn chain() -> Model {
    let turned = Transform {
        rotation: Quat::from_rotation_y(FRAC_PI_2),
        ..Transform::IDENTITY
    };
    let mut leaf = node("leaf", Some(1), moved(Vec3::Z));
    leaf.mesh = Some(0);
    Model {
        nodes: vec![
            node("root", None, moved(Vec3::X)),
            node("turn", Some(0), turned),
            leaf,
        ],
        roots: vec![0],
        meshes: vec![Mesh {
            primitives: vec![Primitive {
                vertices: vec![vertex([0.0; 3]), vertex([0.0, 2.0, 0.0])],
                indices: vec![0, 1, 0],
                material: Some(1),
            }],
        }],
        ..Model::default()
    }
}

/// Close enough for a few matrix products.
const EPSILON: f32 = 1e-6;

#[test]
fn world_transforms_compose_from_the_root_down() {
    let model = chain();
    // The leaf's +Z turns into +X under the quarter turn, then the root
    // adds its +X. Applied leaf-first instead, the root's +X would turn
    // into −Z and the leaf's +Z cancel it, landing at the origin.
    let origin = model.world(2).transform_point3(Vec3::ZERO);
    assert!(
        origin.abs_diff_eq(Vec3::new(2.0, 0.0, 0.0), EPSILON),
        "{origin}"
    );
    assert!(
        model
            .world(0)
            .transform_point3(Vec3::ZERO)
            .abs_diff_eq(Vec3::X, EPSILON)
    );
}

#[test]
fn bounds_cover_every_vertex_in_root_space() {
    let (min, max) = chain().bounds().unwrap();
    assert!(min.abs_diff_eq(Vec3::new(2.0, 0.0, 0.0), EPSILON), "{min}");
    assert!(max.abs_diff_eq(Vec3::new(2.0, 2.0, 0.0), EPSILON), "{max}");
}

#[test]
fn a_model_without_geometry_has_no_bounds() {
    let mut model = chain();
    model.nodes[2].mesh = None;
    assert_eq!(model.bounds(), None);
}

#[test]
fn ports_are_found_by_their_port_extra_not_their_name() {
    let mut model = chain();
    let mut renamed = node("Port | cassette.001", Some(0), Transform::IDENTITY);
    renamed.extras = match json!({ "port": "cassette", "port_kind": "socket" }) {
        Value::Object(map) => map,
        _ => unreachable!(),
    };
    model.nodes.push(renamed);
    assert_eq!(model.port("cassette"), Some(3));
    assert_eq!(model.port("cassette.001"), None);
    assert_eq!(model.node("Port | cassette.001"), Some(3));
    assert_eq!(model.node("absent"), None);
}

#[test]
fn a_primitive_without_a_known_material_uses_the_default() {
    let model = chain();
    // Material 1 does not exist in this model.
    assert_eq!(
        model.material(&model.meshes[0].primitives[0]),
        &Material::DEFAULT
    );
}

#[test]
fn releasing_pixels_keeps_the_image_size() {
    let mut model = chain();
    model.images.push(Image {
        name: "TEXTURA_x".to_string(),
        width: 2,
        height: 1,
        levels: vec![vec![0; 8], vec![0; 4]],
    });
    model.release_pixels();
    let image = &model.images[0];
    assert_eq!(
        (image.name.as_str(), image.width, image.height),
        ("TEXTURA_x", 2, 1)
    );
    assert!(image.levels.is_empty());
}
