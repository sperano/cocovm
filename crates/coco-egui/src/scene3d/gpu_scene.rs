//! A loaded scene on the GPU: each model's buffers and textures, a bind
//! group per material, every mesh node's transform in one uniform buffer
//! read at a dynamic offset, and the draw list (opaque first, blended
//! last). The transforms are written at upload; after, only the hovered
//! part's highlight ([`GpuScene::set_highlight`]) and the transforms of
//! the keys going up or down ([`GpuScene::set_keys`]), the power switch
//! ([`GpuScene::set_power`]), the slot cartridge
//! ([`GpuScene::set_cartridge`]), the FD-502's doors, plus its LEDs'
//! light ([`GpuScene::set_drives`]), the CCR-81's transport
//! ([`GpuScene::set_transport`]) and the joysticks' sticks and buttons
//! ([`GpuScene::set_joysticks`]) change.

use eframe::wgpu;
use std::sync::Arc;

use glam::Vec3;
use wgpu::util::{BufferInitDescriptor, DeviceExt};

use super::cable_scene::CableScene;
use super::camera::Camera;
use super::cartridge::Pose;
use super::cartridge_nodes::CartridgeNodes;
use super::crt::GlowQuad;
use super::drives::{DriveNodes, DrivePose};
use super::gpu_model::GpuModel;
use super::joystick::{JoystickNodes, JoystickStates};
use super::keys::{KeyMatrix, KeyNodes};
use super::layout::{self, DrawNode, LayoutError};
use super::lighting::{
    EMISSIVE_OFFSET, FrameUniforms, HIGHLIGHT_OFFSET, MODEL_OFFSET, MaterialUniforms, NodeUniforms,
    emissive_bytes, highlight_bytes, model_bytes, transform_bytes,
};
use super::model::{AlphaMode, DEFAULT_MATERIAL, Material, Model};
use super::model_loader::LoadedModel;
use super::orbit::SceneGeometry;
use super::pick::{Part, PickScene};
use super::pipelines::{PipelineKey, Pipelines};
use super::switch::SwitchNodes;
use super::transport::TransportPose;
use super::transport_nodes::TransportNodes;
use super::{SCREEN_NODE, SceneSpec};

/// One primitive to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Draw {
    /// The node's slot in the node buffer, in bytes.
    pub node_offset: u32,
    pub model: usize,
    pub mesh: usize,
    pub primitive: usize,
    /// Index into the model's material bind groups; the last one is the
    /// default material.
    pub material: usize,
    /// The display glass: drawn with the CRT phosphor surface in place of
    /// its material.
    pub screen: bool,
    pub key: PipelineKey,
}

pub struct GpuScene {
    models: Vec<GpuModel>,
    /// Per model, a bind group per material, then the default material's.
    materials: Vec<Vec<wgpu::BindGroup>>,
    frame: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    nodes: wgpu::Buffer,
    /// The distance between node slots in `nodes`, in bytes.
    stride: u64,
    /// How many draw nodes have a slot in `nodes`: with none, the buffer
    /// still holds one unused slot (a binding cannot be empty).
    slots: usize,
    nodes_group: wgpu::BindGroup,
    /// The drawn triangles in world space, for the UI's picking.
    pub pick: Arc<PickScene>,
    /// The draw nodes the keyboard's keys move.
    keys: KeyNodes,
    /// The draw nodes the power switch moves.
    switch: SwitchNodes,
    /// The draw nodes of the ROM pak in the computer's slot.
    cartridge: Option<CartridgeNodes>,
    /// The draw nodes of the FD-502 drives' doors and LEDs.
    drives: DriveNodes,
    /// The CCR-81's transport.
    transport: Option<TransportNodes>,
    /// The joysticks' sticks and fire buttons.
    joysticks: JoystickNodes,
    pub draws: Vec<Draw>,
    /// The world-space box around the scene, for the camera framing.
    pub bounds: Option<(Vec3, Vec3)>,
    /// The world-space box around the display glass, for the dolly to it.
    pub screen_bounds: Option<(Vec3, Vec3)>,
    /// Where the tube's glow spills onto the bezel; `None` without glass.
    pub glow_quad: Option<GlowQuad>,
}

