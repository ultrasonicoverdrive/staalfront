// Soft, lit smoke and dust (WP11.11f, docs/rules/smoke_look.md): one instanced billboard for every puff,
// drawn in a pass of its own after the scene pass, into the resolved HDR target, so it can read the scene's
// depth. A puff is a card turned to the camera, `diameter` metres across, with a frame of a flipbook (RGB =
// baked normal in the card's own axes, A = density).
//
// * Soft: the puff's front stands `thickness` of its radius before its middle plane, bulging like a ball;
//   its alpha falls to 0 over `fade_m` metres in front of the surface behind it (the scene's depth), so it
//   has no hard line where it meets the ground, a wall or a model, and it is hidden behind them.
// * Lit: the flipbook's normal is turned into the world (card axes from the camera) and lit by the preset's
//   sun (wrapped round the dark side, shadowed by the sun shadow map when the look says so), the sky and
//   ground ambient, and a little sun light through the puff when the camera looks towards the sun.
// * Hazed (WP11.11k): the colour of a puff goes towards the haze colour by the haze at its middle, the function of
//   composite.wgsl; a puff over far ground then looks like that ground.
// * Output is premultiplied alpha (One, OneMinusSrcAlpha).
//
// The depth texture is multisampled when the scene is (MSAA 4): this file is used with the token
// `DEPTH_TEXTURE_TYPE` replaced by `texture_depth_2d` or `texture_depth_multisampled_2d`, and the pass
// reads sample 0 of a pixel in both cases.
//
// An instance is three vec4 (keep in step with `sf_render::smoke::SmokeInstance`):
//   position_size  the middle of the puff in world metres, its diameter in metres,
//   tint           linear colour (not premultiplied) and the alpha (the density is multiplied in),
//   anim           the flipbook frame as a float (the fraction blends with the next frame), the card's angle
//                  in radians, a seed 0..1, 0.

// A copy of the scene's `Globals` (scene.wgsl, terrain.wgsl, decal.wgsl); keep them in step (a test checks it).
struct Globals {
    view_proj: mat4x4<f32>,
    // Unit vector pointing from the surface towards the light.
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    ambient: vec4<f32>,
    ambient_ground: vec4<f32>,
        team: vec4<f32>,
    // The sun shadow (WP11.11c, sf_render::sun_shadow): world to the shadow map's clip space, and
    // x strength (0 = off), y filter tap spacing in texels, z one texel (1 / size), w normal offset (m).
    shadow_view_proj: mat4x4<f32>,
    shadow: vec4<f32>,
    // The wind of the frame (WP11.11g): read by the cutout foliage of scene.wgsl only.
    wind: vec4<f32>,
    wind2: vec4<f32>,
    wind3: vec4<f32>,
    // The surface shading of painted models (WP11.11h, sf_render::surface): eye = (camera position in
    // the world, 1 when the shading is on, else 0), surface = (normal strength, sun specular, ambient
    // specular, roughness floor), surface2.x = specular anti-aliasing. All zero = off (the Lambert line).
    eye: vec4<f32>,
    surface: vec4<f32>,
    surface2: vec4<f32>,
    // The sun shadow on the ground (WP11.18a): x strength, y disc radius in texels, z 1 = the ground has its own.
    shadow2: vec4<f32>,
};

// Keep in step with `sf_render::smoke::SmokeParams`.
struct SmokeParams {
    // The camera's axes in the world: to the right, up, and the way it looks.
    right: vec4<f32>,
    up: vec4<f32>,
    forward: vec4<f32>,
    // x, y: the depth buffer's terms (view depth = y / (z - x)), z: fade_m, w: thickness.
    depth: vec4<f32>,
    // x: sun, y: ambient, z: wrap, w: scatter.
    light: vec4<f32>,
    // x, y: frames across and down, z: frames in the flipbook, w: 1 = blend two frames.
    flip: vec4<f32>,
    // x: 1 = the sun shadow map darkens a puff, y, z: one texel of the flipbook, w: unused.
    extra: vec4<f32>,
};

