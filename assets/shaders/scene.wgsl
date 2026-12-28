// Forward shader for lit meshes: one directional light + ambient, Lambert.
// Colour = base-colour texture x vertex colour (material base factor x
// COLOR_0, or the instance colour for team parts), WP11.7b.
// Team mask (WP11.7c): the texture's alpha channel marks the team region,
// mask m = 1 - alpha. There the colour is the player colour times the
// brightness of the texel, so folds and dirt painted into the texture stay;
// elsewhere the texture is untouched. Team vertices ignore the mask.
// Instance transforms: rotation + translation + uniform scale (non-uniform
// scale is only correct along axes aligned with the mesh normals).
//
// Cross-fade to the strategic icons (WP1.9): the alpha of the instance color is
// the model's weight `w` in 0..1. The model keeps the pixels whose dither
// threshold is below `w` (an 8x8 Bayer pattern) and drops the rest; icon.wgsl
// draws exactly the pixels this drops. Opaque, depth-correct, no sorting.
// Weight 1 (everything that is not a fading unit) keeps every pixel.

struct Globals {
    view_proj: mat4x4<f32>,
    // Unit vector pointing from the surface towards the light.
    light_dir: vec4<f32>,
    light_color: vec4<f32>,
    // Sky ambient (a surface facing up) and ground ambient (facing down), WP11.11b: the
    // ambient light is the blend by the up-component of the normal.
    ambient: vec4<f32>,
    ambient_ground: vec4<f32>,
    // x: saturation of the team colour in the world, y: its brightness factor (WP11.11b), z: the share of
    // window panes that are lit (WP11.11r; the glow itself is in the w of light_color, ambient and ambient_ground);
    // w: the half width of the dark mullions of an unframed pane; light_dir.w: how much its glow falls off downwards.
    // surface2.yzw: the factor on its glow, the distance of its uprights from the sides, its crossbar height.
        team: vec4<f32>,
    // The sun shadow (WP11.11c, sf_render::sun_shadow): world to the shadow map's clip space, and
    // x strength (0 = off), y filter tap spacing in texels, z one texel (1 / size), w normal offset (m).
    shadow_view_proj: mat4x4<f32>,
    shadow: vec4<f32>,
    // The wind of the frame (WP11.11g, sf_render::foliage::WindFrame), read by the cutout foliage only:
    // wind = (direction.xz, amplitude in metres, sway phase), wind2 = (radians per metre, gust phase,
    // gust share, flutter), wind3.x = droop. All zero = calm.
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

@group(0) @binding(0) var<uniform> globals: Globals;

// The sun shadow map (WP11.11c) and its comparison sampler (LessEqual, linear: each tap is a 2 x 2
// filter of its own). A 1 x 1 map stands in while the shadow is off.
@group(0) @binding(1) var sun_shadow_map: texture_depth_2d;
@group(0) @binding(2) var sun_shadow_sampler: sampler_comparison;

// How much of the sun reaches `world` (normal `n`), 0..1, times the preset's strength: 1 - strength
// in full shadow, exactly 1 where the map is off or the point lies outside it. Keep scene.wgsl and
// terrain.wgsl in step (the CPU copy of full shadow is sf_render::sun_shadow::SunShadow::in_full_shadow).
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

// The team colour as the world shows it (WP11.11b): saturation about the luminance, then the
// brightness factor. At saturation 1 and factor 1 it is the colour itself, bit for bit. Keep in
// step with sf_render::scene::Lighting::mute_team.
fn mute_team(c: vec3<f32>) -> vec3<f32> {
    if (globals.team.x == 1.0 && globals.team.y == 1.0) {
        return c;
    }
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return (vec3<f32>(l) + (c - vec3<f32>(l)) * globals.team.x) * globals.team.y;
}

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Per-instance model matrix (columns) and base color (linear RGB).
    @location(2) model0: vec4<f32>,
    @location(3) model1: vec4<f32>,
    @location(4) model2: vec4<f32>,
    @location(5) model3: vec4<f32>,
    @location(6) color: vec4<f32>,
    // Per-vertex material colour (linear RGB) and team weight (WP1.10): 1 =
    // the instance (player) colour, 0 = the material's own colour. The
    // placeholder meshes are all team colour.
    @location(7) material: vec4<f32>,
    // Texture coordinates (WP11.7b, vertex buffer 2): glTF TEXCOORD_0, v = 0
    // at the top row of the image; (0, 0) for a mesh without them.
    @location(8) uv: vec2<f32>,
};