impl GpuScene {
    /// Lays out `loaded` (one model per device of `spec`, in its order),
    /// routes the cables between them (`cable_scene.rs`, uploaded as one
    /// more model after the devices') and uploads it. The models' images
    /// must still hold their pixels.
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &Pipelines,
        spec: &SceneSpec,
        loaded: &[LoadedModel],
    ) -> Result<Self, LayoutError> {
        let mut models: Vec<&Model> = loaded.iter().map(|loaded| &loaded.model).collect();
        let mut placed = layout::place(spec, &models)?;
        let cables = CableScene::build(spec, &models, &placed);
        models.push(&cables.model);
        placed.push(layout::Placed::WORLD);
        let mut draw_nodes = layout::draw_nodes(&models, &placed);
        draw_nodes.retain(|draw| !cables.replaces(&models, draw));
        let stride = node_stride(device);
        let mut node_bytes = Vec::new();
        let mut draws = Vec::new();
        for (slot, node) in draw_nodes.iter().enumerate() {
            let offset = slot as u64 * stride;
            node_bytes.resize(offset as usize, 0);
            node_bytes.extend_from_slice(bytemuck::bytes_of(&NodeUniforms::new(node.world)));
            let node_offset = u32::try_from(offset).expect("node buffer fits u32 offsets");
            draws.extend(mesh_draws(models[node.model], node, node_offset));
        }
        // Opaque and masked first, so blended surfaces see their depth.
        draws.sort_by_key(|draw| draw.key.blend);
        if node_bytes.is_empty() {
            node_bytes.resize(size_of::<NodeUniforms>(), 0);
        }
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene3d frame"),
            size: size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let gpu_models: Vec<GpuModel> = models
            .iter()
            .map(|model| GpuModel::upload(device, queue, model))
            .collect();
        let screen_bounds = layout::node_bounds(&models, &draw_nodes, SCREEN_NODE);
        let glow_quad = screen_bounds.map(|glass| glow_quad(&models, &draw_nodes, glass));
        let nodes = nodes_buffer(device, &node_bytes);
        let cartridge = CartridgeNodes::build(spec, &models, &draw_nodes);
        let drives = DriveNodes::build(&models, &draw_nodes);
        let transport = TransportNodes::build(spec, &models, &draw_nodes);
        let joysticks = JoystickNodes::build(spec, &models, &draw_nodes);
        let pick = PickScene::for_scene(&models, &draw_nodes, cartridge.as_ref(), &drives);
        Ok(GpuScene {
            materials: material_groups(device, pipelines, &models, &gpu_models),
            models: gpu_models,
            frame_group: buffer_group(device, &pipelines.frame_layout, &frame, None),
            frame,
            nodes_group: nodes_group(device, pipelines, &nodes),
            nodes,
            stride,
            slots: draw_nodes.len(),
            pick: Arc::new(pick),
            keys: KeyNodes::build(&models, &draw_nodes),
            switch: SwitchNodes::build(&models, &draw_nodes),
            cartridge,
            drives,
            transport,
            joysticks,
            draws,
            bounds: layout::scene_bounds(&models, &draw_nodes),
            screen_bounds,
            glow_quad,
        })
    }

    /// What the camera frames.
    pub fn geometry(&self) -> SceneGeometry {
        SceneGeometry {
            bounds: self.bounds,
            screen: self.screen_bounds,
            pick: Some(self.pick.clone()),
            transport: self.transport.as_ref().map(TransportNodes::timings),
        }
    }

    /// Moves the highlight from part `from` to part `to` (`None`: no
    /// part), rewriting only their nodes' highlight.
    pub fn set_highlight(&self, queue: &wgpu::Queue, from: Option<Part>, to: Option<Part>) {
        for (part, on) in [(from, false), (to, true)] {
            let slots = part.into_iter().flat_map(|part| self.pick.slots(part));
            for slot in slots {
                debug_assert!(slot < self.slots, "a part's slot is a draw node's");
                let offset = slot as u64 * self.stride + HIGHLIGHT_OFFSET;
                queue.write_buffer(&self.nodes, offset, &highlight_bytes(on));
            }
        }
    }

    /// Moves the keys down in `to` but not in `from`, and those down
    /// in `from` but not in `to` back up, rewriting only their nodes'
    /// transforms.
    pub fn set_keys(&self, queue: &wgpu::Queue, from: KeyMatrix, to: KeyMatrix) {
        for (node, down) in self.keys.changed(from, to) {
            debug_assert!(node.slot < self.slots, "a key's slot is a draw node's");
            let offset = node.slot as u64 * self.stride + MODEL_OFFSET;
            queue.write_buffer(&self.nodes, offset, &model_bytes(node.world(down)));
        }
    }

    /// Moves the power switch to on, or back to off, rewriting only its
    /// nodes' transforms.
    pub fn set_power(&self, queue: &wgpu::Queue, on: bool) {
        for node in self.switch.iter() {
            debug_assert!(node.slot < self.slots, "the switch's slot is a draw node's");
            let offset = node.slot as u64 * self.stride + MODEL_OFFSET;
            queue.write_buffer(&self.nodes, offset, &model_bytes(node.world(on)));
        }
    }

    /// Draws the slot cartridge at `pose`, rewriting only its nodes'
    /// transforms; nothing without one.
    pub fn set_cartridge(&self, queue: &wgpu::Queue, pose: Pose) {
        let Some(cartridge) = &self.cartridge else {
            return;
        };
        for node in cartridge.iter() {
            debug_assert!(
                node.slot < self.slots,
                "the cartridge's slot is a draw node's"
            );
            let offset = node.slot as u64 * self.stride + MODEL_OFFSET;
            queue.write_buffer(
                &self.nodes,
                offset,
                &model_bytes(cartridge.world(node, pose)),
            );
        }
    }

    /// Moves the drive doors and lights the LEDs that `to` draws
    /// otherwise than `from`, rewriting only those nodes: a door's
    /// transforms (it turns, so its normals too), a lens's light.
    pub fn set_drives(&self, queue: &wgpu::Queue, from: DrivePose, to: DrivePose) {
        for (door, open) in self.drives.doors_changed(from, to) {
            debug_assert!(door.slot < self.slots, "a door's slot is a draw node's");
            let offset = door.slot as u64 * self.stride + MODEL_OFFSET;
            queue.write_buffer(&self.nodes, offset, &transform_bytes(door.world(open)));
        }
        for (lens, lit) in self.drives.lenses_changed(from, to) {
            debug_assert!(lens.slot < self.slots, "a lens's slot is a draw node's");
            let offset = lens.slot as u64 * self.stride + EMISSIVE_OFFSET;
            queue.write_buffer(&self.nodes, offset, &emissive_bytes(lit));
        }
    }

    /// Poses the CCR-81's transport as `to`, rewriting only the nodes
    /// it draws otherwise than `from`: their transforms (keys, door and
    /// reels turn, so normals too), or a zero model matrix for the
    /// hidden cassette's. Nothing without a recorder.
    pub fn set_transport(&self, queue: &wgpu::Queue, from: &TransportPose, to: &TransportPose) {
        let Some(transport) = &self.transport else {
            return;
        };
        for (slot, world) in transport.changed(from, to) {
            debug_assert!(slot < self.slots, "the recorder's slot is a draw node's");
            let offset = slot as u64 * self.stride + MODEL_OFFSET;
            if world == glam::Mat4::ZERO {
                queue.write_buffer(&self.nodes, offset, &model_bytes(world));
            } else {
                queue.write_buffer(&self.nodes, offset, &transform_bytes(world));
            }
        }
    }

    /// Poses the joysticks as `to` reads, rewriting only the nodes of the
    /// ports it reads otherwise than `from`: a stick's transforms (it
    /// turns, so normals too), a button's model matrix.
    pub fn set_joysticks(&self, queue: &wgpu::Queue, from: JoystickStates, to: JoystickStates) {
        for (slot, world, turns) in self.joysticks.changed(from, to) {
            debug_assert!(slot < self.slots, "a joystick's slot is a draw node's");
            let offset = slot as u64 * self.stride + MODEL_OFFSET;
            if turns {
                queue.write_buffer(&self.nodes, offset, &transform_bytes(world));
            } else {
                queue.write_buffer(&self.nodes, offset, &model_bytes(world));
            }
        }
    }

    /// Writes this frame's uniforms for `camera` and a target `aspect` wide.
    pub fn update(&self, queue: &wgpu::Queue, camera: &Camera, aspect: f32) {
        let uniforms = FrameUniforms::new(camera.view_proj(aspect));
        queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&uniforms));
    }

    /// Records the draw list into `pass`, the glass bound to `screen`
    /// (the CRT face's group, `crt_targets::CrtTargets::glass`).
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &Pipelines,
        screen: &wgpu::BindGroup,
    ) {
        pass.set_bind_group(0, &self.frame_group, &[]);
        let mut bound = None;
        for draw in &self.draws {
            let (pipeline, surface) = self.surface(draw, pipelines, screen);
            if bound != Some((draw.screen, draw.key)) {
                pass.set_pipeline(pipeline);
                bound = Some((draw.screen, draw.key));
            }
            let primitive = &self.models[draw.model].meshes[draw.mesh][draw.primitive];
            pass.set_bind_group(1, &self.nodes_group, &[draw.node_offset]);
            pass.set_bind_group(2, surface, &[]);
            pass.set_vertex_buffer(0, primitive.vertices.slice(..));
            pass.set_index_buffer(primitive.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..primitive.index_count, 0, 0..1);
        }
    }

    /// The pipeline and group-2 bind group `draw` records with: the
    /// screen pipeline and `screen` for the glass, else the scene
    /// pipeline and the draw's material.
    fn surface<'a>(
        &'a self,
        draw: &Draw,
        pipelines: &'a Pipelines,
        screen: &'a wgpu::BindGroup,
    ) -> (&'a wgpu::RenderPipeline, &'a wgpu::BindGroup) {
        if draw.screen {
            (pipelines.screen(draw.key), screen)
        } else {
            let material = &self.materials[draw.model][draw.material];
            (pipelines.scene(draw.key), material)
        }
    }
}

