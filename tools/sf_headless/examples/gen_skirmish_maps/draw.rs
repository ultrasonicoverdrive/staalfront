//! What the skirmish maps share: the layout record, a canvas that writes every cell together with its image under
//! the map's symmetry, so that a map is symmetric by construction, and the drawing of natural outlines from
//! integer noise (ragged masses, wandering edges, grown patches and bent roads).

// Not every map uses every drawing function.
#![allow(dead_code)]

use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};

/// The side of the construction centre's footprint in cells.
const CENTRE_SIZE: u32 = 4;

/// How the two halves of a map are images of each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symmetry {
    /// Half turn: (x, y) and (w-1-x, h-1-y).
    Rot,
    /// Mirror north to south: (x, y) and (x, h-1-y).
    MirrorY,
    /// Mirror west to east: (x, y) and (w-1-x, y).
    MirrorX,
}

impl Symmetry {
    /// The image of the cell (x, y) on a map of `w` x `h` cells.
    pub fn image(self, w: u32, h: u32, (x, y): (u32, u32)) -> (u32, u32) {
        match self {
            Symmetry::Rot => (w - 1 - x, h - 1 - y),
            Symmetry::MirrorY => (x, h - 1 - y),
            Symmetry::MirrorX => (w - 1 - x, y),
        }
    }
}

/// A rectangle of cells, both corners included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Rect {
    pub const fn new(x0: u32, y0: u32, x1: u32, y1: u32) -> Self {
        Rect { x0, y0, x1, y1 }
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }

    /// The image of the rectangle under `symmetry` on a map of `w` x `h` cells.
    pub fn image(&self, symmetry: Symmetry, w: u32, h: u32) -> Rect {
        let (ax, ay) = symmetry.image(w, h, (self.x0, self.y0));
        let (bx, by) = symmetry.image(w, h, (self.x1, self.y1));
        Rect::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
    }
}

/// A round ore field: the cells with `dx*dx + dy*dy <= r*r` round (x, y).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disc {
    pub x: u32,
    pub y: u32,
    pub r: u32,
}

impl Disc {
    pub const fn new(x: u32, y: u32, r: u32) -> Self {
        Disc { x, y, r }
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        let (dx, dy) = (x.abs_diff(self.x), y.abs_diff(self.y));
        dx * dx + dy * dy <= self.r * self.r
    }

    /// The image of the disc under `symmetry` on a map of `w` x `h` cells.
    pub fn image(&self, symmetry: Symmetry, w: u32, h: u32) -> Disc {
        let (x, y) = symmetry.image(w, h, (self.x, self.y));
        Disc::new(x, y, self.r)
    }
}

/// A named passage between the two halves: closing `rect` (making its cells impassable) closes that one route.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub name: &'static str,
    pub rect: Rect,
}

/// The layout of a map, as data: what the drawing uses and what the tests check.
#[derive(Clone, Debug)]
pub struct Layout {
    pub name: &'static str,
    pub w: u32,
    pub h: u32,
    pub symmetry: Symmetry,
    /// The ground of base A, free of rock and water; base B is its image.
    pub base_a: Rect,
    /// The construction centres: the cell of the 4 x 4 footprint with the lowest x and y.
    pub centre_a: (u32, u32),
    pub centre_b: (u32, u32),
    /// The ore fields of base A; base B's are their images.
    pub own_ore: Vec<Disc>,
    /// Every contested ore field (images included).
    pub contested_ore: Vec<Disc>,
    /// Every route between the halves (images included). Empty on a map that is open ground.
    pub crossings: Vec<Crossing>,
}

impl Layout {
    /// The anchor of the construction centre whose footprint is the image of the one anchored on `a`.
    pub fn centre_image(symmetry: Symmetry, w: u32, h: u32, a: (u32, u32)) -> (u32, u32) {
        let far = (a.0 + CENTRE_SIZE - 1, a.1 + CENTRE_SIZE - 1);
        let (p, q) = (symmetry.image(w, h, a), symmetry.image(w, h, far));
        (p.0.min(q.0), p.1.min(q.1))
    }
}

