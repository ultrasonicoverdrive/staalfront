// Terrain shader (WP1.7, WP1.8, WP2.2, WP11.11j1): one vertex grid per chunk and level
// of detail, material per cell.
// The cell index is a texture (Rg8Uint, one texel per gameplay cell of 4 m, or
// per 1 m sample on a map without terrain types): red = layer of the material
// texture array, green = style bits (1 = flat, 2 = liquid). The fragment shader
// blends the four nearest cell centres with a narrow ramp around the cell
// border (so a cell stays pure in its middle), the border wobbles a little so a
// staircase of cells does not look like a chessboard, and where all four cells
// agree it takes a single texture sample. Materials live in a texture array and
// are sampled with world-space UVs. With terrain splatting enabled (WP11.11j1),
// grass-family cells sample the 5-layer albedo/height + normal/roughness arrays
// weighted by the per-metre mask and runtime wear map, using Mishkinis height
// blending across sublayers and grouped sim-type borders, fading to linear
// `far_mean` and smooth ramps at distance. Lighting as in scene.wgsl: one
// directional light + hemisphere ambient, Lambert (plus GGX/env specular on
// close-up splat ground); a flat style (water, a bridge deck) is lit as level
// ground, and a liquid gets a light line along its shore.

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

struct TerrainParams {
    // Size of the cell index texture in texels.
    index_size: vec2<i32>,
    // World size of one texture repeat in metres.
    tile_meters: f32,
    // Debug flags: bit 0 = tint chunks by their level of detail.
    flags: u32,
    // Debug cell grid opacity, 0 = off.
    grid_alpha: f32,
    // Metres in one gameplay cell: the spacing of the debug grid (B12).
    cell_meters: f32,
    // Metres per index texel.
    index_meters: f32,
    // Half the width of the blend ramp in texels (0.5 = centre to centre).
    ramp: f32,
    // How far borders wander, in texels; 0 = straight.
    wobble: f32,
    // Strength of the shore line, 0 = off.
    shore_amount: f32,
    shore_r: f32,
    shore_g: f32,
    shore_b: f32,
    pad: f32,
    // Fog of war (WP8.3). fog_on = 0 leaves the picture exactly as it was without fog.
    fog_on: u32,
    // How far fog pulls the terrain towards the tint, 0..1.
    fog_dim: f32,
    // The fog texture's size in cells.
    fog_w: f32,
    fog_h: f32,
    // Linear colours: the fog tint and shroud.
    tint_r: f32,
    tint_g: f32,
    tint_b: f32,
    shroud_r: f32,
    shroud_g: f32,
    shroud_b: f32,
    // Photo tiles (WP11.10-0). photo_on = 0 leaves the picture exactly as it was without them.
    photo_on: u32,
    // Repeat fix: step 1 (second sample at far_scale times the frequency, mixed by far_amount) and
    // step 2 (value noise with vary_freq lattice points per metre, scaling the colour by vary_amount).
    far_scale: f32,
    far_amount: f32,
    vary_freq: f32,
    vary_amount: f32,
    // Step 3: patches (value noise lattice points per metre) of random offsets blended; 0 = off.
    patch_freq: f32,
    // The grounds that lie over the grass family (ore WP11.11j4a, road and rock WP11.18c3): 0 = each is drawn as any
    // other type. How far the wheel bands of a road wander, metres.
    ground_on: u32,
    lane_wobble: f32,
    // Per terrain layer: the layer of the photo array (-1 = generated look) and 1 / repeat size in metres.
    photo_layer: array<vec4<i32>, 4>,
    photo_inv_tile: array<vec4<f32>, 4>,
    // Terrain splat (WP11.11j1). splat_on = 0 leaves the picture bit-identical to before j1.
    splat_on: u32,
    splat_family_mask: u32,
    splat_inv_tile: f32,
    splat_height_sharpness: f32,
    splat_mask_w: f32,
    splat_mask_h: f32,
    splat_normal_strength: f32,
    splat_specular: f32,
    splat_ambient_specular: f32,
    splat_min_roughness: f32,
    splat_specular_aa: f32,
    splat_wear_mud_start: f32,
    splat_detail_from_m: f32,
    splat_detail_until_m: f32,
    splat_far_scale: f32,
    splat_far_amount: f32,
    splat_vary_freq: f32,
    splat_vary_amount: f32,
    // How much of the wheel bands is worn away here and there, and how strong the streaks along them are.
    lane_broken: f32,
    lane_streak: f32,
    splat_far_mean: array<vec4<f32>, 5>,
    // Per terrain layer: how full of stones the ground is drawn, -1 = no ore.
    // Per terrain layer: -1 = no such ground, else twice its number below plus how full of stones it is drawn.
    ground_fill: array<vec4<f32>, 4>,
    // The grounds that lie over the grass family (0 ore, 1 road, 2 rock), six vectors each:
    //   edge  the ragged edge: noise lattice points per metre (coarse, fine), how far it moves, where stones begin
    //   soft  softness of a stone's outline near and far, the pull of its height, 1 / width of the edge
    //   dust  what lies on the earth under it: colour factor and amount
    //   f0    specular colour of its stones, and the number of texels a metre
    //   far   calmer far away: how much coarser the tile is sampled, the relief left, the footprint (log2 of texels a
    //         pixel) where that starts and 1 / the footprints it takes
    //   laid  lattice points per metre of the noise that picks the offset of the tile, the slow light and dark (lattice
    //         points per metre, amount), and its layer of the texture arrays
    grounds: array<vec4<f32>, 18>,
    // The fields of the splat: colour factor of the cool end (w: lattice points per metre of the finer noise) and
    // of the warm end (w: its share).
    splat_cool: vec4<f32>,
    splat_warm: vec4<f32>,
    // The ragged border of its layers: lattice points per metre, coarse and fine, and how far it moves.
    splat_fray: vec4<f32>,
    // What mud leaves of the light it reflects: wet earth, not slate under a blue sky.
    splat_mud_sheen: vec4<f32>,
    // The wheel bands of a lane: half the gauge, half the width of a band, the softness of its rim (m), its depth
    // as a slope; the colour of a band and its roughness factor; the colour of the damp middle and half its width.
    lane_band: vec4<f32>,
    lane_worn: vec4<f32>,
    lane_damp: vec4<f32>,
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

// The sun on the ground (WP11.18a): `sun_visibility` with a strength and a softness of the ground's own. With
// globals.shadow2.z at 0 it is `sun_visibility` itself. Otherwise 12 taps on a spiral disc of shadow2.y texels, turned
// for every pixel by interleaved gradient noise (Jimenez, 2014), so a wide soft edge has no bands. One text in
// terrain.wgsl, tufts.wgsl and decal.wgsl (a test compares).
fn ground_visibility(world: vec3<f32>, n: vec3<f32>, pixel: vec2<f32>) -> f32 {
    if (globals.shadow2.z <= 0.0 || globals.shadow.x <= 0.0) {
        return sun_visibility(world, n);
    }
    let c = globals.shadow_view_proj * vec4<f32>(world + n * globals.shadow.w, 1.0);
    let p = c.xyz / c.w;
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0 || p.z < 0.0) {
        return 1.0;
    }
    let turn = fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    let radius = globals.shadow2.y * globals.shadow.z;
    var sum = 0.0;
    for (var i = 0; i < 12; i = i + 1) {
        // The golden angle and the square root spread the taps evenly over the disc.
        let a = turn + f32(i) * 2.3999632;
        let o = vec2<f32>(cos(a), sin(a)) * (sqrt((f32(i) + 0.5) / 12.0) * radius);
        sum = sum + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + o, p.z);
    }
    return 1.0 - globals.shadow2.x * (1.0 - sum / 12.0);
}
@group(1) @binding(0) var materials: texture_2d_array<f32>;
@group(1) @binding(1) var material_sampler: sampler;
@group(1) @binding(2) var cell_index: texture_2d<u32>;
@group(1) @binding(3) var<uniform> params: TerrainParams;
// Fog of war (WP8.3): red = explored, green = visible, one texel per gameplay cell, filtered.
@group(1) @binding(4) var fog_map: texture_2d<f32>;
@group(1) @binding(5) var fog_sampler: sampler;
// Photo tiles (WP11.10-0), one layer per tile; a 1 x 1 dummy when there are none.
@group(1) @binding(6) var photo_tiles: texture_2d_array<f32>;
// Terrain splat arrays, weight mask, wear map and mask sampler (WP11.11j1).
@group(1) @binding(7) var splat_albedo: texture_2d_array<f32>;
@group(1) @binding(8) var splat_nr: texture_2d_array<f32>;
@group(1) @binding(9) var splat_weights: texture_2d<f32>;
@group(1) @binding(10) var wear_map: texture_2d<f32>;
@group(1) @binding(11) var splat_mask_sampler: sampler;
// Where the road runs (WP11.18c3, sf_render::road_map), one texel a metre: how far inside its edge (R, -2 to 2 m), how
// far from the middle of its lane (G, 0 to 4 m) and which way that grows (BA).
@group(1) @binding(12) var road_map: texture_2d<f32>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Level of detail of the mesh this vertex belongs to (0 = full detail).
    @location(2) lod: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world_xz: vec2<f32>,
    @location(2) @interpolate(flat) lod: u32,
    // Height of the surface, for the sun shadow (WP11.11c).
    @location(3) world_y: f32,
};

