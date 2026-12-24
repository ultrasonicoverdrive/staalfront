//! The boxes of the HUD (WP11.17m-1): plates, wells, tiles, buttons and bars, each **one quad** whose
//! paint the shader works out from a distance field (`ui.wgsl`, mode 2): a dark outer line, a lit
//! inner edge, a vertical gradient, light from above, a dark foot, the grain of rolled steel and a
//! soft shadow under it. A box is sharp at any scale and needs no texture but the grain tile.
//!
//! [`BoxLook`] is what a data file says (logical pixels, sRGB colours; the game's are in
//! `assets/config/hud_material.ron`); [`BoxParams`] is that look on one rectangle at one scale, as the
//! shader reads it. Everything a look does not name is off.

use bytemuck::{Pod, Zeroable};
use serde::Deserialize;

use crate::color::Color;
use crate::layout::Rect;

/// Side of the grain tile in texels. An engine constant shared with `ui.wgsl` (pinned by a test).
pub const GRAIN_SIDE: u32 = 256;

/// The corners of a box that are cut off along a diagonal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cut {
    #[default]
    None,
    TopRight,
    BottomLeft,
    /// Top left and bottom right.
    Diagonal,
    /// Both upper corners: a part mounted on top of a block.
    Top,
    /// Both lower corners: a plate that hangs from the window's edge.
    Bottom,
}

impl Cut {
    /// Which corners are cut: top left, top right, bottom right, bottom left.
    pub const fn corners(self) -> [bool; 4] {
        match self {
            Cut::None => [false; 4],
            Cut::TopRight => [false, true, false, false],
            Cut::BottomLeft => [false, false, false, true],
            Cut::Diagonal => [true, false, true, false],
            Cut::Top => [true, true, false, false],
            Cut::Bottom => [false, false, true, true],
        }
    }
}

/// The steel frame round a plate (WP11.17m-2): a painted rim, gussets over its corners, straps over
/// its sides, rivets, and the wear on them. A width of 0 is no frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Frame {
    pub width_px: u16,
    /// The side of the steel plate over a corner, and the width of a strap.
    pub gusset_px: u16,
    pub strap_px: u16,
    /// Radius of a rivet, tenths of a pixel (0 = no rivets).
    pub rivet_tenths: u16,
    /// How much stronger the light on a rivet is than on the rest of the frame, percent.
    pub rivet_light_pct: u16,
    /// The rim wears the colour of the player's side ([`crate::Ui::set_side`]) instead of `paint`.
    pub side: bool,
    pub paint: Color,
    pub steel: Color,
    /// Bare metal where the paint is gone, and the primer round it.
    pub bare: Color,
    pub primer: Color,
    pub rust: Color,
    /// How worn a place must be to show primer, to begin to show bare metal and to be bare, permille
    /// (a corner is worn about 1250 on average): lower is more wear.
    pub primer_from: u16,
    pub bare_from: (u16, u16),
    /// The strength of the grime on the paint and the rust on the steel, percent.
    pub grime_pct: u8,
    pub rust_pct: u8,
    /// Where the rust on the steel begins, permille of the spread of the wear tile: lower is more of it.
    pub rust_from: i16,
    /// The shade the rim throws on the panel: its reach in tenths of a pixel, its strength.
    pub shade_tenths: u16,
    pub shade_pct: u8,
}

impl Frame {
    fn check(&self, name: &str) -> Result<(), String> {
        if self.width_px == 0 {
            return Ok(());
        }
        if !(4..=16).contains(&self.width_px) || self.rivet_tenths > 5 * self.width_px {
            return Err(format!(
                "{name}.frame: 4 to 16 px wide, and a rivet within it"
            ));
        }
        let (from, to) = self.bare_from;
        if self.primer_from >= from || from >= to {
            return Err(format!(
                "{name}.frame: primer_from, then the two of bare_from, each above the last"
            ));
        }
        if self.grime_pct > 100 || self.rust_pct > 100 || self.shade_pct > 100 {
            return Err(format!("{name}.frame: a strength is at most 100 percent"));
        }
        if !(100..=300).contains(&self.rivet_light_pct) {
            return Err(format!("{name}.frame.rivet_light_pct must be 100 to 300"));
        }
        if self.shade_tenths == 0 {
            return Err(format!("{name}.frame.shade_tenths must be above 0"));
        }
        Ok(())
    }
}

