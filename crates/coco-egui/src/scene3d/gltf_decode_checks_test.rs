//! Flat normals, alpha modes, and the GLBs the decoder refuses.

use serde_json::{Value, json};

use super::tests::single;
use super::*;
use crate::scene3d::test_glb::{Bin, FLOAT, UNSIGNED_INT, glb, png};

const PLUS_X: [f32; 3] = [1.0, 0.0, 0.0];
const PLUS_Z: [f32; 3] = [0.0, 0.0, 1.0];
/// A triangle in the XY plane (normal +Z) and one in the YZ plane
/// (normal +X), sharing the edge from the origin up +Y.
const FOLDED: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
];
const FOLDED_INDICES: [u32; 6] = [0, 1, 2, 0, 2, 3];
/// A distinct texture coordinate and color for each `FOLDED` corner.
const FOLDED_UVS: [[f32; 2]; 4] = [[0.0, 0.0], [0.25, 0.0], [0.5, 0.5], [0.75, 1.0]];
const FOLDED_COLORS: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 1.0],
    [0.0, 1.0, 0.0, 1.0],
    [0.0, 0.0, 1.0, 1.0],
    [1.0, 1.0, 1.0, 0.5],
];
/// One opaque texel.
const TEXEL: [u8; 4] = [1, 2, 3, 4];

/// The only primitive of `model`.
fn primitive(model: &Model) -> &Primitive {
    &model.meshes[0].primitives[0]
}

/// A GLB of one primitive with `attributes`, its material's base color
/// texture (`bin`'s first view, a PNG) read through `TEXCOORD_0`;
/// `extra` adds fields to the primitive.
fn textured(bin: Bin, attributes: Value, extra: Value) -> Vec<u8> {
    let mut primitive = json!({ "attributes": attributes, "material": 0 });
    if let Value::Object(extra) = extra {
        primitive.as_object_mut().unwrap().extend(extra);
    }
    bin.finish(json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [primitive] }],
        "materials": [{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }],
        "textures": [{ "source": 0 }],
        "images": [{ "bufferView": 0, "mimeType": PNG_MIME }],
    }))
}

/// A textured primitive of `positions` drawn by `indices`, with the
/// first `FOLDED_UVS` and `FOLDED_COLORS` and without normals.
fn without_normals(positions: &[[f32; 3]], indices: &[u32]) -> Model {
    let mut bin = Bin::default();
    bin.view(&png(1, 1, &TEXEL));
    let attributes = json!({
        "POSITION": bin.floats("VEC3", positions),
        "TEXCOORD_0": bin.floats("VEC2", &FOLDED_UVS[..positions.len()]),
        "COLOR_0": bin.floats("VEC4", &FOLDED_COLORS[..positions.len()]),
    });
    let indices = bin.indices(indices);
    decode(&textured(bin, attributes, json!({ "indices": indices }))).unwrap()
}

#[test]
fn missing_normals_are_flat_per_triangle() {
    let model = without_normals(&FOLDED, &FOLDED_INDICES);
    let primitive = primitive(&model);
    assert_eq!(primitive.indices, [0, 1, 2, 3, 4, 5]);
    let positions: Vec<[f32; 3]> = primitive.vertices.iter().map(|v| v.position).collect();
    let [p0, p1, p2, p3] = FOLDED;
    assert_eq!(positions, [p0, p1, p2, p0, p2, p3]);
    let normals: Vec<[f32; 3]> = primitive.vertices.iter().map(|v| v.normal).collect();
    assert_eq!(normals, [PLUS_Z, PLUS_Z, PLUS_Z, PLUS_X, PLUS_X, PLUS_X]);
}

