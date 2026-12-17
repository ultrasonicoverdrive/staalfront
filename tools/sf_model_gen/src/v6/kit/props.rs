//! The prop pieces of the v6 kit (WP11.12i): sandbag runs, camo nets, tents and tarps, barbed-wire posts, piles of
//! crates, pallets and drums, floodlight poles, lattice masts, telegraph poles. Same rules as [`super::architecture`]:
//! a function of the [`ArchConfig`] and a [`Lod`], a mesh in its own frame (x along the length, y up, standing on
//! y = 0 and centred on x = z = 0), a coarser form at every level.
//!
//! The shipped sandbag wall of WP11.12o (`props::built::sandbag_wall`) is not rebuilt from this: its 40 files are pinned,
//! and a wall of exactly 4000 mm with its own tables is another piece than a run of any length.

use crate::kit::{Lod, Mat, Mesh, P, lathe, lathe_x};
use crate::v6::props::geo::{Lump, block, hm, jit, lump, tri, tube, turned};

use super::arch_config::ArchConfig;

fn bx(k: &ArchConfig, lo: P, hi: P, name: &str) -> Mesh {
    block(lo, hi, k.mat(name), 1000)
}

/// A run of sandbags: `courses` courses of pillows `sandbag.len` long, every course shifted half a bag, a little crooked.
/// Level 0 builds every bag (a lumpy ellipsoid); levels 1 and 2 one lumpy strip a course.
pub fn sandbag_run(k: &ArchConfig, lod: Lod, run: i32, courses: i32) -> Mesh {
    let mut m = Mesh::new();
    let (len, h, w, step) = (
        k.d("sandbag.len"),
        k.d("sandbag.h"),
        k.d("sandbag.w"),
        k.d("sandbag.step"),
    );
    let (rings, segs, jitter) = (
        k.d("sandbag.rings") as u32,
        k.d("sandbag.segs") as u32,
        k.d("sandbag.jitter"),
    );
    let mats = [
        k.mat("arch_sandbag_dark"),
        k.mat("arch_sandbag"),
        k.mat("arch_sandbag_light"),
    ];
    for c in 0..courses {
        let y = h / 2 + c * step;
        if lod.0 == 0 {
            let n = run / len;
            let shift = if c % 2 == 1 { len / 2 } else { 0 };
            let x0 = -run / 2 + (run - n * len) / 2 + shift;
            for i in 0..n {
                let seed = 900 + c as u32 * 40 + i as u32;
                // A shifted course has one bag fewer, so it stays inside the run.
                if shift > 0 && i == n - 1 {
                    continue;
                }
                m.add(lump(&Lump {
                    c: [
                        x0 + i * len + len / 2,
                        y + jit(seed, 1, 12),
                        jit(seed, 2, 25),
                    ],
                    r: [len / 2 - 15, h / 2, w / 2],
                    seed,
                    rings,
                    segs,
                    jitter,
                    below: 700,
                    mats: [mats[(i % 3) as usize], mats[1], mats[2]],
                    tone: 940 + hm(seed, 3) * 100 / 1000,
                }));
            }
        } else {
            m.add(lump(&Lump {
                c: [0, y, 0],
                r: [run / 2, h / 2, w / 2],
                seed: 950 + c as u32,
                rings: 2,
                segs: if lod.0 == 1 { 6 } else { 4 },
                jitter: jitter * 3 / 2,
                below: 700,
                mats,
                tone: 960,
            }));
        }
    }
    m
}

