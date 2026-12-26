// The effect sprites and the short light of a flash (WP11.11q1b, docs/rules/sprite_pass.md): one pass after the scene
// pass, into the resolved HDR target, so it can read the scene's depth. First the light quads, then the sprites.
//
// * A light (`vs_light`, `fs_light`): a box on the screen round a ball in the world. The scene's depth gives the place a
//   pixel shows; inside the ball the scene is multiplied by 1 + L (blend Dst, One). It lights ground and models alike. Lights
//   over each other add up, whatever their number: 1 + L1 + L2, up to a cap (`fs_light`).
// * A sprite (`vs_sprite`, `fs_sprite`): a frame of the atlas on a card that lies along a direction of the world
//   (barrel, velocity), stands up, or is turned any way. The atlas is premultiplied light: colour times the instance's
//   colour, on all four channels, blended One, OneMinusSrcAlpha. A book blends two frames. A card fades out over
//   `fade_m` before the surface behind it and is hidden behind it. Hazed at its pivot.
//
// The depth texture is multisampled when the scene is: `DEPTH_TEXTURE_TYPE` is replaced by `texture_depth_2d` or
// `texture_depth_multisampled_2d`, and sample 0 is read in both cases.
//
// A sprite is four vec4 (keep in step with `sf_render::sprite::SpriteInstance`):
//   pos_scale  the pivot in world metres, the scale of the entry's size,
//   axis_mode  Along: the direction in the world, longer than 1 = the picture stretched along it; Upright: x = metres the top leans with a full wind; w = the mode,
//   colour     premultiplied linear colour and alpha, times the texel,
//   anim       the entry, the frame as a float, the angle (Free) or a sign (mirrored below 0), fade_m.
// A light is two vec4 of the uniform `lights`: the middle in the world and the radius, then the light (linear).

// A copy of the scene's `Globals` (scene.wgsl, terrain.wgsl, decal.wgsl); keep them in step (a test checks it).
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

// Keep in step with `sf_render::sprite::TableEntry`.
struct Entry {
    // The first frame's picture in the atlas: left, top, width, height (uv).
    rect: vec4<f32>,
    // From one frame to the next: right, down (uv), the columns, the frames.
    grid: vec4<f32>,
    // Width and height in metres, the pivot from the left and from the top (shares).
    size: vec4<f32>,
    // 1 = a looping book, 1 = a book (two frames are blended), 1 = lit, 0.
    play: vec4<f32>,
};

// Keep in step with `sf_render::sprite::FxParams`.
struct FxParams {
    // The camera's axes in the world. right.w, up.w: clip units to metres at depth 1, across and up.
    right: vec4<f32>,
    up: vec4<f32>,
    // forward.w: the lights times this.
    forward: vec4<f32>,
    // eye.w: the most that all lights together add at a pixel, in times the scene.
    eye: vec4<f32>,
    // x, y: the depth buffer's terms (view depth = y / (z - x)), z, w: the target's size in pixels.
    depth: vec4<f32>,
    table: array<Entry, 16>,
};

// Keep in step with `sf_render::sprite::FxLight`.
struct Light {
    pos_radius: vec4<f32>,
    light: vec4<f32>,
};