#[test]
fn flat_shading_keeps_each_corners_uv_and_color() {
    let model = without_normals(&FOLDED, &FOLDED_INDICES);
    let vertices = &primitive(&model).vertices;
    let uvs: Vec<[f32; 2]> = vertices.iter().map(|v| v.uv).collect();
    let [t0, t1, t2, t3] = FOLDED_UVS;
    assert_eq!(uvs, [t0, t1, t2, t0, t2, t3]);
    let colors: Vec<[f32; 4]> = vertices.iter().map(|v| v.color).collect();
    let [c0, c1, c2, c3] = FOLDED_COLORS;
    assert_eq!(colors, [c0, c1, c2, c0, c2, c3]);
}

/// Decodes a textured triangle whose `attribute` (`N` floats of glTF
/// `kind` a vertex) is declared on a view past the binary chunk.
fn with_unreadable<const N: usize>(attribute: &str, kind: &str) -> Result<Model, LoadError> {
    let mut bin = Bin::default();
    bin.view(&png(1, 1, &TEXEL));
    let mut attributes = json!({
        "POSITION": bin.floats("VEC3", &FOLDED[..3]),
        "TEXCOORD_0": bin.floats("VEC2", &FOLDED_UVS[..3]),
    });
    attributes[attribute] = json!(bin.floats_past_chunk::<N>(kind, 3));
    decode(&textured(bin, attributes, json!({})))
}

#[test]
fn unreadable_normals_are_truncated_not_absent() {
    assert_eq!(
        with_unreadable::<3>("NORMAL", "VEC3"),
        Err(LoadError::Truncated)
    );
}

#[test]
fn an_unreadable_texture_uv_set_is_truncated_not_absent() {
    assert_eq!(
        with_unreadable::<2>("TEXCOORD_0", "VEC2"),
        Err(LoadError::Truncated)
    );
}

#[test]
fn unreadable_colors_are_truncated_not_absent() {
    assert_eq!(
        with_unreadable::<4>("COLOR_0", "VEC4"),
        Err(LoadError::Truncated)
    );
}

#[test]
fn a_triangle_without_an_area_gets_the_fallback_normal() {
    let line = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
    let model = without_normals(&line, &[0, 1, 2]);
    let normals: Vec<[f32; 3]> = primitive(&model)
        .vertices
        .iter()
        .map(|v| v.normal)
        .collect();
    assert_eq!(normals, [[0.0, 1.0, 0.0]; 3]);
}

#[test]
fn alpha_modes_decode_with_the_default_cutoff() {
    let glb = Bin::default().finish(json!({
        "asset": { "version": "2.0" },
        "materials": [
            { "alphaMode": "OPAQUE" },
            { "alphaMode": "BLEND" },
            { "alphaMode": "MASK" },
            {},
        ],
    }));
    let alphas: Vec<AlphaMode> = decode(&glb)
        .unwrap()
        .materials
        .iter()
        .map(|m| m.alpha)
        .collect();
    assert_eq!(
        alphas,
        [
            AlphaMode::Opaque,
            AlphaMode::Blend,
            AlphaMode::Mask(0.5),
            AlphaMode::Opaque
        ]
    );
}

#[test]
fn an_image_view_past_the_binary_chunk_is_truncated() {
    let image = json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "byteLength": 64 }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 64 }],
        "images": [{ "bufferView": 0, "mimeType": PNG_MIME }],
    });
    assert_eq!(decode(&glb(&image, &[0; 16])), Err(LoadError::Truncated));
}

/// The binary chunk's view, and one declared past its end.
const IN_CHUNK: usize = 0;
const PAST_CHUNK: usize = 1;

/// A triangle whose positions and indices read views `positions` and
/// `indices` (`IN_CHUNK` holds the positions; `PAST_CHUNK` is past the
/// end of the binary chunk).
fn triangle_reading(positions: usize, indices: usize) -> Vec<u8> {
    let bytes: Vec<u8> = FOLDED[..3]
        .iter()
        .flatten()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    let doc = json!({
        "asset": { "version": "2.0" },
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }],
        "buffers": [{ "byteLength": bytes.len() + 12 }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": bytes.len() },
            { "buffer": 0, "byteOffset": bytes.len(), "byteLength": 12 },
        ],
        "accessors": [
            { "bufferView": positions, "componentType": FLOAT, "count": 3, "type": "VEC3",
              "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0] },
            { "bufferView": indices, "componentType": UNSIGNED_INT, "count": 3, "type": "SCALAR" },
        ],
    });
    glb(&doc, &bytes)
}

