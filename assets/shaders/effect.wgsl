// Particles and projectile tracers (WP5.6a): one instanced screen-facing quad each, a soft disc made here.
//
// An instance is a world position, the side of its quad in physical pixels (already clamped between the
// limits of effects.ron on the CPU: sf_render::effects::size_px) and a premultiplied linear colour. The
// vertex shader projects the centre and lays a square round it in pixels, as the icons do, so a particle is
// the same size on the screen whatever its distance once it is clamped. The fragment shader draws a disc
// that is full in the middle and falls to nothing at the edge.
//
// Blending is premultiplied (One, OneMinusSrcAlpha): a glowing particle arrives with blend alpha 0, which
// makes it additive, smoke arrives with its alpha. So flashes, fire, smoke and tracers are one pipeline and
// one draw call. Depth is tested against the scene (a particle behind a hill or a model is hidden) and not
// written. The depth of the whole quad is that of its centre.

struct Globals {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
};

// Keep in step with `Renderer::prepare_frame` (renderer.rs): the viewport in pixels.
struct EffectParams {
    viewport: vec2<f32>,
    pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> fx: EffectParams;

struct VertexIn {
    @builtin(vertex_index) vertex: u32,
    // Per instance: world position and the side in pixels; premultiplied colour and blend alpha.
    @location(0) position_size: vec4<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    // Offset from the centre in pixels, and the radius of the disc.
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) radius: f32,
    @location(2) @interpolate(flat) color: vec4<f32>,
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
    let clip = globals.view_proj * vec4<f32>(in.position_size.xyz, 1.0);
    var out: VertexOut;
    out.color = in.color;
    out.radius = in.position_size.w * 0.5;
    if (clip.w <= 0.0001) {
        // Behind the camera: outside the clip volume.
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.local = vec2<f32>(0.0, 0.0);
        return out;
    }
    let ndc = clip.xy / clip.w;
    // One pixel of margin for the soft edge.
    let half = out.radius + 1.0;
    let local = corner * half;
    out.clip = vec4<f32>(
        ndc.x + local.x / fx.viewport.x * 2.0,
        ndc.y + local.y / fx.viewport.y * 2.0,
        clip.z / clip.w,
        1.0,
    );
    out.local = local;
    return out;
}

// The ground dust (WP11.11p, docs/rules/dust.md): the same instance, but `position_size.w` is the disc's diameter in
// metres and the quad lies flat in the world's x/z plane round the centre, each corner projected on its own, so the
// disc is the ground's ellipse and every part of it has its own depth (a screen-facing quad with the depth of its
// centre hides the half of it that lies over nearer ground). `local` and `radius` are in centimetres, so that
// `fs_main`'s least radius of half a unit does not shrink a disc.
@vertex
fn vs_ground(in: VertexIn) -> VertexOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[in.vertex];
    let radius_m = in.position_size.w * 0.5;
    let world = in.position_size.xyz + vec3<f32>(corner.x * radius_m, 0.0, corner.y * radius_m);
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.color = in.color;
    out.radius = radius_m * 100.0;
    out.local = corner * out.radius;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // 1 in the middle, 0 at the radius, smooth in between; a pixel of antialiasing at the edge.
    let d = length(in.local);
    let t = clamp(1.0 - d / max(in.radius, 0.5), 0.0, 1.0);
    let shape = t * t * (3.0 - 2.0 * t);
    return in.color * shape;
}

// ---------------------------------------------------------------------------------------------------------------
// The emissive draw of the bloom (WP11.11l, docs/rules/bloom_look.md). The same instances as above, drawn a second
// time into the bloom's quarter-resolution target (assets/shaders/bloom.wgsl blurs it): only the glow class (blend
// alpha 0) enters, never smoke, whose instances have blend alpha above 0. The depth test is done here by hand
// against the scene's depth (the bloom's target has no depth buffer of its own, and the scene's is full-size and
// possibly multisampled): the visible share of four taps of the full-size depth under the target pixel.
// Used by sf_render::bloom only; the scene's effect pipeline never uses group 2.

struct Emissive {
    // The light's gain, the least side of a quad in full-size pixels, the share of the source that is drawn
    // (bloom_look.ron `shares`: one slot, one dynamic offset, per source), 0.
    gain: vec4<f32>,
};

@group(2) @binding(0) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(2) @binding(1) var<uniform> emissive: Emissive;

struct EmissiveIn {
    @builtin(vertex_index) vertex: u32,
    @location(0) position_size: vec4<f32>,
    @location(1) color: vec4<f32>,
};

struct EmissiveOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) radius: f32,
    @location(2) @interpolate(flat) color: vec3<f32>,
};

@vertex
fn vs_emissive(in: EmissiveIn) -> EmissiveOut {
    // Two triangles from six vertices: the draw is not indexed.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    var out: EmissiveOut;
    out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    out.local = vec2<f32>(0.0, 0.0);
    out.radius = 0.0;
    out.color = vec3<f32>(0.0, 0.0, 0.0);
    let clip = globals.view_proj * vec4<f32>(in.position_size.xyz, 1.0);
    // Smoke-class instances (blend alpha above 0) and anything behind the camera: outside the clip volume.
    if (in.color.a > 0.0 || clip.w <= 0.0001) {
        return out;
    }
    let share = emissive.gain.z;
    let side = max(in.position_size.w, max(emissive.gain.y, 0.5));
    // A quad that was made bigger keeps its light: the colour falls with the area.
    let keep = in.position_size.w / side;
    let colour = in.color.rgb * (keep * keep * emissive.gain.x * share);
    if (colour.r + colour.g + colour.b <= 0.0) {
        return out;
    }
    let radius = side * 0.5;
    let local = corners[in.vertex] * (radius + 1.0);
    let ndc = clip.xy / clip.w;
    out.clip = vec4<f32>(
        ndc.x + local.x / fx.viewport.x * 2.0,
        ndc.y + local.y / fx.viewport.y * 2.0,
        clip.z / clip.w,
        1.0,
    );
    out.local = local;
    out.radius = radius;
    out.color = colour;
    return out;
}

@fragment
fn fs_emissive(in: EmissiveOut) -> @location(0) vec4<f32> {
    let d = length(in.local);
    let t = clamp(1.0 - d / max(in.radius, 0.5), 0.0, 1.0);
    let shape = t * t * (3.0 - 2.0 * t);
    // The target is a quarter of the screen's size: four taps of the scene's depth, one in each quarter of the
    // 4 x 4 block the target pixel stands for (sample 0 under MSAA, as the haze and the occlusion read it).
    let last = vec2<i32>(textureDimensions(scene_depth)) - vec2<i32>(1, 1);
    let base = vec2<i32>(floor(in.clip.xy)) * 4;
    var visible = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let tap = base + vec2<i32>(1 + 2 * (i & 1), 1 + 2 * (i >> 1));
        let scene = textureLoad(scene_depth, clamp(tap, vec2<i32>(0, 0), last), 0);
        visible = visible + select(0.0, 0.25, in.clip.z <= scene);
    }
    return vec4<f32>(in.color * (shape * visible), 0.0);
}
