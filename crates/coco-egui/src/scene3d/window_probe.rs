//! What a [`WindowScene`] holds and what its scene's node buffer has on
//! the GPU, for the tests.

use std::sync::PoisonError;

use eframe::wgpu;

use super::*;

impl WindowScene {
    pub fn screen(&self) -> &ScreenBinding {
        &self.screen
    }

    pub fn crt(&self) -> Option<&CrtTargets> {
        self.crt.as_ref()
    }

    /// Where [`Self::prepare`] publishes the scene's geometry.
    pub fn geometry(&self) -> &SharedGeometry {
        &self.geometry
    }

    pub fn crt_params(&self) -> CrtParams {
        self.crt_params
    }

    pub fn orbit(&self) -> Orbit {
        self.orbit
    }

    /// The keys the next [`Self::prepare`] draws down.
    pub fn keys(&self) -> KeyMatrix {
        self.keys
    }

    /// The keys the scene's node buffer draws down.
    pub fn keys_drawn(&self) -> KeyMatrix {
        self.keys_drawn
    }

    /// Whether the next [`Self::prepare`] draws the power switch on.
    pub fn power(&self) -> bool {
        self.power
    }

    /// Whether the scene's node buffer draws the power switch on.
    pub fn power_drawn(&self) -> bool {
        self.power_drawn
    }

    /// Where the next [`Self::prepare`] draws the slot cartridge.
    pub fn cartridge(&self) -> Pose {
        self.cartridge
    }

    /// Where the scene's node buffer draws the slot cartridge.
    pub fn cartridge_drawn(&self) -> Pose {
        self.cartridge_drawn
    }

    /// How the next [`Self::prepare`] draws the drives.
    pub fn drives(&self) -> DrivePose {
        self.drives
    }

    /// How the scene's node buffer draws the drives.
    pub fn drives_drawn(&self) -> DrivePose {
        self.drives_drawn
    }

    /// The part the scene's node buffer highlights.
    pub fn highlighted(&self) -> Option<Part> {
        self.highlighted
    }

    /// Each node slot's world transform on the GPU; `None` until a
    /// [`Self::prepare`] uploaded the scene.
    pub fn node_transforms(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Vec<glam::Mat4>> {
        self.read_scene(|scene| scene.transforms(device, queue))
    }

    /// Each node slot's highlight bytes on the GPU; `None` until a
    /// [`Self::prepare`] uploaded the scene.
    pub fn node_highlights(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Vec<[u8; 16]>> {
        self.read_scene(|scene| scene.highlights(device, queue))
    }

    /// Each node slot's emissive bytes on the GPU; `None` until a
    /// [`Self::prepare`] uploaded the scene.
    pub fn node_emissives(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Vec<[u8; 16]>> {
        self.read_scene(|scene| scene.emissives(device, queue))
    }

    /// What `read` reads off the uploaded scene; `None` until a
    /// [`Self::prepare`] uploaded it.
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

    pub fn room_style(&self) -> RoomStyle {
        self.room_style
    }

    /// The room uniforms the last [`Self::prepare`] wrote to the GPU.
    pub fn room_uniforms(&self) -> Option<&RoomUniforms> {
        self.room.as_ref().and_then(RoomBinding::written)
    }

    pub fn has_room(&self) -> bool {
        self.room.is_some()
    }

    pub fn target_size(&self) -> Option<[u32; 2]> {
        self.target.as_ref().map(|target| target.size)
    }

    /// How the next [`Self::prepare`] draws the recorder's transport.
    pub fn transport(&self) -> TransportPose {
        self.transport
    }

    /// How the scene's node buffer draws the recorder's transport.
    pub fn transport_drawn(&self) -> TransportPose {
        self.transport_drawn
    }

    /// What the joystick ports the next [`Self::prepare`] poses the
    /// joysticks for read.
    pub fn joysticks(&self) -> JoystickStates {
        self.joysticks
    }

    /// What the joystick ports the scene's node buffer poses the
    /// joysticks for read.
    pub fn joysticks_drawn(&self) -> JoystickStates {
        self.joysticks_drawn
    }
}
