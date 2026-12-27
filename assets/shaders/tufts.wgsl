// Grass tufts (WP11.11j2, WP11.11j2b, docs/rules/terrain.md "Grass tufts"): one card a tuft, turned to the
// camera (the same way for every tuft, but for a small yaw of its own) and leaned back, one instance of 16
// bytes each, drawn in the scene pass straight after the ground decals. A tuft is ground: it is lit as
// level ground, takes the terrain's sun shadow and fog of war, leaves the haze mask alone and writes no
// depth (the occlusion, the haze and the smoke see the ground under it). It shrinks on worn ground and
// thins out, shrinks and takes the ground's colour with distance.
//
// An instance is `root` (the foot of the tuft in the world, metres) and `bits` (keep in step with
// `sf_render::tufts::TuftInstance`): 0..3 the picture, 3..11 the yaw (bit 3 mirrors the picture; the whole
// byte is a small turn from the camera's axis, or in 1/256 turn the card's yaw without an eye), 11..19 the
// size between scale_min and scale_max, 19..27 the fade hash, 27 hidden, 28..31 the leading ground layer.

// A copy of the scene's `Globals` (scene.wgsl, terrain.wgsl, decal.wgsl; a test checks it).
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

// A copy of terrain.wgsl's `TerrainParams` (group 1 is the terrain's own bind group; a test checks it).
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

// The numbers of `terrain_look.ron` `tufts` and the cards of the manifest (`tufts_gpu::TuftParams`).
struct TuftParams {
    // Width and height in metres at scale 1, the sway weight of the top, 0.
    card: array<vec4<f32>, 8>,
    // The picture in its layer: u0, v0 (top), u1, v1 (ground line).
    uv: array<vec4<f32>, 8>,
    // fade_from_m, fade_until_m, wear_from, wear_cut.
    fade: vec4<f32>,
    // cutoff, ground_blend, scale_min, scale_max - scale_min.
    look: vec4<f32>,
    // How far the card leans back, as a share of the camera's pitch; the largest yaw of a tuft from the
    // camera's axis, radians; the pull to the ground's colour at the foot, and the height where it is over.
    lean: vec4<f32>,
    // vary_light, vary_hue, height_light, mip_bias: how far the tone of one tuft goes from the picture's, how
    // much lighter the tip and darker the foot is, and the shift of the mip level.
    tone: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var sun_shadow_map: texture_depth_2d;
@group(0) @binding(2) var sun_shadow_sampler: sampler_comparison;

// Of the terrain's bind group: its parameters, the fog of war and the wear map (1 texel a metre).
@group(1) @binding(3) var<uniform> params: TerrainParams;
@group(1) @binding(4) var fog_map: texture_2d<f32>;
@group(1) @binding(5) var fog_sampler: sampler;
@group(1) @binding(10) var wear_map: texture_2d<f32>;

// The tuft pictures, one a layer (RGBA8 sRGB, straight alpha, with mips).
@group(2) @binding(0) var tufts: texture_2d_array<f32>;
@group(2) @binding(1) var tuft_sampler: sampler;
@group(2) @binding(2) var<uniform> tuft: TuftParams;

// Same function as terrain.wgsl, decal.wgsl and scene.wgsl: keep in step (a test compares the texts).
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

// Same function as scene.wgsl: keep in step (a test compares the two texts).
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

struct VertexIn {
    @builtin(vertex_index) vertex: u32,
    @location(0) root: vec3<f32>,
    @location(1) bits: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec3<f32>,
    @location(2) @interpolate(flat) picture: u32,
    // How far the tuft has faded, 0 to 1, and its ground layer.
    @location(3) @interpolate(flat) fade: f32,
    @location(4) @interpolate(flat) ground: u32,
    // The colour of the picture is taken times this: the tuft's own tone, and its height.
    @location(5) tone: vec3<f32>,
    // Height in the card, 0 at the foot to 1 at the tip.
    @location(6) height: f32,
};

// The tone of one tuft: a little lighter or darker, and a little yellower or bluer, than its picture. From an
// integer hash of the bits it has (yaw, size, fade hash; not the hidden bit), so it costs no instance bytes.
// The CPU copy is sf_render::tufts::tone.
fn tuft_tone(bits: u32) -> vec3<f32> {
    let h = ((bits >> 3u) & 0xffffffu) * 2654435769u;
    let light = f32(h >> 24u) / 127.5 - 1.0;
    let hue = (f32((h >> 16u) & 255u) / 127.5 - 1.0) * tuft.tone.y;
    return (1.0 + light * tuft.tone.x) * vec3<f32>(1.0 + hue, 1.0, 1.0 - hue);
}

// The CPU copies are sf_render::tufts::height_share and sf_render::tufts::card_axes.
@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let picture = in.bits & 7u;
    let card = tuft.card[picture];
    let uv = tuft.uv[picture];

    // Distance from the eye; an orthographic view has no eye and nothing fades.
    var fade = 0.0;
    if (dot(globals.eye.xyz, globals.eye.xyz) > 1e-6) {
        fade = smoothstep(tuft.fade.x, tuft.fade.y, length(in.root - globals.eye.xyz));
    }
    let hash = f32((in.bits >> 19u) & 255u) / 256.0;
    let size = vec2<i32>(textureDimensions(wear_map));
    let metre = clamp(vec2<i32>(floor(in.root.xz)), vec2<i32>(0), size - vec2<i32>(1));
    let wear = textureLoad(wear_map, metre, 0).r;
    var share = (1.0 - fade) * (1.0 - smoothstep(tuft.fade.z, tuft.fade.w, wear));
    if (((in.bits >> 27u) & 1u) == 1u || hash < fade) {
        share = 0.0;
    }