// The mesh's base-colour texture (WP11.7b), sRGB so the sample is linear
// light. A mesh without one has the 1x1 white texel, which samples to exactly
// 1.0: the colour is then the vertex colour, bit for bit.
@group(1) @binding(0) var base_color: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;
// The detail image (WP11.11h, sf_render::detail): R, G = tangent-space normal x and y (y up in the
// picture), B = roughness, A = metal, linear. A mesh without one binds a 1 x 1 stand-in, and the
// shader tells it by its size (an image is never 1 x 1): such a mesh takes the Lambert line, bit
// for bit as before.
@group(1) @binding(2) var detail_tex: texture_2d<f32>;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    // The cross-fade weight, the same for every vertex of an instance (it
    // comes from the per-instance color). Flat like in icon.wgsl, so both
    // shaders compare the exact value against the threshold; an interpolated
    // value could round across a threshold and draw a pixel twice or never.
    @location(2) @interpolate(flat) weight: f32,
    @location(3) uv: vec2<f32>,
    // The team weight of the vertex: team vertices are never textured and
    // ignore the team mask, so the fragment skips the texture there.
    @location(4) team: f32,
    // The instance (player) colour, for the texels the team mask marks. Flat like
    // `weight`: it is the same for every vertex of an instance, so the exact value
    // reaches the fragment, never an interpolation of equal values.
    @location(5) @interpolate(flat) player: vec3<f32>,
    // World position, for the sun shadow (WP11.11c).
    @location(6) world: vec3<f32>,
    @location(7) burn: vec4<f32>,
    // The light a lit window pane adds (WP11.11r); zero for everything else. Flat: one value per pane.
    @location(8) @interpolate(flat) glow: vec3<f32>,
    // x, y: the place on the pane (0..1, y up), z: 1 for an opening without a painted frame.
    @location(9) pane: vec3<f32>,
};

// ---------------------------------------------------------------------------
// The surface shading (WP11.11h, docs/rules/surface_look.md). The CPU copy of the sun highlight is
// sf_render::surface::sun_specular, the one of the mip roughness sf_render::detail::toksvig_roughness.

// The shading normal: the detail image's tangent-space normal turned into the world by the frame of
// the screen derivatives of the world position and the uv (Schueler 2006: no tangents in the vertex
// buffer, so it holds for skinned meshes too). `n` is the unit geometric normal. Schueler's vectors
// are the gradients of u and v scaled by the screen area of a pixel along `n`, which is negative
// here (dpdy points down the framebuffer, not up as in OpenGL): both are negated. The image's y is
// up in the picture, `v` grows downward in glTF, so the bitangent adds with the opposite sign again.
fn detail_normal(
    n: vec3<f32>, dp_x: vec3<f32>, dp_y: vec3<f32>, duv_x: vec2<f32>, duv_y: vec2<f32>, d: vec4<f32>,
) -> vec3<f32> {
    // A uv that does not change across the pixel (a team vertex's zero uv, a part mapped to one
    // texel) has no tangent frame: the interpolation noise of 1 ulp would pick a random one. Keep the
    // geometric normal (a real texture moves far more than 1e-6 a pixel).
    if (max(dot(duv_x, duv_x), dot(duv_y, duv_y)) < 1e-12) {
        return n;
    }
    let dp2perp = cross(dp_y, n);
    let dp1perp = cross(n, dp_x);
    let t = dp2perp * duv_x.x + dp1perp * duv_y.x;
    let b = dp2perp * duv_x.y + dp1perp * duv_y.y;
    let invmax = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-20));
    var xy = (d.xy * 2.0 - vec2<f32>(1.0)) * globals.surface.x;
    let len2 = dot(xy, xy);
    if (len2 > 1.0) {
        xy = xy * inverseSqrt(len2);
    }
    let z = sqrt(max(1.0 - dot(xy, xy), 0.0));
    let r = n * z - t * (invmax * xy.x) + b * (invmax * xy.y);
    // A zero (or NaN) vector has no direction: keep the geometric normal (`!(x > e)` is true for NaN).
    if (!(dot(r, r) > 1e-12)) {
        return n;
    }
    return normalize(r);
}

// The sun's GGX highlight: D (GGX) x V (Smith height-correlated, Hammon's approximation) x F
// (Schlick) x (n . l), with `a2` = alpha^2, alpha = roughness^2. Times the sun colour and the
// shadow by the caller.
fn sun_specular(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, a2: f32, f0: vec3<f32>) -> vec3<f32> {
    let nl = dot(n, l);
    if (nl <= 0.0) {
        return vec3<f32>(0.0);
    }
    let nv = max(dot(n, v), 1e-4);
    let h = normalize(l + v);
    let nh = clamp(dot(n, h), 0.0, 1.0);
    let vh = clamp(dot(v, h), 0.0, 1.0);
    let alpha = sqrt(a2);
    let dd = nh * nh * (a2 - 1.0) + 1.0;
    let ndf = a2 / (3.14159265 * dd * dd);
    let vis = 0.5 / (2.0 * nl * nv * (1.0 - alpha) + (nl + nv) * alpha);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vh, 5.0);
    return fresnel * (ndf * vis * nl);
}

// The reflection of the hemisphere light without a cubemap: the sky/ground blend at the reflected
// direction times the analytic environment BRDF (Karis 2014, the mobile fit).
fn env_specular(n: vec3<f32>, v: vec3<f32>, rough: f32, f0: vec3<f32>, ambient_spec: f32) -> vec3<f32> {
    let nv = max(dot(n, v), 1e-4);
    let r = reflect(-v, n);
    let hemi = r.y * 0.5 + 0.5;
    let sky = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let q = rough * c0 + c1;
    let a004 = min(q.x * q.x, exp2(-9.28 * nv)) * q.x + q.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + q.zw;
    return sky * (f0 * ab.x + vec3<f32>(ab.y)) * ambient_spec;
}

