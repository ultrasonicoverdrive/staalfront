// Ground decals (WP11.11e, docs/rules/decal_look.md): structure aprons, scorch marks, craters and
// vehicle tracks laid on the terrain, one instanced draw for all of them, drawn in the scene pass after
// the terrain and before the contact shadows and the models. A decal is a quad of 2 x 2 cells (3 x 3
// lattice points, 9 vertices, 24 indices) whose points are lifted to the terrain height under them, so
// it follows a hillside; the light, the sun shadow and the fog are the terrain's (the same functions
// and the terrain's own bind group at group 1), the picture comes from the atlas at group 2.
//
// An instance is six vec4 (keep in step with `sf_render::decal::DecalInstance`):
//   centre.xyz  the middle of the quad on the ground, in metres (the ground height under it plus the lift),
//   centre.w    opacity, 0 to 1 (already faded by age),
//   shape.x     half length along the decal's axis, metres,
//   shape.y     half width across it, metres,
//   shape.z     the angle of the axis in radians (0 = along +x, turning towards +z, as the contact shadow),
//   shape.w     -1: a relief crater (WP11.20c, `crater` below); uv is a rectangle of `relief`, with its left and right
//               changed over when it is mirrored; 0: the entry is stretched over the quad; else the entry repeats along the axis this many
//               times over the quad's length (a track segment; the entry's `tile_y` rows wrap),
//   uv          the entry's rectangle in the atlas, u0 v0 u1 v1, normalised, without its padding,
//   ground[0..9]  the terrain height at the 3 x 3 lattice points relative to centre.y, row-major with
//               `along` fastest (index = across * 3 + along): ground0 = 0..3, ground1 = 4..7, ground2.x = 8,
//   ground2.y   the phase of the repeat, in repeats (a segment continues the line of the one before it).

// A copy of the scene's `Globals` (scene.wgsl, terrain.wgsl); keep the three in step (a test checks it).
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

// A copy of terrain.wgsl's `TerrainParams` (the bind group at group 1 is the terrain's own); a test
// checks the two are the same text.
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
@group(0) @binding(1) var sun_shadow_map: texture_depth_2d;
@group(0) @binding(2) var sun_shadow_sampler: sampler_comparison;

// The terrain's fog texture and parameters (group 1 is the terrain's bind group), and for the craters what the ground is
// made of; the other bindings of it are not read here.
@group(1) @binding(1) var material_sampler: sampler;
@group(1) @binding(2) var cell_index: texture_2d<u32>;
@group(1) @binding(7) var splat_albedo: texture_2d_array<f32>;
@group(1) @binding(8) var splat_nr: texture_2d_array<f32>;
@group(1) @binding(9) var splat_weights: texture_2d<f32>;
@group(1) @binding(10) var wear_map: texture_2d<f32>;
@group(1) @binding(11) var splat_mask_sampler: sampler;
@group(1) @binding(3) var<uniform> params: TerrainParams;
@group(1) @binding(4) var fog_map: texture_2d<f32>;
@group(1) @binding(5) var fog_sampler: sampler;

// The decal atlas (RGBA8 sRGB, straight alpha, with mips) and its sampler.
@group(2) @binding(0) var atlas: texture_2d<f32>;
@group(2) @binding(1) var atlas_sampler: sampler;

// The craters (WP11.20c): RG = normal (x along the columns, y down the rows), B = height, A = cover; linear, with mips.
@group(2) @binding(2) var relief: texture_2d<f32>;
@group(2) @binding(3) var<uniform> dug: ReliefParams;

// sf_render::decal::ReliefParams says what the numbers are. Lengths are in half sides of a picture.
struct ReliefParams {
    soil: vec4<f32>,
    road: vec4<f32>,
    rock: vec4<f32>,
    ore: vec4<f32>,
    shape: vec4<f32>,
    tone: vec4<f32>,
    shade: vec4<f32>,
    edge: vec4<f32>,
};