/// A sheet hung between four corners (`[P; 4]` in the order back-left, back-right, front-right, front-left), a grid of
/// `grid = (nx, nz)` cells that sag `sag` mm in the middle (zero along the edges) and have a hem `scallop` mm lower at
/// every second edge point (`sag_hem = (sag, scallop)`). The top is `top`, the underside (`thick` below) `under`; a sheet of cloth, opaque.
pub fn sagging_sheet(
    corners: [P; 4],
    grid: (i32, i32),
    sag_hem: (i32, i32),
    thick: i32,
    mats: (Mat, Mat),
) -> Mesh {
    let (nx, nz) = grid;
    let (sag, scallop) = sag_hem;
    let (top, under) = mats;
    let mut m = Mesh::new();
    let lerp = |a: i32, b: i32, t: i32, of: i32| a + (b - a) * t / of;
    let point = |i: i32, j: i32| -> P {
        // Along the back edge (corners 0 -> 1) and the front edge (3 -> 2), then across.
        let back = [0, 1, 2].map(|q| lerp(corners[0][q], corners[1][q], i, nx));
        let front = [0, 1, 2].map(|q| lerp(corners[3][q], corners[2][q], i, nx));
        let mut p = [0, 1, 2].map(|q| lerp(back[q], front[q], j, nz));
        // 4 u (1 - u) per mille over each axis: 0 on the edges, 1000 in the middle.
        let fu = 4000 * i * (nx - i) / (nx * nx);
        let fv = 4000 * j * (nz - j) / (nz * nz);
        p[1] -= sag * fu / 1000 * fv / 1000;
        let edge = i == 0 || i == nx || j == 0 || j == nz;
        if edge && (i + j) % 2 == 1 {
            p[1] -= scallop;
        }
        p
    };
    for i in 0..nx {
        for j in 0..nz {
            let q = [
                point(i, j),
                point(i + 1, j),
                point(i + 1, j + 1),
                point(i, j + 1),
            ];
            for (a, b, c) in [(q[0], q[1], q[2]), (q[0], q[2], q[3])] {
                tri(&mut m, a, b, c, top, 1000, [0, 1, 0]);
                let d = |p: P| [p[0], p[1] - thick, p[2]];
                tri(&mut m, d(a), d(b), d(c), under, 1000, [0, -1, 0]);
            }
        }
    }
    m
}

/// A camouflage net: an opaque hessian sheet `net.w` by `net.d` at `net.h`, sagging `net.sag`, a scalloped hem, on four
/// poles. Level 1 has half the cells, level 2 a single sag.
pub fn camo_net(k: &ArchConfig, lod: Lod, w: i32, d: i32, h: i32) -> Mesh {
    let (hw, hd) = (w / 2, d / 2);
    let shrink = |n: i32| (n >> lod.0).max(2);
    let sheet = sagging_sheet(
        [[-hw, h, -hd], [hw, h, -hd], [hw, h, hd], [-hw, h, hd]],
        (shrink(k.d("net.nx")), shrink(k.d("net.nz"))),
        (
            k.d("net.sag"),
            if lod.0 == 0 { k.d("net.scallop") } else { 0 },
        ),
        k.d("net.thick"),
        (k.mat("arch_hessian"), k.mat("arch_hessian_dark")),
    );
    let mut m = sheet;
    let (r, sides) = (k.d("net.pole_r"), if lod.0 == 0 { 6 } else { 4 });
    for (x, z) in [(-hw, -hd), (hw, -hd), (hw, hd), (-hw, hd)] {
        m.add(tube(
            [x, 0, z],
            [x, h + 100, z],
            r,
            r * 8 / 10,
            sides,
            k.mat("arch_timber"),
            1000,
        ));
    }
    m
}

