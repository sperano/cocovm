//! One 3D window's GPU side, kept in egui_wgpu's `callback_resources`:
//! its models from the decode to the GPU, its offscreen target, the bind
//! group of the emulated frame, its CRT surfaces, its room's uniforms,
//! the part it highlights, the keys it draws down, its power switch, its
//! slot cartridge and its FD-502 drives' doors and LEDs. Every paint runs
//! the CRT passes, renders the room and the scene into the target
//! ([`WindowScene::prepare`]) and composites it into egui's pass
//! ([`WindowScene::paint`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::wgpu;

use super::camera::Camera;
use super::cartridge::Pose;
use super::crt::CrtParams;
use super::crt_targets::CrtTargets;
use super::drives::DrivePose;
use super::gpu_scene::GpuScene;
use super::keys::KeyMatrix;
use super::layout::LayoutError;
use super::model_loader::{SceneModels, Stage};
use super::orbit::{Orbit, SceneGeometry};
use super::pick::Part;
use super::pipelines::Pipelines;
use super::room::{RoomBinding, RoomUniforms};
use super::screen::{ScreenBinding, ScreenFrame};
use super::target::Target;
use super::{DEFAULT_ROOM_STYLE, RoomStyle, SceneSpec};

/// The target's background, which the room covers wherever it draws
/// (linear RGB).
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

/// The geometry a window's renderer publishes on every prepare, for the
/// UI's double-click test (`orbit.rs`) and its picking (`pick.rs`):
/// empty while the models load.
pub type SharedGeometry = Arc<Mutex<SceneGeometry>>;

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
    /// The emulated frame, which the CRT's phosphor pass reads.
    screen: ScreenBinding,
    /// Created by the first [`Self::prepare`] that draws.
    crt: Option<CrtTargets>,
    crt_params: CrtParams,
    /// Created by the first [`Self::prepare`] that draws.
    room: Option<RoomBinding>,
    room_style: RoomStyle,
    orbit: Orbit,
    /// The part the next [`Self::prepare`] highlights…
    highlight: Option<Part>,
    /// …and the one the scene's node buffer highlights now.
    highlighted: Option<Part>,
    /// The keys the next [`Self::prepare`] draws down…
    keys: KeyMatrix,
    /// …and those the scene's node buffer draws down now.
    keys_drawn: KeyMatrix,
    /// Whether the next [`Self::prepare`] draws the power switch on…
    power: bool,
    /// …and whether the scene's node buffer draws it on now (the asset
    /// models it off).
    power_drawn: bool,
    /// Where the next [`Self::prepare`] draws the slot cartridge…
    cartridge: Pose,
    /// …and where the scene's node buffer draws it now (uploaded seated).
    cartridge_drawn: Pose,
    /// How the next [`Self::prepare`] draws the FD-502's drives…
    drives: DrivePose,
    /// …and how the scene's node buffer draws them now (uploaded shut and
    /// dark).
    drives_drawn: DrivePose,
    status: SharedStatus,
    on_status_change: OnStatusChange,
    geometry: SharedGeometry,
}

impl WindowScene {
    pub fn new(
        spec: SceneSpec,
        models: SceneModels<Uploaded>,
        status: SharedStatus,
        on_status_change: OnStatusChange,
        geometry: SharedGeometry,
    ) -> Self {
        WindowScene {
            spec,
            models: Mutex::new(models),
            target: None,
            screen: ScreenBinding::default(),
            crt: None,
            crt_params: CrtParams::default(),
            room: None,
            room_style: DEFAULT_ROOM_STYLE,
            orbit: Orbit::default(),
            highlight: None,
            highlighted: None,
            keys: KeyMatrix::default(),
            keys_drawn: KeyMatrix::default(),
            power: false,
            power_drawn: false,
            cartridge: Pose::SEATED,
            cartridge_drawn: Pose::SEATED,
            drives: DrivePose::default(),
            drives_drawn: DrivePose::default(),
            status,
            on_status_change,
            geometry,
        }
    }

    /// The room the next [`Self::prepare`] draws.
    pub fn set_room_style(&mut self, style: RoomStyle) {
        self.room_style = style;
    }

    /// How strong the CRT effects of the next [`Self::prepare`] are.
    pub fn set_crt_params(&mut self, params: CrtParams) {
        self.crt_params = params;
    }

    /// Where the camera of the next [`Self::prepare`] is.
    pub fn set_orbit(&mut self, orbit: Orbit) {
        self.orbit = orbit;
    }

    /// The part the next [`Self::prepare`] highlights; `None` for none.
    pub fn set_highlight(&mut self, part: Option<Part>) {
        self.highlight = part;
    }

