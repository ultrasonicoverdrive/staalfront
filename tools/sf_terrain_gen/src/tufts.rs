//! The tuft atlas (WP11.12r r2): `assets/terrain/tufts/tufts.png`, cards of grass blades and small
//! stone clusters the engine package 11.11j2 scatters over the grass. RGBA8 sRGB, straight alpha;
//! each cell a square of `cell` texels with a clear border of `border` texels, the transparent
//! texels holding the cell's mean colour (so a filter tap at an edge does not pull in black).
//!
//! Integer only, like the tiles. Blades are tapered curves in fixed point (Q8 texels), drawn in
//! index order (no sort), dark at the root and light at the tip, then shifted onto the tint target:
//! the measured mean of the ground's tile, `lift_pct` lighter. Stones take the stone layer's tints.

use std::fmt::Write as _;

use serde::Deserialize;
use sf_fx_gen::image::Image;
use sf_fx_gen::noise::{hash, isqrt};

use crate::config::{Config, TuftCellCfg, TuftKind};
use crate::manifest::means;
use crate::tile::Tile;

/// The atlas file name and the manifest's, inside `assets/terrain/tufts`.
pub const ATLAS_FILE: &str = "tufts.png";
pub const MANIFEST_FILE: &str = "tufts_manifest.ron";

/// One drawn cell, with the numbers the manifest and the tests read.
#[derive(Clone, Debug)]
pub struct Placed {
    pub name: String,
    pub kind: TuftKind,
    /// The inner rect in atlas texels: x, y, w, h (the clear border lies around it).
    pub rect: (u32, u32, u32, u32),
    /// The atlas row of the ground line (the roots, the stones' feet): the last row of the rect.
    pub root_v: u32,
    /// The weight of the card's top vertices in the sway (percent; grass 100, stones 0).
    pub sway_top_pct: u32,
    /// Texels of the rect with alpha >= 128, percent.
    pub coverage_pct: u32,
    /// The colour the opaque texels are shifted onto (grass kinds), sRGB.
    pub target: Option<[u8; 3]>,
}

/// The atlas and its cells.
#[derive(Clone, Debug)]
pub struct Atlas {
    pub image: Image,
    pub cells: Vec<Placed>,
}

/// The tint targets: the measured means of the two grass tiles, `lift_pct` lighter, and the
/// stone layer's tints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tints {
    pub green: [u8; 3],
    pub dry: [u8; 3],
    pub stones: [[u8; 3]; 3],
}

fn lift(c: [u8; 3], pct: u32) -> [u8; 3] {
    c.map(|v| (u32::from(v) * (100 + pct) / 100).min(255) as u8)
}

/// The tint targets of a config from its rendered tiles.
///
/// # Panics
/// When the config lacks the grass or stone layers (its check rejects that).
pub fn tints(config: &Config, tiles: &[Tile]) -> Tints {
    let mean_of = |name: &str| {
        let t = tiles.iter().find(|t| t.name == name).expect("layer");
        means(&t.albedo).0
    };
    let stone = config
        .layers
        .iter()
        .find(|l| l.name == "stone_pebbles")
        .expect("stone layer");
    let p = config.tufts.lift_pct;
    Tints {
        green: lift(mean_of("grass_green"), p),
        dry: lift(mean_of("grass_dry"), p),
        stones: [stone.tints[0], stone.tints[1], stone.tints[2]],
    }
}

/// A random value of a cell's item `i`, field `k`, in `0..n`.
fn rnd(seed: u32, i: u32, k: i32, n: i32) -> i32 {
    ((hash(seed, i as i32, k, 0x7F) >> 8) % n.max(1) as u32) as i32
}

/// A cell being drawn: colour and alpha (0..=255) per texel of a `side` x `side` square.
struct Canvas {
    side: i32,
    /// The rect texels may be drawn in: x0, y0, x1, y1 (exclusive).
    clip: (i32, i32, i32, i32),
    rgb: Vec<[i32; 3]>,
    a: Vec<i32>,
}

impl Canvas {
    fn new(side: u32, border: u32) -> Self {
        let s = side as i32;
        let b = border as i32;
        Self {
            side: s,
            clip: (b, b, s - b, s - b),
            rgb: vec![[0; 3]; (side * side) as usize],
            a: vec![0; (side * side) as usize],
        }
    }