// Same function as terrain.wgsl and scene.wgsl: keep in step (a test compares the three texts).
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

struct VertexIn {
    @builtin(vertex_index) vertex: u32,
    @location(0) centre: vec4<f32>,
    @location(1) shape: vec4<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) ground0: vec4<f32>,
    @location(4) ground1: vec4<f32>,
    @location(5) ground2: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    // Position over the quad: -1 to 1 along and across.
    @location(0) local: vec2<f32>,
    @location(1) world: vec3<f32>,
    @location(2) @interpolate(flat) opacity: f32,
    @location(3) @interpolate(flat) normal: vec3<f32>,
    @location(4) @interpolate(flat) uv_rect: vec4<f32>,
    @location(5) @interpolate(flat) repeat: f32,
    @location(6) @interpolate(flat) phase: f32,
    // The axis of the decal in (x, z), and its half length in metres.
    @location(7) @interpolate(flat) axis: vec3<f32>,
    // The middle of the decal in (x, z).
    @location(8) @interpolate(flat) middle: vec2<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let a = in.vertex % 3u;
    let b = in.vertex / 3u;
    var h = array<f32, 9>(
        in.ground0.x, in.ground0.y, in.ground0.z, in.ground0.w,
        in.ground1.x, in.ground1.y, in.ground1.z, in.ground1.w,
        in.ground2.x,
    );
    let local = vec2<f32>(f32(a) - 1.0, f32(b) - 1.0);
    if (in.shape.w < 0.0) {
        // A crater is round: the eight-sided shape round its circle, a sixth smaller than the square. The heights of the lattice
        // are taken at the places its corners have now.
        let old = h;
        for (var i = 0u; i < 9u; i = i + 1u) {
            let x = i % 3u;
            let z = i / 3u;
            if (x != 1u && z != 1u) {
                // 0.235 is 1 - 0.765: between the middle, the two edge middles and the corner, so that a slope stays a plane.
                h[i] = 0.235 * 0.235 * old[4] + 0.235 * 0.765 * (old[z * 3u + 1u] + old[3u + x]) + 0.765 * 0.765 * old[i];
            } else {
                h[i] = old[4] + (old[i] - old[4]) * 1.083;
            }
        }
    }
    let round = select(1.0, select(1.083, 0.765, a != 1u && b != 1u), in.shape.w < 0.0);
    let along = local.x * round * in.shape.x;
    let across = local.y * round * in.shape.y;
    let c = cos(in.shape.z);
    let s = sin(in.shape.z);
    // Along the axis is (c, s) in (x, z); across it is (-s, c): the columns of `model_matrix`.
    let dx = c * along - s * across;
    let dz = s * along + c * across;
    let y = in.centre.y + h[b * 3u + a];
    // The slope of the lattice, for the light: across the middle row and column, rotated to the world.
    // Of a crater these points lie further out.
    let out_to = select(1.0, 1.083, in.shape.w < 0.0);
    let ga = (h[5] - h[3]) / (2.0 * max(in.shape.x, 0.001) * out_to);
    let gc = (h[7] - h[1]) / (2.0 * max(in.shape.y, 0.001) * out_to);
    let gx = ga * c - gc * s;
    let gz = ga * s + gc * c;
    var out: VertexOut;
    let world = vec3<f32>(in.centre.x + dx, y, in.centre.z + dz);
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.local = local * round;
    out.world = world;
    out.opacity = in.centre.w;
    out.normal = normalize(vec3<f32>(-gx, 1.0, -gz));
    out.uv_rect = in.uv_rect;
    out.repeat = in.shape.w;
    out.phase = in.ground2.y;
    out.axis = vec3<f32>(c, s, in.shape.x);
    out.middle = in.centre.xz;
    return out;
}

