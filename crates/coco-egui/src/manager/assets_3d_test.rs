//! The 3D model download: when it is offered, what the dialog shows, and
//! what an install or a Cancel does to the refused launches and switches.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::{Arc, mpsc};

use coco_core::{MachineConfig, MonitorType};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::*;
use crate::download::Progress;
use crate::machine_def::MachineDef;
use crate::machine_def::tests::TempDir;
use crate::manager::MachineEntry;
use crate::manager::view_3d_gate::View3DError;
use crate::scene3d::{ASSETS_SUBDIR, Asset, LaunchError};

const URL: &str = "http://unused.invalid/3d.tgz";
const SLUG: &str = "three-d";
const NAME: &str = "Three D";
/// The refusal `pass_view_3d_gate` records for [`NAME`] with no models
/// under `install_dir`.
fn refused(install_dir: &Path) -> String {
    format!(
        "Cannot launch in 3D: the 3D assets are not installed: trs80-coco3, tandy-cm8 \
         (looked in {})",
        install_dir.join(ASSETS_SUBDIR).display()
    )
}

fn bundle(install_dir: &Path) -> Bundle3D {
    Bundle3D {
        url: URL.to_string(),
        install_dir: install_dir.to_path_buf(),
    }
}

/// Installs every model of the bundle under `install_dir`'s 3D directory.
fn install_all(install_dir: &Path) {
    for asset in Asset::ALL {
        let dir = install_dir.join(ASSETS_SUBDIR).join(asset.id());
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("model.glb"), b"glTF").unwrap();
    }
}

/// A CoCo 3 on an RGB monitor (models: CoCo 3 and CM-8), launching in 3D.
fn def_3d() -> MachineDef {
    let config = MachineConfig {
        monitor: Some(MonitorType::RGB),
        ..MachineConfig::default()
    };
    let mut def = MachineDef::from_config(NAME.to_string(), None, &config);
    def.ui.view_3d = true;
    def
}

/// A manager with one 3D machine, its gate reading `install_dir`'s 3D
/// directory, offering `bundle` when given.
fn manager(machines: &Path, install_dir: &Path, bundle: Option<Bundle3D>) -> ManagerApp {
    let mut manager = ManagerApp::new(
        None,
        Some(machines.to_path_buf()),
        None,
        vec![MachineEntry::new(SLUG.to_string(), def_3d())],
        None,
    );
    manager.assets_3d_dir = Some(install_dir.join(ASSETS_SUBDIR));
    manager.assets_3d_bundle = bundle;
    manager
}

fn retry(slug: &str, name: &str, attempt: View3DAttempt) -> Retry {
    Retry {
        slug: slug.to_string(),
        name: name.to_string(),
        attempt,
    }
}

#[test]
fn the_bundle_is_offered_without_an_override() {
    let assets = PathBuf::from("/data/assets");

    assert_eq!(
        Bundle3D::offered(None, Some(assets.clone()), URL.to_string()),
        Some(bundle(&assets))
    );
    // An empty override is unset, as `scene3d::assets_root` reads it.
    let empty = OsString::new();
    assert_eq!(
        Bundle3D::offered(Some(&empty), Some(assets.clone()), URL.to_string()),
        Some(bundle(&assets))
    );
}

#[test]
fn an_override_or_no_assets_directory_offers_nothing() {
    let checkout = OsString::from("/src/cocovm-3d-assets");

    assert_eq!(
        Bundle3D::offered(
            Some(&checkout),
            Some(PathBuf::from("/data/assets")),
            URL.to_string()
        ),
        None
    );
    assert_eq!(Bundle3D::offered(None, None, URL.to_string()), None);
}

#[test]
fn the_waiting_sentence_names_the_machine_and_what_it_waits_for() {
    assert_eq!(
        retry(SLUG, NAME, View3DAttempt::Launch).sentence(),
        "\"Three D\" launches in 3D once they are installed."
    );
    assert_eq!(
        retry(SLUG, NAME, View3DAttempt::Switch).sentence(),
        "\"Three D\" switches to 3D once they are installed."
    );
}

