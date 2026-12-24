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
    // x, y, w, h. (The radar map uses this and `shape` in its own way, see `fs_main`.)
    rect: vec4<f32>,
    // Corner radius, how much stronger the light on a rivet is, unused, one
    // logical pixel.
    shape: vec4<f32>,
    // The size of the cut at each corner: top left, top right, bottom right, bottom left (0 = none).
    cuts: vec4<f32>,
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
    // The steel frame, in frame units (`wear.x` pixels each): the width of the rim (0 = no frame), the
    // side of a corner's gusset, half the width of a strap, the radius of a rivet.
    frame: vec4<f32>,
    // Where the two straps over the top and the foot, the straps over the sides and the seam lie, frame
    // units from the box's corner (0 = none).
    straps: vec4<f32>,
    // Pixels in a frame unit; how much wear shows the primer; bare metal from here to there.
    wear: vec4<f32>,
    // The shade the rim throws on the panel: reach (frame units) and strength; the strength of the
    // grime on the paint and of the rust on the steel.
    weather: vec4<f32>,
    // The colours at the four stops.
    paint: vec4<u32>,
    // Glow, outer line, inner edge at the top, inner edge at its middle.
    c_edge: vec4<u32>,
    // Inner edge at the foot, lip, light, foot.
    c_light: vec4<u32>,
    // Inner shadow, soft shadow, tight shadow, segment gap.
    c_dark: vec4<u32>,
    // The line of light under the box, where the rust on the steel begins (the bits of an f32), the rust, then unused.
    c_under: vec4<u32>,
    // The frame's paint, its steel, bare metal, primer.
    c_frame: vec4<u32>,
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
// The picture of a map that is not played (mode 6), read through `samp_mip`; its alpha is not used.
@group(1) @binding(6) var map_picture: texture_2d<f32>;
// The one upright picture of what is selected, as `pictures`.
@group(1) @binding(7) var portrait: texture_2d<f32>;