/// Where the straps and the seam of one framed plate lie, permille of its width and height (0 = none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Fitting {
    /// Two straps over the top and the foot.
    pub straps: (u16, u16),
    /// One over the left and the right side.
    pub side_strap: u16,
    pub seam: u16,
}

impl Fitting {
    /// What is wrong with it, or `Ok`.
    pub fn check(&self, name: &str) -> Result<(), String> {
        match [self.straps.0, self.straps.1, self.side_strap, self.seam]
            .into_iter()
            .all(|v| v < 1000)
        {
            true => Ok(()),
            false => Err(format!("{name}: permille of the plate, under 1000")),
        }
    }
}

/// The lit edge just inside a box's outer line: brightest at the top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Rim {
    pub width_px: u16,
    pub top: Color,
    /// The colour `mid_px` under the top.
    pub mid: Color,
    pub mid_px: u16,
    pub foot: Color,
}

/// How a box is painted. Sizes in logical pixels, colours sRGB with alpha last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BoxLook {
    pub radius_px: u16,
    /// The size of the cut corner; which corner is cut is the caller's ([`Cut`]).
    pub cut_px: u16,
    /// The vertical gradient: four stops, permille of the height and the colour there.
    pub paint: [(u16, Color); 4],
    /// A soft light in the paint: its colour, its centre and its radii, permille of the box.
    pub glow: Color,
    pub glow_at: (i16, i16),
    pub glow_radius: (u16, u16),
    /// The outer line.
    pub line_px: u16,
    pub line: Color,
    pub rim: Rim,
    /// One line of light along the top, inside the rim.
    pub lip_px: u16,
    pub lip: Color,
    /// Light falling from the top.
    pub light_px: u16,
    pub light: Color,
    /// Dark at the foot.
    pub foot_px: u16,
    pub foot: Color,
    /// Shadow from every edge inwards: a well.
    pub inset_px: u16,
    pub inset: Color,
    /// The strength of the grain, percent of the tile's.
    pub grain_pct: u8,
    /// The soft shadow under the box, and a tight one close to it.
    pub shadow_blur_px: u16,
    pub shadow_down_px: u16,
    pub shadow: Color,
    pub contact_blur_px: u16,
    pub contact: Color,
    /// A line of light under the box's lower edge: the lower lip of a recess.
    pub under_px: u16,
    pub under: Color,
    /// The steel frame.
    pub frame: Frame,
    /// The gap between two segments of a bar (the pitch is the caller's).
    pub gap_px: u16,
    pub gap: Color,
}

impl BoxLook {
    /// What is wrong with the look, or `Ok`.
    pub fn check(&self, name: &str) -> Result<(), String> {
        if self.paint.windows(2).any(|w| w[0].0 > w[1].0) || self.paint[3].0 > 1000 {
            return Err(format!(
                "{name}.paint: the stops go down the box, 0 to 1000 permille"
            ));
        }
        if self.glow.3 > 0 && (self.glow_radius.0 == 0 || self.glow_radius.1 == 0) {
            return Err(format!("{name}.glow_radius must be above 0"));
        }
        if self.shadow_blur_px > 64 || self.contact_blur_px > 16 {
            return Err(format!(
                "{name}: a shadow of at most 64 px and a tight one of at most 16"
            ));
        }
        if self.grain_pct > 100 {
            return Err(format!("{name}.grain_pct is at most 100"));
        }
        self.frame.check(name)
    }

    /// A box of one colour.
    pub fn flat(c: Color) -> BoxLook {
        BoxLook {
            paint: [(0, c), (0, c), (0, c), (1000, c)],
            ..BoxLook::default()
        }
    }
}

/// One box as the shader reads it (`BoxParams` in `ui.wgsl`): 19 vectors of 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct BoxParams {
    pub rect: [f32; 4],
    pub shape: [f32; 4],
    pub cuts: [f32; 4],
    pub stops: [f32; 4],
    pub glow: [f32; 4],
    pub edge: [f32; 4],
    pub inner: [f32; 4],
    pub shadow: [f32; 4],
    pub segment: [f32; 4],
    pub frame: [f32; 4],
    pub straps: [f32; 4],
    pub wear: [f32; 4],
    pub weather: [f32; 4],
    pub paint: [u32; 4],
    pub c_edge: [u32; 4],
    pub c_light: [u32; 4],
    pub c_dark: [u32; 4],
    pub c_under: [u32; 4],
    pub c_frame: [u32; 4],
}

