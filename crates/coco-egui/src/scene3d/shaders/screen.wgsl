// The tube's face, appended to `common.wgsl`, ported from the experiment's
// `crt_face`: the phosphor surface (`crt.rs`), unlit, as the tube emits
// it, seen through the face. The sample position is barrel-distorted (the
// image bulges and the raster pulls in from the glass's corners), the
// tube pixel gets scanlines and the aperture grille, then the blurred glow
// (bloom) and the room light's streak (reflection) go over everything.
// The glass's UVs (its `Screen UV` layer, TEXCOORD_0 in the GLB, top-left
// origin as glTF has it) span the whole surface, which already holds the
// part of the frame the flat view shows. Bind group 2 is
// `crt::FaceUniforms`, the surface and the glow target, both sRGB, so they
// sample as linear color. A strength of 0 turns its effect off.

const PI: f32 = 3.14159265;
// How far barrel strength 1 pushes a sample outward, as a share of its
// offset from the center times that offset's length squared (the
// experiment's 0.5 with its factor of 2 folded in).
const BARREL_MAX: f32 = 1.0;
// Half the scanlines' modulation: between two lines the light falls to
// 1 - 2 × SCANLINE_DEPTH × strength, black at strength 1.
const SCANLINE_DEPTH: f32 = 0.5;
// The aperture grille's red-green-blue stripe triads across the face.
const GRILLE_TRIADS: f32 = 320.0;
// What a stripe passes of the two primaries it is not, at strength 1.
const GRILLE_FLOOR: f32 = 0.6;
// The experiment's gain on the bloom, before its strength.
const BLOOM_GAIN: f32 = 0.7;
// The reflection: a soft diagonal streak through REFLECTION_CENTER (UV,
// top-left origin), across REFLECTION_NORMAL, REFLECTION_GAIN bright at
// strength 1, its falloff e^(-REFLECTION_SHARPNESS × distance²).
const REFLECTION_GAIN: f32 = 0.25;
const REFLECTION_CENTER: vec2<f32> = vec2<f32>(0.30, 0.25);
// normalize(vec2(0.8, 1.0)).
const REFLECTION_NORMAL: vec2<f32> = vec2<f32>(0.62469505, 0.78086881);
const REFLECTION_SHARPNESS: f32 = 40.0;

struct Face {
    // Barrel, scanlines, grille and bloom strengths.
    strengths: vec4<f32>,
    // x the reflection's strength, y the frame's scanline count.
    glass: vec4<f32>,
};

@group(2) @binding(0) var<uniform> face: Face;
@group(2) @binding(1) var phosphor_texture: texture_2d<f32>;
@group(2) @binding(2) var phosphor_sampler: sampler;
@group(2) @binding(3) var glow_texture: texture_2d<f32>;
@group(2) @binding(4) var glow_sampler: sampler;

// Where on the surface the glass at `uv` shows, bulged by `strength`.
fn barrel(uv: vec2<f32>, strength: f32) -> vec2<f32> {
    let centered = uv - 0.5;
    return 0.5 + centered * (1.0 + strength * BARREL_MAX * dot(centered, centered));
}

// What the scanlines leave of the light at surface height `v`.
fn scanline(v: f32, lines: f32, strength: f32) -> f32 {
    return 1.0 - strength * SCANLINE_DEPTH * (1.0 - cos(v * lines * 2.0 * PI));
}

// The grille's tint at surface width `u`.
fn grille(u: f32, strength: f32) -> vec3<f32> {
    let stripe = u32(floor(u * GRILLE_TRIADS * 3.0)) % 3u;
    var tint = vec3<f32>(GRILLE_FLOOR);
    tint[stripe] = 1.0;
    return mix(vec3<f32>(1.0), tint, strength);
}

// The streak's brightness at glass `uv`.
fn reflection(uv: vec2<f32>, strength: f32) -> f32 {
    let distance = dot(uv - REFLECTION_CENTER, REFLECTION_NORMAL);
    return strength * REFLECTION_GAIN * exp(-distance * distance * REFLECTION_SHARPNESS);
}

@fragment
fn fs_screen(in: VertexOut) -> @location(0) vec4<f32> {
    let tube = barrel(in.uv, face.strengths.x);
    let inside = all(tube >= vec2<f32>(0.0)) && all(tube <= vec2<f32>(1.0));
    let surface = clamp(tube, vec2<f32>(0.0), vec2<f32>(1.0));
    // Sampled outside the branch: `textureSample` needs uniform control flow.
    let texel = textureSample(phosphor_texture, phosphor_sampler, surface).rgb;
    // The glow is the surface blurred, so it bulges with the image (the
    // experiment sampled it at the glass's UV, off the bulged image).
    let glow = textureSample(glow_texture, glow_sampler, surface).rgb;
    let lit = texel * scanline(surface.y, face.glass.y, face.strengths.y)
        * grille(surface.x, face.strengths.z);
    var color = select(vec3<f32>(0.0), lit, inside);
    color += glow * face.strengths.w * BLOOM_GAIN;
    color += vec3<f32>(reflection(in.uv, face.glass.x));
    return vec4<f32>(color, 1.0);
}
