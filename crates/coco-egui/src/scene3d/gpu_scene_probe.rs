//! Reads a [`GpuScene`]'s node buffer back, for the tests.

use eframe::wgpu;

use super::super::lighting::{EMISSIVE_OFFSET, HIGHLIGHT_OFFSET, MODEL_BYTES, MODEL_OFFSET};
use super::super::test_scene::read_buffer;
use super::GpuScene;

impl GpuScene {
    /// Each node slot's world transform as the GPU holds it.
    pub fn transforms(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<glam::Mat4> {
        let bytes = read_buffer(device, queue, &self.nodes);
        (0..self.slots as u64)
            .map(|slot| {
                let start = (slot * self.stride + MODEL_OFFSET) as usize;
                let end = start + MODEL_BYTES;
                let model: [u8; MODEL_BYTES] =
                    bytes[start..end].try_into().expect("a matrix's bytes");
                glam::Mat4::from_cols_array_2d(&bytemuck::cast(model))
            })
            .collect()
    }

    /// Each node slot's highlight bytes as the GPU holds them.
    pub fn highlights(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<[u8; 16]> {
        self.slot_vec4s(device, queue, HIGHLIGHT_OFFSET)
    }

    /// Each node slot's emissive bytes as the GPU holds them.
    pub fn emissives(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<[u8; 16]> {
        self.slot_vec4s(device, queue, EMISSIVE_OFFSET)
    }

    /// Each node slot's vec4 at `offset` as the GPU holds it.
    fn slot_vec4s(&self, device: &wgpu::Device, queue: &wgpu::Queue, offset: u64) -> Vec<[u8; 16]> {
        let bytes = read_buffer(device, queue, &self.nodes);
        (0..self.slots as u64)
            .map(|slot| {
                let start = (slot * self.stride + offset) as usize;
                let end = start + size_of::<[u8; 16]>();
                bytes[start..end].try_into().expect("a vec4's bytes")
            })
            .collect()
    }
}
