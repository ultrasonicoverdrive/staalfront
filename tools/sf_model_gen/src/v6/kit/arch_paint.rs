//! The painter layers of the architecture and prop kit (WP11.12i): brick, plaster, planks, roof tile, corrugated rust,
//! canvas, hessian. A layer is a pure function of the point on the model (millimetres), the unit normal of its
//! triangle (per mille) and the base colour of its material; the numbers are `assets/design/model_paint_arch.ron`
//! ([`super::arch_config::Layers`]). Integer arithmetic only (the noise of `crate::paint::noise`).
//!
//! Every layer is laid out in the **surface frame** of the face ([`frame`]): `u` along the face horizontally, `s` up
//! the face along its steepest line (the height on a wall, the distance up the slope on a roof). Courses of brick, rows
//! of tile and the ribs of a sheet therefore follow the slope of any face, and stay right when a piece is turned about
//! the vertical axis.

use crate::kit::P;
use crate::paint::charts::isqrt;
use crate::paint::noise::{eased, fbm, ramp};
use crate::v6::props::paint::{mix, mul, rgb};

use super::arch_config::Layers;

/// The layer a material is painted with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchKind {
    Brick,
    Plaster,
    Planks,
    RoofTile,
    Corrugated,
    Canvas,
    Hessian,
    /// Hessian without the camouflage blotches: the sandbags.
    Sacking,
    /// Board-formed concrete (WP11.12l-1).
    Concrete,
    /// Riveted steel plate (WP11.12l-1).
    Plate,
}

impl ArchKind {
    /// The layer of a name of `arch_config::LAYER_NAMES` (`plain` is not a kit layer: the props painter has it).
    pub fn from_name(n: &str) -> Option<Self> {
        Some(match n {
            "brick" => Self::Brick,
            "plaster" => Self::Plaster,
            "planks" => Self::Planks,
            "roof_tile" => Self::RoofTile,
            "corrugated" => Self::Corrugated,
            "canvas" => Self::Canvas,
            "hessian" => Self::Hessian,
            "sacking" => Self::Sacking,
            "concrete" => Self::Concrete,
            "plate" => Self::Plate,
            _ => return None,
        })
    }
}

/// `(u, s)` of point `p` on a face with unit normal `n` (per mille): `u` horizontally along the face, `s` up its steepest
/// line. A flat face (normal within about 6 degrees of vertical) has no steepest line: it takes `(x, z)`.
pub fn frame(p: P, n: [i32; 3]) -> (i32, i32) {
    let (nx, nz) = (i64::from(n[0]), i64::from(n[2]));
    let l2 = nx * nx + nz * nz;
    if l2 < 10_000 {
        return (p[0], p[2]);
    }
    let l = isqrt(i128::from(l2)) as i64;
    let (px, py, pz) = (i64::from(p[0]), i64::from(p[1]), i64::from(p[2]));
    // `h` runs the way the face looks, `u` across it; the steepest line rises against `h`.
    let h = (px * nx + pz * nz) / l;
    let u = (px * nz - pz * nx) / l;
    let s = (py * l - i64::from(n[1]) * h) / 1000;
    (u as i32, s as i32)
}

fn sq(c: i32) -> [i32; 3] {
    [c, c, c]
}

/// A hash of two cells, 0..=999.
fn cell_hash(a: i32, b: i32) -> i32 {
    (a.wrapping_mul(7919) ^ b.wrapping_mul(104_729) ^ a.wrapping_mul(b).wrapping_mul(31))
        .rem_euclid(1000)
}

