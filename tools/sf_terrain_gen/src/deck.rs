//! The deck of a bridge (WP11.18c4): planks of unequal width side by side along the texel rows, long ones; some have a joint
//! in the tile, always on a joist. Open gaps, worn grain, damp blotches and two nails a joist.
//!
//! The rows of planks begin at the edge of the tile and the joists stand at the same places in every row, so the engine may
//! move every next tile along the planks by whole joists, begin it at another gap and turn its rows about: no board is cut and the tile does not show
//! as a grid. The alpha of `nr` says where the middle of the plank lies across the tile (0 to 1), so that the engine can give
//! each plank a tone by its place in the world.
//!
//! Integer only, drawn at twice its side and averaged down in linear light, like the other grounds (`ore.rs`). Lengths are
//! micrometres unless a name says otherwise, shares are Q12.

use sf_fx_gen::image::Image;
use sf_fx_gen::noise::{Wrap, fbm3, hash, isqrt, smoothstep};

use crate::config::{Config, DeckCfg};
use crate::light::{to_linear, to_srgb};
use crate::tile::{Tile, grade};

/// The tile is drawn this many times finer than it is written.
const SS: u32 = 2;
const ONE: i64 = 4096;
const HALF: i64 = 2048;
/// Joists under a tile. The engine moves the tile along the planks by a tile over this (`DECK_JOISTS` in `terrain.wgsl`).
pub const JOISTS: i64 = 4;

fn pct(p: i64) -> i64 {
    p * ONE / 100
}

fn mul(a: i64, b: i64) -> i64 {
    (a * b) >> 12
}

fn step(lo: i64, hi: i64, v: i64) -> i64 {
    i64::from(smoothstep(
        (((v - lo) << 12) / (hi - lo).max(1)).clamp(0, ONE) as i32,
    ))
}

/// The `k`-th Q12 draw of thing `i`.
fn draw(seed: u32, i: i64, k: i32) -> i64 {
    i64::from(hash(seed ^ 0xDEC, i as i32, k, 3) >> 20)
}

/// The planks of a tile and what each of them is.
struct Planks {
    /// Where they begin, and the end of the last.
    edges: Vec<i64>,
    /// The joist on which two boards meet, in the planks that have a joint in the tile.
    joints: Vec<Option<i64>>,
}

impl Planks {
    fn new(cfg: &DeckCfg, side: i64) -> Self {
        let n = i64::from(cfg.planks);
        let mut ends = vec![0i64];
        for i in 0..n {
            let w = 100 + draw(cfg.seed, i, 0) * i64::from(cfg.width_var_pct) / ONE;
            ends.push(ends[i as usize] + w);
        }
        let all = ends[n as usize];
        Self {
            edges: ends.iter().map(|e| e * side / all).collect(),
            joints: (0..n)
                .map(|i| {
                    let has = draw(cfg.seed, i, 2) < pct(i64::from(cfg.jointed_pct));
                    has.then_some(draw(cfg.seed, i, 1) * JOISTS / ONE)
                })
                .collect(),
        }
    }
}

/// The nails: how much of a fine texel is the head of one, and the rust drawn out of it along the grain.
fn nails(cfg: &DeckCfg, planks: &Planks, m: i64, side: i64) -> (Vec<i64>, Vec<i64>) {
    let mut head = vec![0i64; (m * m) as usize];
    let mut stain = vec![0i64; (m * m) as usize];
    let r = i64::from(cfg.nail_mm) * 1000;
    let joist = side / JOISTS;
    let streak = 160_000 * m / side;
    let texel = side / m;
    for (p, &joint) in planks.joints.iter().enumerate() {
        let (lo, hi) = (planks.edges[p], planks.edges[p + 1]);
        for q in 0..JOISTS {
            // Where two boards meet each has its own nails.
            let ends: &[i64] = if joint == Some(q) {
                &[-42_000, 42_000]
            } else {
                &[0]
            };
            for &off in ends {
                for row in 0..2i64 {
                    let id = p as i64 * 64 + q * 8 + row * 2 + i64::from(off > 0);
                    let d = |k| draw(cfg.seed ^ 0x7A1, id, k);
                    let cx = q * joist + joist / 2 + off + (d(0) - HALF) * 10_000 / ONE;
                    let cy = lo + (hi - lo) * (24 + 52 * row) / 100 + (d(1) - HALF) * 16_000 / ONE;
                    let rust = pct(40) + mul(d(2), pct(60));
                    let (x0, y0) = (cx / texel, cy / texel);
                    for y in (y0 - 8).max(0)..=(y0 + 8).min(m - 1) {
                        let dy = y * texel + texel / 2 - cy;
                        if !(lo..hi).contains(&(cy + dy)) {
                            continue;
                        }
                        for x in x0 - streak..=x0 + streak {
                            let dx = x * texel + texel / 2 - cx;
                            let far = isqrt((dx * dx + dy * dy) as u64) as i64;
                            let i = (y * m + x.rem_euclid(m)) as usize;
                            head[i] = head[i].max(ONE - step(r - 2_000, r + 2_500, far));
                            let long = (ONE - dx.abs() * ONE / (streak * texel)).max(0);
                            let wide = (ONE - dy.abs() * ONE / 22_000).max(0);
                            stain[i] = stain[i].max(mul(mul(long, wide), rust));
                        }
                    }
                }
            }
        }
    }
    (head, stain)
}

