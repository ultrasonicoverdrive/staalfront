//! The effect sprites and the short light of a flash (WP11.11q1b, `docs/rules/sprite_pass.md`). Presentation only.
//!
//! One pass after the scene pass, behind the smoke's, into the resolved HDR target (`assets/shaders/sprite.wgsl`):
//! first the lights ([`FxLight`]: the scene inside a ball times 1 + L, sums under a cap), then the sprites ([`SpriteInstance`]: frames of
//! the atlas of `tools/sf_fx_gen`), far to near, in one draw call each. The atlas is premultiplied light, so fire (light,
//! little alpha) and soot (alpha, little light) share the draw. Without sprites and lights there is no pass at all.
//!
//! The caller fills a [`SpriteSheet`] (the picture and its table), which is checked before it is taken; the renderer
//! sorts, cuts at [`SPRITE_CAPACITY`] and [`LIGHT_CAPACITY`], and gives the bloom what the sprites light up.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

use sf_data::sprites::SpriteAtlas;

use crate::effects::EffectInstance;
use crate::smoke::{camera_axes, depth_terms};
use crate::texture::{BaseTexture, MipLevel, to_linear};

mod gpu;
pub(crate) use gpu::{FxGpu, SceneViews};
mod load;
pub use load::full_load;

/// The shader. [`crate::smoke::DEPTH_TOKEN`] stands for the type of the depth texture.
pub const SPRITE_SHADER: &str = include_str!("../../../assets/shaders/sprite.wgsl");

/// Sprites and lights a frame takes at most, and entries in a sheet. The buffers are made once.
pub const SPRITE_CAPACITY: usize = 2048;
pub const LIGHT_CAPACITY: usize = 64;
pub const TABLE_SIZE: usize = 16;

/// The most that all lights together add at a pixel, in times the scene. It keeps the 16-bit target far from its end
/// (65,504) and touches no look: the strongest single light of `sprites.ron` gives 6.75 at low dusk.
pub const LIGHT_CAP: f32 = 12.0;

/// The largest number a sprite or a light may hold, in any field (metres, light, frames, radians): far over what a match
/// asks for. What holds a larger one, an infinite one or NaN is left out: one such pixel would spread through the bloom.
pub const LARGEST: f32 = 10_000.0;

/// Whether every number is one, and in range (NaN is not).
fn sane(numbers: &[f32]) -> bool {
    numbers.iter().all(|v| v.abs() <= LARGEST)
}

/// Levels of the atlas on the GPU. The clear gutter round a frame (4 texels) keeps this many clean of its neighbours.
pub const MIP_LEVELS: u32 = 3;
/// The least gutter that does so.
pub const LEAST_GUTTER: u32 = 1 << (MIP_LEVELS - 1);

pub use sf_data::sprites::Turn;

/// One entry of the sheet: the numbers of the manifest's `sprite_atlas`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpriteEntry {
    pub name: String,
    /// The first frame's cell, and the cells a frame covers.
    pub cell: (u32, u32),
    pub span: (u32, u32),
    /// Frames beside each other before the next row.
    pub columns: u32,
    pub frames: u32,
    /// 0 = the frames are variants: one is shown, they are not played.
    pub frame_ms: u32,
    pub loops: bool,
    /// The size of the picture inside its gutter, metres.
    pub world_m: [f32; 2],
    /// The point of it that lies on the place of the effect, shares from the left and from the top.
    pub pivot: [f32; 2],
    pub turn: Turn,
    /// Whether sun and sky light it ([`SpriteEntry::colour`]).
    pub lit: bool,
}

impl SpriteEntry {
    /// Whether the frames are moments that are played, two of them blended.
    pub fn is_book(&self) -> bool {
        self.frame_ms > 0
    }

    /// The frame `age_s` after the start: it comes round in a loop, and stays at the last frame of the others.
    pub fn frame_at(&self, age_s: f32) -> f32 {
        if !self.is_book() {
            return 0.0;
        }
        let f = (age_s * 1000.0 / self.frame_ms as f32).max(0.0);
        if self.loops {
            f % self.frames as f32
        } else {
            f.min((self.frames - 1) as f32)
        }
    }

