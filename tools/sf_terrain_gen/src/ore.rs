//! The ore ground (WP11.11j4a): broken orange stones lying in ragged strands on a rust-brown crust, as
//! one seamless tile. Every stone is a small faceted solid (a tilted top, steep sides and bevels: the
//! minimum of a few planes) with a **rank**: the shader shows a stone while the fill of the field is above
//! its rank, so a field that empties loses whole stones and the others stay where they are.
//!
//! Integer only, like the other tiles. The tile is drawn at twice its side and averaged down in linear
//! light, so facet edges are smooth. Lengths are Q8 millimetres unless a name says otherwise.
//!
//! Since WP11.18c3 the same hand draws the packed earth of the road, the slabs of rock and the trodden soil: a
//! `GroundCfg` each, with pressed boot marks, roots, damp hollows and stones of another kind as extras. The ore uses
//! none of them and is what it was, byte for byte.

use sf_fx_gen::image::Image;
use sf_fx_gen::noise::{Wrap, fbm3, hash, isqrt, smoothstep};

use crate::config::{Config, GroundCfg};
use crate::light::{to_linear, to_srgb};
use crate::tile::{Tile, grade, luma};

/// The tile is drawn this many times finer than it is written.
const SS: u32 = 2;
/// Nothing lies on this fine texel: bare crust.
const BED: u32 = u32::MAX;
const ONE: i32 = 4096;

/// The two images of the ore ground and what was measured while drawing them.
#[derive(Clone, Debug)]
pub struct OreTile {
    /// `albedo`: RGB = colour, A = height. `nr`: normal x and z, roughness, **A = rank** (0 = the last to
    /// go, 255 = the first; the share of the tile with a rank under `r` is `r / 255`).
    pub tile: Tile,
    /// Mean colour (linear mean as sRGB) of the texels that are orange stone, and their share, percent.
    pub stone_mean: [u8; 3],
    pub stone_pct: u32,
    /// From the lowest to the highest point, millimetres.
    pub relief_mm: u32,
}

fn mul(a: i32, b: i32) -> i32 {
    ((i64::from(a) * i64::from(b)) >> 12) as i32
}

fn pct(p: i32) -> i32 {
    p * ONE / 100
}

/// Q12 smoothstep of `v` between `lo` and `hi`.
fn step(lo: i32, hi: i32, v: i32) -> i32 {
    smoothstep(((i64::from(v - lo) << 12) / i64::from((hi - lo).max(1))).clamp(0, 4096) as i32)
}

/// The unit vector (Q12) of an angle in Q12 turns: a rational sine (Bhaskara), brought to length one.
pub fn direction(turn: i32) -> (i32, i32) {
    let half_sine = |t: i64| {
        // sin(pi t) for t in 0..=1 (Q12): 16 t (1 - t) / (5 - 4 t (1 - t)).
        let p = t * (4096 - t);
        ((16 * p) << 12) / ((5 << 24) - 4 * p)
    };
    let sine = |t: i32| {
        let t = i64::from(t.rem_euclid(4096)) * 2;
        if t < 4096 {
            half_sine(t)
        } else {
            -half_sine(t - 4096)
        }
    };
    let (c, s) = (sine(turn + 1024), sine(turn));
    let len = isqrt((c * c + s * s) as u64).max(1) as i64;
    (((c << 12) / len) as i32, ((s << 12) / len) as i32)
}

/// Periodic noise of `cells` lattice cells across a tile of `side` texels, Q12.
fn noise(seed: u32, x: i64, y: i64, side: i64, cells: i32, octaves: u32) -> i32 {
    let at = |v: i64| ((2 * v + 1) * i64::from(cells) * 128 / side) as i32;
    fbm3(seed, at(x), at(y), 0, octaves, Wrap { x: cells, y: cells })
}