/// The colour of one texel.
pub fn surface(
    l: &Layers,
    seed: u32,
    kind: ArchKind,
    base: [i32; 3],
    p: P,
    n: [i32; 3],
) -> [i32; 3] {
    let (u, s) = frame(p, n);
    let nz = |cell: [i32; 3], oct: u32, off: u32| fbm(p, cell, oct, seed.wrapping_add(off));
    // Noise over the surface itself (u, s), for patterns that must follow the face: `along` mm in s, `across` in u.
    let on_face = |across: i32, along: i32, oct: u32, off: u32| {
        fbm([u, s, 0], [across, along, 1], oct, seed.wrapping_add(off))
    };
    match kind {
        ArchKind::Brick => {
            let b = &l.brick;
            brick(
                b.course_mm,
                b.brick_mm,
                b.mortar_mm,
                rgb(b.mortar),
                b.mortar_depth,
                b.bevel_mm,
                b.bevel_depth,
                b.tone_depth,
                (b.burnt_share, b.burnt_depth),
                base,
                u,
                s,
            )
            .pipe(|c| {
                let a = nz(sq(b.stain_cell), 3, 31);
                let c = mul(c, 1000 + (a - 512) * b.stain_depth / 512);
                mul(
                    c,
                    1000 - (1000 - ramp(p[1], 0, b.dirt_mm)) * b.dirt_depth / 1000,
                )
            })
        }
        ArchKind::Plaster => {
            let pl = &l.plaster;
            let a = nz(sq(pl.stain_cell), 3, 32);
            let mut c = mul(base, 1000 + (a - 512) * pl.stain_depth / 512);
            let streak = nz([pl.streak_cell, pl.streak_len, pl.streak_cell], 2, 33);
            c = mul(c, 1000 - eased(streak, 560, 800) * pl.streak_depth / 1000);
            // The plaster has fallen away: brick shows, with a dark ragged edge round the hole.
            let pa = nz(sq(pl.patch_cell), 3, 34);
            let inside = eased(pa, pl.patch_from, pl.patch_from + 90);
            let edge = eased(pa, pl.patch_from - 70, pl.patch_from) * (1000 - inside) / 1000;
            c = mul(c, 1000 - edge * pl.patch_edge_depth / 1000);
            if inside > 0 {
                let b = &l.brick;
                let under = brick(
                    pl.patch_course_mm,
                    pl.patch_brick_mm,
                    b.mortar_mm,
                    rgb(b.mortar),
                    b.mortar_depth,
                    b.bevel_mm,
                    b.bevel_depth,
                    b.tone_depth,
                    (b.burnt_share, b.burnt_depth),
                    rgb(pl.patch_colour),
                    u,
                    s,
                );
                c = mix(c, under, inside);
            }
            // Hairline cracks.
            let k = nz(sq(pl.crack_cell), 2, 35);
            let crack = 1000 - eased((k - 512).abs(), 0, pl.crack_width);
            c = mul(c, 1000 - crack * pl.crack_depth / 1000);
            mul(
                c,
                1000 - (1000 - ramp(p[1], 0, pl.damp_mm)) * pl.damp_depth / 1000,
            )
        }
        ArchKind::Planks => {
            let w = &l.planks;
            let board = u.div_euclid(w.board_mm);
            let fx = u.rem_euclid(w.board_mm);
            let tone = cell_hash(board, 17);
            let mut c = mul(base, 1000 + (tone - 500) * w.tone_depth / 500);
            // Weathered grey, in broad patches.
            let weather = eased(nz(sq(w.grey_cell), 2, 36), 380, 780);
            c = mix(c, rgb(w.grey), weather * w.grey_depth / 1000);
            // Grain stretched along the board (s), different on every board.
            let g = fbm(
                [u, s, board.wrapping_mul(977)],
                [w.grain_short, w.grain_long, 1],
                3,
                seed.wrapping_add(37),
            );
            let ring = 1000 - eased((g - 512).abs(), 0, w.grain_width);
            c = mul(c, 1000 - ring * w.grain_depth / 1000);
            // Knots.
            let kn = fbm(
                [u, s, board.wrapping_mul(131)],
                [w.knot_cell, w.knot_cell * 2, w.knot_cell],
                2,
                seed.wrapping_add(38),
            );
            c = mul(
                c,
                1000 - eased(kn, w.knot_from, w.knot_from + 40) * w.knot_depth / 1000,
            );
            // The gap between two boards.
            if fx < w.gap_mm {
                c = mul(c, 1000 - w.gap_depth);
            }
            c
        }
        ArchKind::RoofTile => {
            let t = &l.roof_tile;
            let row = s.div_euclid(t.row_mm);
            let off = if row & 1 == 0 { 0 } else { t.col_mm / 2 };
            let col = (u + off).div_euclid(t.col_mm);
            let fr = s.rem_euclid(t.row_mm);
            let fc = (u + off).rem_euclid(t.col_mm);
            let mut c = mul(
                base,
                1000 + (cell_hash(row, col) - 500) * t.tone_depth / 500,
            );
            let a = nz(sq(t.stain_cell), 3, 39);
            c = mul(c, 1000 + (a - 512) * t.stain_depth / 512);
            // The lap: the dark shadow under the lower edge of a row (the row's lower edge is at small s).
            c = mul(
                c,
                1000 - (1000 - ramp(fr, 0, t.lap_mm)) * t.lap_depth / 1000,
            );
            if fc < t.joint_mm {
                c = mul(c, 1000 - t.joint_depth);
            }
            let m = nz(sq(t.moss_cell), 3, 40);
            mix(
                c,
                rgb(t.moss_colour),
                eased(m, t.moss_from, t.moss_from + 100) * t.moss_depth / 1000,
            )
        }
        ArchKind::Corrugated => {
            let m = &l.corrugated;
            let ph = u.rem_euclid(m.rib_mm);
            // Crest 1000 at the rib's edge of the cell, trough 0 in its middle.
            let crest = ((ph - m.rib_mm / 2).abs() * 2000 / m.rib_mm).clamp(0, 1000);
            let mut c = mul(base, 1000 - m.rib_depth / 2 + m.rib_depth * crest / 1000);
            // Rust, in patches that follow the sheet's streaks (the rain runs down the slope).
            let patch = on_face(m.rust_cell, m.rust_cell * 2, 3, 41);
            let streak = on_face(m.streak_cell, m.streak_len, 2, 42);
            c = mix(
                c,
                rgb(m.rust_colour),
                eased(patch, m.rust_from, m.rust_from + 110) * m.rust_depth / 1000,
            );
            c = mul(c, 1000 - eased(streak, 560, 800) * m.streak_depth / 1000);
            // The overlap of two sheets: a dark line and a light lip every `sheet_mm`.
            let sh = u.rem_euclid(m.sheet_mm);
            if sh < m.overlap_mm {
                let lip = if sh < m.overlap_mm / 4 {
                    1000 - m.overlap_depth
                } else {
                    1000 + m.overlap_depth / 4
                };
                c = mul(c, lip);
            }
            // Bolt heads on the crests.
            let dx = ph.min(m.rib_mm - ph);
            let dy = (s.rem_euclid(m.bolt_pitch_mm) - m.bolt_pitch_mm / 2).abs();
            let r = m.bolt_mm / 2;
            if dx * dx + dy * dy < r * r {
                c = mul(c, 1000 + m.bolt_depth / 2);
            }
            c
        }
        ArchKind::Canvas => {
            let v = &l.canvas;
            let wv = v.weave_mm;
            let cell = (u.div_euclid(wv) + s.div_euclid(wv)) & 1;
            let thread = (u.rem_euclid(wv) * 1000 / wv - 500).abs();
            let weave = if cell == 0 { thread } else { 500 - thread };
            let tone = nz(sq(v.tone_cell), 2, 43);
            let mut c = mul(base, 1000 + (tone - 512) * v.tone_depth / 512);
            c = mul(c, 1000 - (500 - weave).clamp(0, 500) * v.weave_depth / 500);
            // Sewn panel seams, running down the cloth.
            if u.rem_euclid(v.panel_mm) < v.seam_mm {
                c = mul(c, 1000 - v.seam_depth);
            }
            // Folds (WP11.12l-1): a height field of long soft ridges; its slope lights one flank and shades the other,
            // its low parts are creases. Both numbers 0 leaves the cloth flat.
            if v.fold_height > 0 || v.fold_depth > 0 {
                let h = |du: i32| {
                    fbm(
                        [u + du, s, 0],
                        [v.fold_cell, v.fold_len, 1],
                        2,
                        seed.wrapping_add(48),
                    )
                };
                let d = (v.fold_cell / 3).max(1);
                let slope = h(d) - h(-d);
                c = mul(c, 1000 + slope * v.fold_height / 512);
                c = mul(
                    c,
                    1000 - (1000 - eased(h(0), 300, 600)) * v.fold_depth / 1000,
                );
            }
            // The sun bleaches what faces up; mud splashes the foot.
            if n[1] > 0 {
                c = mix(c, [255, 250, 235], n[1] * v.fade_depth / 1000);
            }
            mix(
                c,
                rgb(v.dirt),
                (1000 - ramp(p[1], 0, v.dirt_mm)) * v.dirt_depth / 1000,
            )
        }
        ArchKind::Concrete => {
            let k = &l.concrete;
            let (pc, pr) = (u.div_euclid(k.panel_mm), s.div_euclid(k.lift_mm));
            let mut c = mul(base, 1000 + (cell_hash(pc, pr) - 500) * k.panel_depth / 500);
            let cloud = nz(sq(k.tone_cell), 3, 49);
            c = mul(c, 1000 + (cloud - 512) * k.tone_depth / 512);
            // Rain runs down the face and leaves dark streaks.
            let streak = on_face(k.streak_cell, k.streak_len, 2, 50);
            c = mul(c, 1000 - eased(streak, 560, 800) * k.streak_depth / 1000);
            // Aggregate specks.
            let speck = nz(sq(k.speck_cell), 1, 51);
            c = mul(
                c,
                1000 - eased(speck, k.speck_from, k.speck_from + 60) * k.speck_depth / 1000,
            );
            // Tie holes on a grid inside every panel.
            let (tu, ts) = (
                u.rem_euclid(k.tie_pitch_mm) - k.tie_pitch_mm / 2,
                s.rem_euclid(k.tie_pitch_mm) - k.tie_pitch_mm / 2,
            );
            let r = k.tie_mm / 2;
            if tu * tu + ts * ts < r * r {
                c = mul(c, 1000 - k.tie_depth);
            }
            // The joints between panels and pour lifts.
            if u.rem_euclid(k.panel_mm) < k.joint_mm || s.rem_euclid(k.lift_mm) < k.joint_mm {
                c = mul(c, 1000 - k.joint_depth);
            }
            mul(
                c,
                1000 - (1000 - ramp(p[1], 0, k.damp_mm)) * k.damp_depth / 1000,
            )
        }
        ArchKind::Plate => {
            let q = &l.plate;
            let (pc, pr) = (u.div_euclid(q.plate_w), s.div_euclid(q.plate_h));
            let mut c = mul(base, 1000 + (cell_hash(pc, pr) - 500) * q.tone_depth / 500);
            let patch = nz(sq(q.rust_cell), 3, 52);
            c = mix(
                c,
                rgb(q.rust_colour),
                eased(patch, q.rust_from, q.rust_from + 110) * q.rust_depth / 1000,
            );
            let worn = nz(sq(q.wear_cell), 2, 53);
            c = mix(
                c,
                rgb(q.wear_colour),
                eased(worn, q.wear_from, q.wear_from + 80) * q.wear_depth / 1000,
            );
            let streak = on_face(q.streak_cell, q.streak_len, 2, 54);
            c = mul(c, 1000 - eased(streak, 560, 800) * q.streak_depth / 1000);
            // Rivets in a row inside every seam (the pitch along the seam, the row `rivet_off_mm` in from it).
            let (fu, fs) = (u.rem_euclid(q.plate_w), s.rem_euclid(q.plate_h));
            let r = q.rivet_mm / 2;
            let along = |t: i32| (t.rem_euclid(q.rivet_pitch_mm) - q.rivet_pitch_mm / 2).abs();
            let rivet_v = (fu - q.rivet_off_mm).abs().pow(2) + along(s).pow(2) < r * r;
            let rivet_h = (fs - q.rivet_off_mm).abs().pow(2) + along(u).pow(2) < r * r;
            if rivet_v || rivet_h {
                c = mul(c, 1000 + q.rivet_depth / 2);
            }
            if fu < q.seam_mm || fs < q.seam_mm {
                c = mul(c, 1000 - q.seam_depth);
            }
            mul(
                c,
                1000 - (1000 - ramp(p[1], 0, q.dirt_mm)) * q.dirt_depth / 1000,
            )
        }
        ArchKind::Hessian | ArchKind::Sacking => {
            let h = &l.hessian;
            let wv = h.weave_mm;
            let cell = (u.div_euclid(wv) + s.div_euclid(wv)) & 1;
            let thread = (u.rem_euclid(wv) * 1000 / wv - 500).abs();
            let weave = if cell == 0 { thread } else { 500 - thread };
            let tone = nz(sq(h.tone_cell), 2, 44);
            let mut c = mul(base, 1000 + (tone - 512) * h.tone_depth / 512);
            // Camouflage: two blotch colours in patches.
            let depth = if kind == ArchKind::Sacking {
                0
            } else {
                h.blotch_depth
            };
            let a = nz(sq(h.blotch_cell), 3, 45);
            let b = nz(sq(h.blotch_cell * 2 / 3), 3, 46);
            c = mix(
                c,
                rgb(h.blotch_a),
                eased(a, h.blotch_from, h.blotch_from + 90) * depth / 1000,
            );
            c = mix(
                c,
                rgb(h.blotch_b),
                eased(b, h.blotch_from + 40, h.blotch_from + 130) * depth / 1000,
            );
            // The weave shows dark gaps between the threads.
            c = mul(c, 1000 - (500 - weave).clamp(0, 500) * h.weave_depth / 500);
            let gap = (u.rem_euclid(wv) < wv / 4) || (s.rem_euclid(wv) < wv / 4);
            if gap {
                c = mul(c, 1000 - h.gap_depth);
            }
            // Frayed, worn threads.
            let f = nz(sq(h.fray_cell), 1, 47);
            mul(c, 1000 - eased(f, 700, 900) * h.fray_depth / 1000)
        }
    }
}