    /// The colour of an instance: `tint`, times `light` (sun and sky) when the entry is lit, faded on all four channels.
    pub fn colour(&self, tint: [f32; 3], fade: f32, light: [f32; 3]) -> [f32; 4] {
        let c = |k: usize| tint[k] * if self.lit { light[k] } else { 1.0 } * fade;
        [c(0), c(1), c(2), fade]
    }
}

/// The atlas and its table, as the game hands them over ([`crate::Renderer::set_sprite_sheet`]).
#[derive(Clone, Debug)]
pub struct SpriteSheet {
    pub size: (u32, u32),
    pub cell_px: u32,
    /// Clear texels inside every side of a frame.
    pub gutter: u32,
    pub entries: Vec<SpriteEntry>,
    /// RGBA8, light through the sRGB curve, premultiplied in linear light.
    pub rgba: Vec<u8>,
}

impl SpriteSheet {
    /// The picture `rgba` with the table of `atlas`, checked ([`check`](Self::check)).
    pub fn new(atlas: &SpriteAtlas, size: (u32, u32), rgba: Vec<u8>) -> Result<Self, String> {
        if atlas.size != size {
            return Err(format!(
                "sprites: the picture is {size:?}, the manifest says {:?}",
                atlas.size
            ));
        }
        let entry = |e: &sf_data::sprites::SpriteEntry| SpriteEntry {
            name: e.name.clone(),
            cell: e.cell,
            span: e.span,
            columns: e.columns,
            frames: e.frames,
            frame_ms: e.frame_ms,
            loops: e.loops,
            world_m: [e.world_mm.0 as f32 / 1000.0, e.world_mm.1 as f32 / 1000.0],
            pivot: [e.pivot_pct.0 as f32 / 100.0, e.pivot_pct.1 as f32 / 100.0],
            turn: e.turn,
            lit: e.lit,
        };
        let sheet = SpriteSheet {
            size,
            cell_px: atlas.cell_px,
            gutter: atlas.gutter,
            entries: atlas.entries.iter().map(entry).collect(),
            rgba,
        };
        sheet.check().map(|()| sheet)
    }

    /// The shipped table with its picture, read from `fx/` under `assets`.
    pub fn load(assets: &std::path::Path) -> Result<Self, String> {
        let atlas = SpriteAtlas::embedded();
        let path = assets.join("fx").join(&atlas.file);
        let png = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let p = BaseTexture::decode(&png, Some("image/png"))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Self::new(&atlas, (p.width(), p.height()), p.rgba().to_vec())
    }

