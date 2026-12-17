// The composite pass (WP11.11i, docs/rules/ao_look.md): one full-screen pass over the resolved HDR target after
// the scene pass and before the smoke, blended as `dst * src.a + src.rgb` (blend `One`, `SrcAlpha`). The
// ambient occlusion is `src = (0, 0, 0, ao)`. The distance haze (WP11.11k) joins here: `src.rgb` the haze
// light, `src.a` the occlusion times what the haze leaves.
//
// The occlusion is upsampled from its own resolution (half by default) to the screen: the four nearest
// texels, each weighted by how near its depth is to the screen pixel's depth (within `upsample_footprints`
// pixel footprints), so the darkening of a unit's foot does not smear over the ground behind it.
//
// `fs_debug` is the same value as a grey picture, replacing the target (a blend state of its own): the
// occlusion on its own, for the tests and for `Renderer::set_ao_debug`.
//
// The scene's depth is multisampled when the scene is: the token `DEPTH_TEXTURE_TYPE` is replaced as in ao.wgsl,
// and sample 0 is read.
//
// Keep `AoParams` in step with ao.wgsl (a test compares the texts).

struct AoParams {
    cam: vec4<f32>,
    depth: vec4<f32>,
    size: vec4<f32>,
    look: vec4<f32>,
    fade: vec4<f32>,
};

const FAR: f32 = 1.0e9;

@group(0) @binding(0) var<uniform> params: AoParams;
@group(0) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(0) @binding(2) var lin_depth: texture_2d<f32>;
@group(0) @binding(3) var ao_in: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn texel(p: vec2<i32>) -> vec2<f32> {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(params.size.zw) - vec2<i32>(1));
    return vec2<f32>(textureLoad(lin_depth, q, 0).r, textureLoad(ao_in, q, 0).r);
}

// The occlusion at full-resolution pixel `px`.
fn ao_at(px: vec2<i32>) -> f32 {
    let z = textureLoad(scene_depth, px, 0);
    if z >= 1.0 {
        return 1.0;
    }
    let w = params.depth.y / (z - params.depth.x);
    // Texel `i` of the occlusion stands for the full pixel `i * step`.
    let u = vec2<f32>(px) / params.cam.z;
    let base = floor(u);
    let fr = u - base;
    let i0 = vec2<i32>(base);
    // One pixel's footprint on a surface square to the view, in metres, and the depth difference that still
    // counts as the same surface.
    let footprint = w * 2.0 * params.cam.y / params.size.y;
    let tolerance = params.fade.w * footprint + 0.01;
    var sum = 0.0;
    var total = 0.0;
    for (var j = 0; j < 2; j = j + 1) {
        for (var i = 0; i < 2; i = i + 1) {
            let bw = select(1.0 - fr.x, fr.x, i == 1) * select(1.0 - fr.y, fr.y, j == 1);
            if bw <= 0.0 {
                continue;
            }
            let t = texel(i0 + vec2<i32>(i, j));
            var weight = 0.00001;
            if t.x < FAR * 0.5 {
                let d = (t.x - w) / tolerance;
                weight = exp(-d * d) + 0.00001;
            }
            sum = sum + bw * weight * t.y;
            total = total + bw * weight;
        }
    }
    return sum / total;
}

@fragment
fn fs_main(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, ao_at(vec2<i32>(frag.xy)));
}

@fragment
fn fs_debug(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let ao = ao_at(vec2<i32>(frag.xy));
    return vec4<f32>(ao, ao, ao, 1.0);
}
