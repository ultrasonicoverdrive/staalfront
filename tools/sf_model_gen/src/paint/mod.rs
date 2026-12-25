//! The texture painter (WP11.12a): turns a kit [`Model`] into one base-colour PNG and a GLB with
//! `TEXCOORD_0` whose three levels share that image. Everything is integer or fixed-step, so the
//! bytes are the same on Linux and Windows.
//!
//! The steps: [`charts`] (UV charts per piece, shelf packing, rasterising), [`bvh`] and
//! [`layers`] (ambient occlusion by rays, then the paint layers, a pure function of the position
//! on the model), [`out`] (PNG and GLB). All tuning numbers are in `assets/config/model_paint.ron`
//! ([`Config`]). Procedural layers only: no photographs. See `docs/pipeline/rust_painter.md`.

pub mod burnt;
pub mod bvh;
pub mod charts;
pub mod config;
pub mod detail;
pub mod layers;
pub mod noise;
pub mod out;

use std::time::Instant;

pub use config::Config;

use charts::{Atlas, FlatLevel, Texel};
use layers::{Ctx, Role, TriInfo};

use crate::kit::Model;

/// Measured facts of one run (everything but the times is a pure function of the model and config).
#[derive(Clone, Debug)]
pub struct Stats {
    pub triangles: Vec<usize>,
    pub charts: usize,
    pub side: u32,
    pub texels_per_metre: f64,
    /// Texels a triangle of some level covers.
    pub covered_texels: usize,
    /// Share of the image taken by chart rectangles with their gutters (and the hidden patch).
    pub atlas_used: f64,
    /// Texels of the LOD0 charts whose alpha is 0 (the team mask), over the texels LOD0 covers.
    pub team_share: f64,
    pub png_bytes: usize,
    pub glb_bytes: usize,
    /// Milliseconds: (charts and packing, rasterising, occlusion and paint, image and files).
    pub millis: [u128; 4],
}

/// A painted model, step by step (the tests look inside).
pub struct Painter {
    pub levels: Vec<FlatLevel>,
    pub infos: Vec<Vec<TriInfo>>,
    pub atlas: Atlas,
    pub texels: Vec<Option<Texel>>,
    pub ctx: Ctx,
    pub stem: String,
}

/// The result: the files and the image.
pub struct Painted {
    pub glb: Vec<u8>,
    pub png: Vec<u8>,
    /// The base-colour image, `side * side * 4` bytes, top row first.
    pub rgba: Vec<u8>,
    /// Which texels some triangle of some level covers.
    pub covered: Vec<bool>,
    pub stats: Stats,
}

impl Painter {
    /// Charts, packing and rasterising of `model`.
    pub fn new(model: &Model, cfg: &Config) -> Self {
        Self::named(model, cfg, &format!("{}_painted", model.stem))
    }

    /// The same, the file (and its three level roots `<stem>_LOD0..2`) named `stem`.
    pub fn named(model: &Model, cfg: &Config, stem: &str) -> Self {
        let levels: Vec<FlatLevel> = model.lods.iter().map(FlatLevel::new).collect();
        let infos: Vec<Vec<TriInfo>> = levels.iter().map(|l| layers::tri_infos(l, cfg)).collect();
        let atlas = Atlas::build(&levels, cfg);
        let texels = charts::rasterise(&levels, &atlas);
        let ctx = Ctx::new(model, &levels, &infos, cfg);
        Self {
            levels,
            infos,
            atlas,
            texels,
            ctx,
            stem: stem.to_owned(),
        }
    }

    /// The colour of the point `pos` of triangle `tri` of level `lod`, exactly as the image has it.
    pub fn colour_at(&self, lod: usize, tri: usize, pos: [i32; 3]) -> [u8; 4] {
        let info = &self.infos[lod][tri];
        self.ctx.paint(pos, info, self.ctx.occlusion_on(pos, info))
    }