#[test]
fn unreadable_indices_are_truncated_not_absent() {
    let glb = triangle_reading(IN_CHUNK, PAST_CHUNK);
    assert_eq!(decode(&glb), Err(LoadError::Truncated));
}

#[test]
fn unreadable_positions_are_truncated() {
    let glb = triangle_reading(PAST_CHUNK, PAST_CHUNK);
    assert_eq!(decode(&glb), Err(LoadError::Truncated));
}

#[test]
fn a_primitive_without_positions_is_not_valid_gltf() {
    let mut bin = Bin::default();
    let normal = bin.floats("VEC3", &[PLUS_Z; 3]);
    let glb = single(bin, json!({ "attributes": { "NORMAL": normal } }));
    assert!(
        matches!(decode(&glb), Err(LoadError::Gltf(ref error)) if error.contains("\"POSITION\"")),
        "{:?}",
        decode(&glb)
    );
}

#[test]
fn a_texture_uv_set_the_primitive_lacks_is_refused() {
    let mut bin = Bin::default();
    let image = bin.view(&png(1, 1, &TEXEL));
    let position = bin.floats("VEC3", &FOLDED[..3]);
    let uv = bin.floats("VEC2", &[[0.0, 0.0]; 3]);
    let glb = bin.finish(json!({
        "asset": { "version": "2.0" },
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{
            "attributes": { "POSITION": position, "TEXCOORD_0": uv }, "material": 0,
        }] }],
        "materials": [{
            "pbrMetallicRoughness": { "baseColorTexture": { "index": 0, "texCoord": 1 } },
        }],
        "textures": [{ "source": 0 }],
        "images": [{ "bufferView": image, "mimeType": PNG_MIME }],
    }));
    assert_eq!(decode(&glb), Err(LoadError::NoUvSet(1)));
}

/// Nodes with `children` lists and nothing else.
fn nodes(children: &[&[usize]]) -> Result<Model, LoadError> {
    let nodes: Vec<_> = children
        .iter()
        .map(|children| json!({ "children": children }))
        .collect();
    decode(&glb(
        &json!({ "asset": { "version": "2.0" }, "nodes": nodes }),
        &[],
    ))
}

#[test]
fn a_node_cycle_is_refused() {
    assert_eq!(nodes(&[&[1], &[0]]), Err(LoadError::NodeGraph(0)));
}

#[test]
fn a_node_with_two_parents_is_refused() {
    assert_eq!(nodes(&[&[2], &[2], &[]]), Err(LoadError::NodeGraph(2)));
}

#[test]
fn a_cycle_beside_a_tree_names_its_first_node() {
    // Node 1's walk stops at node 0, which node 0's walk reached.
    assert_eq!(
        nodes(&[&[1], &[], &[3], &[2]]),
        Err(LoadError::NodeGraph(2))
    );
}

#[test]
fn a_node_reaching_a_cycle_from_below_is_refused() {
    // Node 0 hangs under the 1-2 cycle: walking up from it loops.
    assert_eq!(nodes(&[&[], &[2, 0], &[1]]), Err(LoadError::NodeGraph(0)));
}

#[test]
fn a_node_tree_decodes() {
    let model = nodes(&[&[1], &[2], &[]]).unwrap();
    let parents: Vec<Option<usize>> = model.nodes.iter().map(|n| n.parent).collect();
    assert_eq!(parents, [None, Some(0), Some(1)]);
}

#[test]
fn tree_and_uv_errors_say_what_is_wrong() {
    assert_eq!(
        LoadError::NoUvSet(1).to_string(),
        "a textured mesh primitive has no TEXCOORD_1"
    );
    assert_eq!(
        LoadError::NodeGraph(3).to_string(),
        "node 3 is not part of a node tree"
    );
}