// Keep in step with `sf_render::haze::HazeParams` and composite.wgsl.
struct HazeParams {
    inv_view_proj: mat4x4<f32>,
    // The eye in the world and the focus distance in metres.
    eye: vec4<f32>,
    // The layers: start, reach, max (focus distances), 0.
    near: vec4<f32>,
    far: vec4<f32>,
    // Height falloff (m), height share, sun glow amount, sun glow power.
    height: vec4<f32>,
    // The haze colour (linear) and the share of it a pixel with nothing drawn takes.
    colour: vec4<f32>,
    // The sun side's colour and 1 when the haze is on this frame.
    sun_tint: vec4<f32>,
    // The horizontal unit vector towards the sun (x, z).
    sun: vec4<f32>,
    // 1 when the fog map is read, 1 / (cell metres * width), 1 / (cell metres * height).
    fog: vec4<f32>,
    // The screen's size in pixels.
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

@group(1) @binding(0) var<uniform> fx: FxParams;
@group(1) @binding(1) var atlas: texture_2d<f32>;
@group(1) @binding(2) var atlas_sampler: sampler;
@group(1) @binding(3) var<uniform> lights: array<Light, 64>;

@group(2) @binding(0) var scene_depth: DEPTH_TEXTURE_TYPE;
@group(2) @binding(1) var<uniform> haze: HazeParams;
@group(2) @binding(2) var fog_map: texture_2d<f32>;
@group(2) @binding(3) var fog_sampler: sampler;

const ALONG: f32 = 0.0;
const UPRIGHT: f32 = 1.0;
// How much lighter the edge of a lit sprite is towards the sun.
const SIDE_LIGHT: f32 = 0.7;

// The haze between the eye and `world` (before the explored factor): the same function as composite.wgsl and
// `sf_render::haze::amount`.
fn haze_amount(world: vec3<f32>) -> f32 {
    let u = distance(world, haze.eye.xyz) / haze.eye.w;
    let near = haze.near.z * (1.0 - exp(-max(u - haze.near.x, 0.0) / haze.near.y));
    let far = haze.far.z * (1.0 - exp(-max(u - haze.far.x, 0.0) / haze.far.y));
    let along = 1.0 - (1.0 - near) * (1.0 - far);
    let low = (1.0 - haze.height.y) + haze.height.y * exp(-max(world.y, 0.0) / haze.height.x);
    return along * low;
}

// How explored the cell under `world` is: the terrain shader's smoothstep of the red channel, 1 without a fog map.
fn fog_explored(world: vec3<f32>) -> f32 {
    if (haze.fog.x < 0.5) {
        return 1.0;
    }
    let seen = textureSampleLevel(fog_map, fog_sampler, world.xz * haze.fog.yz, 0.0).r;
    return smoothstep(0.0, 1.0, seen);
}

// The colour of the haze at `world`, seen from the eye, with `amount` of haze there: the sun side's tint
// where the horizontal view direction and the sun agree.
fn haze_colour(world: vec3<f32>, amount: f32) -> vec3<f32> {
    let to = world.xz - haze.eye.xz;
    let len = length(to);
    var toward = 0.0;
    if (len > 1e-6) {
        toward = max(dot(to / len, haze.sun.xy), 0.0);
    }
    let g = clamp(haze.height.z * pow(toward, haze.height.w) * min(amount, 1.0), 0.0, 1.0);
    return mix(haze.colour.rgb, haze.sun_tint.rgb, g);
}

// The view depth of what the scene shows at the pixel `at`.
fn scene_w(at: vec2<f32>) -> f32 {
    return fx.depth.y / (textureLoad(scene_depth, vec2<i32>(at), 0) - fx.depth.x);
}

fn corner_of(vertex: u32) -> vec2<f32> {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    return corners[vertex];
}

struct SpriteIn {
    @builtin(vertex_index) vertex: u32,
    @location(0) pos_scale: vec4<f32>,
    @location(1) axis_mode: vec4<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) anim: vec4<f32>,
};

struct SpriteOut {
    @builtin(position) clip: vec4<f32>,
    // The place in the first frame's picture (uv of the atlas).
    @location(0) uv: vec2<f32>,
    // The view depth of the card here, and 1 / fade_m.
    @location(1) view_w: f32,
    @location(2) @interpolate(flat) soft: f32,
    // From the first frame to the two that are shown (uv), and the share of the second.
    @location(3) @interpolate(flat) frames: vec4<f32>,
    @location(4) @interpolate(flat) blend: f32,
    @location(5) @interpolate(flat) colour: vec4<f32>,
    // The haze at the pivot: its colour and how much.
    @location(6) @interpolate(flat) hazed: vec4<f32>,
    // How much more or less light falls on this side of it (1 = the middle).
    @location(7) shade: f32,
};

// From the first frame to frame `i` of `e`, in uv.
fn frame_offset(e: Entry, i: f32) -> vec2<f32> {
    let row = floor(i / e.grid.z);
    return vec2<f32>(i - row * e.grid.z, row) * e.grid.xy;
}

