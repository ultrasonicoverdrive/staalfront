// Grass tufts (WP11.11j2, WP11.11j2b, docs/rules/terrain.md "Grass tufts"): one card a tuft, turned to the
// eye and leaned back, one instance of 16 bytes each, drawn in the scene pass straight after the ground
// decals. A tuft is ground: it is lit as level ground, takes the terrain's sun shadow and fog of war, leaves
// the haze mask alone and writes no depth (the occlusion, the haze and the smoke see the ground under it).
// It shrinks on worn ground and thins out, shrinks and takes the ground's colour with distance.
//
// An instance is `root` (the foot of the tuft in the world, metres) and `bits` (keep in step with
// `sf_render::tufts::TuftInstance`): 0..3 the picture, 3..11 the yaw in 1/256 turn (bit 3 mirrors the
// picture; the whole yaw turns the card only when there is no eye), 11..19 the size
// between scale_min and scale_max, 19..27 the fade hash, 27 hidden, 28..31 the leading ground layer.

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
    splat_pad0: f32,
    splat_pad1: f32,
    splat_far_mean: array<vec4<f32>, 5>,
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
    // lean, 0, 0, 0: how far the card leans back from the eye, as a share of the eye's elevation.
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
    // Without an eye (orthographic): the card stands upright at its own yaw. With one it is turned square
    // to the line of sight and leaned back (CPU copy: tufts::card_axes).
    var across = vec3<f32>(cos(yaw), 0.0, sin(yaw));
    var up = vec3<f32>(0.0, 1.0, 0.0);
    let eye = globals.eye.xyz;
    let to_eye = eye - in.root;
    let flat_m = length(to_eye.xz);
    if (dot(eye, eye) > 1e-6 && flat_m > 1e-4) {
        across = vec3<f32>(to_eye.z, 0.0, -to_eye.x) / flat_m;
        let tilt = tuft.lean.x * atan2(max(to_eye.y, 0.0), flat_m);
        let away = -to_eye.xz / flat_m;
        up = vec3<f32>(away.x * sin(tilt), cos(tilt), away.y * sin(tilt));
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

// The colour of a tuft: its picture in its own tone, pulled to the mean of the ground it stands on, lit as level ground, dimmed where
// it is explored but not visible, and going to the shroud's colour with the ground under it. (Taking the
// alpha down instead, as a decal does, would leave bright specks along the edge of the shroud: the ground
// is mixed already.)
fn tuft_colour(in: VertexOut, texel: vec3<f32>, seen: vec2<f32>) -> vec3<f32> {
    let pull = max(tuft.look.y, in.fade);
    let albedo = mix(texel * in.tone, params.splat_far_mean[in.ground].rgb, pull);
    let n = vec3<f32>(0.0, 1.0, 0.0);
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    // Hemisphere ambient, as in terrain.wgsl.
    let hemi = n.y * 0.5 + 0.5;
    let ambient = globals.ambient_ground.rgb + (globals.ambient.rgb - globals.ambient_ground.rgb) * hemi;
    let lit = ambient + globals.light_color.rgb * (diffuse * sun_visibility(in.world, n));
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
