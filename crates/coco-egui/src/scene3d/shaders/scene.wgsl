// The 3D scene: base color (material x texture x vertex color) lit by a
// key light, a fill light and ambient. Bind groups: 0 per frame
// (`lighting::FrameUniforms`), 1 per mesh node at a dynamic offset
// (`lighting::NodeUniforms`), 2 per material.

struct Frame {
    view_proj: mat4x4<f32>,
    key_direction: vec4<f32>,
    key_color: vec4<f32>,
    fill_direction: vec4<f32>,
    fill_color: vec4<f32>,
    ambient: vec4<f32>,
};

struct Node {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
};

struct Material {
    base_color: vec4<f32>,
    alpha_cutoff: f32,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> node: Node;
@group(2) @binding(0) var<uniform> material: Material;
@group(2) @binding(1) var base_texture: texture_2d<f32>;
@group(2) @binding(2) var base_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = frame.view_proj * node.model * vec4<f32>(in.position, 1.0);
    out.normal = (node.normal * vec4<f32>(in.normal, 0.0)).xyz;
    out.uv = in.uv;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let texel = textureSample(base_texture, base_sampler, in.uv);
    let albedo = material.base_color * in.color * texel;
    if albedo.a < material.alpha_cutoff {
        discard;
    }
    // A double-sided face seen from behind is lit as its back.
    let length_sq = dot(in.normal, in.normal);
    var n = select(vec3<f32>(0.0, 1.0, 0.0), in.normal * inverseSqrt(length_sq), length_sq > 0.0);
    n = select(-n, n, front);
    let key = frame.key_color.rgb * max(dot(n, frame.key_direction.xyz), 0.0);
    let fill = frame.fill_color.rgb * max(dot(n, frame.fill_direction.xyz), 0.0);
    let light = frame.ambient.rgb + key + fill;
    return vec4<f32>(albedo.rgb * light, albedo.a);
}