/// Three box blurs (close to a Gaussian of standard deviation `r`), wrapping at the edges.
fn blur(field: &[i32], side: usize, r: usize) -> Vec<i32> {
    let mut a = field.to_vec();
    let mut b = vec![0i32; a.len()];
    let n = (2 * r + 1) as i64;
    for _ in 0..3 {
        // Along x into `b`, then along y back into `a`.
        for y in 0..side {
            let row = &a[y * side..(y + 1) * side];
            let mut sum: i64 = (0..2 * r + 1)
                .map(|k| i64::from(row[(k + side - r) % side]))
                .sum();
            for x in 0..side {
                b[y * side + x] = (sum / n) as i32;
                sum += i64::from(row[(x + r + 1) % side]) - i64::from(row[(x + side - r) % side]);
            }
        }
        for x in 0..side {
            let at = |y: usize| i64::from(b[(y % side) * side + x]);
            let mut sum: i64 = (0..2 * r + 1).map(|k| at(k + side - r)).sum();
            for y in 0..side {
                a[y * side + x] = (sum / n) as i32;
                sum += at(y + r + 1) - at(y + side - r);
            }
        }
    }
    a
}

/// The value under which `share` percent of the (Q12) field lies.
fn quantile(field: &[i32], share: u32) -> i32 {
    let mut bins = [0u32; 4097];
    for &v in field {
        bins[v.clamp(0, 4096) as usize] += 1;
    }
    let want = field.len() as u64 * u64::from(share) / 100;
    let mut seen = 0u64;
    for (v, &n) in bins.iter().enumerate() {
        seen += u64::from(n);
        if seen > want {
            return v as i32;
        }
    }
    4096
}

/// A colour in linear light, 0..=65535.
type Lin = [i32; 3];

fn lin(c: [u8; 3]) -> Lin {
    c.map(|v| to_linear(v) as i32)
}

fn mix(a: Lin, b: Lin, w: i32) -> Lin {
    let w = i64::from(w.clamp(0, ONE));
    [0, 1, 2].map(|k| a[k] + ((i64::from(b[k] - a[k]) * w) >> 12) as i32)
}

/// A point of a colour ramp, `t` Q12 from its first to its last colour.
fn ramp(colours: &[Lin], t: i32) -> Lin {
    let t = t.clamp(0, ONE) * (colours.len() as i32 - 1);
    let i = (t >> 12).min(colours.len() as i32 - 2);
    mix(colours[i as usize], colours[i as usize + 1], t - (i << 12))
}

/// A plane of a stone in its own frame: `c - x * nx - y * ny`, all Q12 of the radius.
#[derive(Clone, Copy, Debug)]
struct Plane {
    c: i32,
    nx: i32,
    ny: i32,
}

/// One stone.
#[derive(Clone, Debug)]
struct Stone {
    /// Radius, Q8 mm, and the middle, Q8 fine texels.
    r: i64,
    cx: i64,
    cy: i64,
    /// Orange, not crust.
    ore: bool,
    /// In the colours of the grey ramp.
    grey: bool,
    class: usize,
    /// Q12 draws of its own.
    rank: i32,
    tone: i32,
    index: u32,
}

/// The `k`-th Q12 draw of stone `i`.
fn draw(seed: u32, i: u32, k: i32) -> i32 {
    (hash(seed ^ 0x0_5EED, i as i32, k, 3) >> 20) as i32
}

/// The planes of a stone: a tilted top, 5 to 7 steep sides and a bevel over about half of them.
fn planes(seed: u32, s: &Stone, tilt: i32, out: &mut Vec<Plane>) {
    let mut k = 16;
    let mut next = || {
        k += 1;
        draw(seed, s.index, k)
    };
    out.clear();
    let (c, sn) = direction(next());
    let tilt = pct(tilt);
    out.push(Plane {
        c: ONE,
        nx: mul(c, tilt),
        ny: mul(sn, tilt),
    });
    let sides = 5 + next() * 3 / 4096;
    for i in 0..sides {
        let turn = (i * ONE + mul(next(), pct(75))) / sides;
        let (c, sn) = direction(turn);
        let d = pct(72) + mul(next(), pct(30));
        let k = pct(160) + mul(next(), pct(160));
        out.push(Plane {
            c: mul(d, k),
            nx: mul(c, k),
            ny: mul(sn, k),
        });
        if next() < pct(60) {
            let k = pct(55) + mul(next(), pct(40));
            let top = pct(62) + mul(next(), pct(35));
            out.push(Plane {
                c: top + mul(mul(d, pct(55)), k),
                nx: mul(c, k),
                ny: mul(sn, k),
            });
        }
    }
}