// Debug tint per level (linear light): red, orange, yellow, green, blue, purple.
// Mirrored by sf_render::lod::LOD_TINT for the tests.
fn lod_tint(level: u32) -> vec3<f32> {
    switch level {
        case 0u: { return vec3<f32>(0.80, 0.05, 0.05); }
        case 1u: { return vec3<f32>(1.00, 0.40, 0.02); }
        case 2u: { return vec3<f32>(0.90, 0.85, 0.05); }
        case 3u: { return vec3<f32>(0.05, 0.60, 0.10); }
        case 4u: { return vec3<f32>(0.05, 0.25, 1.00); }
        default: { return vec3<f32>(0.55, 0.10, 0.90); }
    }
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(in.position, 1.0);
    out.normal = in.normal;
    out.world_xz = in.position.xz;
    out.world_y = in.position.y;
    out.lod = in.lod;
    return out;
}

// Layer (x) and style bits (y) of an index texel; the map edge repeats.
fn cell_at(cell: vec2<i32>) -> vec2<u32> {
    let c = clamp(cell, vec2<i32>(0, 0), params.index_size - vec2<i32>(1, 1));
    return textureLoad(cell_index, c, 0).rg;
}

fn hash_cell(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 0x85ebca6bu ^ u32(p.y) * 0xc2b2ae35u;
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h >> 8u) / 16777216.0;
}

