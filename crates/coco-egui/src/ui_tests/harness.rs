//! Shared `egui_kittest` test infrastructure for every topic module under
//! `ui_tests`: harness construction (a bare `CocoApp` window and the manager
//! window), the click, hover, and combo-select interaction helpers (see the
//! parent module doc for the interaction conventions they encode), and small
//! fixture builders
//! (`sample_entry`, `sample_coco2_entry`).

use std::path::PathBuf;

use egui_kittest::kittest::Queryable;

use coco_core::{MachineVariant, MemorySize, VDGVariant, VideoStandard};

use crate::rom_load::load_default_rom;

use crate::*;

pub(super) type AppHarness = egui_kittest::Harness<'static, CocoApp>;
pub(super) type ManagerHarness = egui_kittest::Harness<'static, manager::ManagerApp>;

pub(super) fn cartridge_image_choice(
    path: PathBuf,
    hardware: coco_core::rom_db::CartridgeHardware,
) -> new_vm::CartridgeImageChoice {
    new_vm::CartridgeImageChoice {
        path,
        hardware,
        hardware_detected: false,
    }
}

/// Resolve the effective color of the shape that paints `text` in the
/// manager's latest frame.
pub(super) fn painted_text_color(harness: &ManagerHarness, text: &str) -> Option<egui::Color32> {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|shape| shape_text_color(&shape.shape, text))
}

fn shape_text_color(shape: &egui::Shape, text: &str) -> Option<egui::Color32> {
    match shape {
        egui::Shape::Vec(shapes) => shapes
            .iter()
            .find_map(|shape| shape_text_color(shape, text)),
        egui::Shape::Text(shape) if shape.galley.job.text == text => {
            let color = shape.galley.job.sections.first()?.format.color;
            Some(if color == egui::Color32::PLACEHOLDER {
                shape.override_text_color.unwrap_or(shape.fallback_color)
            } else {
                shape.override_text_color.unwrap_or(color)
            })
        }
        _ => None,
    }
}

/// Boot a default (CoCo 3) machine into a kittest harness — a bare
/// `CocoApp::new` call, unlike a manager-launched VM (`launch::launch_machine`).
pub(super) fn boot_harness() -> AppHarness {
    let roms_dir = test_assets::roms_dir();
    let (rom, rom_source) = load_default_rom(MachineVariant::Coco3, &roms_dir)
        .expect("coco3.rom is required in the cocovm XDG data directory");
    let mut harness = egui_kittest::Harness::new_eframe(|_cc| {
        CocoApp::new(
            MachineConfig::default(),
            rom,
            rom_source,
            AppParams::default(),
            crate::joy::SharedGamepad::without_backend(),
        )
    });
    // egui only puts on-screen widgets in the AccessKit tree, so size for the full Printer menu.
    harness.set_size(egui::vec2(1024.0, 768.0));
    harness.step();
    harness
}

/// [`boot_harness`] with an FD-502 installed (there is no runtime menu for that).
pub(super) fn harness_with_fd502() -> AppHarness {
    let mut harness = boot_harness();
    harness
        .state_mut()
        .insert_disk_controller(Default::default())
        .unwrap_or_else(|e| panic!("insert_disk_controller failed: {e}"));
    harness.step();
    harness
}

/// Two frames, for a window or modal opened outside a click: egui lays a new
/// one out in an invisible sizing pass first, absent from the AccessKit tree.
pub(super) fn show_new_window<S: 'static>(harness: &mut egui_kittest::Harness<'static, S>) {
    harness.step();
    harness.step();
}

/// Click the widget labelled exactly `label`: hover one frame, then press and
/// release across the next two — egui fires `clicked` on the release.
pub(super) fn click<S: 'static>(harness: &mut egui_kittest::Harness<'static, S>, label: &str) {
    harness.get_by_label(label).hover();
    harness.step();
    harness.get_by_label(label).click();
    harness.step();
    harness.step();
}

/// The toolbar's New, then Create in the New Machine dialog it opens, whose
/// empty machine is chosen to start with: creates the default machine.
pub(super) fn create_empty_machine<S: 'static>(harness: &mut egui_kittest::Harness<'static, S>) {
    click(harness, "New");
    click(harness, manager::new_dialog::CREATE_LABEL);
}

/// [`click`] with the secondary button — opens the machine-list rows'
/// context menu.
pub(super) fn right_click<S: 'static>(
    harness: &mut egui_kittest::Harness<'static, S>,
    label: &str,
) {
    harness.get_by_label(label).hover();
    harness.step();
    harness.get_by_label(label).click_secondary();
    harness.step();
    harness.step();
}

/// [`click`] with `modifiers` held for the press/release (for example, Cmd/Ctrl- or
/// Shift-click); modifiers reset afterward so they don't leak into the next click.
pub(super) fn click_modifiers<S: 'static>(
    harness: &mut egui_kittest::Harness<'static, S>,
    label: &str,
    modifiers: egui::Modifiers,
) {
    harness.get_by_label(label).hover();
    harness.step();
    harness.get_by_label(label).click_modifiers(modifiers);
    harness.step();
    harness.step();
}