    /// The index of an entry by its name.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.name == name)
    }

    /// Whether the table can be drawn from the picture; the reason when not.
    pub fn check(&self) -> Result<(), String> {
        let (w, h) = self.size;
        if w == 0 || h == 0 || self.rgba.len() as u64 != u64::from(w) * u64::from(h) * 4 {
            return Err(format!(
                "sprites: {} bytes are not a picture of {w} x {h}",
                self.rgba.len()
            ));
        }
        let px = self.cell_px;
        if px == 0 || w % px != 0 || h % px != 0 {
            return Err(format!("sprites: {w} x {h} is not whole cells of {px} px"));
        }
        if self.gutter < LEAST_GUTTER || self.gutter > px / 4 {
            return Err(format!(
                "sprites: a gutter of {} px (at least {LEAST_GUTTER}, at most a quarter of a cell)",
                self.gutter
            ));
        }
        if self.entries.is_empty() || self.entries.len() > TABLE_SIZE {
            return Err(format!(
                "sprites: {} entries, not 1 to {TABLE_SIZE}",
                self.entries.len()
            ));
        }
        let cells = (u64::from(w / px), u64::from(h / px));
        for (i, e) in self.entries.iter().enumerate() {
            let bad = |why: &str| Err(format!("sprite {i} ({}): {why}", e.name));
            if e.columns == 0 || e.frames == 0 || e.span.0 == 0 || e.span.1 == 0 {
                return bad("no columns, frames or span");
            }
            let across = u64::from(e.columns.min(e.frames)) * u64::from(e.span.0);
            let down = u64::from(e.frames.div_ceil(e.columns)) * u64::from(e.span.1);
            if u64::from(e.cell.0) + across > cells.0 || u64::from(e.cell.1) + down > cells.1 {
                return bad("its cells lie outside the picture");
            }
            if e.loops && !e.is_book() {
                return bad("it loops, but has no time a frame");
            }
            if e.is_book() && e.frames < 2 {
                return bad("a book of one frame");
            }
            if !e.world_m.iter().all(|v| v.is_finite() && *v > 0.0) {
                return bad("it has no size");
            }
            if !e.pivot.iter().all(|v| (0.0..=1.0).contains(v)) {
                return bad("its pivot lies outside the picture");
            }
        }
        Ok(())
    }

    /// The levels that go to the GPU, each averaged from the one before in linear light, all four channels alike.
    fn mips(&self) -> Result<Vec<MipLevel>, String> {
        let base = BaseTexture::from_rgba(self.size.0, self.size.1, self.rgba.clone())
            .map_err(|e| format!("sprites: {e}"))?;
        let mut all = base.mip_chain();
        all.truncate(MIP_LEVELS as usize);
        Ok(all)
    }

    /// The left, top, width and height in texels of frame `i` of `e`, gutter off.
    fn frame_rect(&self, e: &SpriteEntry, i: u32) -> [u32; 4] {
        let (px, g) = (self.cell_px, self.gutter);
        [
            (e.cell.0 + i % e.columns * e.span.0) * px + g,
            (e.cell.1 + i / e.columns * e.span.1) * px + g,
            e.span.0 * px - 2 * g,
            e.span.1 * px - 2 * g,
        ]
    }

    /// What every frame of every entry gives to the bloom; nothing for the lit ones.
    fn glows(&self) -> Vec<Vec<FrameGlow>> {
        let light: Vec<f32> = (0..=255u8).map(to_linear).collect();
        self.entries
            .iter()
            .map(|e| {
                let frames = if e.lit { 0 } else { e.frames };
                (0..frames)
                    .map(|i| FrameGlow::of(self, self.frame_rect(e, i), &light))
                    .collect()
            })
            .collect()
    }
}

/// The light of a frame, for the bloom: a round spot that holds as much of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct FrameGlow {
    /// The mean light of the picture: all of it, and only what is over the alpha (what matter could not give).
    all: Vec3,
    over: Vec3,
    /// The middle of the light, shares from the left and from the top, and the spot's side as a share of the picture's.
    at: [f32; 2],
    side: f32,
}

/// The share of its square that the bloom's round spot fills (`fs_emissive`: a smoothstep from the rim to the middle).
const SPOT_FILL: f32 = 0.2356;
/// The root of the mean square radius of that spot, as a share of its side.
const SPOT_SPREAD: f32 = 0.244;

/// Light and alpha of the same matter differ by less than this as they are stored.
const STORED: f32 = 0.01;

impl FrameGlow {
    fn of(sheet: &SpriteSheet, [x0, y0, w, h]: [u32; 4], light: &[f32]) -> FrameGlow {
        let (mut all, mut over) = (Vec3::ZERO, Vec3::ZERO);
        // The sums of the light squared, of its places and of their squares.
        let mut m = [0.0f32; 4];
        for y in 0..h {
            for x in 0..w {
                let at = ((y0 + y) * sheet.size.0 + x0 + x) as usize * 4;
                let t = &sheet.rgba[at..at + 4];
                let c = Vec3::from_array([0, 1, 2].map(|k| light[usize::from(t[k])]));
                all += c;
                over += (c - Vec3::splat(f32::from(t[3]) / 255.0 + STORED)).max(Vec3::ZERO);
                let v = c.element_sum();
                let px = (x as f32 + 0.5) / w as f32 - 0.5;
                let py = (y as f32 + 0.5) / h as f32 - 0.5;
                // The place counts what is brightest most: the head of a tracer, the root of a muzzle flash.
                let v = v * v;
                m[0] += v;
                m[1] += v * px;
                m[2] += v * py;
                m[3] += v * (px * px + py * py);
            }
        }
        if m[0] <= 0.0 {
            return FrameGlow::default();
        }
        let n = (w * h) as f32;
        let at = [m[1] / m[0], m[2] / m[0]];
        let spread = (m[3] / m[0] - at[0] * at[0] - at[1] * at[1]).max(0.0);
        FrameGlow {
            all: all / n,
            over: over / n,
            at: [at[0] + 0.5, at[1] + 0.5],
            side: (spread.sqrt() / SPOT_SPREAD).clamp(0.05, 1.0),
        }
    }
}