// Keep in step with `sf_render::haze::HazeParams` and composite.wgsl.
struct HazeParams {
    inv_view_proj: mat4x4<f32>,
    // The eye in the world and the focus distance in metres.
    eye: vec4<f32>,
    // The layers: start, reach, max (focus distances), 0.
    near: vec4<f32>,
    far: vec4<f32>,
    // Height falloff (m), height share, sun glow amount, sun glow power.
    height: vec4<f32>,
    // The haze colour (linear) and the share of it a pixel with nothing drawn takes.
    colour: vec4<f32>,
    // The sun side's colour and 1 when the haze is on this frame.
    sun_tint: vec4<f32>,
    // The horizontal unit vector towards the sun (x, z).
    sun: vec4<f32>,
    // 1 when the fog map is read, 1 / (cell metres * width), 1 / (cell metres * height).
    fog: vec4<f32>,
    // The screen's size in pixels.
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var sun_shadow_map: texture_depth_2d;
@group(0) @binding(2) var sun_shadow_sampler: sampler_comparison;

@group(1) @binding(0) var<uniform> params: SmokeParams;
@group(1) @binding(1) var flipbook: texture_2d<f32>;
@group(1) @binding(2) var flipbook_sampler: sampler;

@group(2) @binding(0) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(2) @binding(1) var<uniform> haze: HazeParams;
@group(2) @binding(2) var fog_map: texture_2d<f32>;
@group(2) @binding(3) var fog_sampler: sampler;

// The haze between the eye and `world` (before the explored factor): the same function as composite.wgsl and
// `sf_render::haze::amount`.
fn haze_amount(world: vec3<f32>) -> f32 {
    let u = distance(world, haze.eye.xyz) / haze.eye.w;
    let near = haze.near.z * (1.0 - exp(-max(u - haze.near.x, 0.0) / haze.near.y));
    let far = haze.far.z * (1.0 - exp(-max(u - haze.far.x, 0.0) / haze.far.y));
    let along = 1.0 - (1.0 - near) * (1.0 - far);
    let low = (1.0 - haze.height.y) + haze.height.y * exp(-max(world.y, 0.0) / haze.height.x);
    return along * low;
}

// How explored the cell under `world` is: the terrain shader's smoothstep of the red channel, 1 without a fog map.
fn fog_explored(world: vec3<f32>) -> f32 {
    if (haze.fog.x < 0.5) {
        return 1.0;
    }
    let seen = textureSampleLevel(fog_map, fog_sampler, world.xz * haze.fog.yz, 0.0).r;
    return smoothstep(0.0, 1.0, seen);
}

// The colour of the haze at `world`, seen from the eye, with `amount` of haze there: the sun side's tint
// where the horizontal view direction and the sun agree.
fn haze_colour(world: vec3<f32>, amount: f32) -> vec3<f32> {
    let to = world.xz - haze.eye.xz;
    let len = length(to);
    var toward = 0.0;
    if (len > 1e-6) {
        toward = max(dot(to / len, haze.sun.xy), 0.0);
    }
    let g = clamp(haze.height.z * pow(toward, haze.height.w) * min(amount, 1.0), 0.0, 1.0);
    return mix(haze.colour.rgb, haze.sun_tint.rgb, g);
}

// Same function as terrain.wgsl, scene.wgsl and decal.wgsl: keep in step (a test compares the texts).
fn sun_visibility(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (globals.shadow.x <= 0.0) {
        return 1.0;
    }
    let c = globals.shadow_view_proj * vec4<f32>(world + n * globals.shadow.w, 1.0);
    let p = c.xyz / c.w;
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0 || p.z < 0.0) {
        return 1.0;
    }
    let step = globals.shadow.y * globals.shadow.z;
    var sum = 0.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let o = vec2<f32>(f32(i), f32(j)) * step;
            sum = sum + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + o, p.z);
        }
    }
    return 1.0 - globals.shadow.x * (1.0 - sum / 9.0);
}

struct VertexIn {
    @builtin(vertex_index) vertex: u32,
    @location(0) position_size: vec4<f32>,
    @location(1) tint: vec4<f32>,
    @location(2) anim: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    // The corner of the card, -1..1, before it is turned.
    @location(0) corner: vec2<f32>,
    // cos and sin of the card's angle.
    @location(1) @interpolate(flat) turn: vec2<f32>,
    @location(2) @interpolate(flat) tint: vec4<f32>,
    @location(3) @interpolate(flat) frame: f32,
    // The middle of the puff (world) and its radius.
    @location(4) @interpolate(flat) centre: vec4<f32>,
    // The view depth of the card's plane.
    @location(5) @interpolate(flat) view_w: f32,
};