/// A ridge tent of canvas: two sagging slopes from the ridge to the ground, closed gables with a flap, two poles, guy
/// ropes. Ridge along x.
pub fn tent(k: &ArchConfig, lod: Lod, len: i32, w: i32, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let (hl, hw) = (len / 2, w / 2);
    let sag = k.d("tent.sag");
    let canvas = k.mat("arch_canvas");
    let dark = k.mat("arch_canvas_dark");
    let n = if lod.0 == 0 { 4 } else { 1 };
    for side in [1, -1] {
        // The slope as a sheet whose ridge sags: corners (ridge ends, ground ends).
        m.add(sagging_sheet(
            [
                [-hl, h, 0],
                [hl, h, 0],
                [hl, 0, side * hw],
                [-hl, 0, side * hw],
            ],
            (n, 1),
            (sag, 0),
            20,
            (canvas, dark),
        ));
    }
    if lod.0 >= 2 {
        return m;
    }
    // The gables, with the entrance flap slit down the middle at the front.
    for sx in [-1, 1] {
        let x = sx * hl;
        let o = [i64::from(sx), 0, 0];
        tri(&mut m, [x, 0, -hw], [x, 0, hw], [x, h, 0], canvas, 1000, o);
        if lod.0 == 0 && sx > 0 {
            let f = k.d("tent.flap");
            tri(
                &mut m,
                [x + 6, 0, -hw / 6],
                [x + 6 + f / 4, 0, 0],
                [x + 6, h * 2 / 3, 0],
                dark,
                1000,
                o,
            );
        }
    }
    if lod.0 == 0 {
        let pole = k.d("tent.rope_r") * 2;
        for sx in [-1, 1] {
            m.add(tube(
                [sx * hl, 0, 0],
                [sx * hl, h + 60, 0],
                pole,
                pole * 8 / 10,
                4,
                k.mat("arch_timber"),
                1000,
            ));
        }
        let r = k.d("tent.rope_r");
        for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            m.add(tube(
                [sx * (hl + 700), 0, sz * (hw + 400)],
                [sx * hl, h * 4 / 5, sz * hw / 2],
                r,
                r * 6 / 10,
                3,
                k.mat("arch_rope"),
                1000,
            ));
        }
    }
    m
}

/// A tarp shelter: a sheet of canvas on four poles, high at the back, low at the front, sagging; a lean-to awning.
pub fn tarp(k: &ArchConfig, lod: Lod, w: i32, d: i32, hi: i32, lo: i32) -> Mesh {
    let (hw, hd) = (w / 2, d / 2);
    let n = k.d("tarp.n") >> lod.0.min(2);
    let n = n.max(2);
    let mut m = sagging_sheet(
        [[-hw, hi, -hd], [hw, hi, -hd], [hw, lo, hd], [-hw, lo, hd]],
        (n, (n / 2).max(2)),
        (k.d("tarp.sag"), 0),
        18,
        (k.mat("arch_canvas"), k.mat("arch_canvas_dark")),
    );
    let r = k.d("tarp.pole_r");
    for (x, z, top) in [(-hw, -hd, hi), (hw, -hd, hi), (hw, hd, lo), (-hw, hd, lo)] {
        m.add(tube(
            [x, 0, z],
            [x, top + 60, z],
            r,
            r * 8 / 10,
            if lod.0 == 0 { 5 } else { 4 },
            k.mat("arch_timber"),
            1000,
        ));
    }
    m
}

/// Barbed-wire posts: `wire.posts` posts `wire.span` apart along x, `wire.strands` strands of wire sagging `wire.sag`
/// between them. Level 1 straight strands (two), level 2 posts and the top strand.
pub fn wire_posts(k: &ArchConfig, lod: Lod, posts: i32, span: i32, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let (pr, sr) = (k.d("wire.post_r"), k.d("wire.strand_r"));
    let x0 = -(posts - 1) * span / 2;
    for i in 0..posts {
        let x = x0 + i * span;
        m.add(tube(
            [x, 0, 0],
            [x, h, 0],
            pr,
            pr * 8 / 10,
            if lod.0 == 0 { 6 } else { 4 },
            k.mat("arch_timber"),
            1000,
        ));
    }
    let strands = match lod.0 {
        0 => k.d("wire.strands"),
        1 => 2,
        _ => 1,
    };
    let sag = k.d("wire.sag");
    let pieces = if lod.0 == 0 { 4 } else { 1 };
    for s in 0..strands {
        let y = h * (strands - s) / (strands + 1) + h / 8;
        for i in 0..posts - 1 {
            for q in 0..pieces {
                let at = |t: i32| -> P {
                    let u = 4000 * t * (pieces - t) / (pieces * pieces);
                    [x0 + i * span + span * t / pieces, y - sag * u / 1000, 0]
                };
                m.add(tube(at(q), at(q + 1), sr, sr, 3, k.mat("arch_wire"), 1000));
            }
        }
    }
    m
}

