//! The cloth pieces of the v6 structures (WP11.12l-1): a canvas over bays between poles, a cloth thrown over a stack,
//! a plank hut under a canvas roof and a door flap tied back. Same rules as the kit's pieces
//! ([`crate::v6::kit::architecture`]): a function of the config and a [`Lod`], a mesh in its own frame (y up, standing
//! on y = 0, centred on x = z = 0), a coarser form at every level, kit materials only. The numbers are the `cloth`
//! section of `assets/design/structures_v6.ron`; the folds and creases the eye reads are the painter's
//! (`canvas.fold_*` of `model_paint_arch.ron`), these pieces give it the sag, the pleats and the hang.

use crate::kit::{Lod, Mat, Mesh, P};
use crate::v6::kit::arch_config::ArchConfig;
use crate::v6::kit::architecture::{Opening, OpeningKind, WallSpec, wall};
use crate::v6::kit::props::sagging_sheet;
use crate::v6::props::geo::{block, tri, tube};

use super::config::Cloth;

/// Cells at `lod`: halved per level, never under 1.
fn cells(n: i32, lod: Lod) -> i32 {
    (n >> lod.0).max(1)
}

/// A grid of `nx` by `nz` cells whose corner `(i, j)` is `point(i, j)`: the top face looks along `n` (per mille), the
/// underside `thick` mm below it against `n`.
fn grid(
    (nx, nz): (i32, i32),
    point: &dyn Fn(i32, i32) -> P,
    n: [i32; 3],
    thick: i32,
    (top, under): (Mat, Mat),
) -> Mesh {
    let mut m = Mesh::new();
    let out = n.map(i64::from);
    let back = out.map(|c| -c);
    let d = |p: P| [0, 1, 2].map(|k| p[k] - n[k] * thick / 1000);
    for i in 0..nx {
        for j in 0..nz {
            let q = [
                point(i, j),
                point(i + 1, j),
                point(i + 1, j + 1),
                point(i, j + 1),
            ];
            for (a, b, c) in [(q[0], q[1], q[2]), (q[0], q[2], q[3])] {
                tri(&mut m, a, b, c, top, 1000, out);
                tri(&mut m, d(a), d(b), d(c), under, 1000, back);
            }
        }
    }
    m
}

/// A sheet between four corners (back-left, back-right, front-right, front-left, as the kit's sagging sheet) that
/// bulges `bulge` mm in the middle (zero along the edges).
fn sheet(
    corners: [P; 4],
    cells: (i32, i32),
    bulge: [i32; 3],
    n: [i32; 3],
    thick: i32,
    mats: (Mat, Mat),
) -> Mesh {
    let (nx, nz) = cells;
    let lerp = |a: i32, b: i32, t: i32, of: i32| a + (b - a) * t / of;
    let point = |i: i32, j: i32| -> P {
        let back = [0, 1, 2].map(|q| lerp(corners[0][q], corners[1][q], i, nx));
        let front = [0, 1, 2].map(|q| lerp(corners[3][q], corners[2][q], i, nx));
        let p = [0, 1, 2].map(|q| lerp(back[q], front[q], j, nz));
        let f = 4000 * i * (nx - i) / (nx * nx) * (4000 * j * (nz - j) / (nz * nz)) / 1000;
        [0, 1, 2].map(|q| p[q] + bulge[q] * f / 1000)
    };
    grid((nx, nz), &point, n, thick, mats)
}

fn canvas(k: &ArchConfig) -> (Mat, Mat) {
    (k.mat("arch_canvas"), k.mat("arch_canvas_dark"))
}