    /// Paint one texel with coverage `cov` (0..=256) of colour `c`, over what is there.
    fn paint(&mut self, x: i32, y: i32, cov: i32, c: [i32; 3]) {
        let (x0, y0, x1, y1) = self.clip;
        if cov <= 0 || x < x0 || y < y0 || x >= x1 || y >= y1 {
            return;
        }
        let i = (y * self.side + x) as usize;
        let src = cov.min(256) * 255 / 256;
        let dst = self.a[i];
        let keep = dst * (255 - src) / 255;
        let out = src + keep;
        if out == 0 {
            return;
        }
        // Straight alpha "over": the new colour weighs src, the old one what shows through.
        for (o, n) in self.rgb[i].iter_mut().zip(c) {
            *o = (n * src + *o * keep) / out;
        }
        self.a[i] = out;
    }
}

/// The shape of one blade, Q8 texels.
struct Blade {
    /// Root position.
    rx: i32,
    ry: i32,
    /// Height in texels and root width (Q8).
    h: i32,
    w: i32,
    /// Sideways offset of the tip, and how much of it comes late (Q12: 0 = straight lean,
    /// 4096 = all in the upper part, a curve).
    lean: i32,
    bend: i32,
}

fn blade(cv: &mut Canvas, b: &Blade, root: [i32; 3], tip: [i32; 3]) {
    for t in 0..b.h {
        // s: 0 at the root, 4096 at the tip.
        let s = t * 4096 / b.h.max(1);
        let curve = (s * (4096 - b.bend) + ((s * s) >> 12) * b.bend) >> 12;
        let xc = b.rx + ((b.lean * curve) >> 12);
        // Half width, Q8; never under a third of a texel so the tip stays visible.
        let hw = (((b.w / 2) * (4096 - s)) >> 12).max(85);
        let y = (b.ry >> 8) - t;
        let col = [0, 1, 2].map(|k| root[k] + (((tip[k] - root[k]) * s) >> 12));
        let (xa, xb) = ((xc - hw - 256) >> 8, (xc + hw + 256) >> 8);
        for x in xa..=xb {
            let d = (x * 256 + 128 - xc).abs();
            // Coverage: full inside the half width, falling to 0 over one texel at the edge.
            cv.paint(x, y, hw + 128 - d, col);
        }
    }
}

/// One stone: a dome `a` texels half wide and `hp` texels tall standing on row `yb`.
fn stone(cv: &mut Canvas, cx: i32, yb: i32, a: i32, hp: i32, tint: [u8; 3], shade: i32) {
    let (a, hp) = (a.max(2), hp.max(2));
    let (a64, h64) = (i64::from(a), i64::from(hp));
    let big = a64.max(h64);
    for y in (yb - hp)..=yb {
        for x in (cx - a - 1)..=(cx + a + 1) {
            let (dx, dy) = (i64::from(x - cx), i64::from(y - yb));
            // r: the ellipse radius of the texel, Q8 (256 = on the edge).
            let r = isqrt(((dx * dx * h64 * h64 + dy * dy * a64 * a64) << 16) as u64) as i64
                / (a64 * h64);
            // Distance inside the edge, Q8 texels, approximately.
            let edge = ((256 - r) * big) as i32;
            // Lighter on top and toward the upper left, darker at the foot.
            let up = i64::from(yb - y) * 4096 / h64;
            let side = (-dx * 4096 / a64).clamp(-4096, 4096);
            let lum = 3000 + ((up * 1200) >> 12) as i32 + ((side * 300) >> 12) as i32 + shade;
            let col = tint.map(|v| i32::from(v) * lum / 4096);
            cv.paint(x, y, edge + 128, col);
        }
    }
}

/// Move every opaque texel's colour by one offset so the alpha-weighted mean equals `target`.
fn shift_onto(cv: &mut Canvas, target: [i32; 3]) {
    let (mut sum, mut wsum) = ([0i64; 3], 0i64);
    for (c, &a) in cv.rgb.iter().zip(&cv.a) {
        for k in 0..3 {
            sum[k] += i64::from(c[k]) * i64::from(a);
        }
        wsum += i64::from(a);
    }
    if wsum == 0 {
        return;
    }
    let off = [0, 1, 2].map(|k| target[k] - (sum[k] / wsum) as i32);
    for (c, &a) in cv.rgb.iter_mut().zip(&cv.a) {
        if a > 0 {
            for k in 0..3 {
                c[k] += off[k];
            }
        }
    }
}

