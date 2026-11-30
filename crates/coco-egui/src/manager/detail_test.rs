use super::*;

use std::fs;

use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};

use crate::machine_def::tests::TempDir;

const RENAME_JOURNAL_FILE_NAME: &str = ".rename-journal.toml";
const GEOMETRY_EPSILON: f32 = 0.01;

fn any_line(
    shape: &egui::Shape,
    predicate: &impl Fn(&[egui::Pos2; 2], egui::Stroke) -> bool,
) -> bool {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().any(|shape| any_line(shape, predicate)),
        egui::Shape::LineSegment { points, stroke } => predicate(points, *stroke),
        _ => false,
    }
}

fn tab_bar_harness(width: f32) -> Harness<'static, DetailTab> {
    let mut harness = Harness::new_ui_state(draw_tab_bar, DetailTab::General);
    harness.set_size(egui::vec2(width, 140.0));
    harness.run();
    harness
}

#[test]
fn tab_bar_moves_the_active_tab() {
    let mut harness = tab_bar_harness(600.0);
    assert_eq!(*harness.state(), DetailTab::General);
    let general = harness.get_by_label("General").accesskit_node();
    assert_eq!(general.role(), egui::accesskit::Role::RadioButton);
    assert_eq!(general.toggled(), Some(egui::accesskit::Toggled::True));

    harness.get_by_label("Display").click();
    harness.step();

    assert_eq!(*harness.state(), DetailTab::Display);
    assert_eq!(
        harness.get_by_label("Display").accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
}

#[test]
fn active_tab_adds_an_accent_rule_to_the_strip() {
    let harness = tab_bar_harness(600.0);
    let active_rect = harness.get_by_label("General").rect();
    let style = harness.ctx.global_style();
    let baseline = style.visuals.widgets.noninteractive.bg_stroke;
    let accent = style.visuals.selection.stroke.color;
    let at_active_bottom = |points: &[egui::Pos2; 2]| {
        (points[0].y - active_rect.bottom()).abs() < GEOMETRY_EPSILON
            && (points[1].y - active_rect.bottom()).abs() < GEOMETRY_EPSILON
    };
    let shapes = &harness.output().shapes;

    assert!(
        shapes
            .iter()
            .any(|clipped| any_line(&clipped.shape, &|points, stroke| {
                at_active_bottom(points)
                    && stroke == baseline
                    && points[0].x <= active_rect.left() + GEOMETRY_EPSILON
                    && points[1].x > active_rect.right()
            }))
    );
    assert!(
        shapes
            .iter()
            .any(|clipped| any_line(&clipped.shape, &|points, stroke| {
                at_active_bottom(points)
                    && stroke == egui::Stroke::new(DETAIL_TAB_INDICATOR_WIDTH, accent)
                    && (points[0].x - active_rect.left()).abs() < GEOMETRY_EPSILON
                    && (points[1].x - active_rect.right()).abs() < GEOMETRY_EPSILON
            }))
    );
}

#[test]
fn tab_bar_wraps_in_a_narrow_pane() {
    let harness = tab_bar_harness(220.0);
    let first_row = harness.get_by_label("General").rect();
    let last_row = harness.get_by_label("DriveWire").rect();

    assert!(last_row.top() >= first_row.bottom());
}

fn rename_fixture(name: &str) -> (TempDir, ManagerApp, EditState) {
    let machines_dir = TempDir::new("detail-name-commit");
    let def = machine_def::MachineDef::from_config(
        name.to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    machine_def::save(machines_dir.path(), "alpha", &def).expect("seed definition");
    let manager = ManagerApp::new(
        None,
        Some(machines_dir.path().to_path_buf()),
        None,
        vec![crate::manager::MachineEntry::new(
            "alpha".to_string(),
            def.clone(),
        )],
        None,
    );
    let mut form = detail_map::seed_form(&def);
    let packed = manager
        .pack_def(&def, "alpha", &mut form)
        .expect("seeded form packs");
    let edit = EditState {
        slug: "alpha".to_string(),
        name: name.to_string(),
        form,
        roms: Vec::new(),
        packed,
        tab: DetailTab::default(),
    };
    (machines_dir, manager, edit)
}

#[test]
fn committing_an_unchanged_name_does_not_write_or_queue_a_rename() {
    let (machines_dir, mut manager, mut edit) = rename_fixture("Alpha");
    let config_path = machines_dir.path().join("alpha.toml");
    let mut original = fs::read_to_string(&config_path).expect("read definition");
    original.push_str("\n# unchanged-name sentinel\n");
    fs::write(&config_path, &original).expect("write sentinel");

    manager.commit_name(0, &mut edit);

    assert_eq!(fs::read_to_string(config_path).unwrap(), original);
    assert!(manager.pending_rename.is_none());
}

#[test]
fn committing_a_new_name_with_the_same_slug_only_saves_the_name() {
    let (machines_dir, mut manager, mut edit) = rename_fixture("Alpha");
    edit.name = "ALPHA!".to_string();

    manager.commit_name(0, &mut edit);

    assert_eq!(manager.entries[0].slug, "alpha");
    assert_eq!(manager.entries[0].def.name, "ALPHA!");
    assert!(manager.pending_rename.is_none());
    assert!(machines_dir.path().join("alpha.toml").is_file());
    assert!(!machines_dir.path().join(RENAME_JOURNAL_FILE_NAME).exists());
}

#[test]
fn collision_resolution_back_to_the_current_slug_does_not_rename() {
    let machines_dir = TempDir::new("detail-name-collision");
    let alpha = machine_def::MachineDef::from_config(
        "Alpha Existing".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    let alpha_two = machine_def::MachineDef::from_config(
        "Alpha Two".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    machine_def::save(machines_dir.path(), "alpha", &alpha).expect("seed alpha");
    machine_def::save(machines_dir.path(), "alpha-2", &alpha_two).expect("seed alpha-2");
    let mut manager = ManagerApp::new(
        None,
        Some(machines_dir.path().to_path_buf()),
        None,
        vec![
            crate::manager::MachineEntry::new("alpha".to_string(), alpha),
            crate::manager::MachineEntry::new("alpha-2".to_string(), alpha_two.clone()),
        ],
        None,
    );
    let mut form = detail_map::seed_form(&alpha_two);
    let packed = manager
        .pack_def(&alpha_two, "alpha-2", &mut form)
        .expect("seeded form packs");
    let mut edit = EditState {
        slug: "alpha-2".to_string(),
        name: "Alpha".to_string(),
        form,
        roms: Vec::new(),
        packed,
        tab: DetailTab::default(),
    };

    manager.commit_name(1, &mut edit);

    assert_eq!(manager.entries[1].slug, "alpha-2");
    assert_eq!(manager.entries[1].def.name, "Alpha");
    assert!(manager.pending_rename.is_none());
    assert!(machines_dir.path().join("alpha-2.toml").is_file());
    assert!(!machines_dir.path().join(RENAME_JOURNAL_FILE_NAME).exists());
}

#[test]
fn started_label_is_singular_for_one() {
    assert_eq!(started_label(1), "1 time");
}

#[test]
fn started_label_is_plural_otherwise() {
    assert_eq!(started_label(0), "0 times");
    assert_eq!(started_label(2), "2 times");
}

#[test]
fn displayed_runtime_secs_is_persisted_total_with_no_live_vm() {
    let def = machine_def::MachineDef::from_config(
        "Runtime Sum".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    let mut entry = crate::manager::MachineEntry::new("runtime-sum".to_string(), def);
    entry.def.stats.runtime_secs = 100;
    assert_eq!(displayed_runtime_secs(&entry), 100);
}

/// With a live VM, its own `total_runtime` is the source of truth — the
/// persisted `runtime_secs` stays at 0 while the display tracks the VM's
/// seeded-then-advanced total.
#[test]
fn displayed_runtime_secs_reads_the_live_vms_total_runtime() {
    let def = machine_def::MachineDef::from_config(
        "Runtime Sum Live".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    let mut entry = crate::manager::MachineEntry::new("runtime-sum-live".to_string(), def);
    let vm = crate::launch_machine(&entry.def, &entry.slug).expect("a default definition launches");
    entry.vm = Some(Box::new(vm));
    entry.vm.as_mut().unwrap().total_runtime = std::time::Duration::from_secs(130);
    assert_eq!(displayed_runtime_secs(&entry), 130);
}

#[test]
fn removing_the_serial_sink_rejects_a_printer_port_print_output() {
    let mut def = machine_def::MachineDef::from_config(
        "Alpha".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    def.ports.serial = Some(machine_def::SerialDTO::Printer);
    def.drivewire.enabled = true;
    def.drivewire.printer.output = machine_def::PrintOutputDTO::PrinterPort;
    let manager = ManagerApp::new(None, None, None, Vec::new(), None);
    let mut form = detail_map::seed_form(&def);
    manager
        .pack_def(&def, "alpha", &mut form)
        .expect("a sink is attached");

    form.serial = new_vm::SerialChoice::None;
    let error = manager.pack_def(&def, "alpha", &mut form).unwrap_err();
    assert!(error.contains("printer port"), "{error}");
}

#[test]
fn view_3d_seeds_the_form_and_packs_back() {
    let mut def = machine_def::MachineDef::from_config(
        "Alpha".to_string(),
        None,
        &coco_core::MachineConfig::default(),
    );
    def.ui.view_3d = true;
    let manager = ManagerApp::new(None, None, None, Vec::new(), None);
    let mut form = detail_map::seed_form(&def);
    assert!(form.view_3d, "a saved 3D view ticks the checkbox");

    form.view_3d = false;
    let packed = manager
        .pack_def(&def, "alpha", &mut form)
        .expect("the form packs");
    assert!(
        !packed.ui.view_3d,
        "unticking the checkbox clears [ui].view_3d"
    );
}
