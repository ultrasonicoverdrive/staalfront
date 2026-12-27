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
// ground, and a liquid gets a wet bank and a thin broken line of foam along its shore.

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
    // Strength of the foam along a shore, 0 = none.
    shore_amount: f32,
    shore_r: f32,
    shore_g: f32,
    shore_b: f32,
    // From so many metres out, and more as `bed_view` says, moving water hides the bed (WP11.19a): it is not worked out there. 0 = all of it is.
    bed_hidden: f32,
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
    // other type. How much lighter the dry road is drawn, so that its wet and muddy places leave its mean as it was.
    ground_on: u32,
    lane_lift: f32,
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
    // The share of a pixel's ground that is ore, road or rock from which nothing of the fields is left.
    splat_field_end: f32,
    splat_vary_amount: f32,
    // How much mud lies along the sides of a road, and how strong the streaks along its lanes are.
    lane_mud_amount: f32,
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
    //   laid  lattice points per metre of the noise that picks the offset of the tile, the least roughness, the amount of
    //         the slow light and dark, and its layer of the texture arrays
    grounds: array<vec4<f32>, 18>,
    // The fields of the splat: colour factor of the cool end (w: the wear at which ground is mud) and of the warm end (w:
    // the share of a puddle's shine that the water of a road has).
    splat_cool: vec4<f32>,
    splat_warm: vec4<f32>,
    // The ragged border of its layers: lattice points per metre, coarse and fine, and how far it moves. w: how
    // much of the water on a road its stones keep off.
    splat_fray: vec4<f32>,
    // What mud leaves of the light it reflects: wet earth, not slate under a blue sky.
    splat_mud_sheen: vec4<f32>,
    // The wheel bands of a lane: half the gauge, half the width of a band, the softness of its rim (m), its depth
    // as a slope; the colour of a band and its roughness factor; the colour of the damp middle and half its width.
    lane_band: vec4<f32>,
    lane_worn: vec4<f32>,
    lane_damp: vec4<f32>,
    // Puddles on trodden ground: a grid of places (1 / its cell in metres, the share that holds one), and the wear from
    // which they come and are whole; half their length (least, most), their width over it, the pull of low ground; the
    // colour factor and roughness of the water; what it leaves of the light it reflects, and how dark its damp rim is.
    wet_where: vec4<f32>,
    wet_shape: vec4<f32>,
    wet_look: vec4<f32>,
    wet_sheen: vec4<f32>,
    // A soaked stretch of road: colour factor and roughness; the slow noise under which it is soaked (all, none) and how
    // low the ground lies where water stands (first, all). Mud dragged in from its sides: colour factor and 1 / metres.
    lane_wet: vec4<f32>,
    lane_soak: vec4<f32>,
    lane_mud: vec4<f32>,
    lane_rut: vec4<f32>,
    // The seams of rock: half their width and its softness (in slow noise), how many stones are gone there, how much
    // lighter the rest is; the moss along them (colour factor, amount); the roughness of a seam and how far moss reaches.
    seam: vec4<f32>,
    seam_moss: vec4<f32>,
    seam_wet: vec4<f32>,
    // The deck of a bridge (WP11.18c4): its terrain layer (-1 = drawn as any other type), its layer of the texture arrays, how far
    // earth lies over its ends, the least roughness. The beam along its sides: colour factor and width. The posts on it: how far
    // apart, half their side; how dark the water beside the deck is and how far. The wheel bands: colour and roughness
    // factor. The damp along its sides: how dark and how far; how much lighter the deck is drawn, its relief. How unequal in tone
    // the planks are; the shadow of the beam on them: how dark and how wide; how much dirt lies in the wheel bands and at the ends.
    deck_tile: vec4<f32>,
    deck_beam: vec4<f32>,
    deck_post: vec4<f32>,
    deck_worn: vec4<f32>,
    deck_damp: vec4<f32>,
    deck_wear: vec4<f32>,
    // The shore (WP11.18c4): the colour of the wet bank and how much of it; the bed seen through the shallows and how much of it;
    // the foam (its share of the length, half its width, how far out it lies) and how far noise moves it all (m); the
    // roughness of the bank and half the width of the blend between two cells (m).
    shore_bank: vec4<f32>,
    shore_bed: vec4<f32>,
    shore_foam: vec4<f32>,
    shore_ramp: vec4<f32>,
    // The ruts of vehicles in the open ground (WP11.18c4): half the gauge, half the width of a band, the softness of its rim (m),
    // its slope; how dark they are, their roughness, how unequally deep and how much of the deep pieces holds water.
    rut_band: vec4<f32>,
    rut_look: vec4<f32>,
    deck_mud: vec4<f32>,
    deck_foot: vec4<f32>,
    // The one line of the shore under moving water (WP11.19c): 1 where there is one, its fine tear, the width of the mud, how torn (m).
    shore_line: vec4<f32>,
    // How much further out than `bed_hidden` for every metre the look goes aside while it goes a metre down (m), and that ratio where there is no eye.
    bed_view: vec4<f32>,
    // Standing water in a ditch (terrain_look.ron `splat.standing`): the colours (linear) of its deep water, silt and
    // scum; w of the first two: the slope of its ripples, and the share of a puddle's sky it mirrors.
    standing_deep: vec4<f32>,
    standing_silt: vec4<f32>,
    standing_scum: vec4<f32>,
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
// far from the middle of its lane (G, 0 to 4 m) and which way that grows (BA). The length of that way says how much of
// the wheel bands is left: 0 where the road has no one direction (a crossing, a yard), LANE_WORN where they are worn away.
@group(1) @binding(12) var road_map: texture_2d<f32>;
// How much of the ground is rock by the line of the rock (WP11.20d-2, sf_render::rock_line), one texel a metre.
@group(1) @binding(14) var rock_line: texture_2d<f32>;
// The map of the water (sf_render::water_map::WaterMap): red is the distance to the line of the shore. Read only where there is moving water.
@group(1) @binding(13) var water_map: texture_2d<f32>;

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

// Whether the photo tiles of the dev switch are drawn (`photo_on`), fixed when the pipeline is made: their code stands in
// the shader four times and costs in every pixel, also where it does not run.
override PHOTO: bool = false;
// Whether the shader has the code of shores and bridges (WP11.18c4). It costs in every pixel, also where it does not run, so
// only the chunks of the map with a shore or a bridge in them are drawn with it (`terrain_gpu::waterside`).
override WATERSIDE: bool = true;
// The largest pixel (metres) at which moving water hides its bed so near to the shore.
const BED_HIDDEN_PX_M: f32 = 1.0;
// So many pixels further out it is left out: half a one for the soft edge, and the pixel beside the last that shows is worked out too, because
// the glint of the bed takes the change of the normal from it.
const BED_BESIDE_PX: f32 = 1.5;

// From how far out the bed is left out in this pixel: the eye looks in under the edge of the water from the side, the further the flatter it looks.
fn bed_cut(world: vec3<f32>) -> f32 {
    var aside = params.bed_view.y;
    if (dot(globals.eye.xyz, globals.eye.xyz) > 1e-6) {
        aside = length(globals.eye.xz - world.xz) / max(globals.eye.y - world.y, 0.01);
    }
    return params.bed_hidden + params.bed_view.x * aside;
}

// One material sample. With photo tiles off, or for a layer without a tile, the generated texture;
// otherwise the photo tile with the repeat fix. `dpx` and `dpy` are the screen derivatives of the
// world position, taken before any branch.
fn sample_layer(
    p: vec2<f32>, uv: vec2<f32>, layer: i32,
    ddx: vec2<f32>, ddy: vec2<f32>, dpx: vec2<f32>, dpy: vec2<f32>,
) -> vec3<f32> {
    if (PHOTO && layer >= 0 && layer < 16) {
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
    // The share of mud in what is seen, and of standing water.
    mud: f32,
    wet: f32,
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

// A puddle on ground worn by `wear` at `p`, where the tile lies at `height`: x the water, y the damp rim round it, z how much
// of the light sky it shows, most on the side of the sun. Two pools that run together, with a torn outline. Every
// cell of a turned grid holds one or none, whole inside the cell, so no stretch of ground has many
// (`the_wet_places_stay_few`).
fn puddle(p: vec2<f32>, wear: f32, height: f32) -> vec3<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(0.891, 0.454)), dot(p, vec2<f32>(-0.454, 0.891))) * params.wet_where.x;
    let cell = vec2<i32>(floor(q));
    let size = smoothstep(params.wet_where.z, params.wet_where.w, wear);
    if (size <= 0.01 || hash_cell(cell + vec2<i32>(101, 7)) >= params.wet_where.y) {
        return vec3<f32>(0.0);
    }
    let a = hash_cell(cell + vec2<i32>(13, 211));
    let b = hash_cell(cell + vec2<i32>(57, -90));
    let half_long = mix(params.wet_shape.x, params.wet_shape.y, hash_cell(cell + vec2<i32>(-31, 44))) * size;
    // The rim ends at PUDDLE_RIM times the half length: that much room is kept to the sides of the cell.
    let room = max(0.5 - PUDDLE_RIM * params.wet_shape.y * params.wet_where.x, 0.0);
    let at = (fract(q) - vec2<f32>(0.5) - (vec2<f32>(a, b) * 2.0 - vec2<f32>(1.0)) * room) / params.wet_where.x;
    let turn = 6.2831853 * fract(a * 7.0 + b * 3.0);
    let along = vec2<f32>(cos(turn), sin(turn));
    let off = vec2<f32>(dot(at, along), dot(at, vec2<f32>(-along.y, along.x)) / params.wet_shape.z);
    // The first pool is smaller than the whole, so that the two together take no more ground than one did.
    let pools = min(length(off + vec2<f32>(0.25, 0.1) * half_long) / 0.8, length(off - vec2<f32>(0.7, 0.3) * half_long) / 0.6);
    let away = pools / half_long;
    if (away >= PUDDLE_RIM) {
        return vec3<f32>(0.0);
    }
    let m = q / params.wet_where.x;
    let torn = 0.5 * (value_noise(m * 2.1 + vec2<f32>(3.0, 37.0)) - 0.5) + 0.3 * (value_noise(m * 5.7 + vec2<f32>(61.0, 8.0)) - 0.5);
    let t = 1.0 - away + params.wet_shape.w * (0.45 - height) + torn;
    let sun = normalize(globals.light_dir.xz + vec2<f32>(1e-5, 0.0));
    let sun_side = dot(at, vec2<f32>(dot(sun, vec2<f32>(0.891, 0.454)), dot(sun, vec2<f32>(-0.454, 0.891)))) / half_long;
    return vec3<f32>(smoothstep(0.0, 0.12, t), smoothstep(-0.45, 0.05, t), smoothstep(-1.0, 1.0, sun_side));
}
// 1 + 0.45 for the rim + 0.16 for low ground + 0.4 for the torn outline.
const PUDDLE_RIM: f32 = 2.01;
// The share of a pixel that is rock from which bare earth comes up under it, and from which there is nothing else: before the
// seams are there (they come from 0.4 to 0.9, `lay_ground`).
const ROCK_ON_EARTH_FROM: f32 = 0.25;
const ROCK_ON_EARTH: f32 = 0.5;