/// The glow quad over the glass in box `glass`, in front of whatever of
/// the glass's own device stands under it (the bezel's lip stands in
/// front of the glass); other devices may still hide it.
fn glow_quad(models: &[&Model], draw_nodes: &[DrawNode], glass: (Vec3, Vec3)) -> GlowQuad {
    let footprint = GlowQuad::footprint(glass);
    let front = layout::node_model(models, draw_nodes, SCREEN_NODE)
        .and_then(|model| layout::front_z(models, draw_nodes, model, footprint))
        .unwrap_or(glass.1.z);
    GlowQuad::over(glass, front)
}

/// The draws of one mesh node, one per primitive.
fn mesh_draws(model: &Model, node: &DrawNode, node_offset: u32) -> Vec<Draw> {
    let default_material = model.materials.len();
    let mirrored = node.world.determinant() < 0.0;
    let screen = model.nodes[node.node].name == SCREEN_NODE;
    model.meshes[node.mesh]
        .primitives
        .iter()
        .enumerate()
        .filter(|(_, primitive)| !primitive.indices.is_empty())
        .map(|(index, primitive)| {
            let material = model.material(primitive);
            Draw {
                node_offset,
                model: node.model,
                mesh: node.mesh,
                primitive: index,
                material: primitive
                    .material
                    .filter(|&m| m < default_material)
                    .unwrap_or(default_material),
                screen,
                key: PipelineKey {
                    double_sided: material.double_sided,
                    blend: material.alpha == AlphaMode::Blend,
                    mirrored,
                },
            }
        })
        .collect()
}

