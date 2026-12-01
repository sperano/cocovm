// Copies the scene's offscreen color target into egui's render pass: one
// triangle covering the callback's viewport. The target is sRGB, so
// sampling it gives linear color; ENCODE_SRGB re-encodes it for a non-sRGB
// egui target, which expects gamma-encoded values.

override ENCODE_SRGB: bool = false;

@group(0) @binding(0) var scene_texture: texture_2d<f32>;
@group(0) @binding(1) var scene_sampler: sampler;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    // (-1,-1), (3,-1), (-1,3): one triangle past every viewport edge.
    let x = f32(i32(index & 1u) * 4 - 1);
    let y = f32(i32(index >> 1u) * 4 - 1);
    var out: VertexOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    // Texture rows run top to bottom, clip space bottom to top.
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn encode_srgb(linear: vec3<f32>) -> vec3<f32> {
    let low = linear * 12.92;
    let high = 1.055 * pow(linear, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, linear <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let color = textureSample(scene_texture, scene_sampler, in.uv).rgb;
    if ENCODE_SRGB {
        return vec4<f32>(encode_srgb(color), 1.0);
    }
    return vec4<f32>(color, 1.0);
}