// The grass family at `world_xz`. `wear` is how trodden the ground is, `slow` the slow noise of the fields and `keep` how
// much of the fields shows (0 under ore, road and rock). `rock` is how much of the pixel is rock: under it lies bare earth, as
// in the heart of the rock, so that a seam does not turn from earth to grass on its way out.
fn eval_splat(
    world_xz: vec2<f32>,
    world: vec3<f32>,
    dpx: vec2<f32>,
    dpy: vec2<f32>,
    wear: f32,
    slow: f32,
    keep: f32,
    rock: f32,
) -> SplatEval {
    let mask_size = vec2<f32>(params.splat_mask_w, params.splat_mask_h);
    let mask_uv = world_xz / mask_size;
    let mask = textureSampleGrad(splat_weights, splat_mask_sampler, mask_uv, dpx / mask_size, dpy / mask_size);
    // The share of green grass, and of dry grass, earth, mud and stones (layers 1 to 4). No arrays: FXC puts an array that is
    // indexed in a loop into memory, and every read and write of it costs, in every pixel.
    var green = max(1.0 - (mask.r + mask.g + mask.b + mask.a), 0.0);
    var w = mask;

    if (wear > 0.0) {
        // Trodden grass dries first, then the earth comes through; only wear over the mud start makes mud.
        let start = max(params.splat_wear_mud_start, 0.01);
        let tired = green * clamp(wear / (0.4 * start), 0.0, 1.0);
        green = green - tired;
        w.x = w.x + tired;
        let earth_t = smoothstep(0.15 * start, 0.9 * start, wear);
        let strip = (green + w.x) * earth_t;
        green = green * (1.0 - earth_t);
        w.x = w.x * (1.0 - earth_t);
        w.y = w.y + strip;
        // Its border is torn finely, on the scale of clods; ground worn no further than earth stays earth.
        var soaked = wear;
        if (wear > start * 0.95) {
            soaked = wear + 0.035 * params.splat_fray.z * smoothstep(0.95 * start, 1.05 * start, wear)
                * (0.6 * value_noise(world_xz * 2.7 + vec2<f32>(9.0, 71.0)) + 0.4 * value_noise(world_xz * 6.3) - 0.5);
        }
        let mud_t = smoothstep(start, params.splat_cool.w, soaked);
        green = green * (1.0 - mud_t);
        w = w * (1.0 - mud_t) + vec4<f32>(0.0, 0.0, mud_t, 0.0);
    }

    if (rock > 0.0) {
        let bare = smoothstep(ROCK_ON_EARTH_FROM, ROCK_ON_EARTH, rock);
        green = green * (1.0 - bare);
        w = w * (1.0 - bare) + vec4<f32>(0.0, bare, 0.0, 0.0);
    }

    let detail_fade = splat_detail_fade(world);

    // Torn borders, one split at a time, so that a tear shows the neighbour and never a third layer: bare ground
    // against grass, then mud against the other bare ground, then dry grass against green.
    if (params.splat_fray.z > 0.0 && detail_fade < 1.0 && green < 1.0) {
        // Both noises stand askew to the metres of the mask and to each other: on one grid the tears line up into
        // small square steps.
        let askew = vec2<f32>(dot(world_xz, vec2<f32>(0.848, 0.530)), dot(world_xz, vec2<f32>(-0.530, 0.848)));
        let across = vec2<f32>(dot(world_xz, vec2<f32>(0.454, 0.891)), dot(world_xz, vec2<f32>(-0.891, 0.454)));
        let ragged = 0.55 * value_noise(askew * params.splat_fray.x + vec2<f32>(5.0, 19.0))
            + 0.45 * value_noise(across * params.splat_fray.y + vec2<f32>(23.7, 11.3)) - 0.5;
        let push = params.splat_fray.z * ragged * (1.0 - detail_fade);
        let bare = min(w.y + w.z + w.w, 1.0);
        let grass = green + w.x;
        let bare_new = torn(bare, push);
        if (bare > 0.0) {
            let mud = w.z / bare;
            let mud_new = torn(mud, push);
            let rest = bare_new * (1.0 - mud_new) / max(bare - w.z, 1e-4);
            w.y = w.y * rest;
            w.w = w.w * rest;
            w.z = bare_new * mud_new;
        }
        if (grass > 0.0) {
            let dry_new = torn(w.x / grass, push);
            w.x = (1.0 - bare_new) * dry_new;
            green = (1.0 - bare_new) * (1.0 - dry_new);
        }
    }

    let far_mix = params.splat_far_mean[0] * green + params.splat_far_mean[1] * w.x + params.splat_far_mean[2] * w.y
        + params.splat_far_mean[3] * w.z + params.splat_far_mean[4] * w.w;
    let far_alb = far_mix.rgb;
    let fh = far_mix.w;

    var out: SplatEval;
    out.detail_fade = detail_fade;
    if (detail_fade >= 1.0) {
        out.albedo = far_alb;
        out.nxz = vec2<f32>(0.0, 0.0);
        out.rough = 1.0;
        out.height = fh;
        out.mud = 0.0;
        out.wet = 0.0;
        return out;
    }

    let suv = world_xz * params.splat_inv_tile;
    let sddx = dpx * params.splat_inv_tile;
    let sddy = dpy * params.splat_inv_tile;

    // A layer is sampled where it weighs something; the highest ones there win.
    let green_on = green >= SPLAT_WEIGHT_EPS;
    let on = w >= vec4<f32>(SPLAT_WEIGHT_EPS);
    var c0 = vec4<f32>(0.0);
    var c1 = vec4<f32>(0.0);
    var c2 = vec4<f32>(0.0);
    var c3 = vec4<f32>(0.0);
    var c4 = vec4<f32>(0.0);
    if (green_on) { c0 = textureSampleGrad(splat_albedo, material_sampler, suv, 0, sddx, sddy); }
    if (on.x) { c1 = textureSampleGrad(splat_albedo, material_sampler, suv, 1, sddx, sddy); }
    if (on.y) { c2 = textureSampleGrad(splat_albedo, material_sampler, suv, 2, sddx, sddy); }
    if (on.z) { c3 = textureSampleGrad(splat_albedo, material_sampler, suv, 3, sddx, sddy); }
    if (on.w) { c4 = textureSampleGrad(splat_albedo, material_sampler, suv, 4, sddx, sddy); }
    let green_h = c0.a;
    let heights = vec4<f32>(c1.a, c2.a, c3.a, c4.a);
    let rise = 1.0 / (SPLAT_RAMP_TOP - SPLAT_WEIGHT_EPS);
    let green_score = select(-1e9, c0.a * clamp((green - SPLAT_WEIGHT_EPS) * rise, 0.0, 1.0) + green, green_on);
    let scores = select(vec4<f32>(-1e9),
        heights * clamp((w - vec4<f32>(SPLAT_WEIGHT_EPS)) * rise, vec4<f32>(0.0), vec4<f32>(1.0)) + w, on);
    let ma = max(max(max(scores.x, scores.y), max(scores.z, scores.w)), green_score) - params.splat_height_sharpness;
    let green_b = select(0.0, max(green_score - ma, 0.0), green_on);
    let b = select(vec4<f32>(0.0), max(scores - vec4<f32>(ma), vec4<f32>(0.0)), on);
    // The weights add up to 1, so one of the five is always on and wins.
    let inv_b = 1.0 / max(green_b + b.x + b.y + b.z + b.w, 1e-6);
    let k0 = green_b * inv_b;
    let k = b * inv_b;

    // The heaviest layer is sampled once more, larger: its light and dark break up the repeat of the tile.
    let heaviest = max(max(max(w.x, w.y), max(w.z, w.w)), green);
    var dom = 4;
    if (w.z >= heaviest) { dom = 3; }
    if (w.y >= heaviest) { dom = 2; }
    if (w.x >= heaviest) { dom = 1; }
    if (green >= heaviest) { dom = 0; }
    if (params.splat_far_amount > 0.0) {
        let fs = params.splat_far_scale;
        let f = textureSampleGrad(
            splat_albedo, material_sampler, suv * fs + vec2<f32>(0.37, 0.61), dom,
            sddx * fs, sddy * fs,
        ).rgb;
        let lw = vec3<f32>(0.2126, 0.7152, 0.0722);
        // The luminance of the mean of each layer.
        let ratio = mix(1.0, dot(f, lw) / max(dot(params.splat_far_mean[dom].rgb, lw), 0.002), params.splat_far_amount);
        c0 = select(c0, c0 * ratio, dom == 0);
        c1 = select(c1, c1 * ratio, dom == 1);
        c2 = select(c2, c2 * ratio, dom == 2);
        c3 = select(c3, c3 * ratio, dom == 3);
        c4 = select(c4, c4 * ratio, dom == 4);
    }

    var det_alb = c0.rgb * k0 + c1.rgb * k.x + c2.rgb * k.y + c3.rgb * k.z + c4.rgb * k.w;
    let det_h = green_h * k0 + dot(heights, k);
    // The relief: only of the layers that are seen.
    var nr = vec3<f32>(0.0);
    if (k0 > 0.0) { nr = nr + textureSampleGrad(splat_nr, material_sampler, suv, 0, sddx, sddy).rgb * k0; }
    if (k.x > 0.0) { nr = nr + textureSampleGrad(splat_nr, material_sampler, suv, 1, sddx, sddy).rgb * k.x; }
    if (k.y > 0.0) { nr = nr + textureSampleGrad(splat_nr, material_sampler, suv, 2, sddx, sddy).rgb * k.y; }
    if (k.z > 0.0) { nr = nr + textureSampleGrad(splat_nr, material_sampler, suv, 3, sddx, sddy).rgb * k.z; }
    if (k.w > 0.0) { nr = nr + textureSampleGrad(splat_nr, material_sampler, suv, 4, sddx, sddy).rgb * k.w; }
    // Splat _nr stores R = +X, G = +Z (rows downward) as 128 + 127 * n; the shares add up to 1.
    var det_nxz = (nr.rg * 255.0 - vec2<f32>(128.0)) / 127.0;
    var det_rough = nr.b;
    // The share of green grass in what is seen, and of green and dry grass.
    let det_green = k0;
    let det_grass = k0 + k.x;
    out.mud = k.z;

    if (params.splat_vary_amount * keep > 0.0) {
        let v = slow;
        // Nothing in the middle of the noise. Only green grass goes to the cool, dark end: dark earth or dry grass
        // would come too near the uniforms (tests/terrain_readability.rs). Bare ground takes no warm end
        // either: earth would come near the colour of a road.
        let one = vec3<f32>(1.0);
        let cool = mix(one, params.splat_cool.rgb, clamp(1.0 - 2.0 * v, 0.0, 1.0) * det_green);
        let warm = mix(one, params.splat_warm.rgb, clamp(2.0 * v - 1.0, 0.0, 1.0) * det_grass);
        det_alb = det_alb * mix(one, cool * warm, params.splat_vary_amount * keep);
    }

    out.wet = 0.0;
    if (wear > params.wet_where.z) {
        let w = puddle(world_xz, wear, det_h);
        det_alb = det_alb * mix(vec3<f32>(1.0), params.wet_look.rgb, max(w.x, w.y * params.wet_sheen.w));
        det_rough = mix(det_rough, params.wet_look.w, w.x);
        det_nxz = det_nxz * (1.0 - w.x);
        out.wet = w.x * mix(0.4, 1.0, w.z) * (1.0 - detail_fade);
    }

    out.albedo = mix(det_alb, far_alb, detail_fade);
    out.nxz = det_nxz * (1.0 - detail_fade);
    out.rough = mix(det_rough, 1.0, detail_fade);
    out.height = mix(det_h, fh, detail_fade);
    // The damp floor of a ditch is darker than the ground round it. Scrub litter stays under DAMP_FROM.
    out.albedo = out.albedo * (1.0 - params.standing_scum.w * smoothstep(DAMP_FROM, DAMP_FULL, wear));
    // Standing water in a ditch (WP12.9-8): only a ditch writes a wear this high (sf_game::wear_feed STANDING_WATER). It
    // stays from afar, where the puddles are gone.
    if (wear > STANDING_FROM) {
        let torn_edge = 0.10 * (value_noise(world_xz * 1.9 + vec2<f32>(23.0, 67.0)) - 0.5)
            + 0.05 * (value_noise(world_xz * 5.3 + vec2<f32>(7.0, 13.0)) - 0.5);
        let stand = smoothstep(STANDING_FROM, STANDING_FULL, wear + torn_edge);
        // Murky water: a little of the mud shows through, and it mirrors less of the sky than a puddle.
        // Brown silt and green scum in patches over the darker water, and small ripples that catch the light.
        let silt = value_noise(world_xz * 0.31 + vec2<f32>(5.0, 41.0));
        let scum = smoothstep(0.55, 0.80, value_noise(world_xz * 0.83 + vec2<f32>(77.0, 3.0)));
        let water = mix(mix(params.standing_deep.rgb, params.standing_silt.rgb, smoothstep(0.25, 0.75, silt)), params.standing_scum.rgb, 0.7 * scum);
        out.albedo = mix(out.albedo, water, 0.85 * stand);
        out.rough = mix(out.rough, params.wet_look.w, stand);
        let w = world_xz * 2.3;
        let ripple = vec2<f32>(
            value_noise(w + vec2<f32>(0.2, 0.0)) - value_noise(w - vec2<f32>(0.2, 0.0)),
            value_noise(w + vec2<f32>(0.0, 0.2)) - value_noise(w - vec2<f32>(0.0, 0.2)));
        out.nxz = mix(out.nxz, ripple * params.standing_deep.w, stand);
        out.wet = max(out.wet, params.standing_silt.w * stand);
    }
    return out;
}

