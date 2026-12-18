// The composite pass (WP11.11i, docs/rules/ao_look.md): one full-screen pass over the resolved HDR target after
// the scene pass and before the smoke, blended as `dst * src.a + src.rgb` (blend `One`, `SrcAlpha`). The
// ambient occlusion is `src = (0, 0, 0, ao)`. The distance haze (WP11.11k) joins here: `src.rgb` the haze
// light, `src.a` the occlusion times what the haze leaves.
//
// The occlusion is upsampled from its own resolution (half by default) to the screen: the four nearest
// texels, each weighted by how near its depth is to the screen pixel's depth (within `upsample_footprints`
// pixel footprints), so the darkening of a unit's foot does not smear over the ground behind it.
//
// `fs_debug` is the same value as a grey picture, replacing the target (a blend state of its own): the
// occlusion on its own, for the tests and for `Renderer::set_ao_debug`.
//
// The haze (WP11.11k, docs/rules/haze_look.md): the world position of a pixel is rebuilt from the depth and the
// inverse view-projection, `haze_amount` gives how much haze lies between the eye and it (distance in focus
// distances, height, how explored the cell is) and `haze_colour` its colour. The pass writes
// `src = (haze colour * amount, ao * (1 - amount))`. Three entry points: `fs_main` (the occlusion alone, as
// before the haze), `fs_both` (occlusion and haze) and `fs_haze_only` (past the zoom where the occlusion is
// not recorded: it reads the depth, `haze` and the fog map only, not the occlusion's textures).
//
// The scene's depth is multisampled when the scene is: the token `DEPTH_TEXTURE_TYPE` is replaced as in ao.wgsl,
// and sample 0 is read.
//
// The haze mask (WP11.11k-2): the amount is times `1 - mask`, so the units and the clear islands round them keep
// the picture without haze (bit for bit where the mask is 1).
//
// Keep `AoParams` in step with ao.wgsl, and `HazeParams`, `haze_amount`, `fog_explored` and `haze_colour` in step
// with smoke.wgsl (tests compare the texts).

struct AoParams {
    cam: vec4<f32>,
    depth: vec4<f32>,
    size: vec4<f32>,
    look: vec4<f32>,
    fade: vec4<f32>,
};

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

const FAR: f32 = 1.0e9;

@group(0) @binding(0) var<uniform> params: AoParams;
@group(0) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(0) @binding(2) var lin_depth: texture_2d<f32>;
@group(0) @binding(3) var ao_in: texture_2d<f32>;
@group(0) @binding(4) var<uniform> haze: HazeParams;
@group(0) @binding(5) var fog_map: texture_2d<f32>;
@group(0) @binding(6) var fog_sampler: sampler;
// The haze mask of the scene pass (WP11.11k-2, `sf_render::haze_mask`), resolved: 1 = keep clear of the haze.
@group(0) @binding(7) var haze_mask: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn texel(p: vec2<i32>) -> vec2<f32> {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(params.size.zw) - vec2<i32>(1));
    return vec2<f32>(textureLoad(lin_depth, q, 0).r, textureLoad(ao_in, q, 0).r);
}

// The occlusion at full-resolution pixel `px`.
fn ao_at(px: vec2<i32>) -> f32 {
    let z = textureLoad(scene_depth, px, 0);
    if z >= 1.0 {
        return 1.0;
    }
    let w = params.depth.y / (z - params.depth.x);
    // Texel `i` of the occlusion stands for the full pixel `i * step`.
    let u = vec2<f32>(px) / params.cam.z;
    let base = floor(u);
    let fr = u - base;
    let i0 = vec2<i32>(base);
    // One pixel's footprint on a surface square to the view, in metres, and the depth difference that still
    // counts as the same surface.
    let footprint = w * 2.0 * params.cam.y / params.size.y;
    let tolerance = params.fade.w * footprint + 0.01;
    var sum = 0.0;
    var total = 0.0;
    for (var j = 0; j < 2; j = j + 1) {
        for (var i = 0; i < 2; i = i + 1) {
            let bw = select(1.0 - fr.x, fr.x, i == 1) * select(1.0 - fr.y, fr.y, j == 1);
            if bw <= 0.0 {
                continue;
            }
            let t = texel(i0 + vec2<i32>(i, j));
            var weight = 0.00001;
            if t.x < FAR * 0.5 {
                let d = (t.x - w) / tolerance;
                weight = exp(-d * d) + 0.00001;
            }
            sum = sum + bw * weight * t.y;
            total = total + bw * weight;
        }
    }
    return sum / total;
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, ao_at(vec2<i32>(frag.xy)));
}

@fragment
fn fs_debug(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let ao = ao_at(vec2<i32>(frag.xy));
    return vec4<f32>(ao, ao, ao, 1.0);
}

// The haze between the eye and `world` (before the explored factor): the same function as smoke.wgsl and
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

// The world point of pixel `px` at depth `z`.
fn world_at(px: vec2<i32>, z: f32) -> vec3<f32> {
    let ndc = vec2<f32>(
        (f32(px.x) + 0.5) / haze.size.x * 2.0 - 1.0,
        1.0 - (f32(px.y) + 0.5) / haze.size.y * 2.0,
    );
    let p = haze.inv_view_proj * vec4<f32>(ndc, z, 1.0);
    return p.xyz / p.w;
}

// The haze of pixel `px`: its amount (the explored factor and what the mask leaves in) and colour. A pixel with
// nothing drawn takes `sky_amount` of the colour.
fn haze_of(px: vec2<i32>) -> vec4<f32> {
    let z = textureLoad(scene_depth, px, 0);
    if z >= 1.0 {
        let far = world_at(px, 1.0);
        return vec4<f32>(haze_colour(far, haze.colour.w), haze.colour.w);
    }
    let world = world_at(px, z);
    let unmasked = 1.0 - textureLoad(haze_mask, px, 0).r;
    let amount = haze_amount(world) * fog_explored(world) * unmasked;
    return vec4<f32>(haze_colour(world, amount), amount);
}

@fragment
fn fs_both(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(frag.xy);
    let h = haze_of(px);
    return vec4<f32>(h.rgb * h.a, ao_at(px) * (1.0 - h.a));
}

@fragment
fn fs_haze_only(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let h = haze_of(vec2<i32>(frag.xy));
    return vec4<f32>(h.rgb * h.a, 1.0 - h.a);
}