/// A running bond of bricks: courses `course` high, bricks `brick` long, a joint of `mortar`.
#[allow(clippy::too_many_arguments)] // the numbers of a layer, handed on as they are
fn brick(
    course: i32,
    brick: i32,
    mortar_mm: i32,
    mortar: [i32; 3],
    mortar_depth: i32,
    bevel_mm: i32,
    bevel_depth: i32,
    tone_depth: i32,
    burnt: (i32, i32),
    base: [i32; 3],
    u: i32,
    s: i32,
) -> [i32; 3] {
    let row = s.div_euclid(course);
    let off = if row & 1 == 0 { 0 } else { brick / 2 };
    let uu = u + off;
    let col = uu.div_euclid(brick);
    let (fr, fc) = (s.rem_euclid(course), uu.rem_euclid(brick));
    let hash = cell_hash(row, col);
    let mut c = mul(base, 1000 + (hash - 500) * tone_depth / 500);
    if cell_hash(col, row.wrapping_add(5)) < burnt.0 {
        c = mul(c, 1000 - burnt.1);
    }
    if fr < mortar_mm || fc < mortar_mm {
        return mix(c, mortar, mortar_depth);
    }
    // Soft edge: darker within `bevel` of the joint.
    let d = (fr - mortar_mm)
        .min(course - fr)
        .min(fc - mortar_mm)
        .min(brick - fc);
    mul(
        c,
        1000 - (1000 - ramp(d, 0, bevel_mm.max(1))) * bevel_depth / 1000,
    )
}

/// `x.pipe(f)`: a call in the middle of an expression.
trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for T {}