fn pack(c: Color) -> u32 {
    u32::from_le_bytes(c.to_array())
}

impl BoxParams {
    /// `look` on `rect` (physical pixels) at `scale`. Lines are whole pixels, at least one. `pitch` is
    /// the distance between two segments (0 = a whole bar); `grain` the grain tile's first texel in the
    /// atlas (`None` = no grain).
    pub fn new(
        look: &BoxLook,
        rect: Rect,
        cut: Cut,
        pitch: f32,
        scale: f32,
        grain: Option<(u32, u32)>,
    ) -> BoxParams {
        let line = |v: u16| {
            if v == 0 {
                0.0
            } else {
                (f32::from(v) * scale).round().max(1.0)
            }
        };
        let far = |v: u16| f32::from(v) * scale;
        let part = |v: f32| v / 1000.0;
        let most = (rect.w.min(rect.h) * 0.5).max(0.0);
        // A part without a colour is off, whatever its size says.
        let lit = |c: Color, v: f32| if c.3 > 0 { v } else { 0.0 };
        let p = look.paint;
        let (gx, gy) = grain.unwrap_or((0, 0));
        BoxParams {
            rect: [rect.x, rect.y, rect.w, rect.h],
            shape: [
                far(look.radius_px).min(most),
                1.0,
                0.0,
                scale.round().max(1.0),
            ],
            cuts: cut
                .corners()
                .map(|on| if on { far(look.cut_px).min(most) } else { 0.0 }),
            stops: p.map(|(at, _)| part(f32::from(at))),
            glow: [
                part(f32::from(look.glow_at.0)),
                part(f32::from(look.glow_at.1)),
                lit(look.glow, part(f32::from(look.glow_radius.0))),
                part(f32::from(look.glow_radius.1)),
            ],
            edge: [
                line(look.line_px),
                line(look.rim.width_px),
                far(look.rim.mid_px),
                lit(look.lip, line(look.lip_px)),
            ],
            inner: [
                lit(look.light, far(look.light_px)),
                lit(look.foot, far(look.foot_px)),
                lit(look.inset, far(look.inset_px)),
                match grain {
                    Some(_) => f32::from(look.grain_pct) / 100.0,
                    None => 0.0,
                },
            ],
            shadow: [
                lit(look.shadow, far(look.shadow_blur_px)),
                far(look.shadow_down_px),
                lit(look.contact, far(look.contact_blur_px)),
                lit(look.under, line(look.under_px)),
            ],
            segment: [
                if look.gap_px == 0 { 0.0 } else { pitch },
                line(look.gap_px),
                gx as f32,
                gy as f32,
            ],
            frame: [0.0; 4],
            straps: [0.0; 4],
            wear: [0.0; 4],
            weather: [0.0; 4],
            paint: p.map(|(_, c)| pack(c)),
            c_edge: [
                pack(look.glow),
                pack(look.line),
                pack(look.rim.top),
                pack(look.rim.mid),
            ],
            c_light: [
                pack(look.rim.foot),
                pack(look.lip),
                pack(look.light),
                pack(look.foot),
            ],
            c_dark: [
                pack(look.inset),
                pack(look.shadow),
                pack(look.contact),
                pack(look.gap),
            ],
            c_under: [pack(look.under), 0, pack(look.frame.rust), 0],
            c_frame: [
                0,
                pack(look.frame.steel),
                pack(look.frame.bare),
                pack(look.frame.primer),
            ],
        }
    }

