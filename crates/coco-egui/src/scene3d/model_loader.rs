//! Loads a scene's models off the UI thread. [`SceneModels::spawn`] decodes
//! every GLB on a worker thread (one per model); the paint callback then
//! calls [`SceneModels::poll`] on each paint. Until decoding finishes it
//! gets [`Stage::Placeholder`] and draws the placeholder; the first poll
//! after that uploads the models to the GPU, once, and every later one gets
//! [`Stage::Ready`].

use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use super::Asset;
use super::gltf_decode::{self, LoadError};
use super::model::Model;

/// The worker thread's name, as debuggers and panic messages show it.
const WORKER_NAME: &str = "scene3d-models";

/// One decoded model of the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedModel {
    pub asset: Asset,
    pub model: Model,
}

/// Why the scene's models did not load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneLoadError {
    /// A model failed to decode; the first one in request order.
    Model {
        asset: Asset,
        path: PathBuf,
        error: LoadError,
    },
    /// The worker thread could not start, or a decoder panicked.
    Worker,
}

impl fmt::Display for SceneLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SceneLoadError::Model { asset, path, error } => {
                write!(f, "3D model {} ({}): {error}", asset.id(), path.display())
            }
            SceneLoadError::Worker => f.write_str("the 3D model loader stopped unexpectedly"),
        }
    }
}

impl std::error::Error for SceneLoadError {}

/// The model file of `asset` under the 3D asset directory `root`.
pub fn model_path(root: &Path, asset: Asset) -> PathBuf {
    root.join(asset.id()).join(asset.model_file())
}

/// What the paint callback draws this frame.
#[derive(Debug, PartialEq)]
pub enum Stage<'a, G> {
    /// Still decoding: draw the placeholder.
    Placeholder,
    /// Decoded and uploaded: `models` in request order (CPU side, image
    /// pixels released) and what the upload made of them.
    Ready {
        models: &'a [LoadedModel],
        gpu: &'a G,
    },
    Failed(&'a SceneLoadError),
}

type Decoded = Result<Vec<LoadedModel>, SceneLoadError>;

enum State<G> {
    Decoding(Receiver<Decoded>),
    Ready(Vec<LoadedModel>, G),
    Failed(SceneLoadError),
}

/// A scene's models, from the decode on the worker thread to the GPU. `G`
/// is what the upload makes (`gpu_model::GpuModel`s in the renderer).
pub struct SceneModels<G> {
    state: State<G>,
}

impl<G> SceneModels<G> {
    /// Starts decoding `requests` (each asset and its GLB) on a worker
    /// thread. `on_decoded` runs on that thread once it is done, success or
    /// not; the renderer passes `Context::request_repaint` so the upload
    /// happens on the next paint instead of waiting for input.
    pub fn spawn(
        requests: Vec<(Asset, PathBuf)>,
        on_decoded: impl FnOnce() + Send + 'static,
    ) -> Self {
        Self::spawn_with(requests, on_decoded, gltf_decode::load)
    }

    /// [`Self::spawn`] with the decoder as a parameter.
    fn spawn_with(
        requests: Vec<(Asset, PathBuf)>,
        on_decoded: impl FnOnce() + Send + 'static,
        decode: impl Fn(&Path) -> Result<Model, LoadError> + Sync + Send + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name(WORKER_NAME.to_string())
            .spawn(move || {
                let decoded =
                    panic::catch_unwind(AssertUnwindSafe(|| decode_all(&requests, &decode)));
                // A send fails only once the window, and its receiver, is
                // gone; nobody is left to tell.
                let _ = sender.send(decoded.unwrap_or(Err(SceneLoadError::Worker)));
                on_decoded();
            });
        let state = match worker {
            Ok(_) => State::Decoding(receiver),
            Err(_) => State::Failed(SceneLoadError::Worker),
        };
        SceneModels { state }
    }

    /// The stage to draw. The first call after decoding finishes runs
    /// `upload` on the models, then releases their image pixels.
    pub fn poll(&mut self, upload: impl FnOnce(&[LoadedModel]) -> G) -> Stage<'_, G> {
        if let State::Decoding(receiver) = &self.state {
            match receiver.try_recv() {
                Err(TryRecvError::Empty) => return Stage::Placeholder,
                Err(TryRecvError::Disconnected) => {
                    self.state = State::Failed(SceneLoadError::Worker);
                }
                Ok(Err(error)) => self.state = State::Failed(error),
                Ok(Ok(mut models)) => {
                    let gpu = upload(&models);
                    for loaded in &mut models {
                        loaded.model.release_pixels();
                    }
                    self.state = State::Ready(models, gpu);
                }
            }
        }
        match &self.state {
            State::Decoding(_) => Stage::Placeholder,
            State::Ready(models, gpu) => Stage::Ready { models, gpu },
            State::Failed(error) => Stage::Failed(error),
        }
    }
}

/// Decodes every request, each on its own scoped thread, and returns the
/// models in request order or the first failure in that order.
fn decode_all(
    requests: &[(Asset, PathBuf)],
    decode: &(impl Fn(&Path) -> Result<Model, LoadError> + Sync),
) -> Decoded {
    thread::scope(|scope| {
        let workers: Vec<_> = requests
            .iter()
            .map(|(_, path)| scope.spawn(|| decode(path)))
            .collect();
        requests
            .iter()
            .zip(workers)
            .map(|((asset, path), worker)| {
                let model = worker.join().map_err(|_| SceneLoadError::Worker)?;
                model
                    .map(|model| LoadedModel {
                        asset: *asset,
                        model,
                    })
                    .map_err(|error| SceneLoadError::Model {
                        asset: *asset,
                        path: path.clone(),
                        error,
                    })
            })
            .collect()
    })
}

#[cfg(test)]
#[path = "model_loader_test.rs"]
mod tests;
