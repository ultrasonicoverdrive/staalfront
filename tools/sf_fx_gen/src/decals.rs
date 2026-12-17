//! The ground decals: building aprons, scorch marks, shell craters and a tileable track strip.
//!
//! Every texel gets a colour, also where the alpha is 0, so the colour is already "bled" into the
//! transparent area and mips and bilinear taps never blend with black. Alpha is straight coverage.
//! No sun direction is baked in (the light changes per mission): the craters only carry a cavity
//! darkening and a lighter rim, which are the same from every side.

use crate::config::{Config, DecalCfg, DecalKind, DecalsCfg, Palette};
use crate::image::Image;
use crate::noise::{Wrap, fbm3, hash, isqrt, lerp, smoothstep};

/// One entry placed in the atlas: its picture and where its texels (without padding) are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub name: String,
    pub kind: DecalKind,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub world_mm: (u32, u32),
    pub tile_y: bool,
}

/// The finished atlas.
#[derive(Clone, Debug)]
pub struct Atlas {
    pub image: Image,
    pub entries: Vec<Placed>,
}

fn q(pct: u32) -> i32 {
    (pct as i32 * 4096) / 100
}

fn rgb(c: [u8; 3], w: i32, d: [u8; 3]) -> [i32; 3] {
    [
        lerp(i32::from(c[0]), i32::from(d[0]), w),
        lerp(i32::from(c[1]), i32::from(d[1]), w),
        lerp(i32::from(c[2]), i32::from(d[2]), w),
    ]
}

fn pack(c: [i32; 3], a: i32) -> [u8; 4] {
    [
        c[0].clamp(0, 255) as u8,
        c[1].clamp(0, 255) as u8,
        c[2].clamp(0, 255) as u8,
        a.clamp(0, 255) as u8,
    ]
}

/// A per-texel grain of -`amp`..=`amp` colour steps.
fn grain(seed: u32, x: u32, y: u32, amp: i32) -> i32 {
    ((hash(seed, x as i32, y as i32, 77) >> 8) as i32 % (2 * amp + 1)) - amp
}

/// The texel size of a noise sample plus the lattice wrap: tiling entries wrap along y.
struct Field {
    seed: u32,
    px: i32,
    octaves: u32,
    wrap: Wrap,
}

impl Field {
    fn new(e: &DecalCfg, salt: u32, tile_y: bool) -> Self {
        let wrap = if tile_y {
            Wrap {
                x: 0,
                y: (e.size_px.1 / e.noise_px) as i32,
            }
        } else {
            Wrap::default()
        };
        Self {
            seed: e.seed.wrapping_mul(0x9E37).wrapping_add(salt),
            px: e.noise_px as i32,
            octaves: e.octaves,
            wrap,
        }
    }

    fn at(&self, x: u32, y: u32) -> i32 {
        fbm3(
            self.seed,
            x as i32 * 256 / self.px,
            y as i32 * 256 / self.px,
            0,
            self.octaves,
            self.wrap,
        )
    }
}

/// Distance of texel centre (x, y) from the entry centre in Q12 of half the entry size.
fn radial(x: u32, y: u32, size: u32) -> i32 {
    let nx = i64::from((2 * x as i32 + 1 - size as i32) * 4096 / size as i32);
    let ny = i64::from((2 * y as i32 + 1 - size as i32) * 4096 / size as i32);
    isqrt((nx * nx + ny * ny) as u64) as i32
}

fn coverage(edge: i32, d: i32, soft: i32) -> i32 {
    smoothstep((edge - d) * 4096 / soft.max(1))
}

fn shape_edge(e: &DecalCfg, n: i32) -> i32 {
    q(e.radius_pct) + (n - 2048) * q(e.irregularity_pct) / 2048
}

