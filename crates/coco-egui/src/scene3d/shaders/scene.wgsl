// A model's surfaces, appended to `common.wgsl`: base color (material x
// texture x vertex color) lit by a key light, a fill light and ambient,
// plus the node's highlight while its part is hovered or held and the
// light it gives off (a lit drive LED).
// Bind group 2 is the material.

struct Material {
    base_color: vec4<f32>,
    alpha_cutoff: f32,
};

@group(2) @binding(0) var<uniform> material: Material;
@group(2) @binding(1) var base_texture: texture_2d<f32>;
@group(2) @binding(2) var base_sampler: sampler;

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
    return vec4<f32>(albedo.rgb * light + node.highlight.rgb + node.emissive.rgb, albedo.a);
}
