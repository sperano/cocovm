// Phosphor persistence, appended to `fullscreen.wgsl`: this frame's
// emulated image over the previous phosphor surface faded by `decay`
// (`fade`), keeping the brighter of the two, as phosphor that is struck again glows
// at least as bright as the beam leaves it. Group 0 is the frame
// (`screen::ScreenUniforms` and the `coco-fb` texture, black while the
// machine is off), group 1 `crt::PhosphorUniforms` and the previous
// surface. Both surfaces are sRGB, so the blend runs on linear color.

struct Screen {
    // The frame's visible part: min u, min v, max u, max v.
    uv_rect: vec4<f32>,
    // 1 while the machine is on, 0 for black.
    on: f32,
};

struct Phosphor {
    decay: f32,
    // One step of the surfaces' 8-bit sRGB encoding (`crt::FADE_STEP`).
    fade_step: f32,
};

@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var frame_texture: texture_2d<f32>;
@group(0) @binding(2) var frame_sampler: sampler;
@group(1) @binding(0) var<uniform> phosphor: Phosphor;
@group(1) @binding(1) var previous_texture: texture_2d<f32>;
@group(1) @binding(2) var previous_sampler: sampler;

// egui keeps its textures as sRGB-encoded bytes in `Rgba8Unorm`, so the
// sampled frame is still encoded.
fn srgb_to_linear(encoded: vec3<f32>) -> vec3<f32> {
    let low = encoded / 12.92;
    let high = pow((encoded + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, encoded <= vec3<f32>(0.04045));
}

fn linear_to_srgb(linear: vec3<f32>) -> vec3<f32> {
    let low = linear * 12.92;
    let high = 1.055 * pow(linear, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, linear <= vec3<f32>(0.0031308));
}

// `previous` faded by `decay`, at least one encoded step darker: near
// black, `previous × decay` re-encodes to the same byte (up to 9/255 at
// the largest decay), so without the step a faded image never reaches
// black. `crt_test.rs` checks a CPU copy of this fade against the
// surfaces' 8-bit round trip.
fn fade(previous: vec3<f32>) -> vec3<f32> {
    let encoded = linear_to_srgb(previous * phosphor.decay) - vec3<f32>(phosphor.fade_step);
    return srgb_to_linear(max(encoded, vec3<f32>(0.0)));
}

@fragment
fn fs_phosphor(in: FullscreenOut) -> @location(0) vec4<f32> {
    let uv = mix(screen.uv_rect.xy, screen.uv_rect.zw, in.uv);
    let frame = textureSample(frame_texture, frame_sampler, uv).rgb;
    let current = srgb_to_linear(frame) * screen.on;
    let previous = textureSample(previous_texture, previous_sampler, in.uv).rgb;
    return vec4<f32>(max(current, fade(previous)), 1.0);
}
