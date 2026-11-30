use glam::{Quat, Vec3};
use serde_json::{Value, json};

use super::*;
use crate::machine_def::tests::TempDir;
use crate::scene3d::model_loader::model_path;
use crate::scene3d::test_glb::{Bin, png};
use crate::scene3d::{ASSETS_DIR_ENV, Asset, assets_root};

/// glTF sampler enums.
const NEAREST: u32 = 9728;
const LINEAR_MIPMAP_NEAREST: u32 = 9985;
const CLAMP_TO_EDGE: u32 = 33071;
const MIRRORED_REPEAT: u32 = 33648;
/// glTF primitive modes.
const POINTS: u32 = 0;
const TRIANGLE_STRIP: u32 = 5;
const TRIANGLE_FAN: u32 = 6;

const TEXTURE_WIDTH: u32 = 4;
const TEXTURE_HEIGHT: u32 = 2;
/// A 4×2 RGBA texture, each pixel distinct.
fn texels() -> Vec<u8> {
    (0..TEXTURE_WIDTH * TEXTURE_HEIGHT)
        .flat_map(|i| [i as u8 * 30, 255 - i as u8 * 30, 7, 255])
        .collect()
}

const POSITIONS: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 0.0, -1.0],
    [0.0, 0.0, -1.0],
];
const NORMALS: [[f32; 3]; 4] = [[0.0, 1.0, 0.0]; 4];
const UV0: [[f32; 2]; 4] = [[0.0, 0.0], [0.1, 0.0], [0.1, 0.1], [0.0, 0.1]];
const UV1: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
const COLORS: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 1.0],
    [0.0, 1.0, 0.0, 1.0],
    [0.0, 0.0, 1.0, 1.0],
    [1.0, 1.0, 1.0, 0.5],
];
const QUAD: [u32; 6] = [0, 1, 2, 0, 2, 3];
const ROOT_TRANSLATION: [f32; 3] = [0.25, 0.0, -0.5];
const BASE_COLOR: [f32; 4] = [0.5, 0.25, 1.0, 1.0];
const ALPHA_CUTOFF: f32 = 0.3;

/// A textured quad under a root, beside a port: the texture read through
/// `TEXCOORD_1`, vertex colors, a sampler, a millimeter extra.
fn textured() -> Vec<u8> {
    let mut bin = Bin::default();
    let image = bin.view(&png(TEXTURE_WIDTH, TEXTURE_HEIGHT, &texels()));
    let attributes = json!({
        "POSITION": bin.floats("VEC3", &POSITIONS),
        "NORMAL": bin.floats("VEC3", &NORMALS),
        "TEXCOORD_0": bin.floats("VEC2", &UV0),
        "TEXCOORD_1": bin.floats("VEC2", &UV1),
        "COLOR_0": bin.floats("VEC4", &COLORS),
    });
    let indices = bin.indices(&QUAD);
    bin.finish(json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [
            { "name": "Root | move assembly", "translation": ROOT_TRANSLATION, "children": [1, 2] },
            { "name": "Body", "mesh": 0, "extras": { "insert_depth_mm": 64 } },
            { "name": "Port | cartridge edge", "rotation": [0.0, 0.0, 1.0, 0.0],
              "extras": { "port": "cartridge edge", "port_kind": "plug" } },
        ],
        "meshes": [{ "primitives": [{ "attributes": attributes, "indices": indices, "material": 0 }] }],
        "materials": [{
            "name": "TEXTURE",
            "pbrMetallicRoughness": {
                "baseColorFactor": BASE_COLOR,
                "baseColorTexture": { "index": 0, "texCoord": 1 },
            },
            "alphaMode": "MASK",
            "alphaCutoff": ALPHA_CUTOFF,
            "doubleSided": true,
        }],
        "textures": [{ "source": 0, "sampler": 0 }],
        "samplers": [{
            "magFilter": NEAREST, "minFilter": LINEAR_MIPMAP_NEAREST,
            "wrapS": CLAMP_TO_EDGE, "wrapT": MIRRORED_REPEAT,
        }],
        "images": [{ "name": "TEXTURA_test", "bufferView": image, "mimeType": "image/png" }],
    }))
}