#[test]
fn a_repeated_retry_is_queued_once_with_the_latest_attempt() {
    let mut dialog = Assets3DDialog::new(bundle(Path::new("/unused")));

    dialog.add_retry(retry(SLUG, NAME, View3DAttempt::Launch));
    dialog.add_retry(retry("other", NAME, View3DAttempt::Launch));
    dialog.add_retry(retry(SLUG, NAME, View3DAttempt::Switch));

    assert_eq!(
        dialog.retries,
        [
            retry(SLUG, NAME, View3DAttempt::Switch),
            retry("other", NAME, View3DAttempt::Launch),
        ]
    );
}

/// With a bundle offered, missing models open the download dialog instead
/// of the error dialog; the entry still carries the refusal.
#[test]
fn missing_models_offer_the_download() {
    let machines = TempDir::new("assets-3d-offer-machines");
    let assets = TempDir::new("assets-3d-offer-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));

    assert_eq!(manager.start_entry(0), Err(refused(assets.path())));

    assert!(manager.entries[0].vm.is_none());
    assert!(manager.view_3d_errors.is_empty());
    let dialog = manager.assets_3d_dialog.as_ref().expect("dialog opened");
    assert_eq!(dialog.retries, [retry(SLUG, NAME, View3DAttempt::Launch)]);
}

/// Without a bundle (an override, or no home directory), missing models
/// keep the error dialog.
#[test]
fn without_a_bundle_missing_models_show_the_error() {
    let machines = TempDir::new("assets-3d-none-machines");
    let assets = TempDir::new("assets-3d-none-assets");
    let mut manager = manager(machines.path(), assets.path(), None);

    assert_eq!(manager.start_entry(0), Err(refused(assets.path())));

    assert!(manager.assets_3d_dialog.is_none());
    assert!(matches!(
        manager.view_3d_errors[..],
        [View3DError {
            error: LaunchError::MissingAssets { .. },
            ..
        }]
    ));
}

/// A refusal the download cannot fix still shows the error dialog.
#[test]
fn an_unsupported_machine_is_not_offered_the_download() {
    let machines = TempDir::new("assets-3d-unsupported-machines");
    let assets = TempDir::new("assets-3d-unsupported-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.entries[0].def.hardware.display = Some(crate::machine_def::DisplayDTO::Composite);

    assert!(manager.start_entry(0).is_err());

    assert!(manager.assets_3d_dialog.is_none());
    assert!(matches!(
        manager.view_3d_errors[..],
        [View3DError {
            error: LaunchError::Unsupported(_),
            ..
        }]
    ));
}

/// A refused switch of a running machine queues the switch.
#[test]
fn a_refused_switch_offers_the_download() {
    let machines = TempDir::new("assets-3d-switch-machines");
    let assets = TempDir::new("assets-3d-switch-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.entries[0].def.ui.view_3d = false;
    assert_eq!(manager.start_entry(0), Ok(()));

    manager.switch_view_3d(0, true);

    assert!(!manager.entries[0].def.ui.view_3d);
    assert!(manager.view_3d_errors.is_empty());
    assert_eq!(
        manager.assets_3d_dialog.as_ref().unwrap().retries,
        [retry(SLUG, NAME, View3DAttempt::Switch)]
    );
}

#[test]
fn a_launch_retry_starts_the_machine_once_installed() {
    let machines = TempDir::new("assets-3d-retry-machines");
    let assets = TempDir::new("assets-3d-retry-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    install_all(assets.path());

    manager.run_3d_retry(&retry(SLUG, NAME, View3DAttempt::Launch));

    assert!(manager.entries[0].vm.is_some());
    assert_eq!(manager.entries[0].def.stats.starts, 1);
    assert_eq!(manager.entries[0].launch_error, None);
}

/// A retry refused again keeps the refusal on the entry, where the list
/// shows it.
#[test]
fn a_refused_launch_retry_keeps_the_error_on_the_entry() {
    let machines = TempDir::new("assets-3d-retry-refused-machines");
    let assets = TempDir::new("assets-3d-retry-refused-assets");
    let mut manager = manager(machines.path(), assets.path(), None);

    manager.run_3d_retry(&retry(SLUG, NAME, View3DAttempt::Launch));

    assert!(manager.entries[0].vm.is_none());
    assert_eq!(
        manager.entries[0].launch_error.as_deref(),
        Some(refused(assets.path()).as_str())
    );
}

#[test]
fn a_switch_retry_switches_a_running_machine() {
    let machines = TempDir::new("assets-3d-switch-retry-machines");
    let assets = TempDir::new("assets-3d-switch-retry-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.entries[0].def.ui.view_3d = false;
    assert_eq!(manager.start_entry(0), Ok(()));
    install_all(assets.path());

    manager.run_3d_retry(&retry(SLUG, NAME, View3DAttempt::Switch));

    assert!(manager.entries[0].def.ui.view_3d);
}

/// A switch queued for a machine stopped since does not switch it.
#[test]
fn a_switch_retry_skips_a_stopped_machine() {
    let machines = TempDir::new("assets-3d-switch-stopped-machines");
    let assets = TempDir::new("assets-3d-switch-stopped-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.entries[0].def.ui.view_3d = false;
    install_all(assets.path());

    manager.run_3d_retry(&retry(SLUG, NAME, View3DAttempt::Switch));

    assert!(!manager.entries[0].def.ui.view_3d);
    assert!(manager.entries[0].vm.is_none());
}

/// A retry for a machine deleted since is dropped.
#[test]
fn a_retry_for_an_unknown_machine_does_nothing() {
    let machines = TempDir::new("assets-3d-unknown-machines");
    let assets = TempDir::new("assets-3d-unknown-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    install_all(assets.path());

    manager.run_3d_retry(&retry("gone", NAME, View3DAttempt::Launch));

    assert!(manager.entries[0].vm.is_none());
}

/// A dialog drawn as a modal by a harness.
fn dialog_harness(dialog: Assets3DDialog) -> Harness<'static, (Assets3DDialog, Verdict)> {
    let mut harness = Harness::new_ui_state(
        |ui, (dialog, verdict): &mut (Assets3DDialog, Verdict)| {
            let drawn = dialog.draw(ui.ctx());
            if drawn != Verdict::Pending {
                *verdict = drawn;
            }
        },
        (dialog, Verdict::Pending),
    );
    harness.run_steps(2);
    harness
}

/// A dialog waiting on one launch, installing into `install_dir`.
fn waiting_dialog(install_dir: &Path) -> Assets3DDialog {
    let mut dialog = Assets3DDialog::new(bundle(install_dir));
    dialog.add_retry(retry(SLUG, NAME, View3DAttempt::Launch));
    dialog
}

#[test]
fn the_dialog_names_the_waiting_machines_and_offers_the_download() {
    let harness = dialog_harness(waiting_dialog(Path::new("/unused")));

    harness.get_by_label(DIALOG_TITLE);
    harness.get_by_label(PROMPT_TEXT);
    harness.get_by_label("\"Three D\" launches in 3D once they are installed.");
    harness.get_by_label(DOWNLOAD_LABEL);
    harness.get_by_label(CANCEL_LABEL);
}

#[test]
fn cancel_closes_the_dialog() {
    let mut harness = dialog_harness(waiting_dialog(Path::new("/unused")));

    harness.get_by_label(CANCEL_LABEL).click();
    harness.run_steps(2);

    assert_eq!(harness.state().1, Verdict::Cancelled);
}

/// Download with every model already present has nothing to fetch.
#[test]
fn download_with_nothing_missing_installs_at_once() {
    let assets = TempDir::new("assets-3d-present");
    install_all(assets.path());
    let mut harness = dialog_harness(waiting_dialog(assets.path()));

    harness.get_by_label(DOWNLOAD_LABEL).click();
    harness.run_steps(2);

    assert_eq!(harness.state().1, Verdict::Installed);
    assert!(harness.state().0.download.is_none());
}

/// While the download runs, the dialog shows its progress and no buttons.
#[test]
fn a_running_download_shows_progress_without_buttons() {
    let progress = Arc::new(Progress::default());
    progress.set_total(Some(4_000_000));
    progress.add(1_000_000);
    let (_tx, rx) = mpsc::channel();
    let mut dialog = waiting_dialog(Path::new("/unused"));
    dialog.download = Some(Download::running(Source::Bundle3D, progress, rx));

    let harness = dialog_harness(dialog);

    harness.get_by_label("1.0 MB of 4.0 MB");
    harness.get_by_label(DOWNLOADING_LABEL);
    assert!(harness.query_by_label(CANCEL_LABEL).is_none());
    assert!(harness.query_by_label(DOWNLOAD_LABEL).is_none());
}

/// A finished download that installed every model closes the dialog.
#[test]
fn a_finished_complete_download_installs() {
    let assets = TempDir::new("assets-3d-finished");
    install_all(assets.path());
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(())).unwrap();
    let mut dialog = waiting_dialog(assets.path());
    dialog.download = Some(Download::running(Source::Bundle3D, Arc::default(), rx));

    let harness = dialog_harness(dialog);

    assert_eq!(harness.state().1, Verdict::Installed);
}

/// A download that fails offers a retry, its error under the details.
#[test]
fn a_failed_download_offers_a_retry() {
    let assets = TempDir::new("assets-3d-failed");
    let (tx, rx) = mpsc::channel();
    tx.send(Err("404".to_string())).unwrap();
    let mut dialog = waiting_dialog(assets.path());
    dialog.download = Some(Download::running(Source::Bundle3D, Arc::default(), rx));

    let harness = dialog_harness(dialog);

    assert_eq!(harness.state().1, Verdict::Pending);
    assert_eq!(harness.state().0.error.as_deref(), Some("3D models: 404"));
    harness.get_by_label(FAILED_TEXT);
    harness.get_by_label(RETRY_LABEL);
    harness.get_by_label(CANCEL_LABEL);
}

/// A download that succeeds but leaves models missing reads as a failure.
#[test]
fn a_download_leaving_models_missing_is_a_failure() {
    let assets = TempDir::new("assets-3d-incomplete");
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(())).unwrap();
    let mut dialog = waiting_dialog(assets.path());
    dialog.download = Some(Download::running(Source::Bundle3D, Arc::default(), rx));

    let harness = dialog_harness(dialog);

    assert_eq!(harness.state().1, Verdict::Pending);
    assert_eq!(harness.state().0.error.as_deref(), Some(INCOMPLETE_TEXT));
    harness.get_by_label(RETRY_LABEL);
}

/// The manager's install path: the queued launch runs and the dialog closes.
#[test]
fn an_install_runs_the_queued_launch() {
    let machines = TempDir::new("assets-3d-install-machines");
    let assets = TempDir::new("assets-3d-install-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    assert!(manager.start_entry(0).is_err());
    install_all(assets.path());
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(())).unwrap();
    manager.assets_3d_dialog.as_mut().unwrap().download =
        Some(Download::running(Source::Bundle3D, Arc::default(), rx));

    let ctx = egui::Context::default();
    let _ = crate::test_frame::run_ui(&ctx, egui::RawInput::default(), |ui| {
        manager.draw_assets_3d_dialog(ui.ctx());
    });

    assert!(manager.assets_3d_dialog.is_none());
    assert!(manager.entries[0].vm.is_some());
}
