// UI shader (sf_ui, WP1.12): textured, tinted quads in window pixels.
// One pipeline and one draw call for everything (WP11.17g): solid rectangles
// sample a white texel, glyphs and skin sample the atlas as coverage, the
// colour pictures (cursors, the minimap image) sample the same atlas through
// its sRGB view, the boxes of the HUD (WP11.17m-1) are a distance field with
// the paint of `BoxParams`, and the build pictures are layers of a texture
// array of their own. `mode` in the vertex says which.

struct Screen {
    // Target size in pixels.
    size: vec2<f32>,
    // 1.0 when the target is an sRGB format: vertex colors are authored in
    // sRGB and must be converted to linear light before the hardware
    // converts back on write.
    srgb_target: f32,
    _pad: f32,
};

// One box (`sf_ui::plate::BoxParams`): sizes in pixels, colours packed sRGB
// RGBA8 (red lowest).
struct BoxParams {
    // x, y, w, h.
    rect: vec4<f32>,
    // Corner radius, cut size, cut corner (0 none, 1 top right, 2 top left), one logical pixel.
    shape: vec4<f32>,
    // Where the four stops of the vertical gradient lie, 0..1.
    stops: vec4<f32>,
    // The glow: centre and radii, in parts of the box.
    glow: vec4<f32>,
    // Widths: outer line, inner edge, how far down the inner edge reaches its middle colour, lip.
    edge: vec4<f32>,
    // Reach: the light from above, the dark at the foot, the inner shadow; the grain's strength.
    inner: vec4<f32>,
    // The soft shadow's blur and how far down it lies; the tight shadow's blur; the line under it.
    shadow: vec4<f32>,
    // Segments: pitch and gap (0 = none); the grain tile's first texel in the atlas.
    segment: vec4<f32>,
    // The colours at the four stops.
    paint: vec4<u32>,
    // Glow, outer line, inner edge at the top, inner edge at its middle.
    c_edge: vec4<u32>,
    // Inner edge at the foot, lip, light, foot.
    c_light: vec4<u32>,
    // Inner shadow, soft shadow, tight shadow, segment gap.
    c_dark: vec4<u32>,
    // The line of light under the box, then unused.
    c_under: vec4<u32>,
};

// Side of the grain tile (`plate::GRAIN_SIDE`).
const GRAIN_SIDE: i32 = 256;

@group(0) @binding(0) var<uniform> screen: Screen;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;
// The same atlas read as colour: an sRGB view on an sRGB target (decoded by
// the hardware before filtering), the plain view on any other target.
@group(1) @binding(2) var tex_colour: texture_2d<f32>;
// The build pictures, one per layer, with mips; alpha is the team area.
@group(1) @binding(3) var pictures: texture_2d_array<f32>;
@group(1) @binding(4) var samp_mip: sampler;
@group(1) @binding(5) var<storage, read> boxes: array<BoxParams>;

struct VertexIn {
    @location(0) pos: vec2<f32>,
    // In texels of the bound texture (of a picture's layer for mode 3).
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    // x: 0 = coverage (glyphs, skin), 1 = colour picture, 2 = box, 3 = build picture
    // (`Texture::mode`); y, z, w: the number of the box or the layer, lowest byte first.
    @location(3) mode: vec4<u32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) mode: u32,
    @location(3) @interpolate(flat) index: u32,
};

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    let ndc = vec2<f32>(
        in.pos.x / screen.size.x * 2.0 - 1.0,
        1.0 - in.pos.y / screen.size.y * 2.0,
    );
    out.clip = vec4<f32>(ndc, 0.0, 1.0);
    var size = vec2<f32>(textureDimensions(tex));
    if (in.mode.x == 3u) {
        size = vec2<f32>(textureDimensions(pictures));
    }
    out.uv = in.uv / size;
    var rgb = in.color.rgb;
    if (screen.srgb_target > 0.5) {
        rgb = srgb_to_linear(rgb);
    }
    out.color = vec4<f32>(rgb, in.color.a);
    out.mode = in.mode.x;
    out.index = in.mode.y | (in.mode.z << 8u) | (in.mode.w << 16u);
    return out;
}

// The signed distance from `p` to the box: negative inside.
fn box_distance(p: vec2<f32>, rect: vec4<f32>, shape: vec4<f32>) -> f32 {
    let half_size = rect.zw * 0.5;
    let q = abs(p - rect.xy - half_size) - half_size + vec2<f32>(shape.x);
    var d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - shape.x;
    if (shape.z > 0.5) {
        let from_side = select(p.x - rect.x, rect.x + rect.z - p.x, shape.z < 1.5);
        d = max(d, (shape.y - from_side - (p.y - rect.y)) * 0.70710678);
    }
    return d;
}

