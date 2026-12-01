// The procedural room, drawn first, behind the models: one triangle over
// the whole target whose pixels cast a ray from the eye. The ray meets
// either an endless floor plane, under a sky and a glowing horizon, or the
// inside of a box gridded on every face. Grid lines are anti-aliased with
// `fwidth`, carry a wider glow, and fade with distance. `room::RoomUniforms`
// fills `Room` from the room style.

struct Room {
    // Clip space back to world space.
    inv_view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // The box room's corners; the floor plane sits at `box_min.y`.
    box_min: vec4<f32>,
    box_max: vec4<f32>,
    // Cell size (m), line half-width and glow width (cells), 1 for a box.
    grid: vec4<f32>,
    // Grid fade start and end (m), sky gradient height and horizon glow
    // sharpness (both in ray-direction Y).
    fade: vec4<f32>,
    line_color: vec4<f32>,
    glow_color: vec4<f32>,
    floor_color: vec4<f32>,
    sky_top: vec4<f32>,
    sky_horizon: vec4<f32>,
    horizon_glow: vec4<f32>,
    // Toward the sun's center; w is its angular radius, 0 for no sun.
    sun: vec4<f32>,
    sun_top: vec4<f32>,
    sun_bottom: vec4<f32>,
};

@group(0) @binding(0) var<uniform> room: Room;

// A direction component smaller than this counts as parallel to the plane.
const PARALLEL: f32 = 1e-6;
// The anti-aliasing ramp, in pixels' worth of cells.
const AA_PIXELS: f32 = 1.5;
// The sun's bands start this far up from its center (in radii) and the
// gaps between them widen toward its bottom edge.
const SUN_STRIPE_TOP: f32 = 0.2;
const SUN_STRIPES: f32 = 7.0;
const SUN_MAX_GAP: f32 = 0.6;
// The halo around the sun: its falloff (radians) and its strength.
const SUN_HALO_WIDTH: f32 = 0.05;
const SUN_HALO_STRENGTH: f32 = 0.35;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    // (-1,-1), (3,-1), (-1,3): one triangle past every viewport edge.
    let x = f32(i32(index & 1u) * 4 - 1);
    let y = f32(i32(index >> 1u) * 4 - 1);
    var out: VertexOut;
    out.clip = vec4<f32>(x, y, 0.0, 1.0);
    out.ndc = vec2<f32>(x, y);
    return out;
}

// The world-space direction through `ndc`, from the eye.
fn view_ray(ndc: vec2<f32>) -> vec3<f32> {
    let far = room.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    return normalize(far.xyz / far.w - room.eye.xyz);
}

// How far each cell coordinate lies from its nearest grid line.
fn line_distance(coord: vec2<f32>) -> vec2<f32> {
    return abs(fract(coord + 0.5) - 0.5);
}

// Coverage of the grid lines through whole `coord`s, `deriv` cells per
// pixel. A line thinner than a pixel is drawn a pixel wide but fainter,
// and where the cells shrink under a pixel the grid becomes its average.
fn grid_lines(coord: vec2<f32>, deriv: vec2<f32>) -> f32 {
    let half_width = room.grid.y;
    let drawn = max(vec2<f32>(half_width), deriv * 0.5);
    let aa = max(deriv * AA_PIXELS, vec2<f32>(PARALLEL));
    var lines = 1.0 - smoothstep(drawn - aa, drawn + aa, line_distance(coord));
    lines *= saturate(half_width / drawn);
    lines = mix(lines, vec2<f32>(2.0 * half_width), saturate(deriv));
    return max(lines.x, lines.y);
}

// The glow around the lines, averaged the same way far away.
fn grid_glow(coord: vec2<f32>, deriv: vec2<f32>) -> f32 {
    let width = room.grid.z;
    var glow = exp(-line_distance(coord) / width);
    let average = 2.0 * width * (1.0 - exp(-0.5 / width));
    glow = mix(glow, vec2<f32>(average), saturate(deriv));
    return max(glow.x, glow.y);
}

// How much of the grid is left `distance` meters away.
fn grid_fade(distance: f32) -> f32 {
    return 1.0 - smoothstep(room.fade.x, room.fade.y, distance);
}

