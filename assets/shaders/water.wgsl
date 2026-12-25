// Moving water (WP11.19a, docs/rules/water_look.md): the chunks of the terrain that hold water once more, straight alpha over the
// bed that terrain.wgsl draws. Lit, sun-shadowed and fogged like the ground. The numbers are `water` of terrain_look.ron, the
// movement is sf_render::water::WaterFrame, made from the clock of the game. The CPU copy of the colour of open water is
// sf_render::water::open_water: keep the two in step.
//
// What terrain.wgsl also has (the structs, the sun shadow, the noises, the outline of a deck, the sun's highlight) is copied word
// for word; a test compares.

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
    // 1 = moving water hides the bed from half a cell out (WP11.19a): the bed is not worked out there.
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
};

// Mirrors sf_render::water_gpu::WaterParams.
struct WaterParams {
    // Colours (linear) far from the shore and over a shallow bed; w: 1 / the metres to deep water, and how much of the bed the
    // edge hides.
    deep: vec4<f32>,
    shallow: vec4<f32>,
    // 1 / the metres over which it comes to hide all of the bed, the slow light and dark, 1 / its size (m), 1 / the height of the
    // sun from which the waves take its light with all of their slope.
    body: vec4<f32>,
    // The ripples and the swell: 1 / the metres of a repeat of the tile, and the slope a full channel stands for.
    waves: vec4<f32>,
    // The sky in the water (everywhere, and by how low the mirrored ray points), 1 / the size of the map in metres.
    sky: vec4<f32>,
    // The sun on the ripples: roughness^4, strength, the most it adds, 1 / the metres a pixel at which it is gone.
    glint: vec4<f32>,
    // The lines of foam: colour and amount; 1 / their distance, half their width, how far out they begin, their share.
    foam: vec4<f32>,
    fronts: vec4<f32>,
    // sf_render::water::WaterFrame.
    flow: vec4<f32>,
    jump: vec4<f32>,
    drift: vec4<f32>,
    // The edge: half its softness (m), what is left of the light at it, 1 / the metres over which that is made up, how grey the
    // sky in the water is. The wet line on the bank: its width (m) and how dark.
    edge: vec4<f32>,
    wet: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var sun_shadow_map: texture_depth_2d;
@group(0) @binding(2) var sun_shadow_sampler: sampler_comparison;
@group(1) @binding(2) var cell_index: texture_2d<u32>;
@group(1) @binding(3) var<uniform> params: TerrainParams;
@group(1) @binding(4) var fog_map: texture_2d<f32>;
@group(1) @binding(5) var fog_sampler: sampler;
// Slope along x and z, height, slow light and dark (sf_render::water::wave_tile); repeats on every side.
@group(2) @binding(0) var wave_tile: texture_2d<f32>;
@group(2) @binding(1) var wave_sampler: sampler;
// The distance to the shore and the current, one texel a metre (sf_render::water_map).
@group(2) @binding(2) var water_map: texture_2d<f32>;
@group(2) @binding(3) var map_sampler: sampler;
@group(2) @binding(4) var<uniform> water: WaterParams;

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

fn without_deck(w: vec4<f32>, b: vec2<f32>, deck4: vec4<bool>, liquid4: vec4<bool>) -> vec4<f32> {
    let own = select(select(deck4.x, deck4.y, b.x >= 0.5), select(deck4.z, deck4.w, b.x >= 0.5), b.y >= 0.5);
    let dry = own && !all(deck4 | liquid4);
    let wide = vec4<f32>((1.0 - b.x) * (1.0 - b.y), b.x * (1.0 - b.y), (1.0 - b.x) * b.y, b.x * b.y);
    let left = select(w + 1e-3 * wide, vec4<f32>(0.0), deck4 | (liquid4 & vec4<bool>(dry)));
    return left / max(left.x + left.y + left.z + left.w, 1e-7);
}

// The distances the map holds: this far onto the land and this far out (sf_render::water_map, a test compares).
const LAND_M: f32 = 4.0;
const FAR_M: f32 = 12.0;
// The distances to what floats: this far inside it and this far out.
const HULL_IN_M: f32 = 1.0;
const HULL_OUT_M: f32 = 3.0;
// The reflectance of water seen straight on (sf_render::water::WATER_F0).
const WATER_F0: f32 = 0.02;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) lod: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_xz: vec2<f32>,
    @location(1) world_y: f32,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(in.position, 1.0);
    out.world_xz = in.position.xz;
    out.world_y = in.position.y;
    return out;
}

// The slope of a layer of waves from its texel.
fn slope_of(texel: vec4<f32>, full: f32) -> vec2<f32> {
    return (texel.rg * 255.0 - vec2<f32>(128.0)) / 127.0 * full;
}