/// Every stone of the tile: placed where its class may lie, largest first.
fn place(cfg: &GroundCfg, strand: &[i32], cut: i32, side: i64) -> Vec<Stone> {
    let mut stones = Vec::new();
    let mut index = 0u32;
    for (class, c) in cfg.stones.iter().enumerate() {
        let (mut placed, mut tries) = (0, 0);
        while placed < c.count && tries < c.count * 12 {
            tries += 1;
            index += 1;
            let d = |k| draw(cfg.seed, index, k);
            let (cx, cy) = (
                i64::from(d(0)) * side * 256 / 4096 + 128,
                i64::from(d(1)) * side * 256 / 4096 + 128,
            );
            let f = strand[((cy >> 8) % side * side + (cx >> 8) % side) as usize];
            let inside = f > cut;
            // Large stones keep to the heart of a strand; of the others some lie in the bed.
            if f <= cut + pct(c.heart_pct as i32) && d(2) >= pct(c.bed_pct as i32) {
                continue;
            }
            // Big ones are rarer: the draw to the power 3/2.
            let t = d(3);
            let t = mul(t, isqrt((i64::from(t) << 12) as u64) as i32);
            let (r0, r1) = (
                i64::from(c.radius_mm.0) * 256,
                i64::from(c.radius_mm.1) * 256,
            );
            let mut r = r0 + (((r1 - r0) * i64::from(t)) >> 12);
            if !inside {
                r = r * 4 / 5;
            }
            let ore = if inside {
                d(4) >= pct(cfg.crust_stone_pct as i32)
            } else {
                d(4) < pct(cfg.bed_ore_pct as i32)
            };
            stones.push(Stone {
                r,
                cx,
                cy,
                ore,
                class,
                grey: d(10) < pct(c.grey_pct as i32),
                rank: pct(c.rank_pct.0 as i32)
                    + mul(d(5), pct((c.rank_pct.1 - c.rank_pct.0) as i32)),
                tone: d(6),
                index,
            });
            placed += 1;
        }
    }
    stones.sort_by_key(|s| (std::cmp::Reverse(s.r), s.index));
    stones
}

/// Draw the ore ground of a config.
pub fn build(config: &Config) -> OreTile {
    build_ground(config, &config.ore)
}

/// The grounds that lie over the others, in the order of the engine's texture layers: ore, road, rock.
pub fn build_all(config: &Config) -> [OreTile; 3] {
    [&config.ore, &config.road, &config.rock].map(|g| build_ground(config, g))
}

/// The pressed boot marks: a sole and a heel each. Every fine texel gets how deep it is pressed, Q12.
fn prints(cfg: &GroundCfg, side: i64, texel: i64) -> Vec<i32> {
    let mut press = vec![0i32; (side * side) as usize];
    for i in 0..cfg.prints.count {
        let d = |k| draw(cfg.seed ^ 0xB007, i, k);
        let (c, sn) = direction(d(0));
        let (cx, cy) = (i64::from(d(1)) * side / 4096, i64::from(d(2)) * side / 4096);
        let strength = pct(45) + mul(d(3), pct(55));
        // Middle along the foot, half length and half width, mm.
        for (at, long, wide) in [(55i64, 85i64, 50i64), (-85, 38, 36)] {
            let (mx, my) = (
                cx + at * 256 * i64::from(c) / 4096 / texel,
                cy + at * 256 * i64::from(sn) / 4096 / texel,
            );
            let reach = 130 * 256 / texel;
            for y in -reach..=reach {
                for x in -reach..=reach {
                    let along = (x * i64::from(c) + y * i64::from(sn)) * texel / 256 / long;
                    let across = (y * i64::from(c) - x * i64::from(sn)) * texel / 256 / wide;
                    let d = isqrt((along * along + across * across) as u64) as i32;
                    let w = mul(ONE - step(pct(65), pct(130), d), strength);
                    let j = ((my + y).rem_euclid(side) * side + (mx + x).rem_euclid(side)) as usize;
                    press[j] = press[j].max(w);
                }
            }
        }
    }
    press
}