/// One sprite as the shader reads it: four `vec4` (64 bytes; the layout is at the top of `sprite.wgsl`). Make it with
/// [`along`](Self::along), [`upright`](Self::upright) or [`free`](Self::free).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SpriteInstance {
    /// The pivot in world metres, and the scale of the entry's size.
    pub pos_scale: [f32; 4],
    /// Along: the direction in the world, as long as the picture is stretched along it (1 = as it is). Upright: x = the lean. w = the mode (0 Along, 1 Upright, 2 Free).
    pub axis_mode: [f32; 4],
    /// Premultiplied linear colour and alpha, times the texel on all four channels: alpha 0 only adds.
    pub colour: [f32; 4],
    /// The entry, the frame (the fraction blends with the next), the angle or the mirror sign, `fade_m`.
    pub anim: [f32; 4],
}

/// The metres over which a sprite fades out before a surface, when the caller does not say.
pub const FADE_M: f32 = 0.6;

impl SpriteInstance {
    fn new(entry: usize, at: Vec3, scale: f32, axis_mode: [f32; 4], turn: f32) -> Self {
        SpriteInstance {
            pos_scale: [at.x, at.y, at.z, scale],
            axis_mode,
            colour: [1.0; 4],
            anim: [entry as f32, 0.0, turn, FADE_M],
        }
    }

    /// Along the direction `axis` of the world; `mirrored` swaps its two sides.
    pub fn along(entry: usize, at: Vec3, scale: f32, axis: Vec3, mirrored: bool) -> Self {
        let a = axis.normalize_or(Vec3::X);
        let side = if mirrored { -1.0 } else { 1.0 };
        Self::new(entry, at, scale, [a.x, a.y, a.z, 0.0], side)
    }

    /// The same (of [`along`](Self::along)), `times` as long along its direction and as thick as before: a tracer.
    pub fn stretched(mut self, times: f32) -> Self {
        for a in &mut self.axis_mode[..3] {
            *a *= times;
        }
        self
    }

    /// A puff of a cloud: flat on the screen, `turn` radians round, `wide` times as wide as its picture, and drawn from the
    /// middle `part` of the picture's height only, which costs that much less.
    pub fn puff(
        mut self,
        view_proj: Mat4,
        turn: f32,
        mirrored: bool,
        wide: f32,
        part: f32,
    ) -> Self {
        let (right, up, _) = crate::smoke::camera_axes(view_proj);
        let x = (right * turn.cos() + up * turn.sin()) * wide;
        self.axis_mode = [x.x, x.y, x.z, 0.0];
        self.anim[2] = if mirrored { -part } else { part };
        self
    }

    /// Standing up. Its top leans `lean_m` metres in the wind of the frame ([`crate::Renderer::set_wind`]).
    pub fn upright(entry: usize, at: Vec3, scale: f32, mirrored: bool, lean_m: f32) -> Self {
        let side = if mirrored { -1.0 } else { 1.0 };
        Self::new(entry, at, scale, [lean_m, 0.0, 0.0, 1.0], side)
    }

    /// Flat on the screen, turned by `angle` radians against the clock.
    pub fn free(entry: usize, at: Vec3, scale: f32, angle: f32) -> Self {
        Self::new(entry, at, scale, [0.0, 0.0, 0.0, 2.0], angle)
    }

    /// The same at a frame, or with a variant.
    pub fn frame(mut self, frame: f32) -> Self {
        self.anim[1] = frame;
        self
    }

