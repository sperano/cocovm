//! The 3D model download: when it is offered, what the dialog shows, and
//! what an install or a Cancel does to the refused launches and switches.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use coco_core::{MachineConfig, MonitorType};

use super::*;
use crate::machine_def::MachineDef;
use crate::machine_def::tests::TempDir;
use crate::manager::MachineEntry;
use crate::manager::view_3d_gate::View3DError;
use crate::scene3d::{ASSETS_SUBDIR, Asset, LaunchError};

pub(super) const URL: &str = "http://unused.invalid/3d.tgz";
pub(super) const SLUG: &str = "three-d";
pub(super) const NAME: &str = "Three D";
/// The refusal `pass_view_3d_gate` records for [`NAME`] with no models
/// under `install_dir`.
pub(super) fn refused(install_dir: &Path) -> String {
    format!(
        "Cannot launch in 3D: the 3D assets are not installed: trs80-coco3, tandy-cm8 \
         (looked in {})",
        install_dir.join(ASSETS_SUBDIR).display()
    )
}

pub(super) fn bundle(install_dir: &Path) -> Bundle3D {
    Bundle3D {
        url: URL.to_string(),
        install_dir: install_dir.to_path_buf(),
    }
}

/// Installs every model of the bundle under `install_dir`'s 3D directory.
pub(super) fn install_all(install_dir: &Path) {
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
pub(super) fn manager(machines: &Path, install_dir: &Path, bundle: Option<Bundle3D>) -> ManagerApp {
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

pub(super) fn retry(slug: &str, name: &str, attempt: View3DAttempt) -> Retry {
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

/// A machine whose only missing model is the ROM pak's, which the bundle
/// does not carry, gets the error dialog, not a download that cannot help.
#[test]
fn a_missing_rom_pak_model_alone_is_not_offered_the_download() {
    let machines = TempDir::new("assets-3d-rom-pak-machines");
    let assets = TempDir::new("assets-3d-rom-pak-assets");
    install_all(assets.path());
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.entries[0].def.peripherals.cartridge = crate::machine_def::CartridgeDTO::ROMPak {
        path: "game.ccc".to_string(),
    };

    assert!(manager.start_entry(0).is_err());

    assert!(manager.assets_3d_dialog.is_none());
    assert!(matches!(
        &manager.view_3d_errors[..],
        [View3DError {
            error: LaunchError::MissingAssets { assets, .. },
            ..
        }] if assets == &[Asset::PredatorCartridge]
    ));
}

/// A machine missing the ROM pak's model and bundled ones is offered the
/// download, which brings the bundled ones.
#[test]
fn a_missing_rom_pak_model_with_bundled_ones_offers_the_download() {
    let machines = TempDir::new("assets-3d-mixed-machines");
    let assets = TempDir::new("assets-3d-mixed-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.entries[0].def.peripherals.cartridge = crate::machine_def::CartridgeDTO::ROMPak {
        path: "game.ccc".to_string(),
    };

    assert_eq!(
        manager.start_entry(0),
        Err(format!(
            "Cannot launch in 3D: the 3D assets are not installed: trs80-coco3, tandy-cm8, \
             predator-cartridge (looked in {})",
            assets.path().join(ASSETS_SUBDIR).display()
        ))
    );

    assert!(manager.view_3d_errors.is_empty());
    let dialog = manager.assets_3d_dialog.as_ref().expect("dialog opened");
    assert_eq!(dialog.retries, [retry(SLUG, NAME, View3DAttempt::Launch)]);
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

/// `cocovm --machine` on a 3D machine with missing models opens the
/// download instead of exiting, and the entry keeps the refusal.
#[test]
fn a_cli_launch_refused_for_missing_models_waits_on_the_download() {
    let machines = TempDir::new("assets-3d-cli-machines");
    let assets = TempDir::new("assets-3d-cli-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));

    assert_eq!(manager.start_vm_by_slug(SLUG), Ok(()));

    assert!(manager.entries[0].vm.is_none());
    assert_eq!(
        manager.entries[0].launch_error.as_deref(),
        Some(refused(assets.path()).as_str())
    );
    assert_eq!(
        manager.assets_3d_dialog.as_ref().unwrap().retries,
        [retry(SLUG, NAME, View3DAttempt::Launch)]
    );
}

/// Without a download to offer, the CLI launch fails with the refusal.
#[test]
fn a_cli_launch_refused_without_a_bundle_fails() {
    let machines = TempDir::new("assets-3d-cli-none-machines");
    let assets = TempDir::new("assets-3d-cli-none-assets");
    let mut manager = manager(machines.path(), assets.path(), None);

    assert_eq!(manager.start_vm_by_slug(SLUG), Err(refused(assets.path())));
    assert!(manager.assets_3d_dialog.is_none());
}

/// A CLI launch that fails for a reason the download cannot fix (here, a
/// resume with no data directory) still fails while the dialog is open
/// for another machine.
#[test]
fn a_cli_launch_failing_otherwise_fails_while_the_dialog_is_open() {
    let machines = TempDir::new("assets-3d-cli-other-machines");
    let assets = TempDir::new("assets-3d-cli-other-assets");
    let mut manager = manager(machines.path(), assets.path(), Some(bundle(assets.path())));
    manager.entries[0].def.ui.view_3d = false;
    manager.entries[0].suspended = true;
    assert!(manager.offer_3d_download(retry("other", "Other", View3DAttempt::Launch)));

    assert_eq!(
        manager.start_vm_by_slug(SLUG),
        Err(crate::manager::NO_DATA_DIR.to_string())
    );
    assert_eq!(manager.entries[0].launch_error, None);
}

/// A gzipped tarball of `entries` (path, contents).
pub(super) fn tarball(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(gz);
    for &(path, contents) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, path, contents).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

#[test]
fn the_bundle_unpacks_its_3d_directory() {
    let assets = TempDir::new("assets-3d-unpack");
    let bytes = tarball(&[("3d/tandy-cm8/tandy_cm8.glb", b"glTF")]);

    unpack_bundle(&bytes[..], assets.path()).unwrap();

    assert_eq!(
        fs::read(assets.path().join("3d/tandy-cm8/tandy_cm8.glb")).unwrap(),
        b"glTF"
    );
}

/// An entry outside `3d/` (here, over a ROM) stops the unpack unwritten.
#[test]
fn the_bundle_cannot_write_outside_its_3d_directory() {
    let assets = TempDir::new("assets-3d-unpack-outside");
    let bytes = tarball(&[
        ("3d/LICENSE", b"MIT"),
        ("roms/coco3.rom", b"evil"),
        ("3d/NOTICE.md", b"notice"),
    ]);

    let error = unpack_bundle(&bytes[..], assets.path()).unwrap_err();

    assert_eq!(
        error.to_string(),
        "the bundle has roms/coco3.rom outside 3d/"
    );
    assert!(!assets.path().join("roms/coco3.rom").exists());
    assert!(!assets.path().join("3d/NOTICE.md").exists());
}

/// A gzipped tarball of one entry named `name` byte for byte, bypassing
/// the builder's path checks, of type `kind`, linking to `link` if given.
fn raw_tarball(name: &[u8], kind: tar::EntryType, link: Option<&str>) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(gz);
    let mut header = tar::Header::new_gnu();
    header.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name);
    header.set_entry_type(kind);
    header.set_size(0);
    header.set_mode(0o644);
    if let Some(link) = link {
        header.set_link_name(link).unwrap();
    }
    header.set_cksum();
    builder.append(&header, &[][..]).unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

/// `3d/../x` starts with `3d` but leaves it: it stops the unpack.
#[test]
fn the_bundle_cannot_climb_out_of_its_3d_directory() {
    let assets = TempDir::new("assets-3d-unpack-parent");
    let bytes = raw_tarball(b"3d/../escaped", tar::EntryType::Regular, None);

    let error = unpack_bundle(&bytes[..], assets.path()).unwrap_err();

    assert_eq!(
        error.to_string(),
        "the bundle has 3d/../escaped outside 3d/"
    );
    assert!(!assets.path().join("escaped").exists());
}

/// A symlink could point a later entry at `roms/`: it stops the unpack.
#[test]
fn the_bundle_cannot_hold_a_symlink() {
    let assets = TempDir::new("assets-3d-unpack-symlink");
    let bytes = raw_tarball(b"3d/r", tar::EntryType::Symlink, Some("../roms"));

    let error = unpack_bundle(&bytes[..], assets.path()).unwrap_err();

    assert_eq!(
        error.to_string(),
        "the bundle has 3d/r, which is not a file or a directory"
    );
    assert!(!assets.path().join("3d/r").exists());
}

/// A hard link is refused the same way.
#[test]
fn the_bundle_cannot_hold_a_hard_link() {
    let assets = TempDir::new("assets-3d-unpack-link");
    let bytes = raw_tarball(b"3d/l", tar::EntryType::Link, Some("3d/LICENSE"));

    let error = unpack_bundle(&bytes[..], assets.path()).unwrap_err();

    assert_eq!(
        error.to_string(),
        "the bundle has 3d/l, which is not a file or a directory"
    );
    assert!(!assets.path().join("3d/l").exists());
}