    /// The keys the next [`Self::prepare`] draws down.
    pub fn set_keys(&mut self, keys: KeyMatrix) {
        self.keys = keys;
    }

    /// Whether the next [`Self::prepare`] draws the power switch on.
    pub fn set_power(&mut self, on: bool) {
        self.power = on;
    }

    /// Where the next [`Self::prepare`] draws the slot cartridge.
    pub fn set_cartridge(&mut self, pose: Pose) {
        self.cartridge = pose;
    }

    /// How the next [`Self::prepare`] draws the FD-502's drives.
    pub fn set_drives(&mut self, pose: DrivePose) {
        self.drives = pose;
    }

    /// Renders the room and the scene into the target, sized `size` pixels (recreated
    /// when that changes; nothing is drawn while either side is 0). The
    /// first call after decoding finishes uploads the models. The display
    /// glass shows `screen` through the CRT passes, fading to black
    /// without one (no frame uploaded yet). A powered-off machine still
    /// passes its last frame, so the glass keeps it.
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
        let frame = self.screen.update(device, pipelines, screen);
        let crt = self
            .crt
            .get_or_insert_with(|| CrtTargets::new(device, pipelines));
        crt.run(queue, encoder, pipelines, frame, self.crt_params);
        crt.set_filter(screen.map(|screen| screen.mag));
        crt.set_face(queue, self.crt_params, screen.map(ScreenFrame::scanlines));
        let scene = poll_models(
            &self.spec,
            &mut self.models,
            &self.status,
            &self.on_status_change,
            device,
            queue,
            pipelines,
        );
        let target = self.target.as_ref().expect("created above");
        let aspect = target.aspect();
        // Without models the room still shows, around an empty scene.
        let geometry = scene.map(GpuScene::geometry).unwrap_or_default();
        let camera = self.orbit.camera(&geometry, aspect);
        *self.geometry.lock().unwrap_or_else(PoisonError::into_inner) = geometry;
        let room = self
            .room
            .get_or_insert_with(|| RoomBinding::new(device, &pipelines.room));
        room.update(queue, &RoomUniforms::new(self.room_style, &camera, aspect));
        let crt = self.crt.as_mut().expect("created above");
        if let Some(scene) = scene {
            scene.update(queue, &camera, aspect);
            if self.highlighted != self.highlight {
                scene.set_highlight(queue, self.highlighted, self.highlight);
                self.highlighted = self.highlight;
            }
            if self.keys_drawn != self.keys {
                scene.set_keys(queue, self.keys_drawn, self.keys);
                self.keys_drawn = self.keys;
            }
            if self.power_drawn != self.power {
                scene.set_power(queue, self.power);
                self.power_drawn = self.power;
            }
            if self.cartridge_drawn != self.cartridge {
                scene.set_cartridge(queue, self.cartridge);
                self.cartridge_drawn = self.cartridge;
            }
            if self.drives_drawn != self.drives {
                scene.set_drives(queue, self.drives_drawn, self.drives);
                self.drives_drawn = self.drives;
            }
        }
        place_glow(crt, queue, scene, &camera, aspect, self.crt_params);
        let mut pass = target.begin(encoder, CLEAR_COLOR);
        room.draw(&mut pass, &pipelines.room);
        if let Some(scene) = scene {
            scene.draw(&mut pass, pipelines, crt.glass());
        }
        crt.draw_quad(&mut pass, pipelines);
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
    pub fn crt(&self) -> Option<&CrtTargets> {
        self.crt.as_ref()
    }

    /// Where [`Self::prepare`] publishes the scene's geometry.
    #[cfg(test)]
    pub fn geometry(&self) -> &SharedGeometry {
        &self.geometry
    }

    #[cfg(test)]
    pub fn crt_params(&self) -> CrtParams {
        self.crt_params
    }

    #[cfg(test)]
    pub fn orbit(&self) -> Orbit {
        self.orbit
    }

    /// The keys the next [`Self::prepare`] draws down.
    #[cfg(test)]
    pub fn keys(&self) -> KeyMatrix {
        self.keys
    }

    /// The keys the scene's node buffer draws down.
    #[cfg(test)]
    pub fn keys_drawn(&self) -> KeyMatrix {
        self.keys_drawn
    }

    /// Whether the next [`Self::prepare`] draws the power switch on.
    #[cfg(test)]
    pub fn power(&self) -> bool {
        self.power
    }

    /// Whether the scene's node buffer draws the power switch on.
    #[cfg(test)]
    pub fn power_drawn(&self) -> bool {
        self.power_drawn
    }

