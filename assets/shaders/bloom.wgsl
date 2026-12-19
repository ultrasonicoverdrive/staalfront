// Bloom (WP11.11l, docs/rules/bloom_look.md): the blur chain over the emissive target that effect.wgsl's
// `fs_emissive` wrote (a quarter of the screen's size, level 0). Three steps, one entry point each:
//   fs_down_first  level 0 -> level 1: 13 taps with a Karis average (each group of the five weighted by
//                  1 / (1 + luma / knee), the knee is bloom_look.ron's `karis_knee`), so one very bright pixel cannot
//                  flicker the whole halo while everything below the knee is left as it is;
//   fs_down        level i -> i + 1: the 13-tap filter of a dual-filter blur, weights adding up to 1;
//   fs_up          the way back: `base * (1 - scatter) + tent(wider level) * scatter`, a 3 x 3 tent of
//                  bilinear taps (weights 1 2 1 / 2 4 2 / 1 2 1 over 16, adding up to 1).
// The weights of the filters add up to 1, so the mean of every level is the mean of level 0 (a test measures it);
// the Karis weights only touch what is brighter than the knee.
// The result is added to the picture in post.wgsl.

struct Step {
    // The texel size of the source level (1 / its size), then the size of the target in pixels.
    texel_dest: vec4<f32>,
    // The scatter, the knee of the Karis average, then two zeros.
    scatter: vec4<f32>,
};

@group(0) @binding(0) var src: texture_2d<f32>;
// For fs_up: the level that is blended with the upsampled source (the wider level is `src`).
@group(0) @binding(1) var base: texture_2d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;
@group(0) @binding(3) var<uniform> step_params: Step;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle that covers the target.
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn uv_of(frag: vec4<f32>) -> vec2<f32> {
    // The pixel's centre as a fraction of the target: the same place in the source, whatever its size.
    return frag.xy / step_params.texel_dest.zw;
}

fn tap(uv: vec2<f32>, dx: f32, dy: f32) -> vec3<f32> {
    return textureSampleLevel(src, linear_clamp, uv + vec2<f32>(dx, dy) * step_params.texel_dest.xy, 0.0).rgb;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs_down(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = uv_of(frag);
    let a = tap(uv, -2.0, 2.0);
    let b = tap(uv, 0.0, 2.0);
    let c = tap(uv, 2.0, 2.0);
    let d = tap(uv, -2.0, 0.0);
    let e = tap(uv, 0.0, 0.0);
    let f = tap(uv, 2.0, 0.0);
    let g = tap(uv, -2.0, -2.0);
    let h = tap(uv, 0.0, -2.0);
    let i = tap(uv, 2.0, -2.0);
    let j = tap(uv, -1.0, 1.0);
    let k = tap(uv, 1.0, 1.0);
    let l = tap(uv, -1.0, -1.0);
    let m = tap(uv, 1.0, -1.0);
    let rgb = e * 0.125 + (a + c + g + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
    return vec4<f32>(rgb, 0.0);
}

@fragment
fn fs_down_first(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = uv_of(frag);
    let a = tap(uv, -2.0, 2.0);
    let b = tap(uv, 0.0, 2.0);
    let c = tap(uv, 2.0, 2.0);
    let d = tap(uv, -2.0, 0.0);
    let e = tap(uv, 0.0, 0.0);
    let f = tap(uv, 2.0, 0.0);
    let g = tap(uv, -2.0, -2.0);
    let h = tap(uv, 0.0, -2.0);
    let i = tap(uv, 2.0, -2.0);
    let j = tap(uv, -1.0, 1.0);
    let k = tap(uv, 1.0, 1.0);
    let l = tap(uv, -1.0, -1.0);
    let m = tap(uv, 1.0, -1.0);
    // Five groups, each the mean of four taps, with the weights of the plain filter (0.125 four times, 0.5 once),
    // each damped where it is bright.
    let g0 = (a + b + d + e) * 0.25;
    let g1 = (b + c + e + f) * 0.25;
    let g2 = (d + e + g + h) * 0.25;
    let g3 = (e + f + h + i) * 0.25;
    let g4 = (j + k + l + m) * 0.25;
    let knee = step_params.scatter.y;
    let rgb = g0 * (0.125 / (1.0 + luma(g0) / knee)) + g1 * (0.125 / (1.0 + luma(g1) / knee))
        + g2 * (0.125 / (1.0 + luma(g2) / knee)) + g3 * (0.125 / (1.0 + luma(g3) / knee))
        + g4 * (0.5 / (1.0 + luma(g4) / knee));
    return vec4<f32>(rgb, 0.0);
}

@fragment
fn fs_up(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = uv_of(frag);
    let wide = (tap(uv, -1.0, 1.0) + tap(uv, 1.0, 1.0) + tap(uv, -1.0, -1.0) + tap(uv, 1.0, -1.0)
        + (tap(uv, 0.0, 1.0) + tap(uv, -1.0, 0.0) + tap(uv, 1.0, 0.0) + tap(uv, 0.0, -1.0)) * 2.0
        + tap(uv, 0.0, 0.0) * 4.0) * 0.0625;
    let own = textureLoad(base, vec2<i32>(frag.xy), 0).rgb;
    return vec4<f32>(own * (1.0 - step_params.scatter.x) + wide * step_params.scatter.x, 0.0);
}
