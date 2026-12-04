// The display glass, appended to `common.wgsl`: the tube's phosphor
// surface (`crt.rs`), unlit, as the tube emits it. The glass's UVs (its
// `Screen UV` layer, TEXCOORD_0 in the GLB, top-left origin as glTF has
// it) span the whole surface, which already holds the part of the frame
// the flat view shows. Bind group 2 is `screen::ScreenUniforms` and the
// surface, which is sRGB, so it samples as linear color.

struct Screen {
    // The surface's part on the glass: min u, min v, max u, max v.
    uv_rect: vec4<f32>,
    // 1 to show it, 0 for black glass.
    on: f32,
};

@group(2) @binding(0) var<uniform> screen: Screen;
@group(2) @binding(1) var frame_texture: texture_2d<f32>;
@group(2) @binding(2) var frame_sampler: sampler;

@fragment
fn fs_screen(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = mix(screen.uv_rect.xy, screen.uv_rect.zw, in.uv);
    let texel = textureSample(frame_texture, frame_sampler, uv);
    return vec4<f32>(texel.rgb * screen.on, 1.0);
}