// As the terrain: dimmed where explored but not visible, and nothing where never explored (the shroud is the terrain's own
// colour there).
fn fogged(world: vec3<f32>, lit: vec3<f32>, cover: f32) -> vec4<f32> {
    if (params.fog_on == 0u) {
        return vec4<f32>(lit, cover);
    }
    let fog_uv = world.xz / (params.cell_meters * vec2<f32>(params.fog_w, params.fog_h));
    let seen = textureSampleLevel(fog_map, fog_sampler, fog_uv, 0.0).rg;
    let explored = smoothstep(0.0, 1.0, seen.r);
    let visible = smoothstep(0.0, 1.0, seen.g);
    let dim = mix(lit, vec3<f32>(params.tint_r, params.tint_g, params.tint_b), params.fog_dim);
    return vec4<f32>(mix(dim, lit, visible), cover * explored);
}

// Same function as terrain.wgsl: keep in step (a test compares the texts).
fn cell_at(cell: vec2<i32>) -> vec2<u32> {
    let c = clamp(cell, vec2<i32>(0, 0), params.index_size - vec2<i32>(1, 1));
    return textureLoad(cell_index, c, 0).rg;
}

// Water, or the deck of a bridge: nothing can be dug there.
fn no_ground(cell: vec2<u32>) -> bool {
    return (cell.y & 2u) != 0u || f32(cell.x) == params.deck_tile.x;
}

// What comes out of a cell of ore (0), road (1) or rock (2), and out of any other: `open`.
fn earth_of(cell: vec2<u32>, open: vec3<f32>) -> vec3<f32> {
    if (cell.x >= 16u || params.ground_on == 0u) {
        return open;
    }
    let kind = params.ground_fill[cell.x >> 2u][cell.x & 3u];
    if (kind < 0.0) {
        return open;
    }
    if (kind < 2.0) {
        return dug.ore.rgb;
    }
    if (kind < 4.0) {
        return dug.road.rgb;
    }
    return dug.rock.rgb;
}

fn is_rock(cell: vec2<u32>) -> f32 {
    if (cell.x >= 16u || params.ground_on == 0u) {
        return 0.0;
    }
    return f32(params.ground_fill[cell.x >> 2u][cell.x & 3u] >= 4.0);
}

struct Earth {
    color: vec3<f32>,
    // How much of it lies on ground at all, and how much of it is rock.
    there: f32,
    rock: f32,
};

// The earth thrown up at `p` (x, z).
fn earth_at(p: vec2<f32>) -> Earth {
    let q = p / params.index_meters - vec2<f32>(0.5);
    let base = vec2<i32>(floor(q));
    let c00 = cell_at(base);
    let c10 = cell_at(base + vec2<i32>(1, 0));
    let c01 = cell_at(base + vec2<i32>(0, 1));
    let c11 = cell_at(base + vec2<i32>(1, 1));
    let f = fract(q);
    // In the middle of a stretch of one kind there is nothing to blend.
    let one = all(c00 == c10) && all(c00 == c01) && all(c00 == c11);
    if (one && no_ground(c00)) {
        return Earth(vec3<f32>(0.0), 0.0, 0.0);
    }
    var open = dug.soil.rgb;
    let laid = earth_of(c00, vec3<f32>(-1.0));
    if (one && laid.r >= 0.0) {
        return Earth(laid, 1.0, is_rock(c00));
    }
    if (params.splat_on != 0u) {
        let at = p / vec2<f32>(params.splat_mask_w, params.splat_mask_h);
        // Grass, green or dry, has soil under it; bare earth, mud and stones are what they are.
        let w = textureSampleLevel(splat_weights, splat_mask_sampler, at, 0.0);
        let grass = max(1.0 - (w.g + w.b + w.a), 0.0);
        let bare = params.splat_far_mean[2].rgb * w.g + params.splat_far_mean[3].rgb * w.b
            + params.splat_far_mean[4].rgb * w.a;
        open = open * grass + bare * dug.soil.w;
        let wear = textureSampleLevel(wear_map, splat_mask_sampler, at, 0.0).r;
        open = mix(open, params.splat_far_mean[3].rgb * dug.soil.w,
            smoothstep(params.splat_wear_mud_start * 0.95, params.splat_cool.w, wear));
    }
    // Under a red sun brown earth is as orange as ore: there it is greyer.
    let warm = clamp((0.75 - globals.light_color.b / max(globals.light_color.r, 1e-4)) / 0.75, 0.0, 1.0);
    open = mix(open, vec3<f32>(dot(open, vec3<f32>(0.2126, 0.7152, 0.0722))), warm * dug.edge.y);
    if (one) {
        return Earth(open, 1.0, 0.0);
    }
    let s = smoothstep(vec2<f32>(0.2), vec2<f32>(0.8), f);
    let color = mix(
        mix(earth_of(c00, open), earth_of(c10, open), s.x),
        mix(earth_of(c01, open), earth_of(c11, open), s.x), s.y);
    let none = vec4<f32>(f32(no_ground(c00)), f32(no_ground(c10)), f32(no_ground(c01)), f32(no_ground(c11)));
    let gone = mix(mix(none.x, none.y, f.x), mix(none.z, none.w, f.x), f.y);
    let rock = mix(mix(is_rock(c00), is_rock(c10), s.x), mix(is_rock(c01), is_rock(c11), s.x), s.y);
    return Earth(color, 1.0 - smoothstep(0.05, 0.3, gone), rock);
}