    /// This box with the frame of `look`: `unit` physical pixels for each pixel of the file (a small HUD
    /// has a thinner frame), `side` the colour of the player's side for a rim that wears it. The cut
    /// corners go with the frame. Without a frame in the look, or without a wear tile, it stays as it is.
    pub fn framed(
        mut self,
        look: &BoxLook,
        fitting: &Fitting,
        unit: f32,
        side: Color,
    ) -> BoxParams {
        let f = &look.frame;
        if f.width_px == 0 {
            return self;
        }
        let (w, h) = (self.rect[2], self.rect[3]);
        let most = (w.min(h) * 0.5).max(0.0);
        let cut = (f32::from(look.cut_px) * unit).min(most);
        self.cuts = self.cuts.map(|c| if c > 0.0 { cut } else { 0.0 });
        self.frame = [
            f32::from(f.width_px),
            f32::from(f.gusset_px),
            f32::from(f.strap_px) * 0.5,
            f32::from(f.rivet_tenths) / 10.0,
        ];
        let along = |v: u16, side: f32| (f32::from(v) / 1000.0 * side).round() / unit;
        self.straps = [
            along(fitting.straps.0, w),
            along(fitting.straps.1, w),
            along(fitting.side_strap, h),
            along(fitting.seam, w),
        ];
        let part = |v: u16| f32::from(v) / 1000.0;
        self.wear = [
            unit,
            part(f.primer_from),
            part(f.bare_from.0),
            part(f.bare_from.1),
        ];
        self.weather = [
            f32::from(f.shade_tenths) / 10.0,
            f32::from(f.shade_pct) / 100.0,
            f32::from(f.grime_pct) / 100.0,
            f32::from(f.rust_pct) / 100.0,
        ];
        self.shape[1] = f32::from(f.rivet_light_pct) / 100.0;
        self.c_under[1] = (f32::from(f.rust_from) / 1000.0).to_bits();
        self.c_frame[0] = pack(if f.side { side } else { f.paint });
        self
    }

    /// The box itself, without its shadow.
    pub fn rect(&self) -> Rect {
        Rect::new(self.rect[0], self.rect[1], self.rect[2], self.rect[3])
    }

    /// Whether this box is painted as `look`, whatever its place, size and scale.
    pub fn is(&self, look: &BoxLook) -> bool {
        let of = BoxParams::new(look, self.rect(), Cut::None, 0.0, 1.0, None);
        // Not the paint of a frame: that is the player's side.
        let steel = |b: &BoxParams| [b.c_frame[1], b.c_frame[2], b.c_frame[3]];
        let colours = |b: &BoxParams| {
            let lines = (b.c_edge, b.c_light, b.c_dark, [b.c_under[0], b.c_under[2]]);
            (b.paint, lines, steel(b))
        };
        self.stops == of.stops && colours(self) == colours(&of)
    }

    /// What the quad must cover: the box and its shadows. A box without a shadow is its own quad.
    pub fn bounds(&self) -> Rect {
        let [blur, down, contact, under] = self.shadow;
        let (soft, down) = if blur > 0.0 { (blur, down) } else { (0.0, 0.0) };
        // The tight shadow lies one logical pixel lower than the box.
        let tight = if contact > 0.0 {
            contact + self.shape[3]
        } else {
            0.0
        };
        let side = soft.max(tight).ceil();
        let up = (soft - down).max(tight).max(0.0).ceil();
        let foot = (soft + down).max(tight).max(under).ceil();
        Rect::new(
            self.rect[0] - side,
            self.rect[1] - up,
            self.rect[2] + 2.0 * side,
            self.rect[3] + up + foot,
        )
    }
}

/// The grain of rolled steel: how strong each layer is, in grey levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrainLook {
    pub seed: u32,
    /// A fine speckle, texel by texel.
    pub fine: u8,
    /// Long strokes along the rolling direction, `brush_cell` texels long, one texel high.
    pub brush: u8,
    pub brush_cell: u32,
    /// Broad clouds of `cloud_cell` texels.
    pub cloud: u8,
    pub cloud_cell: u32,
    /// Scratches in the paint of a frame: how many on the tile, how long they are at most.
    pub scratches: u16,
    pub scratch_px: u16,
}

impl GrainLook {
    /// What is wrong with the look, or `Ok`.
    pub fn check(&self) -> Result<(), String> {
        for (name, cell) in [
            ("brush_cell", self.brush_cell),
            ("cloud_cell", self.cloud_cell),
        ] {
            if cell == 0 || !GRAIN_SIDE.is_multiple_of(cell) {
                return Err(format!("grain.{name} must divide {GRAIN_SIDE}"));
            }
        }
        if u32::from(self.fine) + u32::from(self.brush) + u32::from(self.cloud) > 64 {
            return Err("grain: all layers together at most 64 levels".into());
        }
        if self.scratches > 200 || !(4..=64).contains(&self.scratch_px) {
            return Err("grain: at most 200 scratches of 4 to 64 px".into());
        }
        Ok(())
    }
}