// Threshold of the pixel in the 8x8 Bayer ordering, in (0, 1). The same
// integer formula as sf_render::icons::dither_rank (keep icon.wgsl in step).
fn dither_threshold(pixel: vec2<f32>) -> f32 {
    let x = u32(pixel.x) & 7u;
    let y = u32(pixel.y) & 7u;
    let xy = x ^ y;
    let rank = ((xy & 1u) << 5u) | ((y & 1u) << 4u) | ((xy & 2u) << 2u)
        | ((y & 2u) << 1u) | ((xy & 4u) >> 1u) | ((y & 4u) >> 2u);
    return (f32(rank) + 0.5) / 64.0;
}

// The instance's model matrix with the bottom row (0, 0, 0, 1) (WP11.11o). The `w` of the first three
// columns carries the gear phases of the instance (see `vs_gear`); no other vertex stage may read them as
// part of the matrix, so EVERY vertex entry point of this file builds its matrix here. For an instance
// that has no phases the bottom row already is (0, 0, 0, 1) and this is the same matrix, bit for bit.
fn instance_model(in: VertexIn) -> mat4x4<f32> {
    return mat4x4<f32>(
        vec4<f32>(in.model0.xyz, 0.0),
        vec4<f32>(in.model1.xyz, 0.0),
        vec4<f32>(in.model2.xyz, 0.0),
        vec4<f32>(in.model3.xyz, 1.0),
    );
}

// A model fire has singed (sf_render::instancing, `singe_code`): `code` is the share in 64 steps plus the share of
// its leaves left.
fn singed(material: vec3<f32>, colour: vec3<f32>, code: f32) -> vec3<f32> {
    return mix(material, colour, floor(code) / 64.0);
}

// What burnt ground and thinning leaves need of a vertex: its place in the model, metres, and in `w` the fire: 0 none,
// 1 burnt out (no leaves left in the code), 2 still alight.
fn burn_of(in: VertexIn) -> vec4<f32> {
    var fire = 0.0;
    if (in.model3.w < 0.0) {
        fire = select(1.0, 2.0, fract(-in.model3.w) > 0.0);
    }
    return vec4<f32>(in.position * length(in.model0.xyz), fire);
}

// Shape of the burnt ground, engine constants like the other patterns here: how high it reaches, the cells of its
// mottling and of the embers, the share of cells that glow, and the size of a clump of leaves that burns away.
const CHAR_HEIGHT_M: f32 = 0.3;
const CHAR_CELL_M: f32 = 0.14;
const EMBER_CELL_M: f32 = 0.09;
const EMBER_SHARE: f32 = 0.02;
const CLUMP_M: f32 = 0.3;

// A number from 0 to 1 for a cell, the same in every frame.
fn cell_hash(p: vec3<f32>) -> f32 {
    let c = vec3<u32>(vec3<i32>(floor(p)));
    var h = c.x * 0x8da6b343u ^ c.y * 0xd8163841u ^ c.z * 0xcb1ab31fu;
    h = (h ^ (h >> 13u)) * 0x5bd1e995u;
    return f32((h ^ (h >> 15u)) >> 8u) / 16777216.0;
}

// The rim of the patch under a burnt tree is pulled in and out, so that its edge is ragged.
fn ragged(position: vec3<f32>, normal: vec3<f32>, burn: vec4<f32>) -> vec3<f32> {
    if (burn.w < 0.5 || burn.y > 0.12 || normal.y < 0.5 || length(burn.xz) < 0.6) {
        return position;
    }
    let k = 0.8 + 0.5 * cell_hash(vec3<f32>(burn.x * 3.0, 0.0, burn.z * 3.0));
    return vec3<f32>(position.x * k, position.y, position.z * k);
}

// The ground of a burnt tree is char with patches of ash, whatever it was.
fn charred(albedo: vec3<f32>, burn: vec4<f32>) -> vec3<f32> {
    if (burn.w < 0.5 || burn.y > CHAR_HEIGHT_M) {
        return albedo;
    }
    let n = cell_hash(vec3<f32>(burn.x, 0.0, burn.z) / CHAR_CELL_M);
    return mix(vec3<f32>(0.01, 0.008, 0.006), vec3<f32>(0.035, 0.029, 0.024), n * n);
}

// While it burns a few specks of that ground glow, whatever the light.
fn embers(colour: vec4<f32>, burn: vec4<f32>) -> vec4<f32> {
    if (burn.w < 1.5 || burn.y > CHAR_HEIGHT_M) {
        return colour;
    }
    let n = cell_hash(vec3<f32>(burn.x, 7.0 * EMBER_CELL_M, burn.z) / EMBER_CELL_M);
    if (n >= EMBER_SHARE) {
        return colour;
    }
    return vec4<f32>(vec3<f32>(1.0, 0.28, 0.02) * (0.5 + n / EMBER_SHARE), colour.a);
}