struct VertexIn {
    @location(0) pos: vec2<f32>,
    // In texels of the bound texture (of a picture's layer for mode 3, of `map_picture` for mode 6).
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    // x: 0 = coverage (glyphs, skin), 1 = colour picture, 2 = box, 3 = build picture, 4 = radar map,
    // 5 = the veil of a tile that is being built, 6 = the picture of a map that is not played, 7 = the portrait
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
    } else if (in.mode.x == 7u) {
        size = vec2<f32>(textureDimensions(portrait));
    } else if (in.mode.x == 6u) {
        size = vec2<f32>(textureDimensions(map_picture));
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
fn box_distance(p: vec2<f32>, rect: vec4<f32>, shape: vec4<f32>, cuts: vec4<f32>) -> f32 {
    let half_size = rect.zw * 0.5;
    let q = abs(p - rect.xy - half_size) - half_size + vec2<f32>(shape.x);
    var d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - shape.x;
    if (any(cuts > vec4<f32>(0.0))) {
        let a = p - rect.xy;
        let z = rect.xy + rect.zw - p;
        let over = cuts - vec4<f32>(a.x + a.y, z.x + a.y, z.x + z.y, a.x + z.y);
        let c = select(vec4<f32>(-1.0e6), over * 0.70710678, cuts > vec4<f32>(0.0));
        d = max(d, max(max(c.x, c.y), max(c.z, c.w)));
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

// The steel of a frame at `at` (frame units from the box's corner): how high it stands, whether it is
// a strap or a gusset bolted over the rim, how far the nearest rivet is, how far the box's edge.
fn frame_shape(b: BoxParams, at: vec2<f32>) -> vec4<f32> {
    let size = b.rect.zw / b.wear.x;
    let t = -box_distance(b.rect.xy + at * b.wear.x, b.rect, b.shape, b.cuts) / b.wear.x;
    let width = b.frame.x;
    let middle = width * 0.5;
    let fold = min(at, size - at);
    let right = at.x * 2.0 > size.x;
    let foot = at.y * 2.0 > size.y;
    let upper = select(b.cuts.x, b.cuts.y, right);
    let lower = select(b.cuts.w, b.cuts.z, right);
    let cut = select(upper, lower, foot) / b.wear.x;
    var rivet = 99.0;
    if (b.frame.w > 0.0) {
        rivet = length(fold - vec2<f32>(middle + cut * 0.5));
    }
    var strap = clamp(b.frame.y - max(fold.x, fold.y) + 0.5, 0.0, 1.0)
        * clamp(width + 1.3 - t, 0.0, 1.0);
    let on = clamp(width + 2.0 - t, 0.0, 1.0);
    for (var i = 0; i < 2; i++) {
        let x = b.straps[i];
        if (x > 0.0) {
            strap = max(strap, clamp(b.frame.z - abs(at.x - x) + 0.5, 0.0, 1.0) * on);
            rivet = min(rivet, length(vec2<f32>(at.x - x, fold.y - middle)));
        }
    }
    if (b.straps.z > 0.0) {
        strap = max(strap, clamp(b.frame.z - abs(at.y - b.straps.z) + 0.5, 0.0, 1.0) * on);
        rivet = min(rivet, length(vec2<f32>(fold.x - middle, at.y - b.straps.z)));
    }
    let up = smoothstep(0.6, 2.4, t) * 2.0;
    let down = smoothstep(width - 2.6, width - 0.8, t) * 2.6;
    let dome = sqrt(max(b.frame.w * b.frame.w - rivet * rivet, 0.0));
    return vec4<f32>(up - down + strap * 1.3 + dome, strap, rivet, t);
}

// Where the light of a frame comes from: the upper left, as the light on the build pictures does; half
// way between it and the eye; how flat the steel lies. Engine constants: they are the shape of the
// light, what it falls on is `hud_material.ron`.
const FRAME_LIGHT: vec3<f32> = vec3<f32>(-0.4043, -0.6931, 0.5968);
const FRAME_GLINT: vec3<f32> = vec3<f32>(-0.2262, -0.3878, 0.8935);
const FRAME_FLAT: f32 = 1.25;

// The frame at pixel `p`, `d` from the box's edge: side paint and bolted steel with chamfers, rivets,
// chips, primer, grime, rust and scratches. Alpha is where it covers the panel.
fn frame_colour(b: BoxParams, p: vec2<f32>) -> vec4<f32> {
    let unit = b.wear.x;
    let at = (p - b.rect.xy) / unit;
    let here = frame_shape(b, at);
    let t = here.w;
    let width = b.frame.x;
    let radius = b.frame.w;
    let rivet = here.z;
    let cover = max(
        max(clamp((width - t) * unit + 0.5, 0.0, 1.0), here.y),
        clamp((radius + 0.9 - rivet) * unit + 0.5, 0.0, 1.0) * step(0.1, radius),
    );
    if (cover <= 0.0) {
        return vec4<f32>(0.0);
    }
    // The wear tile lies still on the screen and grows with the frame.
    let side = f32(GRAIN_SIDE);
    let where_ = b.segment.zw + 0.5 + fract(p / unit / side) * (side - 1.0);
    let tile = textureSampleLevel(tex, samp, where_ / vec2<f32>(textureDimensions(tex)), 0.0);
    let noise = (tile.g * 255.0 - 128.0) / 40.0;
    let cloud = (tile.a * 255.0 - 128.0) / 40.0;
    let fine = (tile.r * 255.0 - 128.0) / 5.0;

    let step_ = 0.5;
    let near = frame_shape(b, at - vec2<f32>(step_ * 0.5)).x;
    let hx = frame_shape(b, at + vec2<f32>(step_ * 0.5, -step_ * 0.5)).x;
    let hy = frame_shape(b, at + vec2<f32>(-step_ * 0.5, step_ * 0.5)).x;
    let rough = (noise * 0.05 + fine * 0.03) * 0.5;
    let n = normalize(vec3<f32>((near - hx) / step_ + rough, (near - hy) / step_ + rough, FRAME_FLAT));
    let lit = clamp(dot(n, FRAME_LIGHT), 0.0, 1.0);
    let glint = pow(clamp(dot(n, FRAME_GLINT), 0.0, 1.0), 26.0);

    // Paint goes first where hands and boots come: the outer edge, the inner edge, round a rivet.
    let edge = exp(-max(t - 0.6, 0.0) / 1.7) * 1.25
        + exp(-abs(t - (width - 2.4))) * 0.55
        + exp(-max(rivet - radius, 0.0) / 1.2) * 0.7;
    let worn = noise * 0.62 + edge;
    let bolted = max(step(0.5, here.y), step(rivet, radius + 0.2));
    let primer = smoothstep(b.wear.y, b.wear.z, worn) * (1.0 - bolted) * 0.62;
    let chip = smoothstep(b.wear.z, b.wear.w, worn) * 0.8;

    let steel = unpack4x8unorm(b.c_frame.y).rgb * (1.0 + cloud * 0.08 + fine * 0.05);
    var c = unpack4x8unorm(b.c_frame.x).rgb * (1.0 + cloud * 0.10 + fine * 0.04);
    c *= 1.0 - smoothstep(0.6, 2.2, cloud * 0.5 - noise) * b.weather.z;
    c = mix(c, steel, bolted);
    c = mix(c, steel * 1.12, step(rivet, radius + 0.2));
    c = mix(c, unpack4x8unorm(b.c_frame.w).rgb, primer);
    c = mix(c, unpack4x8unorm(b.c_frame.z).rgb, chip);
    let rusty = bitcast<f32>(b.c_under.y);
    let rust = smoothstep(rusty, rusty + 1.15, noise + cloud * 0.4) * here.y * b.weather.w;
    c = mix(c, unpack4x8unorm(b.c_under.z).rgb, rust);
    c += tile.b * 0.16;
    let shine = mix(1.0, b.shape.y, step(rivet, radius + 0.2));
    c = c * (0.38 + 0.94 * lit * shine) + glint * (0.18 + 0.27 * chip) * shine;
    let ring = (rivet - radius - 0.7) / 0.75;
    c *= 1.0 - 0.6 * exp(-ring * ring);
    if (b.straps.w > 0.0) {
        let q = at.x - b.straps.w;
        c *= 1.0 - 0.72 * exp(-q * q / 0.36);
        c += exp(-(q - 1.1) * (q - 1.1) / 0.25) * 0.10;
    }
    c *= 1.10 - 0.34 * clamp(at.y * unit / b.rect.w, 0.0, 1.0);
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), cover);
}

// A box at pixel `p`: its paint, edges and light, over its shadow. sRGB, straight alpha.
fn box_colour(b: BoxParams, p: vec2<f32>) -> vec4<f32> {
    let d = box_distance(p, b.rect, b.shape, b.cuts);
    let logical = b.shape.w;
    let from_top = p.y - b.rect.y;
    let from_foot = b.rect.y + b.rect.w - p.y;

    var out = vec4<f32>(0.0);
    if (b.shadow.x > 0.0) {
        let s = box_distance(p - vec2<f32>(0.0, b.shadow.y), b.rect, b.shape, b.cuts);
        out = faded(b.c_dark.y, soft(s, b.shadow.x));
    }
    if (b.shadow.z > 0.0) {
        let s = box_distance(p - vec2<f32>(0.0, logical), b.rect, b.shape, b.cuts);
        out = lay(out, faded(b.c_dark.z, soft(s, b.shadow.z)));
    }
    if (b.shadow.w > 0.0) {
        let s = box_distance(p - vec2<f32>(0.0, b.shadow.w), b.rect, b.shape, b.cuts);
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
    let band = b.frame.x * b.wear.x;
    let frame = b.edge.x + b.edge.y + band;
    if (b.inner.x > 0.0) {
        c = lay(c, faded(b.c_light.z, 1.0 - (from_top - frame) / b.inner.x));
    }
    if (b.inner.y > 0.0) {
        c = lay(c, faded(b.c_light.w, 1.0 - (from_foot - band) / b.inner.y));
    }
    if (b.inner.z > 0.0) {
        let k = clamp(1.0 + (d + b.edge.x + band) / b.inner.z, 0.0, 1.0);
        c = lay(c, faded(b.c_dark.x, k * k));
    }
    if (b.segment.x != 0.0) {
        // Along the box, or with a pitch under 0 up from its foot.
        let pitch = abs(b.segment.x);
        let x = select(from_foot, p.x - b.rect.x, b.segment.x > 0.0) % pitch;
        c = lay(c, faded(b.c_dark.w, x - (pitch - b.segment.y) + 0.5));
    }
    if (b.edge.w > 0.0) {
        // The lip follows the top of the box, the cut corner included.
        let up = box_distance(p - vec2<f32>(0.0, b.edge.w), b.rect, b.shape, b.cuts);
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
    if (band > 0.0) {
        // Under the rim: its shade on the panel, deepest at the top, and a line of light at the foot.
        let inside = (-d - band) / b.wear.x;
        let low = step(b.rect.w * 0.5, from_top);
        if (inside < 5.0 * b.weather.x) {
            let k = exp(-max(inside, 0.0) / b.weather.x) * (1.0 - 0.45 * low) * b.weather.y;
            let foot = (inside - 0.9) / 0.55;
            c = vec4<f32>(c.rgb * (1.0 - k) + 0.10 * low * exp(-foot * foot), c.a);
        }
        if (inside < 4.0) {
            c = lay(c, frame_colour(b, p));
        }
    }
    if (b.edge.x > 0.0) {
        c = lay(c, faded(b.c_edge.y, d + b.edge.x + 0.5));
    }
    c.a *= cover;
    return lay(out, c);
}

// The mip level at which a texel of a picture of `size` is as large as a pixel, from how far `uv` goes over one
// pixel to the right and one down: what the hardware takes by itself where every pixel samples.
fn mip_of(size: vec2<u32>, right: vec2<f32>, down: vec2<f32>) -> f32 {
    let a = right * vec2<f32>(size);
    let b = down * vec2<f32>(size);
    return 0.5 * log2(max(max(dot(a, a), dot(b, b)), 1.0e-12));
}

// Half a mip level finer than the size asks for: a tile shows a picture at a little under half its size, and the
// even mix of two mips is softer there than an exact filter (docs/rules/hud.md).
const FINER: f32 = -0.5;

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Each mode samples its own texture inside its branch, so a letter or a plate does not pay for the pictures. There
    // the level must be given: derivatives are taken here, where every pixel comes. The atlas has one level.
    let right = dpdx(in.uv);
    let down = dpdy(in.uv);
    if (in.mode == 6u) {
        let level = mip_of(textureDimensions(map_picture), right, down);
        return vec4<f32>(textureSampleLevel(map_picture, samp_mip, in.uv, level).rgb, in.color.a);
    }
    if (in.mode == 4u) {
        // The radar map with its beam. Of the box: `shape` = the reach in pixels, where the beam stands (a
        // turn from north, clockwise), how far the light trails behind it, how much of it is left where the
        // map was never seen (there the picture's alpha is 0).
        let b = boxes[in.index];
        // Never exactly the middle: there the angle is not defined.
        let p = in.clip.xy - b.rect.xy - b.rect.zw * 0.5 + vec2<f32>(1.0e-3, 0.0);
        let r = length(p);
        let behind = fract(b.shape.y - atan2(p.x, -p.y) / 6.2831853);
        let k = max(1.0 - behind / max(b.shape.z, 1.0e-4), 0.0);
        // The beam itself, a pixel wide on both sides of the angle.
        let off = min(behind, 1.0 - behind) * 6.2831853 * r;
        let light = max(k * k, 1.6 * clamp(1.1 - off, 0.0, 1.0)) * clamp(b.shape.x - r, 0.0, 1.0);
        let colour = textureSampleLevel(tex_colour, samp, in.uv, 0.0);
        let a = min(in.color.a * light * mix(b.shape.w, 1.0, colour.a), 1.0);
        // Light on glass: it never darkens.
        return vec4<f32>(colour.rgb + in.color.rgb * a * (1.0 - colour.rgb), 1.0);
    }
    if (in.mode == 5u) {
        // The veil over what is still to be built. Of the box: `shape` = how far the hand has turned (from
        // the top, clockwise, 0 to 1) and how far its light reaches back over what is done; `c_edge.x` that light.
        let b = boxes[in.index];
        let p = in.clip.xy - b.rect.xy - b.rect.zw * 0.5 + vec2<f32>(1.0e-3, 0.0);
        let turn = fract(atan2(p.x, -p.y) / 6.2831853);
        let off = (turn - b.shape.x) * 6.2831853 * length(p);
        let veil = in.color.a * select(1.0, clamp(off + 0.5, 0.0, 1.0), b.shape.x > 0.0);
        let c = unpack4x8unorm(b.c_edge.x);
        // A glow that fades behind the edge: none at the middle and at the top, where it would end in a line.
        let wide = max(b.shape.y, 1.0);
        let back = clamp(1.0 + min(off, 0.0) / wide, 0.0, 1.0);
        let from_top = clamp(turn * 6.2831853 * length(p) / wide, 0.0, 1.0);
        let k = c.a * back * back * from_top * clamp(length(p) / (2.0 * wide), 0.0, 1.0) * (1.0 - clamp(off + 0.5, 0.0, 1.0));
        var hand = c.rgb;
        var a = vec2<f32>(veil, k);
        if (screen.srgb_target > 0.5) {
            hand = srgb_to_linear(hand);
            // As for a box: as dark as it would be in sRGB levels.
            a.x = 1.0 - pow(1.0 - veil, 2.2);
        }
        return lay(vec4<f32>(in.color.rgb, a.x), vec4<f32>(hand, a.y));
    }
    if (in.mode == 2u) {
        var c = box_colour(boxes[in.index], in.clip.xy);
        if (screen.srgb_target > 0.5) {
            // The target blends in linear light. A dark layer of alpha `a` over a colour in sRGB
            // levels is `1 - (1 - a)^2.2` there, so shadows and paint are as dark as they were drawn.
            c = vec4<f32>(srgb_to_linear(c.rgb), 1.0 - pow(1.0 - min(c.a, 1.0), 2.2));
        }
        return vec4<f32>(c.rgb, c.a * in.color.a);
    }
    if (in.mode == 3u || in.mode == 7u) {
        // The team area holds the light on white paint: the player's colour goes over it.
        var p: vec4<f32>;
        if (in.mode == 7u) {
            let level = mip_of(textureDimensions(portrait), right, down) + FINER;
            p = textureSampleLevel(portrait, samp_mip, in.uv, level);
        } else {
            let level = mip_of(textureDimensions(pictures), right, down) + FINER;
            p = textureSampleLevel(pictures, samp_mip, in.uv, in.index, level);
        }
        return vec4<f32>(p.rgb * mix(vec3<f32>(1.0), in.color.rgb, p.a), in.color.a);
    }
    if (in.mode == 1u) {
        return in.color * textureSampleLevel(tex_colour, samp, in.uv, 0.0);
    }
    return in.color * textureSampleLevel(tex, samp, in.uv, 0.0);
}