// The wear from which a ditch holds water, and from which it is all water: an encoding, not a look; over every wear
// that use leaves (decal_look.ron `wear.mud.cap` and `wear.ditch.mud`).
// The wear from which the floor of a ditch darkens, and from which it is at its darkest: an encoding too; over
// decal_look.ron `wear.litter.high`, up to `wear.ditch.mud`.
const DAMP_FROM: f32 = 0.63;
const DAMP_FULL: f32 = 0.71;
const STANDING_FROM: f32 = 0.84;
const STANDING_FULL: f32 = 0.92;

// The numbers of the grounds that lie over the grass family: see `grounds` in TerrainParams.
const GROUND_ROAD: u32 = 1u;
const GROUND_ROCK: u32 = 2u;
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
    // How high the tile lies here, 0..1.
    height: f32,
    // Standing water and mud, 0..1.
    wet: f32,
    mud: f32,
    // How much of the pixel is this ground, 0..1; the rest is the earth under it.
    cover: f32,
    nxz: vec2<f32>,
    rough: f32,
};

// Whether a stone of this rank and height lies where `fill` of them do, 0..1.
fn stones_lie(fill: f32, rank: f32, height: f32, soft: f32, pull: f32) -> f32 {
    return smoothstep(-soft, soft, fill - rank + pull * (height - 0.45));
}

// The ground `g` where `fill` of its stones lie: a stone shows while its rank is under the fill. `slow` is its slow noise.
fn eval_ground(g: u32, p: vec2<f32>, fill: f32, slow: f32, dpx: vec2<f32>, dpy: vec2<f32>) -> GroundEval {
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
    // Far away the rank of a texel is the mean of many stones, so the test gets softer with the footprint.
    // The numbers are the size of the stones: from 5 texels a pixel the small ones melt, at 73 the large ones have.
    let soft = mix(soft_num.x, soft_num.y, clamp((lod - 2.2) / 4.0, 0.0, 1.0));
    var c = vec4<f32>(0.0);
    var nr = vec4<f32>(0.0);
    if (t < 1.0) {
        c = ground_albedo(layer, uv, gx, gy, k, odd);
        nr = ground_relief(layer, uv, gx, gy, k, odd);
    }
    if (t > 0.0) {
        let cb = ground_albedo(layer, uv, gx, gy, k + 1.0, !odd);
        let nb = ground_relief(layer, uv, gx, gy, k + 1.0, !odd);
        var higher = (cb.a - c.a) * 1.5;
        if (g == GROUND_ROCK && fill < 1.0) {
            // In a seam a slab that lies in one patch and not in the other stays whole: without this it ends on the line where
            // the patches meet.
            higher = higher + 2.0 * (stones_lie(fill, nb.a, cb.a, soft, soft_num.z) - stones_lie(fill, nr.a, c.a, soft, soft_num.z));
        }
        let lean = (t * 2.0 - 1.0) + higher * 4.0 * t * (1.0 - t);
        let w = select(smoothstep(-0.1, 0.1, lean), 1.0, t >= 1.0);
        c = mix(c, cb, w);
        nr = mix(nr, nb, w);
    }
    var out: GroundEval;
    let test_rank = stones_lie(fill, nr.a, c.a, soft, soft_num.z) * smoothstep(0.0, 0.06, fill);
    // Every rank lies at 1; a little over it nothing of the earth is left at any distance.
    out.cover = max(test_rank, smoothstep(1.0, GROUND_COVERS_ALL, fill));
    out.albedo = c.rgb * (1.0 + laid.z * (slow * 2.0 - 1.0));
    out.height = c.a;
    out.wet = 0.0;
    out.mud = 0.0;
    out.nxz = (nr.rg * 255.0 - 128.0) / 127.0 * mix(1.0, far_num.y, far);
    out.rough = nr.b;
    return out;
}

