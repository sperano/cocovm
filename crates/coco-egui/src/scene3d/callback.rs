//! The 3D view's hookup to egui_wgpu. [`GpuHost::install`] puts the shared
//! pipelines into the renderer's `callback_resources` when the app starts;
//! [`GpuHost::open`] adds a window's scene there under a key of its own,
//! and the returned [`WindowGuard`] removes it when dropped (the window
//! closes or leaves 3D). Each frame, the window looks its display's frame
//! up in the renderer ([`WindowGuard::screen_frame`]) and adds a
//! [`SceneCallback`]: `prepare` renders into the window's offscreen
//! target, `paint` composites it.
//!
//! In eframe 0.37 every native viewport paints with the same wgpu device,
//! queue and `egui_wgpu::Renderer` (`egui_wgpu::winit::Painter` keeps one
//! `RenderState` and a surface per viewport), so `callback_resources` is
//! one map for all VM windows; only the surfaces are per viewport.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use eframe::egui;
use eframe::egui::mutex::RwLock;
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu;

use super::cartridge::Pose;
use super::crt::CrtParams;
use super::drives::DrivePose;
use super::joystick::JoystickStates;
use super::keys::KeyMatrix;
use super::model_loader::SceneModels;
use super::orbit::Orbit;
use super::pick::Part;
use super::pipelines::{Pipelines, supported_samples};
use super::screen::ScreenFrame;
use super::transport::TransportPose;
use super::window::{
    OnStatusChange, Scene3DResources, SharedGeometry, SharedStatus, Uploaded, WindowScene,
};
use super::{RoomStyle, SceneSpec};

/// The key of the next window to open.
static NEXT_WINDOW: AtomicU64 = AtomicU64::new(0);

/// The app's egui_wgpu renderer, once the 3D pipelines are installed in it.
#[derive(Clone)]
pub struct GpuHost {
    renderer: Arc<RwLock<egui_wgpu::Renderer>>,
}

impl GpuHost {
    /// Builds the shared pipelines for `render_state`'s device and target,
    /// with egui's pass at `egui_samples` (`NativeOptions::multisampling`).
    pub fn install(render_state: &egui_wgpu::RenderState, egui_samples: u32) -> Self {
        let pipelines = Pipelines::new(
            &render_state.device,
            &render_state.queue,
            render_state.target_format,
            egui_samples,
            supported_samples(&render_state.adapter),
        );
        Self::with_pipelines(render_state.renderer.clone(), pipelines)
    }

    /// Installs `pipelines` into `renderer`.
    pub fn with_pipelines(
        renderer: Arc<RwLock<egui_wgpu::Renderer>>,
        pipelines: Pipelines,
    ) -> Self {
        renderer
            .write()
            .callback_resources
            .insert(Scene3DResources {
                pipelines,
                windows: Default::default(),
            });
        GpuHost { renderer }
    }

    /// Adds a window drawing `spec` once `models` are decoded; the
    /// renderer writes its progress to `status` and then calls
    /// `on_status_change`, and the scene's extent to `geometry`.
    pub fn open(
        &self,
        spec: SceneSpec,
        models: SceneModels<Uploaded>,
        status: SharedStatus,
        on_status_change: OnStatusChange,
        geometry: SharedGeometry,
    ) -> WindowGuard {
        let key = NEXT_WINDOW.fetch_add(1, Ordering::Relaxed);
        let window = WindowScene::new(spec, models, status, on_status_change, geometry);
        self.with_resources(|resources| resources.windows.insert(key, window));
        WindowGuard {
            key,
            host: self.clone(),
        }
    }

    /// Runs `f` on the 3D resources under the renderer's write lock;
    /// `None` when they are not installed.
    fn with_resources<T>(&self, f: impl FnOnce(&mut Scene3DResources) -> T) -> Option<T> {
        let mut renderer = self.renderer.write();
        renderer
            .callback_resources
            .get_mut::<Scene3DResources>()
            .map(f)
    }

    /// How many windows have resources in the renderer.
    #[cfg(test)]
    pub fn open_windows(&self) -> usize {
        self.with_resources(|resources| resources.windows.len())
            .unwrap_or(0)
    }

    #[cfg(test)]
    pub fn renderer(&self) -> &Arc<RwLock<egui_wgpu::Renderer>> {
        &self.renderer
    }
}

