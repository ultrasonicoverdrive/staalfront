//! The picture of the radar map (WP11.17m-3, `docs/rules/hud.md`, "The map"): dark glass with fine lines,
//! water, hatched rock, roads, bridges and ore, painted on the CPU at the size it is shown at, one texel a
//! pixel, so every line is as thick as the look says at every window size. [`crate::minimap`] keeps the
//! picture, the fog and the places; [`crate::radar_marks`] draws what moves on it. The numbers are
//! `assets/config/radar_look.ron`.
//!
//! The lines are decoration: the maps are flat. They come from a smooth field with a seed taken from the
//! map's own cells and from the distance to rock and water, and are kept faint.

use serde::Deserialize;

use crate::color::Color;
use crate::radar_marks::{FrameLook, MarksLook, SweepLook};

/// What a cell is on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Ground {
    Open,
    Water,
    Rock,
    Road,
    Bridge,
    Ore,
}

/// The lines over the glass that do not belong to the ground, seen over the shroud too.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    /// Squares along the longer side.
    pub squares: u8,
    pub line: Color,
    /// The circles round the middle, permille of the longer side; 0 = none.
    pub rings: [u16; 3],
    pub ring: Color,
}

/// The faint lines on open ground.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contour {
    /// How many swells of the field lie along the map.
    pub swells: u8,
    /// From one line to the next, in heights of a swell.
    pub step: f32,
    pub line: Color,
    /// Each `every`-th line has this colour.
    pub every: u8,
    pub strong: Color,
    /// How far the lines close round rock and water: the height added there and its reach in cells.
    pub rock: f32,
    pub water: f32,
    pub reach_cells: f32,
}

/// An area with an edge.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub fill: Color,
    /// The second colour: the middle of water, the strokes of rock, the planks of a bridge.
    pub second: Color,
    pub edge: Color,
    /// Of the strokes: from one to the next and their width, logical pixels.
    pub pitch: f32,
    pub stroke: f32,
}

/// The ore.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ore {
    pub fill: Color,
    /// The grains, and how many of the pixels are one in an empty and in a full cell, permille.
    pub grain: Color,
    pub grains: (u16, u16),
    pub edge: Color,
    /// How much of all this an empty cell still shows, permille.
    pub empty: u16,
}

/// What was seen and what never was.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unseen {
    /// Over a cell that was never seen.
    pub shroud: Color,
    /// How far a cell that is not seen now goes towards it, permille.
    pub fog: u16,
    /// The same for ore, which stays orange under fog.
    pub fog_ore: u16,
}

/// How the radar map looks: `assets/config/radar_look.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RadarLook {
    /// What the terrain types are, by name; a type without a line is open ground.
    pub kinds: Vec<(String, Ground)>,
    /// The glass in the middle of the map and at its corners.
    pub glass: (Color, Color),
    pub grid: Grid,
    pub contour: Contour,
    pub water: Area,
    pub rock: Area,
    pub road: Area,
    pub bridge: Area,
    pub ore: Ore,
    pub unseen: Unseen,
    pub marks: MarksLook,
    pub frame: FrameLook,
    pub sweep: SweepLook,
}

