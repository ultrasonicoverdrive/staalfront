// The clear island of the haze (WP11.11k-2, docs/rules/haze_look.md): one ground quad per unit, the contact
// shadow's instance (`sf_render::shadow::ShadowInstance`, see shadow.wgsl for its layout) made larger, writing
// "keep clear" into the haze mask (colour target 1, blend Max). Nothing goes into the colour target 0 (write mask
// empty, no output). Fully clear (`STRENGTH`) inside the ellipse with half axes `half * FLAT_RADII + FLAT_PLUS_M`,
// fading with a smoothstep to 0 at `half * OUTER_RADII + OUTER_PLUS_M`, `half` the shadow's half extents. The five
// numbers are `units` of haze_look.ron, given as pipeline constants (`sf_render::haze_mask::island_constants`).
// The CPU copy of the value is `sf_render::haze_mask::island_value`.

override FLAT_RADII: f32;
override FLAT_PLUS_M: f32;
override OUTER_RADII: f32;
override OUTER_PLUS_M: f32;
override STRENGTH: f32;

// A copy of the scene's `Globals` (scene.wgsl): only `view_proj`, the first member, is read.
struct Globals {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

struct VertexIn {
    @builtin(vertex_index) vertex: u32,
    @location(0) centre: vec4<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) ground: vec4<f32>,
    @location(3) colour: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    // Metres from the middle, along and across the facing.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) flat_edge: vec2<f32>,
    @location(2) @interpolate(flat) outer_edge: vec2<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[in.vertex];
    let half = in.shape.xy;
    let outer_edge = half * OUTER_RADII + vec2<f32>(OUTER_PLUS_M);
    let along = corner.x * outer_edge.x;
    let across = corner.y * outer_edge.y;
    let c = cos(in.shape.z);
    let s = sin(in.shape.z);
    let dx = c * along - s * across;
    let dz = s * along + c * across;
    // The shadow's corner heights, carried out to the island's corners.
    let k = 0.5 * (outer_edge.x / max(half.x, 0.01) + outer_edge.y / max(half.y, 0.01));
    let y = in.centre.y + in.ground[in.vertex] * k;
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(in.centre.x + dx, y, in.centre.z + dz, 1.0);
    out.local = vec2<f32>(along, across);
    out.flat_edge = half * FLAT_RADII + vec2<f32>(FLAT_PLUS_M);
    out.outer_edge = outer_edge;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(1) f32 {
    let tf = length(in.local / in.flat_edge);
    let to = length(in.local / in.outer_edge);
    if (tf <= 1.0) {
        return STRENGTH;
    }
    // Along the ray from the middle through the point: the flat edge at 1 / tf, the outer one at 1 / to.
    let x = clamp((1.0 - 1.0 / tf) / (1.0 / to - 1.0 / tf), 0.0, 1.0);
    return STRENGTH * (1.0 - x * x * (3.0 - 2.0 * x));
}