/// Draw the deck of a config.
pub fn build(config: &Config) -> Tile {
    let cfg = &config.deck;
    let n = config.side;
    let m = i64::from(n * SS);
    let texels = (m * m) as usize;
    let side = i64::from(config.tile_mm) * 1000;
    let joist = side / JOISTS;
    let planks = Planks::new(cfg, side);
    let (head, stain) = nails(cfg, &planks, m, side);

    let lattice = |v: i64, cells: i32| ((2 * v + 1) * i64::from(cells) * 128 / m) as i32;
    let noise = |salt: u32, x: i64, y: i64, cx: i32, cy: i32, octaves: u32| {
        i64::from(fbm3(
            cfg.seed ^ (salt * 0x101),
            lattice(x, cx),
            lattice(y, cy),
            0,
            octaves,
            Wrap { x: cx, y: cy },
        ))
    };
    let lin = |c: [u8; 3]| c.map(|v| i64::from(to_linear(v)));
    let mix = |a: [i64; 3], b: [i64; 3], w: i64| [0, 1, 2].map(|k| a[k] + mul(b[k] - a[k], w));
    let ramp: Vec<[i64; 3]> = cfg.ramp.iter().map(|&c| lin(c)).collect();
    let (grey, nail) = (lin(cfg.grey), lin(cfg.nail_color));
    let cfg_pct = |p: u32| pct(i64::from(p));

    let mut height = vec![0i64; texels];
    let mut rough = vec![0i64; texels];
    let mut colour = vec![[0i64; 3]; texels];
    for i in 0..texels {
        let (x, y) = (i as i64 % m, i as i64 / m);
        let (along, across) = ((2 * x + 1) * side / (2 * m), (2 * y + 1) * side / (2 * m));
        let p = planks.edges.partition_point(|&e| e <= across) - 1;
        let (lo, hi) = (planks.edges[p], planks.edges[p + 1]);
        // The edge of a plank is not planed.
        let wander =
            (noise(3, x, y, 8, 2 * cfg.planks as i32, 2) - HALF) * i64::from(cfg.edge_mm) * 1000
                / ONE;
        let to_edge = (across - lo).min(hi - across) + wander;
        let to_joint = planks.joints[p].map_or(side, |q| {
            let d = (along - q * joist - joist / 2).abs();
            d.min(side - d)
        });
        let board = p as i64;
        let own = |k| draw(cfg.seed, 100 + board, k);
        let (tone, level, hue) = (own(0), own(1), own(2));

        let (gap, joint) = (i64::from(cfg.gap_mm) * 500, i64::from(cfg.joint_mm) * 500);
        let open = step(gap - 3_000, gap + 3_000, to_edge).min(step(
            joint - 2_000,
            joint + 2_000,
            to_joint,
        ));
        let round = mul(
            step(0, 30_000, to_edge - gap),
            step(-5_000, 20_000, to_joint),
        );
        // The grain runs along the plank, and every plank was cut from another tree.
        let grain = i64::from(fbm3(
            cfg.seed ^ 0x505,
            lattice(x, 5) + ((board * 313) << 3) as i32,
            lattice(y, 150) + ((board * 977) << 4) as i32,
            0,
            3,
            Wrap { x: 5, y: 150 },
        )) - HALF;
        let knots = noise(6, x, y, 10, 40, 2) - HALF;
        let chips = noise(8, x, y, 60, 140, 2) - HALF;
        let damp = step(pct(52), pct(70), noise(7, x, y, 5, 5, 3));

        let top = pct(50)
            + mul(level, cfg_pct(cfg.step_pct))
            + mul(round, pct(14))
            + mul(grain, pct(16))
            + mul(chips, pct(5));
        height[i] = mul(open, top) + mul(head[i], pct(4));
        rough[i] = pct(80) - mul(damp, pct(24)) + mul(chips, pct(12)) - mul(head[i], pct(35));

        let t = (HALF
            + mul(tone - HALF, cfg_pct(cfg.tone_pct))
            + mul(grain, cfg_pct(cfg.grain_pct))
            + mul(knots, pct(20)))
        .clamp(0, ONE)
            * (ramp.len() as i64 - 1);
        let k = ((t >> 12) as usize).min(ramp.len() - 2);
        let mut c = mix(ramp[k], ramp[k + 1], t - ((k as i64) << 12));
        // Some planks have gone grey.
        c = mix(
            c,
            grey,
            mul(step(pct(55), pct(95), hue), cfg_pct(cfg.grey_pct)),
        );
        let dark = mul(
            ONE - mul(damp, cfg_pct(cfg.damp_pct)),
            ONE - mul(stain[i], cfg_pct(cfg.stain_pct)),
        );
        c = mix(c.map(|v| mul(v, dark)), nail, head[i]);
        let floor = cfg_pct(cfg.gap_floor_pct);
        let light = mul(
            floor + mul(ONE - floor, open),
            pct(78) + mul(pct(22), round),
        );
        colour[i] = c.map(|v| mul(v, light));
    }

    // Down to the written side.
    let mut albedo = Image::new(n, n, [0; 4]);
    let mut nr = Image::new(n, n, [0; 4]);
    let four = i64::from(SS * SS);
    // Twice a fine texel, in Q12 mm; heights are Q12 of the relief.
    let run = 2 * i64::from(config.tile_mm) * ONE / m;
    let relief = i64::from(cfg.relief_mm);
    let mut cols = Vec::with_capacity((n * n) as usize);
    for y in 0..n {
        for x in 0..n {
            let (mut c, mut h, mut ro, mut nx, mut nz) = ([0i64; 3], 0, 0, 0, 0);
            for k in 0..SS * SS {
                let (fx, fy) = (i64::from(x * SS + k % SS), i64::from(y * SS + k / SS));
                let at = |x: i64, y: i64| (y.rem_euclid(m) * m + x.rem_euclid(m)) as usize;
                let i = at(fx, fy);
                for (sum, v) in c.iter_mut().zip(colour[i]) {
                    *sum += v;
                }
                h += height[i];
                ro += rough[i];
                let sx = (height[at(fx + 1, fy)] - height[at(fx - 1, fy)]) * relief * ONE / run;
                let sz = (height[at(fx, fy + 1)] - height[at(fx, fy - 1)]) * relief * ONE / run;
                let len = isqrt((sx * sx + sz * sz + ONE * ONE) as u64) as i64;
                nx -= sx * ONE / len;
                nz -= sz * ONE / len;
            }
            cols.push(c.map(|v| i32::from(to_srgb((v / four) as u32))));
            let byte = |v: i64| (v / four * 255 / ONE).clamp(0, 255) as u8;
            let slope = |v: i64| (128 + v / four * 127 / ONE).clamp(1, 255) as u8;
            albedo.set(x, y, [0, 0, 0, byte(h)]);
            let across = (2 * i64::from(y * SS) + 1) * side / (2 * m);
            let p = planks.edges.partition_point(|&e| e <= across) - 1;
            let middle = (planks.edges[p] + planks.edges[p + 1]) * 255 / (2 * side);
            nr.set(x, y, [slope(nx), slope(nz), byte(ro), middle as u8]);
        }
    }
    grade(&mut cols, cfg.grade.mean, cfg.grade.contrast);
    for (t, c) in albedo.rgba.chunks_exact_mut(4).zip(&cols) {
        for k in 0..3 {
            t[k] = c[k] as u8;
        }
    }
    Tile {
        name: cfg.name.clone(),
        albedo,
        nr,
    }
}