@vertex
fn vs_sprite(in: SpriteIn) -> SpriteOut {
    var out: SpriteOut;
    let e = fx.table[u32(in.anim.x)];
    var share = corner_of(in.vertex);
    if (in.axis_mode.w == ALONG) {
        // Only the middle part of the picture's height, when the rest of it is empty (`SpriteInstance::puff`).
        share.y = 0.5 + (share.y - 0.5) * abs(in.anim.z);
    }
    let pivot = in.pos_scale.xyz;
    let size = e.size.xy * in.pos_scale.w;
    // From the pivot, metres in the picture: right and up.
    var at = vec2<f32>(share.x - e.size.z, e.size.w - share.y) * size;
    // The same from the middle of the picture, -1 to 1.
    var side = vec2<f32>(share.x * 2.0 - 1.0, 1.0 - share.y * 2.0);
    var x = fx.right.xyz;
    var y = fx.up.xyz;
    var lean = vec3<f32>(0.0);
    if (in.axis_mode.w == ALONG) {
        x = in.axis_mode.xyz;
        // Straight at or from the eye there is no way across: any will do.
        let to = pivot - fx.eye.xyz;
        let across = cross(to, x);
        let l = length(across);
        y = select(fx.up.xyz, across / max(l, 1e-6), l > 1e-3 * length(to));
        // Up in the picture is up on the screen, or down when mirrored.
        y = y * select(-1.0, 1.0, (dot(y, fx.up.xyz) >= 0.0) == (in.anim.z >= 0.0));
    } else if (in.axis_mode.w == UPRIGHT) {
        x = x * select(-1.0, 1.0, in.anim.z >= 0.0);
        // It stands in the world, so nothing at its height is before or behind it by mistake, and it is as much taller as
        // the camera looks down on it: smoke is as thick seen from above, not a flat streak.
        y = vec3<f32>(0.0, 1.0 / max(fx.up.y, 0.5), 0.0);
        // The wind of the frame bends what stands over the pivot; it dies out where the leaves stop moving.
        let gust = 0.75 + 0.25 * sin(globals.wind2.y);
        let push = in.axis_mode.x * gust * min(globals.wind.z * 20.0, 1.0) * max(at.y / size.y, 0.0);
        lean = vec3<f32>(globals.wind.x, 0.0, globals.wind.y) * push;
    } else {
        let c = cos(in.anim.z);
        let s = sin(in.anim.z);
        at = vec2<f32>(at.x * c - at.y * s, at.x * s + at.y * c);
        side = vec2<f32>(side.x * c - side.y * s, side.x * s + side.y * c);
    }
    let world = pivot + x * at.x + y * at.y + lean;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.view_w = out.clip.w;
    out.soft = 1.0 / max(in.anim.w, 0.001);
    out.uv = e.rect.xy + share * e.rect.zw;
    let frame = clamp(in.anim.y, 0.0, e.grid.w);
    var first = floor(frame);
    var second = first + 1.0;
    if (e.play.x > 0.5) {
        first = first - floor(first / e.grid.w) * e.grid.w;
        second = first + 1.0 - select(0.0, e.grid.w, first + 1.0 >= e.grid.w);
    } else {
        first = min(first, e.grid.w - 1.0);
        second = min(second, e.grid.w - 1.0);
    }
    out.frames = vec4<f32>(frame_offset(e, first), frame_offset(e, second));
    out.blend = (frame - floor(frame)) * e.play.y;
    out.colour = in.colour;
    // The side of a cloud that looks at the sun is lighter, the other darker: it reads as a body, not as a smear.
    out.shade = 1.0 + e.play.z * SIDE_LIGHT * dot(x * side.x + normalize(y) * side.y, globals.light_dir.xyz);
    out.hazed = vec4<f32>(0.0);
    if (haze.sun_tint.w > 0.5) {
        let amount = haze_amount(pivot) * fog_explored(pivot);
        out.hazed = vec4<f32>(haze_colour(pivot, amount), amount);
    }
    return out;
}

