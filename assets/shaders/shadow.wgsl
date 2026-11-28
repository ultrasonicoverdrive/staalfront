// Contact shadow (WP11.7a): a soft dark ellipse on the ground under a unit, one instanced draw for all
// units. No texture and no mesh: a quad's four corners come from the vertex index, the ellipse and its
// falloff from the instance.
//
// An instance is four vec4 (keep in step with `sf_render::shadow::ShadowInstance`):
//   centre.xyz  the middle of the ellipse on the ground, in metres (already lifted over the terrain),
//   centre.w    opacity in the middle, 0 to 1 (already scaled by the model/icon cross-fade weight),
//   shape.x     half length of the ellipse along the unit's facing, metres,
//   shape.y     half width across the facing, metres,
//   shape.z     the facing in radians (0 = along +x, turning towards +z, as `model_matrix`),
//   shape.w     softness: the share of the radius over which the shadow falls off to nothing,
//   ground      the ground's height at the four corners of the quad, relative to centre.y,
//   colour.rgb  the shadow colour in linear light.
//
// Each corner of the quad is lifted to the terrain height under it, so on a hillside the decal follows the
// ground instead of sinking into it or hanging over it. Blending is straight alpha (SrcAlpha,
// OneMinusSrcAlpha). Depth is tested against the terrain and not written, so the units drawn after it
// cover it where they stand in front.

// A copy of the scene's `Globals` (scene.wgsl): the bind group is shared, and this shader reads only
// `view_proj`, which must stay the FIRST member there (a test checks this copy starts with it).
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
    // The position in the ellipse's own frame: the unit circle's square, -1 to 1 along and across.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) opacity: f32,
    @location(2) @interpolate(flat) softness: f32,
    @location(3) @interpolate(flat) colour: vec3<f32>,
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
    let along = corner.x * in.shape.x;
    let across = corner.y * in.shape.y;
    let c = cos(in.shape.z);
    let s = sin(in.shape.z);
    // Along the facing is (c, s) in (x, z); across it is (-s, c): the columns of `model_matrix`.
    let dx = c * along - s * across;
    let dz = s * along + c * across;
    let y = in.centre.y + in.ground[in.vertex];
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(in.centre.x + dx, y, in.centre.z + dz, 1.0);
    out.local = corner;
    out.opacity = in.centre.w;
    out.softness = in.shape.w;
    out.colour = in.colour.rgb;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // 1 inside the soft ring, 0 at the edge, smooth in between.
    let d = length(in.local);
    // `max` only guards a divide by zero: the RON range of `softness` starts at 0.05.
    let t = clamp((1.0 - d) / max(in.softness, 0.01), 0.0, 1.0);
    let shape = t * t * (3.0 - 2.0 * t);
    return vec4<f32>(in.colour, in.opacity * shape);
}