/// Noise in `-1000..=1000` on a lattice of `cw` x `ch` texels that wraps at the tile's side.
fn wrapped(x: u32, y: u32, (cw, ch): (u32, u32), seed: u32) -> i32 {
    let (nx, ny) = (GRAIN_SIDE / cw, GRAIN_SIDE / ch);
    let (cx, cy) = (x / cw, y / ch);
    let (fx, fy) = ((x % cw) as i32, (y % ch) as i32);
    let (w, h) = (cw as i32, ch as i32);
    let v = |i: u32, j: u32| {
        (crate::skin::hash((cx + i) % nx, (cy + j) % ny, seed) % 2001) as i32 - 1000
    };
    let top = v(0, 0) * (w - fx) + v(1, 0) * fx;
    let foot = v(0, 1) * (w - fx) + v(1, 1) * fx;
    (top * (h - fy) + foot * fy) / (w * h)
}

/// The sum of `octaves` (cell, weight) of [`wrapped`] noise over the tile, as a byte: 128 is the mean and
/// 40 levels are one standard deviation.
fn even_noise(octaves: &[(u32, i32)], seed: u32) -> Vec<u8> {
    let side = GRAIN_SIDE;
    let sums: Vec<i64> = (0..side * side)
        .map(|i| {
            let (x, y) = (i % side, i / side);
            octaves
                .iter()
                .map(|&(cell, weight)| {
                    i64::from(wrapped(x, y, (cell, cell), seed ^ (cell * 7919)) * weight)
                })
                .sum()
        })
        .collect();
    let n = sums.len() as i64;
    let mean = sums.iter().sum::<i64>() / n;
    let spread = (sums.iter().map(|v| (v - mean) * (v - mean)).sum::<i64>() / n).isqrt();
    sums.iter()
        .map(|v| (128 + (v - mean) * 40 / spread.max(1)).clamp(0, 255) as u8)
        .collect()
}

/// The scratches: thin strokes, most of them slanting down to the right, strongest in their middle.
fn scratch_marks(look: &GrainLook) -> Vec<u8> {
    let side = GRAIN_SIDE as i32;
    let mut out = vec![0u8; (side * side) as usize];
    let pick =
        |i: u32, what: u32, n: u32| (crate::skin::hash(i, what, look.seed ^ 0x5c7a) % n) as i32;
    for i in 0..u32::from(look.scratches) {
        let (x, y) = (pick(i, 0, GRAIN_SIDE), pick(i, 1, GRAIN_SIDE));
        let long = 4 + pick(i, 2, u32::from(look.scratch_px) - 3);
        // Sixteenths of a pixel down for each pixel along.
        let slope = pick(i, 3, 26) - 8;
        let strong = 90 + pick(i, 4, 110);
        for k in 0..long {
            let at = ((y + k * slope / 16).rem_euclid(side) * side + (x + k) % side) as usize;
            let fade = 2 * (k + 1).min(long - k);
            out[at] = out[at].max((strong * fade.min(long) / long) as u8);
        }
    }
    out
}