/// One node with one mesh of `primitive` (its `attributes` and other
/// fields), the accessors in `bin`.
pub(super) fn single(bin: Bin, primitive: Value) -> Vec<u8> {
    bin.finish(json!({
        "asset": { "version": "2.0" },
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [primitive] }],
    }))
}

#[test]
fn the_node_hierarchy_is_kept_with_names_and_transforms() {
    let model = decode(&textured()).unwrap();
    assert_eq!(model.roots, [0]);
    let names: Vec<&str> = model.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(
        names,
        ["Root | move assembly", "Body", "Port | cartridge edge"]
    );
    assert_eq!(model.nodes[0].children, [1, 2]);
    assert_eq!(model.nodes[0].parent, None);
    assert_eq!(model.nodes[1].parent, Some(0));
    assert_eq!(model.nodes[2].parent, Some(0));
    assert_eq!(
        model.nodes[0].local.translation,
        Vec3::from(ROOT_TRANSLATION)
    );
    assert_eq!(
        model.nodes[2].local.rotation,
        Quat::from_xyzw(0.0, 0.0, 1.0, 0.0)
    );
    assert_eq!(model.nodes[0].mesh, None);
    assert_eq!(model.nodes[1].mesh, Some(0));
    assert_eq!(model.port("cartridge edge"), Some(2));
}

#[test]
fn millimeter_extras_are_meters_once_loaded() {
    let model = decode(&textured()).unwrap();
    let extras = &model.nodes[1].extras;
    assert_eq!(extras.get("insert_depth_m"), Some(&json!(0.064)));
    assert_eq!(extras.get("insert_depth_mm"), None);
}

#[test]
fn vertices_carry_colors_and_the_textures_uv_set() {
    let model = decode(&textured()).unwrap();
    let primitive = &model.meshes[0].primitives[0];
    assert_eq!(primitive.indices, QUAD);
    assert_eq!(primitive.material, Some(0));
    let expected: Vec<Vertex> = (0..POSITIONS.len())
        .map(|i| Vertex {
            position: POSITIONS[i],
            normal: NORMALS[i],
            uv: UV1[i],
            color: COLORS[i],
        })
        .collect();
    assert_eq!(primitive.vertices, expected);
}

#[test]
fn materials_keep_base_color_texture_alpha_and_sides() {
    let model = decode(&textured()).unwrap();
    assert_eq!(
        model.materials,
        [Material {
            name: "TEXTURE".to_string(),
            base_color: BASE_COLOR,
            base_color_texture: Some(0),
            alpha: AlphaMode::Mask(ALPHA_CUTOFF),
            double_sided: true,
        }]
    );
}

#[test]
fn textures_keep_their_image_and_sampler() {
    let model = decode(&textured()).unwrap();
    let sampler = Sampler {
        wrap_u: Wrap::ClampToEdge,
        wrap_v: Wrap::MirroredRepeat,
        mag: Filter::Nearest,
        min: Filter::Linear,
        mipmap: Some(Filter::Nearest),
    };
    assert_eq!(model.textures, [Texture { image: 0, sampler }]);
}

#[test]
fn png_images_decode_with_their_mip_chain() {
    let model = decode(&textured()).unwrap();
    let image = &model.images[0];
    assert_eq!(image.name, "TEXTURA_test");
    assert_eq!((image.width, image.height), (TEXTURE_WIDTH, TEXTURE_HEIGHT));
    assert_eq!(image.levels[0], texels());
    // 4×2, 2×1, 1×1, four bytes a pixel.
    let sizes: Vec<usize> = image.levels.iter().map(Vec::len).collect();
    assert_eq!(sizes, [32, 8, 4]);
}

#[test]
fn a_mip_chain_halves_each_side_down_to_one() {
    let level0 = image::RgbaImage::new(5, 3);
    let sizes: Vec<usize> = mip_chain(level0).iter().map(Vec::len).collect();
    // 5×3, 2×1, 1×1.
    assert_eq!(sizes, [60, 8, 4]);
}