@fragment
fn fs_sprite(in: SpriteOut) -> @location(0) vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let gap = clamp((scene_w(in.clip.xy) - in.view_w) * in.soft, 0.0, 1.0);
    if (gap <= 0.0) {
        discard;
    }
    var tex = textureSampleGrad(atlas, atlas_sampler, in.uv + in.frames.xy, dx, dy);
    if (in.blend > 0.0) {
        tex = mix(tex, textureSampleGrad(atlas, atlas_sampler, in.uv + in.frames.zw, dx, dy), in.blend);
    }
    var c = tex * in.colour * vec4<f32>(vec3<f32>(max(in.shade, 0.0)), 1.0) * (gap * gap * (3.0 - 2.0 * gap));
    // A thick cloud (cover over 1) hides all that is behind it and no more.
    c = c / max(c.a, 1.0);
    // The haze hides the light of the sprite and gives its own where the sprite hides what is behind it.
    return vec4<f32>(mix(c.rgb, in.hazed.rgb * c.a, in.hazed.a), c.a);
}

struct LightOut {
    @builtin(position) clip: vec4<f32>,
    // The way from the eye, one metre deep.
    @location(0) @interpolate(linear) ray: vec3<f32>,
    @location(1) @interpolate(flat) which: u32,
};

// The lowest and the highest place on the screen (clip units) of a ball `c` metres aside, `w` deep: the box is that of
// the cube round it. Keep in step with `sf_render::sprite::FxLight::fill_px`.
fn span(c: f32, w: f32, r: f32, metres: f32) -> vec2<f32> {
    let near = max(w - r, 0.05);
    let far = w + r;
    let lo = min((c - r) / near, (c - r) / far);
    let hi = max((c + r) / near, (c + r) / far);
    return clamp(vec2<f32>(lo, hi) / metres, vec2<f32>(-1.0), vec2<f32>(1.0));
}

@vertex
fn vs_light(@builtin(vertex_index) vertex: u32, @builtin(instance_index) which: u32) -> LightOut {
    var out: LightOut;
    let ball = lights[which].pos_radius;
    let at = ball.xyz - fx.eye.xyz;
    let r = ball.w;
    let w = dot(at, fx.forward.xyz);
    out.which = which;
    let across = span(dot(at, fx.right.xyz), w, r, fx.right.w);
    let up = span(dot(at, fx.up.xyz), w, r, fx.up.w);
    let share = corner_of(vertex);
    let p = vec2<f32>(mix(across.x, across.y, share.x), mix(up.x, up.y, share.y));
    // Behind the eye: outside the clip volume.
    out.clip = vec4<f32>(p, select(0.5, 2.0, w + r <= 0.05), 1.0);
    out.ray = fx.forward.xyz + fx.right.xyz * (p.x * fx.right.w) + fx.up.xyz * (p.y * fx.up.w);
    return out;
}

// What light `i` adds at `place` (metres from the eye), in times the scene.
fn light_of(i: u32, place: vec3<f32>) -> vec3<f32> {
    let ball = lights[i].pos_radius;
    let to = place - (ball.xyz - fx.eye.xyz);
    // Strong at the flash and thin long before the edge, so lights beside each other stay apart and no rim is seen.
    let far = dot(to, to) / (ball.w * ball.w);
    let near = max(1.0 - far, 0.0);
    return lights[i].light.rgb * (fx.forward.w * (near * near / (1.0 + 6.0 * far)));
}

// The sum of lights under the cap, its colour kept. A sum under it is not touched.
fn capped(sum: vec3<f32>) -> vec3<f32> {
    let top = max(sum.r, max(sum.g, sum.b));
    return sum * min(1.0, fx.eye.w / max(top, 1e-6));
}

// Each quad multiplies the picture, so one after the other would give (1 + L1)(1 + L2). A light therefore takes what the
// lights before it have made of this pixel (1 + `had`) and brings it to what it must be with this one (1 + `has`):
// together exactly 1 + the capped sum, and the first or only light gives 1 + L. No target or pass of its own is needed.
@fragment
fn fs_light(in: LightOut) -> @location(0) vec4<f32> {
    let place = in.ray * scene_w(in.clip.xy);
    let own = light_of(in.which, place);
    if (max(own.r, max(own.g, own.b)) <= 0.0) {
        return vec4<f32>(0.0);
    }
    var before = vec3<f32>(0.0);
    for (var i = 0u; i < in.which; i++) {
        before += light_of(i, place);
    }
    let had = capped(before);
    let has = capped(before + own);
    return vec4<f32>((has - had) / (1.0 + had), 0.0);
}