/// The wear tile: [`GRAIN_SIDE`] square, RGBA8, data and not a colour; it repeats without a seam. Red is
/// the grain of rolled steel around 128. The other three are for a [`Frame`]: green the patches where
/// paint wears off and alpha broad clouds (both 128 with 40 levels to a standard deviation), blue the
/// scratches. One tile, so the frame takes no more room in the atlas. Integer arithmetic only, so the
/// bytes are the same on every machine.
pub fn grain_tile(look: &GrainLook) -> Vec<u8> {
    let mut out = Vec::with_capacity((GRAIN_SIDE * GRAIN_SIDE * 4) as usize);
    let clouds = (look.cloud_cell, look.cloud_cell);
    let patches = [(16, 100), (8, 80), (4, 70), (2, 60), (1, 35)];
    let patches = even_noise(&patches, look.seed ^ 0x3d21);
    let broad = even_noise(&[(64, 100), (32, 80), (16, 50)], look.seed ^ 0x77b3);
    let scratches = scratch_marks(look);
    for y in 0..GRAIN_SIDE {
        for x in 0..GRAIN_SIDE {
            let fine = wrapped(x, y, (1, 1), look.seed) * i32::from(look.fine);
            let brush = wrapped(x, y, (look.brush_cell, 1), look.seed ^ 0x51ed);
            let cloud = wrapped(x, y, clouds, look.seed ^ 0x9e37);
            let sum = fine + brush * i32::from(look.brush) + cloud * i32::from(look.cloud);
            let g = (128 + sum / 1000).clamp(0, 255) as u8;
            let i = (y * GRAIN_SIDE + x) as usize;
            out.extend_from_slice(&[g, patches[i], scratches[i], broad[i]]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRAIN: GrainLook = GrainLook {
        seed: 7,
        fine: 6,
        brush: 6,
        brush_cell: 32,
        cloud: 4,
        cloud_cell: 64,
        scratches: 40,
        scratch_px: 30,
    };

    fn look() -> BoxLook {
        BoxLook {
            radius_px: 3,
            cut_px: 12,
            paint: [
                (0, Color(10, 20, 30, 255)),
                (500, Color(1, 2, 3, 255)),
                (500, Color(1, 2, 3, 255)),
                (1000, Color(4, 5, 6, 255)),
            ],
            line_px: 1,
            line: Color(9, 9, 9, 255),
            grain_pct: 75,
            shadow_blur_px: 13,
            shadow_down_px: 4,
            shadow: Color(0, 0, 0, 158),
            ..BoxLook::default()
        }
    }

    /// The shader's struct has the same fields in the same order, and the same grain side.
    #[test]
    fn the_params_are_what_the_shader_reads() {
        assert_eq!(std::mem::size_of::<BoxParams>(), 19 * 16);
        let wgsl = crate::gpu::EMBEDDED_SHADER;
        assert!(wgsl.contains(&format!("const GRAIN_SIDE: i32 = {GRAIN_SIDE};")));
        let body = wgsl.split("struct BoxParams {").nth(1).unwrap();
        let body = body.split("};").next().unwrap();
        let fields: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with("//"))
            .filter_map(|l| l.split_once(':').map(|(name, _)| name))
            .collect();
        assert_eq!(
            fields,
            [
                "rect", "shape", "cuts", "stops", "glow", "edge", "inner", "shadow", "segment",
                "frame", "straps", "wear", "weather", "paint", "c_edge", "c_light", "c_dark",
                "c_under", "c_frame"
            ]
        );
    }

    #[test]
    fn lines_are_whole_pixels_and_never_vanish() {
        let r = Rect::new(10.0, 20.0, 200.0, 100.0);
        for (scale, want) in [(0.4, 1.0), (1.0, 1.0), (1.4, 1.0), (2.0, 2.0)] {
            let b = BoxParams::new(&look(), r, Cut::Diagonal, 0.0, scale, None);
            assert_eq!(b.edge[0], want, "{scale}");
        }
        let b = BoxParams::new(&look(), r, Cut::Diagonal, 0.0, 2.0, Some((5, 6)));
        assert_eq!(
            (b.shape, b.cuts),
            ([6.0, 1.0, 0.0, 2.0], [24.0, 0.0, 24.0, 0.0])
        );
        assert_eq!((b.inner[3], b.segment[2], b.segment[3]), (0.75, 5.0, 6.0));
        assert_eq!(b.paint[0].to_le_bytes(), [10, 20, 30, 255]);
        let bare = BoxLook {
            shadow: Color::TRANSPARENT,
            ..look()
        };
        let b = BoxParams::new(&bare, r, Cut::None, 0.0, 1.0, None);
        assert_eq!((b.shadow[0], b.cuts), (0.0, [0.0; 4]));
    }

    #[test]
    fn the_quad_covers_the_shadow_and_a_plain_box_is_its_own_quad() {
        let r = Rect::new(100.0, 100.0, 200.0, 100.0);
        let b = BoxParams::new(&look(), r, Cut::None, 0.0, 1.0, None);
        assert_eq!(b.rect(), r);
        assert_eq!(b.bounds(), Rect::new(87.0, 91.0, 226.0, 126.0));
        let flat = BoxLook::flat(Color::WHITE);
        let b = BoxParams::new(&flat, r, Cut::None, 0.0, 1.0, None);
        assert_eq!(b.bounds(), r);
    }

    #[test]
    fn a_box_knows_its_look() {
        let r = Rect::new(0.0, 0.0, 50.0, 50.0);
        let b = BoxParams::new(&look(), r, Cut::TopRight, 0.0, 1.5, Some((3, 3)));
        assert!(b.is(&look()));
        assert!(!b.is(&BoxLook::flat(Color::WHITE)));
    }

    /// The numbers of a frame reach the shader in pixels of the file with the scale beside them, the rim wears
    /// the side's paint only where the look says so, and a look without a frame stays as it was.
    #[test]
    fn a_frame_takes_its_numbers_and_the_paint_of_the_side() {
        let r = Rect::new(10.0, 20.0, 400.0, 200.0);
        let (own, side) = (Color(50, 60, 70, 255), Color(112, 40, 32, 255));
        let frame = Frame {
            width_px: 8,
            gusset_px: 23,
            strap_px: 13,
            rivet_tenths: 27,
            rivet_light_pct: 160,
            side: true,
            paint: own,
            primer_from: 1100,
            bare_from: (1350, 1600),
            grime_pct: 34,
            rust_pct: 85,
            rust_from: -300,
            shade_tenths: 34,
            shade_pct: 60,
            ..Frame::default()
        };
        let fitting = Fitting {
            straps: (250, 750),
            side_strap: 500,
            seam: 800,
        };
        let steel = BoxLook { frame, ..look() };
        let plain = BoxParams::new(&steel, r, Cut::Diagonal, 0.0, 2.0, Some((5, 6)));
        let b = plain.framed(&steel, &fitting, 2.0, side);
        assert_eq!(b.frame, [8.0, 23.0, 6.5, 2.7]);
        assert_eq!(b.straps, [50.0, 150.0, 50.0, 160.0]);
        assert_eq!(b.wear, [2.0, 1.1, 1.35, 1.6]);
        assert_eq!(b.weather, [3.4, 0.6, 0.34, 0.85]);
        assert_eq!((b.shape[1], f32::from_bits(b.c_under[1])), (1.6, -0.3));
        assert_eq!(b.cuts, [24.0, 0.0, 24.0, 0.0]);
        assert_eq!(b.c_frame[0], pack(side));
        let mut own_paint = steel;
        own_paint.frame.side = false;
        let c = plain.framed(&own_paint, &fitting, 2.0, side);
        assert_eq!(c.c_frame[0], pack(own));
        // A thinner frame on a small HUD: the same numbers, a smaller unit.
        assert_eq!(plain.framed(&steel, &fitting, 1.5, side).wear[0], 1.5);
        // No frame: nothing of it, whatever the side and the fitting.
        let none = BoxParams::new(&look(), r, Cut::Diagonal, 0.0, 2.0, Some((5, 6)));
        let same = none.framed(&look(), &fitting, 2.0, side);
        assert_eq!(format!("{same:?}"), format!("{none:?}"));
        assert_eq!((same.frame, same.wear), ([0.0; 4], [0.0; 4]));
    }

    #[test]
    fn a_look_that_makes_no_sense_is_refused() {
        assert!(look().check("x").is_ok());
        let mut l = look();
        l.paint[1].0 = 1001;
        assert!(l.check("x").unwrap_err().contains("x.paint"));
        let l = BoxLook {
            glow: Color::WHITE,
            ..look()
        };
        assert!(l.check("x").unwrap_err().contains("glow_radius"));
        let l = BoxLook {
            shadow_blur_px: 65,
            ..look()
        };
        assert!(l.check("x").is_err());
        let l = GrainLook {
            brush_cell: 28,
            ..GRAIN
        };
        assert!(l.check().unwrap_err().contains("brush_cell"));
        let l = GrainLook { fine: 60, ..GRAIN };
        assert!(l.check().is_err());
    }

    /// The tile is grey around the middle, not flat, and its last column runs on into the first (a step
    /// over the seam is no larger than the largest inside).
    #[test]
    fn the_grain_repeats_without_a_seam() {
        let smooth = GrainLook { fine: 0, ..GRAIN };
        let t = grain_tile(&smooth);
        let s = GRAIN_SIDE as usize;
        let at = |x: usize, y: usize| i32::from(t[(y * s + x) * 4]);
        assert_eq!(t.len(), s * s * 4);
        let mean = t.chunks_exact(4).map(|p| u64::from(p[0])).sum::<u64>() / (s * s) as u64;
        assert!((125..=131).contains(&mean), "{mean}");
        let (lo, hi) = t
            .chunks_exact(4)
            .fold((255, 0), |(l, h), p| (p[0].min(l), p[0].max(h)));
        assert!(hi - lo >= 8, "{lo}..{hi}");
        let inside = (0..s)
            .flat_map(|y| (1..s).map(move |x| (x, y)))
            .map(|(x, y)| (at(x, y) - at(x - 1, y)).abs())
            .max()
            .unwrap();
        let seam = (0..s)
            .map(|y| (at(0, y) - at(s - 1, y)).abs())
            .max()
            .unwrap();
        assert!(seam <= inside, "seam {seam}, inside {inside}");
    }
}