// What the channels of the road map hold; the same names in sf_render::road_map (a test compares).
const EDGE_M: f32 = 2.0;
const LANE_M: f32 = 4.0;
const LANE_WORN: f32 = 0.3;

// What wheels and rain made of a road (WP11.18c3, WP11.18c2), `way` its texel of the road map: two worn, slightly sunken
// bands with streaks along them and a darker damp strip between them. Where `slow` is low the road is soaked: the bands are
// dark wet ruts and water stands in the low places of the strip. Mud lies along the sides, pushed about by `ragged`.
fn wear_lanes(road: GroundEval, p: vec2<f32>, way: vec4<f32>, slow: f32, ragged: f32) -> GroundEval {
    var out = road;
    let one = vec3<f32>(1.0);
    // The bands wander and are worn away here and there: that is in the map.
    let lane = way.g * LANE_M;
    let away = way.ba * 2.0 - 1.0;
    let left = min(length(away), 1.0);
    let runs = smoothstep(0.05, LANE_WORN, left);
    let kept = max(left - LANE_WORN, 0.0) / (1.0 - LANE_WORN);
    let off = lane - params.lane_band.x;
    let rim = clamp((abs(off) - params.lane_band.y) / params.lane_band.z, 0.0, 1.0);
    let band = (1.0 - rim * rim * (3.0 - 2.0 * rim)) * kept;
    // Long along the lane and narrow across it: the noise is read across by the distance to the middle.
    let streak = (value_noise(vec2<f32>(lane * 9.0, (p.x + 0.37 * p.y) * 0.45)) - 0.5) * runs;
    let strip = (1.0 - smoothstep(0.3 * params.lane_damp.w, params.lane_damp.w, lane)) * (0.55 + 0.45 * slow);
    // Its dark colour fades where the lanes end; the water below takes the strip as it is, or too little stands on any road
    // (`standing_water_on_roads_stays_few`).
    let damp = strip * runs;
    // Over long stretches the ruts are dark and damp. Water stands in short pieces of them, in the lower of the two, and in
    // the strip: it lies in few places (`the_wet_places_stay_few`), its rim ragged by a small noise.
    let askew = vec2<f32>(dot(p, vec2<f32>(0.848, 0.530)), dot(p, vec2<f32>(-0.530, 0.848)));
    let pool = value_noise(askew * 0.4 + vec2<f32>(19.0, 83.0));
    let grain = value_noise(askew * 1.7 + vec2<f32>(7.0, 29.0));
    let soaked = (1.0 - smoothstep(params.lane_soak.x, params.lane_soak.y, slow))
        * smoothstep(0.47, 0.61, pool + 0.35 * (grain - 0.5));
    let lower = smoothstep(-0.2, 0.2, dot(away, vec2<f32>(0.6, 0.8)));
    let moist = 1.0 - smoothstep(params.lane_rut.y, params.lane_rut.z, slow);
    // Stones and clods of the tile stand out of mud and water. The ruts are deeper and shallower over long stretches only: a
    // short noise in them reads as blocks.
    let stones = smoothstep(0.42, 0.60, road.height + 0.25 * (grain - 0.5));
    let rut = moist * band * (0.6 + 0.4 * lower) * (1.0 - 0.25 * stones) * (0.8 + 0.4 * pool);
    // Where the road has no one direction there is no strip, and water stands wherever the ground is low. This goes over
    // more of the road than `runs` does, with the same middle, so that the water at a crossing has no hard edge.
    let open = 1.0 - smoothstep(0.0, LANE_WORN + 0.05, left);
    let low = max(strip, 0.52 * open) * (1.25 - road.height);
    let under = 1.0 - params.splat_fray.w * stones;
    let wet = under * soaked * max(band * band * lower, smoothstep(params.lane_soak.z, params.lane_soak.w, low));
    let inside = (way.r - 0.5) * 2.0 * EDGE_M;
    let mud = params.lane_mud_amount * (1.0 - smoothstep(0.0, 1.0, inside * params.lane_mud.w + 1.6 * ragged));
    out.albedo = out.albedo * params.lane_lift * mix(one, params.lane_worn.rgb, band * (1.0 - moist))
        * (1.0 - params.lane_rut.x * rut)
        * (1.0 + params.lane_streak * streak) * mix(one, params.lane_damp.rgb, damp)
        * mix(one, params.lane_wet.rgb, wet) * mix(one, params.lane_mud.rgb, mud);
    // The rims slope down into the band from both sides; in the band the stones are pressed flat.
    let slope = params.lane_band.w * 4.0 * rim * (1.0 - rim) * sign(off) * kept;
    out.nxz = (out.nxz * (1.0 - 0.5 * band) - away / max(left, 0.01) * slope) * (1.0 - 0.5 * wet);
    let packed = mix(out.rough * mix(1.0, params.lane_worn.w, band), params.lane_rut.w, rut);
    out.rough = clamp(mix(packed, params.lane_wet.w, wet), 0.0, 1.0);
    // Damp earth shines brown as mud does, not grey as the sky.
    out.mud = clamp(max(rut, mud) + 0.5 * damp, 0.0, 1.0);
    out.wet = wet * params.splat_warm.w;
    return out;
}

// What `ground_fill` says of a terrain layer.
fn ground_of(layer: u32) -> f32 {
    if (layer >= 16u) {
        return -1.0;
    }
    return params.ground_fill[layer >> 2u][layer & 3u];
}

// The ground of a pixel before any light.
struct Surface {
    albedo: vec3<f32>,
    nxz: vec2<f32>,
    rough: f32,
    // The least roughness it is lit with.
    least_rough: f32,
    f0: vec3<f32>,
    mud: f32,
    wet: f32,
};

// How much of the pixel is the ground `g` (x, 1 inside a uniform stretch) and how full of stones its cells are (y). `kind4`
// and `fill4` are what the four nearest cells are and hold, `b4` their weights.
fn share_of(g: f32, kind4: vec4<f32>, fill4: vec4<f32>, b4: vec4<f32>, one_kind: bool) -> vec2<f32> {
    // No ground has the number -1, so its cells weigh nothing here.
    let k4 = b4 * select(vec4<f32>(0.0), vec4<f32>(1.0), kind4 == vec4<f32>(g));
    let inside = k4.x + k4.y + k4.z + k4.w;
    let mixed = vec2<f32>(inside, dot(k4, fill4) / max(inside, 1e-6));
    return select(mixed, vec2<f32>(1.0, fill4.x), one_kind && inside > 0.0);
}

// How far the edge noise moves the line of the rock, metres for each unit of `edge_noise`.
const ROCK_FRAY_M: f32 = 0.9;

// How much of the pixel is rock: by its own line and not by its cells, a staircase with square corners. `inside` is the share of
// the cells; where that is all or nothing the line is not looked up.
fn rock_share(p: vec2<f32>, inside: f32) -> f32 {
    if (inside <= 0.0 || inside >= 1.0) {
        return inside;
    }
    // The noise of the edge (`edge_noise`) frays the line: the place it is read at is pushed about, coarse and fine.
    let edge = ground_num(GROUND_ROCK, G_EDGE);
    let push = vec2<f32>(
        0.6 * value_noise(p * edge.x + vec2<f32>(83.0, 19.0)) + 0.4 * value_noise(p * edge.y + vec2<f32>(11.3, 67.1)),
        0.6 * value_noise(p * edge.x + vec2<f32>(47.0, 91.0)) + 0.4 * value_noise(p * edge.y + vec2<f32>(73.9, 29.7)),
    ) - 0.5;
    let at = p + ROCK_FRAY_M * edge.z * push;
    let line = textureSampleLevel(rock_line, splat_mask_sampler, at / vec2<f32>(params.splat_mask_w, params.splat_mask_h), 0.0).r;
    return line * smoothstep(0.0, 0.12, inside);
}