// One place of the relief: its normal, height (half sides, 0 = the ground) and cover. `at` is the place over the quad, along
// and across, -1 to 1.
fn relief_at(in: VertexOut, at: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
    let q = clamp(at * 0.5 + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    let t = textureSampleGrad(relief, atlas_sampler, in.uv_rect.xy + q.yx * (in.uv_rect.zw - in.uv_rect.xy), gx, gy);
    return vec4<f32>(t.rg, (t.b - dug.shape.x) * dug.shape.y, t.a);
}

// The sun of `ground_visibility` in a crater, with four of its twelve taps: the broken earth hides the coarser edge, and a
// shelled field covers much of the screen.
fn crater_visibility(world: vec3<f32>, n: vec3<f32>, pixel: vec2<f32>) -> f32 {
    if (globals.shadow.x <= 0.0) {
        return 1.0;
    }
    let own = globals.shadow2.z > 0.0;
    let c = globals.shadow_view_proj * vec4<f32>(world + n * globals.shadow.w, 1.0);
    let p = c.xyz / c.w;
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0 || p.z < 0.0) {
        return 1.0;
    }
    let turn = fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    let radius = select(globals.shadow.y, globals.shadow2.y, own) * globals.shadow.z * 0.75;
    let a = vec2<f32>(cos(turn), sin(turn)) * radius;
    let b = vec2<f32>(-a.y, a.x) * 0.6;
    let sum = textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + a, p.z)
        + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv - a, p.z)
        + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv + b, p.z)
        + textureSampleCompareLevel(sun_shadow_map, sun_shadow_sampler, uv - b, p.z);
    return 1.0 - select(globals.shadow.x, globals.shadow2.x, own) * (1.0 - sum * 0.25);
}

