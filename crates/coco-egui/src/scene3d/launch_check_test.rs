use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::machine_def::tests::TempDir;
use crate::scene3d::Component;

/// A definition from `[hardware]` keys, as `scene3d_test.rs` builds them.
fn def(hardware: &str) -> MachineDef {
    let text = format!(
        "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n{hardware}"
    );
    toml::from_str(&text).unwrap()
}

fn coco3_rgb() -> MachineDef {
    def("variant = \"coco3\"\ndisplay = \"rgb\"")
}

/// Installs `file` under `<root>/<asset id>/`.
fn install(root: &Path, asset: Asset, file: &str) {
    let dir = root.join(asset.id());
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(file), b"glTF").unwrap();
}

#[test]
fn installed_models_pass_with_the_composed_scene() {
    let root = TempDir::new("launch-3d-installed");
    install(root.path(), Asset::CoCo3, "coco3.glb");
    install(root.path(), Asset::CM8, "cm8.glb");

    let scene = check_launch(&coco3_rgb(), Some(root.path())).unwrap();
    assert_eq!(scene, compose(&coco3_rgb()).unwrap());
}

#[test]
fn unsupported_components_fail_before_the_asset_check() {
    let root = TempDir::new("launch-3d-unsupported");
    let error = check_launch(&def("variant = \"coco1\""), Some(root.path())).unwrap_err();
    assert_eq!(
        error,
        LaunchError::Unsupported(Unsupported {
            components: vec![Component::CoCo1],
        })
    );
    assert_eq!(error.to_string(), "the 3D view has no model for: CoCo 1");
}

#[test]
fn missing_models_are_listed_in_scene_order_with_the_root() {
    let root = TempDir::new("launch-3d-missing");
    install(root.path(), Asset::CoCo3, "coco3.glb");

    let error = check_launch(&coco3_rgb(), Some(root.path())).unwrap_err();
    assert_eq!(
        error,
        LaunchError::MissingAssets {
            root: Some(root.path().to_path_buf()),
            assets: vec![Asset::CM8],
        }
    );
    assert_eq!(
        error.to_string(),
        format!(
            "the 3D assets are not installed: tandy-cm8 (looked in {})",
            root.path().display()
        )
    );
}

#[test]
fn an_asset_directory_without_a_glb_is_not_installed() {
    let root = TempDir::new("launch-3d-no-glb");
    install(root.path(), Asset::CoCo3, "coco3.blend");
    fs::create_dir_all(root.path().join(Asset::CM8.id()).join("cm8.glb")).unwrap();

    let error = check_launch(&coco3_rgb(), Some(root.path())).unwrap_err();
    assert_eq!(
        error,
        LaunchError::MissingAssets {
            root: Some(root.path().to_path_buf()),
            assets: vec![Asset::CoCo3, Asset::CM8],
        }
    );
}

#[test]
fn no_asset_directory_lists_every_model_and_names_the_override() {
    let error = check_launch(&coco3_rgb(), None).unwrap_err();
    assert_eq!(
        error,
        LaunchError::MissingAssets {
            root: None,
            assets: vec![Asset::CoCo3, Asset::CM8],
        }
    );
    assert_eq!(
        error.to_string(),
        "the 3D assets are not installed: trs80-coco3, tandy-cm8 \
         (no asset directory; set COCOVM_3D_ASSETS_DIR)"
    );
}

#[test]
fn the_override_wins_over_the_bundle_directory() {
    let root = assets_root(
        Some(OsString::from("/checkout/cocovm-3d-assets")),
        Some(PathBuf::from("/data/assets")),
    );
    assert_eq!(root, Some(PathBuf::from("/checkout/cocovm-3d-assets")));
}

#[test]
fn an_empty_or_absent_override_uses_the_bundle_directory() {
    let bundle = Some(PathBuf::from("/data/assets/3d"));
    assert_eq!(
        assets_root(Some(OsString::new()), Some(PathBuf::from("/data/assets"))),
        bundle
    );
    assert_eq!(
        assets_root(None, Some(PathBuf::from("/data/assets"))),
        bundle
    );
}

#[test]
fn no_override_and_no_assets_directory_has_no_root() {
    assert_eq!(assets_root(None, None), None);
}

#[test]
fn an_upper_case_model_extension_counts_as_installed() {
    let root = TempDir::new("launch-3d-upper-case");
    install(root.path(), Asset::CoCo3, "COCO3.GLB");
    install(root.path(), Asset::CM8, "cm8.Glb");

    assert!(check_launch(&coco3_rgb(), Some(root.path())).is_ok());
}