    /// The image: every covered texel painted, the gutters filled by dilation, the rest opaque.
    pub fn image(&self) -> (Vec<u8>, Vec<bool>) {
        let cfg = &self.ctx.cfg;
        let s = cfg.side as usize;
        let todo: Vec<usize> = (0..s * s).filter(|&i| self.texels[i].is_some()).collect();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let chunk = todo.len().div_ceil(threads).max(1);
        let parts: Vec<Vec<[u8; 4]>> = std::thread::scope(|sc| {
            let handles: Vec<_> = todo
                .chunks(chunk)
                .map(|ids| {
                    sc.spawn(move || {
                        ids.iter()
                            .map(|&i| {
                                let t = self.texels[i].expect("covered");
                                self.colour_at(usize::from(t.lod), t.tri as usize, t.pos)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("a painter thread panicked"))
                .collect()
        });
        let mut rgba = vec![0u8; s * s * 4];
        let mut covered = vec![false; s * s];
        for (&i, px) in todo.iter().zip(parts.iter().flatten()) {
            rgba[i * 4..i * 4 + 4].copy_from_slice(px);
            covered[i] = true;
        }
        // Dilate: a texel next to painted texels takes their mean, so mips and bilinear taps at a
        // chart edge never read black. Team mask texels (alpha 0) are not a source: their light grey
        // would draw as a pale rim round a stripe (the gutter is opaque), so a gutter next to a
        // stripe only gets the mean paint colour below.
        let mut reached: Vec<bool> = (0..s * s)
            .map(|i| covered[i] && rgba[i * 4 + 3] != 0)
            .collect();
        for _ in 0..cfg.dilate_steps {
            let mut next = rgba.clone();
            let mut next_reached = reached.clone();
            for y in 0..s {
                for x in 0..s {
                    if reached[y * s + x] {
                        continue;
                    }
                    let (mut acc, mut n) = ([0i32; 3], 0);
                    for dy in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                            if (dx, dy) == (0, 0)
                                || nx < 0
                                || ny < 0
                                || nx >= s as i32
                                || ny >= s as i32
                            {
                                continue;
                            }
                            let j = ny as usize * s + nx as usize;
                            if reached[j] {
                                for k in 0..3 {
                                    acc[k] += i32::from(rgba[j * 4 + k]);
                                }
                                n += 1;
                            }
                        }
                    }
                    if n > 0 {
                        for k in 0..3 {
                            next[(y * s + x) * 4 + k] = ((acc[k] * 2 + n) / (2 * n)) as u8;
                        }
                        next_reached[y * s + x] = true;
                    }
                }
            }
            rgba = next;
            reached = next_reached;
        }
        // The mean paint colour for what is left, then everything outside the charts is opaque
        // (the engine reads alpha below 255 as team mask, and the mips average these texels in).
        let painted: Vec<bool> = (0..s * s)
            .map(|i| covered[i] && rgba[i * 4 + 3] != 0)
            .collect();
        let n = painted.iter().filter(|&&c| c).count().max(1) as i64;
        let mean: [u8; 3] = [0, 1, 2].map(|k| {
            let sum: i64 = (0..s * s)
                .filter(|&i| painted[i])
                .map(|i| i64::from(rgba[i * 4 + k]))
                .sum();
            ((sum * 2 + n) / (2 * n)) as u8
        });
        for i in 0..s * s {
            if !covered[i] {
                if !reached[i] {
                    rgba[i * 4..i * 4 + 3].copy_from_slice(&mean);
                }
                rgba[i * 4 + 3] = 255;
            }
        }
        let hp = cfg.hidden_patch as usize;
        for y in s - hp..s {
            for x in s - hp..s {
                let i = (y * s + x) * 4;
                rgba[i..i + 3].copy_from_slice(&cfg.hidden_colour);
                rgba[i + 3] = 255;
            }
        }
        (rgba, covered)
    }

    /// Everything: image, PNG, GLB and the measured facts.
    pub fn finish(&self, started: Instant, marks: [u128; 2]) -> Painted {
        let cfg = &self.ctx.cfg;
        let t0 = started.elapsed().as_millis();
        let (rgba, covered) = self.image();
        let t1 = started.elapsed().as_millis();
        let png = out::png_bytes(cfg.side, &rgba);
        let glb = out::glb_bytes(&self.stem, &self.levels, &self.atlas, &png);
        let t2 = started.elapsed().as_millis();
        let s = cfg.side as usize;
        let lod0: Vec<usize> = (0..s * s)
            .filter(|&i| self.texels[i].is_some_and(|t| t.lod == 0))
            .collect();
        let masked = lod0.iter().filter(|&&i| rgba[i * 4 + 3] == 0).count();
        let stats = Stats {
            triangles: self.levels.iter().map(|l| l.tris.len()).collect(),
            charts: self.atlas.charts.len(),
            side: cfg.side,
            texels_per_metre: self.atlas.texels_per_metre(),
            covered_texels: covered.iter().filter(|&&c| c).count(),
            atlas_used: self.atlas.used_share(),
            team_share: masked as f64 / lod0.len().max(1) as f64,
            png_bytes: png.len(),
            glb_bytes: glb.len(),
            millis: [marks[0], marks[1], t1 - t0, t2 - t1],
        };
        Painted {
            glb,
            png,
            rgba,
            covered,
            stats,
        }
    }
}

/// Paint a model.
pub fn paint(model: &Model, cfg: &Config) -> Painted {
    paint_named(model, cfg, &format!("{}_painted", model.stem))
}

/// Paint a model into a file named `stem` (WP11.12b writes `assets/set_v6/<model stem>.glb`).
pub fn paint_named(model: &Model, cfg: &Config, stem: &str) -> Painted {
    let started = Instant::now();
    let painter = Painter::named(model, cfg, stem);
    let setup = started.elapsed().as_millis();
    painter.finish(started, [setup, 0])
}

/// A model painted with the detail image (WP11.11h): the PNG of the detail image and the GLB that has it as the
/// material's `normalTexture`. The base-colour image and GLB without it are the [`Painted`] next to it,
/// byte for byte what [`paint_named`] makes.
pub struct DetailPainted {
    /// What [`paint_named`] makes for the same model.
    pub base: Painted,
    /// The detail image, `side * side * 4` bytes (R, G = normal x, y, B = roughness, A = metal).
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
    /// The GLB with both images.
    pub glb: Vec<u8>,
}

/// Paint a model and its detail image into a file named `stem`. The base-colour image and its numbers are
/// those of [`paint_named`] (no number of the colour layers reads the detail layers).
pub fn paint_named_with_detail(
    model: &Model,
    cfg: &Config,
    layers: &detail::DetailLayers,
    stem: &str,
) -> DetailPainted {
    let started = Instant::now();
    let painter = Painter::named(model, cfg, stem);
    let setup = started.elapsed().as_millis();
    let base = painter.finish(started, [setup, 0]);
    let rgba = painter.detail_image(layers);
    let png = out::png_bytes(cfg.side, &rgba);
    let glb =
        out::glb_bytes_with_detail(stem, &painter.levels, &painter.atlas, &base.png, Some(&png));
    DetailPainted {
        base,
        rgba,
        png,
        glb,
    }
}

/// The detail image of [`paint_named_with_detail`] painted on `threads` threads, for the test that the bytes do not
/// depend on the thread count.
pub fn detail_rgba_on_threads(
    model: &Model,
    cfg: &Config,
    layers: &detail::DetailLayers,
    stem: &str,
    threads: usize,
) -> Vec<u8> {
    Painter::named(model, cfg, stem).detail_image_on(layers, threads)
}

/// The slot role of every material of a model (a material the painter does not know panics).
pub fn roles(model: &Model) -> Vec<Role> {
    model
        .materials
        .iter()
        .map(|m| Role::from_name(&m.name).expect("a known material slot"))
        .collect()
}