    // The four vertices of the card: left bottom, right bottom, right top, left top.
    let corner = in.vertex % 4u;
    let right = f32(corner == 1u || corner == 2u);
    let top = f32(corner >= 2u);
    let yaw = f32((in.bits >> 3u) & 255u) / 256.0 * 6.2831853;
    let scale = tuft.look.z + tuft.look.w * f32((in.bits >> 11u) & 255u) / 255.0;
    // Without an eye (orthographic) the card stands upright at its own yaw. With one it stands along the
    // camera's right axis, turned by a small yaw of its own, and leans back by a share of the camera's pitch.
    // Nothing here depends on where the tuft is, so a pan turns no card (CPU copy: tufts::card_axes).
    var across = vec3<f32>(cos(yaw), 0.0, sin(yaw));
    var up = vec3<f32>(0.0, 1.0, 0.0);
    let vp = globals.view_proj;
    let camera_right = vec2<f32>(vp[0].x, vp[2].x);
    let forward = vec3<f32>(vp[0].w, vp[1].w, vp[2].w);
    if (length(forward) > 1e-6 && length(camera_right) > 1e-4) {
        let turn = (yaw / 3.14159265 - 1.0) * tuft.lean.y;
        let r = normalize(camera_right);
        let c = vec2<f32>(r.x * cos(turn) - r.y * sin(turn), r.x * sin(turn) + r.y * cos(turn));
        across = vec3<f32>(c.x, 0.0, c.y);
        let tilt = tuft.lean.x * asin(clamp(-forward.y / length(forward), 0.0, 1.0));
        up = vec3<f32>(c.y * sin(tilt), cos(tilt), -c.x * sin(tilt));
    }
    // Bit 0 of the yaw mirrors the picture, not the card.
    var u_right = right;
    if (((in.bits >> 3u) & 1u) == 1u) {
        u_right = 1.0 - right;
    }
    // A tuft that is gone is a point: nothing is rasterised.
    let along = (right - 0.5) * card.x * scale * f32(share > 0.0);
    var world = in.root + across * along + up * (top * card.y * scale * share);
    // The sway is that of the foliage; a lower tuft moves less.
    world = world + wind_offset(in.root, card.z * top * scale * share);

    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.uv = vec2<f32>(mix(uv.x, uv.z, u_right), mix(uv.w, uv.y, top));
    out.world = world;
    out.picture = picture;
    out.fade = fade;
    out.ground = in.bits >> 28u;
    out.height = top;
    out.tone = tuft_tone(in.bits) * (1.0 + tuft.tone.z * (2.0 * top - 1.0));
    return out;
}

// The terrain's fog of war at a point: explored and visible, 0 to 1.
fn seen_at(world: vec3<f32>) -> vec2<f32> {
    if (params.fog_on == 0u) {
        return vec2<f32>(1.0);
    }
    let fog_uv = world.xz / (params.cell_meters * vec2<f32>(params.fog_w, params.fog_h));
    let seen = textureSampleLevel(fog_map, fog_sampler, fog_uv, 0.0).rg;
    return smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), seen);
}

// The colour of a tuft: its picture in its own tone, pulled to the mean of the ground it stands on (most
// at its foot, so that the card has no lower edge to see; CPU copy: tufts::ground_pull), lit as level
// ground, dimmed where it is explored but not visible, and going to the shroud's colour with the ground
// under it. (Taking the alpha down instead, as a decal does, would leave bright specks along the edge of
// the shroud: the ground is mixed already.)
fn tuft_colour(in: VertexOut, texel: vec3<f32>, seen: vec2<f32>) -> vec3<f32> {
    let own = mix(tuft.lean.z, tuft.look.y, smoothstep(0.0, tuft.lean.w, in.height));
    let pull = max(own, in.fade);
    let albedo = mix(texel * in.tone, params.splat_far_mean[in.ground].rgb, pull);
    let n = vec3<f32>(0.0, 1.0, 0.0);
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    // Hemisphere ambient, as in terrain.wgsl.
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let lit = ambient + globals.light_color.rgb * (diffuse * ground_visibility(in.world, n, in.clip.xy));
    let color = albedo * lit;
    if (params.fog_on == 0u) {
        return color;
    }
    let fogged = mix(color, vec3<f32>(params.tint_r, params.tint_g, params.tint_b), params.fog_dim);
    let shroud = vec3<f32>(params.shroud_r, params.shroud_g, params.shroud_b);
    return mix(shroud, mix(fogged, color, seen.y), seen.x);
}

// One sample a pixel: a hard cut. Nothing at all is drawn in the shroud.
@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSampleBias(tufts, tuft_sampler, in.uv, in.picture, tuft.tone.w);
    let seen = seen_at(in.world);
    if (texel.a < tuft.look.x || seen.x <= 0.0) {
        discard;
    }
    return vec4<f32>(tuft_colour(in, texel.rgb, seen), 1.0);
}

// Alpha to coverage: the edge sharpened to a pixel as in scene.wgsl `fs_cutout_a2c`; fading takes
// coverage away.
@fragment
fn fs_a2c(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSampleBias(tufts, tuft_sampler, in.uv, in.picture, tuft.tone.w);
    let seen = seen_at(in.world);
    let width = max(fwidth(texel.a), 1.0 / 256.0);
    if (seen.x <= 0.0) {
        discard;
    }
    let edge = clamp((texel.a - tuft.look.x) / width + 0.5, 0.0, 1.0);
    return vec4<f32>(tuft_colour(in, texel.rgb, seen), edge * (1.0 - in.fade));
}
