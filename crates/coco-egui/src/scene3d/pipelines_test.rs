use eframe::wgpu;
use wgpu::TextureFormatFeatureFlags as Flags;

use super::*;
use crate::scene3d::test_scene::device;

#[test]
fn pipelines_validate_for_srgb_and_linear_targets_with_and_without_msaa() {
    // The noop device runs wgpu's validation (WGSL against the layouts
    // included) and panics on an error.
    let (device, queue) = device();
    for format in [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
    ] {
        for (egui_samples, samples) in [(0, 1), (1, MSAA_SAMPLES), (MSAA_SAMPLES, 1)] {
            let pipelines = Pipelines::new(&device, &queue, format, egui_samples, samples);
            assert_eq!(pipelines.samples, samples);
        }
    }
}

#[test]
#[should_panic(expected = "Validation Error")]
fn the_noop_device_rejects_an_invalid_shader() {
    // The check the test above relies on: validation is live on noop.
    let (device, _queue) = device();
    let _module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl("fn broken( {".into()),
    });
}

#[test]
fn every_key_sits_at_its_own_index() {
    for (slot, key) in PipelineKey::ALL.iter().enumerate() {
        assert_eq!(key.index(), slot, "{key:?}");
    }
    let key = |double_sided, blend, mirrored| PipelineKey {
        double_sided,
        blend,
        mirrored,
    };
    assert_eq!(key(false, false, false).index(), 0);
    assert_eq!(key(true, false, false).index(), 1);
    assert_eq!(key(false, true, false).index(), 2);
    assert_eq!(key(false, false, true).index(), 4);
    assert_eq!(key(true, true, true).index(), 7);
}

#[test]
fn mirrored_keys_wind_their_front_faces_clockwise() {
    for key in PipelineKey::ALL {
        let expected = if key.mirrored {
            wgpu::FrontFace::Cw
        } else {
            wgpu::FrontFace::Ccw
        };
        assert_eq!(key.front_face(), expected, "{key:?}");
    }
}

#[test]
fn msaa_needs_both_formats_to_support_four_samples() {
    let four = Flags::MULTISAMPLE_X4;
    assert_eq!(samples_for(four, four), MSAA_SAMPLES);
    assert_eq!(samples_for(four, Flags::MULTISAMPLE_X2), 1);
    assert_eq!(samples_for(Flags::empty(), four), 1);
}
