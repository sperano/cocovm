//! The 3D model download dialog: what it shows while a download is pending,
//! running or failed, and what its buttons, Esc and an install or a Cancel
//! do to the refused launches and switches.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::tests::{NAME, SLUG, bundle, install_all, manager, refused, retry, tarball};
use super::*;
use crate::download::Progress;
use crate::machine_def::tests::TempDir;
use crate::scene3d::Asset;

/// Pause between polls of a running download.
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Polls before a download that never ends fails the test.
const POLL_ATTEMPTS: usize = 1000;
/// Read size for the request head the loopback server reads.
const REQUEST_BUFFER_SIZE: usize = 4096;
/// The loopback server's path; the test checks the dialog fetches it.
const BUNDLE_PATH: &str = "/bundle.tgz";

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

/// Serves `body` once on a loopback port for a GET of [`BUNDLE_PATH`], and
/// a 404 for any other path; returns the bundle's URL.
fn serve_bundle_once(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}{BUNDLE_PATH}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut request = Vec::with_capacity(REQUEST_BUFFER_SIZE);
        let mut chunk = [0; REQUEST_BUFFER_SIZE];
        while !request.ends_with(b"\r\n\r\n") {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => request.extend_from_slice(&chunk[..n]),
            }
        }
        let wanted = request.starts_with(format!("GET {BUNDLE_PATH} ").as_bytes());
        let (status, body) = if wanted {
            ("200 OK", body)
        } else {
            ("404 Not Found", Vec::new())
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(&body);
    });
    url
}

/// A bundle holding one model per asset.
fn complete_bundle() -> Vec<u8> {
    let paths: Vec<String> = Asset::ALL
        .iter()
        .map(|asset| format!("{ASSETS_SUBDIR}/{}/model.glb", asset.id()))
        .collect();
    let entries: Vec<(&str, &[u8])> = paths.iter().map(|p| (p.as_str(), &b"glTF"[..])).collect();
    tarball(&entries)
}

/// Steps `harness` until its dialog resolves.
fn wait_for_verdict(harness: &mut Harness<'static, (Assets3DDialog, Verdict)>) {
    for _ in 0..POLL_ATTEMPTS {
        harness.run_steps(1);
        if harness.state().1 != Verdict::Pending {
            return;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    panic!("the download must end");
}

/// Download fetches the bundle's URL and unpacks it into its assets
/// directory: the models land and the dialog resolves as installed.
#[test]
fn download_installs_the_bundle_from_its_url() {
    let assets = TempDir::new("assets-3d-click-download");
    let mut dialog = waiting_dialog(assets.path());
    dialog.bundle.url = serve_bundle_once(complete_bundle());
    let mut harness = dialog_harness(dialog);

    harness.get_by_label(DOWNLOAD_LABEL).click();
    wait_for_verdict(&mut harness);

    assert_eq!(harness.state().1, Verdict::Installed);
    assert!(crate::startup::missing_3d_assets(&assets.path().join(ASSETS_SUBDIR)).is_empty());
}

/// Try again starts a new download and clears the last failure's details.
#[test]
fn try_again_restarts_the_download() {
    let assets = TempDir::new("assets-3d-click-retry");
    let (tx, rx) = mpsc::channel();
    tx.send(Err("404".to_string())).unwrap();
    let mut dialog = waiting_dialog(assets.path());
    dialog.bundle.url = serve_bundle_once(complete_bundle());
    dialog.download = Some(Download::running(Source::Bundle3D, Arc::default(), rx));
    let mut harness = dialog_harness(dialog);

    harness.get_by_label(RETRY_LABEL).click();
    harness.run_steps(1);
    assert_eq!(harness.state().0.error, None);
    wait_for_verdict(&mut harness);

    assert_eq!(harness.state().1, Verdict::Installed);
}

#[test]
fn escape_cancels_the_dialog() {
    let mut harness = dialog_harness(waiting_dialog(Path::new("/unused")));

    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);

    assert_eq!(harness.state().1, Verdict::Cancelled);
}

/// Esc does not close the dialog while the download runs.
#[test]
fn escape_is_ignored_while_downloading() {
    let (_tx, rx) = mpsc::channel();
    let mut dialog = waiting_dialog(Path::new("/unused"));
    dialog.download = Some(Download::running(Source::Bundle3D, Arc::default(), rx));
    let mut harness = dialog_harness(dialog);

    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);

    assert_eq!(harness.state().1, Verdict::Pending);
    harness.get_by_label(DOWNLOADING_LABEL);
}

/// The manager's Cancel path: the dialog closes, the queued launch is
/// dropped, and the entry keeps its refusal with no error dialog.
#[test]
fn cancel_drops_the_queued_launch() {
    let machines = TempDir::new("assets-3d-cancel-machines");
    let assets = TempDir::new("assets-3d-cancel-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.start_vm(0);
    install_all(assets.path());
    let mut harness = Harness::new_ui_state(
        |ui, manager: &mut ManagerApp| manager.draw_assets_3d_dialog(ui.ctx()),
        manager,
    );
    harness.run_steps(2);

    harness.get_by_label(CANCEL_LABEL).click();
    harness.run_steps(2);

    let manager = harness.state();
    assert!(manager.assets_3d_dialog.is_none());
    assert!(manager.entries[0].vm.is_none());
    assert_eq!(
        manager.entries[0].launch_error.as_deref(),
        Some(refused(assets.path()).as_str())
    );
    assert!(manager.view_3d_errors.is_empty());
}