/// A canvas stretched over `bays` bays between rows of poles, every bay sagging between its four pole tops
/// ([`sagging_sheet`]); the poles are timber. Along x, centred.
pub fn spans(k: &ArchConfig, cc: &Cloth, lod: Lod) -> Mesh {
    let s = &cc.spans;
    let (bx, bz) = (s.bays.0, s.bays.1);
    let (w, d) = (bx * s.bay_mm.0, bz * s.bay_mm.1);
    let at = |i: i32, j: i32| {
        [
            -w / 2 + i * s.bay_mm.0,
            s.pole_h_mm,
            -d / 2 + j * s.bay_mm.1,
        ]
    };
    let mut m = Mesh::new();
    let n = (cells(s.cells.0, lod), cells(s.cells.1, lod));
    for i in 0..bx {
        for j in 0..bz {
            m.add(sagging_sheet(
                [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)],
                n,
                (s.sag_mm, 0),
                s.thick_mm,
                canvas(k),
            ));
        }
    }
    let sides = match lod.0 {
        0 => 6,
        1 => 4,
        _ => 3,
    };
    for i in 0..=bx {
        for j in 0..=bz {
            // Level 2 keeps the four corner poles only.
            if lod.0 >= 2 && !((i == 0 || i == bx) && (j == 0 || j == bz)) {
                continue;
            }
            let p = at(i, j);
            m.add(tube(
                [p[0], 0, p[2]],
                [p[0], s.pole_h_mm + 60, p[2]],
                s.pole_r_mm,
                s.pole_r_mm * 8 / 10,
                sides,
                k.mat("arch_timber"),
                1000,
            ));
        }
    }
    m
}

/// Cloth thrown over a stack of crates: a sagging top, four skirts that flare out and hang in pleats to `hem_mm`
/// above the ground, and the crates' own lower rim showing under the hem. The skirts of two sides share their corner
/// columns, so the cloth is closed.
pub fn draped_stack(k: &ArchConfig, cc: &Cloth, lod: Lod) -> Mesh {
    let s = &cc.drape;
    let (sw, sd, sh) = s.stack_mm;
    let (a0, b0, top) = (sw / 2 + s.off_mm, sd / 2 + s.off_mm, sh + s.off_mm);
    let mats = canvas(k);
    let mut m = Mesh::new();
    // The crates: a box up to the hem, so nothing shows through under it.
    m.add(block(
        [-sw / 2, 0, -sd / 2],
        [sw / 2, sh, sd / 2],
        k.mat("arch_planks_old"),
        1000,
    ));
    let nx = cells(s.cells.0, lod);
    let nz = cells(s.cells.1, lod);
    m.add(sheet(
        [
            [-a0, top, -b0],
            [a0, top, -b0],
            [a0, top, b0],
            [-a0, top, b0],
        ],
        (nx, (nx * b0 / a0).max(1)),
        [0, -s.sag_mm, 0],
        [0, 1000, 0],
        s.thick_mm,
        mats,
    ));
    // The skirts: row j goes from the top edge (0) to the hem (nz); the loop flares to `flare` mm further out at the hem.
    let flare = s.off_mm * 2;
    let ring = |j: i32| {
        let (a, b) = (a0 + flare * j / nz, b0 + flare * j / nz);
        [[-a, 0, -b], [a, 0, -b], [a, 0, b], [-a, 0, b]]
    };
    for side in 0..4 {
        let (c0, c1) = (side, (side + 1) % 4);
        let along = if side % 2 == 0 {
            nx
        } else {
            (nx * b0 / a0).max(1)
        };
        // At most `pleats`, fewer at the far levels, and never more than a pleat per two cells (a smaller count is
        // sampled at its peaks; a pleat per cell would be sampled at its feet and vanish).
        let pleats = (s.pleats >> lod.0).min(along / 2).max(1);
        let normal: [i32; 3] = match side {
            0 => [0, 0, -1000],
            1 => [1000, 0, 0],
            2 => [0, 0, 1000],
            _ => [-1000, 0, 0],
        };
        let point = |i: i32, j: i32| -> P {
            let (r0, r1) = (ring(j)[c0 as usize], ring(j)[c1 as usize]);
            let t = 1000 * i / along;
            // Triangle wave, zero at both ends (the corners) and at every pleat's edge.
            let ph = t * pleats % 1000;
            let wave = if ph < 500 { ph } else { 1000 - ph };
            let out = s.pleat_mm * wave / 500 * j / nz;
            let y = top - (top - s.hem_mm) * j / nz;
            [
                r0[0] + (r1[0] - r0[0]) * i / along + normal[0] * out / 1000,
                y,
                r0[2] + (r1[2] - r0[2]) * i / along + normal[2] * out / 1000,
            ]
        };
        m.add(grid((along, nz), &point, normal, s.thick_mm, mats));
    }
    m
}