fn apron(e: &DecalCfg, p: &Palette) -> Image {
    let s = e.size_px.0;
    let (fe, fc) = (Field::new(e, 1, false), Field::new(e, 2, false));
    let mut img = Image::new(s, s, [0; 4]);
    for y in 0..s {
        for x in 0..s {
            let d = radial(x, y, s);
            let edge = shape_edge(e, fe.at(x, y));
            let cov = coverage(edge, d, q(e.softness_pct));
            let m = fc.at(x, y);
            let centre = (4096 - d * 4096 / edge.max(1)).clamp(0, 4096);
            let wear = (m * 3 / 5 + centre * 2 / 5).clamp(0, 4096);
            let mut c = rgb(p.apron_dry, wear, p.apron_mud);
            let g = grain(e.seed, x, y, 5);
            for v in &mut c {
                *v += g;
            }
            let mottle = 3072 + m / 4;
            let a = (i64::from(e.peak_alpha) * i64::from(cov) * i64::from(mottle)) >> 24;
            img.set(x, y, pack(c, a as i32));
        }
    }
    img
}

fn scorch(e: &DecalCfg, p: &Palette) -> Image {
    let s = e.size_px.0;
    let (fe, fc) = (Field::new(e, 1, false), Field::new(e, 2, false));
    let mut img = Image::new(s, s, [0; 4]);
    for y in 0..s {
        for x in 0..s {
            let d = radial(x, y, s);
            let edge = shape_edge(e, fe.at(x, y));
            let cov = coverage(edge, d, q(e.softness_pct));
            let m = fc.at(x, y);
            // Soot thins out in specks toward the edge.
            let fine = (hash(e.seed, x as i32, y as i32, 5) >> 20) as i32;
            let thin = 4096 - (((4096 - cov) * fine) >> 13);
            let t = smoothstep(d * 4096 / edge.max(1) + (m - 2048) / 2);
            let mut c = rgb(p.scorch_core, t, p.scorch_edge);
            let g = grain(e.seed, x, y, 4);
            for v in &mut c {
                *v += g;
            }
            let a = (i64::from(e.peak_alpha) * i64::from(cov) * i64::from(thin)) >> 24;
            let a = (a * i64::from(3072 + m / 4)) >> 12;
            img.set(x, y, pack(c, a as i32));
        }
    }
    img
}

fn crater(e: &DecalCfg, p: &Palette) -> Image {
    let s = e.size_px.0;
    let (fe, fc) = (Field::new(e, 1, false), Field::new(e, 2, false));
    let mut img = Image::new(s, s, [0; 4]);
    for y in 0..s {
        for x in 0..s {
            let d = radial(x, y, s);
            let edge = shape_edge(e, fe.at(x, y));
            let cov = coverage(edge, d, q(e.softness_pct));
            let m = fc.at(x, y);
            // r: 0 at the centre, 4096 at the outer edge of the ejecta.
            let r = (d * 4096 / edge.max(1)).clamp(0, 4096);
            let c0 = rgb(
                p.crater_floor,
                smoothstep((r - 1850) * 4096 / 1250),
                p.crater_slope,
            );
            let c1 = rgb(
                [c0[0] as u8, c0[1] as u8, c0[2] as u8],
                smoothstep((r - 3000) * 4096 / 520),
                p.crater_rim,
            );
            let mut c = rgb(
                [
                    c1[0].clamp(0, 255) as u8,
                    c1[1].clamp(0, 255) as u8,
                    c1[2].clamp(0, 255) as u8,
                ],
                smoothstep((r - 3520) * 4096 / 576),
                p.crater_ejecta,
            );
            // Cavity: darker toward the middle, the same from every side.
            let shade = 3000 + r.min(3000) * 1096 / 3000;
            let g = grain(e.seed, x, y, 5) + (m - 2048) / 90;
            for v in &mut c {
                *v = *v * shade / 4096 + g;
            }
            // The ejecta beyond the rim breaks up into patches.
            let patch = smoothstep((m - 1500) * 4096 / 1400);
            let ej = lerp(4096, patch, smoothstep((r - 3400) * 4096 / 500));
            let a = (i64::from(e.peak_alpha) * i64::from(cov) * i64::from(ej)) >> 24;
            img.set(x, y, pack(c, a as i32));
        }
    }
    img
}