    /// The same in a colour ([`SpriteEntry::colour`]).
    pub fn colour(mut self, colour: [f32; 4]) -> Self {
        self.colour = colour;
        self
    }

    /// The same with another soft edge, metres.
    pub fn fade_m(mut self, fade_m: f32) -> Self {
        self.anim[3] = fade_m;
        self
    }

    fn entry(&self) -> usize {
        self.anim[0] as usize
    }

    fn at(&self) -> Vec3 {
        Vec3::new(self.pos_scale[0], self.pos_scale[1], self.pos_scale[2])
    }

    /// How many pixels its card covers on a screen of `size`, seen flat: what a caller counts against its fill budget.
    pub fn fill_px(&self, entry: &SpriteEntry, view_proj: Mat4, size: (u32, u32)) -> f32 {
        let view = GlowView::new(view_proj, size);
        let w = view.depth.dot(self.at().extend(1.0));
        if w <= NEAREST {
            return 0.0;
        }
        let side = self.pos_scale[3] * view.focal_px / w;
        // `along` may be stretched.
        let long = if self.axis_mode[3] == 0.0 {
            Vec3::from_slice(&self.axis_mode[..3]).length() * self.anim[2].abs()
        } else {
            1.0
        };
        entry.world_m[0] * entry.world_m[1] * side * side * long
    }
}

/// Nothing nearer to the eye than this is counted or glows, metres.
const NEAREST: f32 = 0.05;

/// A short light: inside its ball the scene is multiplied by 1 + `light`, falling to nothing at the radius. Lights over
/// each other add up, to [`LIGHT_CAP`] at most.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct FxLight {
    /// The middle in world metres and the radius.
    pub pos_radius: [f32; 4],
    /// Linear light at the middle; w unused.
    pub light: [f32; 4],
}

impl FxLight {
    pub fn new(at: Vec3, radius_m: f32, light: [f32; 3]) -> Self {
        FxLight {
            pos_radius: [at.x, at.y, at.z, radius_m],
            light: [light[0], light[1], light[2], 0.0],
        }
    }

    /// Whether it can be drawn: numbers in range ([`LARGEST`]), a ball, and light that is not negative.
    fn usable(&self) -> bool {
        sane(&self.pos_radius)
            && sane(&self.light)
            && self.pos_radius[3] > 0.0
            && self.light[..3].iter().all(|l| *l >= 0.0)
    }

    /// What it counts for when there are too many: its brightest channel times its radius. No camera in it.
    fn strength(&self) -> f32 {
        self.light[..3].iter().copied().fold(0.0, f32::max) * self.pos_radius[3]
    }

    /// How many pixels its box covers on a screen of `size`: the same box, clipped to the screen, as `vs_light` draws. A
    /// light costs as much as it covers, and a cannon's 20 m before the eye covers three quarters of the screen: a caller
    /// must have a budget for these too ([`lights_in_budget`]).
    pub fn fill_px(&self, view_proj: Mat4, size: (u32, u32)) -> f32 {
        let (right, up, forward) = camera_axes(view_proj);
        let [x, y, z, r] = self.pos_radius;
        let at = Vec3::new(x, y, z) - crate::surface::eye_from_view_proj(view_proj);
        let w = at.dot(forward);
        if w + r <= NEAREST {
            return 0.0;
        }
        // `span` of the shader, as a share of the screen.
        let share = |c: f32, metres: f32| {
            let (near, far) = ((w - r).max(NEAREST), w + r);
            let lo = ((c - r) / near).min((c - r) / far) / metres;
            let hi = ((c + r) / near).max((c + r) / far) / metres;
            (hi.clamp(-1.0, 1.0) - lo.clamp(-1.0, 1.0)) * 0.5
        };
        share(at.dot(right), clip_metres(view_proj, 0))
            * size.0 as f32
            * share(at.dot(up), clip_metres(view_proj, 1))
            * size.1 as f32
    }
}

/// Clip units across (`row` 0) or up (1) to metres at a depth of 1.
fn clip_metres(view_proj: Mat4, row: usize) -> f32 {
    1.0 / view_proj.row(row).truncate().length().max(1e-6)
}