// Smooth value noise in 0..1, one lattice point per `1 / freq` metres.
fn value_noise(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let s = f * f * (vec2<f32>(3.0, 3.0) - 2.0 * f);
    let a = hash_cell(i);
    let b = hash_cell(i + vec2<i32>(1, 0));
    let c = hash_cell(i + vec2<i32>(0, 1));
    let d = hash_cell(i + vec2<i32>(1, 1));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

// One material sample. With photo tiles off, or for a layer without a tile, the generated texture;
// otherwise the photo tile with the repeat fix. `dpx` and `dpy` are the screen derivatives of the
// world position, taken before any branch.
fn sample_layer(
    p: vec2<f32>, uv: vec2<f32>, layer: i32,
    ddx: vec2<f32>, ddy: vec2<f32>, dpx: vec2<f32>, dpy: vec2<f32>,
) -> vec3<f32> {
    if (params.photo_on != 0u && layer >= 0 && layer < 16) {
        let k = u32(layer);
        let pl = params.photo_layer[k >> 2u][k & 3u];
        if (pl >= 0) {
            let inv = params.photo_inv_tile[k >> 2u][k & 3u];
            let puv = p * inv;
            var c: vec3<f32>;
            if (params.patch_freq > 0.0) {
                // Step 3: a slow noise picks, with its whole part, one of a set of random offsets of the
                // tile and, with its fractional part, how much of the next one is blended in. The two
                // meet with the same offset where the whole part changes, so there is no seam.
                let n = value_noise(p * params.patch_freq) * 8.0;
                let i = floor(n);
                let oa = sin(vec2<f32>(3.0, 7.0) * i);
                let ob = sin(vec2<f32>(3.0, 7.0) * (i + 1.0));
                let ca = textureSampleGrad(photo_tiles, material_sampler, puv + oa, pl, dpx * inv, dpy * inv).rgb;
                let cb = textureSampleGrad(photo_tiles, material_sampler, puv + ob, pl, dpx * inv, dpy * inv).rgb;
                c = mix(ca, cb, smoothstep(0.2, 0.8, fract(n)));
            } else {
                c = textureSampleGrad(photo_tiles, material_sampler, puv, pl, dpx * inv, dpy * inv).rgb;
            }
            if (params.far_amount > 0.0) {
                // Step 1: the same tile again, larger and shifted; its difference from the tile mean
                // (the top mip) modulates the colour, so the grid of the first sample is broken up.
                let fs = params.far_scale;
                let f = textureSampleGrad(
                    photo_tiles, material_sampler, puv * fs + vec2<f32>(0.37, 0.61), pl,
                    dpx * inv * fs, dpy * inv * fs).rgb;
                let mean = textureSampleLevel(photo_tiles, material_sampler, vec2<f32>(0.5, 0.5), pl, 20.0).rgb;
                // The ratio of the luminances, one number for all three channels, so the hue and the
                // mean colour of the tile stay as the build script graded them.
                let w = vec3<f32>(0.2126, 0.7152, 0.0722);
                let ratio = dot(f, w) / max(dot(mean, w), 0.002);
                c = c * mix(1.0, ratio, params.far_amount);
            }
            if (params.vary_amount > 0.0) {
                // Step 2: slow colour variation from the value noise the border wobble uses.
                let v = value_noise(p * params.vary_freq) * 2.0 - 1.0;
                c = c * (1.0 + params.vary_amount * v);
            }
            return c;
        }
    }
    return textureSampleGrad(materials, material_sampler, uv, layer, ddx, ddy).rgb;
}

// Chunk size in metres (32 terrain cells of 1 m), for the debug grid's chunk
// borders.
const CHUNK_METERS: f32 = 32.0;

// Anti-aliased line coverage `0..1` for lines every `period` metres, about
// `px` pixels wide. Fades out once the lines are closer than ~2 px, so a
// grazing view or a far zoom shows no moire.
fn grid_lines(p: vec2<f32>, period: f32, px: f32) -> f32 {
    let q = p / period;
    let w = max(fwidth(q), vec2<f32>(1e-6, 1e-6));
    let d = abs(fract(q - vec2<f32>(0.5, 0.5)) - vec2<f32>(0.5, 0.5)) / w;
    let nearest = min(d.x, d.y);
    let coverage = 1.0 - clamp(nearest - 0.5 * (px - 1.0), 0.0, 1.0);
    let pixels_per_line = 1.0 / max(w.x, w.y);
    let fade = clamp((pixels_per_line - 2.0) / 4.0, 0.0, 1.0);
    return coverage * fade;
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

const SPLAT_WEIGHT_EPS: f32 = 0.02;
const SPLAT_RAMP_TOP: f32 = 0.08;

fn is_splat_family(layer: u32) -> bool {
    return layer < 32u && (params.splat_family_mask & (1u << layer)) != 0u;
}

struct SplatEval {
    albedo: vec3<f32>,
    nxz: vec2<f32>,
    rough: f32,
    height: f32,
    detail_fade: f32,
    // The share of mud in what is seen.
    mud: f32,
};

// How far the detail of the ground has faded to its mean colour with the distance: 0 near, 1 far.
fn splat_detail_fade(world: vec3<f32>) -> f32 {
    if (dot(globals.eye.xyz, globals.eye.xyz) > 1e-6) {
        return smoothstep(params.splat_detail_from_m, params.splat_detail_until_m, length(world - globals.eye.xyz));
    }
    return 0.0;
}

// A share of the ground pushed about by a noise: most where it is half, not at all where it is nothing or all.
fn torn(share: f32, push: f32) -> f32 {
    return clamp(share + push * share * (1.0 - share), 0.0, 1.0);
}

fn eval_splat(
    world_xz: vec2<f32>,
    world: vec3<f32>,
    dpx: vec2<f32>,
    dpy: vec2<f32>,
) -> SplatEval {
    let mask_size = vec2<f32>(params.splat_mask_w, params.splat_mask_h);
    let mask_uv = world_xz / mask_size;
    let mask = textureSampleGrad(splat_weights, splat_mask_sampler, mask_uv, dpx / mask_size, dpy / mask_size);
    let green = max(1.0 - (mask.r + mask.g + mask.b + mask.a), 0.0);
    var w5 = array<f32, 5>(green, mask.r, mask.g, mask.b, mask.a);

    let wear = textureSampleLevel(wear_map, splat_mask_sampler, mask_uv, 0.0).r;
    if (wear > 0.0) {
        let mud_t = smoothstep(params.splat_wear_mud_start, 1.0, wear);
        let earth_t = clamp(wear / max(params.splat_wear_mud_start, 0.01), 0.0, 1.0);
        let strip = (w5[0] + w5[1]) * earth_t;
        w5[0] = w5[0] * (1.0 - earth_t);
        w5[1] = w5[1] * (1.0 - earth_t);
        w5[2] = w5[2] + strip;
        w5[0] = w5[0] * (1.0 - mud_t);
        w5[1] = w5[1] * (1.0 - mud_t);
        w5[2] = w5[2] * (1.0 - mud_t);
        w5[3] = w5[3] * (1.0 - mud_t) + mud_t;
        w5[4] = w5[4] * (1.0 - mud_t);
    }

    let detail_fade = splat_detail_fade(world);

    // Torn borders, one split at a time, so that a tear shows the neighbour and never a third layer: bare ground
    // against grass, then mud against the other bare ground, then dry grass against green.
    if (params.splat_fray.z > 0.0 && detail_fade < 1.0 && w5[0] < 1.0) {
        // Both noises stand askew to the metres of the mask and to each other: on one grid the tears line up into
        // small square steps.
        let askew = vec2<f32>(dot(world_xz, vec2<f32>(0.848, 0.530)), dot(world_xz, vec2<f32>(-0.530, 0.848)));
        let across = vec2<f32>(dot(world_xz, vec2<f32>(0.454, 0.891)), dot(world_xz, vec2<f32>(-0.891, 0.454)));
        let ragged = 0.55 * value_noise(askew * params.splat_fray.x + vec2<f32>(5.0, 19.0))
            + 0.45 * value_noise(across * params.splat_fray.y + vec2<f32>(23.7, 11.3)) - 0.5;
        let push = params.splat_fray.z * ragged * (1.0 - detail_fade);
        let bare = min(w5[2] + w5[3] + w5[4], 1.0);
        let grass = w5[0] + w5[1];
        let bare_new = torn(bare, push);
        if (bare > 0.0) {
            let mud = w5[3] / bare;
            let mud_new = torn(mud, push);
            let rest = bare_new * (1.0 - mud_new) / max(bare - w5[3], 1e-4);
            w5[2] = w5[2] * rest;
            w5[4] = w5[4] * rest;
            w5[3] = bare_new * mud_new;
        }
        if (grass > 0.0) {
            let dry_new = torn(w5[1] / grass, push);
            w5[1] = (1.0 - bare_new) * dry_new;
            w5[0] = (1.0 - bare_new) * (1.0 - dry_new);
        }
    }

    var far_alb = vec3<f32>(0.0);
    var fh = 0.0;
    for (var i = 0; i < 5; i = i + 1) {
        far_alb = far_alb + params.splat_far_mean[i].rgb * w5[i];
        fh = fh + params.splat_far_mean[i].w * w5[i];
    }

    var out: SplatEval;
    out.detail_fade = detail_fade;
    if (detail_fade >= 1.0) {
        out.albedo = far_alb;
        out.nxz = vec2<f32>(0.0, 0.0);
        out.rough = 1.0;
        out.height = fh;
        out.mud = 0.0;
        return out;
    }

    let suv = world_xz * params.splat_inv_tile;
    let sddx = dpx * params.splat_inv_tile;
    let sddy = dpy * params.splat_inv_tile;

    var cols: array<vec3<f32>, 5>;
    var heights: array<f32, 5>;
    var scores: array<f32, 5>;
    var max_score = -1e9;
    var dom = 0;
    var dom_w = -1.0;

    for (var i = 0; i < 5; i = i + 1) {
        cols[i] = vec3<f32>(0.0);
        heights[i] = 0.0;
        scores[i] = -1e9;
        if (w5[i] >= SPLAT_WEIGHT_EPS) {
            let a = textureSampleGrad(splat_albedo, material_sampler, suv, i, sddx, sddy);
            cols[i] = a.rgb;
            heights[i] = a.a;
            let hr = clamp((w5[i] - SPLAT_WEIGHT_EPS) / (SPLAT_RAMP_TOP - SPLAT_WEIGHT_EPS), 0.0, 1.0);
            let s = a.a * hr + w5[i];
            scores[i] = s;
            if (s > max_score) {
                max_score = s;
            }
            if (w5[i] > dom_w) {
                dom_w = w5[i];
                dom = i;
            }
        }
    }

    if (dom_w >= 0.0 && params.splat_far_amount > 0.0) {
        let fs = params.splat_far_scale;
        let f = textureSampleGrad(
            splat_albedo, material_sampler, suv * fs + vec2<f32>(0.37, 0.61), dom,
            sddx * fs, sddy * fs,
        ).rgb;
        let mean = params.splat_far_mean[dom].rgb;
        let lw = vec3<f32>(0.2126, 0.7152, 0.0722);
        let ratio = dot(f, lw) / max(dot(mean, lw), 0.002);
        cols[dom] = cols[dom] * mix(1.0, ratio, params.splat_far_amount);
    }

    let ma = max_score - params.splat_height_sharpness;
    var bsum = 0.0;
    var bw: array<f32, 5>;
    for (var i = 0; i < 5; i = i + 1) {
        if (w5[i] >= SPLAT_WEIGHT_EPS) {
            let b = max(scores[i] - ma, 0.0);
            bw[i] = b;
            bsum = bsum + b;
        } else {
            bw[i] = 0.0;
        }
    }
    var det_alb = vec3<f32>(0.0);
    var det_nxz = vec2<f32>(0.0);
    var det_rough = 0.0;
    var det_h = 0.0;
    // The share of green grass in what is seen, and of green and dry grass.
    var det_green = 0.0;
    var det_grass = 0.0;
    out.mud = 0.0;
    if (bsum > 0.0) {
        let inv_b = 1.0 / bsum;
        det_green = bw[0] * inv_b;
        det_grass = (bw[0] + bw[1]) * inv_b;
        out.mud = bw[3] * inv_b;
        for (var i = 0; i < 5; i = i + 1) {
            if (bw[i] > 0.0) {
                let k = bw[i] * inv_b;
                det_alb = det_alb + cols[i] * k;
                det_h = det_h + heights[i] * k;
                // Deferred fetch: hoisted sddx/sddy keep explicit gradients valid in non-uniform flow.
                let nr = textureSampleGrad(splat_nr, material_sampler, suv, i, sddx, sddy);
                // Splat _nr stores R = +X, G = +Z (rows downward) as 128 + 127 * n.
                let nxz = vec2<f32>(
                    (nr.r * 255.0 - 128.0) / 127.0,
                    (nr.g * 255.0 - 128.0) / 127.0,
                );
                det_nxz = det_nxz + nxz * k;
                det_rough = det_rough + nr.b * k;
            }
        }
    } else {
        det_alb = far_alb;
        det_rough = 1.0;
        det_h = 0.5;
    }

    if (params.splat_vary_amount > 0.0) {
        let v = mix(
            value_noise(world_xz * params.splat_vary_freq),
            value_noise(world_xz * params.splat_cool.w + vec2<f32>(41.0, 3.0)),
            params.splat_warm.w,
        );
        // Nothing in the middle of the noise. Only green grass goes to the cool, dark end: dark earth or dry grass
        // would come too near the uniforms (tests/terrain_readability.rs). Bare ground takes no warm end
        // either: earth would come near the colour of a road.
        let one = vec3<f32>(1.0);
        let cool = mix(one, params.splat_cool.rgb, clamp(1.0 - 2.0 * v, 0.0, 1.0) * det_green);
        let warm = mix(one, params.splat_warm.rgb, clamp(2.0 * v - 1.0, 0.0, 1.0) * det_grass);
        det_alb = det_alb * mix(one, cool * warm, params.splat_vary_amount);
    }

    out.albedo = mix(det_alb, far_alb, detail_fade);
    out.nxz = det_nxz * (1.0 - detail_fade);
    out.rough = mix(det_rough, 1.0, detail_fade);
    out.height = mix(det_h, fh, detail_fade);
    return out;
}

// The numbers of the grounds that lie over the grass family: see `grounds` in TerrainParams.
const GROUND_ROAD: u32 = 1u;
const G_EDGE: u32 = 0u;
const G_SOFT: u32 = 1u;
const G_DUST: u32 = 2u;
const G_F0: u32 = 3u;
const G_FAR: u32 = 4u;
const G_LAID: u32 = 5u;

fn ground_num(g: u32, what: u32) -> vec4<f32> {
    return params.grounds[g * 6u + what];
}

// The place on the tile, or the gradient, for a patch whose axes are swapped when `turned`.
fn turned_uv(uv: vec2<f32>, turned: bool) -> vec2<f32> {
    return select(uv, uv.yx, turned);
}

// One end of the repeat break of a ground: the tile at its `k`-th offset.
fn ground_offset(k: f32) -> vec2<f32> {
    return sin(vec2<f32>(3.0, 7.0) * k);
}

// The tile of a ground for the patch `k`. The gradients are explicit, so the samples may stand in a branch.
fn ground_albedo(layer: i32, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>, k: f32, turned: bool) -> vec4<f32> {
    return textureSampleGrad(splat_albedo, material_sampler, turned_uv(uv, turned) + ground_offset(k), layer,
        turned_uv(gx, turned), turned_uv(gy, turned));
}

fn ground_relief(layer: i32, uv: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>, k: f32, turned: bool) -> vec4<f32> {
    let nr = textureSampleGrad(splat_nr, material_sampler, turned_uv(uv, turned) + ground_offset(k), layer,
        turned_uv(gx, turned), turned_uv(gy, turned));
    return select(nr, nr.grba, turned);
}

// The fill from which a ground hides the earth under it.
const GROUND_COVERS_ALL: f32 = 1.1;

struct GroundEval {
    albedo: vec3<f32>,
    // How much of the pixel is this ground, 0..1; the rest is the earth under it.
    cover: f32,
    nxz: vec2<f32>,
    rough: f32,
};

// The ground `g` where `fill` of its stones lie: a stone shows while its rank is under the fill.
fn eval_ground(g: u32, p: vec2<f32>, fill: f32, dpx: vec2<f32>, dpy: vec2<f32>) -> GroundEval {
    let uv = p * params.splat_inv_tile;
    let far_num = ground_num(g, G_FAR);
    let laid = ground_num(g, G_LAID);
    let soft_num = ground_num(g, G_SOFT);
    let layer = i32(laid.w);
    // Seen from far the ground is sampled coarser than a pixel, so that the small stones melt into the large ones:
    // no restless grit and no shimmer.
    let lod = log2(max(max(length(dpx), length(dpy)) * ground_num(g, G_F0).w, 0.001));
    let far = clamp((lod - far_num.z) * far_num.w, 0.0, 1.0);
    let coarse = params.splat_inv_tile * (1.0 + far_num.x * far);
    let gx = dpx * coarse;
    let gy = dpy * coarse;
    // The 4 m tile must not show as a grid: patches of a few metres take it at another offset, and every other patch
    // takes it turned (its axes swapped), so the heaps of the tile do not all lie the same way. Where two patches meet
    // the higher stone wins: most stones stay whole there, but a seam can still cut one. Four steps of the noise, not
    // more: a patch narrower than a stone cuts it on both sides, and the cuts show as arcs.
    let n = value_noise(p * laid.x) * 4.0;
    let k = floor(n);
    let odd = fract(k * 0.5) > 0.25;
    // The heart of a patch takes one offset, the wide rim where two patches meet both.
    let t = clamp((n - k - 0.1) / 0.8, 0.0, 1.0);
    var c = vec4<f32>(0.0);
    var nr = vec4<f32>(0.0);
    if (t < 1.0) {
        c = ground_albedo(layer, uv, gx, gy, k, odd);
        nr = ground_relief(layer, uv, gx, gy, k, odd);
    }
    if (t > 0.0) {
        let cb = ground_albedo(layer, uv, gx, gy, k + 1.0, !odd);
        let nb = ground_relief(layer, uv, gx, gy, k + 1.0, !odd);
        let lean = (t * 2.0 - 1.0) + (cb.a - c.a) * 1.5 * 4.0 * t * (1.0 - t);
        let w = select(smoothstep(-0.1, 0.1, lean), 1.0, t >= 1.0);
        c = mix(c, cb, w);
        nr = mix(nr, nb, w);
    }
    // Far away the rank of a texel is the mean of many stones, so the test gets softer with the footprint.
    // The numbers are the size of the stones: from 5 texels a pixel the small ones melt, at 73 the large ones have.
    let soft = mix(soft_num.x, soft_num.y, clamp((lod - 2.2) / 4.0, 0.0, 1.0));
    var out: GroundEval;
    let test_rank = smoothstep(-soft, soft, fill - nr.a + soft_num.z * (c.a - 0.45)) * smoothstep(0.0, 0.06, fill);
    // Every rank lies at 1; a little over it nothing of the earth is left at any distance.
    out.cover = max(test_rank, smoothstep(1.0, GROUND_COVERS_ALL, fill));
    let v = value_noise(p * laid.y) * 2.0 - 1.0;
    out.albedo = c.rgb * (1.0 + laid.z * v);
    out.nxz = (nr.rg * 255.0 - 128.0) / 127.0 * mix(1.0, far_num.y, far);
    out.rough = nr.b;
    return out;
}

// What wheels made of a road (WP11.18c3), at `lane` metres from the middle of its lane, `away` pointing from that
// middle: two worn, slightly sunken bands with streaks along them, and a darker damp strip between them.
fn wear_lanes(road: GroundEval, p: vec2<f32>, lane: f32, away: vec2<f32>) -> GroundEval {
    var out = road;
    // The bands wander a little and are worn away here and there.
    let slow = value_noise(p * 0.31 + vec2<f32>(3.0, 47.0));
    let at = lane + params.lane_wobble * (slow - 0.5);
    let kept = 1.0 - params.lane_broken * smoothstep(0.45, 0.85, value_noise(p * 0.23 + vec2<f32>(71.0, 9.0)));
    let off = at - params.lane_band.x;
    let rim = clamp((abs(off) - params.lane_band.y) / params.lane_band.z, 0.0, 1.0);
    let band = (1.0 - rim * rim * (3.0 - 2.0 * rim)) * kept;
    // Long along the lane and narrow across it: the noise is read across by the distance to the middle.
    let streak = value_noise(vec2<f32>(at * 9.0, (p.x + 0.37 * p.y) * 0.45)) - 0.5;
    let damp = (1.0 - smoothstep(0.3 * params.lane_damp.w, params.lane_damp.w, lane)) * (0.55 + 0.45 * slow);
    out.albedo = out.albedo * mix(vec3<f32>(1.0), params.lane_worn.rgb, band) * (1.0 + params.lane_streak * streak)
        * mix(vec3<f32>(1.0), params.lane_damp.rgb, damp);
    // The rims slope down into the band from both sides; in the band the stones are pressed flat.
    let slope = params.lane_band.w * 4.0 * rim * (1.0 - rim) * sign(off) * kept;
    out.nxz = out.nxz * (1.0 - 0.5 * band) - away * slope;
    out.rough = clamp(out.rough * mix(1.0, params.lane_worn.w, band), 0.0, 1.0);
    return out;
}

// What `ground_fill` says of a terrain layer.
fn ground_of(layer: u32) -> f32 {
    if (layer >= 16u) {
        return -1.0;
    }
    return params.ground_fill[layer >> 2u][layer & 3u];
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = in.world_xz / params.tile_meters;
    // Derivatives before any branch: the texture samples below sit in
    // non-uniform control flow and so take explicit gradients.
    let ddx = dpdx(uv);
    let ddy = dpdy(uv);
    let dpx = dpdx(in.world_xz);
    let dpy = dpdy(in.world_xz);
    let world = vec3<f32>(in.world_xz.x, in.world_y, in.world_xz.y);
    // Index texel centres sit at integer + 0.5; the four nearest are blended.
    let q = in.world_xz / params.index_meters - vec2<f32>(0.5, 0.5);
    let footprint = max(fwidth(q.x), fwidth(q.y));
    let base = vec2<i32>(floor(q));
    let c00 = cell_at(base);
    let c10 = cell_at(base + vec2<i32>(1, 0));
    let c01 = cell_at(base + vec2<i32>(0, 1));
    let c11 = cell_at(base + vec2<i32>(1, 1));

    var albedo: vec3<f32>;
    var flat_weight: f32;
    var liquid_weight: f32;
    var splat_weight = 0.0;
    var splat_nxz = vec2<f32>(0.0, 0.0);
    var splat_rough = 1.0;
    var splat_fade = 1.0;
    var splat_f0 = vec3<f32>(0.04);
    var splat_mud = 0.0;
    if (all(c00 == c10) && all(c00 == c01) && all(c00 == c11)) {
        // Inside a uniform stretch: one sample, no weights.
        let ground = ground_of(c00.x);
        if (params.ground_on != 0u && ground >= 0.0 && ground - 2.0 * floor(ground * 0.5) >= GROUND_COVERS_ALL) {
            // The middle of a full field of ore, of a road or of rock: the earth would be hidden, so it is not worked out.
            albedo = vec3<f32>(0.0);
            splat_weight = 1.0;
            splat_fade = splat_detail_fade(world);
        } else if (params.splat_on != 0u && is_splat_family(c00.x)) {
            let s = eval_splat(in.world_xz, world, dpx, dpy);
            albedo = s.albedo;
            splat_weight = 1.0;
            splat_nxz = s.nxz;
            splat_rough = s.rough;
            splat_mud = s.mud;
            splat_fade = s.detail_fade;
        } else {
            albedo = sample_layer(in.world_xz, uv, i32(c00.x), ddx, ddy, dpx, dpy);
        }
        flat_weight = f32(c00.y & 1u);
        liquid_weight = f32((c00.y >> 1u) & 1u);
    } else {
        var f = fract(q);
        // The border (f = 0.5) wanders by up to `wobble` texels; far away,
        // where a pixel covers a good part of a cell, it stays put.
        if (params.wobble > 0.0) {
            let near = 1.0 - smoothstep(0.1, 0.4, footprint);
            let n = vec2<f32>(
                value_noise(in.world_xz * 0.9),
                value_noise(in.world_xz * 0.9 + vec2<f32>(31.7, 17.3)));
            // The shift fades to nothing at the texel centres (f = 0 and 1), so
            // the picture stays continuous where `base` changes.
            let window = 4.0 * f * (vec2<f32>(1.0, 1.0) - f);
            f = clamp(
                f + (n - vec2<f32>(0.5, 0.5)) * 2.0 * params.wobble * near * window,
                vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
        }
        // Ramp of `ramp` texels either side of the border, at least as wide as
        // a pixel so the border does not alias when zoomed out.
        let r = clamp(max(params.ramp, 0.5 * footprint), 0.001, 0.5);
        let w = smoothstep(vec2<f32>(0.5 - r, 0.5 - r), vec2<f32>(0.5 + r, 0.5 + r), f);
        let w4 = vec4<f32>(
            (1.0 - w.x) * (1.0 - w.y), w.x * (1.0 - w.y),
            (1.0 - w.x) * w.y, w.x * w.y);
        let flat4 = vec4<f32>(f32(c00.y & 1u), f32(c10.y & 1u), f32(c01.y & 1u), f32(c11.y & 1u));
        let liquid4 = vec4<f32>(
            f32((c00.y >> 1u) & 1u), f32((c10.y >> 1u) & 1u),
            f32((c01.y >> 1u) & 1u), f32((c11.y >> 1u) & 1u));

        let fam00 = params.splat_on != 0u && is_splat_family(c00.x);
        let fam10 = params.splat_on != 0u && is_splat_family(c10.x);
        let fam01 = params.splat_on != 0u && is_splat_family(c01.x);
        let fam11 = params.splat_on != 0u && is_splat_family(c11.x);
        if (fam00 || fam10 || fam01 || fam11) {
            let s_eval = eval_splat(in.world_xz, world, dpx, dpy);
            // Group matching materials (all grass-family corners together, and duplicate
            // non-grass layer IDs together) BEFORE Mishkinis scoring so a 3-vs-1 border
            // uses summed weights rather than letting the lone corner outscore three splits.
            // Unrolled pairwise merge avoids dynamic-indexed local arrays (FXC register spills).
            let m01 = (fam00 && fam10) || (!fam00 && !fam10 && c00.x == c10.x);
            let m02 = (fam00 && fam01) || (!fam00 && !fam01 && c00.x == c01.x);
            let m03 = (fam00 && fam11) || (!fam00 && !fam11 && c00.x == c11.x);
            let m12 = !m01 && ((fam10 && fam01) || (!fam10 && !fam01 && c10.x == c01.x));
            let m13 = !m01 && ((fam10 && fam11) || (!fam10 && !fam11 && c10.x == c11.x));
            let m23 = !m02 && !m12 && ((fam01 && fam11) || (!fam01 && !fam11 && c01.x == c11.x));

            let gw = vec4<f32>(
                w4.x + select(0.0, w4.y, m01) + select(0.0, w4.z, m02) + select(0.0, w4.w, m03),
                select(w4.y + select(0.0, w4.z, m12) + select(0.0, w4.w, m13), 0.0, m01),
                select(w4.z + select(0.0, w4.w, m23), 0.0, m02 || m12),
                select(w4.w, 0.0, m03 || m13 || m23),
            );

            var t0 = vec3<f32>(0.0);
            var t1 = vec3<f32>(0.0);
            var t2 = vec3<f32>(0.0);
            var t3 = vec3<f32>(0.0);
            if (gw.x > 0.0) {
                if (fam00) { t0 = s_eval.albedo; } else { t0 = sample_layer(in.world_xz, uv, i32(c00.x), ddx, ddy, dpx, dpy); }
            }
            if (gw.y > 0.0) {
                if (fam10) { t1 = s_eval.albedo; } else { t1 = sample_layer(in.world_xz, uv, i32(c10.x), ddx, ddy, dpx, dpy); }
            }
            if (gw.z > 0.0) {
                if (fam01) { t2 = s_eval.albedo; } else { t2 = sample_layer(in.world_xz, uv, i32(c01.x), ddx, ddy, dpx, dpy); }
            }
            if (gw.w > 0.0) {
                if (fam11) { t3 = s_eval.albedo; } else { t3 = sample_layer(in.world_xz, uv, i32(c11.x), ddx, ddy, dpx, dpy); }
            }

            let hs = vec4<f32>(
                select(0.5, s_eval.height, fam00),
                select(0.5, s_eval.height, fam10),
                select(0.5, s_eval.height, fam01),
                select(0.5, s_eval.height, fam11),
            );
            let hr = clamp((gw - vec4<f32>(SPLAT_WEIGHT_EPS)) / (SPLAT_RAMP_TOP - SPLAT_WEIGHT_EPS), vec4<f32>(0.0), vec4<f32>(1.0));
            let g_on = gw >= vec4<f32>(SPLAT_WEIGHT_EPS);
            let sc = select(vec4<f32>(-1e9), hs * hr + gw, g_on);
            let ms = max(max(sc.x, sc.y), max(sc.z, sc.w));
            let ma = ms - params.splat_height_sharpness;
            var bw4 = select(vec4<f32>(0.0), max(sc - vec4<f32>(ma), vec4<f32>(0.0)), g_on);
            let bsum = bw4.x + bw4.y + bw4.z + bw4.w;
            if (bsum > 0.0) {
                bw4 = bw4 / bsum;
            } else {
                bw4 = gw;
            }
            // Relax height-blended borders back to the smooth ramp as detail fades at far zoom.
            let bw4_eff = mix(bw4, gw, s_eval.detail_fade);
            albedo = t0 * bw4_eff.x + t1 * bw4_eff.y + t2 * bw4_eff.z + t3 * bw4_eff.w;
            // Keep flat/liquid weights on the smooth border ramp so shore foam stays continuous.
            flat_weight = dot(w4, flat4);
            liquid_weight = dot(w4, liquid4);
            let fam_vec = vec4<f32>(f32(fam00), f32(fam10), f32(fam01), f32(fam11));
            splat_weight = dot(bw4_eff, fam_vec);
            splat_nxz = s_eval.nxz * splat_weight;
            splat_rough = mix(1.0, s_eval.rough, splat_weight);
            splat_mud = s_eval.mud;
            splat_fade = s_eval.detail_fade;
        } else {
            let t00 = sample_layer(in.world_xz, uv, i32(c00.x), ddx, ddy, dpx, dpy);
            let t10 = sample_layer(in.world_xz, uv, i32(c10.x), ddx, ddy, dpx, dpy);
            let t01 = sample_layer(in.world_xz, uv, i32(c01.x), ddx, ddy, dpx, dpy);
            let t11 = sample_layer(in.world_xz, uv, i32(c11.x), ddx, ddy, dpx, dpy);
            albedo = mix(mix(t00, t10, w.x), mix(t01, t11, w.x), w.y);
            flat_weight = dot(w4, flat4);
            liquid_weight = dot(w4, liquid4);
        }
    }
    // Ore, road and rock lie on the grass family's earth (they are members of the family while they are on). Their stones
    // thin out over the edge, blended between the four cell centres and frayed by two noises.
    if (params.ground_on != 0u && splat_weight > 0.0) {
        let of4 = vec4<f32>(ground_of(c00.x), ground_of(c10.x), ground_of(c01.x), ground_of(c11.x));
        if (any(of4 >= vec4<f32>(0.0))) {
            let kind4 = floor(of4 * 0.5);
            let fill4 = of4 - 2.0 * kind4;
            let b = fract(q);
            let b4 = vec4<f32>(
                (1.0 - b.x) * (1.0 - b.y), b.x * (1.0 - b.y), (1.0 - b.x) * b.y, b.x * b.y);
            // Only the grounds that are here: inside a field that is one. A cell with none has the kind -1.
            let last = u32(max(max(kind4.x, kind4.y), max(kind4.z, kind4.w)));
            let some4 = select(kind4, vec4<f32>(3.0), kind4 < vec4<f32>(0.0));
            let first = u32(min(min(some4.x, some4.y), min(some4.z, some4.w)));
            for (var g = first; g <= last; g = g + 1u) {
                // No ground has the number -1, so its cells weigh nothing here.
                let k4 = b4 * select(vec4<f32>(0.0), vec4<f32>(1.0), kind4 == vec4<f32>(f32(g)));
                let inside = k4.x + k4.y + k4.z + k4.w;
                if (inside <= 0.0) {
                    continue;
                }
                let edge = ground_num(g, G_EDGE);
                // In the middle of a field the fraying is multiplied by zero, so the noises are not worked out.
                var ragged = 0.0;
                if (inside < 1.0) {
                    ragged = 0.55 * value_noise(in.world_xz * edge.x + vec2<f32>(13.0, 7.0))
                        + 0.45 * value_noise(in.world_xz * edge.y + vec2<f32>(31.7, 17.3)) - 0.5;
                }
                var way = vec4<f32>(0.0);
                var share = inside;
                if (g == GROUND_ROAD) {
                    // A road keeps to its own line, not to its cells: a staircase of cells is a slanting road.
                    way = textureSampleLevel(road_map, splat_mask_sampler,
                        in.world_xz / vec2<f32>(params.splat_mask_w, params.splat_mask_h), 0.0);
                    if (inside < 1.0) {
                        share = way.r * smoothstep(0.0, 0.12, inside);
                    }
                }
                let moved = share + edge.z * share * (1.0 - share) * ragged - edge.w;
                let e = clamp(moved * ground_num(g, G_SOFT).w, 0.0, 1.0);
                let fill = dot(k4, fill4) / inside * e;
                let dust_num = ground_num(g, G_DUST);
                let dust = dust_num.w * smoothstep(0.0, 0.8, e);
                albedo = albedo * mix(vec3<f32>(1.0), dust_num.rgb, dust * splat_weight);
                if (fill > 0.0) {
                    var laid = eval_ground(g, in.world_xz, fill, dpx, dpy);
                    if (g == GROUND_ROAD) {
                        laid = wear_lanes(laid, in.world_xz, way.g * 4.0, way.ba * 2.0 - 1.0);
                    }
                    let k = laid.cover * splat_weight;
                    albedo = mix(albedo, laid.albedo, k);
                    splat_nxz = mix(splat_nxz, laid.nxz * (1.0 - splat_fade), k);
                    splat_rough = mix(splat_rough, laid.rough, k);
                    splat_f0 = mix(splat_f0, ground_num(g, G_F0).rgb, k);
                    splat_mud = splat_mud * (1.0 - k);
                }
            }
        }
    }
    // A light line where a liquid meets something else: strongest where the
    // liquid and the rest weigh the same.
    let shore = 4.0 * liquid_weight * (1.0 - liquid_weight);
    albedo = mix(albedo, vec3<f32>(params.shore_r, params.shore_g, params.shore_b), params.shore_amount * shore);
    if ((params.flags & 1u) != 0u) {
        albedo = mix(albedo, lod_tint(in.lod), 0.6);
    }
    // Debug cell grid: a line every gameplay cell (4 m), chunk borders heavier
    // and warm. Skipped
    // entirely when off. `grid_alpha` is a uniform, so the branch is uniform
    // control flow and `fwidth` inside it is allowed.
    if (params.grid_alpha > 0.0) {
        let cell_lines = grid_lines(in.world_xz, params.cell_meters, 1.0);
        let chunk_lines = grid_lines(in.world_xz, CHUNK_METERS, 2.0);
        albedo = mix(albedo, vec3<f32>(0.0, 0.0, 0.0), 0.55 * cell_lines * params.grid_alpha);
        albedo = mix(albedo, vec3<f32>(1.0, 0.75, 0.1), 0.9 * chunk_lines * params.grid_alpha);
    }

    // Flat styles are lit as level ground.
    let gn = normalize(mix(normalize(in.normal), vec3<f32>(0.0, 1.0, 0.0), flat_weight));
    var n = gn;
    if (params.splat_on != 0u && splat_weight > 0.0) {
        let s_nx = splat_nxz.x * params.splat_normal_strength;
        let s_nz = splat_nxz.y * params.splat_normal_strength;
        let s_len2 = s_nx * s_nx + s_nz * s_nz;
        let s_scale = select(1.0, inverseSqrt(s_len2), s_len2 > 0.99);
        let nx = s_nx * s_scale;
        let nz = s_nz * s_scale;
        let ny = sqrt(max(1.0 - nx * nx - nz * nz, 0.0));
        let tx = normalize(vec3<f32>(gn.y, -gn.x, 0.0));
        let tz = normalize(cross(tx, gn));
        n = normalize(tx * nx + gn * ny + tz * nz);
    }
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    // Hemisphere ambient (WP11.11b), as in scene.wgsl.
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let sun_vis = ground_visibility(world, n, in.clip.xy);
    let lit = ambient + globals.light_color.rgb * (diffuse * sun_vis);
    var color = albedo * lit;
    // Compute screen-space normal derivatives in uniform control flow for specular AA.
    let dnx = dpdx(n);
    let dny = dpdy(n);
    if (params.splat_on != 0u && splat_weight > 0.0 && splat_fade < 1.0 && dot(globals.eye.xyz, globals.eye.xyz) > 1e-6) {
        let v = normalize(globals.eye.xyz - world);
        let rough = max(splat_rough, params.splat_min_roughness);
        let f0 = splat_f0;
        let var_n = clamp(params.splat_specular_aa * (dot(dnx, dnx) + dot(dny, dny)), 0.0, 0.25);
        let alpha = rough * rough;
        let a2 = clamp(alpha * alpha + var_n, 0.0001, 1.0);
        let spec_sun = sun_specular(n, v, globals.light_dir.xyz, a2, f0)
            * globals.light_color.rgb * sun_vis * params.splat_specular;
        let spec_env = env_specular(n, v, rough, f0, params.splat_ambient_specular);
        let sheen = mix(vec3<f32>(1.0), params.splat_mud_sheen.rgb, splat_mud);
        color = color + (spec_sun + spec_env) * sheen * ((1.0 - splat_fade) * splat_weight);
    }
    if (params.fog_on != 0u) {
        // Texel centres are the cell centres, so the bilinear filter ramps across the cell borders;
        // the smoothstep rounds the ends of the ramp. Shroud is where nothing was explored, fog where
        // it was explored but is not visible.
        let fog_uv = in.world_xz / (params.cell_meters * vec2<f32>(params.fog_w, params.fog_h));
        let seen = textureSampleLevel(fog_map, fog_sampler, fog_uv, 0.0).rg;
        let explored = smoothstep(0.0, 1.0, seen.r);
        let visible = smoothstep(0.0, 1.0, seen.g);
        let fogged = mix(color, vec3<f32>(params.tint_r, params.tint_g, params.tint_b), params.fog_dim);
        let shown = mix(fogged, color, visible);
        color = mix(vec3<f32>(params.shroud_r, params.shroud_g, params.shroud_b), shown, explored);
    }
    return vec4<f32>(color, 1.0);
}