// Lays the ground `g` over the grass family `under`: `share_full` is how much of the pixel is it and how full of stones it
// lies (`share_of`). `weight` is the share of the family in the pixel, `fade` how far its detail has gone with the distance.
fn lay_ground(
    under: Surface, g: u32, p: vec2<f32>, share_full: vec2<f32>, slow: f32, weight: f32, fade: f32,
    dpx: vec2<f32>, dpy: vec2<f32>,
) -> Surface {
    var out = under;
    let inside = share_full.x;
    let full = share_full.y;
    if (inside <= 0.0) {
        return out;
    }
    let edge = ground_num(g, G_EDGE);
    // In the middle of a field the fraying is multiplied by zero, so the noises are not worked out.
    var ragged = 0.0;
    if (inside < 1.0) {
        ragged = 0.55 * value_noise(p * edge.x + vec2<f32>(13.0, 7.0))
            + 0.45 * value_noise(p * edge.y + vec2<f32>(31.7, 17.3)) - 0.5;
    }
    var way = vec4<f32>(0.0);
    var share = inside;
    if (g == GROUND_ROAD) {
        // A road keeps to its own line, not to its cells: a staircase of cells is a slanting road.
        way = textureSampleLevel(road_map, splat_mask_sampler,
            p / vec2<f32>(params.splat_mask_w, params.splat_mask_h), 0.0);
        if (inside < 1.0) {
            share = way.r * smoothstep(0.0, 0.12, inside);
        }
    }
    let moved = share + edge.z * share * (1.0 - share) * ragged - edge.w;
    let e = clamp(moved * ground_num(g, G_SOFT).w, 0.0, 1.0);
    var fill = full * e;
    let dust_num = ground_num(g, G_DUST);
    let dust = dust_num.w * smoothstep(0.0, 0.8, e);
    out.albedo = out.albedo * mix(vec3<f32>(1.0), dust_num.rgb, dust * weight);
    if (fill <= 0.0) {
        return out;
    }
    // Rock (WP11.18c2): along the middle of the slow noise run seams of dark earth where the slabs are gone.
    // A second noise breaks them into pieces of all widths; two more tear their sides, coarse and fine and askew to the map,
    // so that a side cuts no slab along a straight line. They end before the edge of the rock.
    var from_seam = 1.0;
    var seam = 0.0;
    if (g == GROUND_ROCK) {
        let open = smoothstep(0.45, 0.80, value_noise(p * params.seam_wet.w + vec2<f32>(61.0, 27.0)));
        let askew = vec2<f32>(dot(p, vec2<f32>(0.848, 0.530)), dot(p, vec2<f32>(-0.530, 0.848)));
        let torn_by = value_noise(askew * 0.9 + vec2<f32>(17.0, 53.0)) - 0.5
            + 0.7 * (value_noise(askew * 3.1 + vec2<f32>(5.0, 41.0)) - 0.5);
        from_seam = abs(slow * 2.0 - 1.0) + 0.35 * torn_by + 0.3 * (1.0 - open);
        seam = (1.0 - smoothstep(params.seam.x, params.seam.x + params.seam.y, from_seam)) * smoothstep(0.4, 0.9, inside);
        fill = fill * (1.0 - params.seam.z * seam);
        out.albedo = out.albedo * mix(1.0, params.seam_wet.z, seam * weight);
    }
    var laid = eval_ground(g, p, fill, slow, dpx, dpy);
    if (g == GROUND_ROAD) {
        laid = wear_lanes(laid, p, way, slow, ragged);
    }
    if (g == GROUND_ROCK) {
        // Moss grows on one side of a seam, and rather in the hollows than on the tops.
        let moss = params.seam_moss.w * (1.0 - smoothstep(params.seam.x, params.seam.x + params.seam_wet.y, from_seam))
            * (1.0 - smoothstep(0.44, 0.52, slow)) * clamp(1.2 - laid.height, 0.0, 1.0);
        laid.albedo = laid.albedo * params.seam.w * mix(vec3<f32>(1.0), params.seam_moss.rgb, moss);
        laid.rough = mix(laid.rough, params.seam_wet.x, 0.5 * seam);
        out.rough = mix(out.rough, params.seam_wet.x, seam);
        out.wet = max(out.wet, 0.3 * seam);
    }
    let k = laid.cover * weight;
    out.albedo = mix(out.albedo, laid.albedo, k);
    out.nxz = mix(out.nxz, laid.nxz * (1.0 - fade), k);
    out.rough = mix(out.rough, laid.rough, k);
    out.least_rough = mix(out.least_rough, ground_num(g, G_LAID).y, k);
    out.f0 = mix(out.f0, ground_num(g, G_F0).rgb, k);
    out.mud = mix(out.mud, laid.mud, k);
    out.wet = mix(out.wet, laid.wet, k);
    return out;
}

// Presses the ruts of vehicles into the open ground (WP11.18c4): `track` is how far the middle of the track lies (0..1 of
// LANE_M), `deep` how deep the ruts are, both from the wear map (sf_game::wear_feed), `weight` is the share of
// open ground in the pixel.
fn press_ruts(ground: Surface, p: vec2<f32>, track: f32, deep: f32, weight: f32) -> Surface {
    let off = track * LANE_M - params.rut_band.x;
    let rim = clamp((abs(off) - params.rut_band.y) / params.rut_band.z, 0.0, 1.0);
    if (rim >= 1.0) {
        return ground;
    }
    var out = ground;
    // The way on the ground in which the distance grows, from the map a tenth of a metre on.
    let texel = 1.0 / vec2<f32>(params.splat_mask_w, params.splat_mask_h);
    let at = p * texel;
    let grows = vec2<f32>(
        textureSampleLevel(wear_map, splat_mask_sampler, at + vec2<f32>(0.1 * texel.x, 0.0), 0.0).b - track,
        textureSampleLevel(wear_map, splat_mask_sampler, at + vec2<f32>(0.0, 0.1 * texel.y), 0.0).b - track);
    let away = grows / max(length(grows), 1e-9);
    // They are not equally deep all along, and water stands in the deepest pieces.
    let uneven = value_noise(p * 0.8 + vec2<f32>(37.0, 5.0));
    let depth = clamp(deep * (1.0 - params.rut_look.z * uneven), 0.0, 1.0) * weight;
    let band = 1.0 - rim * rim * (3.0 - 2.0 * rim);
    let k = band * depth;
    let water = params.rut_look.w * smoothstep(0.74, 0.88, deep * (1.0 - uneven)) * smoothstep(0.55, 0.95, band) * weight;
    out.albedo = out.albedo * (1.0 - params.rut_look.x * k) * mix(vec3<f32>(1.0), params.wet_look.rgb, 0.7 * water);
    let slope = params.rut_band.w * 4.0 * rim * (1.0 - rim) * sign(off) * depth;
    out.nxz = (out.nxz * (1.0 - 0.5 * k) - away * slope) * (1.0 - water);
    out.rough = mix(mix(out.rough, params.rut_look.y, k), params.wet_look.w, water);
    out.mud = max(out.mud, k);
    out.wet = max(out.wet, water);
    return out;
}

// The deck of a bridge at a pixel (WP11.18c4). Unlike the soft borders of the other types its outline is exactly that of its
// cells: a crisp straight edge over water, and one with earth over it where it ends on land.
struct Deck {
    // How much of the pixel is deck.
    cover: f32,
    // Inside: metres to the nearest side with water. Outside: metres to the deck. FAR_OFF when there is none in the four cells.
    side: f32,
    outside: f32,
    // Metres to the nearest end on land, FAR_OFF when it is further.
    land: f32,
    // Whether that side lies across x, and which way (1 or -1) it is to the middle of the deck.
    side_x: bool,
    inward: f32,
    // Whether the bridge runs along x.
    along_x: bool,
};
const FAR_OFF: f32 = 2.0;
const EARTH_RIM_M: f32 = 0.25;
// The style bits of a cell: the same as in sf_render::terrain_look and sf_render::terrain_gpu (a test compares).
const STYLE_LIQUID: u32 = 2u;
const DECK_ALONG_X: u32 = 4u;

fn no_deck() -> Deck {
    return Deck(0.0, FAR_OFF, FAR_OFF, FAR_OFF, false, 1.0, false);
}

fn is_deck(cell: vec2<u32>) -> bool {
    return f32(cell.x) == params.deck_tile.x;
}

// `b` is the place between the four cell centres, 0..1, `px` the metres under a pixel.
fn deck_at(
    p: vec2<f32>, b: vec2<f32>, px: f32, c00: vec2<u32>, c10: vec2<u32>, c01: vec2<u32>, c11: vec2<u32>,
) -> Deck {
    var out = no_deck();
    let d = abs(b - vec2<f32>(0.5)) * params.index_meters;
    // The cell of the pixel, its neighbours across x and across y, and the one across the corner.
    let right = b.x >= 0.5;
    let low = b.y >= 0.5;
    let top = select(c00, c10, right);
    let top_x = select(c10, c00, right);
    let bottom = select(c01, c11, right);
    let bottom_x = select(c11, c01, right);
    let own = select(top, bottom, low);
    let by_x = select(top_x, bottom_x, low);
    let by_y = select(bottom, top, low);
    let corner = select(bottom_x, top_x, low);
    if (!is_deck(own)) {
        out.outside = min(min(select(FAR_OFF, d.x, is_deck(by_x)), select(FAR_OFF, d.y, is_deck(by_y))),
            select(FAR_OFF, length(d), is_deck(corner)));
        let nearest = select(select(corner, by_y, is_deck(by_y)), by_x, is_deck(by_x));
        out.along_x = (nearest.y & DECK_ALONG_X) != 0u;
        out.cover = clamp(0.5 - out.outside / px, 0.0, 1.0);
        return out;
    }
    out.along_x = (own.y & DECK_ALONG_X) != 0u;
    let water_x = (by_x.y & STYLE_LIQUID) != 0u;
    let water_y = (by_y.y & STYLE_LIQUID) != 0u;
    let wet_x = select(FAR_OFF, d.x, water_x);
    let wet_y = select(FAR_OFF, d.y, water_y);
    out.side = min(wet_x, wet_y);
    out.side_x = wet_x < wet_y;
    out.inward = select(-1.0, 1.0, select(low, right, out.side_x));
    let dry = min(select(FAR_OFF, d.x, !is_deck(by_x) && !water_x), select(FAR_OFF, d.y, !is_deck(by_y) && !water_y));
    out.land = dry;
    let inside = min(out.side, select(FAR_OFF, length(d), !is_deck(corner)));
    out.cover = clamp(0.5 + inside / px, 0.0, 1.0);
    // Earth lies over the ends on land, torn, and thin at its rim.
    if (dry < params.deck_tile.z + EARTH_RIM_M) {
        let torn = 0.6 * value_noise(p * 1.1 + vec2<f32>(41.0, 5.0)) + 0.4 * value_noise(p * 3.7 + vec2<f32>(3.0, 17.0));
        out.cover = out.cover * smoothstep(0.0, EARTH_RIM_M + px, dry - params.deck_tile.z * torn);
    }
    return out;
}