/// The distance between node slots: a [`NodeUniforms`] rounded up to the
/// device's dynamic-offset alignment.
pub fn node_stride(device: &wgpu::Device) -> u64 {
    let align = u64::from(device.limits().min_uniform_buffer_offset_alignment);
    (size_of::<NodeUniforms>() as u64).next_multiple_of(align)
}

/// The node buffer: written whole at upload; highlights, pressed keys,
/// the power switch, the cartridge, drive doors and LEDs, and the
/// recorder's transport rewritten later.
fn nodes_buffer(device: &wgpu::Device, bytes: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&BufferInitDescriptor {
        label: Some("scene3d nodes"),
        contents: bytes,
        // COPY_SRC: tests read the highlights back.
        usage: wgpu::BufferUsages::UNIFORM
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
    })
}

fn nodes_group(
    device: &wgpu::Device,
    pipelines: &Pipelines,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    let size = std::num::NonZeroU64::new(size_of::<NodeUniforms>() as u64);
    buffer_group(device, &pipelines.node_layout, buffer, size)
}

fn buffer_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    size: Option<std::num::NonZeroU64>,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene3d uniforms"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size,
            }),
        }],
    })
}

/// The uniforms of `material`: its alpha cutoff is 0 unless masked.
pub fn material_uniforms(material: &Material) -> MaterialUniforms {
    let alpha_cutoff = match material.alpha {
        AlphaMode::Mask(cutoff) => cutoff,
        AlphaMode::Opaque | AlphaMode::Blend => 0.0,
    };
    MaterialUniforms {
        base_color: material.base_color,
        alpha_cutoff,
        _padding: [0.0; 3],
    }
}

/// Per model, a bind group per material and one for the default material.
fn material_groups(
    device: &wgpu::Device,
    pipelines: &Pipelines,
    models: &[&Model],
    gpu_models: &[GpuModel],
) -> Vec<Vec<wgpu::BindGroup>> {
    models
        .iter()
        .zip(gpu_models)
        .map(|(model, gpu)| {
            let materials = model.materials.iter().chain([&DEFAULT_MATERIAL]);
            materials
                .map(|material| material_group(device, pipelines, gpu, material))
                .collect()
        })
        .collect()
}

fn material_group(
    device: &wgpu::Device,
    pipelines: &Pipelines,
    gpu: &GpuModel,
    material: &Material,
) -> wgpu::BindGroup {
    let uniforms = device.create_buffer_init(&BufferInitDescriptor {
        label: Some("scene3d material"),
        contents: bytemuck::bytes_of(&material_uniforms(material)),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let texture = material
        .base_color_texture
        .and_then(|index| gpu.textures.get(index));
    let (view, sampler) = match texture {
        Some(texture) => (&texture.view, &texture.sampler),
        None => (&pipelines.white, &pipelines.white_sampler),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(&material.name),
        layout: &pipelines.material_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

#[cfg(test)]
#[path = "gpu_scene_probe.rs"]
mod probe;

#[cfg(test)]
#[path = "gpu_scene_test.rs"]
mod tests;

#[cfg(test)]
#[path = "gpu_scene_transport_test.rs"]
mod transport_tests;

#[cfg(test)]
#[path = "gpu_scene_joystick_test.rs"]
mod joystick_tests;
