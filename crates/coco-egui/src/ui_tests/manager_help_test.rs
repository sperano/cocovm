//! The About window's two entry points: the toolbar's Help menu and the
//! macOS application menu's request.

use std::fs;

use egui_kittest::kittest::Queryable;

use crate::machine_def::tests::TempDir;
use crate::manager;
use crate::*;

use super::harness::*;

/// A line of the About window's text, to tell whether it is drawn.
const ABOUT_TEXT: &str = "A Tandy Color Computer emulator";

/// Help > About CoCoVM opens the About window; its close box closes it.
#[cfg(not(target_os = "macos"))]
#[test]
fn help_menu_opens_the_about_window() {
    let mut harness = egui_kittest::Harness::new_eframe(|_cc| {
        manager::ManagerApp::new(None, None, None, Vec::new(), None)
    });
    harness.set_size(egui::vec2(1080.0, 720.0));
    harness.step();
    assert!(harness.query_by_label(ABOUT_TEXT).is_none());

    click(&mut harness, "Help");
    click(&mut harness, crate::about::MENU_LABEL);
    harness.step();
    assert!(harness.state().show_about);
    harness.get_by_label(ABOUT_TEXT);

    click(&mut harness, "Close window");
    assert!(!harness.state().show_about);
    assert!(harness.query_by_label(ABOUT_TEXT).is_none());
}

/// A raised request opens the About window once: closing it keeps it closed.
#[test]
fn about_request_opens_the_about_window() {
    let mut harness = egui_kittest::Harness::new_eframe(|_cc| {
        manager::ManagerApp::new(None, None, None, Vec::new(), None)
    });
    harness.set_size(egui::vec2(1080.0, 720.0));
    harness.step();
    assert!(harness.query_by_label(ABOUT_TEXT).is_none());

    harness.state().about_request.raise();
    show_new_window(&mut harness);
    assert!(harness.state().show_about);
    harness.get_by_label(ABOUT_TEXT);

    click(&mut harness, "Close window");
    assert!(!harness.state().show_about);
    assert!(harness.query_by_label(ABOUT_TEXT).is_none());
}

/// The About window links to the credited emulators, CoCo 2 model, and license.
#[test]
fn about_window_shows_acknowledgment_links() {
    for (label, url) in [
        ("MAME", "https://www.mamedev.org/"),
        ("XRoar", "https://www.6809.org.uk/xroar/"),
        (
            "TRS-80 Color Computer 2 by ericomont",
            "https://skfb.ly/6V6IL",
        ),
        ("CC BY 4.0", "https://creativecommons.org/licenses/by/4.0/"),
    ] {
        let mut harness = manager_harness(None, Vec::new());
        harness.state().about_request.raise();
        show_new_window(&mut harness);

        harness.get_by_label("Acknowledgments");
        let link = harness.get_by_role_and_label(egui::accesskit::Role::Link, label);
        link.click_accesskit();
        harness.step();
        assert_eq!(
            harness.output().platform_output.commands,
            [egui::OutputCommand::OpenUrl(egui::OpenUrl::same_tab(url))]
        );
    }
}

/// CC BY 4.0 requires the credit to say the CoCo 2 model was modified.
#[test]
fn about_window_says_the_credited_model_was_modified() {
    let mut harness = manager_harness(None, Vec::new());
    harness.state().about_request.raise();
    show_new_window(&mut harness);

    harness.get_by_label("Modified for CoCoVM's 3D view");
}

/// The About window repeats the startup banner's inventory line, counted
/// from the manager's own ROM and cartridge directories and machine list.
/// Opened through the request, the one entry point present on every platform;
/// the Help menu counts through the same `open_about`.
#[test]
fn about_window_shows_the_asset_and_machine_inventory() {
    let roms = TempDir::new("about-roms");
    let cartridges = TempDir::new("about-cartridges");
    for name in ["coco3.rom", "disk11.rom", "._coco3.rom"] {
        fs::write(roms.path().join(name), []).expect("write ROM");
    }
    fs::write(cartridges.path().join("Atom.ccc"), []).expect("write cartridge");
    let (roms_dir, cartridges_dir) = (roms.path().to_owned(), cartridges.path().to_owned());
    let entries = vec![
        sample_entry("coco3", "CoCo 3"),
        sample_coco2_entry("coco2", "CoCo 2"),
    ];
    let mut harness = egui_kittest::Harness::new_eframe(move |_cc| {
        let mut app = manager::ManagerApp::new(None, None, None, entries, None);
        app.roms_dir = Some(roms_dir);
        app.cartridges_dir = Some(cartridges_dir);
        app
    });
    harness.set_size(egui::vec2(1080.0, 720.0));
    harness.step();

    harness.state().about_request.raise();
    show_new_window(&mut harness);
    harness.get_by_label("2 ROMs, 1 cartridge and 2 machine configurations found.");
}