/// A single crate: a box with battens round its lid (level 0).
fn crate_one(k: &ArchConfig, lod: Lod, w: i32, h: i32, d: i32) -> Mesh {
    let mut m = bx(k, [-w / 2, 0, -d / 2], [w / 2, h, d / 2], "arch_planks");
    if lod.0 == 0 {
        let s = k.d("crate.slat");
        let e = 8;
        for z in [-d / 2 + s / 2, d / 2 - s / 2] {
            m.add(bx(
                k,
                [-w / 2, h, z - s / 2],
                [w / 2, h + e, z + s / 2],
                "arch_planks_old",
            ));
        }
        for x in [-w / 2 + s / 2, w / 2 - s / 2] {
            m.add(bx(
                k,
                [x - s / 2, h, -d / 2 + s],
                [x + s / 2, h + e, d / 2 - s],
                "arch_planks_old",
            ));
        }
    }
    m
}

/// A pile of crates: two on the ground, one on top of them, one fallen on its side, each turned a little.
pub fn crate_pile(k: &ArchConfig, lod: Lod) -> Mesh {
    let (w, h, d) = (k.d("crate.w"), k.d("crate.h"), k.d("crate.d"));
    let mut m = Mesh::new();
    let put = |m: &mut Mesh, c: P, turn: i32| {
        m.add(turned(crate_one(k, lod, w, h, d), [0, 0, 0], turn, 0).moved(c));
    };
    put(&mut m, [-w / 2 - 20, 0, 0], 1);
    put(&mut m, [w / 2 + 20, 0, 40], -2);
    put(&mut m, [0, h + 8, 10], 3);
    if lod.0 <= 1 {
        put(&mut m, [w * 3 / 2, 0, -d / 2 - 200], 9);
    }
    m
}

/// One pallet: `pallet.board` wide boards on top and bottom, three stringers between.
fn pallet_one(k: &ArchConfig, lod: Lod, w: i32, d: i32, h: i32, board: i32) -> Mesh {
    let mut m = Mesh::new();
    let deck = h / 4;
    if lod.0 >= 2 {
        m.add(bx(k, [-w / 2, 0, -d / 2], [w / 2, h, d / 2], "arch_planks"));
        return m;
    }
    if lod.0 == 1 {
        m.add(bx(
            k,
            [-w / 2, h - deck, -d / 2],
            [w / 2, h, d / 2],
            "arch_planks",
        ));
        m.add(bx(
            k,
            [-w / 2, 0, -d / 2],
            [w / 2, h - deck, d / 2],
            "arch_planks_old",
        ));
        return m;
    }
    let n = 5;
    for i in 0..n {
        let z = -d / 2 + i * (d - board) / (n - 1);
        m.add(bx(
            k,
            [-w / 2, h - deck, z],
            [w / 2, h, z + board],
            "arch_planks",
        ));
    }
    for i in 0..3 {
        let x = -w / 2 + i * (w - board) / 2;
        m.add(bx(
            k,
            [x, deck, -d / 2],
            [x + board, h - deck, d / 2],
            "arch_planks_old",
        ));
        m.add(bx(
            k,
            [-w / 2 + i * (w - board) / 2, 0, -d / 2],
            [-w / 2 + i * (w - board) / 2 + board, deck, d / 2],
            "arch_planks",
        ));
    }
    m
}