fn draw_cell(c: &TuftCellCfg, side: u32, border: u32, t: &Tints) -> (Canvas, Option<[u8; 3]>) {
    let mut cv = Canvas::new(side, border);
    let s = side as i32;
    let inner = s - 2 * border as i32;
    let root_y = s - border as i32 - 1;
    let mid = s * 128;
    let half = inner * 128;
    // Texels per metre along each axis of the card.
    let ppx = inner * 1000 / c.world_mm.0 as i32;
    let ppy = inner * 1000 / c.world_mm.1 as i32;
    let (s0, s1) = (c.size_mm.0 as i32, c.size_mm.1 as i32);
    let (w0, w1) = (c.width.0 as i32, c.width.1 as i32);
    let spread = half * c.spread_pct as i32 / 100;
    match c.kind {
        TuftKind::Grass | TuftKind::Dry => {
            let dry_share = if c.kind == TuftKind::Dry {
                100
            } else {
                c.dry_pct as i32
            };
            let green = t.green.map(i32::from);
            let dry = t.dry.map(i32::from);
            for i in 0..c.count {
                // Roots crowd toward the middle: the mean of two uniform values.
                let u = rnd(c.seed, i, 0, 2049) + rnd(c.seed, i, 1, 2049) - 2048;
                let rx = mid + ((spread * u) >> 11);
                let h_mm = s0 + rnd(c.seed, i, 2, s1 - s0 + 1);
                // Lean outward from the middle, more for the outer blades, plus a random part.
                let lean_max = h_mm * ppy / 1000 * 256 * c.lean_pct as i32 / 100;
                let out = (rx - mid) * 256 / half.max(1);
                let lean = ((lean_max * out) >> 8) * 2 / 3
                    + ((lean_max * (rnd(c.seed, i, 4, 2049) - 1024)) >> 11);
                let b = Blade {
                    rx,
                    ry: root_y * 256 + 128,
                    h: (h_mm * ppy / 1000).max(4),
                    w: w0 * 256 + rnd(c.seed, i, 3, (w1 - w0) * 256 + 1),
                    lean,
                    bend: 1024 + rnd(c.seed, i, 5, 2049),
                };
                let base = if rnd(c.seed, i, 6, 100) < dry_share {
                    dry
                } else {
                    green
                };
                // Each blade a shade of its own; dark at the root, light at the tip.
                let own = 3600 + rnd(c.seed, i, 7, 1025);
                let root = base.map(|v| v * own / 4096 * 70 / 100);
                let tip = base.map(|v| v * own / 4096 * 125 / 100);
                blade(&mut cv, &b, root, tip);
            }
            // Shift the opaque colours onto the target: the mix of green and dry, lifted.
            let target =
                [0, 1, 2].map(|k| (green[k] * (100 - dry_share) + dry[k] * dry_share) / 100);
            shift_onto(&mut cv, target);
            (cv, Some(target.map(|v| v.clamp(0, 255) as u8)))
        }
        TuftKind::Stones => {
            for i in 0..c.count {
                let u = rnd(c.seed, i, 0, 2049) + rnd(c.seed, i, 1, 2049) - 2048;
                let cx = (mid + ((spread * u) >> 11)) >> 8;
                let w_mm = s0 + rnd(c.seed, i, 2, s1 - s0 + 1);
                let a = w_mm * ppx / 2000;
                let hp = w_mm * (w0 + rnd(c.seed, i, 3, w1 - w0 + 1)) / 100 * ppy / 1000;
                let tint = t.stones[rnd(c.seed, i, 4, 3) as usize];
                let shade = rnd(c.seed, i, 5, 601) - 300;
                stone(&mut cv, cx, root_y, a, hp, tint, shade);
            }
            (cv, None)
        }
    }
}