// ---- noise ------------------------------------------------------------------------------------------------
//
// Integer value noise from a fixed seed, so a map is the same on every run and machine.

/// A number from 0 to 999 for the lattice point (x, y) of the noise `seed`.
pub fn hash(seed: u32, x: i64, y: i64) -> i64 {
    let mut h = u64::from(seed) ^ 0x9e37_79b9_7f4a_7c15;
    for v in [x as u64, y as u64] {
        h = h.wrapping_add(v).wrapping_add(0x9e37_79b9_7f4a_7c15);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
    }
    (h % 1000) as i64
}

/// Smooth noise from 0 to 999: the lattice points `period` cells apart, eased in between.
pub fn noise(seed: u32, x: i64, y: i64, period: i64) -> i64 {
    let (gx, gy) = (x.div_euclid(period), y.div_euclid(period));
    // 3t^2 - 2t^3 in thousandths.
    let ease = |v: i64| {
        let t = v.rem_euclid(period) * 1000 / period;
        t * t / 1000 * (3000 - 2 * t) / 1000
    };
    let (ex, ey) = (ease(x), ease(y));
    let mix = |a: i64, b: i64, t: i64| a + (b - a) * t / 1000;
    mix(
        mix(hash(seed, gx, gy), hash(seed, gx + 1, gy), ex),
        mix(hash(seed, gx, gy + 1), hash(seed, gx + 1, gy + 1), ex),
        ey,
    )
}

/// The whole number of cells from -`amp` to `amp` that an edge wanders at the step `t` along it: lobes about
/// `period` cells long.
pub fn wander(seed: u32, t: u32, period: i64, amp: i64) -> i64 {
    // Value noise seldom comes near its ends; stretched so that the edge uses the whole amplitude.
    let n = (noise(seed, i64::from(t), 0, period) - 500) * 8 / 5;
    let v = n.clamp(-500, 500) * (2 * amp + 1);
    (v + 500).div_euclid(1000).clamp(-amp, amp)
}

/// How an edge is roughened, in cells.
#[derive(Clone, Copy, Debug)]
pub struct Rough {
    /// The depth of the lobes and bays.
    pub lobes: i64,
    /// The length of one lobe.
    pub period: i64,
    /// Single cells that stick out or in, per thousand of the cells at the edge.
    pub grain: i64,
}

/// The terrain layer being drawn.
pub struct Canvas {
    w: u32,
    h: u32,
    symmetry: Symmetry,
    types: TerrainTypes,
    ids: Vec<u8>,
    /// Cells that keep what they hold.
    frozen: Vec<bool>,
    pub grass: u8,
    pub road: u8,
    pub water: u8,
    pub rock: u8,
    pub ore: u8,
    pub bridge: u8,
}

impl Canvas {
    /// All grass.
    pub fn new(w: u32, h: u32, symmetry: Symmetry) -> Self {
        let types = TerrainTypes::embedded();
        let id = |name: &str| types.id_of(name).expect("a shipped terrain type");
        let (grass, road, water) = (id("grass"), id("road"), id("water"));
        let (rock, ore, bridge) = (id("rock"), id("ore"), id("bridge"));
        Canvas {
            w,
            h,
            symmetry,
            ids: vec![grass; (w * h) as usize],
            frozen: vec![false; (w * h) as usize],
            types,
            grass,
            road,
            water,
            rock,
            ore,
            bridge,
        }
    }

    pub fn get(&self, x: u32, y: u32) -> u8 {
        self.ids[(y * self.w + x) as usize]
    }