// The glow of a window pane (WP11.11r, docs/rules/light_look.md, "Windows"). A pane vertex has the team
// weight -(1 + code), code = bars * 16384 + pane * 256 + u * 16 + v (sf_render::windows). Which panes are lit is a hash of the pane and the place of the
// building; the damage stages are separate files, so the lit panes can change when a building is damaged. A building the player does not see is drawn dimmed
// (model3.w below 1) or singed (below 0) and stays dark. So is one with dark windows (a fog ghost, a building that
// comes down), whose w is just under 1 (sf_render::instancing::DARK_WINDOWS_DIM).
fn pane_code(team_weight: f32) -> u32 {
    return u32(max(-team_weight - 1.0, 0.0) + 0.5);
}

// The `pane` varying of a vertex; zero for everything that is no pane.
fn window_place(team_weight: f32) -> vec3<f32> {
    if (team_weight > -0.5) {
        return vec3<f32>(0.0);
    }
    let code = pane_code(team_weight);
    return vec3<f32>(f32((code >> 4u) & 15u) / 15.0, f32(code & 15u) / 15.0, f32(code >> 14u));
}

fn window_glow(team_weight: f32, model3: vec4<f32>) -> vec3<f32> {
    if (team_weight > -0.5 || model3.w < 0.99999 || globals.team.z <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = cell_hash(vec3<f32>(floor(model3.x), f32((pane_code(team_weight) >> 8u) % 64u + 1u) * 7.0, floor(model3.z)));
    if (h >= globals.team.z) {
        return vec3<f32>(0.0);
    }
    let glow = vec3<f32>(globals.light_color.w, globals.ambient.w, globals.ambient_ground.w);
    return glow * (0.65 + 0.35 * fract(h * 17.0));
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let model = instance_model(in);
    var out: VertexOut;
    // The same product as before WP11.11c (view_proj * model first), so the goldens keep their bits.
    let burn = burn_of(in);
    let position = ragged(in.position, in.normal, burn);
    out.burn = burn;
    out.clip = globals.view_proj * model * vec4<f32>(position, 1.0);
    out.world = (model * vec4<f32>(position, 1.0)).xyz;
    out.normal = (model * vec4<f32>(in.normal, 0.0)).xyz;
    let team_colour = mute_team(in.color.rgb);
    // The bottom row is not part of the model: its last number is how much of its light the instance shows (1, less in the fog of war).
    let team_weight = max(in.material.a, 0.0);
    out.glow = window_glow(in.material.a, in.model3);
    out.pane = window_place(in.material.a);
    out.color = mix(in.material.rgb, team_colour, team_weight) * in.model3.w;
    if (in.model3.w < 0.0) {
        out.color = singed(in.material.rgb, in.color.rgb, -in.model3.w);
    }
    out.weight = in.color.a;
    out.uv = in.uv;
    out.team = team_weight;
    out.player = team_colour;
    return out;
}

// What the scene's fragment stages write (WP11.11k-2): the colour, and the haze mask (`sf_render::haze_mask`):
// 1 = keep clear of the haze. The rigid, skinned and gear pipelines blend the mask by the blend constant (0 for
// the static meshes, `1 - units.share` of haze_look.ron for the units); the cutout foliage writes 0.
struct SceneOut {
    @location(0) colour: vec4<f32>,
    @location(1) clear: f32,
};

@fragment
fn fs_main(in: VertexOut) -> SceneOut {
    let c = scene_colour(in);
    // An opening without a painted frame: a dimmer room light, two uprights and a crossbar, soft over one
    // pixel, and less light lower down.
    let upright = min(abs(in.pane.x - globals.surface2.z), abs(in.pane.x - (1.0 - globals.surface2.z)));
    let from_bar = min(upright, abs(in.pane.y - globals.surface2.w));
    let clear = clamp((from_bar - globals.team.w) / max(fwidth(from_bar), 1e-4) + 0.5, 0.0, 1.0);
    let room = globals.surface2.y * clear * (1.0 - globals.light_dir.w * (1.0 - in.pane.y));
    let barred = select(1.0, room, in.pane.z > 0.5);
    return SceneOut(embers(vec4<f32>(c.rgb + in.glow * barred, c.a), in.burn), 1.0);
}

// The hover highlight (`sf_render::instancing::Instancer::highlight`): the hovered model's weight comes in
// HIGHLIGHT_FLAG above its value, and every surface of it (team paint, texture, windows' walls) is lifted alike.
const HIGHLIGHT_FLAG: f32 = 2.0;
const HIGHLIGHT_GAIN: f32 = 1.3;
const HIGHLIGHT_LIFT: f32 = 0.04;

fn model_weight(weight: f32) -> f32 {
    return weight - select(0.0, HIGHLIGHT_FLAG, weight >= HIGHLIGHT_FLAG);
}

fn highlighted(albedo: vec3<f32>, weight: f32) -> vec3<f32> {
    return select(albedo, albedo * HIGHLIGHT_GAIN + vec3<f32>(HIGHLIGHT_LIFT), weight >= HIGHLIGHT_FLAG);
}

// The colour of `fs_main`.
fn scene_colour(in: VertexOut) -> vec4<f32> {
    // Sampled before the discard below, in uniform control flow (implicit
    // derivatives for the mip level).
    let sample = textureSample(base_color, base_sampler, in.uv);
    let detail = textureSample(detail_tex, base_sampler, in.uv);
    let texel = sample.rgb;
    let base = select(texel, vec3<f32>(1.0), in.team > 0.5);
    // The team mask: 0 for a team vertex and for an opaque texel (the white
    // texel of an untextured mesh included, alpha 1), so those keep
    // `in.color * base` exactly (select, not a mix by 0).
    let mask = select(1.0 - sample.a, 0.0, in.team > 0.5);
    // Brightness of the texel and of the vertex colour (baked shading such as
    // ambient occlusion) in linear light, Rec. 709 weights: a white texel
    // keeps the full player colour, a darker texel a darker one.
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    let shade = dot(texel, luma) * dot(in.color, luma);
    let albedo = highlighted(
        charred(
            select(in.color * base, mix(in.color * texel, in.player * shade, mask), mask > 0.0),
            in.burn,
        ),
        in.weight,
    );
    let weight = model_weight(in.weight);
    // Weight 1 keeps every pixel (the thresholds are all below 1): skip the test.
    if (weight < 1.0 && dither_threshold(in.clip.xy) >= weight) {
        discard;
    }
    let n = normalize(in.normal);
    // The detail image (WP11.11h): shaded by the surface look when the look is on and the mesh has
    // an image (a real image is larger than the 1 x 1 stand-in). The branch is uniform (the screen
    // derivatives in `surface_colour` need it); a team vertex of the part (zero uv, no texel of its
    // own) then takes the plain path below per fragment, so the team colour never reads the image.
    if (globals.eye.w > 0.5 && textureDimensions(detail_tex).x > 1u) {
        let surface = surface_colour(in, n, albedo, detail);
        if (in.team < 0.5) {
            return vec4<f32>(surface, 1.0);
        }
    }
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    // Hemisphere ambient: `ambient` for a face looking up, `ambient_ground` for one looking down.
    // Written as ground + (sky - ground) * h so that equal colours give exactly that colour.
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let lit = ambient + globals.light_color.rgb * (diffuse * sun_visibility(in.world, n));
    return vec4<f32>(albedo * lit, 1.0);
}

// The colour of a mesh with a detail image: Lambert on the shading normal for what is not metal, a
// GGX highlight from the sun (shadowed like the diffuse), and the reflected hemisphere light.
fn surface_colour(in: VertexOut, n: vec3<f32>, albedo: vec3<f32>, detail: vec4<f32>) -> vec3<f32> {
    let dp_x = dpdx(in.world);
    let dp_y = dpdy(in.world);
    let ns = detail_normal(n, dp_x, dp_y, dpdx(in.uv), dpdy(in.uv), detail);
    let v = normalize(globals.eye.xyz - in.world);
    let l = globals.light_dir.xyz;
    let metal = detail.a;
    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    // The roughness: the floor, then the roughening by how fast the shading normal turns across a pixel.
    let rough = max(detail.b, globals.surface.w);
    let dn_x = dpdx(ns);
    let dn_y = dpdy(ns);
    let variance = 0.25 * (dot(dn_x, dn_x) + dot(dn_y, dn_y));
    let a2 = min(rough * rough * rough * rough + min(2.0 * variance * globals.surface2.x, 0.18), 1.0);
    // The sun does not light what the geometry turns away from, whatever the bumps say.
    let horizon = smoothstep(0.0, 0.15, dot(n, l));
    let sun = globals.light_color.rgb * (sun_visibility(in.world, n) * horizon);
    let diffuse = max(dot(ns, l), 0.0);
    let hemi = ns.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let body = albedo * (1.0 - metal) * (ambient + sun * diffuse);
    let highlight = sun * sun_specular(ns, v, l, a2, f0) * globals.surface.y;
    return body + highlight + env_specular(ns, v, sqrt(sqrt(a2)), f0, globals.surface.z);
}

// ---------------------------------------------------------------------------
// Skinned meshes (WP11.7e-1): entry point `vs_skinned` of the skinned pipeline.
// The rigid pipeline (vs_main) reads none of this. The baked animation texture
// (sf_render::skin) has one row per frame, row 0 the rest pose; a row holds
// three texels per joint, the rows of the joint's 3x4 affine matrix. The CPU
// copy of this math is sf_render::skin::skin_point: keep the two in step.

@group(2) @binding(0) var anim_tex: texture_2d<f32>;

struct SkinIn {
    // Four joints of the skin and their weights (unorm8, sum 1).
    @location(9) joints: vec4<u32>,
    @location(10) weights: vec4<f32>,
    // Per instance: first row of the clip and its frame count (0 = rest pose),
    // and the position in frames (0..=frames; the clip has frames + 1 rows, the
    // last one its last key).
    @location(11) clip: vec2<u32>,
    @location(12) pos: f32,
    // The tone of the man (WP11.13b-1): the colour of his TONED vertices times 1 + tone.
    @location(13) tone: f32,
};

// The fourth joint, with weight 0, of a vertex the tone works on (sf_render::skin::TONED): cloth and pack.
const TONED: u32 = 1u;

struct Rows {
    r0: vec4<f32>,
    r1: vec4<f32>,
    r2: vec4<f32>,
};

// The four joints of the vertex in one row, weighted and summed.
fn blend_rows(row: u32, joints: vec4<u32>, weights: vec4<f32>) -> Rows {
    var out = Rows(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    for (var i = 0u; i < 4u; i = i + 1u) {
        let x = i32(joints[i] * 3u);
        let y = i32(row);
        let w = weights[i];
        out.r0 = out.r0 + w * textureLoad(anim_tex, vec2<i32>(x, y), 0);
        out.r1 = out.r1 + w * textureLoad(anim_tex, vec2<i32>(x + 1, y), 0);
        out.r2 = out.r2 + w * textureLoad(anim_tex, vec2<i32>(x + 2, y), 0);
    }
    return out;
}

@vertex
fn vs_skinned(in: VertexIn, skin: SkinIn) -> VertexOut {
    // The two rows of the instance's frame and the blend between them.
    var row_a = 0u;
    var row_b = 0u;
    var f = 0.0;
    if (skin.clip.y > 0u) {
        let p = max(skin.pos, 0.0);
        let fl = floor(p);
        let i0 = min(u32(fl), skin.clip.y);
        let i1 = min(i0 + 1u, skin.clip.y);
        row_a = skin.clip.x + i0;
        row_b = skin.clip.x + i1;
        f = p - fl;
    }
    let a = blend_rows(row_a, skin.joints, skin.weights);
    let b = blend_rows(row_b, skin.joints, skin.weights);
    let m = Rows(
        a.r0 * (1.0 - f) + b.r0 * f,
        a.r1 * (1.0 - f) + b.r1 * f,
        a.r2 * (1.0 - f) + b.r2 * f,
    );
    let p4 = vec4<f32>(in.position, 1.0);
    let n4 = vec4<f32>(in.normal, 0.0);
    let position = vec3<f32>(dot(m.r0, p4), dot(m.r1, p4), dot(m.r2, p4));
    let normal = vec3<f32>(dot(m.r0, n4), dot(m.r1, n4), dot(m.r2, n4));
    // From here as in vs_main (keep in step: every varying vs_main writes is
    // written here too). `out` is zero-initialised, so a varying left out is 0:
    // without `out.player` the team-masked texels of a skinned mesh go black
    // (pinned by skinning.rs `a_team_masked_texel_on_a_skinned_mesh_takes_the_player_colour`).
    let model = instance_model(in);
    var out: VertexOut;
    // The same product as before WP11.11c (view_proj * model first), so the goldens keep their bits.
    out.clip = globals.view_proj * model * vec4<f32>(position, 1.0);
    out.world = (model * vec4<f32>(position, 1.0)).xyz;
    out.normal = (model * vec4<f32>(normal, 0.0)).xyz;
    let team_colour = mute_team(in.color.rgb);
    // A tone of 0 leaves every bit.
    let toned = skin.joints.w == TONED && skin.weights.w == 0.0;
    let gain = select(1.0, 1.0 + skin.tone, toned);
    out.color = mix(in.material.rgb * gain, team_colour, max(in.material.a, 0.0));
    out.weight = in.color.a;
    out.uv = in.uv;
    out.team = max(in.material.a, 0.0);
    out.player = team_colour;
    return out;
}

// ---------------------------------------------------------------------------
// Running gear (WP11.11o, docs/rules/gear_data.md, docs/rules/vehicle_look.md): entry point `vs_gear` of
// the gear pipeline and of the sun shadow's gear caster; the fragment stage is `fs_main`'s. The vertex
// buffer 3 holds six floats a vertex: (ax, ay, rate, wrap_m) and (kind, channel). The instance's phases
// (metres driven by the left side, the right side and the aux channel) are the `w` of its first three
// matrix columns. The CPU copy of this math is sf_render::gear::displace: keep the two in step.

struct GearIn {
    @location(13) axle: vec4<f32>,
    @location(14) kind: vec2<f32>,
};

struct Geared {
    position: vec3<f32>,
    normal: vec3<f32>,
    uv: vec2<f32>,
};

fn gear_apply(in: VertexIn, g: GearIn) -> Geared {
    var out = Geared(in.position, in.normal, in.uv);
    var phase = in.model2.w;
    if (g.kind.y < 0.5) {
        phase = in.model0.w;
    } else if (g.kind.y < 1.5) {
        phase = in.model1.w;
    }
    // Phase 0 (and kind 0) is the model as authored, exactly.
    if (g.kind.x < 0.5 || phase == 0.0) {
        return out;
    }
    let rate = g.axle.z;
    let wrap = g.axle.w;
    if (wrap > 0.0) {
        phase = phase - wrap * floor(phase / wrap);
    }
    if (g.kind.x < 1.5) {
        // Spin about the axle through (ax, ay), along Z: forward is clockwise seen from +Z.
        var theta = -phase * rate;
        if (wrap <= 0.0) {
            theta = theta - 6.2831855 * floor(theta / 6.2831855 + 0.5);
        }
        let s = sin(theta);
        let c = cos(theta);
        let d = in.position.xy - g.axle.xy;
        out.position = vec3<f32>(g.axle.x + c * d.x - s * d.y, g.axle.y + s * d.x + c * d.y, in.position.z);
        out.normal = vec3<f32>(c * in.normal.x - s * in.normal.y, s * in.normal.x + c * in.normal.y, in.normal.z);
    } else if (g.kind.x < 2.5) {
        // Slide along the unit direction (ax, ay) by the phase.
        out.position = vec3<f32>(in.position.xy + g.axle.xy * phase, in.position.z);
    } else {
        out.uv = vec2<f32>(in.uv.x + phase * rate, in.uv.y);
    }
    return out;
}

@vertex
fn vs_gear(in: VertexIn, gear: GearIn) -> VertexOut {
    let moved = gear_apply(in, gear);
    let model = instance_model(in);
    var out: VertexOut;
    out.clip = globals.view_proj * model * vec4<f32>(moved.position, 1.0);
    out.world = (model * vec4<f32>(moved.position, 1.0)).xyz;
    out.normal = (model * vec4<f32>(moved.normal, 0.0)).xyz;
    let team_colour = mute_team(in.color.rgb);
    out.color = mix(in.material.rgb, team_colour, max(in.material.a, 0.0));
    out.glow = window_glow(in.material.a, in.model3);
    out.pane = window_place(in.material.a);
    out.weight = in.color.a;
    out.uv = moved.uv;
    out.team = max(in.material.a, 0.0);
    out.player = team_colour;
    return out;
}

// ---------------------------------------------------------------------------
// Cutout foliage (WP11.11g, docs/rules/foliage_look.md): leaf cards drawn with the alpha test, both faces,
// swaying in the wind. Entry points `vs_cutout`, `fs_cutout` (hard discard), `fs_cutout_a2c` (alpha to
// coverage, for MSAA) and `fs_cutout_shadow` (the sun shadow pass). Instancing, lighting and the sun
// shadow are the rigid path's.
//
// The vertex buffer 3 holds two floats a vertex: the sway weight (glTF COLOR_0 alpha) and the alpha
// cutoff of the part's material (0 = never dropped, for a vertex that is not foliage).

struct FoliageIn {
    @location(13) foliage: vec2<f32>,
};

struct CutoutOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) @interpolate(flat) weight: f32,
    @location(3) uv: vec2<f32>,
    @location(4) team: f32,
    @location(5) @interpolate(flat) player: vec3<f32>,
    @location(6) world: vec3<f32>,
    // The alpha cutoff, the same for every vertex of a primitive (flat: the exact value).
    @location(7) @interpolate(flat) cutoff: f32,
    @location(8) burn: vec4<f32>,
    @location(9) @interpolate(flat) keep: f32,
    @location(10) clump: vec3<f32>,
};