/// The usable ones of `lights` in the order in which they count: the strongest first, equal ones as given (a caller gives
/// the newest first). The weakest go when there are too many; the camera has no say in the order.
fn strongest_first(lights: &[FxLight], out: &mut Vec<FxLight>) {
    out.clear();
    out.extend(lights.iter().filter(|l| l.usable()));
    // By insertion: a frame has few lights, and the library's stable sort allocates.
    for i in 1..out.len() {
        let mut k = i;
        while k > 0 && out[k].strength() > out[k - 1].strength() {
            out.swap(k, k - 1);
            k -= 1;
        }
    }
}

/// The lights that fit in `screens` screens of area, strongest first: what every caller hands to
/// [`crate::Renderer::set_fx_lights`]. One light counts for the whole budget at most, so the strongest is always whole.
/// The one that no longer fits whole is dimmed to the share that does, and so none is switched on or off by a camera that
/// moves; it is drawn in full size, so the area may exceed the budget by a part of that one light.
pub fn lights_in_budget(
    lights: &[FxLight],
    view_proj: Mat4,
    size: (u32, u32),
    screens: f32,
) -> Vec<FxLight> {
    let mut out = Vec::new();
    lights_in_budget_into(lights, view_proj, size, screens, &mut out);
    out
}

/// [`lights_in_budget`] into a list that is kept from frame to frame.
pub fn lights_in_budget_into(
    lights: &[FxLight],
    view_proj: Mat4,
    size: (u32, u32),
    screens: f32,
    out: &mut Vec<FxLight>,
) {
    let budget = screens * size.0 as f32 * size.1 as f32;
    let mut left = budget;
    strongest_first(lights, out);
    out.retain_mut(|l| {
        let cost = l.fill_px(view_proj, size).min(budget);
        // Not on the screen: nothing to draw or to count.
        if cost <= 0.0 {
            return false;
        }
        let share = (left / cost).clamp(0.0, 1.0);
        left -= cost;
        for c in &mut l.light[..3] {
            *c *= share;
        }
        share > 0.0
    });
}

/// One entry of the shader's table (`Entry` in `sprite.wgsl`), 64 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct TableEntry {
    pub rect: [f32; 4],
    pub grid: [f32; 4],
    pub size: [f32; 4],
    pub play: [f32; 4],
}

impl TableEntry {
    fn of(sheet: &SpriteSheet, e: &SpriteEntry) -> TableEntry {
        let (w, h) = (sheet.size.0 as f32, sheet.size.1 as f32);
        let [x, y, rw, rh] = sheet.frame_rect(e, 0).map(|v| v as f32);
        let step = |cells: u32| (cells * sheet.cell_px) as f32;
        let flag = |on: bool| f32::from(u8::from(on));
        TableEntry {
            rect: [x / w, y / h, rw / w, rh / h],
            grid: [
                step(e.span.0) / w,
                step(e.span.1) / h,
                e.columns as f32,
                e.frames as f32,
            ],
            size: [e.world_m[0], e.world_m[1], e.pivot[0], e.pivot[1]],
            play: [flag(e.loops), flag(e.is_book()), flag(e.lit), 0.0],
        }
    }
}

/// The uniform of the pass (`FxParams` in `sprite.wgsl`), 1104 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct FxParams {
    /// The camera's axes; `right.w` and `up.w` turn clip units into metres at a depth of 1.
    pub right: [f32; 4],
    pub up: [f32; 4],
    /// `forward.w` = the lights times this.
    pub forward: [f32; 4],
    /// `eye.w` = [`LIGHT_CAP`].
    pub eye: [f32; 4],
    /// The depth terms `a`, `b` ([`depth_terms`]) and the target's size.
    pub depth: [f32; 4],
    pub table: [TableEntry; TABLE_SIZE],
}