    /// One cell and its image. Cells off the map and frozen cells are ignored.
    pub fn put(&mut self, x: u32, y: u32, terrain: u8) {
        if x >= self.w || y >= self.h {
            return;
        }
        let (mx, my) = self.symmetry.image(self.w, self.h, (x, y));
        for i in [y * self.w + x, my * self.w + mx] {
            if !self.frozen[i as usize] {
                self.ids[i as usize] = terrain;
            }
        }
    }

    /// Takes the cells of the rectangles (and their images) from `from` and keeps them: nothing drawn later
    /// changes them.
    pub fn freeze_from(&mut self, from: &Canvas, rects: &[Rect]) {
        for r in rects {
            for r in [*r, r.image(self.symmetry, self.w, self.h)] {
                for y in r.y0..=r.y1.min(self.h - 1) {
                    for x in r.x0..=r.x1.min(self.w - 1) {
                        let i = (y * self.w + x) as usize;
                        self.ids[i] = from.ids[i];
                        self.frozen[i] = true;
                    }
                }
            }
        }
    }

    pub fn is_frozen(&self, x: u32, y: u32) -> bool {
        self.frozen[(y * self.w + x) as usize]
    }

    /// The Chebyshev distance to the nearest frozen cell, at most `most`: an edge that wanders less near one
    /// joins it without a step.
    pub fn calm(&self, x: u32, y: u32, most: u32) -> i64 {
        let near = |d: u32| {
            (y.saturating_sub(d)..=(y + d).min(self.h - 1)).any(|j| {
                (x.saturating_sub(d)..=(x + d).min(self.w - 1)).any(|i| self.is_frozen(i, j))
            })
        };
        i64::from((0..=most).find(|&d| near(d)).unwrap_or(most))
    }

    /// Smooth noise at a cell that is the same at its image: the mean of the two, stretched back out, so it
    /// has no seam where the halves meet.
    fn even_noise(&self, seed: u32, x: u32, y: u32, period: i64) -> i64 {
        let (mx, my) = self.symmetry.image(self.w, self.h, (x, y));
        let at = |x: u32, y: u32| noise(seed, i64::from(x), i64::from(y), period);
        500 + (at(x, y) + at(mx, my) - 1000) * 707 / 1000
    }

    /// A rectangle with its corners cut to `radius` and its edge roughened: a mass of rock or water.
    pub fn ragged(&mut self, r: Rect, radius: u32, terrain: u8, seed: u32, rough: Rough) {
        let reach = (rough.lobes + 1) as u32;
        // Lengths in sixteenths of a cell.
        let k = i64::from(radius) * 16;
        let low = |v: u32| i64::from(v) * 16 + k;
        let high = |v: u32| i64::from(v + 1) * 16 - k;
        for y in r.y0.saturating_sub(reach)..=(r.y1 + reach).min(self.h - 1) {
            for x in r.x0.saturating_sub(reach)..=(r.x1 + reach).min(self.w - 1) {
                let (px, py) = (i64::from(x) * 16 + 8, i64::from(y) * 16 + 8);
                let out = |p: i64, lo: i64, hi: i64| (lo - p).max(p - hi);
                let (dx, dy) = (
                    out(px, low(r.x0), high(r.x1)),
                    out(py, low(r.y0), high(r.y1)),
                );
                let d = if dx > 0 || dy > 0 {
                    ((dx.max(0).pow(2) + dy.max(0).pow(2)) as u64).isqrt() as i64
                } else {
                    dx.max(dy)
                } - k;
                let lobe =
                    (self.even_noise(seed, x, y, rough.period) - 500) * rough.lobes * 16 / 300;
                let (mx, my) = self.symmetry.image(self.w, self.h, (x, y));
                let (cx, cy) = (x, y).min((mx, my));
                let g = hash(seed ^ 0x55, i64::from(cx), i64::from(cy));
                let grain = if g < rough.grain {
                    16
                } else if g >= 1000 - rough.grain {
                    -16
                } else {
                    0
                };
                if d <= lobe.clamp(-rough.lobes * 16, rough.lobes * 16) + grain {
                    self.put(x, y, terrain);
                }
            }
        }
    }

