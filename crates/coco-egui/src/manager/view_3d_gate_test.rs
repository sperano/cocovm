//! The 3D launch gate through the manager's start path: a refused launch
//! leaves the machine off, uncounted, with the error on the entry and in the
//! dialog; a passing or unset gate launches. A running machine's switch to
//! 3D runs the same check before it saves `[ui].view_3d`.

use std::fs;
use std::path::Path;

use coco_core::{MachineConfig, MonitorType};

use super::*;
use crate::machine_def::tests::TempDir;
use crate::manager::MachineEntry;
use crate::manager::bulk::BulkAction;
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
    manager_with(
        machines_dir,
        None,
        vec![MachineEntry::new(SLUG.to_string(), def)],
        assets_3d_dir,
    )
}

fn manager_with(
    machines_dir: &Path,
    artifacts_root: Option<&Path>,
    entries: Vec<MachineEntry>,
    assets_3d_dir: Option<&Path>,
) -> ManagerApp {
    let mut manager = ManagerApp::new(
        None,
        Some(machines_dir.to_path_buf()),
        artifacts_root.map(Path::to_path_buf),
        entries,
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

/// Asserts the start was refused with `error`, nothing launched and the
/// start count did not move.
fn assert_refused(manager: &mut ManagerApp, error: LaunchError) {
    let refused = View3DError {
        slug: SLUG.to_string(),
        name: NAME.to_string(),
        error,
        attempt: View3DAttempt::Launch,
    };
    let starts = manager.entries[0].def.stats.starts;
    assert_eq!(manager.start_entry(0), Err(refused.launch_error()));
    assert!(manager.entries[0].vm.is_none());
    assert_eq!(manager.entries[0].def.stats.starts, starts);
    assert_eq!(manager.view_3d_errors, vec![refused]);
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
        manager.view_3d_errors[0].launch_error(),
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
    assert!(manager.view_3d_errors.is_empty());
}

#[test]
fn the_flat_view_skips_the_gate() {
    let machines = TempDir::new("gate-flat-machines");
    let mut manager = manager(machines.path(), def(MonitorType::Composite, false), None);

    assert_eq!(manager.start_entry(0), Ok(()));
    assert!(manager.entries[0].vm.is_some());
    assert!(manager.view_3d_errors.is_empty());
}

/// Resume resets the DriveWire section before launching; the gate must still
/// see the saved `[drivewire].enabled` and refuse.
#[test]
fn resuming_a_suspended_3d_machine_with_drivewire_is_refused() {
    let machines = TempDir::new("gate-resume-machines");
    let artifacts = TempDir::new("gate-resume-artifacts");
    let assets = TempDir::new("gate-resume-assets");
    install(assets.path(), Asset::CoCo3);
    install(assets.path(), Asset::CM8);
    let mut manager = manager_with(
        machines.path(),
        Some(artifacts.path()),
        vec![MachineEntry::new(
            SLUG.to_string(),
            def(MonitorType::RGB, false),
        )],
        Some(assets.path()),
    );
    manager.start_vm(0);
    manager.suspend_vm(0);
    assert!(
        manager.entries[0].suspended,
        "{:?}",
        manager.entries[0].launch_error
    );
    manager.entries[0].vm = None; // window closed while suspended
    manager.entries[0].def.ui.view_3d = true;
    manager.entries[0].def.drivewire.enabled = true;

    assert_refused(
        &mut manager,
        LaunchError::Unsupported(Unsupported {
            components: vec![Component::DriveWire],
        }),
    );
    assert!(manager.entries[0].suspended);
}

/// A bulk Start that refuses several machines lists each of them.
#[test]
fn a_bulk_start_lists_every_refused_machine() {
    const OTHER_NAME: &str = "Other Gate Test";
    let machines = TempDir::new("gate-bulk-machines");
    let mut other = def(MonitorType::RGB, true);
    other.name = OTHER_NAME.to_string();
    let entries = vec![
        MachineEntry::new(SLUG.to_string(), def(MonitorType::Composite, true)),
        MachineEntry::new("other".to_string(), other),
    ];
    let mut manager = manager_with(machines.path(), None, entries, None);

    manager.apply_bulk(BulkAction::Play, &[0, 1]);

    let names: Vec<&str> = manager
        .view_3d_errors
        .iter()
        .map(|refused| refused.name.as_str())
        .collect();
    assert_eq!(names, [NAME, OTHER_NAME]);
}

/// Two machines that share a display name and a refusal are both listed.
#[test]
fn same_named_machines_refused_alike_are_each_listed() {
    let machines = TempDir::new("gate-same-name-machines");
    let entries = vec![
        MachineEntry::new(SLUG.to_string(), def(MonitorType::Composite, true)),
        MachineEntry::new("copy".to_string(), def(MonitorType::Composite, true)),
    ];
    let mut manager = manager_with(machines.path(), None, entries, None);

    manager.apply_bulk(BulkAction::Play, &[0, 1]);

    let mut slugs: Vec<&str> = manager
        .view_3d_errors
        .iter()
        .map(|refused| refused.slug.as_str())
        .collect();
    slugs.sort_unstable();
    assert_eq!(slugs, ["copy", SLUG]);
}

/// The same machine refused twice (a second Start before the dialog is
/// dismissed) is listed once.
#[test]
fn a_repeated_refusal_is_listed_once() {
    let machines = TempDir::new("gate-repeat-machines");
    let mut manager = manager(machines.path(), def(MonitorType::Composite, true), None);

    let first = manager.start_entry(0);
    assert_eq!(manager.start_entry(0), first);
    assert!(first.is_err());

    assert_eq!(manager.view_3d_errors.len(), 1);
}

/// A machine refused again for another reason is listed once, with the
/// latest refusal.
#[test]
fn a_later_refusal_replaces_the_listed_one() {
    let machines = TempDir::new("gate-replace-machines");
    let mut manager = manager(machines.path(), def(MonitorType::RGB, true), None);
    assert!(manager.start_entry(0).is_err());
    assert!(matches!(
        manager.view_3d_errors[..],
        [View3DError {
            error: LaunchError::MissingAssets { .. },
            ..
        }]
    ));

    manager.entries[0].def = def(MonitorType::Composite, true);

    assert_refused(
        &mut manager,
        LaunchError::Unsupported(Unsupported {
            components: vec![Component::CompositeMonitor],
        }),
    );
}

/// The saved `<SLUG>.toml` under `machines`.
fn saved(machines: &Path) -> String {
    fs::read_to_string(machines.join(format!("{SLUG}.toml"))).unwrap()
}

/// A manager running its one machine, launched flat on `monitor`.
fn running(machines: &Path, monitor: MonitorType, assets: Option<&Path>) -> ManagerApp {
    let mut manager = manager(machines, def(monitor, false), assets);
    assert_eq!(manager.start_entry(0), Ok(()));
    manager
}

#[test]
fn a_refused_switch_keeps_the_flat_view_and_lists_the_error() {
    let machines = TempDir::new("switch-refused-machines");
    let mut manager = running(machines.path(), MonitorType::Composite, None);

    manager.switch_view_3d(0, true);

    assert!(!manager.entries[0].def.ui.view_3d);
    assert!(!saved(machines.path()).contains("view_3d = true"));
    assert!(
        manager.entries[0].vm.is_some(),
        "a refused switch keeps the VM"
    );
    assert_eq!(manager.entries[0].launch_error, None);
    assert_eq!(
        manager.view_3d_errors,
        vec![View3DError {
            slug: SLUG.to_string(),
            name: NAME.to_string(),
            error: LaunchError::Unsupported(Unsupported {
                components: vec![Component::CompositeMonitor],
            }),
            attempt: View3DAttempt::Switch,
        }]
    );
    assert_eq!(
        manager.view_3d_errors[0].sentence(),
        "\"Gate Test\" stays in the flat view: the 3D view cannot show it yet."
    );
}

#[test]
fn a_passing_switch_saves_the_3d_view() {
    let machines = TempDir::new("switch-passing-machines");
    let assets = TempDir::new("switch-passing-assets");
    install(assets.path(), Asset::CoCo3);
    install(assets.path(), Asset::CM8);
    let mut manager = running(machines.path(), MonitorType::RGB, Some(assets.path()));

    manager.switch_view_3d(0, true);

    assert!(manager.entries[0].def.ui.view_3d);
    assert!(saved(machines.path()).contains("view_3d = true"));
    assert!(manager.entries[0].vm.is_some());
    assert!(manager.view_3d_errors.is_empty());
}

/// Back to flat needs no check: it saves even where 3D would be refused.
#[test]
fn switching_back_to_flat_skips_the_check() {
    let machines = TempDir::new("switch-flat-machines");
    let mut manager = running(machines.path(), MonitorType::Composite, None);
    manager.entries[0].def.ui.view_3d = true;

    manager.switch_view_3d(0, false);

    assert!(!manager.entries[0].def.ui.view_3d);
    assert!(saved(machines.path()).contains("view_3d = false"));
    assert!(manager.view_3d_errors.is_empty());
}

/// An open edit session's Display-tab checkbox follows the switch, so its
/// next auto-save does not undo it.
#[test]
fn a_switch_updates_the_open_edit_form() {
    let machines = TempDir::new("switch-edit-machines");
    let assets = TempDir::new("switch-edit-assets");
    install(assets.path(), Asset::CoCo3);
    install(assets.path(), Asset::CM8);
    let mut manager = running(machines.path(), MonitorType::RGB, Some(assets.path()));
    let def = manager.entries[0].def.clone();
    manager.edit = Some(manager.seed_edit(SLUG, &def));

    manager.switch_view_3d(0, true);

    let edit = manager.edit.as_ref().unwrap();
    assert!(edit.form.view_3d);
    assert!(edit.packed.ui.view_3d);
}