impl FxParams {
    fn new(view_proj: Mat4, size: (u32, u32), table: &[TableEntry; TABLE_SIZE]) -> FxParams {
        let (right, up, forward) = camera_axes(view_proj);
        let (a, b) = depth_terms(view_proj);
        let eye = crate::surface::eye_from_view_proj(view_proj);
        FxParams {
            right: right.extend(clip_metres(view_proj, 0)).to_array(),
            up: up.extend(clip_metres(view_proj, 1)).to_array(),
            forward: forward.extend(0.0).to_array(),
            eye: eye.extend(LIGHT_CAP).to_array(),
            depth: [a, b, size.0 as f32, size.1 as f32],
            table: *table,
        }
    }
}

/// What the glow and the fill of a sprite need of the camera.
struct GlowView {
    right: Vec3,
    up: Vec3,
    /// Dotted with a point it gives the view depth.
    depth: Vec4,
    /// Pixels a metre at a depth of 1.
    focal_px: f32,
}

impl GlowView {
    fn new(view_proj: Mat4, size: (u32, u32)) -> GlowView {
        let (right, up, _) = camera_axes(view_proj);
        GlowView {
            right,
            up,
            depth: view_proj.row(3),
            focal_px: view_proj.row(1).truncate().length() * size.1 as f32 * 0.5,
        }
    }
}

/// What a sprite gives to the bloom: a glow of the same light where the frame is bright, or nothing.
fn glow_of(
    sprite: &SpriteInstance,
    entry: &SpriteEntry,
    glows: &[FrameGlow],
    view: &GlowView,
) -> Option<EffectInstance> {
    let last = glows.len().checked_sub(1)?;
    let frame = sprite.anim[1].max(0.0) as usize;
    let g = glows[if entry.loops {
        frame % (last + 1)
    } else {
        frame.min(last)
    }];
    let c = Vec4::from_array(sprite.colour);
    let light = if c.w > 0.0 { g.over } else { g.all } * c.truncate();
    if light.max_element() <= 0.0 {
        return None;
    }
    let scale = sprite.pos_scale[3];
    let size = [entry.world_m[0] * scale, entry.world_m[1] * scale];
    // From the pivot to the middle of the light: right and up in the picture.
    let x = (g.at[0] - entry.pivot[0]) * size[0];
    let y = (entry.pivot[1] - g.at[1]) * size[1];
    let turn = sprite.anim[2];
    let off = match sprite.axis_mode[3] as u32 {
        0 => Vec3::from_slice(&sprite.axis_mode[..3]) * x,
        // As tall as the shader makes it.
        1 => view.right * (x * turn.signum()) + Vec3::Y * (y / view.up.y.max(0.5)),
        _ => {
            let (s, c) = turn.sin_cos();
            view.right * (x * c - y * s) + view.up * (x * s + y * c)
        }
    };
    let at = sprite.at() + off;
    let w = view.depth.dot(at.extend(1.0));
    if w <= NEAREST {
        return None;
    }
    // As much light as the picture holds, in the spot.
    let light = light / (g.side * g.side * SPOT_FILL);
    Some(EffectInstance {
        position: at.to_array(),
        size_px: g.side * (size[0] * size[1]).sqrt() * view.focal_px / w,
        color: [light.x, light.y, light.z, 0.0],
    })
}

/// Sorts far to near (largest clip `w` first; equal depths keep their order) into `out`. What names an entry the sheet
/// does not have, or holds a number that is none or out of range ([`LARGEST`]), is left out.
fn sort_into(
    sprites: &[SpriteInstance],
    entries: usize,
    view_proj: Mat4,
    keys: &mut Vec<(f32, u32)>,
    out: &mut Vec<SpriteInstance>,
) {
    let row = view_proj.row(3);
    let sane = |s: &SpriteInstance| {
        sane(&s.pos_scale) && sane(&s.axis_mode) && sane(&s.colour) && sane(&s.anim)
    };
    keys.clear();
    out.clear();
    for (i, s) in sprites.iter().enumerate() {
        let w = row.dot(s.at().extend(1.0));
        if sane(s) && s.anim[0] >= 0.0 && s.entry() < entries && w.is_finite() {
            keys.push((w, i as u32));
        }
    }
    keys.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    out.extend(keys.iter().map(|k| sprites[k.1 as usize]));
}

#[cfg(test)]
mod tests;
