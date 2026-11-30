//! The 3D launch gate: while the 3D view is in development, a VM set to
//! launch in 3D (`[ui].view_3d`) starts only when [`super::compose`] has a
//! model for every configured component and each of those models is
//! installed. Otherwise the launch fails with a [`LaunchError`] naming what
//! is missing; it never falls back to the flat view.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Asset, SceneSpec, Unsupported, compose};
use crate::machine_def::MachineDef;

/// Developer override for the 3D asset directory: a local checkout of the
/// cocovm-3d-assets repository.
pub const ASSETS_DIR_ENV: &str = "COCOVM_3D_ASSETS_DIR";
/// The 3D asset bundle's directory under the downloaded assets directory
/// (`paths::assets_dir`).
pub const ASSETS_SUBDIR: &str = "3d";
/// The extension of a model file in an asset's directory.
const MODEL_EXTENSION: &str = "glb";

/// Why a VM set to launch in 3D cannot start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchError {
    /// Configured components with no 3D model.
    Unsupported(Unsupported),
    /// Models the scene needs that are not installed, in scene order.
    /// `root` is the directory searched, `None` when there is none (no
    /// home directory and no [`ASSETS_DIR_ENV`]).
    MissingAssets {
        root: Option<PathBuf>,
        assets: Vec<Asset>,
    },
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::Unsupported(unsupported) => unsupported.fmt(f),
            LaunchError::MissingAssets { root, assets } => {
                f.write_str("the 3D assets are not installed: ")?;
                let ids: Vec<&str> = assets.iter().map(|asset| asset.id()).collect();
                f.write_str(&ids.join(", "))?;
                match root {
                    Some(root) => write!(f, " (looked in {})", root.display()),
                    None => write!(f, " (no asset directory; set {ASSETS_DIR_ENV})"),
                }
            }
        }
    }
}

impl std::error::Error for LaunchError {}

/// The 3D asset directory: `override_dir` (the [`ASSETS_DIR_ENV`] value)
/// when set and non-empty, else [`ASSETS_SUBDIR`] under `assets_dir`.
pub fn assets_root(override_dir: Option<OsString>, assets_dir: Option<PathBuf>) -> Option<PathBuf> {
    match override_dir {
        Some(dir) if !dir.is_empty() => Some(PathBuf::from(dir)),
        _ => assets_dir.map(|dir| dir.join(ASSETS_SUBDIR)),
    }
}

/// Composes `def`'s scene and checks that every model it uses is installed
/// under `root`.
pub fn check_launch(def: &MachineDef, root: Option<&Path>) -> Result<SceneSpec, LaunchError> {
    let scene = compose(def).map_err(LaunchError::Unsupported)?;
    let assets: Vec<Asset> = scene
        .devices
        .iter()
        .map(|device| device.asset)
        .filter(|&asset| !root.is_some_and(|root| asset_installed(root, asset)))
        .collect();
    if assets.is_empty() {
        Ok(scene)
    } else {
        Err(LaunchError::MissingAssets {
            root: root.map(Path::to_path_buf),
            assets,
        })
    }
}

/// Whether `<root>/<asset id>/` holds a model file. The bundle's per-asset
/// file names are not fixed yet, so any `.glb` there counts, in any case.
pub(crate) fn asset_installed(root: &Path, asset: Asset) -> bool {
    let Ok(entries) = fs::read_dir(root.join(asset.id())) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(MODEL_EXTENSION))
    })
}

#[cfg(test)]
#[path = "launch_check_test.rs"]
mod tests;
