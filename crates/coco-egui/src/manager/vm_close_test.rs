//! Individual VM close choices and failure recovery.

use egui_kittest::kittest::Queryable;

use super::*;
use crate::machine_def::{MachineDef, tests::TempDir};
use crate::manager::{MachineEntry, SUSPEND_STATE_FILE, suspend_state_path};
use crate::save_state::tests::boot_app;

const TEST_WINDOW_SIZE: egui::Vec2 = egui::vec2(1080.0, 720.0);

fn manager(root: &TempDir) -> ManagerApp {
    let def = MachineDef::from_config(
        "test".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    let mut entry = MachineEntry::new("test".to_string(), def);
    entry.vm = Some(Box::new(boot_app()));
    ManagerApp::new(
        None,
        Some(root.path().join("machines")),
        Some(root.path().join("artifacts")),
        vec![entry],
        None,
    )
}

fn harness(app: ManagerApp) -> egui_kittest::Harness<'static, ManagerApp> {
    let mut harness = egui_kittest::Harness::new_eframe(move |_| app);
    harness.set_size(TEST_WINDOW_SIZE);
    harness.step();
    harness
}

fn click(harness: &mut egui_kittest::Harness<'static, ManagerApp>, label: &str) {
    harness.get_by_label(label).click();
    harness.step();
    harness.step();
}

#[test]
fn running_window_close_defaults_to_suspend_and_cancel_keeps_it_running() {
    let root = TempDir::new("vm-close-cancel");
    let mut app = manager(&root);
    app.request_vm_close(0);
    let mut harness = harness(app);
    harness.get_by_label("Close test?");
    assert_eq!(
        harness.state().vm_close.choice.as_ref().unwrap().action,
        ExitAction::Suspend
    );
    click(&mut harness, "Cancel");
    assert!(!harness.state().vm_close.is_pending());
    assert!(harness.state().entries[0].is_running());
}

#[test]
fn pending_application_exit_ignores_vm_window_close() {
    let root = TempDir::new("vm-close-during-exit");
    let mut app = manager(&root);
    app.quit_request.raise();
    let ctx = egui::Context::default();
    crate::test_frame::run_pass(&ctx, egui::RawInput::default(), |ctx| {
        assert!(!app.handle_exit_request(ctx));
    });

    app.request_vm_close(0);

    assert!(app.exit.is_pending());
    assert!(!app.vm_close.is_pending());
    assert!(app.entries[0].is_running());
}

#[test]
fn suspend_and_close_saves_checkpoint_and_closes_window() {
    let root = TempDir::new("vm-close-suspend");
    let mut app = manager(&root);
    app.request_vm_close(0);
    let mut harness = harness(app);
    click(&mut harness, "Close");
    assert!(!harness.state().vm_close.is_pending());
    assert!(harness.state().entries[0].suspended);
    assert!(harness.state().entries[0].vm.is_none());
    assert!(suspend_state_path(root.path().join("artifacts").as_path(), "test").is_file());
}

#[test]
fn shut_down_choice_powers_off_without_checkpoint() {
    let root = TempDir::new("vm-close-shutdown");
    let mut app = manager(&root);
    app.request_vm_close(0);
    let mut harness = harness(app);
    click(&mut harness, "Shut down");
    click(&mut harness, "Close");
    assert!(!harness.state().entries[0].is_alive());
    assert!(!suspend_state_path(root.path().join("artifacts").as_path(), "test").exists());
}

#[test]
fn failed_suspend_stays_open_and_retries() {
    let root = TempDir::new("vm-close-retry");
    let mut app = manager(&root);
    let artifacts = app.artifacts_root.take();
    app.request_vm_close(0);
    let mut harness = harness(app);
    click(&mut harness, "Close");
    harness.get_by_label(super::super::NO_DATA_DIR);
    assert!(harness.state().vm_close.is_pending());
    assert!(harness.state().entries[0].is_running());
    harness.state_mut().artifacts_root = artifacts;
    click(&mut harness, "Close");
    assert!(harness.state().entries[0].suspended);
    assert!(harness.state().entries[0].vm.is_none());
}

#[test]
fn suspended_window_close_needs_no_choice_and_keeps_checkpoint() {
    let root = TempDir::new("vm-close-suspended");
    let mut app = manager(&root);
    app.suspend_vm(0);
    let checkpoint = suspend_state_path(root.path().join("artifacts").as_path(), "test");
    app.request_vm_close(0);
    assert!(!app.vm_close.is_pending());
    assert!(app.entries[0].suspended);
    assert!(app.entries[0].vm.is_none());
    assert!(checkpoint.is_file());
}

#[test]
fn pending_choice_ignores_another_window_until_resolved() {
    let root = TempDir::new("vm-close-second-request");
    let mut app = manager(&root);
    let def = MachineDef::from_config(
        "second".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    let mut second = MachineEntry::new("second".to_string(), def);
    second.vm = Some(Box::new(boot_app()));
    app.entries.push(second);
    let first_session = app.entries[0].window_session;
    app.request_vm_close(0);
    app.request_vm_close(1);
    assert_eq!(app.vm_close.choice.as_ref().unwrap().session, first_session);
}

#[test]
fn external_stop_dismisses_obsolete_choice() {
    let root = TempDir::new("vm-close-external-stop");
    let mut app = manager(&root);
    app.request_vm_close(0);
    app.stop_vm(0);
    app.draw_vm_close_confirmation(&egui::Context::default());
    assert!(!app.vm_close.is_pending());
}

#[test]
fn removed_machine_dismisses_obsolete_choice() {
    let root = TempDir::new("vm-close-removed");
    let mut app = manager(&root);
    app.request_vm_close(0);
    app.entries.clear();
    app.draw_vm_close_confirmation(&egui::Context::default());
    assert!(!app.vm_close.is_pending());
}

#[test]
fn shutdown_cleanup_failure_stays_open_for_retry() {
    let root = TempDir::new("vm-close-cleanup-retry");
    let mut app = manager(&root);
    let checkpoint = root
        .path()
        .join("artifacts")
        .join("test")
        .join(SUSPEND_STATE_FILE);
    std::fs::create_dir_all(&checkpoint).unwrap();
    app.request_vm_close(0);
    let mut harness = harness(app);
    click(&mut harness, "Shut down");
    click(&mut harness, "Close");
    assert!(harness.state().vm_close.is_pending());
    assert!(harness.state().entries[0].vm.is_none());
    assert!(
        harness
            .state()
            .vm_close
            .choice
            .as_ref()
            .unwrap()
            .retry_shutdown
    );
    std::fs::remove_dir(&checkpoint).unwrap();
    click(&mut harness, "Close");
    assert!(!harness.state().vm_close.is_pending());
}
