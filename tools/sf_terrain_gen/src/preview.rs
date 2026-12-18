//! Contact sheets for people (not for the engine): each layer repeated 3 x 3 at the far zoom and
//! across a corner where four tiles meet at the near zoom, as colour and lit by a low sun from the
//! normal map; and one sheet of all five layers with the swatches of the config on top. The light
//! here is only a preview; the engine lights the tiles with the mission's sun.

use sf_fx_gen::image::Image;
use sf_fx_gen::noise::isqrt;

use crate::config::Config;
use crate::manifest::means;
use crate::tile::Tile;

const GAP: u32 = 8;
const BG: [u8; 4] = [24, 24, 24, 255];

/// The tile lit by the preview light: colour times (ambient + diffuse), normalised so that flat
/// ground keeps its colour.
pub fn lit(config: &Config, t: &Tile) -> Image {
    let p = &config.preview;
    let l = [
        i64::from(p.light.0),
        i64::from(p.light.1),
        i64::from(p.light.2),
    ];
    let ll = isqrt((l[0] * l[0] + l[1] * l[1] + l[2] * l[2]) as u64) as i64;
    let amb = i64::from(p.ambient_pct) * 4096 / 100;
    let flat = amb + (4096 - amb) * (l[2] * 4096 / ll) / 4096;
    let mut out = Image::new(t.albedo.w, t.albedo.h, [0; 4]);
    for y in 0..t.albedo.h {
        for x in 0..t.albedo.w {
            let a = t.albedo.get(x, y);
            let n = t.nr.get(x, y);
            let nx = i64::from(n[0]) - 128;
            let ny = i64::from(n[1]) - 128;
            let nz = isqrt((127 * 127 - nx * nx - ny * ny).max(0) as u64) as i64;
            let ndl = ((nx * l[0] + ny * l[1] + nz * l[2]) * 4096 / (127 * ll)).max(0);
            let light = (amb + (4096 - amb) * ndl / 4096) * 4096 / flat;
            let mut o = [0u8; 4];
            for c in 0..3 {
                o[c] = ((i64::from(a[c]) * light) >> 12).clamp(0, 255) as u8;
            }
            o[3] = 255;
            out.set(x, y, o);
        }
    }
    out
}

fn opaque(img: &Image) -> Image {
    let mut o = img.clone();
    for i in (3..o.rgba.len()).step_by(4) {
        o.rgba[i] = 255;
    }
    o
}

/// The downscale factor that shows a tile at `ppm` screen pixels per metre.
fn factor(config: &Config, ppm: u32) -> u32 {
    config.side / (ppm * config.tile_mm / 1000)
}

/// `img` repeated over a `w` x `h` window starting at (`ox`, `oy`) of the repeat.
fn repeat(img: &Image, w: u32, h: u32, ox: u32, oy: u32) -> Image {
    let mut out = Image::new(w, h, [0; 4]);
    for y in 0..h {
        for x in 0..w {
            out.set(x, y, img.get((x + ox) % img.w, (y + oy) % img.h));
        }
    }
    out
}

fn put_swatches(config: &Config, img: &mut Image) {
    let n = config.preview.swatches.len() as u32;
    if n == 0 {
        return;
    }
    let size = (img.w / (n + 1)).min(24);
    let y = img.h - size - 6;
    for (i, s) in config.preview.swatches.iter().enumerate() {
        let sq = Image::new(size, size, [s.rgb[0], s.rgb[1], s.rgb[2], 255]);
        img.blit(&sq, 6 + i as u32 * (size + 4), y);
    }
}

/// The sheet of one layer: 3 x 3 tiles at the far zoom (colour, lit), and at the near zoom a
/// window centred on a corner where four tiles meet (colour, lit).
fn layer_sheet(config: &Config, t: &Tile) -> Image {
    let p = &config.preview;
    let colour = opaque(&t.albedo);
    let shaded = lit(config, t);
    let (f_far, f_near) = (factor(config, p.px_per_m.1), factor(config, p.px_per_m.0));
    let far_tile = config.side / f_far;
    let panel = 3 * far_tile;
    let near_tile = config.side / f_near;
    let off = near_tile - panel / 2;
    let a = repeat(&colour.downscale(f_far), panel, panel, 0, 0);
    let b = repeat(&shaded.downscale(f_far), panel, panel, 0, 0);
    let c = repeat(&colour.downscale(f_near), panel, panel, off, off);
    let d = repeat(&shaded.downscale(f_near), panel, panel, off, off);
    let mut out = Image::new(2 * panel + GAP, 2 * panel + GAP, BG);
    out.blit(&a, 0, 0);
    out.blit(&b, panel + GAP, 0);
    out.blit(&c, 0, panel + GAP);
    out.blit(&d, panel + GAP, panel + GAP);
    out
}

/// All layers side by side at the far zoom (lit above, colour below, the swatches on the lit
/// panel), a strip of each layer's mean colour, and a column with the mix mean and the swatches.
fn all_sheet(config: &Config, tiles: &[Tile]) -> Image {
    let p = &config.preview;
    let f = factor(config, p.px_per_m.1);
    let panel = 2 * config.side / f;
    let strip = 48;
    let cols = tiles.len() as u32;
    let side_col = 128;
    let w = cols * (panel + GAP) + side_col;
    let h = 2 * panel + 2 * GAP + strip;
    let mut out = Image::new(w, h, BG);
    let mut mix = [0u64; 3];
    for (i, (t, l)) in tiles.iter().zip(&config.layers).enumerate() {
        let x = i as u32 * (panel + GAP);
        let mut top = repeat(&lit(config, t).downscale(f), panel, panel, 0, 0);
        put_swatches(config, &mut top);
        out.blit(&top, x, 0);
        let bottom = repeat(&opaque(&t.albedo).downscale(f), panel, panel, 0, 0);
        out.blit(&bottom, x, panel + GAP);
        let (m, _) = means(&t.albedo);
        out.blit(
            &Image::new(panel, strip, [m[0], m[1], m[2], 255]),
            x,
            2 * (panel + GAP),
        );
        for k in 0..3 {
            mix[k] += u64::from(m[k]) * u64::from(l.mix_pct);
        }
    }
    let x = cols * (panel + GAP);
    let mm = [
        ((mix[0] + 50) / 100) as u8,
        ((mix[1] + 50) / 100) as u8,
        ((mix[2] + 50) / 100) as u8,
    ];
    out.blit(
        &Image::new(side_col, strip, [mm[0], mm[1], mm[2], 255]),
        x,
        0,
    );
    for (i, s) in p.swatches.iter().enumerate() {
        out.blit(
            &Image::new(side_col, strip, [s.rgb[0], s.rgb[1], s.rgb[2], 255]),
            x,
            (i as u32 + 1) * (strip + 4),
        );
    }
    out
}

/// The preview files: (file name, PNG bytes).
pub fn files(config: &Config, tiles: &[Tile]) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = tiles
        .iter()
        .map(|t| {
            (
                format!("{}_sheet.png", t.name),
                layer_sheet(config, t).to_png(),
            )
        })
        .collect();
    out.push((
        "all_layers_sheet.png".to_owned(),
        all_sheet(config, tiles).to_png(),
    ));
    out
}