// `top` over `under`, both straight alpha in sRGB levels.
fn lay(under: vec4<f32>, top: vec4<f32>) -> vec4<f32> {
    let a = top.a + under.a * (1.0 - top.a);
    if (a <= 0.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>((top.rgb * top.a + under.rgb * under.a * (1.0 - top.a)) / a, a);
}

// The packed colour `c` at a strength of `k`.
fn faded(c: u32, k: f32) -> vec4<f32> {
    let v = unpack4x8unorm(c);
    return vec4<f32>(v.rgb, v.a * clamp(k, 0.0, 1.0));
}

fn part_of(a: f32, z: f32, t: f32) -> f32 {
    return clamp((t - a) / max(z - a, 0.0001), 0.0, 1.0);
}

// The vertical gradient at `t`, 0 at the top and 1 at the foot.
fn ramp(b: BoxParams, t: f32) -> vec4<f32> {
    var c = unpack4x8unorm(b.paint.x);
    c = mix(c, unpack4x8unorm(b.paint.y), part_of(b.stops.x, b.stops.y, t));
    c = mix(c, unpack4x8unorm(b.paint.z), part_of(b.stops.y, b.stops.z, t));
    return mix(c, unpack4x8unorm(b.paint.w), part_of(b.stops.z, b.stops.w, t));
}

// The soft edge of a shadow of `blur` pixels at distance `d` from its box.
fn soft(d: f32, blur: f32) -> f32 {
    return 1.0 - smoothstep(-blur, blur, d);
}

// A box at pixel `p`: its paint, edges and light, over its shadow. sRGB, straight alpha.
fn box_colour(b: BoxParams, p: vec2<f32>) -> vec4<f32> {
    let d = box_distance(p, b.rect, b.shape);
    let logical = b.shape.w;
    let from_top = p.y - b.rect.y;
    let from_foot = b.rect.y + b.rect.w - p.y;

    var out = vec4<f32>(0.0);
    if (b.shadow.x > 0.0) {
        let s = box_distance(p - vec2<f32>(0.0, b.shadow.y), b.rect, b.shape);
        out = faded(b.c_dark.y, soft(s, b.shadow.x));
    }
    if (b.shadow.z > 0.0) {
        let s = box_distance(p - vec2<f32>(0.0, logical), b.rect, b.shape);
        out = lay(out, faded(b.c_dark.z, soft(s, b.shadow.z)));
    }
    if (b.shadow.w > 0.0) {
        let s = box_distance(p - vec2<f32>(0.0, b.shadow.w), b.rect, b.shape);
        out = lay(out, faded(b.c_under.x, 0.5 - s));
    }
    let cover = clamp(0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) {
        return out;
    }

    var c = ramp(b, from_top / max(b.rect.w, 1.0));
    if (b.glow.z > 0.0) {
        let at = (p - b.rect.xy) / max(b.rect.zw, vec2<f32>(1.0));
        let g = length((at - b.glow.xy) / b.glow.zw);
        c = lay(c, faded(b.c_edge.x, 1.0 - smoothstep(0.0, 1.0, g)));
    }
    if (b.inner.w > 0.0) {
        let at = vec2<i32>(p) % vec2<i32>(GRAIN_SIDE);
        let n = textureLoad(tex, vec2<i32>(b.segment.zw) + at, 0).r - 128.0 / 255.0;
        let k = 1.0 + 2.0 * n * b.inner.w;
        c = vec4<f32>(clamp(c.rgb * k, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
    }
    let frame = b.edge.x + b.edge.y;
    if (b.inner.x > 0.0) {
        c = lay(c, faded(b.c_light.z, 1.0 - (from_top - frame) / b.inner.x));
    }
    if (b.inner.y > 0.0) {
        c = lay(c, faded(b.c_light.w, 1.0 - from_foot / b.inner.y));
    }
    if (b.inner.z > 0.0) {
        let k = clamp(1.0 + (d + b.edge.x) / b.inner.z, 0.0, 1.0);
        c = lay(c, faded(b.c_dark.x, k * k));
    }
    if (b.segment.x > 0.0) {
        let x = (p.x - b.rect.x) % b.segment.x;
        c = lay(c, faded(b.c_dark.w, x - (b.segment.x - b.segment.y) + 0.5));
    }
    if (b.edge.w > 0.0) {
        // The lip follows the top of the box, the cut corner included.
        let up = box_distance(p - vec2<f32>(0.0, b.edge.w), b.rect, b.shape);
        let k = clamp(up + frame + 0.5, 0.0, 1.0) * clamp(0.5 - d - frame, 0.0, 1.0);
        c = lay(c, faded(b.c_light.y, k));
    }
    if (b.edge.y > 0.0) {
        let upper = mix(
            unpack4x8unorm(b.c_edge.z),
            unpack4x8unorm(b.c_edge.w),
            part_of(0.0, b.edge.z, from_top),
        );
        let rim = mix(
            upper,
            unpack4x8unorm(b.c_light.x),
            part_of(b.edge.z, b.rect.w, from_top),
        );
        c = lay(c, vec4<f32>(rim.rgb, rim.a * clamp(d + frame + 0.5, 0.0, 1.0)));
    }
    if (b.edge.x > 0.0) {
        c = lay(c, faded(b.c_edge.y, d + b.edge.x + 0.5));
    }
    c.a *= cover;
    return lay(out, c);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Every view is sampled (uniform control flow), one is kept.
    let coverage = textureSample(tex, samp, in.uv);
    let colour = textureSample(tex_colour, samp, in.uv);
    let layer = select(0u, in.index, in.mode == 3u);
    // Half a mip level finer than the size asks for: a tile shows a picture at a little under half its
    // size, and the even mix of two mips is softer there than an exact filter (docs/rules/hud.md).
    let picture = textureSampleBias(pictures, samp_mip, in.uv, layer, -0.5);
    if (in.mode == 2u) {
        var c = box_colour(boxes[in.index], in.clip.xy);
        if (screen.srgb_target > 0.5) {
            // The target blends in linear light. A dark layer of alpha `a` over a colour in sRGB
            // levels is `1 - (1 - a)^2.2` there, so shadows and paint are as dark as they were drawn.
            c = vec4<f32>(srgb_to_linear(c.rgb), 1.0 - pow(1.0 - min(c.a, 1.0), 2.2));
        }
        return vec4<f32>(c.rgb, c.a * in.color.a);
    }
    if (in.mode == 3u) {
        // The team area holds the light on white paint: the player's colour goes over it.
        return vec4<f32>(picture.rgb * mix(vec3<f32>(1.0), in.color.rgb, picture.a), in.color.a);
    }
    return in.color * select(coverage, colour, in.mode == 1u);
}
