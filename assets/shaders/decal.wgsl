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
//   shape.w     0: the entry is stretched over the quad; else the entry repeats along the axis this many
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
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var sun_shadow_map: texture_depth_2d;
@group(0) @binding(2) var sun_shadow_sampler: sampler_comparison;

// The terrain's fog texture and parameters (group 1 is the terrain's bind group; the other bindings of
// it are not read here).
@group(1) @binding(3) var<uniform> params: TerrainParams;
@group(1) @binding(4) var fog_map: texture_2d<f32>;
@group(1) @binding(5) var fog_sampler: sampler;

// The decal atlas (RGBA8 sRGB, straight alpha, with mips) and its sampler.
@group(2) @binding(0) var atlas: texture_2d<f32>;
@group(2) @binding(1) var atlas_sampler: sampler;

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
    let along = local.x * in.shape.x;
    let across = local.y * in.shape.y;
    let c = cos(in.shape.z);
    let s = sin(in.shape.z);
    // Along the axis is (c, s) in (x, z); across it is (-s, c): the columns of `model_matrix`.
    let dx = c * along - s * across;
    let dz = s * along + c * across;
    let y = in.centre.y + h[b * 3u + a];
    // The slope of the lattice, for the light: across the middle row and column, rotated to the world.
    let ga = (h[5] - h[3]) / (2.0 * max(in.shape.x, 0.001));
    let gc = (h[7] - h[1]) / (2.0 * max(in.shape.y, 0.001));
    let gx = ga * c - gc * s;
    let gz = ga * s + gc * c;
    var out: VertexOut;
    let world = vec3<f32>(in.centre.x + dx, y, in.centre.z + dz);
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.local = local;
    out.world = world;
    out.opacity = in.centre.w;
    out.normal = normalize(vec3<f32>(-gx, 1.0, -gz));
    out.uv_rect = in.uv_rect;
    out.repeat = in.shape.w;
    out.phase = in.ground2.y;
    return out;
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
    let texel = textureSampleGrad(atlas, atlas_sampler, in.uv_rect.xy + uv_in * size, gx, gy);
    let n = normalize(in.normal);
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    // Hemisphere ambient, as in terrain.wgsl.
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let lit = ambient + globals.light_color.rgb * (diffuse * ground_visibility(in.world, n, in.clip.xy));
    var color = texel.rgb * lit;
    var alpha = texel.a * in.opacity;
    if (params.fog_on != 0u) {
        // As the terrain: dimmed where explored but not visible, and nothing where never explored (the
        // shroud is the terrain's own colour there).
        let fog_uv = in.world.xz / (params.cell_meters * vec2<f32>(params.fog_w, params.fog_h));
        let seen = textureSampleLevel(fog_map, fog_sampler, fog_uv, 0.0).rg;
        let explored = smoothstep(0.0, 1.0, seen.r);
        let visible = smoothstep(0.0, 1.0, seen.g);
        let fogged = mix(color, vec3<f32>(params.tint_r, params.tint_g, params.tint_b), params.fog_dim);
        color = mix(fogged, color, visible);
        alpha = alpha * explored;
    }
    return vec4<f32>(color, alpha);
}