// Height and cover alone, at mip level `level`: cheaper, for the steps on the way.
fn height_at(in: VertexOut, at: vec2<f32>, level: f32) -> vec2<f32> {
    let q = clamp(at * 0.5 + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    let t = textureSampleLevel(relief, atlas_sampler, in.uv_rect.xy + q.yx * (in.uv_rect.zw - in.uv_rect.xy), level);
    return vec2<f32>((t.b - dug.shape.x) * dug.shape.y, t.a);
}

// A crater: its shape comes from the picture, its colour from the ground, its light from the sun. `gx`, `gy` are the
// derivatives of the place in the picture, `dpx`, `dpy` those of (x, z).
fn crater(in: VertexOut, gx: vec2<f32>, gy: vec2<f32>, dpx: vec2<f32>, dpy: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(relief));
    let level = log2(max(max(length(gx * size), length(gy * size)), 1.0));
    let far = length(in.local);
    if (far >= 1.0) {
        discard;
    }
    let first = height_at(in, in.local, level);
    // Half the picture is bare ground round the crater: left out, for a clear pixel costs its blending too.
    if (first.y <= 0.004 && abs(first.x) < 0.01) {
        discard;
    }
    let along = in.axis.xy;
    let across = vec2<f32>(-along.y, along.x);
    // The way one looks, down on the ground: how far a place slides over the quad for every metre it lies deeper.
    var look = vec3<f32>(globals.view_proj[0].w, globals.view_proj[1].w, globals.view_proj[2].w);
    if (dot(globals.eye.xyz, globals.eye.xyz) > 1e-6) {
        look = in.world - globals.eye.xyz;
    }
    var slide = vec2<f32>(0.0);
    if (look.y < -1e-3) {
        let over = look.xz / max(-look.y, 0.35 * length(look));
        slide = -vec2<f32>(dot(over, along), dot(over, across)) * dug.shape.w;
    }
    // Two steps towards the place that is really seen; outside the rim nothing is deep enough to need them.
    var at = in.local;
    if (far < dug.edge.x) {
        let second = height_at(in, in.local + slide * first.x, level);
        at = at + slide * mix(first.x, second.x, 0.6);
    } else {
        at = at + slide * first.x * smoothstep(0.0, 1.0, (1.0 - far) / (1.0 - dug.edge.x));
    }
    let r = relief_at(in, at, gx, gy);
    if (r.w <= 0.03) {
        discard;
    }
    // A shell that fell into water or on a bridge leaves nothing, on the bank either.
    if (no_ground(cell_at(vec2<i32>(floor(in.middle / params.index_meters))))) {
        discard;
    }
    let p = in.middle + (along * at.x + across * at.y) * in.axis.z;
    let ground = earth_at(p);
    var albedo = ground.color;
    // The earth thrown out thins into the ground: near the rim it is whole, further out the lumps are left.
    let lump = clamp(r.z / (dug.shade.w * 0.5), 0.0, 1.0);
    let thin = smoothstep(dug.edge.x, dug.edge.x + (1.0 - dug.edge.x) * 0.75, far) * (1.0 - lump);
    var cover = r.w * ground.there * (1.0 - thin) * (1.0 - smoothstep(0.93, 1.0, far));
    if (cover <= 0.03) {
        discard;
    }
    var fine = vec2<f32>(0.0);
    if (params.splat_on != 0u) {
        // The grain of the earth tile, of broken stone on rock, at the scale and in the place it has on the ground round it.
        let tile = select(2, 4, ground.rock > 0.5);
        let tp = p * params.splat_inv_tile;
        // The level between the long and the short side of a pixel: no anisotropy, which costs more than such grain shows.
        let texels = f32(textureDimensions(splat_albedo).x) * params.splat_inv_tile;
        let fineness = 0.5 * log2(max(length(dpx) * length(dpy), 1e-12)) + log2(texels);
        let grain = textureSampleLevel(splat_albedo, material_sampler, tp, tile, max(fineness, 0.0));
        let mean = params.splat_far_mean[tile];
        // Light and dark only: the hues of a tile's stones, so much finer than the slabs, would be coloured specks.
        let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
        let ratio = clamp(dot(grain.rgb, luma) / max(dot(mean.rgb, luma), 0.01), 0.3, 2.0);
        albedo = albedo * mix(1.0, ratio, dug.tone.z);
        cover = clamp(cover + dug.tone.w * (grain.a - mean.w) * 4.0 * cover * (1.0 - cover), 0.0, 1.0);
        if (fineness < 3.0) {
            let nr = textureSampleLevel(splat_nr, material_sampler, tp, tile, max(fineness, 0.0)).rg;
            fine = (nr * 255.0 - vec2<f32>(128.0)) / 127.0 * params.splat_normal_strength * dug.tone.z
                * (1.0 - smoothstep(2.0, 3.0, fineness));
        }
    }
    // Damp and dark in the depth, dry on the rim.
    let deep = smoothstep(0.0, 1.0, -r.z / dug.shade.z);
    let high = clamp(r.z / dug.shade.w, 0.0, 1.0);
    albedo = albedo * mix(1.0, dug.tone.x, deep) * mix(1.0, dug.tone.y, high);

    // The normal of the relief on the slope of the ground.
    let nq = (r.xy * 255.0 - vec2<f32>(128.0)) / 127.0;
    let slope = nq / sqrt(max(1.0 - dot(nq, nq), 0.05)) * dug.shape.z;
    // The columns run across, to the other side when the picture is mirrored; the rows run along.
    let side = sign(in.uv_rect.z - in.uv_rect.x);
    let tilt = across * (slope.x * side) + along * slope.y + fine;
    let g = normalize(in.normal);
    let n = normalize(vec3<f32>(g.x / g.y + tilt.x, 1.0, g.z / g.y + tilt.y));

    // The rim keeps the sun from the bowl: two places towards the sun, up to where nothing is high enough any more.
    let sun = globals.light_dir.xyz;
    let flat_sun = max(length(sun.xz), 1e-3);
    let rise = sun.y / flat_sun;
    let to_sun = vec2<f32>(dot(sun.xz, along), dot(sun.xz, across)) / flat_sun;
    let reach = min((dug.shade.w - min(r.z, 0.0)) / max(rise, 0.05), 0.9);
    let faces = max(dot(n, sun), 0.0);
    var over = 0.0;
    if (faces > 0.0 && far < dug.edge.x && r.z < dug.shade.w * 0.5) {
        for (var i = 1; i <= 2; i = i + 1) {
            let t = reach * f32(i) * 0.4;
            over = max(over, height_at(in, at + to_sun * t, level).x - r.z - t * rise);
        }
    }
    let sunlit = 1.0 - dug.shade.x * smoothstep(0.0, 0.05, over);

    let diffuse = faces * sunlit;
    let hemi = n.y * 0.5 + 0.5;
    let ambient = (globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi)
        * (1.0 - dug.shade.y * deep);
    var seen = 0.0;
    if (diffuse > 0.0) {
        seen = crater_visibility(in.world, g, in.clip.xy);
    }
    let lit = ambient + globals.light_color.rgb * (diffuse * seen);
    return fogged(in.world, albedo * lit, cover * in.opacity);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Across the strip is u, along it is v; in an atlas rectangle u runs right and v down.
    let q = in.local * 0.5 + vec2<f32>(0.5);
    var v = q.x;
    if (in.repeat > 0.0) {
        v = q.x * in.repeat + in.phase;
    }
    let size = in.uv_rect.zw - in.uv_rect.xy;
    // Derivatives of the unwrapped coordinate, so the wrap does not pick the smallest mip at the seam.
    let duv = vec2<f32>(q.y, v);
    let gx = dpdx(duv) * size;
    let gy = dpdy(duv) * size;
    var uv_in = vec2<f32>(clamp(q.y, 0.0, 1.0), clamp(v, 0.0, 1.0));
    if (in.repeat > 0.0) {
        uv_in.y = fract(v);
    }
    let dpx = dpdx(in.world.xz);
    let dpy = dpdy(in.world.xz);
    if (in.repeat < 0.0) {
        return crater(in, gx, gy, dpx, dpy);
    }
    let texel = textureSampleGrad(atlas, atlas_sampler, in.uv_rect.xy + uv_in * size, gx, gy);
    let n = normalize(in.normal);
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    // Hemisphere ambient, as in terrain.wgsl.
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let lit = ambient + globals.light_color.rgb * (diffuse * ground_visibility(in.world, n, in.clip.xy));
    return fogged(in.world, texel.rgb * lit, texel.a * in.opacity);
}