// The weights of the four cells without those of the deck: the ground runs on under its edge. The torn earth over its ends reaches
// further in than the narrow blend `w` of the cells, so what lies there is told by the wide one, `b` (it was black without). Inside
// the deck that ground is land where there is any: no water shows in the earth at a corner.
fn without_deck(w: vec4<f32>, b: vec2<f32>, deck4: vec4<bool>, liquid4: vec4<bool>) -> vec4<f32> {
    let own = select(select(deck4.x, deck4.y, b.x >= 0.5), select(deck4.z, deck4.w, b.x >= 0.5), b.y >= 0.5);
    let dry = own && !all(deck4 | liquid4);
    let wide = vec4<f32>((1.0 - b.x) * (1.0 - b.y), b.x * (1.0 - b.y), (1.0 - b.x) * b.y, b.x * b.y);
    let left = select(w + 1e-3 * wide, vec4<f32>(0.0), deck4 | (liquid4 & vec4<bool>(dry)));
    return left / max(left.x + left.y + left.z + left.w, 1e-7);
}

// Lays the deck over the ground `under` of the pixel. `fade` is how far its detail has gone with the distance.
fn lay_deck(under: Surface, deck: Deck, p: vec2<f32>, px: f32, fade: f32, dpx: vec2<f32>, dpy: vec2<f32>) -> Surface {
    let one = vec3<f32>(1.0);
    let layer = i32(params.deck_tile.y);
    // The rows of the tile, its planks, lie across the bridge: x is across it, y along it. Every next tile is moved over by
    // whole joists and, by the same hash, begins at another of its gaps and has the order of its planks turned about, so that
    // four metres do not repeat.
    let place = turned_uv(p, deck.along_x);
    let block = floor(place.y * params.splat_inv_tile);
    let lot = DECK_JOISTS * hash_cell(vec2<i32>(i32(block), 77));
    let about = fract(lot) >= 0.5;
    let order = select(1.0, -1.0, about);
    let which = fract(lot * 2.0) * 4.0;
    let first = select(select(DECK_STARTS.w, DECK_STARTS.z, which < 3.0),
        select(DECK_STARTS.y, DECK_STARTS.x, which < 1.0), which < 2.0);
    var uv = vec2<f32>(place.x * params.splat_inv_tile + floor(lot) / DECK_JOISTS, order * place.y * params.splat_inv_tile + first);
    var turned = deck.along_x;
    // The beam is the first plank of the tile, laid along the side.
    let beam = deck.side < params.deck_beam.w;
    let run = select(p.x, p.y, deck.side_x);
    if (beam) {
        uv = vec2<f32>(run, deck.side) * params.splat_inv_tile;
        turned = deck.side_x;
    }
    let gx = turned_uv(dpx, turned) * params.splat_inv_tile;
    let gy = turned_uv(dpy, turned) * params.splat_inv_tile;
    var c = textureSampleGrad(splat_albedo, material_sampler, uv, layer, gx, gy).rgb * params.deck_damp.z;
    let nr = textureSampleGrad(splat_nr, material_sampler, uv, layer, gx, gy);
    var slope = (nr.rg * 255.0 - 128.0) / 127.0 * params.deck_damp.w;
    var rough = nr.b;
    var damp = 0.0;
    var dirty = 0.0;
    if (beam) {
        slope.y = slope.y * deck.inward;
        c = c * params.deck_beam.rgb;
        // The heads of the posts: a paler square with a dark rim. Too small to see they are not drawn.
        let to_post = max(abs(fract(run / params.deck_post.x) - 0.5) * params.deck_post.x,
            abs(deck.side - 0.5 * params.deck_beam.w));
        let near = 1.0 - smoothstep(0.10, 0.25, px);
        let head = 1.0 - smoothstep(-0.07, -0.03, to_post - params.deck_post.y);
        let rim = 1.0 - smoothstep(0.0, 0.03 + px, abs(to_post - params.deck_post.y));
        c = c * (1.0 + 0.10 * head * near) * (1.0 - 0.6 * rim * near);
    } else {
        slope.y = slope.y * order;
        // Every plank has a tone of its own by its place in the world, not in the tile: the alpha holds its middle.
        let from_first = fract(nr.a - first);
        let middle = (block + select(from_first, 1.0 - from_first, about)) / params.splat_inv_tile;
        let tone = value_noise(vec2<f32>(middle * 2.3 + 11.0, place.x * 0.11 + 5.0)) - 0.5;
        c = c * (1.0 + params.deck_wear.x * tone);
        // The lanes run on from the road (sf_render::road_map).
        let way = textureSampleLevel(road_map, splat_mask_sampler,
            p / vec2<f32>(params.splat_mask_w, params.splat_mask_h), 0.0);
        let kept = max(min(length(way.ba * 2.0 - 1.0), 1.0) - LANE_WORN, 0.0) / (1.0 - LANE_WORN);
        let off = abs(way.g * LANE_M - params.lane_band.x);
        let band = (1.0 - smoothstep(0.0, params.lane_band.z, off - params.lane_band.y)) * kept;
        c = c * mix(one, params.deck_worn.rgb, band);
        // Wheels drag mud from the road over it: long streaks in the bands, and more of it near the ends on land.
        let drag = value_noise(vec2<f32>(place.x * 1.6 + 5.0, place.y * 0.35 + 70.0));
        let near_land = 1.0 - smoothstep(params.deck_tile.z, FAR_OFF, deck.land);
        dirty = params.deck_wear.w * smoothstep(0.3, 0.7, drag) * min(band + near_land, 1.0);
        // Without a road there is no colour of its mud.
        c = c * mix(one, max(params.lane_mud.rgb, vec3<f32>(0.4)), dirty);
        // Wheel tracks along the deck (under the kit): a pair in every other lane, ragged, darker near the ends on land.
        let across = (fract(place.x / (2.0 * LANE_M)) - 0.5) * 2.0 * LANE_M;
        let track = 1.0 - smoothstep(0.0, params.lane_band.z + px,
            abs(abs(across) - params.lane_band.x) - params.lane_band.y);
        let ends = 1.0 - smoothstep(0.0, FAR_OFF, deck.land);
        c = c * (1.0 - params.deck_foot.w * track * (0.5 + 0.5 * ends) * (0.6 + 0.4 * drag));
        rough = rough * mix(1.0, params.deck_worn.w, band);
        slope = slope * (1.0 - 0.4 * band);
        // Damp along the sides, and the beam stands over the planks: they are dark at its foot.
        let in_side = deck.side - params.deck_beam.w;
        damp = 1.0 - smoothstep(0.0, params.deck_damp.y, in_side);
        c = c * (1.0 - params.deck_damp.x * damp)
            * (1.0 - params.deck_wear.y * (1.0 - smoothstep(0.0, params.deck_wear.z + px, in_side)));
        rough = rough * (1.0 - 0.25 * damp);
    }
    let k = deck.cover;
    var out = under;
    out.albedo = mix(under.albedo, c, k);
    out.nxz = mix(under.nxz, turned_uv(slope, turned) * (1.0 - fade), k);
    out.rough = mix(under.rough, clamp(rough, 0.0, 1.0), k);
    out.least_rough = mix(under.least_rough, params.deck_tile.w, k);
    out.f0 = mix(under.f0, vec3<f32>(0.04, 0.032, 0.026), k);
    out.mud = mix(under.mud, max(0.6 + 0.4 * damp, dirty), k);
    out.wet = mix(under.wet, 0.0, k);
    return out;
}
// The joists under one tile (tools/sf_terrain_gen/src/deck.rs).
const DECK_JOISTS: f32 = 4.0;
// Gaps between its planks at which a tile may begin, as shares of the tile (`a_tile_of_planks_may_be_moved_by_a_joist`).
const DECK_STARTS: vec4<f32> = vec4<f32>(0.0, 0.2168, 0.4805, 0.7129);

