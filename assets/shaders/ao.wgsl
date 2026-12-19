// Screen-space ambient occlusion (WP11.11i, docs/rules/ao_look.md): four full-screen passes that read the
// scene's depth after the scene pass and make one occlusion value a pixel, `0..1` (1 = open).
//
//   fs_depth   the scene's depth (sample 0 of a multisampled one) -> the view depth in metres, `R32Float`,
//              at the occlusion's resolution (half by default),
//   fs_ao      the depth only: the surface normal is rebuilt from the depth's neighbours, `samples` taps in a
//              spiral round the pixel, as far as `radius_m` metres reach on the screen; each counts by how far it
//              rises over the pixel's own surface (the cosine from the normal, less `bias_m`) and by how near it
//              is in 3D (nothing past `radius_m`, however near on the screen) -> `R8Unorm`,
//   fs_blur_x, fs_blur_y   the two halves of a depth-aware blur that hides the per-pixel turn of the spiral.
//
// The scene's depth is multisampled when the scene is (MSAA 4): this file is used with the token
// `DEPTH_TEXTURE_TYPE` replaced by `texture_depth_2d` or `texture_depth_multisampled_2d`, and `fs_depth` reads
// sample 0 of a pixel in both cases.
//
// View space here is the camera's right, up and forward axes with the eye at the origin: the point of a pixel
// at view depth `w` is `(ndc.x * tan_x * w, ndc.y * tan_y * w, w)`. The depth buffer's value `z` is a view
// depth `w = b / (z - a)` (the same terms as smoke.wgsl).
//
// Keep `AoParams` in step with `sf_render::ao::AoParams` and with the copy in composite.wgsl (a test compares
// the texts).

struct AoParams {
    // x, y: tan(half field of view) across and up, z: the occlusion resolution's step in full pixels (1 or 2),
    // w: taps a pixel.
    cam: vec4<f32>,
    // x, y: the depth buffer's terms a and b (view depth = b / (z - a)), z, w: unused.
    depth: vec4<f32>,
    // The full size in pixels, then the occlusion's size.
    size: vec4<f32>,
    // x: radius in metres, y: strength, z: bias in metres, w: the most the radius is across in full pixels.
    look: vec4<f32>,
    // x: fade from, y: fade to (radius in pixels), z: blur sharpness, w: upsample footprints.
    fade: vec4<f32>,
};

// Beyond the far plane (nothing was drawn): the view depth that says so.
const FAR: f32 = 1.0e9;
const TAU: f32 = 6.28318530718;
// The angle between two taps: the golden angle, so the taps never line up.
const GOLDEN_ANGLE: f32 = 2.39996323;
// What the mean of the taps is multiplied by: calibrated so that `strength` 1 takes the ground at the foot of a tall
// wall down to about half (the value of the exact ambient occlusion there: the wall covers half the sky). The taps
// are few and the ones that count must be near, so their mean is far below the share of the sky they stand for.
const OCCLUSION_GAIN: f32 = 5.0;
// A tap closer than this (metres) counts as if it were this far, so that a tap on the pixel itself is not a wall.
const MIN_DISTANCE: f32 = 0.05;

@group(0) @binding(0) var<uniform> params: AoParams;
@group(0) @binding(1) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(0) @binding(2) var lin_depth: texture_2d<f32>;
@group(0) @binding(3) var ao_in: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle that covers the target.
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_depth(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let full = vec2<i32>(params.size.xy);
    let p = min(vec2<i32>(frag.xy) * i32(params.cam.z), full - vec2<i32>(1));
    let z = textureLoad(scene_depth, p, 0);
    if z >= 1.0 {
        return vec4<f32>(FAR, 0.0, 0.0, 1.0);
    }
    return vec4<f32>(params.depth.y / (z - params.depth.x), 0.0, 0.0, 1.0);
}

// The view depth at occlusion pixel `p` (clamped into the target).
fn lin(p: vec2<i32>) -> f32 {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(params.size.zw) - vec2<i32>(1));
    return textureLoad(lin_depth, q, 0).r;
}

// The view-space point of occlusion pixel `p` at view depth `w`. The pixel stands for the full-resolution
// pixel `p * step`, whose depth `fs_depth` took.
fn view_pos(p: vec2<i32>, w: f32) -> vec3<f32> {
    let q = clamp(p, vec2<i32>(0), vec2<i32>(params.size.zw) - vec2<i32>(1));
    let uv = (vec2<f32>(q) * params.cam.z + vec2<f32>(0.5)) / params.size.xy;
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return vec3<f32>(ndc.x * params.cam.x * w, ndc.y * params.cam.y * w, w);
}

