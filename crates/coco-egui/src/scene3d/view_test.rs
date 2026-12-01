use eframe::egui::{Shape, epaint::ClippedShape};

use super::*;
use crate::scene3d::test_scene::host;

/// A definition from `[hardware]` keys, as `scene3d_test.rs` builds them.
fn def(hardware: &str) -> MachineDef {
    let text = format!(
        "schema = 1\nname = \"t\"\n[hardware]\nram = \"128k\"\nvideo = \"ntsc\"\n{hardware}\n"
    );
    toml::from_str(&text).unwrap()
}

fn coco3() -> MachineDef {
    def("variant = \"coco3\"\ndisplay = \"rgb\"")
}

/// A directory no model is in: decoding fails on its first file.
fn no_models() -> &'static Path {
    Path::new("/nonexistent/cocovm-3d")
}

fn open(def: &MachineDef, root: Option<&Path>, host: Option<&GpuHost>) -> View3D {
    let ctx = egui::Context::default();
    View3D::open(def, root, host, &ctx, egui::ViewportId::ROOT)
}

fn failed(view: &View3D) -> String {
    match &*view.status() {
        Status::Failed(message) => message.clone(),
        other => panic!("not failed: {other:?}"),
    }
}

/// The shapes `view.show` paints in a 400×300 window, and the area it took.
fn shown(view: &View3D) -> (Vec<ClippedShape>, egui::Rect) {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400.0, 300.0),
        )),
        ..Default::default()
    };
    let mut rect = egui::Rect::NOTHING;
    let mut output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| rect = view.show(ui));
    });
    let shapes = std::mem::take(&mut output.shapes);
    output.drop_without_applying_deltas();
    (shapes, rect)
}

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => Some(text.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

fn callbacks(shapes: &[ClippedShape]) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Callback(callback) => Some(callback.rect),
            _ => None,
        })
        .collect()
}

#[test]
fn without_wgpu_the_view_says_so() {
    let view = open(&coco3(), Some(no_models()), None);
    assert_eq!(failed(&view), NO_WGPU_TEXT);
}

#[test]
fn without_a_model_directory_the_view_says_so() {
    let (host, _, _) = host();
    let view = open(&coco3(), None, Some(&host));
    assert_eq!(failed(&view), NO_ASSETS_TEXT);
}

#[test]
fn an_unsupported_machine_names_what_has_no_model() {
    let (host, _, _) = host();
    let coco1 = def("variant = \"coco1\"");
    let view = open(&coco1, Some(no_models()), Some(&host));
    let unsupported = crate::scene3d::compose(&coco1).unwrap_err();
    assert_eq!(failed(&view), unsupported.to_string());
}

#[test]
fn opening_registers_the_window_and_dropping_frees_it() {
    let (host, _, _) = host();
    let windows = |host: &GpuHost| {
        let renderer = host.renderer().read();
        let resources = renderer
            .callback_resources
            .get::<super::super::window::Scene3DResources>()
            .unwrap();
        resources.windows.len()
    };
    let view = open(&coco3(), Some(no_models()), Some(&host));
    assert_eq!(*view.status(), Status::Loading);
    assert_eq!(windows(&host), 1);
    drop(view);
    assert_eq!(windows(&host), 0);
}

#[test]
fn a_loading_scene_fills_the_area_and_says_it_loads() {
    let (host, _, _) = host();
    let view = open(&coco3(), Some(no_models()), Some(&host));
    let (shapes, rect) = shown(&view);
    assert_eq!(rect.size(), egui::vec2(400.0, 300.0));
    assert_eq!(callbacks(&shapes), [rect]);
    assert_eq!(texts(&shapes), [LOADING_TEXT]);
}

#[test]
fn a_ready_scene_draws_no_text() {
    let (host, _, _) = host();
    let view = open(&coco3(), Some(no_models()), Some(&host));
    *view.status.lock().unwrap() = Status::Ready;
    let (shapes, rect) = shown(&view);
    assert_eq!(callbacks(&shapes), [rect]);
    assert_eq!(texts(&shapes), Vec::<String>::new());
}

#[test]
fn a_failed_view_shows_its_reason_without_a_callback() {
    let view = open(&coco3(), Some(no_models()), None);
    let (shapes, _) = shown(&view);
    assert!(callbacks(&shapes).is_empty());
    assert_eq!(texts(&shapes), [NO_WGPU_TEXT]);
}