// The two sides of a shore (WP11.18c4). `liquid` is the share of water in the blend of the cells: 0.5 on the border, `px` the
// metres under a pixel. Called only where water and land meet.
fn wash_shore(ground: Surface, p: vec2<f32>, liquid: f32, px: f32) -> Surface {
    var out = ground;
    // Metres out from the border: the blend is a smoothstep, turned back by its own inverse.
    let along = 0.5 - sin(asin(clamp(1.0 - 2.0 * liquid, -1.0, 1.0)) / 3.0);
    let askew = vec2<f32>(dot(p, vec2<f32>(0.848, 0.530)), dot(p, vec2<f32>(-0.530, 0.848)));
    // Seen from far the noises are smaller than a pixel: the line keeps its place and grows faint.
    let near = 1.0 - smoothstep(0.4, 1.4, px);
    let tear = (0.65 * value_noise(askew * 0.9 + vec2<f32>(3.0, 61.0)) + 0.35 * value_noise(askew * 3.1) - 0.5) * near;
    let reach = params.shore_ramp.y;
    let out_m = (along * 2.0 - 1.0) * reach;
    // Nothing is moved where the blend ends, so the water and the land beyond it stay as they are.
    let room = 1.0 - (out_m / reach) * (out_m / reach);
    let at = out_m + 2.0 * params.shore_foam.w * tear * room;
    let land = 1.0 - smoothstep(-0.08 - px, 0.08 + px, at);
    let wet = land * smoothstep(-0.95 * reach, -0.35 * reach, at);
    let bed = (1.0 - land) * (1.0 - smoothstep(0.0, 0.9 * reach, at));
    out.albedo = mix(out.albedo, params.shore_bank.rgb, params.shore_bank.w * wet);
    out.albedo = mix(out.albedo, params.shore_bed.rgb, params.shore_bed.w * bed);
    out.rough = mix(out.rough, params.shore_ramp.x, params.shore_bank.w * wet);
    out.mud = max(out.mud, params.shore_bank.w * wet);
    // The foam lies in pieces of a few metres. A pixel wider than the line shows as much of it as lies in it.
    let thin = params.shore_foam.y;
    let wide = max(thin, 0.5 * px);
    let drawn = (1.0 - smoothstep(0.4 * wide, 1.4 * wide, abs(at - params.shore_foam.z))) * thin / wide;
    let there = value_noise(askew * 0.45 + vec2<f32>(87.0, 12.0)) + 0.25 * (value_noise(askew * 2.3 + vec2<f32>(9.0, 33.0)) - 0.5);
    // The middle of the noise is commoner than its ends: the share is laid over 0.2 to 0.8.
    let from_share = 0.8 - 0.6 * params.shore_foam.x;
    let pieces = mix(params.shore_foam.x, smoothstep(from_share - 0.06, from_share + 0.06, there), near);
    let foam = drawn * pieces * params.shore_amount * room;
    out.albedo = mix(out.albedo, vec3<f32>(params.shore_r, params.shore_g, params.shore_b), foam);
    return out;
}

// The distances the water map holds: this far onto the land and this far out.
const LAND_M: f32 = 4.0;
const FAR_M: f32 = 12.0;

// The fine tear of the line of the shore, as a share of its most: the same in terrain.wgsl and water.wgsl, so that all lies on one line.
// Seen from far it is smaller than a pixel and goes.
fn shore_tear(p: vec2<f32>, px: f32) -> f32 {
    let askew = vec2<f32>(dot(p, vec2<f32>(0.848, 0.530)), dot(p, vec2<f32>(-0.530, 0.848)));
    let noise = 0.6 * value_noise(askew * 0.9 + vec2<f32>(3.0, 61.0)) + 0.4 * value_noise(askew * 3.1);
    return (2.0 * noise - 1.0) * (1.0 - smoothstep(0.4, 1.4, px));
}

// The mud on the bank of moving water: its colour and how much of it lies on the ground, how much of the pixel is mud and how wet that is.
struct Bank {
    colour: vec4<f32>,
    lies: f32,
    wet: f32,
};