/// A strip of two track bands with cross bars; everything is periodic along y.
fn track(e: &DecalCfg, p: &Palette) -> Image {
    let (w, h) = e.size_px;
    let (fe, fc) = (Field::new(e, 1, true), Field::new(e, 2, true));
    let mut img = Image::new(w, h, [0; 4]);
    for y in 0..h {
        // Position inside the cross-bar period, 0..=255.
        let phase = ((y * e.bars * 256) / h) as i32 & 255;
        let ridge = smoothstep((120 - (phase - 128).abs()) * 4096 / 60);
        for x in 0..w {
            let nx = (2 * x as i32 + 1 - w as i32) * 4096 / w as i32;
            let db = (nx.abs() - q(e.radius_pct)).abs();
            let cov = coverage(q(e.band_pct), db, q(e.softness_pct));
            let wear = fe.at(x, y);
            let m = fc.at(x, y);
            // Worn spots where the strip is broken up.
            let keep = smoothstep((wear - 900) * 4096 / 1500);
            let mut c = rgb(p.track_dark, ridge * 3 / 4 + (m - 2048) / 8, p.track_ridge);
            let g = grain(e.seed, x, y, 4);
            for v in &mut c {
                *v += g;
            }
            let depth = (3300 + ridge / 5).min(4096);
            let a = (i64::from(e.peak_alpha) * i64::from(cov) * i64::from(keep)) >> 24;
            let a = (a * i64::from(depth)) >> 12;
            img.set(x, y, pack(c, a as i32));
        }
    }
    img
}

/// Draw one entry on its own.
pub fn render_entry(cfg: &DecalsCfg, e: &DecalCfg) -> Image {
    match e.kind {
        DecalKind::Apron => apron(e, &cfg.palette),
        DecalKind::Scorch => scorch(e, &cfg.palette),
        DecalKind::Crater => crater(e, &cfg.palette),
        DecalKind::Track => track(e, &cfg.palette),
    }
}

/// Draw every entry and pack them, in the order of the config, on shelves.
///
/// # Panics
/// When the entries do not fit the atlas (raise `atlas_size` or drop an entry).
pub fn build_atlas(config: &Config) -> Atlas {
    let cfg = &config.decals;
    let bleed = cfg.palette.atlas_bleed;
    let size = cfg.atlas_size;
    let pad = cfg.padding;
    let mut image = Image::new(size, size, [bleed[0], bleed[1], bleed[2], 0]);
    let mut entries = Vec::new();
    let (mut cx, mut cy, mut row_h) = (0u32, 0u32, 0u32);
    for e in &cfg.entries {
        let (w, h) = e.size_px;
        if cx + w + 2 * pad > size {
            cx = 0;
            cy += row_h;
            row_h = 0;
        }
        assert!(cy + h + 2 * pad <= size, "decal {} does not fit", e.name);
        let pic = render_entry(cfg, e);
        let tile_y = e.kind == DecalKind::Track;
        let (ox, oy) = (cx + pad, cy + pad);
        image.blit(&pic, ox, oy);
        // The padding repeats the nearest edge colour; a tiling entry repeats its other end.
        for py in 0..h + 2 * pad {
            for px in 0..w + 2 * pad {
                if (pad..pad + w).contains(&px) && (pad..pad + h).contains(&py) {
                    continue;
                }
                let sx = px.saturating_sub(pad).min(w - 1);
                let sy = if tile_y {
                    (py + h - pad) % h
                } else {
                    py.saturating_sub(pad).min(h - 1)
                };
                let mut t = pic.get(sx, sy);
                // Only a tiling entry keeps its alpha above and below; the sides never do.
                if !tile_y || px < pad || px >= pad + w {
                    t[3] = 0;
                }
                image.set(cx + px, cy + py, t);
            }
        }
        entries.push(Placed {
            name: e.name.clone(),
            kind: e.kind,
            x: ox,
            y: oy,
            w,
            h,
            world_mm: e.world_mm,
            tile_y,
        });
        cx += w + 2 * pad;
        row_h = row_h.max(h + 2 * pad);
    }
    Atlas { image, entries }
}
