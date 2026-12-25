//! Pictures for people (not for the engine): the atlases on a neutral ground, a scene with the
//! decals on a mid-olive ground, and flipbook frames lit with a fixed light on a sky-grey
//! background. The lighting here is only a preview of what an engine package may do with the
//! normal and density.

use crate::Rendered;
use crate::config::{Config, FlipKind, FlipbookCfg};
use crate::image::Image;
use crate::noise::{isqrt, lerp};
use crate::sprites::Curve;

fn solid(w: u32, h: u32, c: [u8; 3]) -> Image {
    Image::new(w, h, [c[0], c[1], c[2], 255])
}

/// The decal atlas on the ground colour, half size.
fn atlas_view(config: &Config, r: &Rendered) -> Image {
    let g = config.preview.ground;
    let mut base = solid(r.atlas.image.w, r.atlas.image.h, g);
    base.over(&r.atlas.image, 0, 0);
    base.downscale(2)
}

/// A scene with decals at the placements of the config.
fn scene(config: &Config, r: &Rendered) -> Image {
    let p = &config.preview;
    let mut img = solid(p.scene_size.0, p.scene_size.1, p.ground);
    for (name, x, y, repeats) in &p.scene {
        let e = r
            .atlas
            .entries
            .iter()
            .find(|e| &e.name == name)
            .expect("checked when the config loads");
        let mut pic = Image::new(e.w, e.h, [0; 4]);
        for py in 0..e.h {
            for px in 0..e.w {
                pic.set(px, py, r.atlas.image.get(e.x + px, e.y + py));
            }
        }
        for k in 0..*repeats {
            img.over(&pic, *x, *y + (k * e.h) as i32);
        }
    }
    img
}

/// The decal contact sheet: the atlas on the ground, next to a scene.
fn decal_sheet(config: &Config, r: &Rendered) -> Image {
    let a = atlas_view(config, r);
    let s = scene(config, r);
    let mut out = solid(a.w + s.w + 8, a.h.max(s.h), [20, 20, 20]);
    out.blit(&a, 0, 0);
    out.blit(&s, a.w + 8, 0);
    out
}

/// One lit pixel of a flipbook texel over the sky.
fn shade(config: &Config, f: &FlipbookCfg, frame: u32, t: [u8; 4], sky: [u8; 3]) -> [u8; 3] {
    let p = &config.preview;
    let n = [
        i64::from(t[0]) - 128,
        i64::from(t[1]) - 128,
        i64::from(t[2]) - 128,
    ];
    let l = [
        i64::from(p.light.0),
        i64::from(p.light.1),
        i64::from(p.light.2),
    ];
    let ll = isqrt((l[0] * l[0] + l[1] * l[1] + l[2] * l[2]) as u64) as i64;
    let nl = isqrt((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as u64) as i64;
    let dot = (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]) * 4096 / (ll * nl.max(1));
    let diffuse = dot.clamp(0, 4096) as i32;
    let amb = (p.ambient_pct as i32) * 4096 / 100;
    let light = amb + (4096 - amb) * diffuse / 4096;
    let tint = match f.kind {
        FlipKind::Smoke => p.smoke_tint,
        FlipKind::Dust => p.dust_tint,
        FlipKind::Burst => {
            // Hot at the start, cold at the end.
            let w = frame as i32 * 4096 / (f.frames as i32 - 1);
            [
                lerp(i32::from(p.burst_hot[0]), i32::from(p.burst_cold[0]), w) as u8,
                lerp(i32::from(p.burst_hot[1]), i32::from(p.burst_cold[1]), w) as u8,
                lerp(i32::from(p.burst_hot[2]), i32::from(p.burst_cold[2]), w) as u8,
            ]
        }
    };
    let a = i32::from(t[3]);
    let mut o = [0u8; 3];
    for c in 0..3 {
        let lit = i32::from(tint[c]) * light / 4096;
        o[c] = ((lit * a + i32::from(sky[c]) * (255 - a) + 127) / 255).clamp(0, 255) as u8;
    }
    o
}

/// One row per flipbook, every `frame_step`-th frame lit over the sky.
fn flipbook_sheet(config: &Config, r: &Rendered) -> Image {
    let p = &config.preview;
    let v = p.frame_view_px;
    let cols = config
        .flipbooks
        .iter()
        .map(|f| f.frames.div_ceil(p.frame_step))
        .max()
        .unwrap_or(1);
    let mut out = solid(cols * v, config.flipbooks.len() as u32 * v, p.sky);
    for (row, (f, sheet)) in config.flipbooks.iter().zip(&r.sheets).enumerate() {
        for (col, i) in (0..f.frames).step_by(p.frame_step as usize).enumerate() {
            let (ox, oy) = crate::flipbook::frame_origin(f, i);
            for y in 0..v {
                for x in 0..v {
                    // Nearest sample of the frame.
                    let t = sheet.get(ox + x * f.frame_px / v, oy + y * f.frame_px / v);
                    let c = shade(config, f, i, t, p.sky);
                    out.set(
                        col as u32 * v + x,
                        row as u32 * v + y,
                        [c[0], c[1], c[2], 255],
                    );
                }
            }
        }
    }
    out
}

/// A flipbook sheet as stored (normals shown as colour, alpha ignored), half size, for checking
/// the channel layout by eye.
fn sheet_view(sheet: &Image) -> Image {
    let mut flat = Image::new(sheet.w, sheet.h, [0; 4]);
    for y in 0..sheet.h {
        for x in 0..sheet.w {
            let t = sheet.get(x, y);
            flat.set(x, y, [t[0], t[1], t[2], 255]);
        }
    }
    flat.downscale(2)
}

/// The sprite atlas laid over a ground, as the engine blends it: light plus what is left of the ground, half size.
fn sprites_over(r: &Rendered, ground: [u8; 3]) -> Image {
    let curve = Curve::default();
    let mut out = solid(r.sprites.w, r.sprites.h, ground);
    for y in 0..out.h {
        for x in 0..out.w {
            let t = r.sprites.get(x, y);
            let left = 1.0 - f64::from(t[3]) / 255.0;
            let c = [0, 1, 2]
                .map(|k| curve.encode(curve.decode(t[k]) + curve.decode(ground[k]) * left));
            out.set(x, y, [c[0], c[1], c[2], 255]);
        }
    }
    out.downscale(2)
}

/// The sprite atlas on black, on mid-grey and on the ground colour.
fn sprite_sheet(config: &Config, r: &Rendered) -> Image {
    let views = [[0; 3], [128; 3], config.preview.ground].map(|ground| sprites_over(r, ground));
    let (w, h) = (views[0].w, views[0].h);
    let mut out = solid(w, h * 3, [0; 3]);
    for (k, v) in views.iter().enumerate() {
        out.blit(v, 0, k as u32 * h);
    }
    out
}

/// The preview files: (file name, PNG bytes).
pub fn files(config: &Config, r: &Rendered) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![
        (
            "decals_contact_sheet.png".to_owned(),
            decal_sheet(config, r).to_png(),
        ),
        (
            "flipbooks_contact_sheet.png".to_owned(),
            flipbook_sheet(config, r).to_png(),
        ),
        (
            "sprites_contact_sheet.png".to_owned(),
            sprite_sheet(config, r).to_png(),
        ),
    ];
    for (f, sheet) in config.flipbooks.iter().zip(&r.sheets) {
        out.push((
            format!("{}_normals.png", f.name),
            sheet_view(sheet).to_png(),
        ));
    }
    out
}