    /// An irregular patch of `cells` cells on grass round a centre given in doubled cell coordinates (so a
    /// centre between two cells can be named): an ore field or a loose rock. It grows one cell at a time, the
    /// nearest first with the distance bent by noise, so it is in one piece and its size is exact. A patch
    /// whose centre is its own image grows with the images, and they count.
    pub fn patch(&mut self, centre: (i64, i64), cells: usize, terrain: u8, seed: u32, rough: i64) {
        let own = centre == (i64::from(self.w) - 1, i64::from(self.h) - 1);
        let score = |c: &Canvas, x: u32, y: u32| {
            let dx = 2 * i64::from(x) - centre.0;
            let dy = 2 * i64::from(y) - centre.1;
            let n = if own {
                c.even_noise(seed, x, y, 3)
            } else {
                noise(seed, i64::from(x), i64::from(y), 3)
            };
            (dx * dx + dy * dy) * (1000 + (n - 500) * rough / 100).max(100)
        };
        let fits = |c: &Canvas, x: u32, y: u32| c.get(x, y) == c.grass && !c.is_frozen(x, y);
        let mut taken: Vec<(u32, u32)> = Vec::new();
        while taken.len() < cells {
            let best = if taken.is_empty() {
                (0..self.h)
                    .flat_map(|y| (0..self.w).map(move |x| (x, y)))
                    .filter(|&(x, y)| fits(self, x, y))
                    .min_by_key(|&(x, y)| (score(self, x, y), y, x))
            } else {
                taken
                    .iter()
                    .flat_map(|&(x, y)| {
                        [
                            (x.wrapping_sub(1), y),
                            (x + 1, y),
                            (x, y.wrapping_sub(1)),
                            (x, y + 1),
                        ]
                    })
                    .filter(|&(x, y)| x < self.w && y < self.h && fits(self, x, y))
                    .min_by_key(|&(x, y)| (score(self, x, y), y, x))
            };
            let Some((x, y)) = best else { break };
            let image = self.symmetry.image(self.w, self.h, (x, y));
            taken.push((x, y));
            if own {
                taken.push(image);
            }
            self.put(x, y, terrain);
        }
        self.cut_square(&taken, terrain);
    }

    /// A patch that came out as a full rectangle loses a corner and gets the cell below another one instead, so
    /// that no rock is a square.
    fn cut_square(&mut self, taken: &[(u32, u32)], terrain: u8) {
        let Some(&(x0, y0)) = taken.first() else {
            return;
        };
        let (mut low, mut high) = ((x0, y0), (x0, y0));
        for &(x, y) in taken {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        }
        let area = ((high.0 - low.0 + 1) * (high.1 - low.1 + 1)) as usize;
        if area != taken.len() || high.1 + 1 >= self.h {
            return;
        }
        if self.get(high.0 - 1, high.1 + 1) == self.grass {
            self.put(low.0, low.1, self.grass);
            self.put(high.0 - 1, high.1 + 1, terrain);
        }
    }

    /// An ore field grown with [`Canvas::patch`] round the middle of a cell, with as many cells as the round
    /// field `d` has (and, per thousand, `size` of that). `rough` bends its rim: 0 is nearly round.
    pub fn ore_patch(&mut self, d: Disc, size: usize, rough: i64, seed: u32) {
        let cells = (0..=2 * d.r)
            .flat_map(|y| (0..=2 * d.r).map(move |x| (x, y)))
            .filter(|&(x, y)| Disc::new(d.r, d.r, d.r).contains(x, y))
            .count();
        let centre = (2 * i64::from(d.x), 2 * i64::from(d.y));
        self.patch(centre, cells * size / 1000, self.ore, seed, rough);
    }