fn turn2(v: vec2<f32>, cs: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(v.x * cs.x - v.y * cs.y, v.x * cs.y + v.y * cs.x);
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[in.vertex];
    let radius = in.position_size.w * 0.5;
    let cs = vec2<f32>(cos(in.anim.y), sin(in.anim.y));
    let r = turn2(corner, cs);
    let world = in.position_size.xyz + (params.right.xyz * r.x + params.up.xyz * r.y) * radius;
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.corner = corner;
    out.turn = cs;
    out.tint = in.tint;
    out.frame = in.anim.x;
    out.centre = vec4<f32>(in.position_size.xyz, radius);
    // The w of the middle's clip position is its depth along the view axis.
    out.view_w = (globals.view_proj * vec4<f32>(in.position_size.xyz, 1.0)).w;
    return out;
}

// The flipbook's frame `i` at the card's corner `c` (-1..1), RGB = normal, A = density. The frames lie
// row by row; a half texel is kept in from the frame's edge so a neighbour does not bleed in.
fn frame_at(i: f32, c: vec2<f32>) -> vec4<f32> {
    let cols = params.flip.x;
    let rows = params.flip.y;
    let col = i - floor(i / cols) * cols;
    let row = floor(i / cols);
    let local = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    let texel = vec2<f32>(params.extra.y, params.extra.z);
    let size = vec2<f32>(1.0 / cols, 1.0 / rows);
    let lo = vec2<f32>(col, row) * size + texel * 0.5;
    let hi = vec2<f32>(col + 1.0, row + 1.0) * size - texel * 0.5;
    let uv = clamp((vec2<f32>(col, row) + local) * size, lo, hi);
    return textureSampleLevel(flipbook, flipbook_sampler, uv, 0.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // The frame (and the next one, blended by the fraction).
    let frames = params.flip.z;
    let f0 = clamp(floor(in.frame), 0.0, frames - 1.0);
    let f1 = min(f0 + 1.0, frames - 1.0);
    var tex = frame_at(f0, in.corner);
    if (params.flip.w > 0.5) {
        tex = mix(tex, frame_at(f1, in.corner), clamp(in.frame - f0, 0.0, 1.0));
    }
    let alpha0 = clamp(tex.a * in.tint.a, 0.0, 1.0);

    // Soft: the puff's front is a ball's front, so its depth falls towards the edge. The scene's depth is
    // linearised with the terms of the camera, and a puff in front of a surface by less than `fade_m` is
    // faded (smoothly) to nothing; behind it, hidden.
    let bulge = sqrt(max(1.0 - dot(in.corner, in.corner), 0.0));
    let front_w = in.view_w - bulge * in.centre.w * params.depth.w;
    let z = textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0);
    let scene_w = params.depth.y / (z - params.depth.x);
    let gap = clamp((scene_w - front_w) / params.depth.z, 0.0, 1.0);
    let soft = gap * gap * (3.0 - 2.0 * gap);
    let alpha = alpha0 * soft;

    // Lit: the baked normal is in the card's axes (x right, y up, z towards the camera) and the card
    // is turned by the puff's angle.
    var nt = tex.rgb * 2.0 - vec3<f32>(1.0);
    let nl = max(length(nt), 0.0001);
    nt = nt / nl;
    let nxy = turn2(nt.xy, in.turn);
    let n = normalize(params.right.xyz * nxy.x + params.up.xyz * nxy.y - params.forward.xyz * nt.z);
    let to_sun = globals.light_dir.xyz;
    let wrap = params.light.z;
    let diffuse = clamp((dot(n, to_sun) + wrap) / (1.0 + wrap), 0.0, 1.0);
    var shadow = 1.0;
    if (params.extra.x > 0.5) {
        shadow = sun_visibility(in.centre.xyz, vec3<f32>(0.0, 1.0, 0.0));
    }
    let sky = mix(globals.ambient_ground.rgb, globals.ambient.rgb, n.y * 0.5 + 0.5);
    // The camera looks towards the sun (the way it looks and the way to the sun agree): light through the puff.
    let toward = pow(clamp(dot(params.forward.xyz, to_sun), 0.0, 1.0), 3.0);
    let light = globals.light_color.rgb * (params.light.x * diffuse * shadow)
        + sky * params.light.y
        + globals.light_color.rgb * (params.light.w * toward * shadow);
    var colour = in.tint.rgb * light;
    // The haze (WP11.11k): the puff takes the haze of its middle, as the ground at that distance and height does;
    // what is behind it was hazed by the composite pass.
    if (haze.sun_tint.w > 0.5) {
        let amount = haze_amount(in.centre.xyz) * fog_explored(in.centre.xyz);
        colour = mix(colour, haze_colour(in.centre.xyz, amount), amount);
    }
    return vec4<f32>(colour * alpha, alpha);
}