/// A stack of `pallet.stack` pallets, each a little off the one under it, with a crate on top at level 0 and 1.
pub fn pallet_stack(k: &ArchConfig, lod: Lod) -> Mesh {
    let (w, d, h, board) = (
        k.d("pallet.w"),
        k.d("pallet.d"),
        k.d("pallet.h"),
        k.d("pallet.board"),
    );
    let n = k.d("pallet.stack");
    let mut m = Mesh::new();
    for i in 0..n {
        let seed = 1200 + i as u32;
        m.add(
            turned(
                pallet_one(k, lod, w, d, h, board),
                [0, 0, 0],
                jit(seed, 1, 2),
                0,
            )
            .moved([jit(seed, 2, 40), i * h, jit(seed, 3, 40)]),
        );
    }
    m
}

/// A drum: a cylinder with two raised hoops (level 0), a plain cylinder at level 1, a square one at level 2.
fn drum_one(k: &ArchConfig, lod: Lod, lying: bool) -> Mesh {
    let (r, h, hoop) = (k.d("barrel.r"), k.d("barrel.h"), k.d("barrel.hoop"));
    let (steel, rib) = (k.mat("arch_drum"), k.mat("arch_drum_rib"));
    let segs = match lod.0 {
        0 => 8,
        1 => 8,
        _ => 4,
    };
    let profile: Vec<(i32, i32)> = if lod.0 == 0 {
        vec![
            (r, 0),
            (r, h / 6),
            (r + hoop / 2, h / 6),
            (r + hoop / 2, h / 6 + hoop),
            (r, h / 6 + hoop),
            (r, h * 5 / 6 - hoop),
            (r + hoop / 2, h * 5 / 6 - hoop),
            (r + hoop / 2, h * 5 / 6),
            (r, h * 5 / 6),
            (r, h),
        ]
    } else {
        vec![(r, 0), (r, h)]
    };
    let bands: Vec<Mat> = (0..profile.len() - 1)
        .map(|i| if matches!(i, 2 | 6) { rib } else { steel })
        .collect();
    if lying {
        lathe_x(&profile, segs, &bands, Some(steel), Some(steel))
    } else {
        lathe(&profile, segs, &bands, Some(steel), Some(steel))
    }
}

/// A pile of drums: four standing in a block, one lying on a corner.
pub fn barrel_pile(k: &ArchConfig, lod: Lod) -> Mesh {
    let r = k.d("barrel.r");
    let mut m = Mesh::new();
    for (i, (x, z)) in [(-r, -r), (r, -r), (-r, r), (r, r)].into_iter().enumerate() {
        let seed = 1300 + i as u32;
        m.add(drum_one(k, lod, false).moved([x + jit(seed, 1, 30), 0, z + jit(seed, 2, 30)]));
    }
    m.add(turned(drum_one(k, lod, true), [0, 0, 0], 5, 0).moved([r * 3, r, 0]));
    m
}

/// A floodlight pole: a tapered pole on a base plate, a cross arm and two lamp heads with a glass face and a visor.
pub fn floodlight_pole(k: &ArchConfig, lod: Lod, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let r = k.d("flood.r");
    let sides = if lod.0 == 0 { 8 } else { 4 };
    m.add(tube(
        [0, 0, 0],
        [0, h, 0],
        r,
        r * 6 / 10,
        sides,
        k.mat("arch_steel"),
        1000,
    ));
    let (arm, lw, lh) = (k.d("flood.arm"), k.d("flood.lamp_w"), k.d("flood.lamp_h"));
    m.add(bx(
        k,
        [-arm / 2, h - 60, -40],
        [arm / 2, h, 40],
        "arch_steel",
    ));
    if lod.0 >= 2 {
        return m;
    }
    for sx in [-1, 1] {
        let x = sx * arm / 2;
        m.add(bx(
            k,
            [x - lw / 2, h, -lh / 2],
            [x + lw / 2, h + lh, lh / 2],
            "arch_steel",
        ));
        if lod.0 == 0 {
            m.add(bx(
                k,
                [x - lw / 2 + 25, h + 25, lh / 2],
                [x + lw / 2 - 25, h + lh - 25, lh / 2 + 30],
                "arch_lamp",
            ));
            m.add(bx(
                k,
                [x - lw / 2 - 20, h + lh, -lh / 2 - 20],
                [x + lw / 2 + 20, h + lh + 25, lh / 2 + 80],
                "arch_steel",
            ));
        }
    }
    if lod.0 == 0 {
        m.add(bx(k, [-r * 3, 0, -r * 3], [r * 3, 80, r * 3], "arch_stone"));
    }
    m
}