impl RadarLook {
    /// Reads and checks `text`.
    pub fn parse(text: &str) -> Result<RadarLook, String> {
        let look: RadarLook = ron::from_str(text).map_err(|e| e.to_string())?;
        look.check()?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> RadarLook {
        RadarLook::parse(include_str!("../../../assets/config/radar_look.ron"))
            .unwrap_or_else(|e| panic!("assets/config/radar_look.ron: {e}"))
    }

    /// What the terrain type `name` is on the map.
    pub fn ground_of(&self, name: &str) -> Ground {
        let line = self.kinds.iter().find(|(n, _)| n == name);
        line.map_or(Ground::Open, |(_, g)| *g)
    }

    fn check(&self) -> Result<(), String> {
        let within = |name: &str, v: f32, lo: f32, hi: f32| match (lo..=hi).contains(&v) {
            true => Ok(()),
            false => Err(format!("{name} must be {lo} to {hi}, not {v}")),
        };
        within("grid.squares", f32::from(self.grid.squares), 1.0, 32.0)?;
        within("contour.swells", f32::from(self.contour.swells), 1.0, 32.0)?;
        within("contour.step", self.contour.step, 0.02, 10.0)?;
        within("contour.every", f32::from(self.contour.every), 1.0, 32.0)?;
        within("contour.rock", self.contour.rock, -10.0, 10.0)?;
        within("contour.water", self.contour.water, -10.0, 10.0)?;
        within("contour.reach_cells", self.contour.reach_cells, 0.1, 64.0)?;
        for (name, a) in [
            ("water", &self.water),
            ("rock", &self.rock),
            ("road", &self.road),
            ("bridge", &self.bridge),
        ] {
            within(&format!("{name}.pitch"), a.pitch, 1.0, 64.0)?;
            within(&format!("{name}.stroke"), a.stroke, 0.0, a.pitch)?;
        }
        let (few, many) = self.ore.grains;
        within("ore.grains", f32::from(many), f32::from(few), 1000.0)?;
        within("ore.empty", f32::from(self.ore.empty), 0.0, 1000.0)?;
        within("unseen.fog", f32::from(self.unseen.fog), 0.0, 1000.0)?;
        within(
            "unseen.fog_ore",
            f32::from(self.unseen.fog_ore),
            0.0,
            1000.0,
        )?;
        self.marks.check()?;
        self.frame.check()?;
        self.sweep.check()
    }
}

/// A colour while it is painted: sRGB levels.
type Rgb = [f32; 3];

fn rgb(c: Color) -> Rgb {
    [f32::from(c.0), f32::from(c.1), f32::from(c.2)]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// `c` over `under`, `part` of it.
fn over(under: Rgb, c: Color, part: f32) -> Rgb {
    let t = f32::from(c.3) / 255.0 * part;
    if t <= 0.0 {
        return under;
    }
    mix(under, rgb(c), t)
}

fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Mixed bits of three numbers.
fn bits(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = seed ^ x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// A smooth field, about -1 to 1, one swell a unit.
fn swell(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty) = (soft(x - x0), soft(y - y0));
    let at = |dx: i32, dy: i32| {
        let h = bits((x0 as i32 + dx) as u32, (y0 as i32 + dy) as u32, seed);
        (h >> 16) as f32 / 32767.5 - 1.0
    };
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let foot = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    top + (foot - top) * ty
}

/// A number a cell, read between the cells' middles.
#[derive(Clone, Debug)]
pub(crate) struct Cells {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

impl Cells {
    pub fn read(&self, u: f32, v: f32) -> f32 {
        let (x, y) = (
            (u - 0.5).clamp(0.0, (self.w - 1) as f32),
            (v - 0.5).clamp(0.0, (self.h - 1) as f32),
        );
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.v[y * self.w + x];
        let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * tx;
        let foot = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * tx;
        top + (foot - top) * ty
    }

    /// Steps to the nearest cell over 0 (a slanted step counts 1.4).
    fn distance(&self) -> Cells {
        let (w, h) = (self.w, self.h);
        let far = (w + h) as f32 * 2.0;
        let mut d: Vec<f32> = self
            .v
            .iter()
            .map(|&v| if v > 0.0 { 0.0 } else { far })
            .collect();
        let near = |d: &[f32], x: usize, y: usize, dx: isize, dy: isize| {
            let (x, y) = (x as isize + dx, y as isize + dy);
            let step = if dx != 0 && dy != 0 { 1.414 } else { 1.0 };
            match x >= 0 && y >= 0 && x < w as isize && y < h as isize {
                true => d[y as usize * w + x as usize] + step,
                false => far,
            }
        };
        for i in (0..w * h).chain((0..w * h).rev()) {
            let (x, y) = (i % w, i / w);
            for (dx, dy) in [
                (-1, 0),
                (0, -1),
                (-1, -1),
                (1, -1),
                (1, 0),
                (0, 1),
                (1, 1),
                (-1, 1),
            ] {
                d[i] = d[i].min(near(&d, x, y, dx, dy));
            }
        }
        Cells { w, h, v: d }
    }

    /// Makes the corners of an area of whole cells (0 and 1) round: half of each cell is the mean round it. A
    /// channel or a dam of one cell stays; a single cell that sticks out of a wide side becomes a swell.
    fn round_shore(&mut self) {
        let (w, h) = (self.w as isize, self.h as isize);
        let old = self.clone();
        let at = |x: isize, y: isize| old.v[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
        let sides = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let round = self.smoothed();
        for (i, v) in self.v.iter_mut().enumerate() {
            let (x, y) = (i as isize % w, i as isize / w);
            // The row of three on one side, along it.
            let row = |(dx, dy): (isize, isize)| {
                [-1, 0, 1].map(|k| at(x + dx - k * dy, y + dy + k * dx) == *v)
            };
            let same = sides.iter().filter(|s| row(**s)[1]).count();
            let wide = sides.iter().any(|s| row(*s) == [true; 3]);
            *v = match same == 1 && wide {
                true => 0.5,
                false => (*v + round.v[i]) * 0.5,
            };
        }
    }

    /// Each cell the mean of itself and its neighbours.
    fn smoothed(&self) -> Cells {
        let (w, h) = (self.w as isize, self.h as isize);
        let at = |x: isize, y: isize| self.v[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
        let mean = |i: isize| {
            let near = (0..9).map(|k| at(i % w + k % 3 - 1, i / w + k / 3 - 1));
            near.sum::<f32>() / 9.0
        };
        Cells {
            w: self.w,
            h: self.h,
            v: (0..w * h).map(mean).collect(),
        }
    }
}

/// A rectangle of texels: from, to (not included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Part {
    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    /// The smallest part with both in it.
    pub fn with(self, o: Part) -> Part {
        Part {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
}

/// How far outside its cell a cell's ore or fog can show, in cells: both are read between the middles, the
/// fog between the corners, of neighbours.
const SPILL: u32 = 1;

/// The painter: the cells of one map and, for one size, the ground and the lines over the glass.
#[derive(Clone, Debug)]
pub(crate) struct Painter {
    grounds: Vec<Ground>,
    cells: (usize, usize),
    seed: u32,
    /// How much ore each cell holds, 0 to 1.
    ore: Cells,
    /// 1 where a cell is ore ground.
    ore_ground: Cells,
    /// The cells with ore ground within two cells.
    ore_near: Vec<bool>,
    size: (u32, u32),
    scale: f32,
    base: Vec<[u8; 3]>,
    /// How much of the grid's colour and of the rings' lies on each texel.
    lines: Vec<[u8; 2]>,
}

/// What the player knows of the cells, softened for the picture.
#[derive(Clone, Debug)]
pub(crate) struct Fog {
    /// At each corner of a cell 1 when every cell round it was seen once, else 0.
    corners: Cells,
    /// 1 where a cell is seen now.
    seen: Cells,
}

impl Fog {
    pub fn new((w, h): (usize, usize), states: &[u8]) -> Fog {
        let known = |x: usize, y: usize| {
            let s = states[y * w + x];
            s == crate::minimap::VISIBLE || s == crate::minimap::FOG
        };
        let corner = |i: usize| {
            let (x, y) = (i % (w + 1), i / (w + 1));
            let xs = x.saturating_sub(1)..(x + 1).min(w);
            let all = xs
                .flat_map(|x| (y.saturating_sub(1)..(y + 1).min(h)).map(move |y| (x, y)))
                .all(|(x, y)| known(x, y));
            f32::from(u8::from(all))
        };
        let seen = |s: &u8| f32::from(u8::from(*s == crate::minimap::VISIBLE));
        Fog {
            corners: Cells {
                w: w + 1,
                h: h + 1,
                v: (0..(w + 1) * (h + 1)).map(corner).collect(),
            },
            seen: Cells {
                w,
                h,
                v: states.iter().map(seen).collect(),
            },
        }
    }

    /// `c`, `ore` of it ore, as it shows at `(u, v)`, and how much of the place is known: nothing of a cell
    /// that was never seen shows.
    fn over(&self, look: &Unseen, c: Rgb, ore: f32, u: f32, v: f32) -> (Rgb, f32) {
        // The corners lie half a cell from where `read` has the middles.
        let known = self.corners.read(u + 0.5, v + 0.5);
        if known <= 0.0 {
            return (rgb(look.shroud), 0.0);
        }
        let [fog, fog_ore] = [look.fog, look.fog_ore].map(|v| f32::from(v) / 1000.0);
        let light = 1.0 - (fog + (fog_ore - fog) * ore) * (1.0 - soft(self.seen.read(u, v)));
        let known = soft(known * 1.6);
        (mix(rgb(look.shroud), c, light * known), known)
    }
}

/// How far inside the line where `cells` is a half the point lies, in texels (`du`, `dv` cells each).
fn depth(cells: &Cells, u: f32, v: f32, du: f32, dv: f32) -> f32 {
    let gx = cells.read(u + du, v) - cells.read(u - du, v);
    let gy = cells.read(u, v + dv) - cells.read(u, v - dv);
    let slope = (gx.hypot(gy) * 0.5).max(1e-3);
    // A little under a half, so that a single cell keeps its size.
    (cells.read(u, v) - 0.44) / slope
}

/// How much of the pixel an area covers, and its edge line, at `depth` texels inside it.
fn area_and_edge(depth: f32, line: f32) -> (f32, f32) {
    let fill = (depth + 0.5).clamp(0.0, 1.0);
    let edge = (line * 0.5 + 0.5 - (depth - line * 0.5).abs()).clamp(0.0, 1.0);
    (fill, edge)
}

/// Whether a slanted stroke covers the pixel, soft at its sides.
fn stroke(along: f32, pitch: f32, width: f32) -> f32 {
    let x = along.rem_euclid(pitch);
    let d = (x - width * 0.5).abs().min((x - pitch - width * 0.5).abs());
    (width * 0.5 + 0.5 - d).clamp(0.0, 1.0)
}

/// The bands a large update of the picture is painted in, each on a thread of its own. An engine constant.
const BANDS: usize = 4;
/// From this many texels in one update on they are painted in bands, whether they lie together or in parts all over the
/// map: under it a thread costs more than it saves. An engine constant.
const BANDS_FROM: u32 = 12_000;

/// `one` of each of `n` things, in their order; worked out in [`BANDS`] bands.
fn in_bands<T: Copy + Default + Send>(n: usize, one: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![T::default(); n];
    let band = n.div_ceil(BANDS).max(1);
    std::thread::scope(|s| {
        for (k, part) in out.chunks_mut(band).enumerate() {
            let one = &one;
            s.spawn(move || {
                for (i, v) in part.iter_mut().enumerate() {
                    *v = one(k * band + i);
                }
            });
        }
    });
    out
}

impl Painter {
    pub fn new(grounds: Vec<Ground>, cells: (usize, usize)) -> Painter {
        let mut seed = 0x811C_9DC5_u32;
        for g in &grounds {
            // Ore ground counts, how much it holds does not: the lines stay while a field empties.
            seed = (seed ^ *g as u32).wrapping_mul(0x0100_0193);
        }
        let ore_ground = Self::only(&grounds, cells, Ground::Ore);
        let near = ore_ground.distance();
        Painter {
            ore: ore_ground.clone(),
            ore_near: near.v.iter().map(|&d| d < 2.9).collect(),
            ore_ground,
            grounds,
            cells,
            seed,
            size: (0, 0),
            scale: 1.0,
            base: Vec::new(),
            lines: Vec::new(),
        }
    }

    fn only(grounds: &[Ground], (w, h): (usize, usize), which: Ground) -> Cells {
        let v = grounds
            .iter()
            .map(|g| f32::from(u8::from(*g == which)))
            .collect();
        Cells { w, h, v }
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// What every cell is, row by row.
    pub fn grounds(&self) -> &[Ground] {
        &self.grounds
    }

    pub fn whole(&self) -> Part {
        Part {
            x0: 0,
            y0: 0,
            x1: self.size.0,
            y1: self.size.1,
        }
    }

    /// The texels that change when cell `(x, y)` does.
    pub fn part_of(&self, x: u32, y: u32) -> Part {
        let (cw, ch) = (self.cells.0 as f32, self.cells.1 as f32);
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let lo = |c: u32, n: f32, px: f32| ((c.saturating_sub(SPILL)) as f32 * px / n) as u32;
        let hi = |c: u32, n: f32, px: f32| {
            (((c + 1 + SPILL) as f32 * px / n).ceil() as u32).min(px as u32)
        };
        Part {
            x0: lo(x, cw, w),
            y0: lo(y, ch, h),
            x1: hi(x, cw, w),
            y1: hi(y, ch, h),
        }
    }

    /// Whether cell `(x, y)` is ore ground, full or empty.
    #[cfg(test)]
    pub(crate) fn is_ore(&self, x: u32, y: u32) -> bool {
        self.grounds[y as usize * self.cells.0 + x as usize] == Ground::Ore
    }

    /// Sets how much ore cell `(x, y)` holds; whether that changed anything.
    pub fn set_ore(&mut self, x: u32, y: u32, amount: f32) -> bool {
        let (x, y) = (x as usize, y as usize);
        if x >= self.cells.0 || y >= self.cells.1 {
            return false;
        }
        let at = &mut self.ore.v[y * self.cells.0 + x];
        std::mem::replace(at, amount) != amount
    }

    /// Paints the ground and the lines for a picture of `size` texels, `scale` of them a logical pixel.
    pub fn lay_ground(&mut self, look: &RadarLook, size: (u32, u32), scale: f32) {
        let (cw, ch) = self.cells;
        (self.size, self.scale) = (size, scale);
        let (w, h) = (size.0 as usize, size.1 as usize);
        let of = |g| Self::only(&self.grounds, self.cells, g);
        let [water, rock, road, bridge] =
            [Ground::Water, Ground::Rock, Ground::Road, Ground::Bridge].map(of);
        // Water runs on under a bridge, a road up to it.
        let join = |a: &Cells| Cells {
            v: a.v.iter().zip(&bridge.v).map(|(a, b)| a.max(*b)).collect(),
            ..*a
        };
        let (mut water, road) = (join(&water), join(&road));
        let (to_water, areas) = std::thread::scope(|s| {
            let of = [&rock, &road, &bridge].map(|c| s.spawn(|| c.distance()));
            let to_water = water.distance();
            (
                to_water,
                of.map(|t| t.join().expect("no part of it can fail")),
            )
        });
        water.round_shore();
        let [to_rock, to_road, to_bridge] = areas;
        let (rock, road, bridge) = ((rock, to_rock), (road, to_road), (bridge, to_bridge));
        let areas = [(water, to_water), rock, road, bridge];
        let (water, to_water) = &areas[0];
        let field = self.field(look, to_water, &areas[1].1);
        let (du, dv) = (cw as f32 / w as f32, ch as f32 / h as f32);
        let heights = in_bands(w * h, |i| {
            field.read(((i % w) as f32 + 0.5) * du, ((i / w) as f32 + 0.5) * dv)
        });
        let line = scale.max(1.0);
        self.base = in_bands(w * h, |i| {
            let (px, py) = (i % w, i / w);
            let (u, v) = ((px as f32 + 0.5) * du, (py as f32 + 0.5) * dv);
            let cell = (v as usize).min(ch - 1) * cw + (u as usize).min(cw - 1);
            let inside = |k: usize| {
                let (own, to) = &areas[k];
                match to.v[cell] < 2.5 {
                    true => area_and_edge(depth(own, u, v, du, dv), line),
                    false => (0.0, 0.0),
                }
            };
            let from_middle = ((px as f32 / w as f32 - 0.5).hypot(py as f32 / h as f32 - 0.5))
                * std::f32::consts::SQRT_2;
            let mut c = mix(rgb(look.glass.0), rgb(look.glass.1), soft(from_middle));
            let k = &look.contour;
            let here = heights[i];
            let right = heights[if px + 1 < w { i + 1 } else { i - 1 }];
            let below = heights[if py + 1 < h { i + w } else { i - w }];
            let slope = (right - here).hypot(below - here) / k.step;
            let q = here / k.step;
            let off = (q - q.round()).abs() / slope.max(1e-4);
            let there = (0.5 + line * 0.5 - off).clamp(0.0, 1.0) * soft(slope * 30.0);
            let strong = (q.round() as i64).rem_euclid(i64::from(k.every)) == 0;
            c = over(c, if strong { k.strong } else { k.line }, there);
            let along = (px + py) as f32 * std::f32::consts::FRAC_1_SQRT_2;
            let (fill, edge) = inside(2);
            c = over(over(c, look.road.fill, fill), look.road.edge, edge);
            let (fill, edge) = inside(0);
            if fill > 0.0 {
                // Lighter at the shore, the second colour where it is wide.
                let deep = soft(depth(water, u, v, du, dv) / (6.0 * line));
                c = over(c, look.water.fill, fill);
                c = over(c, look.water.second, fill * deep);
                c = over(c, look.water.edge, edge);
            }
            let (fill, edge) = inside(3);
            if fill > 0.0 {
                c = over(c, look.bridge.fill, fill);
                let planks = stroke(along, look.bridge.pitch * scale, look.bridge.stroke * scale);
                c = over(
                    over(c, look.bridge.second, fill * planks),
                    look.bridge.edge,
                    edge,
                );
            }
            let (fill, edge) = inside(1);
            if fill > 0.0 {
                c = over(c, look.rock.fill, fill);
                let hatch = stroke(along, look.rock.pitch * scale, look.rock.stroke * scale);
                c = over(
                    over(c, look.rock.second, fill * hatch),
                    look.rock.edge,
                    edge,
                );
            }
            c.map(|v| v.round().clamp(0.0, 255.0) as u8)
        });
        let long = w.max(h) as f32;
        let square = long / f32::from(look.grid.squares);
        let on_line = |p: usize, n: usize| {
            let x = p as f32 + 0.5 - n as f32 * 0.5;
            let to = (x / square - (x / square).round()).abs() * square;
            (line * 0.5 + 0.25 - to).clamp(0.0, 1.0)
        };
        self.lines = in_bands(w * h, |i| {
            let (px, py) = (i % w, i / w);
            let grid = on_line(px, w).max(on_line(py, h));
            let r = (px as f32 + 0.5 - w as f32 * 0.5).hypot(py as f32 + 0.5 - h as f32 * 0.5);
            let ring = look.grid.rings.iter().filter(|r| **r > 0);
            let ring = ring
                .map(|at| line * 0.5 + 0.5 - (r - f32::from(*at) / 1000.0 * long).abs())
                .fold(0.0, f32::max);
            [grid, ring].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
        });
    }

    /// The field the lines are drawn from, a height a cell.
    fn field(&self, look: &RadarLook, to_water: &Cells, to_rock: &Cells) -> Cells {
        let (w, h) = self.cells;
        let k = &look.contour;
        let per = f32::from(k.swells) / w.max(h) as f32;
        let v = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32 * per, (i / w) as f32 * per);
                let own = swell(x, y, self.seed) + 0.3 * swell(x * 2.1, y * 2.1, !self.seed);
                let near = |d: f32| (-d / k.reach_cells).exp();
                own + k.rock * near(to_rock.v[i]) + k.water * near(to_water.v[i])
            })
            .collect();
        Cells { w, h, v }.smoothed().smoothed()
    }

    /// Paints `parts` (none of them empty) of `out` (RGBA, the whole picture): the ground, the ore on it, the fog
    /// over both and the lines over everything. The alpha is how much of the place is known. Many texels together
    /// are painted in bands across all the parts.
    pub fn paint(&self, look: &RadarLook, fog: Option<&Fog>, parts: &[Part], out: &mut [u8]) {
        let row = self.size.0 as usize * 4;
        let Some(all) = parts.iter().copied().reduce(Part::with) else {
            return;
        };
        let texels: u32 = parts.iter().map(|p| (p.x1 - p.x0) * (p.y1 - p.y0)).sum();
        if texels < BANDS_FROM {
            for &p in parts {
                let rows = &mut out[p.y0 as usize * row..p.y1 as usize * row];
                self.paint_rows(look, fog, p, rows);
            }
            return;
        }
        let out = &mut out[all.y0 as usize * row..all.y1 as usize * row];
        let band = ((all.y1 - all.y0) as usize).div_ceil(BANDS).max(1);
        std::thread::scope(|s| {
            for (k, rows) in out.chunks_mut(band * row).enumerate() {
                let y0 = all.y0 + (k * band) as u32;
                let y1 = y0 + (rows.len() / row) as u32;
                s.spawn(move || {
                    for p in parts {
                        let cut = Part {
                            y0: p.y0.max(y0),
                            y1: p.y1.min(y1),
                            ..*p
                        };
                        if !cut.is_empty() {
                            let from = (cut.y0 - y0) as usize * row;
                            self.paint_rows(look, fog, cut, &mut rows[from..]);
                        }
                    }
                });
            }
        });
    }

    /// [`Painter::paint`] with `out` from the first row of `part` on.
    fn paint_rows(&self, look: &RadarLook, fog: Option<&Fog>, part: Part, out: &mut [u8]) {
        let (cw, ch) = self.cells;
        let (w, h) = self.size;
        let (du, dv) = (cw as f32 / w as f32, ch as f32 / h as f32);
        let line = self.scale.max(1.0);
        let share = |v: u16| f32::from(v) / 1000.0;
        for py in part.y0..part.y1 {
            for px in part.x0..part.x1 {
                let i = (py * w + px) as usize;
                let (u, v) = ((px as f32 + 0.5) * du, (py as f32 + 0.5) * dv);
                let mut c = self.base[i].map(f32::from);
                let cell = (v as usize).min(ch - 1) * cw + (u as usize).min(cw - 1);
                let mut ore = 0.0;
                if self.ore_near[cell] {
                    let (fill, edge) = area_and_edge(depth(&self.ore_ground, u, v, du, dv), line);
                    if fill > 0.0 {
                        ore = fill;
                        let o = &look.ore;
                        let amount = self.ore.read(u, v);
                        let left = share(o.empty) + (1.0 - share(o.empty)) * amount.min(1.0);
                        let many =
                            share(o.grains.0) + (share(o.grains.1) - share(o.grains.0)) * amount;
                        let g = line as u32;
                        let grain = (bits(px / g, py / g, self.seed) >> 16) as f32 / 65536.0 < many;
                        c = over(c, o.fill, fill * left);
                        c = over(c, o.grain, fill * left * f32::from(u8::from(grain)));
                        c = over(c, o.edge, edge * left);
                    }
                }
                let mut known = 1.0;
                if let Some(fog) = fog {
                    (c, known) = fog.over(&look.unseen, c, ore, u, v);
                }
                let [grid, ring] = self.lines[i].map(|v| f32::from(v) / 255.0);
                c = over(over(c, look.grid.line, grid), look.grid.ring, ring);
                let to = i - (part.y0 * w) as usize;
                let texel = &mut out[to * 4..to * 4 + 4];
                for (t, v) in texel.iter_mut().zip(c) {
                    *t = v.round().clamp(0.0, 255.0) as u8;
                }
                texel[3] = (known * 255.0).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests;