/// A window's entry in `callback_resources`, removed on drop.
pub struct WindowGuard {
    key: u64,
    host: GpuHost,
}

impl WindowGuard {
    /// This frame's paint callback, for a scene filling `rect` as `frame`
    /// sets it.
    pub fn callback(&self, rect: egui::Rect, frame: FrameState) -> SceneCallback {
        SceneCallback {
            key: self.key,
            rect,
            frame,
        }
    }

    /// The renderer's upload of egui texture `id`, its `uv` part on the
    /// glass. Locks the renderer for reading: call it in the UI pass,
    /// never from a callback.
    pub fn screen_frame(&self, id: egui::TextureId, uv: egui::Rect) -> Option<ScreenFrame> {
        ScreenFrame::lookup(&self.host.renderer.read(), id, uv)
    }

    #[cfg(test)]
    pub fn key(&self) -> u64 {
        self.key
    }
}

impl Drop for WindowGuard {
    fn drop(&mut self) {
        self.host
            .with_resources(|resources| resources.windows.remove(&self.key));
    }
}

/// What the UI sets for one frame of a window's scene.
pub struct FrameState {
    pub room: RoomStyle,
    pub orbit: Orbit,
    pub crt: CrtParams,
    /// The display's picture; black for `None`.
    pub screen: Option<ScreenFrame>,
    /// The part under the pointer, or held down.
    pub highlight: Option<Part>,
    /// The keys the emulated matrix holds down, drawn down.
    pub keys: KeyMatrix,
    /// Whether the machine is on, its power switch drawn on.
    pub power: bool,
    /// Where the ROM pak in the computer's slot is drawn.
    pub cartridge: Pose,
    /// How the FD-502's doors and LEDs are drawn.
    pub drives: DrivePose,
    /// How the CCR-81's transport is posed.
    pub transport: TransportPose,
    /// What the joystick ports read, the joysticks posed after them.
    pub joysticks: JoystickStates,
}

impl Default for FrameState {
    fn default() -> Self {
        FrameState {
            room: super::DEFAULT_ROOM_STYLE,
            orbit: Orbit::default(),
            crt: CrtParams::default(),
            screen: None,
            highlight: None,
            keys: KeyMatrix::default(),
            power: false,
            cartridge: Pose::SEATED,
            drives: DrivePose::default(),
            transport: TransportPose::REST,
            joysticks: JoystickStates::CENTERED,
        }
    }
}

/// One frame of one window's scene.
pub struct SceneCallback {
    key: u64,
    rect: egui::Rect,
    frame: FrameState,
}

impl SceneCallback {
    /// The size in pixels of the viewport egui_wgpu paints the callback
    /// in: `rect` rounded and clamped to the screen as egui does it.
    pub fn size(&self, screen: &ScreenDescriptor) -> [u32; 2] {
        let viewport = egui::epaint::ViewportInPixels::from_points(
            &self.rect,
            screen.pixels_per_point,
            screen.size_in_pixels,
        );
        let side = |px: i32| u32::try_from(px).unwrap_or(0);
        [side(viewport.width_px), side(viewport.height_px)]
    }
}

impl CallbackTrait for SceneCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen_descriptor: &ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(resources) = callback_resources.get_mut::<Scene3DResources>() else {
            return Vec::new();
        };
        let Scene3DResources { pipelines, windows } = resources;
        if let Some(window) = windows.get_mut(&self.key) {
            let size = self.size(screen_descriptor);
            let frame = &self.frame;
            let screen = frame.screen.as_ref();
            window.set_room_style(frame.room);
            window.set_orbit(frame.orbit);
            window.set_crt_params(frame.crt);
            window.set_highlight(frame.highlight);
            window.set_keys(frame.keys);
            window.set_power(frame.power);
            window.set_cartridge(frame.cartridge);
            window.set_drives(frame.drives);
            window.set_transport(frame.transport);
            window.set_joysticks(frame.joysticks);
            window.prepare(device, queue, pipelines, egui_encoder, size, screen);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(resources) = callback_resources.get::<Scene3DResources>() else {
            return;
        };
        if let Some(window) = resources.windows.get(&self.key) {
            window.paint(render_pass, &resources.pipelines);
        }
    }
}

#[cfg(test)]
#[path = "callback_test.rs"]
mod tests;