    /// Where the next [`Self::prepare`] draws the slot cartridge.
    #[cfg(test)]
    pub fn cartridge(&self) -> Pose {
        self.cartridge
    }

    /// Where the scene's node buffer draws the slot cartridge.
    #[cfg(test)]
    pub fn cartridge_drawn(&self) -> Pose {
        self.cartridge_drawn
    }

    /// How the next [`Self::prepare`] draws the drives.
    #[cfg(test)]
    pub fn drives(&self) -> DrivePose {
        self.drives
    }

    /// How the scene's node buffer draws the drives.
    #[cfg(test)]
    pub fn drives_drawn(&self) -> DrivePose {
        self.drives_drawn
    }

    /// The part the scene's node buffer highlights.
    #[cfg(test)]
    pub fn highlighted(&self) -> Option<Part> {
        self.highlighted
    }

    /// Each node slot's world transform on the GPU; `None` until a
    /// [`Self::prepare`] uploaded the scene.
    #[cfg(test)]
    pub fn node_transforms(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Vec<glam::Mat4>> {
        self.read_scene(|scene| scene.transforms(device, queue))
    }

    /// Each node slot's highlight bytes on the GPU; `None` until a
    /// [`Self::prepare`] uploaded the scene.
    #[cfg(test)]
    pub fn node_highlights(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Vec<[u8; 16]>> {
        self.read_scene(|scene| scene.highlights(device, queue))
    }

    /// Each node slot's emissive bytes on the GPU; `None` until a
    /// [`Self::prepare`] uploaded the scene.
    #[cfg(test)]
    pub fn node_emissives(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Vec<[u8; 16]>> {
        self.read_scene(|scene| scene.emissives(device, queue))
    }

    /// What `read` reads off the uploaded scene; `None` until a
    /// [`Self::prepare`] uploaded it.
    #[cfg(test)]
    fn read_scene<T>(&mut self, read: impl FnOnce(&GpuScene) -> T) -> Option<T> {
        let models = self
            .models
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        match models.poll(|_| panic!("read back before a prepare uploaded the scene")) {
            Stage::Ready { gpu: Ok(scene), .. } => Some(read(scene)),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn room_style(&self) -> RoomStyle {
        self.room_style
    }

    /// The room uniforms the last [`Self::prepare`] wrote to the GPU.
    #[cfg(test)]
    pub fn room_uniforms(&self) -> Option<&RoomUniforms> {
        self.room.as_ref().and_then(RoomBinding::written)
    }

    #[cfg(test)]
    pub fn has_room(&self) -> bool {
        self.room.is_some()
    }

    #[cfg(test)]
    pub fn target_size(&self) -> Option<[u32; 2]> {
        self.target.as_ref().map(|target| target.size)
    }
}

/// The window's scene once `models` are decoded and uploaded (laid out
/// as `spec`), uploading them on the first call after; writes the status
/// it leaves the scene in to `status`, calling `on_change` when it moves.
fn poll_models<'w>(
    spec: &SceneSpec,
    models: &'w mut Mutex<SceneModels<Uploaded>>,
    status: &SharedStatus,
    on_change: &OnStatusChange,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipelines: &Pipelines,
) -> Option<&'w GpuScene> {
    let models = models.get_mut().unwrap_or_else(PoisonError::into_inner);
    let stage = models.poll(|loaded| GpuScene::upload(device, queue, pipelines, spec, loaded));
    let (new_status, scene) = match stage {
        Stage::Placeholder => (Status::Loading, None),
        Stage::Ready { gpu: Ok(scene), .. } => (Status::Ready, Some(scene)),
        Stage::Ready {
            gpu: Err(error), ..
        } => (Status::Failed(error.to_string()), None),
        Stage::Failed(error) => (Status::Failed(error.to_string()), None),
    };
    if set_status(status, new_status) {
        on_change();
    }
    scene
}

/// Places the glow quad over `scene`'s glass for `camera`, or none while
/// the scene is not ready, has no glass or the glow is off.
fn place_glow(
    crt: &mut CrtTargets,
    queue: &wgpu::Queue,
    scene: Option<&GpuScene>,
    camera: &Camera,
    aspect: f32,
    params: CrtParams,
) {
    let quad = scene.and_then(|scene| scene.glow_quad.as_ref());
    let placed = quad
        .zip(params.glow_strength())
        .map(|(quad, strength)| (quad, camera.view_proj(aspect), strength));
    crt.set_quad(queue, placed);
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

#[cfg(test)]
#[path = "window_highlight_test.rs"]
mod highlight_tests;