// Mud along the line of the shore, wet beside the water, its side to the land torn. `at` is how far out over the water the pixel lies,
// negative on the land. Small, and laid on by the caller: a whole surface kept over a branch costs in every pixel.
fn bank_at(p: vec2<f32>, at: f32, px: f32, fade: f32, dpx: vec2<f32>, dpy: vec2<f32>) -> Bank {
    // Nearer to the water than the far side is ever torn, all is mud: no noise is worked out for it.
    var lies = 1.0;
    if (at < params.shore_line.w - params.shore_line.z + 0.12 + px) {
        let torn = 0.6 * value_noise(p * 0.7 + vec2<f32>(51.0, 13.0)) + 0.4 * value_noise(p * 2.9 + vec2<f32>(7.0, 88.0));
        let end = params.shore_line.z + params.shore_line.w * (2.0 * torn - 1.0);
        lies = smoothstep(-end - 0.12 - px, -end + 0.12 + px, at);
    }
    let wet = smoothstep(-0.9, -0.1, at);
    // The clods and stones of the earth, in the colour of the bank.
    let k = params.splat_inv_tile;
    let earth = textureSampleGrad(splat_albedo, material_sampler, p * k, 2, dpx * k, dpy * k).rgb / max(params.splat_far_mean[2].rgb, vec3<f32>(0.01));
    let grain = mix(clamp(earth, vec3<f32>(0.3), vec3<f32>(2.4)), vec3<f32>(1.0), fade);
    let tone = 0.7 + 0.6 * value_noise(p * 1.7 + vec2<f32>(44.0, 6.0));
    // Away from the water it dries to the colour of the bare earth.
    let mud = mix(mix(params.shore_bank.rgb, params.splat_far_mean[2].rgb, 0.3), params.shore_bank.rgb, smoothstep(-1.4, -0.1, at));
    return Bank(vec4<f32>(mud * tone * grain, mix(params.shore_bank.w, 1.0, wet) * lies), lies, wet * f32(lies > 0.0));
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
    var splat_weight = 0.0;
    // How trodden the ground is and the slow noise of its colour: the fields of the grass family, in the cells of ore, road
    // and rock their own (sf_render::wear).
    var wear = 0.0;
    var slow = 0.5;
    // The track of vehicles: how far its middle lies and how deep its ruts are.
    var track = vec2<f32>(1.0, 0.0);
    if (params.splat_on != 0u) {
        let worn = textureSampleLevel(wear_map, splat_mask_sampler,
            in.world_xz / vec2<f32>(params.splat_mask_w, params.splat_mask_h), 0.0);
        wear = worn.r;
        slow = worn.g;
        track = worn.ba;
    }
    // A bridge lies over whatever is there. What the deck looks like is worked out last (`lay_deck`), so that nothing of it has to be
    // kept through all the rest.
    let deck4 = vec4<bool>(is_deck(c00), is_deck(c10), is_deck(c01), is_deck(c11));
    let by_deck = WATERSIDE && any(deck4);
    let liquid4 = vec4<f32>(
        f32((c00.y >> 1u) & 1u), f32((c10.y >> 1u) & 1u),
        f32((c01.y >> 1u) & 1u), f32((c11.y >> 1u) & 1u));
    // How far out over moving water, and where that hides the bed: a pixel must not be so large that the edge is soft that far out.
    let moving = WATERSIDE && params.shore_line.x > 0.0;
    var line = -LAND_M;
    if (moving) {
        line = textureSampleLevel(water_map, splat_mask_sampler,
            in.world_xz / (vec2<f32>(params.index_size) * params.index_meters), 0.0).r * (LAND_M + FAR_M) - LAND_M;
        let px_m = footprint * params.index_meters;
        if (params.bed_hidden > 0.0 && !by_deck && px_m < BED_HIDDEN_PX_M && line > bed_cut(world) + BED_BESIDE_PX * px_m) {
            return vec4<f32>(0.0, 0.0, 0.0, 1.0);
        }
    }
    let px = footprint * params.index_meters + 1e-4;
    var deck = no_deck();
    if (by_deck) {
        deck = deck_at(in.world_xz, fract(q), px, c00, c10, c01, c11);
    }
    // Under the closed deck nothing of the ground shows, so none of it is worked out (WP11.19c).
    let closed = deck.cover >= 1.0;
    // Which grounds that lie over the grass family the four cells are, and how much of the pixel is one of them.
    var of4 = vec4<f32>(-1.0);
    var b4 = vec4<f32>(0.0);
    if (params.ground_on != 0u) {
        of4 = vec4<f32>(ground_of(c00.x), ground_of(c10.x), ground_of(c01.x), ground_of(c11.x));
        let b = fract(q);
        b4 = vec4<f32>((1.0 - b.x) * (1.0 - b.y), b.x * (1.0 - b.y), (1.0 - b.x) * b.y, b.x * b.y);
        if (by_deck) {
            b4 = without_deck(b4, b, deck4, liquid4 > vec4<f32>(0.0));
        }
    }
    let over = dot(b4, select(vec4<f32>(0.0), vec4<f32>(1.0), of4 >= vec4<f32>(0.0)));
    // The fields fade out under ore, road and rock: their ends are too near the colours that must read there.
    let keep = 1.0 - smoothstep(0.0, params.splat_field_end, over);
    let rock = rock_share(in.world_xz, dot(b4, select(vec4<f32>(0.0), vec4<f32>(1.0), of4 >= vec4<f32>(2.0 * f32(GROUND_ROCK)))));
    let one_kind = all(c00 == c10) && all(c00 == c01) && all(c00 == c11);
    let flat4 = vec4<f32>(f32(c00.y & 1u), f32(c10.y & 1u), f32(c01.y & 1u), f32(c11.y & 1u));
    // The share of each of the four cells. Inside a uniform stretch it is all of the first: one sample, no weights.
    var w = vec2<f32>(0.0);
    if (!one_kind && !closed) {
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
        w = smoothstep(vec2<f32>(0.5 - r, 0.5 - r), vec2<f32>(0.5 + r, 0.5 + r), f);
    }
    var w4 = vec4<f32>(
        (1.0 - w.x) * (1.0 - w.y), w.x * (1.0 - w.y),
        (1.0 - w.x) * w.y, w.x * w.y);
    if (by_deck) {
        w4 = without_deck(w4, fract(q), deck4, liquid4 > vec4<f32>(0.0));
    }
    // Keep flat/liquid weights on the smooth border ramp so shore foam stays continuous.
    let liquid_weight = dot(w4, liquid4);
    // Beside moving water the ground of the land runs on under its line, which is not the border of the cells.
    if (moving && liquid_weight > 0.0 && liquid_weight < 1.0) {
        w4 = w4 * (vec4<f32>(1.0) - liquid4);
        w4 = w4 / max(dot(w4, vec4<f32>(1.0)), 1e-6);
    }
    var flat_weight = dot(w4, flat4);

    let fam00 = params.splat_on != 0u && is_splat_family(c00.x);
    let fam10 = params.splat_on != 0u && is_splat_family(c10.x);
    let fam01 = params.splat_on != 0u && is_splat_family(c01.x);
    let fam11 = params.splat_on != 0u && is_splat_family(c11.x);
    let any_fam = fam00 || fam10 || fam01 || fam11;
    // The middle of a full field of ore, of a road or of rock: the earth is hidden, so it is not worked out. Only in
    // the seams of rock something of it shows: there one sample of the earth does.
    let covered = closed || (one_kind && of4.x >= 0.0 && of4.x - 2.0 * floor(of4.x * 0.5) >= GROUND_COVERS_ALL);
    // The large parts stand in the shader once: what is written out twice costs in every pixel, also where it does not run.
    var family: SplatEval;
    if (covered) {
        family.albedo = params.splat_far_mean[2].rgb;
        family.rough = 1.0;
        family.detail_fade = splat_detail_fade(world);
        if (!closed && u32(of4.x * 0.5) == GROUND_ROCK && abs(slow * 2.0 - 1.0) < 0.62 && family.detail_fade < 1.0) {
            let earth = textureSampleGrad(splat_albedo, material_sampler, in.world_xz * params.splat_inv_tile, 2,
                dpx * params.splat_inv_tile, dpy * params.splat_inv_tile).rgb;
            family.albedo = mix(earth, family.albedo, family.detail_fade);
        }
    } else if (any_fam) {
        family = eval_splat(in.world_xz, world, dpx, dpy, wear, slow, keep, rock);
    }
    if (one_kind || closed) {
        // Inside a uniform stretch: one sample, no weights. This way out is worth a branch of its own: most pixels take it.
        if (any_fam || closed) {
            albedo = family.albedo;
            splat_weight = 1.0;
        } else {
            albedo = sample_layer(in.world_xz, uv, i32(c00.x), ddx, ddy, dpx, dpy);
            if (moving && liquid4.x > 0.0) { albedo = params.shore_bank.rgb; }
        }
    } else {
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
        let fam4 = vec4<bool>(fam00, fam10, fam01, fam11);
        let need = select(w4, select(gw, vec4<f32>(0.0), fam4), any_fam) > vec4<f32>(0.0);
        var t0 = family.albedo;
        var t1 = family.albedo;
        var t2 = family.albedo;
        var t3 = family.albedo;
        if (need.x) { t0 = sample_layer(in.world_xz, uv, i32(c00.x), ddx, ddy, dpx, dpy); }
        if (need.y) { t1 = sample_layer(in.world_xz, uv, i32(c10.x), ddx, ddy, dpx, dpy); }
        if (need.z) { t2 = sample_layer(in.world_xz, uv, i32(c01.x), ddx, ddy, dpx, dpy); }
        if (need.w) { t3 = sample_layer(in.world_xz, uv, i32(c11.x), ddx, ddy, dpx, dpy); }
        if (any_fam) {
            let hs = select(vec4<f32>(0.5), vec4<f32>(family.height), fam4);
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
            let bw4_eff = mix(bw4, gw, family.detail_fade);
            albedo = t0 * bw4_eff.x + t1 * bw4_eff.y + t2 * bw4_eff.z + t3 * bw4_eff.w;
            splat_weight = dot(bw4_eff, select(vec4<f32>(0.0), vec4<f32>(1.0), fam4));
        } else {
            albedo = mix(mix(t0, t1, w.x), mix(t2, t3, w.x), w.y);
            if (by_deck) {
                albedo = t0 * w4.x + t1 * w4.y + t2 * w4.z + t3 * w4.w;
            }
        }
    }
    // Ore, road and rock lie on the grass family's earth (they are members of the family while they are on). Their stones
    // thin out over the edge, blended between the four cell centres and frayed by two noises.
    var s: Surface;
    s.albedo = albedo;
    s.nxz = family.nxz * splat_weight;
    s.rough = mix(1.0, family.rough, splat_weight);
    s.least_rough = params.splat_min_roughness;
    s.f0 = vec3<f32>(0.04);
    s.mud = family.mud;
    s.wet = family.wet;
    // Ruts are pressed into open ground, and go with its detail; a road has its own.
    let pressed = splat_weight * (1.0 - over) * (1.0 - family.detail_fade);
    if (!closed && track.y > 0.02 && pressed > 0.0) {
        s = press_ruts(s, in.world_xz, track.x, track.y, pressed);
    }
    if (!closed && splat_weight > 0.0 && over > 0.0) {
        let kind4 = floor(of4 * 0.5);
        let fill4 = of4 - 2.0 * kind4;
        // Written out and not a loop: with its number fixed, each keeps only the code of its own ground.
        s = lay_ground(s, 0u, in.world_xz, share_of(0.0, kind4, fill4, b4, one_kind), slow, splat_weight, family.detail_fade, dpx, dpy);
        s = lay_ground(s, GROUND_ROAD, in.world_xz, share_of(1.0, kind4, fill4, b4, one_kind), slow, splat_weight, family.detail_fade, dpx, dpy);
        s = lay_ground(s, GROUND_ROCK, in.world_xz, vec2<f32>(rock, share_of(2.0, kind4, fill4, b4, one_kind).y), slow, splat_weight, family.detail_fade, dpx, dpy);
    }
    if (WATERSIDE && !moving && liquid_weight > 0.0 && liquid_weight < 1.0 && params.shore_ramp.y > 0.0) {
        s = wash_shore(s, in.world_xz, liquid_weight, px);
    }
    var bank = Bank(vec4<f32>(0.0), 0.0, 0.0);
    if (moving && !closed && line > -min(LAND_M - 0.1, params.shore_line.y + params.shore_line.z + params.shore_line.w + 0.15 + px)) {
        // Under water, further out than the tear reaches back, the mud is the same whatever the line does.
        var at = line;
        if (line < params.shore_line.y) {
            at = line + params.shore_line.y * shore_tear(in.world_xz, px) * smoothstep(0.0, 0.5 * params.index_meters, deck.outside);
        }
        bank = bank_at(in.world_xz, at, px, splat_detail_fade(world), dpx, dpy);
    }
    if (WATERSIDE) {
        s.albedo = mix(s.albedo, bank.colour.rgb, bank.colour.a);
        s.rough = mix(s.rough, params.shore_ramp.x, bank.wet);
        s.mud = max(s.mud, params.shore_bank.w * bank.lies);
        // Under a low sun the side that falls away from it would be black: the bank is lit half as level ground.
        flat_weight = max(flat_weight, params.shore_ramp.w * bank.lies);
    }
    if (by_deck) {
        // The water is dark right beside the deck.
        let dark = 1.0 - smoothstep(0.0, params.deck_post.w, deck.outside);
        s.albedo = s.albedo * (1.0 - params.deck_post.z * dark * liquid_weight);
        // The mud of the cheek runs on over the ground to a torn edge of its own, so the model has none.
        if (params.deck_mud.w > 0.0 && deck.outside < 2.0) {
            let torn = 0.6 * value_noise(in.world_xz * 0.9 + vec2<f32>(19.0, 73.0)) + 0.4 * value_noise(in.world_xz * 3.3 + vec2<f32>(8.0, 27.0));
            let end = params.deck_foot.x + params.deck_foot.y * torn;
            let lies = params.deck_mud.w * (1.0 - liquid_weight) * (1.0 - smoothstep(end - params.deck_foot.z, end, deck.outside));
            let tone = 0.75 + 0.5 * value_noise(in.world_xz * 1.7 + vec2<f32>(44.0, 6.0));
            s.albedo = mix(s.albedo, params.deck_mud.rgb * tone, lies);
            s.mud = max(s.mud, lies);
        }
        if (deck.cover > 0.0) {
            let fade = splat_detail_fade(world);
            s = lay_deck(s, deck, in.world_xz, px, fade, dpx, dpy);
            flat_weight = mix(flat_weight, 1.0, deck.cover);
            splat_weight = mix(splat_weight, 1.0, deck.cover);
            family.detail_fade = mix(family.detail_fade, fade, deck.cover);
        }
    }
    albedo = s.albedo;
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
        let s_nx = s.nxz.x * params.splat_normal_strength;
        let s_nz = s.nxz.y * params.splat_normal_strength;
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
    if (params.splat_on != 0u && splat_weight > 0.0 && family.detail_fade < 1.0 && dot(globals.eye.xyz, globals.eye.xyz) > 1e-6) {
        let v = normalize(globals.eye.xyz - world);
        // Standing water is as smooth as it is; everything else keeps a floor.
        let rough = max(s.rough, mix(s.least_rough, 0.04, s.wet));
        let f0 = s.f0;
        let var_n = clamp(params.splat_specular_aa * (dot(dnx, dnx) + dot(dny, dny)), 0.0, 0.25);
        let alpha = rough * rough;
        let a2 = clamp(alpha * alpha + var_n, 0.0001, 1.0);
        let spec_sun = sun_specular(n, v, globals.light_dir.xyz, a2, f0)
            * globals.light_color.rgb * sun_vis * params.splat_specular;
        let spec_env = env_specular(n, v, rough, f0, params.splat_ambient_specular);
        let sheen = mix(mix(vec3<f32>(1.0), params.splat_mud_sheen.rgb, s.mud), params.wet_sheen.rgb, s.wet);
        // The sheen of water is over 1, so that it shows the pale sky; the sun in it stays as strong as it is.
        color = color + (spec_sun * min(sheen, vec3<f32>(1.0)) + spec_env * sheen) * ((1.0 - family.detail_fade) * splat_weight);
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