/// Draw the atlas: the cells in config order, row by row.
pub fn build(config: &Config, t: &Tints) -> Atlas {
    let tc = &config.tufts;
    let mut image = Image::new(tc.size.0, tc.size.1, [0; 4]);
    let cols = tc.size.0 / tc.cell;
    let mut cells = Vec::new();
    for (i, c) in tc.cells.iter().enumerate() {
        let (cx, cy) = ((i as u32 % cols) * tc.cell, (i as u32 / cols) * tc.cell);
        let (cv, target) = draw_cell(c, tc.cell, tc.border, t);
        // The mean colour of the opaque texels fills the transparent ones (straight-alpha bleed).
        let (mut sum, mut wsum) = ([0i64; 3], 0i64);
        for (col, &a) in cv.rgb.iter().zip(&cv.a) {
            for k in 0..3 {
                sum[k] += i64::from(col[k].clamp(0, 255)) * i64::from(a);
            }
            wsum += i64::from(a);
        }
        let fill = [0, 1, 2].map(|k| (sum[k] / wsum.max(1)) as u8);
        let mut covered = 0u32;
        for y in 0..tc.cell {
            for x in 0..tc.cell {
                let i = (y * tc.cell + x) as usize;
                let a = cv.a[i].clamp(0, 255) as u8;
                let rgb = if a == 0 {
                    fill
                } else {
                    cv.rgb[i].map(|v| v.clamp(0, 255) as u8)
                };
                if a >= 128 {
                    covered += 1;
                }
                image.set(cx + x, cy + y, [rgb[0], rgb[1], rgb[2], a]);
            }
        }
        let b = tc.border;
        let inner = tc.cell - 2 * b;
        cells.push(Placed {
            name: c.name.clone(),
            kind: c.kind,
            rect: (cx + b, cy + b, inner, inner),
            root_v: cy + b + inner - 1,
            sway_top_pct: if c.kind == TuftKind::Stones { 0 } else { 100 },
            coverage_pct: covered * 100 / (inner * inner),
            target,
        });
    }
    Atlas { image, cells }
}

/// One cell of `tufts_manifest.ron`, as the engine package (j2) deserialises it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CellEntry {
    pub name: String,
    pub kind: TuftKind,
    /// x, y, w, h in atlas texels: the card's picture (a clear border lies around it).
    pub rect: (u32, u32, u32, u32),
    /// The card's size in the world, millimetres (width, height).
    pub world_mm: (u32, u32),
    /// The atlas row of the ground line: the card's bottom edge stands on the ground there.
    pub root_v: u32,
    /// The sway weight of the card's top vertices, percent (root vertices always 0).
    pub sway_top_pct: u32,
    /// Texels of the rect with alpha >= 128 at level 0, percent. Plain box mips thin the blades
    /// out; j2 rescales alpha per level to keep this.
    pub coverage_pct: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TuftManifest {
    pub file: String,
    pub size: (u32, u32),
    pub cells: Vec<CellEntry>,
}

fn kind_name(k: TuftKind) -> &'static str {
    match k {
        TuftKind::Grass => "Grass",
        TuftKind::Dry => "Dry",
        TuftKind::Stones => "Stones",
    }
}

/// The manifest as RON text, written by hand so the bytes are fixed.
pub fn to_ron(config: &Config, atlas: &Atlas) -> String {
    let mut s = String::new();
    s.push_str(
        "// Written by `cargo run -p sf_terrain_gen` from assets/config/terrain_gen.ron: do not edit.\n\
         // tufts.png: RGBA8 sRGB, straight alpha, colour bled into the transparent texels. rect: x, y, w, h in\n\
         // texels; root_v: the atlas row of the ground line; sway_top_pct: weight of the top vertices in the sway.\n(\n",
    );
    let _ = writeln!(
        s,
        "    file: \"{ATLAS_FILE}\",\n    size: ({}, {}),\n    cells: [",
        atlas.image.w, atlas.image.h
    );
    for (c, p) in config.tufts.cells.iter().zip(&atlas.cells) {
        let _ = writeln!(
            s,
            "        (name: \"{}\", kind: {}, rect: ({}, {}, {}, {}), world_mm: ({}, {}), root_v: {}, sway_top_pct: {}, coverage_pct: {}),",
            p.name,
            kind_name(p.kind),
            p.rect.0,
            p.rect.1,
            p.rect.2,
            p.rect.3,
            c.world_mm.0,
            c.world_mm.1,
            p.root_v,
            p.sway_top_pct,
            p.coverage_pct
        );
    }
    s.push_str("    ],\n)\n");
    s
}

/// The files of `assets/terrain/tufts`: (file name, bytes).
pub fn files_of(config: &Config, atlas: &Atlas) -> Vec<(String, Vec<u8>)> {
    vec![
        (ATLAS_FILE.to_owned(), atlas.image.to_png()),
        (MANIFEST_FILE.to_owned(), to_ron(config, atlas).into_bytes()),
    ]
}