// How far the wind moves a vertex at `world` with sway weight `weight`, metres. Keep in step with
// sf_render::foliage::sway_offset (the CPU copy, which the tests compare with the picture).
fn wind_offset(world: vec3<f32>, weight: f32) -> vec3<f32> {
    let amp = globals.wind.z * weight;
    if (amp == 0.0) {
        return vec3<f32>(0.0);
    }
    let dir = globals.wind.xy;
    let across = vec2<f32>(-dir.y, dir.x);
    let ground = world.xz;
    let along = dot(ground, dir) * globals.wind2.x;
    let side = dot(ground, across) * globals.wind2.x;
    let sway = 0.5 + 0.5 * sin(globals.wind.w - along);
    let gust = 0.5 + 0.5 * sin(globals.wind2.y - along * 0.4);
    let lean = sway * (1.0 - globals.wind2.z + globals.wind2.z * gust);
    let flutter = sin(globals.wind.w * 3.1 - along * 1.3 + side * 0.7) * globals.wind2.w;
    let push = dir * (amp * lean) + across * (amp * lean * flutter);
    return vec3<f32>(push.x, -globals.wind3.x * amp * lean, push.y);
}

@vertex
fn vs_cutout(in: VertexIn, foliage: FoliageIn) -> CutoutOut {
    let model = instance_model(in);
    var out: CutoutOut;
    // The model's world position, then the wind on top: the sway is in metres of the world, whatever
    // the instance's scale.
    let burn = burn_of(in);
    let position = ragged(in.position, in.normal, burn);
    let at = (model * vec4<f32>(position, 1.0)).xyz;
    let world = at + wind_offset(at, foliage.foliage.x);
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    out.normal = (model * vec4<f32>(in.normal, 0.0)).xyz;
    let team_colour = mute_team(in.color.rgb);
    out.color = mix(in.material.rgb, team_colour, in.material.a);
    out.weight = in.color.a;
    if (in.model3.w < 0.0) {
        out.color = singed(in.material.rgb, in.color.rgb, -in.model3.w);
    }
    out.burn = burn;
    // Leaves (what sways) burn away in whole clumps; 1 keeps them all.
    out.keep = 1.0;
    if (in.model3.w < 0.0 && foliage.foliage.x > 0.0) {
        out.keep = fract(-in.model3.w);
        out.clump = in.position * length(in.model0.xyz) / CLUMP_M + vec3<f32>(in.model3.x, 0.0, in.model3.z);
    }
    out.uv = in.uv;
    out.team = in.material.a;
    out.player = team_colour;
    out.cutoff = foliage.foliage.y;
    return out;
}