#[test]
fn missing_attributes_take_the_gltf_defaults() {
    let mut bin = Bin::default();
    // Counter-clockwise seen from +Z: its normal is +Z, not the fallback.
    let triangle = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let position = bin.floats("VEC3", &triangle);
    let model = decode(&single(
        bin,
        json!({ "attributes": { "POSITION": position } }),
    ))
    .unwrap();
    let primitive = &model.meshes[0].primitives[0];
    assert_eq!(primitive.indices, [0, 1, 2]);
    assert_eq!(primitive.material, None);
    assert_eq!(model.material(primitive), &Material::DEFAULT);
    for (vertex, position) in primitive.vertices.iter().zip(triangle) {
        let expected = Vertex {
            position,
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
            color: [1.0; 4],
        };
        assert_eq!(*vertex, expected);
    }
}

#[test]
fn a_texture_without_a_sampler_gets_the_default() {
    let mut bin = Bin::default();
    let image = bin.view(&png(1, 1, &[1, 2, 3, 4]));
    let glb = bin.finish(json!({
        "asset": { "version": "2.0" },
        "textures": [{ "source": 0 }],
        "images": [{ "bufferView": image, "mimeType": "image/png" }],
    }));
    let model = decode(&glb).unwrap();
    assert_eq!(model.textures[0].sampler, Sampler::DEFAULT);
    assert_eq!(model.images[0].levels, [vec![1, 2, 3, 4]]);
}

#[test]
fn strips_and_fans_become_triangle_lists() {
    let strip = triangle_list(Mode::TriangleStrip, vec![0, 1, 2, 3, 4]).unwrap();
    assert_eq!(strip, [0, 1, 2, 1, 3, 2, 2, 3, 4]);
    let fan = triangle_list(Mode::TriangleFan, vec![0, 1, 2, 3]).unwrap();
    assert_eq!(fan, [1, 2, 0, 2, 3, 0]);
    let list = triangle_list(Mode::Triangles, vec![0, 1, 2, 3]).unwrap();
    assert_eq!(list, [0, 1, 2]);
}

/// A primitive of `mode` over four points with normals, without indices.
fn with_mode(mode: u32) -> Result<Model, LoadError> {
    let mut bin = Bin::default();
    let position = bin.floats("VEC3", &POSITIONS);
    let normal = bin.floats("VEC3", &NORMALS);
    decode(&single(
        bin,
        json!({ "attributes": { "POSITION": position, "NORMAL": normal }, "mode": mode }),
    ))
}

#[test]
fn strip_and_fan_primitives_decode_unrolled() {
    let strip = with_mode(TRIANGLE_STRIP).unwrap();
    assert_eq!(strip.meshes[0].primitives[0].indices, [0, 1, 2, 1, 3, 2]);
    let fan = with_mode(TRIANGLE_FAN).unwrap();
    assert_eq!(fan.meshes[0].primitives[0].indices, [1, 2, 0, 2, 3, 0]);
}

#[test]
fn points_are_refused() {
    assert_eq!(
        with_mode(POINTS),
        Err(LoadError::Mode("Points".to_string()))
    );
}

#[test]
fn an_index_past_the_vertices_is_refused() {
    let mut bin = Bin::default();
    let position = bin.floats("VEC3", &POSITIONS[..3]);
    let indices = bin.indices(&[0, 1, 3]);
    let glb = single(
        bin,
        json!({ "attributes": { "POSITION": position }, "indices": indices }),
    );
    assert_eq!(decode(&glb), Err(LoadError::Index(3)));
}

/// A GLB whose only image is `image` (its glTF object).
fn with_image(bin: Bin, image: Value) -> Vec<u8> {
    bin.finish(json!({ "asset": { "version": "2.0" }, "images": [image] }))
}

#[test]
fn only_png_textures_are_decoded() {
    let mut bin = Bin::default();
    let view = bin.view(&[0xFF, 0xD8, 0xFF]);
    let glb = with_image(bin, json!({ "bufferView": view, "mimeType": "image/jpeg" }));
    assert_eq!(
        decode(&glb),
        Err(LoadError::ImageType("image/jpeg".to_string()))
    );
}