/// Open a form combo box: among all combos currently showing `current`, use
/// the `index`-th in screen order.
pub(super) fn open_combo_at<S: 'static>(
    harness: &mut egui_kittest::Harness<'static, S>,
    current: &str,
    index: usize,
) {
    fn nth<'t, S>(
        harness: &'t egui_kittest::Harness<'static, S>,
        value: &'t str,
        index: usize,
    ) -> egui_kittest::Node<'t> {
        let mut nodes: Vec<_> = harness.get_all_by_value(value).collect();
        nodes.sort_by(|a, b| {
            (a.rect().min.y.total_cmp(&b.rect().min.y))
                .then(a.rect().min.x.total_cmp(&b.rect().min.x))
        });
        nodes
            .into_iter()
            .nth(index)
            .unwrap_or_else(|| panic!("no {index}-th node with value {value:?}"))
    }
    nth(harness, current, index).hover();
    harness.step();
    nth(harness, current, index).click();
    harness.step();
    harness.step();
}

/// Select an item in a form combo box.
pub(super) fn select_combo_at<S: 'static>(
    harness: &mut egui_kittest::Harness<'static, S>,
    current: &str,
    index: usize,
    target: &str,
) {
    open_combo_at(harness, current, index);
    click(harness, target);
}

/// Lowest-on-screen widget labelled `label` — the open-menu copy when the
/// toolbar shows the same label too.
pub(super) fn lowest_by_label<'t>(
    harness: &'t AppHarness,
    label: &'t str,
) -> egui_kittest::Node<'t> {
    harness
        .get_all_by_label(label)
        .max_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y))
        .unwrap_or_else(|| panic!("no node labelled {label:?}"))
}

/// Topmost widget labelled `label` — for example, the right stick's copy of a source
/// label the Joysticks menu lists once per stick.
pub(super) fn topmost_by_label<'t>(
    harness: &'t AppHarness,
    label: &'t str,
) -> egui_kittest::Node<'t> {
    harness
        .get_all_by_label(label)
        .min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y))
        .unwrap_or_else(|| panic!("no node labelled {label:?}"))
}

/// A minimal valid entry: a CoCo 3 default config under `name`, built
/// through [`machine_def::MachineDef::from_config`] like the manager's own "New…" flow.
pub(super) fn sample_entry(slug: &str, name: &str) -> manager::MachineEntry {
    manager::MachineEntry::new(
        slug.to_string(),
        machine_def::MachineDef::from_config(name.to_string(), None, &MachineConfig::default()),
    )
}

/// A minimal valid CoCo 2 entry — [`sample_entry`]'s default is CoCo 3, so
/// pairing the two gives distinct machine families.
pub(super) fn sample_coco2_entry(slug: &str, name: &str) -> manager::MachineEntry {
    manager::MachineEntry::new(
        slug.to_string(),
        machine_def::MachineDef::from_config(
            name.to_string(),
            None,
            &MachineConfig {
                variant: MachineVariant::Coco2,
                video: VideoStandard::NTSC,
                memory: MemorySize::K64,
                monitor: None,
                vdg: Some(VDGVariant::MC6847T1),
            },
        ),
    )
}

/// Boot a manager harness with injected entries and (optionally) a real
/// machines directory for Create/Save to write into (never the user's real config dir).
pub(super) fn manager_harness(
    machines_dir: Option<PathBuf>,
    entries: Vec<manager::MachineEntry>,
) -> ManagerHarness {
    manager_harness_with_artifacts(machines_dir, None, entries)
}

/// [`manager_harness`] with the artifact root injected too — for tests that
/// exercise thumbnail persistence (always a temp dir, never the real
/// `data_dir()`).
pub(super) fn manager_harness_with_artifacts(
    machines_dir: Option<PathBuf>,
    artifacts_root: Option<PathBuf>,
    entries: Vec<manager::MachineEntry>,
) -> ManagerHarness {
    let mut harness = egui_kittest::Harness::new_eframe(move |_cc| {
        manager::ManagerApp::new(None, machines_dir, artifacts_root, entries, None)
    });
    // Tall enough for the whole detail pane to land in the AccessKit tree (egui only reports
    // on-screen widgets).
    harness.set_size(egui::vec2(1080.0, 1400.0));
    harness.step();
    harness
}

/// Whether `label` matches at least one accessible node — unlike
/// `get_by_label`/`query_by_label`, which require *at most* one match.
pub(super) fn label_exists<S: 'static>(
    harness: &egui_kittest::Harness<'static, S>,
    label: &str,
) -> bool {
    harness.get_all_by_label(label).next().is_some()
}

/// A model directory that does not exist: the view stays open, loading.
const NO_MODELS: &str = "/nonexistent/cocovm-3d";

/// A noop GPU host, and the device and queue its renderer runs on.
pub(super) type Gpu = (
    crate::scene3d::GpuHost,
    eframe::wgpu::Device,
    eframe::wgpu::Queue,
);

/// Puts the harness's window in 3D on a noop GPU host, which it returns:
/// the view draws its scene callback, as the manager opens it.
pub(super) fn open_3d(harness: &mut AppHarness) -> Gpu {
    open_3d_of(harness, &sample_entry("crt", "CRT").def)
}

/// [`open_3d`] on the 3D view of `def`.
pub(super) fn open_3d_of(harness: &mut AppHarness, def: &crate::machine_def::MachineDef) -> Gpu {
    let gpu = crate::scene3d::test_host();
    let ctx = harness.ctx.clone();
    let root = std::path::Path::new(NO_MODELS);
    let view =
        crate::scene3d::View3D::open(def, Some(root), Some(&gpu.0), &ctx, egui::ViewportId::ROOT);
    harness.state_mut().view_3d = true;
    harness.state_mut().scene_3d = Some(view);
    harness.step();
    gpu
}
