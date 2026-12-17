// Terrain shader (WP1.7, WP1.8, WP2.2): one vertex grid per chunk and level
// of detail, material per cell.
// The cell index is a texture (Rg8Uint, one texel per gameplay cell of 4 m, or
// per 1 m sample on a map without terrain types): red = layer of the material
// texture array, green = style bits (1 = flat, 2 = liquid). The fragment shader
// blends the four nearest cell centres with a narrow ramp around the cell
// border (so a cell stays pure in its middle), the border wobbles a little so a
// staircase of cells does not look like a chessboard, and where all four cells
// agree it takes a single texture sample. Materials live in a texture array and
// are sampled with world-space UVs. Lighting as in scene.wgsl: one directional
// light + ambient, Lambert; a flat style (water, a bridge deck) is lit as
// level ground, and a liquid gets a light line along its shore.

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
    pad2b: f32,
    pad2c: f32,
    // Per terrain layer: the layer of the photo array (-1 = generated look) and 1 / repeat size in metres.
    photo_layer: array<vec4<i32>, 4>,
    photo_inv_tile: array<vec4<f32>, 4>,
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
@group(1) @binding(0) var materials: texture_2d_array<f32>;
@group(1) @binding(1) var material_sampler: sampler;
@group(1) @binding(2) var cell_index: texture_2d<u32>;
@group(1) @binding(3) var<uniform> params: TerrainParams;
// Fog of war (WP8.3): red = explored, green = visible, one texel per gameplay cell, filtered.
@group(1) @binding(4) var fog_map: texture_2d<f32>;
@group(1) @binding(5) var fog_sampler: sampler;
// Photo tiles (WP11.10-0), one layer per tile; a 1 x 1 dummy when there are none.
@group(1) @binding(6) var photo_tiles: texture_2d_array<f32>;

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

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv = in.world_xz / params.tile_meters;
    // Derivatives before any branch: the texture samples below sit in
    // non-uniform control flow and so take explicit gradients.
    let ddx = dpdx(uv);
    let ddy = dpdy(uv);
    let dpx = dpdx(in.world_xz);
    let dpy = dpdy(in.world_xz);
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
    if (all(c00 == c10) && all(c00 == c01) && all(c00 == c11)) {
        // Inside a uniform stretch: one sample, no weights.
        albedo = sample_layer(in.world_xz, uv, i32(c00.x), ddx, ddy, dpx, dpy);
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
        let t00 = sample_layer(in.world_xz, uv, i32(c00.x), ddx, ddy, dpx, dpy);
        let t10 = sample_layer(in.world_xz, uv, i32(c10.x), ddx, ddy, dpx, dpy);
        let t01 = sample_layer(in.world_xz, uv, i32(c01.x), ddx, ddy, dpx, dpy);
        let t11 = sample_layer(in.world_xz, uv, i32(c11.x), ddx, ddy, dpx, dpy);
        albedo = mix(mix(t00, t10, w.x), mix(t01, t11, w.x), w.y);
        let flat4 = vec4<f32>(f32(c00.y & 1u), f32(c10.y & 1u), f32(c01.y & 1u), f32(c11.y & 1u));
        let liquid4 = vec4<f32>(
            f32((c00.y >> 1u) & 1u), f32((c10.y >> 1u) & 1u),
            f32((c01.y >> 1u) & 1u), f32((c11.y >> 1u) & 1u));
        let w4 = vec4<f32>(
            (1.0 - w.x) * (1.0 - w.y), w.x * (1.0 - w.y),
            (1.0 - w.x) * w.y, w.x * w.y);
        flat_weight = dot(w4, flat4);
        liquid_weight = dot(w4, liquid4);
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
    let n = normalize(mix(normalize(in.normal), vec3<f32>(0.0, 1.0, 0.0), flat_weight));
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    // Hemisphere ambient (WP11.11b), as in scene.wgsl.
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let world = vec3<f32>(in.world_xz.x, in.world_y, in.world_xz.y);
    let lit = ambient + globals.light_color.rgb * (diffuse * sun_visibility(world, n));
    var color = albedo * lit;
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