#[test]
fn a_texture_that_is_not_png_data_names_the_image() {
    let mut bin = Bin::default();
    let view = bin.view(b"not a png");
    let glb = with_image(
        bin,
        json!({ "name": "TEXTURA_x", "bufferView": view, "mimeType": PNG_MIME }),
    );
    assert!(
        matches!(decode(&glb), Err(LoadError::Image(name, _)) if name == "TEXTURA_x"),
        "{:?}",
        decode(&glb)
    );
}

#[test]
fn data_outside_the_glb_is_refused() {
    let image = json!({
        "asset": { "version": "2.0" },
        "images": [{ "uri": "TEXTURA_coco3.png" }],
    });
    assert_eq!(
        decode(&crate::scene3d::test_glb::glb(&image, &[])),
        Err(LoadError::External)
    );
    let buffer = json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "uri": "model.bin", "byteLength": 4 }],
    });
    assert_eq!(
        decode(&crate::scene3d::test_glb::glb(&buffer, &[])),
        Err(LoadError::External)
    );
}

#[test]
fn an_image_view_without_a_binary_chunk_is_truncated() {
    let glb = Bin::default().finish(json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "byteLength": 64 }],
        "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 64 }],
        "images": [{ "bufferView": 0, "mimeType": PNG_MIME }],
    }));
    assert_eq!(decode(&glb), Err(LoadError::Truncated));
}

#[test]
fn a_file_that_is_not_gltf_is_refused() {
    assert!(matches!(decode(b"PK\x03\x04"), Err(LoadError::Gltf(_))));
}

#[test]
fn a_missing_file_cannot_be_read() {
    let dir = TempDir::new("gltf-decode-missing");
    let result = load(&dir.path().join("absent.glb"));
    assert!(matches!(result, Err(LoadError::Read(_))), "{result:?}");
}

/// Every model the 3D view loads, from the installed bundle (or the
/// `COCOVM_3D_ASSETS_DIR` checkout); `None` when there is none.
fn installed_models() -> Option<Vec<(Asset, Model)>> {
    let root = assets_root(std::env::var_os(ASSETS_DIR_ENV), crate::paths::assets_dir())?;
    if !root.is_dir() {
        return None;
    }
    let models = Asset::ALL.map(|asset| {
        let path = model_path(&root, asset);
        let model = load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        (asset, model)
    });
    Some(models.into())
}

/// A device's size bounds: anything under a centimeter or over a meter on
/// an axis is in the wrong unit.
const DEVICE_SIZE_M: std::ops::Range<f32> = 0.01..1.0;

#[test]
fn every_installed_model_decodes_in_meters_y_up_with_its_textures() {
    let Some(models) = installed_models() else {
        eprintln!("skipping: no 3D assets installed");
        return;
    };
    for (asset, model) in &models {
        let (min, max) = model.bounds().unwrap();
        let size = max - min;
        assert!(
            size.to_array().iter().all(|s| DEVICE_SIZE_M.contains(s)),
            "{}: size {size} m",
            asset.id()
        );
        for image in &model.images {
            assert_eq!(
                image.levels[0].len(),
                (image.width * image.height * 4) as usize
            );
            let levels = image.width.max(image.height).ilog2() + 1;
            assert_eq!(image.levels.len(), levels as usize, "{}", image.name);
        }
        if matches!(asset, Asset::CoCo3 | Asset::CoCo2) {
            // The computers lie flat: thinner up (+Y) than across or deep.
            assert!(
                size.y < size.x && size.y < size.z,
                "{}: size {size}",
                asset.id()
            );
            let textured = model.materials.iter().filter_map(|m| m.base_color_texture);
            let images: Vec<&str> = textured
                .map(|t| model.images[model.textures[t].image].name.as_str())
                .collect();
            assert!(
                images.iter().any(|name| name.starts_with("TEXTURA_")),
                "{images:?}"
            );
        }
    }
}
