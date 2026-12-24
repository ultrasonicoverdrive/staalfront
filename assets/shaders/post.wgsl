// The war grade (WP11.11a): one full-screen pass from the HDR scene target to the frame.
//
// Mode 0 (the neutral look) copies the scene colour as it is. Mode 1 does, in this order:
//   1. encode the linear scene colour (clamped to 0..1) to sRGB,
//   2. look it up in the 33^3 LUT, which holds `srgb_encode(grade(srgb_decode(node)))` for the
//      grade look in force (baked by sf_render::grade_gpu from the same `grade` function the CPU
//      preview uses: exposure, white balance, curve, saturation, greens band, bleach bypass, split
//      tone are all inside it),
//   3. decode it, multiply by the vignette (linear light),
//   4. encode and add the grain (encoded units),
// Mode 2 (WP11.18a) does the same after a tone curve on the linear scene colour (`tone_map`, the formula of
// `sf_render::grade::tone_map`), so light over 1 rolls off to white instead of being cut off by step 1.
// Every mode writes the result as linear light: the target is an sRGB format, which encodes it again.
// The vignette and grain are the same formulas and the same integer hash as `vignette` and `grain`
// in crates/sf_render/src/grade.rs (a test compares them).

struct Post {
    vignette: f32,
    vignette_start: f32,
    grain: f32,
    seed: u32,
    size: vec2<f32>,
    // 0 = copy, 1 = graded, 2 = tone curve and graded.
    mode: u32,
    // Number of LUT nodes per axis, as a float.
    lut_size: f32,
    // The bloom (WP11.11l): its strength in x (0 = nothing is added and the bloom texture is not read), 0 in the rest.
    bloom: vec4<f32>,
    // The tone curve of mode 2: the gain in front of it, the knee, the desaturation, 0.
    tone: vec4<f32>,
};

@group(0) @binding(0) var<uniform> post: Post;
@group(0) @binding(1) var hdr: texture_2d<f32>;
@group(0) @binding(2) var lut: texture_3d<f32>;
@group(0) @binding(3) var lut_sampler: sampler;
// The blurred glow (sf_render::bloom, a quarter of the screen's size), or a 1 x 1 black texel while the bloom is off.
@group(0) @binding(4) var bloom_tex: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle that covers the screen.
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn srgb_encode(x: vec3<f32>) -> vec3<f32> {
    let c = clamp(x, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_decode(v: vec3<f32>) -> vec3<f32> {
    let c = clamp(v, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

// The tone curve (WP11.18a): the brightest channel p is left alone up to the knee k; above it p becomes
// k + d * t / (1 + t) with d = 1 - k and t = (p - k) / d, the colour keeps its ratios and pales with the light it
// lost. The same formula as `grade::tone_map` (a test compares the picture).
fn tone_map(light: vec3<f32>) -> vec3<f32> {
    let c = max(light, vec3<f32>(0.0)) * post.tone.x;
    let p = max(c.r, max(c.g, c.b));
    let k = post.tone.y;
    if p <= k {
        return c;
    }
    let d = 1.0 - k;
    let t = (p - k) / d;
    let q = k + d * t / (1.0 + t);
    let pale = 1.0 - 1.0 / (post.tone.z * (p - q) + 1.0);
    return mix(c * (q / p), vec3<f32>(q), pale);
}

fn hash32(v: u32) -> u32 {
    var x = v;
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    return x ^ (x >> 16u);
}

// Triangular noise within +-grain for the pixel, as `grade::grain`.
fn grain_at(pixel: vec2<u32>) -> f32 {
    let h = hash32(pixel.x ^ hash32(pixel.y ^ hash32(post.seed)));
    let h2 = hash32(h ^ 0x9e3779b9u);
    let a = f32(h >> 8u) / 16777216.0;
    let b = f32(h2 >> 8u) / 16777216.0;
    return post.grain * (a + b - 1.0);
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<u32>(frag.xy);
    var scene = textureLoad(hdr, vec2<i32>(pixel), 0).rgb;
    if post.bloom.x > 0.0 {
        // Light that spills round what glows, added in linear light before the clamp and the LUT (WP11.11l).
        let at = (vec2<f32>(pixel) + vec2<f32>(0.5)) / post.size;
        scene = scene + textureSampleLevel(bloom_tex, lut_sampler, at, 0.0).rgb * post.bloom.x;
    }
    if post.mode == 0u {
        return vec4<f32>(scene, 1.0);
    }
    if post.mode == 2u {
        scene = tone_map(scene);
    }
    // Node i of the LUT is the input i / (n - 1); the texel centre is half a texel in.
    let n = post.lut_size;
    let coord = srgb_encode(scene) * ((n - 1.0) / n) + vec3<f32>(0.5 / n);
    let graded = textureSampleLevel(lut, lut_sampler, coord, 0.0).rgb;
    var linear = srgb_decode(graded);
    let uv = (vec2<f32>(pixel) + vec2<f32>(0.5)) / post.size;
    let r = length(uv - vec2<f32>(0.5)) / 0.70710678;
    linear = linear * (1.0 - post.vignette * smoothstep(post.vignette_start, 1.0, r));
    var encoded = srgb_encode(linear);
    if post.grain > 0.0 {
        encoded = encoded + vec3<f32>(grain_at(pixel));
    }
    return vec4<f32>(srgb_decode(encoded), 1.0);
}