    /// A road of `width` cells along x (`along_x`) or y from step `from` to `to`, `across` cells from the edge,
    /// bending by at most `amp` cells to either side and straight for `ease` cells at both ends. It moves by at
    /// most one cell per step, so it has no gap.
    #[allow(clippy::too_many_arguments)]
    pub fn bent_road(
        &mut self,
        along_x: bool,
        (from, to): (u32, u32),
        across: u32,
        width: u32,
        amp: i64,
        ease: u32,
        seed: u32,
    ) {
        let mut off = 0i64;
        let mut before = across;
        for t in from..=to {
            let room = i64::from((t - from).min(to - t).saturating_sub(ease));
            let want = wander(seed, t, 11, amp).clamp(-room, room);
            off += (want - off).clamp(-1, 1);
            let c = (i64::from(across) + off) as u32;
            // A bend of one cell shares only `width - 1` cells with the step before, so a road one cell wide would
            // touch it only at a corner. Every road drawn here is 2 or 3 cells wide.
            let r = if along_x {
                Rect::new(t, c, t, c + width - 1)
            } else {
                Rect::new(c, t, c + width - 1, t)
            };
            self.road(r);
            if width == 1 && c != before {
                let (x, y) = if along_x { (t, before) } else { (before, t) };
                self.road(Rect::new(x, y, x, y));
            }
            before = c;
        }
    }

    /// A road of `width` cells through `points` (the lowest cell of the road's square at each), wandering by at
    /// most `amp` cells to the side of each leg and not at all at its ends. A leg may run at any angle, so a corner
    /// is cut by naming two points a few cells apart. It moves one cell along x or y at a time, so it has no gap.
    pub fn path_road(&mut self, points: &[(u32, u32)], width: u32, amp: i64, seed: u32) {
        let mut at = (i64::from(points[0].0), i64::from(points[0].1));
        for (n, leg) in points.windows(2).enumerate() {
            let a = (i64::from(leg[0].0), i64::from(leg[0].1));
            let b = (i64::from(leg[1].0), i64::from(leg[1].1));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = dx.abs().max(dy.abs());
            for i in 0..=len {
                let room = i.min(len - i) / 2;
                let off = wander(seed ^ n as u32, i as u32, 13, amp).clamp(-room, room);
                let mut to = (a.0 + dx * i / len.max(1), a.1 + dy * i / len.max(1));
                if dx.abs() > dy.abs() {
                    to.1 += off;
                } else {
                    to.0 += off;
                }
                loop {
                    let (x, y) = (at.0 as u32, at.1 as u32);
                    self.road(Rect::new(x, y, x + width - 1, y + width - 1));
                    if at == to {
                        break;
                    }
                    if (to.0 - at.0).abs() >= (to.1 - at.1).abs() {
                        at.0 += (to.0 - at.0).signum();
                    } else {
                        at.1 += (to.1 - at.1).signum();
                    }
                }
            }
        }
    }