// The cure of WP11.20w-1 (docs/rules/foliage_look.md "What a wood costs"), set by the cutout pipeline from
// foliage_look.ron. The values here are "no cure".
override LEAF_SHADOW_TAPS: u32 = 9u;

// `sun_visibility` for a leaf, with the number of taps of the look. Nine is that function itself. Four stand at
// the corners of a square of 2 x sqrt(2/3) steps, which spreads the shadow's edge as wide as the nine do. The way
// to the shadow map is the one of `sun_visibility`: keep the two in step.
fn leaf_visibility(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (LEAF_SHADOW_TAPS >= 9u) {
        return sun_visibility(world, n);
    }
    if (globals.shadow.x <= 0.0) {
        return 1.0;
    }
    let c = globals.shadow_view_proj * vec4<f32>(world + n * globals.shadow.w, 1.0);
    let p = c.xyz / c.w;
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0 || p.z < 0.0) {
        return 1.0;
    }
    if (LEAF_SHADOW_TAPS < 4u) {
        let one = textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv, p.z);
        return 1.0 - globals.shadow.x * (1.0 - one);
    }
    let o = globals.shadow.y * globals.shadow.z * 0.8165;
    let sum = textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + vec2<f32>(-o, -o), p.z)
        + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + vec2<f32>(o, -o), p.z)
        + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + vec2<f32>(-o, o), p.z)
        + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + vec2<f32>(o, o), p.z);
    return 1.0 - globals.shadow.x * (1.0 - sum * 0.25);
}

