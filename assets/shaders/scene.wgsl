// Forward shader for lit meshes: one directional light + ambient, Lambert.
// Colour = base-colour texture x vertex colour (material base factor x
// COLOR_0, or the instance colour for team parts), WP11.7b.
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
    // The team weight of the vertex: team colour is never textured (team
    // masks in a texture come later), so the fragment skips the texture there.
    @location(4) team: f32,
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
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Sampled before the discard below, in uniform control flow (implicit
    // derivatives for the mip level).
    let texel = textureSample(base_color, base_sampler, in.uv).rgb;
    let base = select(texel, vec3<f32>(1.0), in.team > 0.5);
    // Weight 1 keeps every pixel (the thresholds are all below 1): skip the test.
    if (in.weight < 1.0 && dither_threshold(in.clip.xy) >= in.weight) {
        discard;
    }
    let n = normalize(in.normal);
    let diffuse = max(dot(n, globals.light_dir.xyz), 0.0);
    let lit = globals.ambient.rgb + globals.light_color.rgb * diffuse;
    return vec4<f32>(in.color * base * lit, 1.0);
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
};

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
    // From here as in vs_main (keep in step). `out` is zero-initialised: a varying
    // vs_main sets and this does not is 0 here. Merge note for WP11.7c (#174, the
    // team mask): it adds a `player` varying, so whoever merges second sets
    // `out.player` here too and adds a skinned + mask test, or masked texels on
    // skinned meshes go black.
    let model = mat4x4<f32>(in.model0, in.model1, in.model2, in.model3);
    var out: VertexOut;
    out.clip = globals.view_proj * model * vec4<f32>(position, 1.0);
    out.normal = (model * vec4<f32>(normal, 0.0)).xyz;
    out.color = mix(in.material.rgb, in.color.rgb, in.material.a);
    out.weight = in.color.a;
    out.uv = in.uv;
    out.team = in.material.a;
    return out;
}
