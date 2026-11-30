use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Barrier};

use super::*;
use crate::scene3d::model::Image;

fn image() -> Image {
    Image {
        name: "TEXTURA_x".to_string(),
        width: 1,
        height: 1,
        levels: vec![vec![1, 2, 3, 4]],
    }
}

/// A decoder that names each model's first node after its path, so the
/// result shows which request it came from.
fn named(path: &Path) -> Result<Model, LoadError> {
    let mut model = Model {
        images: vec![image()],
        ..Model::default()
    };
    model.nodes.push(crate::scene3d::model::Node {
        name: path.display().to_string(),
        parent: None,
        children: Vec::new(),
        local: crate::scene3d::model::Transform::IDENTITY,
        mesh: None,
        extras: Default::default(),
    });
    Ok(model)
}

fn requests() -> Vec<(Asset, PathBuf)> {
    vec![
        (Asset::CoCo3, PathBuf::from("coco3.glb")),
        (Asset::CM8, PathBuf::from("cm8.glb")),
    ]
}

/// Spawns with `decode` and waits for the worker's `on_decoded`.
fn decoded(
    decode: impl Fn(&Path) -> Result<Model, LoadError> + Sync + Send + 'static,
) -> SceneModels<Vec<String>> {
    let (done, finished) = mpsc::channel();
    let models = SceneModels::spawn_with(requests(), move || done.send(()).unwrap(), decode);
    finished.recv().unwrap();
    models
}

/// The upload stand-in: each model's first node name.
fn names(models: &[LoadedModel]) -> Vec<String> {
    models
        .iter()
        .map(|m| m.model.nodes[0].name.clone())
        .collect()
}

#[test]
fn the_placeholder_shows_until_decoding_finishes() {
    let gate = Arc::new(Barrier::new(2));
    let worker_gate = Arc::clone(&gate);
    let (done, finished) = mpsc::channel();
    let request = vec![(Asset::CoCo3, PathBuf::from("coco3.glb"))];
    let on_decoded = move || done.send(()).unwrap();
    let mut models = SceneModels::spawn_with(request, on_decoded, move |path| {
        worker_gate.wait();
        named(path)
    });
    let mut uploads = 0;
    let mut upload = |loaded: &[LoadedModel]| {
        uploads += 1;
        names(loaded)
    };
    assert_eq!(models.poll(&mut upload), Stage::Placeholder);
    gate.wait();
    finished.recv().unwrap();
    assert!(matches!(models.poll(&mut upload), Stage::Ready { .. }));
    assert_eq!(uploads, 1);
}

#[test]
fn the_first_poll_after_decoding_uploads_once_in_request_order() {
    let mut models = decoded(named);
    let mut uploads = 0;
    let mut upload = |loaded: &[LoadedModel]| {
        uploads += 1;
        // The pixels are still there for the upload.
        assert!(
            loaded
                .iter()
                .all(|m| m.model.images[0].levels == [vec![1, 2, 3, 4]])
        );
        names(loaded)
    };
    let Stage::Ready { models: ready, gpu } = models.poll(&mut upload) else {
        panic!("not ready");
    };
    assert_eq!(gpu, &["coco3.glb", "cm8.glb"]);
    let assets: Vec<Asset> = ready.iter().map(|m| m.asset).collect();
    assert_eq!(assets, [Asset::CoCo3, Asset::CM8]);
    assert!(ready.iter().all(|m| m.model.images[0].levels.is_empty()));
    assert!(matches!(models.poll(&mut upload), Stage::Ready { .. }));
    assert_eq!(uploads, 1);
}

#[test]
fn the_first_failure_in_request_order_is_reported_without_upload() {
    let mut models = decoded(|path| match path.to_str() {
        Some("coco3.glb") => Err(LoadError::Truncated),
        _ => Err(LoadError::External),
    });
    let expected = SceneLoadError::Model {
        asset: Asset::CoCo3,
        path: PathBuf::from("coco3.glb"),
        error: LoadError::Truncated,
    };
    assert_eq!(
        models.poll(|_| panic!("uploaded")),
        Stage::Failed(&expected)
    );
    assert_eq!(
        models.poll(|_| panic!("uploaded")),
        Stage::Failed(&expected)
    );
}

#[test]
fn a_later_panicking_decoder_does_not_hide_an_earlier_models_error() {
    let mut models = decoded(|path| match path.to_str() {
        Some("coco3.glb") => Err(LoadError::Truncated),
        _ => panic!("decoder bug"),
    });
    let expected = SceneLoadError::Model {
        asset: Asset::CoCo3,
        path: PathBuf::from("coco3.glb"),
        error: LoadError::Truncated,
    };
    assert_eq!(
        models.poll(|_| panic!("uploaded")),
        Stage::Failed(&expected)
    );
}

#[test]
fn a_panicking_decoder_fails_the_load_and_still_wakes_the_painter() {
    let (done, finished) = mpsc::channel();
    let on_decoded = move || done.send(()).unwrap();
    let mut models =
        SceneModels::<()>::spawn_with(requests(), on_decoded, |_| panic!("decoder bug"));
    finished.recv().unwrap();
    assert_eq!(models.poll(|_| ()), Stage::Failed(&SceneLoadError::Worker));
}

#[test]
fn a_model_path_is_its_file_in_its_asset_directory() {
    let path = model_path(Path::new("/assets/3d"), Asset::CoCo3);
    assert_eq!(
        path,
        Path::new("/assets/3d/trs80-coco3/trs80_coco3_keys.glb")
    );
}

#[test]
fn load_errors_name_the_asset_and_file() {
    let error = SceneLoadError::Model {
        asset: Asset::CM8,
        path: PathBuf::from("/a/tandy-cm8/tandy_cm8.glb"),
        error: LoadError::Index(9),
    };
    assert_eq!(
        error.to_string(),
        "3D model tandy-cm8 (/a/tandy-cm8/tandy_cm8.glb): vertex index 9 is out of range"
    );
    assert_eq!(
        SceneLoadError::Worker.to_string(),
        "the 3D model loader stopped unexpectedly"
    );
}

#[test]
fn spawn_decodes_the_real_files() {
    let dir = crate::machine_def::tests::TempDir::new("model-loader-spawn");
    let path = dir.path().join("broken.glb");
    std::fs::write(&path, b"not gltf").unwrap();
    let (done, finished) = mpsc::channel();
    let mut models: SceneModels<()> =
        SceneModels::spawn(vec![(Asset::CCR81, path.clone())], move || {
            done.send(()).unwrap()
        });
    finished.recv().unwrap();
    let Stage::Failed(SceneLoadError::Model {
        asset,
        path: failed,
        error,
    }) = models.poll(|_| ())
    else {
        panic!("not failed");
    };
    assert_eq!((*asset, failed), (Asset::CCR81, &path));
    assert!(matches!(error, LoadError::Gltf(_)), "{error:?}");
}

#[test]
fn a_worker_gone_without_a_result_fails_the_load() {
    let (sender, receiver) = mpsc::channel();
    drop(sender);
    let mut models = SceneModels::<()> {
        state: State::Decoding(receiver),
    };
    assert_eq!(models.poll(|_| ()), Stage::Failed(&SceneLoadError::Worker));
}
