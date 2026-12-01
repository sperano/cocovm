// The display glass, appended to `common.wgsl`: the emulated frame,
// unlit, as the tube emits it. The glass's UVs (its `Screen UV` layer,
// TEXCOORD_0 in the GLB, top-left origin as glTF has it) span the part
// of the frame the flat view shows. Bind group 2 is `screen::ScreenUniforms`
// and the `coco-fb` texture.

struct Screen {
    // The frame's visible part: min u, min v, max u, max v.
    uv_rect: vec4<f32>,
    // 1 while the machine is on, 0 for black glass.
    on: f32,
};

@group(2) @binding(0) var<uniform> screen: Screen;
@group(2) @binding(1) var frame_texture: texture_2d<f32>;
@group(2) @binding(2) var frame_sampler: sampler;

// egui keeps its textures as sRGB-encoded bytes in `Rgba8Unorm`, so the
// sampled value is still encoded; the offscreen target takes linear color.
fn srgb_to_linear(encoded: vec3<f32>) -> vec3<f32> {
    let low = encoded / 12.92;
    let high = pow((encoded + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, encoded <= vec3<f32>(0.04045));
}

@fragment
fn fs_screen(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = mix(screen.uv_rect.xy, screen.uv_rect.zw, in.uv);
    let texel = textureSample(frame_texture, frame_sampler, uv);
    return vec4<f32>(srgb_to_linear(texel.rgb) * screen.on, 1.0);
}