// How far out the pixel lies from the shore that terrain.wgsl draws, metres, where water and land meet within the four cells: the
// same wandering border, blend and torn line as `fs_main` and `wash_shore` there (`tear` in x, the metres in y).
fn shore_line(p: vec2<f32>, q: vec2<f32>, footprint: f32, px: f32, liquid4: vec4<f32>, deck4: vec4<bool>) -> vec2<f32> {
    var f = fract(q);
    if (params.wobble > 0.0) {
        let near = 1.0 - smoothstep(0.1, 0.4, footprint);
        let n = vec2<f32>(value_noise(p * 0.9), value_noise(p * 0.9 + vec2<f32>(31.7, 17.3)));
        let window = 4.0 * f * (vec2<f32>(1.0, 1.0) - f);
        f = clamp(
            f + (n - vec2<f32>(0.5, 0.5)) * 2.0 * params.wobble * near * window,
            vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
    }
    let r = clamp(max(params.ramp, 0.5 * footprint), 0.001, 0.5);
    let w = smoothstep(vec2<f32>(0.5 - r, 0.5 - r), vec2<f32>(0.5 + r, 0.5 + r), f);
    var w4 = vec4<f32>((1.0 - w.x) * (1.0 - w.y), w.x * (1.0 - w.y), (1.0 - w.x) * w.y, w.x * w.y);
    if (any(deck4)) {
        w4 = without_deck(w4, fract(q), deck4, liquid4 > vec4<f32>(0.0));
    }
    let liquid = dot(w4, liquid4);
    let along = 0.5 - sin(asin(clamp(1.0 - 2.0 * liquid, -1.0, 1.0)) / 3.0);
    let askew = vec2<f32>(dot(p, vec2<f32>(0.848, 0.530)), dot(p, vec2<f32>(-0.530, 0.848)));
    let near = 1.0 - smoothstep(0.4, 1.4, px);
    let tear = (0.65 * value_noise(askew * 0.9 + vec2<f32>(3.0, 61.0)) + 0.35 * value_noise(askew * 3.1) - 0.5) * near;
    let reach = max(params.shore_ramp.y, 0.01);
    let out_m = (along * 2.0 - 1.0) * reach;
    let room = 1.0 - (out_m / reach) * (out_m / reach);
    return vec2<f32>(tear, out_m + 2.0 * params.shore_foam.w * tear * room);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let p = in.world_xz;
    // Derivatives before any branch.
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    let q = p / params.index_meters - vec2<f32>(0.5, 0.5);
    let footprint = max(fwidth(q.x), fwidth(q.y));
    let px = footprint * params.index_meters + 1e-4;
    let base = vec2<i32>(floor(q));
    let c00 = cell_at(base);
    let c10 = cell_at(base + vec2<i32>(1, 0));
    let c01 = cell_at(base + vec2<i32>(0, 1));
    let c11 = cell_at(base + vec2<i32>(1, 1));
    let liquid4 = vec4<f32>(
        f32((c00.y >> 1u) & 1u), f32((c10.y >> 1u) & 1u),
        f32((c01.y >> 1u) & 1u), f32((c11.y >> 1u) & 1u));
    if (all(liquid4 == vec4<f32>(0.0))) {
        discard;
    }
    let deck4 = vec4<bool>(is_deck(c00), is_deck(c10), is_deck(c01), is_deck(c11));
    var deck = no_deck();
    if (any(deck4)) {
        deck = deck_at(p, fract(q), px, c00, c10, c01, c11);
        if (deck.cover >= 1.0) {
            discard;
        }
    }

    // How far out from the shore: near land the line of the terrain, further out the map.
    let here = textureSampleLevel(water_map, map_sampler, p * water.sky.zw, 0.0);
    var out_m = max(here.r * (LAND_M + FAR_M) - LAND_M, 0.0);
    // How much of its wander the edge of low water has: none where the line of the terrain ends, nor beside the end of a bridge.
    var free = 1.0;
    let land4 = select(vec4<f32>(1.0) - liquid4, vec4<f32>(0.0), deck4);
    if (any(land4 > vec4<f32>(0.0))) {
        let line = shore_line(p, q, footprint, px, liquid4, deck4).y;
        let reach = max(params.shore_ramp.y, 0.01);
        out_m = mix(line, max(out_m, line), smoothstep(0.6 * reach, reach, line));
        if (params.shore_ramp.z > 0.0) {
            free = smoothstep(-reach, -0.6 * reach, line) * smoothstep(0.0, 0.5 * params.index_meters, deck.outside);
        }
    }
    // The edge wanders on two scales that sit crossways to the cell grid and to the tear of the bed (WP11.19a look round 2),
    // and is soft, so that there is no even scallop and no hard line.
    let skew = vec2<f32>(dot(p, vec2<f32>(0.64, -0.77)), dot(p, vec2<f32>(0.77, 0.64)));
    let warp = value_noise(skew * 0.23 + vec2<f32>(11.0, 47.0));
    let wander = 0.65 * (value_noise(skew * 0.29 + 3.0 * warp) - 0.5) + 0.35 * (value_noise(skew * 1.3 + 5.0 * warp) - 0.5);
    // It only reaches out over the bank, never back off the bed: where the bed is still water-coloured nothing of it may show.
    out_m = out_m + (0.6 + 1.1 * wander) * free * (1.0 - smoothstep(1.0, 3.0, out_m));
    let soft = water.edge.x + 0.5 * px;
    let covers = smoothstep(-soft, soft, out_m);
    // The bank is wet and dark along the water, on a narrow line that ends as sharply as the water does.
    // Low water ends at a bank that terrain.wgsl darkens itself, and leaves its depth: a thin film there would stand out as a rim.
    let film = select(1.0, 0.0, params.shore_ramp.z > 0.0);
    let wet = film * water.wet.y * (1.0 - covers) * smoothstep(-water.wet.x - soft, -water.wet.x + soft, out_m);
    if (covers + wet <= 0.05 * (1.0 - film)) {
        discard;
    }

    // The ripples go with the current in two stretches that blend, each laid anew while it is not seen. The swell drifts.
    let current = (here.gb * 255.0 - vec2<f32>(128.0)) / 127.0;
    let small = water.waves.x;
    // A pond has no current: its ripples go with the drift of the swell.
    let carried = p - select(vec2<f32>(0.0), water.drift.zw, dot(current, current) < 1e-5);
    let a = textureSampleGrad(wave_tile, wave_sampler, (carried - current * water.flow.x) * small + water.jump.xy, dpx * small, dpy * small);
    let b = textureSampleGrad(wave_tile, wave_sampler, (carried - current * water.flow.y) * small + water.jump.zw, dpx * small, dpy * small);
    let ripple = mix(a, b, water.flow.z);
    let large = water.waves.z;
    let swell = textureSampleGrad(wave_tile, wave_sampler, (p - water.drift.xy) * large, dpx * large, dpy * large);
    let slow = textureSampleGrad(wave_tile, wave_sampler, p * water.body.z, dpx * water.body.z, dpy * water.body.z).a;
    // Two unlike stretches laid over each other are flatter than one.
    let share = water.flow.z;
    let kept = inverseSqrt(share * share + (1.0 - share) * (1.0 - share));
    let slope = slope_of(ripple, water.waves.y) * kept + slope_of(swell, water.waves.w);
    let n = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    // The body of the water: it takes the light as the ground does.
    let murk = 1.0 + water.body.y * (2.0 * slow - 1.0);
    // The depth does not follow the cells: the map is averaged over a ring wider than a cell and moved by slow noise.
    let ring = 0.9 * params.index_meters * water.sky.zw;
    let blur = 0.2 * (here.r
        + textureSampleLevel(water_map, map_sampler, p * water.sky.zw + vec2<f32>(ring.x, ring.y), 0.0).r
        + textureSampleLevel(water_map, map_sampler, p * water.sky.zw + vec2<f32>(-ring.x, ring.y), 0.0).r
        + textureSampleLevel(water_map, map_sampler, p * water.sky.zw + vec2<f32>(ring.x, -ring.y), 0.0).r
        + textureSampleLevel(water_map, map_sampler, p * water.sky.zw + vec2<f32>(-ring.x, -ring.y), 0.0).r);
    let blur_m = max(blur * (LAND_M + FAR_M) - LAND_M, 0.0);
    let deep_m = mix(max(out_m, 0.0), blur_m, smoothstep(1.0, 3.0, out_m)) + 1.6 * (value_noise(p * 0.17 + vec2<f32>(7.0, 2.0)) - 0.5) * smoothstep(1.0, 3.0, out_m);
    let depth = smoothstep(0.0, 1.0, clamp(deep_m * water.deep.w, 0.0, 1.0));
    let albedo = mix(water.shallow.rgb, water.deep.rgb, depth) * murk;
    let world = vec3<f32>(p.x, in.world_y, p.y);
    let sun = globals.light_dir.xyz;
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let sun_vis = ground_visibility(world, vec3<f32>(0.0, 1.0, 0.0), in.clip.xy);
    // Under a low sun the waves would stand out like dents in metal, their far sides lit by the blue sky alone: there the light
    // takes less of their slope.
    let share_of_slope = clamp(sun.y * water.body.w, 0.0, 1.0);
    let facing = mix(max(sun.y, 0.0), max(dot(n, sun), 0.0), share_of_slope * share_of_slope);
    let lit = ambient + globals.light_color.rgb * (facing * sun_vis);
    var color = albedo * lit;

    // The lines of foam run in towards the shore, one behind the other, torn as the shore is.
    var foam = 0.0;
    if (out_m < water.fronts.z && water.foam.w > 0.0) {
        let from_line = abs(fract(out_m * water.fronts.x + water.flow.w + 0.35 * slope.x) - 0.5) / water.fronts.x;
        let half_m = water.fronts.y;
        let wide = max(half_m, 0.5 * px);
        let drawn = (1.0 - smoothstep(0.4 * wide, 1.4 * wide, from_line)) * half_m / wide;
        let from_share = 0.8 - 0.6 * water.fronts.w;
        // Short broken flecks, none longer than about a metre: the pieces are cut by noise finer than a metre.
        let there = 0.6 * value_noise(p * 1.9 + vec2<f32>(23.0, 5.0)) + 0.4 * value_noise(p * 4.7 + vec2<f32>(2.0, 71.0)) + 0.35 * (ripple.b - 0.5);
        let near = 1.0 - smoothstep(0.4, 1.4, px);
        let pieces = mix(water.fronts.w, smoothstep(from_share - 0.08, from_share + 0.08, there), near);
        foam = drawn * pieces * water.foam.w * (1.0 - smoothstep(0.3 * water.fronts.z, water.fronts.z, out_m));
        color = mix(color, water.foam.rgb * lit, foam);
    }

    // A broken line of foam round what floats, where the map has it (sf_render::water_map::WaterMap::stand_in).
    let hull_m = here.a * (HULL_IN_M + HULL_OUT_M) - HULL_IN_M;
    if (hull_m < water.wet.w) {
        let there = value_noise(p * 2.3 + vec2<f32>(5.0, 31.0)) + 0.5 * (ripple.b - 0.5) + 0.25 * slope.x;
        let ring = (1.0 - smoothstep(0.35 * water.wet.w, water.wet.w, hull_m)) * smoothstep(0.30, 0.62, there);
        let round = ring * water.wet.z;
        color = mix(color, water.foam.rgb * lit, round);
        foam = max(foam, round);
    }

    // The sky and the sun in it. Without an eye (a view from straight above) the sky is seen from above and the sun is not.
    let seen_from = dot(globals.eye.xyz, globals.eye.xyz) > 1e-6;
    var v = vec3<f32>(0.0, 1.0, 0.0);
    if (seen_from) {
        v = normalize(globals.eye.xyz - world);
    }
    let low = 1.0 - clamp(reflect(-v, n).y, 0.0, 1.0);
    // The sky it mirrors is a hazy grey: the ambient light with most of its colour taken out.
    let haze = mix(globals.ambient.rgb, vec3<f32>(dot(globals.ambient.rgb, vec3<f32>(0.3, 0.59, 0.11))), water.edge.w);
    color = color + haze * ((water.sky.x + water.sky.y * low * low) * (1.0 - foam));
    let fine = 1.0 - smoothstep(0.3, 1.0, px * water.glint.w);
    if (seen_from && fine > 0.0) {
        let spec = sun_specular(n, v, sun, water.glint.x, vec3<f32>(WATER_F0)).x * water.glint.y;
        let sun_max = max(max(max(globals.light_color.r, globals.light_color.g), globals.light_color.b), 1.0);
        color = color + globals.light_color.rgb * (min(spec, water.glint.z) / sun_max * fine * sun_vis * (1.0 - foam));
    }
    // The water is dark right beside the deck, as in terrain.wgsl.
    if (deck.outside < params.deck_post.w) {
        color = color * (1.0 - params.deck_post.z * (1.0 - smoothstep(0.0, params.deck_post.w, deck.outside)));
    }
    // Darker at the edge, fading out into the water.
    color = color * mix(water.edge.y, 1.0, smoothstep(0.0, 1.0, max(out_m, 0.0) * water.edge.z));
    // What lies over the bed: the water, and beside it the black of the wet line. Mixed before the fog, so the shroud hides both.
    let hides = mix(water.shallow.w, 1.0, smoothstep(0.0, 1.0, max(out_m, 0.0) * water.body.x));
    let body = covers * max(hides, foam);
    let over = body + wet;
    color = color * (body / max(over, 1e-5));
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
    return vec4<f32>(color, over * (1.0 - deck.cover));
}