// Interleaved gradient noise (Jimenez 2014): a different turn of the spiral for every pixel, with a pattern
// that blurs away.
fn gradient_noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs_ao(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(frag.xy);
    let w0 = lin(p);
    if w0 >= FAR * 0.5 {
        return vec4<f32>(1.0, 0.0, 0.0, 1.0);
    }
    let radius_m = params.look.x;
    // The radius on the screen, in full-resolution pixels: metres over the metres one pixel spans at this depth.
    let focal = 0.5 * params.size.y / params.cam.y;
    let radius_full = radius_m * focal / w0;
    // Fades out when the radius is only a few pixels across (a far zoom): there it is noise, not contact.
    let fade = smoothstep(params.fade.y, params.fade.x, radius_full);
    if fade <= 0.0 {
        return vec4<f32>(1.0, 0.0, 0.0, 1.0);
    }
    let radius_px = min(radius_full, params.look.w) / params.cam.z;
    let centre = view_pos(p, w0);

    // The normal from the nearer of the two neighbours along each axis (so it does not bend over an edge).
    let wl = lin(p + vec2<i32>(-1, 0));
    let wr = lin(p + vec2<i32>(1, 0));
    let wu = lin(p + vec2<i32>(0, -1));
    let wd = lin(p + vec2<i32>(0, 1));
    // (At the edge of the target only the neighbour inside it is there.)
    let size = vec2<i32>(params.size.zw);
    let has_l = p.x > 0;
    let has_r = p.x + 1 < size.x;
    let has_u = p.y > 0;
    let has_d = p.y + 1 < size.y;
    var dx = view_pos(p + vec2<i32>(1, 0), wr) - centre;
    if has_l && (!has_r || abs(w0 - wl) < abs(wr - w0)) {
        dx = centre - view_pos(p + vec2<i32>(-1, 0), wl);
    }
    // Up on the screen is up in view space; the pixel row below is one step down.
    var dy = view_pos(p + vec2<i32>(0, -1), wu) - centre;
    if has_d && (!has_u || abs(w0 - wd) < abs(wu - w0)) {
        dy = centre - view_pos(p + vec2<i32>(0, 1), wd);
    }
    var n = normalize(cross(dx, dy));
    // Facing the eye.
    if dot(n, centre) > 0.0 {
        n = -n;
    }
    if any(n != n) {
        n = -normalize(centre);
    }

    let taps = i32(params.cam.w);
    let turn = gradient_noise(frag.xy) * TAU;
    var sum = 0.0;
    for (var i = 0; i < taps; i = i + 1) {
        let t = (f32(i) + 0.5) / params.cam.w;
        let angle = turn + f32(i) * GOLDEN_ANGLE;
        let offset = vec2<f32>(cos(angle), sin(angle)) * (radius_px * t);
        let q = p + vec2<i32>(round(offset));
        let wq = lin(q);
        if wq >= FAR * 0.5 {
            continue;
        }
        let v = view_pos(q, wq) - centre;
        let vv = dot(v, v);
        // How much the tap rises over this pixel's own surface as seen from the pixel (the cosine of the angle from the
        // normal to the tap, 0 at or under the surface, less the bias in metres), and how near it is (to 0 at the
        // radius: a thing further off than that does not count however near it is on the screen).
        let rise = clamp((dot(v, n) - params.look.z) / max(sqrt(vv), MIN_DISTANCE), 0.0, 1.0);
        let near = clamp(1.0 - vv / (radius_m * radius_m), 0.0, 1.0);
        sum = sum + rise * near;
    }
    let occlusion = clamp(OCCLUSION_GAIN * sum / params.cam.w, 0.0, 1.0);
    let ao = clamp(1.0 - params.look.y * occlusion * fade, 0.0, 1.0);
    return vec4<f32>(ao, 0.0, 0.0, 1.0);
}

// The shape of the blur: a taps `k` away count `exp(-k^2 / (2 * 1.5^2))` (a Gaussian of 1.5 pixels, seven taps).
fn blur_weight(k: i32) -> f32 {
    let x = f32(k);
    return exp(-x * x / 4.5);
}

// One half of the blur along `dir`: a neighbour counts less the further its depth is from the plane through this
// pixel and its nearer neighbour (so a ramp of ground blurs and a step of a unit's wall does not).
fn blur(p: vec2<i32>, dir: vec2<i32>) -> f32 {
    let centre = textureLoad(ao_in, p, 0).r;
    let w0 = lin(p);
    if w0 >= FAR * 0.5 {
        return centre;
    }
    let ahead = lin(p + dir) - w0;
    let behind = w0 - lin(p - dir);
    var slope = ahead;
    if abs(behind) < abs(ahead) {
        slope = behind;
    }
    let size = vec2<i32>(params.size.zw);
    var sum = centre;
    var total = 1.0;
    for (var k = 1; k <= 3; k = k + 1) {
        for (var s = -1; s <= 1; s = s + 2) {
            let q = p + dir * (k * s);
            if any(q < vec2<i32>(0)) || any(q >= size) {
                continue;
            }
            let wq = lin(q);
            if wq >= FAR * 0.5 {
                continue;
            }
            let off = (wq - (w0 + slope * f32(k * s))) * params.fade.z;
            let weight = blur_weight(k) * exp(-off * off);
            sum = sum + weight * textureLoad(ao_in, q, 0).r;
            total = total + weight;
        }
    }
    return sum / total;
}

@fragment
fn fs_blur_x(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(blur(vec2<i32>(frag.xy), vec2<i32>(1, 0)), 0.0, 0.0, 1.0);
}

@fragment
fn fs_blur_y(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(blur(vec2<i32>(frag.xy), vec2<i32>(0, 1)), 0.0, 0.0, 1.0);
}
