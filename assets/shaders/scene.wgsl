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
    ambient: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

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
};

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

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let model = mat4x4<f32>(in.model0, in.model1, in.model2, in.model3);
    var out: VertexOut;
    out.clip = globals.view_proj * model * vec4<f32>(in.position, 1.0);
    out.normal = (model * vec4<f32>(in.normal, 0.0)).xyz;
    out.color = mix(in.material.rgb, in.color.rgb, in.material.a);
    out.weight = in.color.a;
    out.uv = in.uv;
    out.team = in.material.a;
    out.player = in.color.rgb;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Sampled before the discard below, in uniform control flow (implicit
    // derivatives for the mip level).
    let sample = textureSample(base_color, base_sampler, in.uv);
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
    let albedo = select(
        in.color * base,
        mix(in.color * texel, in.player * shade, mask),
        mask > 0.0,
    );
    // Weight 1 keeps every pixel (the thresholds are all below 1): skip the test.
    if (in.weight < 1.0 && dither_threshold(in.clip.xy) >= in.weight) {
        discard;
    }
    let n = normalize(in.normal);
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    let lit = globals.ambient.rgb + globals.light_color.rgb * diffuse;
    return vec4<f32>(albedo * lit, 1.0);
}