// A gridded surface at `coord` (in cells), `distance` meters away.
fn surface(coord: vec2<f32>, deriv: vec2<f32>, distance: f32) -> vec3<f32> {
    let light = room.line_color.rgb * grid_lines(coord, deriv)
        + room.glow_color.rgb * grid_glow(coord, deriv);
    return room.floor_color.rgb + light * grid_fade(distance);
}

// The striped sun over `sky`. Its offsets are small angles: `up` is the
// ray's height over the sun's center, in radii.
fn sun_over(sky: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let radius = max(room.sun.w, PARALLEL);
    let shown = select(0.0, 1.0, room.sun.w > 0.0);
    let angle = acos(clamp(dot(dir, room.sun.xyz), -1.0, 1.0));
    let angle_aa = max(fwidth(angle), PARALLEL);
    let disc = 1.0 - smoothstep(radius - angle_aa, radius + angle_aa, angle);
    let up = (dir.y - room.sun.y) / radius;
    let phase = fract(up * SUN_STRIPES);
    let phase_aa = max(fwidth(up * SUN_STRIPES), PARALLEL);
    let gap = saturate((SUN_STRIPE_TOP - up) / (SUN_STRIPE_TOP + 1.0)) * SUN_MAX_GAP;
    let band = min(
        smoothstep(gap - phase_aa, gap + phase_aa, phase),
        smoothstep(0.0, phase_aa, 1.0 - phase),
    );
    let striped = select(1.0, band, up < SUN_STRIPE_TOP);
    let color = mix(room.sun_bottom.rgb, room.sun_top.rgb, saturate(up * 0.5 + 0.5));
    let halo = exp(-max(angle - radius, 0.0) / SUN_HALO_WIDTH) * SUN_HALO_STRENGTH;
    let lit = mix(sky, color, disc * striped) + room.sun_bottom.rgb * halo * (1.0 - disc);
    return mix(sky, lit, shown);
}

fn sky(dir: vec3<f32>) -> vec3<f32> {
    let height = saturate(dir.y / room.fade.z);
    return sun_over(mix(room.sky_horizon.rgb, room.sky_top.rgb, height), dir);
}

// An endless floor under the sky, fading into the horizon.
fn floor_room(eye: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let down = dir.y < -PARALLEL;
    let t = select(0.0, (room.box_min.y - eye.y) / dir.y, down);
    let hit = eye + dir * t;
    let coord = hit.xz / room.grid.x;
    let deriv = fwidth(coord);
    let far = smoothstep(room.fade.x, room.fade.y, t);
    let ground = mix(surface(coord, deriv, t), room.sky_horizon.rgb, far);
    let glow = room.horizon_glow.rgb * exp(-abs(dir.y) * room.fade.w);
    return select(sky(dir), ground, down) + glow;
}

// The inside of the box, every face gridded from its `box_min` corner.
fn box_room(eye: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let safe = select(dir, vec3<f32>(PARALLEL), abs(dir) < vec3<f32>(PARALLEL));
    let exits = max((room.box_min.xyz - eye) / safe, (room.box_max.xyz - eye) / safe);
    let t = min(exits.x, min(exits.y, exits.z));
    let cells = (eye + dir * t - room.box_min.xyz) / room.grid.x;
    let deriv = fwidth(cells);
    // The face the ray leaves through, and its two in-plane axes.
    let on_x = exits.x <= min(exits.y, exits.z);
    let on_y = exits.y <= exits.z;
    let coord = select(select(cells.xy, cells.xz, on_y), cells.yz, on_x);
    let coord_deriv = select(select(deriv.xy, deriv.xz, on_y), deriv.yz, on_x);
    return surface(coord, coord_deriv, t);
}

@fragment
fn fs_room(in: VertexOut) -> @location(0) vec4<f32> {
    let dir = view_ray(in.ndc);
    let eye = room.eye.xyz;
    if room.grid.w > 0.5 {
        return vec4<f32>(box_room(eye, dir), 1.0);
    }
    return vec4<f32>(floor_room(eye, dir), 1.0);
}
