// The glow target, appended to `fullscreen.wgsl`: a 9-tap blur of the
// phosphor surface down to the small target, the taps `SPREAD` of the
// target's texels apart (`TEXEL_U`, `TEXEL_V`: one of them in UV, set from
// `crt::GLOW_SIZE`). The weights add up to 1.

override TEXEL_U: f32;
override TEXEL_V: f32;

const SPREAD: f32 = 1.6;
const CENTER_WEIGHT: f32 = 0.2;
const EDGE_WEIGHT: f32 = 0.125;
const CORNER_WEIGHT: f32 = 0.075;

@group(0) @binding(0) var source_texture: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSample(source_texture, source_sampler, uv).rgb;
}

@fragment
fn fs_blur(in: FullscreenOut) -> @location(0) vec4<f32> {
    let o = vec2<f32>(TEXEL_U, TEXEL_V) * SPREAD;
    let uv = in.uv;
    var sum = tap(uv) * CENTER_WEIGHT;
    sum += (tap(uv + vec2<f32>(o.x, 0.0)) + tap(uv - vec2<f32>(o.x, 0.0))
        + tap(uv + vec2<f32>(0.0, o.y)) + tap(uv - vec2<f32>(0.0, o.y))) * EDGE_WEIGHT;
    sum += (tap(uv + o) + tap(uv - o)
        + tap(uv + vec2<f32>(o.x, -o.y)) + tap(uv + vec2<f32>(-o.x, o.y))) * CORNER_WEIGHT;
    return vec4<f32>(sum, 1.0);
}
