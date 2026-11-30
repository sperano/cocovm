//! The 3D launch gate through the manager's start path: a refused launch
//! leaves the machine off, uncounted, with the error on the entry and in the
//! dialog; a passing or unset gate launches.

use std::fs;
use std::path::Path;

use coco_core::{MachineConfig, MonitorType};

use super::*;
use crate::machine_def::tests::TempDir;
use crate::manager::MachineEntry;
use crate::scene3d::{Asset, Component, Unsupported};

const SLUG: &str = "gate";
const NAME: &str = "Gate Test";

/// A CoCo 3 definition on `monitor`, set to launch in 3D or not.
fn def(monitor: MonitorType, view_3d: bool) -> MachineDef {
    let config = MachineConfig {
        monitor: Some(monitor),
        ..MachineConfig::default()
    };
    let mut def = MachineDef::from_config(NAME.to_string(), None, &config);
    def.ui.view_3d = view_3d;
    def
}

fn manager(machines_dir: &Path, def: MachineDef, assets_3d_dir: Option<&Path>) -> ManagerApp {
    let mut manager = ManagerApp::new(
        None,
        Some(machines_dir.to_path_buf()),
        None,
        vec![MachineEntry::new(SLUG.to_string(), def)],
        None,
    );
    manager.assets_3d_dir = assets_3d_dir.map(Path::to_path_buf);
    manager
}

fn install(root: &Path, asset: Asset) {
    let dir = root.join(asset.id());
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("model.glb"), b"glTF").unwrap();
}

/// Asserts the start was refused with `error` and nothing launched.
fn assert_refused(manager: &mut ManagerApp, error: LaunchError) {
    let refused = View3DError {
        name: NAME.to_string(),
        error,
    };
    assert_eq!(manager.start_entry(0), Err(refused.launch_error()));
    assert!(manager.entries[0].vm.is_none());
    assert_eq!(manager.entries[0].def.stats.starts, 0);
    assert_eq!(manager.view_3d_error, Some(refused));
}

#[test]
fn an_unsupported_component_refuses_the_launch() {
    let machines = TempDir::new("gate-unsupported-machines");
    let assets = TempDir::new("gate-unsupported-assets");
    let mut manager = manager(
        machines.path(),
        def(MonitorType::Composite, true),
        Some(assets.path()),
    );

    assert_refused(
        &mut manager,
        LaunchError::Unsupported(Unsupported {
            components: vec![Component::CompositeMonitor],
        }),
    );
    assert_eq!(
        manager.view_3d_error.unwrap().launch_error(),
        "Cannot launch in 3D: the 3D view has no model for: composite monitor"
    );
}

#[test]
fn missing_assets_refuse_the_launch() {
    let machines = TempDir::new("gate-missing-machines");
    let mut manager = manager(machines.path(), def(MonitorType::RGB, true), None);

    assert_refused(
        &mut manager,
        LaunchError::MissingAssets {
            root: None,
            assets: vec![Asset::CoCo3, Asset::CM8],
        },
    );
}

#[test]
fn installed_assets_let_the_launch_through() {
    let machines = TempDir::new("gate-installed-machines");
    let assets = TempDir::new("gate-installed-assets");
    install(assets.path(), Asset::CoCo3);
    install(assets.path(), Asset::CM8);
    let mut manager = manager(
        machines.path(),
        def(MonitorType::RGB, true),
        Some(assets.path()),
    );

    assert_eq!(manager.start_entry(0), Ok(()));
    assert!(manager.entries[0].vm.is_some());
    assert_eq!(manager.entries[0].def.stats.starts, 1);
    assert_eq!(manager.view_3d_error, None);
}

#[test]
fn the_flat_view_skips_the_gate() {
    let machines = TempDir::new("gate-flat-machines");
    let mut manager = manager(machines.path(), def(MonitorType::Composite, false), None);

    assert_eq!(manager.start_entry(0), Ok(()));
    assert!(manager.entries[0].vm.is_some());
    assert_eq!(manager.view_3d_error, None);
}