// The normal of a leaf as the viewer at `v` meets it. The leaves carry the normal of the crown they hang on, not of
// the flat card, so which face of the card is seen says nothing: a normal that points away from the viewer is
// mirrored in the plane across the view, which changes smoothly where a flip would jump. Straight on to the back of
// a flat card it is the flipped normal.
fn towards_viewer(n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    return n - 2.0 * min(dot(n, v), 0.0) * v;
}

// The shared body of the two scene fragment entries: the alpha test is the callers' (`keep` = the
// texel's coverage reached the cutoff), the colour is the rigid path's with the team mask off (the
// alpha channel is coverage here) and the normal turned to the viewer's side ([towards_viewer]).
fn cutout_colour(in: CutoutOut, sample: vec4<f32>) -> vec4<f32> {
    let texel = sample.rgb;
    let base = select(texel, vec3<f32>(1.0), in.team > 0.5);
    let albedo = highlighted(charred(in.color * base, in.burn), in.weight);
    let weight = model_weight(in.weight);
    if (in.keep < 0.985 && cell_hash(in.clump) >= in.keep) {
        discard;
    }
    if (weight < 1.0 && dither_threshold(in.clip.xy) >= weight) {
        discard;
    }
    let n = towards_viewer(normalize(in.normal), normalize(globals.eye.xyz - in.world));
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let lit = ambient + globals.light_color.rgb * (diffuse * leaf_visibility(in.world, n));
    return embers(vec4<f32>(albedo * lit, 1.0), in.burn);
}