/// A lattice mast: four tapered legs, `mast.bays` bays each with a ring of four bars and a diagonal on every face, a
/// mast tip. Level 1 has half the bays, level 2 only the legs.
pub fn lattice_mast(k: &ArchConfig, lod: Lod, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let (base, top) = (k.d("mast.base") / 2, k.d("mast.top") / 2);
    let (lr, br) = (k.d("mast.leg_r"), k.d("mast.bar_r"));
    let bays = match lod.0 {
        0 => k.d("mast.bays"),
        1 => (k.d("mast.bays") / 2).max(2),
        _ => 1,
    };
    let steel = k.mat("arch_steel");
    let half = |y: i32| base + (top - base) * y / h;
    let signs = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
    for (sx, sz) in signs {
        m.add(tube(
            [sx * base, 0, sz * base],
            [sx * top, h, sz * top],
            lr,
            lr * 7 / 10,
            4,
            steel,
            1000,
        ));
    }
    if lod.0 >= 2 {
        return m;
    }
    for b in 0..=bays {
        let y = h * b / bays;
        let hv = half(y);
        for i in 0..4 {
            let (a, c) = (signs[i], signs[(i + 1) % 4]);
            m.add(tube(
                [a.0 * hv, y, a.1 * hv],
                [c.0 * hv, y, c.1 * hv],
                br,
                br,
                3,
                steel,
                1000,
            ));
            if b < bays {
                let y2 = h * (b + 1) / bays;
                let h2 = half(y2);
                let (p, q) = if (b + i as i32) % 2 == 0 {
                    ([a.0 * hv, y, a.1 * hv], [c.0 * h2, y2, c.1 * h2])
                } else {
                    ([c.0 * hv, y, c.1 * hv], [a.0 * h2, y2, a.1 * h2])
                };
                m.add(tube(p, q, br, br, 3, steel, 1000));
            }
        }
    }
    if lod.0 == 0 {
        m.add(tube(
            [0, h, 0],
            [0, h + h / 8, 0],
            br,
            br / 2,
            3,
            steel,
            1000,
        ));
    }
    m
}

/// A telegraph pole: a leaning-free tapered pole, `pole.arms` cross arms with six insulators each, a brace pair.
pub fn telegraph_pole(k: &ArchConfig, lod: Lod, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let r = k.d("pole.r");
    m.add(tube(
        [0, 0, 0],
        [0, h, 0],
        r,
        r * 7 / 10,
        if lod.0 == 0 { 6 } else { 4 },
        k.mat("arch_timber"),
        1000,
    ));
    let (arms, len, ih) = (
        k.d("pole.arms"),
        k.d("pole.arm_len"),
        k.d("pole.insulator_h"),
    );
    for a in 0..arms {
        let y = h - 250 - a * 700;
        m.add(bx(
            k,
            [-60, y - 50, -len / 2],
            [60, y + 50, len / 2],
            "arch_timber",
        ));
        if lod.0 >= 1 {
            continue;
        }
        for i in 0..6 {
            let z = -len / 2 + 120 + i * (len - 240) / 5;
            m.add(tube(
                [0, y + 50, z],
                [0, y + 50 + ih, z],
                28,
                20,
                4,
                k.mat("arch_insulator"),
                1000,
            ));
        }
    }
    m
}
