// What every scene surface shares: the per-frame camera and lights
// (`lighting::FrameUniforms`, bind group 0), the mesh node's transform at
// a dynamic offset (`lighting::NodeUniforms`, bind group 1) and the vertex
// stage. `scene.wgsl` and `screen.wgsl` are each appended to this file and
// bind their surface at group 2.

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
    // Linear RGB `scene.wgsl` adds while the node's part is hovered.
    highlight: vec4<f32>,
    // Linear RGB `scene.wgsl` adds while the node gives off light (a lit
    // drive LED).
    emissive: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> node: Node;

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