@fragment
fn fs_cutout(in: CutoutOut) -> SceneOut {
    let sample = textureSample(base_color, base_sampler, in.uv);
    if (sample.a < in.cutoff) {
        discard;
    }
    return SceneOut(cutout_colour(in, sample), 0.0);
}

// Alpha to coverage: no discard, the coverage of the sample is the alpha the fragment writes, sharpened
// to the width of one pixel so that the edge is anti-aliased and not blurred. A vertex with cutoff 0
// (not foliage) is covered whole.
@fragment
fn fs_cutout_a2c(in: CutoutOut) -> SceneOut {
    let sample = textureSample(base_color, base_sampler, in.uv);
    let width = max(fwidth(sample.a), 1.0 / 256.0);
    var coverage = clamp((sample.a - in.cutoff) / width + 0.5, 0.0, 1.0);
    if (in.cutoff <= 0.0) {
        coverage = 1.0;
    }
    var c = cutout_colour(in, sample);
    c.a = coverage;
    return SceneOut(c, 0.0);
}

// The sun shadow pass: the same test (a hard one: the shadow map is one sample), no colour.
@fragment
fn fs_cutout_shadow(in: CutoutOut) {
    let sample = textureSample(base_color, base_sampler, in.uv);
    if (sample.a < in.cutoff || (in.keep < 0.985 && cell_hash(in.clump) >= in.keep)) {
        discard;
    }
}
