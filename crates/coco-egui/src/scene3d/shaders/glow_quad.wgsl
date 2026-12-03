// The tube's glow on the bezel: a quad over the glass, `QUAD_SCALE` times
// its size (`crt::GLOW_QUAD_SCALE`), in front of the display, added onto
// the scene. It shows the blurred glow target, stretched so that the
// glass's part of the quad shows the whole tube, with a radial falloff,
// so a bright screen lights the plastic around it. `crt::GlowQuadUniforms`
// places it; depth-tested against the scene, it never writes depth.

override QUAD_SCALE: f32;

// The experiment's gain on the glow, before its strength.
const GAIN: f32 = 0.8;
// The falloff, as a fraction of the quad's half-size: full inside
// FALLOFF_START, gone at the quad's edge.
const FALLOFF_START: f32 = 0.45;

struct GlowQuad {
    view_proj: mat4x4<f32>,
    // xyz the quad's center in world space, w its strength.
    center_strength: vec4<f32>,
    // xy half its width and height.
    half_extent: vec4<f32>,
};

@group(0) @binding(0) var<uniform> quad: GlowQuad;
@group(0) @binding(1) var glow_texture: texture_2d<f32>;
@group(0) @binding(2) var glow_sampler: sampler;

struct QuadOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_quad(@builtin(vertex_index) index: u32) -> QuadOut {
    // A triangle strip: top-left, top-right, bottom-left, bottom-right.
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let offset = vec2<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0) * quad.half_extent.xy;
    let world = quad.center_strength.xyz + vec3<f32>(offset, 0.0);
    var out: QuadOut;
    out.clip = quad.view_proj * vec4<f32>(world, 1.0);
    out.uv = corner;
    return out;
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    let tube = clamp((in.uv - 0.5) * QUAD_SCALE + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
    let glow = textureSample(glow_texture, glow_sampler, tube).rgb;
    let falloff = 1.0 - smoothstep(FALLOFF_START, 1.0, length(in.uv - 0.5) * 2.0);
    return vec4<f32>(glow * falloff * quad.center_strength.w * GAIN, 1.0);
}