/// Thin roots: how much of a fine texel is root, Q12, highest in its middle.
fn roots(cfg: &GroundCfg, side: i64, texel: i64) -> Vec<i32> {
    let mut root = vec![0i32; (side * side) as usize];
    let r = &cfg.roots;
    for i in 0..r.count {
        let d = |k| draw(cfg.seed ^ 0x2007, i, k);
        let (mut x, mut y) = (i64::from(d(0)) * side / 16, i64::from(d(1)) * side / 16);
        let mut turn = d(2);
        let bend = d(3) - ONE / 2;
        let length =
            i64::from(r.length_mm) * 256 * i64::from(pct(40) + mul(d(4), pct(60))) / 4096 / texel;
        let half = (i64::from(r.width_mm) * 256 / texel).max(2);
        for t in 0..length {
            // It winds, and gets thinner to both ends.
            turn += bend / 160 + (draw(cfg.seed ^ 0x2017, i, (t / 9) as i32) - ONE / 2) / 24;
            let (c, sn) = direction(turn);
            x += i64::from(c) / 16;
            y += i64::from(sn) / 16;
            let thick = half * (4 * t * (length - t)).min(length * length) / (length * length);
            for oy in -half..=half {
                for ox in -half..=half {
                    let far = isqrt(((ox * ox + oy * oy) * 65536) as u64) as i64;
                    let w = (4096 - far * 16 * 2 / (thick + 1)).clamp(0, 4096) as i32;
                    let j = (((y >> 8) + oy).rem_euclid(side) * side
                        + ((x >> 8) + ox).rem_euclid(side)) as usize;
                    root[j] = root[j].max(w);
                }
            }
        }
    }
    root
}

/// The longest sideways part of a normal of the soil, of 127.
const MAX_TILT: i64 = 108;

/// Take the slow light and dark out of a tile that is laid without another offset: a blotch of a metre is seen again
/// every 4 m. Every metre gets the light of the whole tile, blended between the middles of the metres; what is smaller stays.
fn even_out(config: &Config, img: &mut Image) {
    let n = config.side as usize;
    let block = n * 1000 / config.tile_mm as usize;
    let blocks = n / block;
    // Blending leaves a part of a blotch, so a few rounds.
    for _ in 0..4 {
        let mut light = vec![0i64; blocks * blocks];
        for (i, t) in img.rgba.chunks_exact(4).enumerate() {
            let (x, y) = (i % n / block, i / n / block);
            light[y * blocks + x] += i64::from(luma([t[0], t[1], t[2]].map(i32::from)));
        }
        let whole = light.iter().sum::<i64>() / (blocks * blocks) as i64;
        // Q12 factor of every block.
        let gain: Vec<i64> = light.iter().map(|l| whole * 4096 / (*l).max(1)).collect();
        for (i, t) in img.rgba.chunks_exact_mut(4).enumerate() {
            // The place among the middles of the blocks, in halves of a texel.
            let at = |v: usize| {
                let p = 2 * v + 1 + (2 * n - block);
                (p / (2 * block) % blocks, (p % (2 * block)) as i64)
            };
            let ((x0, fx), (y0, fy)) = (at(i % n), at(i / n));
            let (x1, y1) = ((x0 + 1) % blocks, (y0 + 1) % blocks);
            let full = 2 * block as i64;
            let row = |y: usize| gain[y * blocks + x0] * (full - fx) + gain[y * blocks + x1] * fx;
            let g = (row(y0) * (full - fy) + row(y1) * fy) / (full * full);
            for v in &mut t[..3] {
                *v = ((i64::from(*v) * g + 2048) / 4096).clamp(0, 255) as u8;
            }
        }
    }
}

/// The trodden soil of a layer: the ground `soil` of the config, graded onto the layer's own mean, contrast and height.
pub fn build_soil(config: &Config, l: &crate::config::LayerCfg) -> Tile {
    let mut ground = config.soil.clone();
    ground.grade = Some(crate::config::GradeCfg {
        mean: l.mean,
        contrast: l.contrast,
    });
    let mut tile = build_ground(config, &ground).tile;
    let (lo, hi) = (u32::from(l.height.0), u32::from(l.height.1));
    for t in tile.albedo.rgba.chunks_exact_mut(4) {
        t[3] = (lo + (hi - lo) * u32::from(t[3]) / 255) as u8;
    }
    // A layer has no ranks: metal, 0. And no needles: a slope of at most 60 degrees.
    for t in tile.nr.rgba.chunks_exact_mut(4) {
        t[3] = 0;
        let (x, y) = (i64::from(t[0]) - 128, i64::from(t[1]) - 128);
        let long = isqrt((x * x + y * y) as u64) as i64;
        if long > MAX_TILT {
            t[0] = (128 + x * MAX_TILT / long) as u8;
            t[1] = (128 + y * MAX_TILT / long) as u8;
        }
    }
    even_out(config, &mut tile.albedo);
    tile
}