/// A door flap: a canvas hung from a header at y = `h_mm` (hanging down to y = 0 at its outer edge, the wall plane at
/// z = 0, bulging towards +z), its inner lower corner tied up and aside by a rope to a hook. Centred on x = 0.
pub fn flap(k: &ArchConfig, cc: &Cloth, lod: Lod) -> Mesh {
    let f = &cc.flap;
    let (hw, h) = (f.w_mm / 2, f.h_mm);
    let tied = [hw - f.tie_in_mm, f.tie_up_mm, 60];
    let m = sheet(
        [[-hw, h, 0], [hw, h, 0], tied, [-hw, 0, 0]],
        (cells(f.cells.0, lod), cells(f.cells.1, lod).max(2)),
        [0, 0, f.sag_mm],
        [0, 0, 1000],
        f.thick_mm,
        canvas(k),
    );
    let mut m = m;
    if lod.0 == 0 {
        let r = 9;
        m.add(tube(
            tied,
            [hw, h - 120, 80],
            r,
            r * 7 / 10,
            3,
            k.mat("arch_rope"),
            1000,
        ));
        // The header the flap hangs from.
        m.add(block(
            [-hw - 60, h, -30],
            [hw + 60, h + 70, 60],
            k.mat("arch_timber"),
            1000,
        ));
    }
    m
}

/// A plank hut under a canvas roof: four plank walls `wall_mm` high, a ridge roof of two sagging canvas slopes with
/// an eave, the gables closed in canvas, a door in the +x end with its flap tied back. Ridge along x.
pub fn canvas_hut(k: &ArchConfig, cc: &Cloth, lod: Lod) -> Mesh {
    let s = &cc.hut;
    let (hl, hw) = (s.len_mm / 2, s.width_mm / 2);
    let t = 140;
    let mats = canvas(k);
    let mut m = Mesh::new();
    let plain = |len: i32, door: bool| WallSpec {
        len,
        h: s.wall_mm,
        thick: t,
        finish: "arch_planks",
        openings: if door {
            vec![Opening {
                kind: OpeningKind::Door,
                x: 0,
                w: s.door_w_mm,
                y: 0,
                h: s.door_h_mm,
                shutters: false,
            }]
        } else {
            Vec::new()
        },
    };
    let put = |w: Mesh, quarters: u8, at: P| w.turned_y(quarters).moved(at);
    m.add(put(
        wall(k, lod, &plain(s.len_mm, false)),
        0,
        [0, 0, hw - t / 2],
    ));
    m.add(put(
        wall(k, lod, &plain(s.len_mm, false)),
        2,
        [0, 0, -hw + t / 2],
    ));
    m.add(put(
        wall(k, lod, &plain(s.width_mm - 2 * t, true)),
        1,
        [hl - t / 2, 0, 0],
    ));
    m.add(put(
        wall(k, lod, &plain(s.width_mm - 2 * t, false)),
        3,
        [-hl + t / 2, 0, 0],
    ));
    // The roof: the slope runs on past the wall by the eave.
    let rise = s.ridge_mm - s.wall_mm;
    let ex = s.eave_mm;
    let (rl, rw) = (hl + ex, hw + ex);
    let eave_y = s.wall_mm - ex * rise / hw;
    let nx = cells(4, lod);
    for side in [1, -1] {
        m.add(sagging_sheet(
            [
                [-rl, s.ridge_mm, 0],
                [rl, s.ridge_mm, 0],
                [rl, eave_y, side * rw],
                [-rl, eave_y, side * rw],
            ],
            (nx, if lod.0 >= 2 { 1 } else { 2 }),
            (s.sag_mm, 0),
            18,
            mats,
        ));
    }
    // The gables above the end walls.
    if lod.0 < 2 {
        for sx in [-1, 1] {
            let x = sx * rl;
            let o = [i64::from(sx), 0, 0];
            tri(
                &mut m,
                [x, s.wall_mm - 40, -hw],
                [x, s.wall_mm - 40, hw],
                [x, s.ridge_mm, 0],
                mats.0,
                1000,
                o,
            );
        }
    }
    if lod.0 == 0 {
        // The door flap on the +x end, hung inside the door's top.
        m.add(put(
            flap(k, cc, lod),
            1,
            [hl + 30, s.door_h_mm - cc.flap.h_mm, 0],
        ));
        // A ridge pole.
        m.add(tube(
            [-rl, s.ridge_mm + 10, 0],
            [rl, s.ridge_mm + 10, 0],
            45,
            40,
            4,
            k.mat("arch_timber"),
            1000,
        ));
    }
    m
}
