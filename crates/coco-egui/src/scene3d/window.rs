//! One 3D window's GPU side, kept in egui_wgpu's `callback_resources`:
//! its models from the decode to the GPU, its offscreen target and the
//! bind group of its display glass. Every
//! paint renders the scene into the target ([`WindowScene::prepare`]) and
//! composites it into egui's pass ([`WindowScene::paint`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::wgpu;

use super::SceneSpec;
use super::gpu_scene::GpuScene;
use super::layout::LayoutError;
use super::model_loader::{SceneModels, Stage};
use super::pipelines::Pipelines;
use super::screen::{ScreenBinding, ScreenFrame};
use super::target::Target;

/// The target's background until the room is drawn: near black, so the
/// lit models stand out (linear RGB).
pub const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.004,
    g: 0.004,
    b: 0.006,
    a: 1.0,
};

/// Where a window's scene is, for the UI to show over it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    /// Why nothing is drawn.
    Failed(String),
}

/// The status a window's renderer writes and its UI reads.
pub type SharedStatus = Arc<Mutex<Status>>;

/// Run when the renderer changes the status. The UI drew this frame's
/// text before the paint callback ran, so it needs another frame to show
/// the new status (the VM window's `request_repaint_of`).
pub type OnStatusChange = Box<dyn Fn() + Send + Sync>;

/// What the upload makes of a scene's decoded models.
pub type Uploaded = Result<GpuScene, LayoutError>;

/// Everything of the 3D view in `callback_resources`: the shared pipelines
/// and the open windows by key. egui_wgpu has one renderer, hence one map,
/// for every viewport, so each window has its own key.
pub struct Scene3DResources {
    pub pipelines: Pipelines,
    pub windows: HashMap<u64, WindowScene>,
}

pub struct WindowScene {
    spec: SceneSpec,
    /// In a mutex only so the map is `Sync`, as `callback_resources`
    /// requires; [`Self::prepare`] has it exclusively and never locks.
    models: Mutex<SceneModels<Uploaded>>,
    target: Option<Target>,
    screen: ScreenBinding,
    status: SharedStatus,
    on_status_change: OnStatusChange,
}

impl WindowScene {
    pub fn new(
        spec: SceneSpec,
        models: SceneModels<Uploaded>,
        status: SharedStatus,
        on_status_change: OnStatusChange,
    ) -> Self {
        WindowScene {
            spec,
            models: Mutex::new(models),
            target: None,
            screen: ScreenBinding::default(),
            status,
            on_status_change,
        }
    }

    /// Renders the scene into the target, sized `size` pixels (recreated
    /// when that changes; nothing is drawn while either side is 0). The
    /// first call after decoding finishes uploads the models. The display
    /// glass shows `screen`, or is black without one (no frame uploaded
    /// yet).
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &Pipelines,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        screen: Option<&ScreenFrame>,
    ) {
        if size.contains(&0) {
            self.target = None;
            return;
        }
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            self.target = Some(Target::new(device, pipelines, size));
        }
        let target = self.target.as_ref().expect("created above");
        let screen = self.screen.update(device, pipelines, screen);
        let spec = &self.spec;
        let models = self
            .models
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let stage = models.poll(|loaded| GpuScene::upload(device, queue, pipelines, spec, loaded));
        let (status, scene) = match stage {
            Stage::Placeholder => (Status::Loading, None),
            Stage::Ready { gpu: Ok(scene), .. } => (Status::Ready, Some(scene)),
            Stage::Ready {
                gpu: Err(error), ..
            } => (Status::Failed(error.to_string()), None),
            Stage::Failed(error) => (Status::Failed(error.to_string()), None),
        };
        if set_status(&self.status, status) {
            (self.on_status_change)();
        }
        if let Some(scene) = scene {
            scene.update(queue, target.aspect());
        }
        let mut pass = target.begin(encoder, CLEAR_COLOR);
        if let Some(scene) = scene {
            scene.draw(&mut pass, pipelines, screen);
        }
    }

    /// Copies the target into egui's pass, over the callback's viewport.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'static>, pipelines: &Pipelines) {
        let Some(target) = &self.target else { return };
        pass.set_pipeline(&pipelines.composite);
        pass.set_bind_group(0, &target.composite, &[]);
        pass.draw(0..3, 0..1);
    }

    #[cfg(test)]
    pub fn screen(&self) -> &ScreenBinding {
        &self.screen
    }

    #[cfg(test)]
    pub fn target_size(&self) -> Option<[u32; 2]> {
        self.target.as_ref().map(|target| target.size)
    }
}

/// Stores `status`; whether it differs from the one it replaced.
fn set_status(shared: &SharedStatus, status: Status) -> bool {
    let mut current = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let changed = *current != status;
    if changed {
        *current = status;
    }
    changed
}

#[cfg(test)]
#[path = "window_test.rs"]
mod tests;