    /// Turns ground that is narrower than 3 x 3 into what stands beside it, so that no ground is a sliver.
    pub fn fill_slivers(&mut self) {
        // Ground opened beside a protected cell is not filled again, so this ends.
        let mut kept = self.frozen.clone();
        loop {
            let ground =
                |c: &Canvas, x: u32, y: u32| c.get(x, y) != c.rock && c.get(x, y) != c.water;
            let block = |c: &Canvas, x: u32, y: u32| {
                x >= 1
                    && y >= 1
                    && x + 1 < c.w
                    && y + 1 < c.h
                    && (y - 1..=y + 1).all(|j| (x - 1..=x + 1).all(|i| ground(c, i, j)))
            };
            let mut fill = Vec::new();
            for y in 0..self.h {
                for x in 0..self.w {
                    if !ground(self, x, y) || kept[(y * self.w + x) as usize] {
                        continue;
                    }
                    let near = (y.saturating_sub(1)..=(y + 1).min(self.h - 1)).flat_map(|j| {
                        (x.saturating_sub(1)..=(x + 1).min(self.w - 1)).map(move |i| (i, j))
                    });
                    if near.clone().any(|(i, j)| block(self, i, j)) {
                        continue;
                    }
                    let what = near
                        .map(|(i, j)| self.get(i, j))
                        .find(|&t| t == self.rock || t == self.water);
                    if let Some(what) = what {
                        fill.push((x, y, what));
                    }
                }
            }
            // A protected cell cannot be filled: ground is opened beside it instead.
            let mut open = Vec::new();
            for y in 1..self.h - 1 {
                for x in 1..self.w - 1 {
                    if !kept[(y * self.w + x) as usize] || !ground(self, x, y) {
                        continue;
                    }
                    let held = (y - 1..=y + 1).any(|j| (x - 1..=x + 1).any(|i| block(self, i, j)));
                    if held {
                        continue;
                    }
                    let shut = |&(i, j): &(u32, u32)| {
                        (j.saturating_sub(1)..=(j + 1).min(self.h - 1))
                            .flat_map(|v| {
                                (i.saturating_sub(1)..=(i + 1).min(self.w - 1)).map(move |u| (u, v))
                            })
                            .filter(|&(u, v)| !ground(self, u, v))
                            .collect::<Vec<_>>()
                    };
                    let best = (y - 1..=y + 1)
                        .flat_map(|j| (x - 1..=x + 1).map(move |i| (i, j)))
                        .filter(|&(i, j)| i >= 1 && j >= 1 && i + 1 < self.w && j + 1 < self.h)
                        .map(|c| shut(&c))
                        .filter(|s| s.iter().all(|&(u, v)| !self.is_frozen(u, v)))
                        .min_by_key(Vec::len);
                    open.extend(best.unwrap_or_default());
                }
            }
            if fill.is_empty() && open.is_empty() {
                return;
            }
            for (x, y) in open {
                self.put(x, y, self.grass);
                let (mx, my) = self.symmetry.image(self.w, self.h, (x, y));
                kept[(y * self.w + x) as usize] = true;
                kept[(my * self.w + mx) as usize] = true;
            }
            for (x, y, what) in fill {
                self.put(x, y, what);
            }
        }
    }

    pub fn rect(&mut self, r: Rect, terrain: u8) {
        for y in r.y0..=r.y1 {
            for x in r.x0..=r.x1 {
                self.put(x, y, terrain);
            }
        }
    }

    pub fn disc(&mut self, d: Disc, terrain: u8) {
        for y in 0..self.h {
            for x in 0..self.w {
                if d.contains(x, y) {
                    self.put(x, y, terrain);
                }
            }
        }
    }

    /// An ore field: ore on the grass cells of the disc only.
    pub fn ore_field(&mut self, d: Disc) {
        for y in 0..self.h {
            for x in 0..self.w {
                if d.contains(x, y) && self.get(x, y) == self.grass {
                    self.put(x, y, self.ore);
                }
            }
        }
    }

    /// A road over the rectangle; where it crosses water it is a bridge.
    pub fn road(&mut self, r: Rect) {
        for y in r.y0..=r.y1 {
            for x in r.x0..=r.x1 {
                if x >= self.w || y >= self.h {
                    continue;
                }
                let over = self.get(x, y);
                if over == self.water || over == self.bridge {
                    self.put(x, y, self.bridge);
                } else {
                    self.put(x, y, self.road);
                }
            }
        }
    }

    /// The finished map: flat, one material, one sample per metre (four per cell side).
    pub fn into_map(self) -> Map {
        let (mw, mh) = (self.w * 4, self.h * 4);
        let layer = TerrainLayer::new(self.w, self.h, self.ids).expect("w x h ids");
        Map::from_parts(
            mw,
            mh,
            0.0,
            vec!["grass".to_string()],
            vec![0; ((mw + 1) * (mh + 1)) as usize],
            vec![0; (mw * mh) as usize],
        )
        .expect("a valid flat map")
        .with_terrain(layer, &self.types)
        .expect("a valid layer")
    }
}