/// Draw one ground.
pub fn build_ground(config: &Config, cfg: &GroundCfg) -> OreTile {
    let n = config.side;
    let m = (n * SS) as usize;
    let mi = m as i64;
    let texels = m * m;
    // Q8 mm of one fine texel.
    let texel = i64::from(config.tile_mm) * 256 / mi;
    let field = |f: &dyn Fn(i64, i64) -> i32| -> Vec<i32> {
        (0..texels as i64).map(|i| f(i % mi, i / mi)).collect()
    };
    let fbm = |salt: u32, cells: i32, octaves: u32| {
        field(&|x, y| noise(cfg.seed ^ (salt * 0x101), x, y, mi, cells, octaves))
    };

    // The strands: two sizes of noise, bent by a third.
    let bend = i64::from(cfg.strand_bend_pct) * mi / 100;
    let (c0, c1) = (cfg.strand_cells.0 as i32, cfg.strand_cells.1 as i32);
    let strand = field(&|x, y| {
        let w = |salt| i64::from(noise(cfg.seed ^ salt, x, y, mi, 6, 2) - ONE / 2) * bend / 4096;
        let (x, y) = (x + w(0x901), y + w(0x911));
        (noise(cfg.seed ^ 0x921, x, y, mi, c0, 1) * 66
            + noise(cfg.seed ^ 0x931, x, y, mi, c1, 1) * 34)
            / 100
    });
    let cut = quantile(&strand, 100 - cfg.strand_pct);
    let core: Vec<i32> = strand
        .iter()
        .map(|&f| step(cut - pct(2), cut + pct(24), f))
        .collect();

    // The crust floor: low lumps, and the strands as low ridges.
    let ridge = blur(&core, m, 14 * SS as usize);
    let (lumps, bits) = (fbm(11, 8, 4), fbm(21, 40, 2));
    let base: Vec<i32> = (0..texels)
        .map(|i| {
            mul(lumps[i], cfg.floor_mm.0 as i32 * 256)
                + mul(bits[i], cfg.floor_mm.1 as i32 * 256)
                + mul(ridge[i], cfg.ridge_mm as i32 * 256)
        })
        .collect();
    drop((lumps, bits, ridge));

    // The stones, from the largest to the smallest, each where it is the highest thing.
    let mut stones = place(cfg, &strand, cut, mi);
    drop(strand);
    let mut height = base.clone();
    let mut own = vec![BED; texels];
    let mut facet = vec![0i32; texels];
    let mut edge = vec![0i32; texels];
    let mut set = Vec::new();
    for i in 0..stones.len() {
        let s = stones[i].clone();
        let class = &cfg.stones[s.class];
        planes(cfg.seed, &s, class.tilt_pct as i32, &mut set);
        let shades: Vec<i32> = (0..set.len() as i32)
            .map(|k| draw(cfg.seed, s.index, 100 + k))
            .collect();
        let (c, sn) = direction(draw(cfg.seed, s.index, 7) / 2);
        // Longer than wide by up to `stretch_pct`.
        let long = ONE + mul(draw(cfg.seed, s.index, 8), pct(cfg.stretch_pct as i32));
        let tall = {
            let own = pct(80) + mul(draw(cfg.seed, s.index, 9), pct(40));
            (s.r * i64::from(class.height_pct) / 100 * i64::from(own)) >> 12
        };
        let reach = s.r * 3 / 2 / texel + 2;
        let (x0, y0) = (s.cx >> 8, s.cy >> 8);
        let at = |x: i64, y: i64| (y.rem_euclid(mi) * mi + x.rem_euclid(mi)) as usize;
        // The ground under it, and how high what already lies there is.
        let (mut ground, mut pile, mut count) = (0i64, 0i64, 0i64);
        for y in (y0 - reach..=y0 + reach).step_by(2) {
            for x in (x0 - reach..=x0 + reach).step_by(2) {
                ground += i64::from(base[at(x, y)]);
                pile += i64::from(height[at(x, y)]);
                count += 1;
            }
        }
        let foot = ground / count + (pile - ground) / count * 35 / 100
            - s.r * i64::from(cfg.sink_pct) / 100;
        // It never goes before what it lies on, so no hole opens in a stone under it.
        let under = own[at(x0, y0)];
        if under != BED {
            stones[i].rank = s.rank.min(stones[under as usize].rank);
        }
        // An edge catches the light over about 9 mm on a small stone, 14 on a large one.
        let edge_w = (pct(4) + (10 * 256 * 4096 / s.r) as i32).max(1);
        for y in y0 - reach..=y0 + reach {
            for x in x0 - reach..=x0 + reach {
                let dx = (x * 256 + 128 - s.cx) * texel / 256 * 4096 / s.r;
                let dy = (y * 256 + 128 - s.cy) * texel / 256 * 4096 / s.r;
                let (c, sn) = (i64::from(c), i64::from(sn));
                let px = ((c * dx + sn * dy) / i64::from(long)) as i32;
                let py = ((((c * dy - sn * dx) >> 12) * i64::from(long)) >> 12) as i32;
                let (mut low, mut second, mut which) = (i32::MAX, i32::MAX, 0);
                for (k, p) in set.iter().enumerate() {
                    let h = p.c - mul(px, p.nx) - mul(py, p.ny);
                    if h < low {
                        second = low;
                        low = h;
                        which = k;
                    } else if h < second {
                        second = h;
                    }
                }
                let j = at(x, y);
                let z = (foot + ((tall * i64::from(low)) >> 12)) as i32;
                if low > 0 && z > height[j] {
                    height[j] = z;
                    own[j] = i as u32;
                    facet[j] = shades[which];
                    edge[j] = if low > pct(12) {
                        (ONE - ((i64::from(second - low) << 12) / i64::from(edge_w)).min(4096)
                            as i32)
                            .max(0)
                    } else {
                        0
                    };
                }
            }
        }
    }
    // Chipped faces.
    let chip = fbm(131, 48, 3);
    for i in 0..texels {
        if own[i] != BED {
            height[i] += mul(chip[i] - ONE / 2, cfg.chip_mm as i32 * 256);
        }
    }

    // Boots press what lies there down into the crust; roots lie on top.
    let press = prints(cfg, mi, texel);
    let root = roots(cfg, mi, texel);
    let (deep, thick) = (
        cfg.prints.depth_mm as i32 * 256,
        cfg.roots.width_mm as i32 * 128,
    );
    for i in 0..texels {
        if press[i] > 0 {
            height[i] += mul(base[i] - deep - height[i], press[i]);
            if press[i] > pct(50) {
                own[i] = BED;
            }
        }
        if root[i] > 0 {
            height[i] += mul(thick, root[i]);
        }
    }

    // How dark a gap is: how far the texel lies under the ground round it, at three sizes.
    let mut open = vec![ONE; texels];
    for (r, strength) in [(3usize, 35), (9, 50), (24, 35)] {
        let r = r * SS as usize;
        let round = blur(&height, m, r);
        let scale = r as i64 * texel * 55 / 100;
        for i in 0..texels {
            let deep = i64::from((round[i] - height[i]).max(0)) * i64::from(pct(strength)) / scale;
            open[i] = mul(open[i], (ONE - deep.min(4096) as i32).max(pct(30)));
        }
    }

    // Colour and roughness.
    let stone_ramp: Vec<Lin> = cfg.stone_ramp.iter().map(|&c| lin(c)).collect();
    let crust_ramp: Vec<Lin> = cfg.crust_ramp.iter().map(|&c| lin(c)).collect();
    let (dust, fresh) = (
        lin(cfg.dust),
        *stone_ramp.last().expect("a ramp has colours"),
    );
    let (n1, n2, n3, n4) = (
        fbm(51, 32, 3),
        fbm(61, 96, 2),
        fbm(71, 12, 2),
        fbm(101, 5, 2),
    );
    let half = ONE / 2;
    let grey_ramp: Vec<Lin> = cfg.grey_ramp.iter().map(|&c| lin(c)).collect();
    let damp = if cfg.damp_pct > 0 {
        fbm(151, 9, 4)
    } else {
        Vec::new()
    };
    let root_colour = lin(cfg.roots.color);
    let mut colour = vec![[0i32; 3]; texels];
    let mut rough = vec![0i32; texels];
    for i in 0..texels {
        let deep = (open[i].max(pct(cfg.gap_floor_pct as i32)) as i64) << 12;
        let deep = isqrt(deep as u64) as i32; // the root of the openness ...
        let deep = mul(deep, isqrt((deep as u64) << 12) as i32); // ... to the power 3/4
        let c = if own[i] == BED {
            let g = ramp(
                &crust_ramp,
                pct(5) + mul(n1[i] - pct(25), pct(90)) + mul(n2[i] - half, pct(30)),
            );
            let d = (2 * (n3[i] - pct(45))).clamp(0, ONE);
            rough[i] = pct(88) + mul(n2[i] - half, pct(10));
            mix(g, dust, mul(d, pct(cfg.dust_pct as i32)))
        } else {
            let s = &stones[own[i] as usize];
            if s.ore {
                let t = pct(20 + cfg.stones[s.class].tone_pct)
                    + mul(core[i] - pct(45), pct(cfg.heart_tone_pct as i32))
                    + mul(s.tone, pct(cfg.stone_tone_pct as i32))
                    + mul(facet[i] - pct(35), pct(cfg.facet_tone_pct as i32))
                    + mul(n4[i] - half, pct(20))
                    + mul(n1[i] - half, pct(cfg.mottle_pct as i32));
                let rind = {
                    let own = facet[i] * 7 % ONE;
                    let v = mul(n3[i], pct(55)) + mul(own, pct(45)) + mul(n2[i] - half, pct(10));
                    step(pct(60), pct(72), v)
                };
                let a = mix(
                    ramp(if s.grey { &grey_ramp } else { &stone_ramp }, t),
                    ramp(&crust_ramp, n1[i]),
                    mul(rind, pct(cfg.rind_pct as i32)),
                );
                let glint = mul(
                    mul(edge[i], step(pct(42), pct(68), n1[i])),
                    pct(cfg.edge_pct as i32),
                );
                rough[i] = pct(56) - mul(facet[i], pct(24)) + mul(rind, pct(22));
                mix(a, fresh, glint)
            } else {
                rough[i] = pct(86) + mul(n2[i] - half, pct(10));
                ramp(
                    &crust_ramp,
                    pct(15)
                        + mul(s.tone, pct(45))
                        + mul(facet[i] - half, pct(35))
                        + mul(n1[i] - half, pct(70))
                        + mul(edge[i], pct(20)),
                )
            }
        };
        let mut c = if root[i] > pct(20) { root_colour } else { c };
        if cfg.damp_pct > 0 {
            // Water stays in the low bed and in pressed spots; what stands out of it is damp at most.
            let low = if own[i] == BED { ONE } else { pct(55) };
            let w = mul(step(pct(50), pct(66), damp[i]), low).max(press[i] / 2);
            c = c.map(|v| mul(v, ONE - mul(w, pct(cfg.damp_pct as i32))));
            rough[i] -= mul(w, pct(cfg.damp_pct as i32 / 2));
        }
        colour[i] = c.map(|v| mul(v, deep));
    }

    // The rank: a stone goes as a whole; the bed goes late, but with the stones at its foot.
    let slow = fbm(81, 10, 3);
    let raw: Vec<i32> = (0..texels)
        .map(|i| {
            if own[i] != BED {
                return stones[own[i] as usize].rank;
            }
            let (x, y) = (i as i64 % mi, i as i64 / mi);
            let mut near = i32::MAX;
            for oy in -1..=1 {
                for ox in -1..=1 {
                    let d = 3 * i64::from(SS);
                    let j = own
                        [((y + oy * d).rem_euclid(mi) * mi + (x + ox * d).rem_euclid(mi)) as usize];
                    if j != BED {
                        near = near.min(stones[j as usize].rank);
                    }
                }
            }
            (pct(42) + mul(slow[i], pct(58)))
                .min(near.saturating_add(pct(5)))
                .min(ONE)
        })
        .collect();
    // Spread evenly, so that the share of the tile under a rank is that rank.
    let mut bins = vec![0u64; 4097];
    for &r in &raw {
        bins[r as usize] += 1;
    }
    let mut seen = 0u64;
    let rank_of: Vec<i32> = bins
        .iter()
        .map(|&b| {
            let mid = seen + b / 2;
            seen += b;
            (mid * 255 * 16 / texels as u64) as i32
        })
        .collect();

    // Down to the written side.
    let (low, high) = height
        .iter()
        .fold((i32::MAX, i32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
    let mut albedo = Image::new(n, n, [0; 4]);
    let mut nr = Image::new(n, n, [0; 4]);
    let k = i64::from(SS * SS);
    let (mut stone_sum, mut stone_n) = ([0i64; 3], 0i64);
    for y in 0..n {
        for x in 0..n {
            let (mut c, mut h, mut ro, mut ra, mut nx, mut nz) =
                ([0i64; 3], 0i64, 0i64, 0i64, 0i64, 0i64);
            for dy in 0..SS {
                for dx in 0..SS {
                    let (fx, fy) = (i64::from(x * SS + dx), i64::from(y * SS + dy));
                    let at = |x: i64, y: i64| (y.rem_euclid(mi) * mi + x.rem_euclid(mi)) as usize;
                    let i = at(fx, fy);
                    for ch in 0..3 {
                        c[ch] += i64::from(colour[i][ch]);
                    }
                    if own[i] != BED && stones[own[i] as usize].ore {
                        for ch in 0..3 {
                            stone_sum[ch] += i64::from(colour[i][ch]);
                        }
                        stone_n += 1;
                    }
                    h += i64::from(height[i] - low);
                    ro += i64::from(rough[i]);
                    ra += i64::from(rank_of[raw[i] as usize]);
                    // The slope over two texels, the normal (-sx, -sz, 1) in Q12.
                    let sx = i64::from(height[at(fx + 1, fy)] - height[at(fx - 1, fy)]) * 4096
                        / (2 * texel);
                    let sz = i64::from(height[at(fx, fy + 1)] - height[at(fx, fy - 1)]) * 4096
                        / (2 * texel);
                    let len = isqrt((sx * sx + sz * sz + 4096 * 4096) as u64) as i64;
                    nx -= sx * 4096 / len;
                    nz -= sz * 4096 / len;
                }
            }
            let [r, g, b] = c.map(|v| to_srgb((v / k) as u32));
            let a = (h / k * 255 / i64::from((high - low).max(1))) as u8;
            albedo.set(x, y, [r, g, b, a]);
            // At least 0.2 of the averaged normal points up (the packing rule of the splat tiles).
            let (mut nx, mut nz) = (nx / k, nz / k);
            let flat = isqrt((nx * nx + nz * nz) as u64) as i64;
            let most = 4096 * 97 / 100;
            if flat > most {
                nx = nx * most / flat;
                nz = nz * most / flat;
            }
            let enc = |v: i64| (128 + (v * 127 + 2048 * v.signum()) / 4096).clamp(1, 255) as u8;
            nr.set(
                x,
                y,
                [
                    enc(nx),
                    enc(nz),
                    (ro / k * 255 / 4096).clamp(0, 255) as u8,
                    (ra / k / 16).clamp(0, 255) as u8,
                ],
            );
        }
    }
    if let Some(g) = &cfg.grade {
        let mut cols: Vec<[i32; 3]> = albedo
            .rgba
            .chunks_exact(4)
            .map(|t| [0, 1, 2].map(|k| i32::from(t[k])))
            .collect();
        grade(&mut cols, g.mean, g.contrast);
        for (t, c) in albedo.rgba.chunks_exact_mut(4).zip(&cols) {
            for k in 0..3 {
                t[k] = c[k] as u8;
            }
        }
    }
    let count = stone_n.max(1);
    OreTile {
        tile: Tile {
            name: cfg.name.clone(),
            albedo,
            nr,
        },
        stone_mean: stone_sum.map(|s| to_srgb((s / count) as u32)),
        stone_pct: (stone_n * 100 / texels as i64) as u32,
        relief_mm: ((high - low) / 256) as u32,
    }
}
