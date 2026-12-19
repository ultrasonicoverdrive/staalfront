//! The smoke, dust and explosion flipbooks.
//!
//! Channel layout of a sheet texel: RGB = a baked normal of the cloud surface (R = x to the right,
//! G = y up on the screen, B = z toward the viewer, each as `128 + 127 * component`; flat
//! `(128, 128, 255)` where there is no cloud), A = density. The engine tints and lights the sprite
//! from the normal with the mission's sun, so no light direction is baked in.

use crate::config::{FlipKind, FlipbookCfg};
use crate::image::Image;
use crate::noise::{Wrap, fbm3, isqrt, lerp, smoothstep};

fn q(pct: u32) -> i32 {
    (pct as i32 * 4096) / 100
}

/// Where a frame sits in the sheet, in texels.
pub fn frame_origin(f: &FlipbookCfg, i: u32) -> (u32, u32) {
    ((i % f.grid.0) * f.frame_px, (i / f.grid.0) * f.frame_px)
}

/// The density of frame `i` (Q12, `frame_px` squared values, row-major).
pub fn density(f: &FlipbookCfg, i: u32) -> Vec<i32> {
    let s = f.frame_px as i32;
    // Life 0..=4096.
    let t = (i as i32 * 4096) / (f.frames as i32 - 1);
    let ease = match f.kind {
        // A burst expands fast and slows down.
        FlipKind::Burst => t * (8192 - t) / 4096,
        _ => smoothstep(t),
    };
    let r = lerp(q(f.radius_start_pct), q(f.radius_end_pct), ease);
    let cy = lerp_signed(f.center_y_start_pct, f.center_y_end_pct, ease);
    let fade_in = fade(t, q(f.fade_in_pct));
    let fade_out = fade(4096 - t, q(f.fade_out_pct));
    let fade = fade_in.min(fade_out);
    let (lo, hi) = (q(f.tex_lo_pct), q(f.tex_hi_pct));
    let flow = i as i32 * f.flow_pct as i32 * 256 / 100;
    let z = i as i32 * f.evolve_pct as i32 * 256 / 100;
    let soft = q(f.softness_pct);
    let irr = q(f.irregularity_pct);
    let core = q(f.core_pct);
    let (seed_a, seed_b) = (f.seed ^ 0x5555, f.seed ^ 0xAAAA);
    let mut out = vec![0i32; (s * s) as usize];
    for y in 0..s {
        for x in 0..s {
            let dx = (2 * x + 1 - s) * 4096 / s * 100 / f.aspect_pct as i32;
            let dy = (2 * y + 1 - s) * 4096 / s - cy;
            let d = isqrt((i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)) as u64)
                as i32;
            let (nx, ny) = (
                x * 256 / f.noise_px as i32,
                y * 256 / f.noise_px as i32 + flow,
            );
            let n_edge = fbm3(seed_a, nx, ny, z, f.octaves, Wrap::default());
            let n_tex = fbm3(seed_b, nx + 4000, ny + 9000, z, f.octaves, Wrap::default());
            let edge = r + (n_edge - 2048) * irr / 2048 * r / 4096;
            let env = smoothstep((edge - d) * 4096 / ((edge * soft / 4096).max(1)));
            let tex = smoothstep((n_tex - lo) * 4096 / (hi - lo).max(1));
            let dens = i64::from(env) * i64::from(core + (4096 - core) * tex / 4096) / 4096;
            out[(y * s + x) as usize] = (dens * i64::from(fade) / 4096) as i32;
        }
    }
    out
}

fn lerp_signed(a: i32, b: i32, w: i32) -> i32 {
    a * 4096 / 100 + ((i64::from((b - a) * 4096 / 100) * i64::from(w)) >> 12) as i32
}

/// A ramp up to 1.0 over `len` (Q12 of the life): 4096 when `len` is 0 or passed.
fn fade(t: i32, len: i32) -> i32 {
    if len <= 0 {
        4096
    } else {
        smoothstep(t * 4096 / len)
    }
}

/// Draw frame `i` into `sheet`.
pub fn draw_frame(f: &FlipbookCfg, i: u32, sheet: &mut Image) {
    let s = f.frame_px;
    let dens = density(f, i);
    let at = |x: i32, y: i32| -> i32 {
        let (x, y) = (x.clamp(0, s as i32 - 1), y.clamp(0, s as i32 - 1));
        dens[(y * s as i32 + x) as usize]
    };
    // A 3 x 3 box blur of the density is the height the normal comes from.
    let height = |x: i32, y: i32| -> i32 {
        let mut sum = 0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                sum += at(x + dx, y + dy);
            }
        }
        sum / 9
    };
    let (ox, oy) = frame_origin(f, i);
    let bump = q(f.bump_pct);
    for y in 0..s as i32 {
        for x in 0..s as i32 {
            let d = dens[(y * s as i32 + x) as usize];
            let gx = height(x + 1, y) - height(x - 1, y);
            let gy = height(x, y + 1) - height(x, y - 1);
            // Height grows with density; the normal leans away from the gradient. Image y points
            // down, so the screen-up component is +gy.
            let nx = -(i64::from(gx) * i64::from(bump) / 4096);
            let ny = i64::from(gy) * i64::from(bump) / 4096;
            let nz = 4096i64;
            let len = isqrt((nx * nx + ny * ny + nz * nz) as u64) as i64;
            let enc = |v: i64| (128 + v * 127 / len).clamp(0, 255) as u8;
            let a = (i64::from(d.clamp(0, 4096)) * i64::from(f.peak_alpha) / 4096) as u8;
            // Where there is no cloud the normal is flat, so filtering between texels is harmless.
            let px = if a == 0 {
                [128, 128, 255, 0]
            } else {
                [enc(nx), enc(ny), enc(nz), a]
            };
            sheet.set(ox + x as u32, oy + y as u32, px);
        }
    }
}

/// The whole sheet of a flipbook. Cells beyond `frames` stay flat and empty.
pub fn build_sheet(f: &FlipbookCfg) -> Image {
    let mut sheet = Image::new(
        f.grid.0 * f.frame_px,
        f.grid.1 * f.frame_px,
        [128, 128, 255, 0],
    );
    for i in 0..f.frames {
        draw_frame(f, i, &mut sheet);
    }
    sheet
}
