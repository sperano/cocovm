// Phosphor persistence, appended to `fullscreen.wgsl`: this frame's
// emulated image over the previous phosphor surface faded by `decay`,
// keeping the brighter of the two, as phosphor that is struck again glows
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

@fragment
fn fs_phosphor(in: FullscreenOut) -> @location(0) vec4<f32> {
    let uv = mix(screen.uv_rect.xy, screen.uv_rect.zw, in.uv);
    let frame = textureSample(frame_texture, frame_sampler, uv).rgb;
    let current = srgb_to_linear(frame) * screen.on;
    let previous = textureSample(previous_texture, previous_sampler, in.uv).rgb;
    return vec4<f32>(max(current, previous * phosphor.decay), 1.0);
}
