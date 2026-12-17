//! Fences, sandbags, stone walls, houses, rubble, rocks, the cliff and the tank trap of set v6 (WP11.12o). Rows of
//! `assets/design/props_v6.ron` say where everything goes; the code reads them.

use super::Ctx;
use super::geo::{
    Lump, block, grounded, h32, hm, jit, lump, patch, stone, tri, tube, tuft, turned,
};
use crate::kit::{Mesh, P};

/// The patch of soil and grass of a model: `<name>.patch` is `[rx, rz, tufts, tuft_height]`.
fn ground(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let p = &c.t(&format!("{name}.patch"))[0];
    let mut m = patch(
        p[0],
        p[1],
        17 + name.len() as u32 * 3,
        14,
        c.mat("soil"),
        c.mat("grass"),
    );
    if cx.lod.has(0) {
        for k in 0..p[2] {
            let x = -p[0] * 8 / 10 + k * p[0] * 16 / 10 / (p[2] - 1).max(1);
            let z = if k % 2 == 0 {
                p[1] * 6 / 10
            } else {
                -p[1] * 6 / 10
            };
            m.add(tuft([x, 30, z], p[3], 3, 90 + k as u32, c.mat("grass")));
        }
    }
    m
}

/// The fence: three posts, three rails, a brace; `fence.rails` rows `[y, thickness, last_level, s0, s1, s2]`, where the
/// state `s` per damage stage is 0 whole, 1 snapped (the right half hangs down) or 2 down on the ground.
pub fn fence(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let (pw, ph, px) = (
        c.d("fence.post_w"),
        c.d("fence.post_h"),
        c.d("fence.post_x"),
    );
    let lean = if cx.stage == 2 {
        c.d("fence.lean64")
    } else {
        0
    };
    for (i, x) in [-px, 0, px].into_iter().enumerate() {
        let tilt = if i == 2 { lean } else { 0 };
        let post = stone(
            [0, ph / 2, 0],
            [pw / 2, ph / 2, pw / 2],
            11 + i as u32,
            c.mat("wood_old"),
            1000,
            110,
        );
        m.add(turned(post, [0, 0, 0], 0, tilt).moved([x, 0, 0]));
    }
    let side = c.d("fence.rail_z");
    for (i, r) in c.t("fence.rails").iter().enumerate() {
        if cx.lod.0 as i32 > r[2] {
            continue;
        }
        let (y, t) = (r[0], r[1]);
        let state = r[3 + cx.stage as usize];
        let z = side;
        let mat = c.mat(if i == 1 { "wood" } else { "wood_old" });
        let rail = |x0: i32, x1: i32, k: u32| {
            stone(
                [(x0 + x1) / 2, 0, 0],
                [(x1 - x0) / 2, t / 2, c.d("fence.rail_d") / 2],
                31 + k,
                mat,
                980,
                60,
            )
        };
        match state {
            0 => m.add(rail(-px, px, i as u32).moved([0, y, z])),
            1 => {
                m.add(rail(-px, c.d("fence.break_x"), i as u32).moved([0, y, z]));
                let hang = rail(0, px - c.d("fence.break_x"), 9 + i as u32);
                m.add(turned(hang, [0, 0, 0], 0, -c.d("fence.hang64")).moved([
                    c.d("fence.break_x"),
                    y,
                    z,
                ]));
                &mut m
            }
            _ => {
                let down = rail(-px / 2, px / 2, 20 + i as u32);
                m.add(turned(down, [0, 0, 0], 2 + i as i32 * 3, 0).moved([
                    i as i32 * 260 - 300,
                    60 + t / 2,
                    z * 4,
                ]))
            }
        };
    }
    if cx.lod.has(0) && cx.stage < 2 {
        let t = c.d("fence.brace_r");
        m.add(tube(
            [-px, 330, side + 20],
            [-60, 1000, side + 20],
            t,
            t,
            4,
            c.mat("wood_dark"),
            930,
        ));
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "fence"));
    }
    m
}

/// What a fence leaves: broken posts and planks on the ground (`fence_fallen.stubs` `[x, h]`, `.planks`
/// `[x, z, half_length, thickness, turn64]`).
pub fn fallen_fence(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let pw = c.d("fence.post_w");
    for (i, r) in c.t("fence_fallen.stubs").iter().enumerate() {
        m.add(stone(
            [r[0], r[1] / 2, 0],
            [pw / 2, r[1] / 2, pw / 2],
            61 + i as u32,
            c.mat("wood_old"),
            920,
            220,
        ));
    }
    for (i, r) in c.t("fence_fallen.planks").iter().enumerate() {
        let p = stone(
            [0, 0, 0],
            [r[2], r[3] / 2, c.d("fence.rail_d") / 2],
            71 + i as u32,
            c.mat("wood_old"),
            960,
            80,
        );
        m.add(turned(p, [0, 0, 0], r[4], 0).moved([r[0], r[3] / 2 + 15, r[1]]));
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "fence_fallen"));
    }
    m
}

/// One sandbag: a pillow, `len` by `h` by `w` (mm), at `c`.
fn bag(cx: &Ctx, at: P, size: [i32; 3], seed: u32, light: bool) -> Mesh {
    let c = cx.c;
    let (rings, segs) = (c.d("sandbag.rings") as u32, c.d("sandbag.segs") as u32);
    lump(&Lump {
        c: at,
        r: [size[0] / 2, size[1] / 2, size[2] / 2],
        seed,
        rings,
        segs,
        jitter: c.d("sandbag.jitter"),
        below: 700,
        mats: if light {
            c.trio(["sandbag", "sandbag_light", "sandbag_light"])
        } else {
            c.trio(["sandbag_dark", "sandbag", "sandbag_light"])
        },
        tone: 940 + hm(seed, 3) * 100 / 1000,
    })
}

/// The sandbag wall: courses of bags, `sandbag.courses` rows `[rows_deep, count, length]`, each course shifted half a
/// bag; `sandbag.drop` rows `[course, index, stage]` are torn away from that stage on and `sandbag.spill` rows
/// `[x, z, rx, rz, h, stage]` are heaps of sand from it.
pub fn sandbag_wall(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let (h, w) = (c.d("sandbag.h"), c.d("sandbag.w"));
    let step = c.d("sandbag.step");
    if cx.lod.has(0) {
        for (ci, row) in c.t("sandbag.courses").iter().enumerate() {
            let (deep, count, len) = (row[0], row[1], row[2]);
            let y = h / 2 + ci as i32 * step;
            for dz in 0..deep {
                let z = (dz * 2 - (deep - 1)) * w / 2;
                let shift = if (ci as i32 + dz) % 2 == 1 {
                    len / 2
                } else {
                    0
                };
                for i in -1..=count {
                    let dropped = c
                        .t("sandbag.drop")
                        .iter()
                        .any(|d| d[0] == ci as i32 && d[1] == i && cx.stage as i32 >= d[2]);
                    if dropped {
                        continue;
                    }
                    let mut x0 = -2000 + shift + i * len;
                    let mut x1 = x0 + len;
                    x0 = x0.max(-2000);
                    x1 = x1.min(2000);
                    if x1 - x0 < len / 3 {
                        continue;
                    }
                    let seed = 500 + ci as u32 * 40 + dz as u32 * 20 + (i + 1) as u32;
                    let sag = jit(seed, 1, 14);
                    m.add(bag(
                        cx,
                        [(x0 + x1) / 2, y + sag, z + jit(seed, 2, 30)],
                        [x1 - x0 - 30, h, w],
                        seed,
                        ci % 2 == 1,
                    ));
                }
            }
        }
    } else {
        // One lumpy beam per course.
        for (ci, row) in c.t("sandbag.courses").iter().enumerate() {
            let y = h / 2 + ci as i32 * step;
            let dropped = c
                .t("sandbag.drop")
                .iter()
                .filter(|d| d[0] == ci as i32 && cx.stage as i32 >= d[2])
                .count();
            if dropped as i32 * 2 > row[1] {
                continue;
            }
            m.add(block(
                [-2000, y - h / 2, -row[0] * w / 2],
                [2000, y + h / 2, row[0] * w / 2],
                c.mat("sandbag"),
                960,
            ));
        }
    }
    for r in c.t("sandbag.spill") {
        if cx.stage as i32 >= r[5] && cx.lod.has(1) {
            let (rings, segs) = cx.clump_detail();
            m.add(lump(&Lump {
                c: [r[0], r[4] / 2 - 10, r[1]],
                r: [r[2], r[4], r[3]],
                seed: (600 + r[0]) as u32,
                rings,
                segs,
                jitter: 160,
                below: 200,
                mats: c.trio(["sandbag_dark", "sandbag", "sandbag_light"]),
                tone: 1000,
            }));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "sandbag"));
    }
    m
}

/// What sandbags leave: a flat scatter of bags, `sandbag_fallen.bags` rows `[x, y, z, length, h, w, turn64]`.
pub fn fallen_sandbags(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    for (i, r) in c.t("sandbag_fallen.bags").iter().enumerate() {
        if (!cx.lod.has(1) && i % 3 != 0) || (cx.lod.0 == 1 && i % 2 == 1) {
            continue;
        }
        let b = bag(
            cx,
            [0, 0, 0],
            [r[3], r[4], r[5]],
            700 + i as u32,
            i % 2 == 0,
        );
        m.add(turned(b, [0, 0, 0], r[6], 0).moved([r[0], r[1], r[2]]));
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "sandbag_fallen"));
    }
    m
}

/// The widths of the `n` stones of a course of `total` mm, from the course's seed.
fn widths(n: i32, total: i32, seed: u32, spread: i32) -> Vec<i32> {
    let raw: Vec<i32> = (0..n).map(|i| 1000 + jit(seed, i as u32, spread)).collect();
    let sum: i32 = raw.iter().sum();
    let mut out: Vec<i32> = raw.iter().map(|w| w * total / sum).collect();
    let rest = total - out.iter().sum::<i32>();
    if let Some(last) = out.last_mut() {
        *last += rest;
    }
    out
}

/// The dry stone wall: courses of chipped stones, `stone_wall.courses` rows `[y, height, count]`; shot-up stages take
/// the stones of `stone_wall.holes` `[course, index, stage]` out and show the dark inside, and `stone_wall.rubble` rows
/// `[x, z, rx, ry, rz, stage]` pile up in front.
pub fn stone_wall(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let half_t = c.d("stone_wall.thick") / 2;
    let rows = c.t("stone_wall.courses");
    let breach = |x: i32, ci: usize| -> bool {
        cx.stage == 2
            && x.abs() < c.d("stone_wall.breach_half")
            && ci >= c.d("stone_wall.breach_from") as usize
    };
    if cx.lod.has(1) {
        let mats = c.trio(["stone_dark", "stone", "stone_light"]);
        for (ci, row) in rows.iter().enumerate() {
            let (y, h, n) = (row[0], row[1], row[2]);
            // Level 1 has stones twice as long.
            let n = if cx.lod.0 == 1 { (n + 1) / 2 } else { n };
            let ws = widths(n, 4000, 80 + ci as u32, c.d("stone_wall.spread"));
            let mut x = -2000;
            for (i, w) in ws.iter().enumerate() {
                let xm = x + w / 2;
                x += w;
                let hole = c
                    .t("stone_wall.holes")
                    .iter()
                    .any(|d| d[0] == ci as i32 && d[1] == i as i32 && cx.stage as i32 >= d[2]);
                if hole || breach(xm, ci) {
                    continue;
                }
                let r = hm(90 + ci as u32, i as u32);
                let mat = if ci + 1 == rows.len() && r > 880 {
                    c.mat("moss")
                } else {
                    mats[(r / 334) as usize]
                };
                let seed = 120 + ci as u32 * 23 + i as u32;
                // The stones of the shot-up stages are chipped and darkened.
                let tone = 960 - cx.stage as i32 * 40;
                m.add(stone(
                    [xm, y + h / 2, jit(seed, 5, 30)],
                    [(w - 24) / 2, h / 2 - 8, half_t],
                    seed,
                    mat,
                    tone,
                    c.d("stone_wall.chip"),
                ));
            }
        }
        // Behind a hole, the dark core.
        if cx.stage > 0 && cx.lod.has(0) {
            for d in c
                .t("stone_wall.holes")
                .iter()
                .filter(|d| cx.stage as i32 >= d[2])
            {
                let row = &rows[d[0] as usize];
                let ws = widths(row[2], 4000, 80 + d[0] as u32, c.d("stone_wall.spread"));
                let x: i32 = ws[..d[1] as usize].iter().sum::<i32>() - 2000 + ws[d[1] as usize] / 2;
                m.add(block(
                    [x - ws[d[1] as usize] / 2 + 20, row[0], -half_t + 90],
                    [
                        x + ws[d[1] as usize] / 2 - 20,
                        row[0] + row[1] - 20,
                        half_t - 90,
                    ],
                    c.mat("char"),
                    700,
                ));
            }
        }
    } else {
        // One block per run of courses: the beams of 2 and 3 courses.
        let top = rows.last().map_or(0, |r| r[0] + r[1]);
        let hh = if cx.stage == 2 { top * 55 / 100 } else { top };
        let mid = rows.len() / 2;
        let y_mid = rows[mid][0];
        m.add(block(
            [-2000, 0, -half_t],
            [2000, y_mid.min(hh), half_t],
            c.mat("stone_dark"),
            960,
        ));
        if hh > y_mid {
            m.add(block(
                [-2000, y_mid, -half_t],
                [2000, hh, half_t],
                c.mat("stone"),
                1000,
            ));
        }
    }
    for (i, r) in c.t("stone_wall.rubble").iter().enumerate() {
        if cx.stage as i32 >= r[5] && cx.lod.has(1) {
            let (rings, segs) = cx.clump_detail();
            m.add(lump(&Lump {
                c: [r[0], r[3] / 2, r[1]],
                r: [r[2], r[3], r[4]],
                seed: 140 + i as u32,
                rings,
                segs,
                jitter: 330,
                below: 150,
                mats: c.trio(["stone_dark", "stone", "stone_light"]),
                tone: 1000,
            }));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "stone_wall"));
    }
    m
}

/// A heap of broken stone: `n` chipped stones thrown over `rx` by `rz`, up to `h` high, sizes `lo` to `hi` (half
/// sizes, mm), under a seed. The arguments are the columns of the RON rows that call it.
#[allow(clippy::too_many_arguments)]
pub fn heap(
    cx: &Ctx,
    centre: P,
    rx: i32,
    rz: i32,
    h: i32,
    n: i32,
    lo: i32,
    hi: i32,
    seed: u32,
) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let mats = c.trio(["stone_dark", "stone", "stone_light"]);
    for i in 0..n {
        let k = i as u32;
        let u = (hm(seed, k * 4) - 500) * 2;
        let v = (hm(seed, k * 4 + 1) - 500) * 2;
        let (x, z) = (u * rx / 1000, v * rz / 1000);
        // Higher in the middle: the heap is a dome.
        let dome = 1000 - (u * u + v * v) / 2000;
        let y = h * dome.max(0) / 1000 * hm(seed, k * 4 + 2) / 1000;
        let s = lo + (hi - lo) * hm(seed, k * 4 + 3) / 1000;
        let sh = [s, s * 7 / 10, s * 9 / 10];
        let st = stone(
            [0, 0, 0],
            sh,
            seed + k,
            mats[(hm(seed, k + 90) / 334) as usize],
            920,
            320,
        );
        let st = turned(
            st,
            [0, 0, 0],
            hm(seed, k + 17) * 64 / 1000,
            hm(seed, k + 29) * 12 / 1000 - 6,
        );
        m.add(grounded(st, 0).moved([centre[0] + x, centre[1] + y, centre[2] + z]));
    }
    m
}

/// What a stone wall leaves: two low stubs at the ends and a heap between them.
pub fn fallen_stone_wall(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let half_t = c.d("stone_wall.thick") / 2;
    for (i, r) in c.t("stone_wall_fallen.stubs").iter().enumerate() {
        let mats = c.trio(["stone_dark", "stone", "stone_light"]);
        let (x0, x1, h) = (r[0], r[1], r[2]);
        let n = r[3];
        let ws = widths(n, x1 - x0, 300 + i as u32, 300);
        let mut x = x0;
        for (j, w) in ws.iter().enumerate() {
            let hh = h * (600 + hm(310 + i as u32, j as u32) * 4 / 10) / 1000;
            if cx.lod.has(1) {
                m.add(stone(
                    [x + w / 2, hh / 2, 0],
                    [(w - 20) / 2, hh / 2, half_t],
                    320 + (i * 9 + j) as u32,
                    mats[j % 3],
                    940,
                    c.d("stone_wall.chip"),
                ));
            }
            x += w;
        }
        if !cx.lod.has(1) {
            m.add(block(
                [x0, 0, -half_t],
                [x1, h * 8 / 10, half_t],
                c.mat("stone_dark"),
                940,
            ));
        }
    }
    let h = &c.t("stone_wall_fallen.heap")[0];
    if cx.lod.has(1) {
        m.add(heap(
            cx,
            [h[0], 0, h[1]],
            h[2],
            h[3],
            h[4],
            if cx.lod.has(0) { h[5] } else { h[5] / 2 },
            h[6],
            h[7],
            330,
        ));
        m.add(ground(cx, "stone_wall_fallen"));
    } else {
        m.add(block(
            [h[0] - h[2], 0, -h[3]],
            [h[0] + h[2], h[4] * 7 / 10, h[3]],
            c.mat("stone"),
            940,
        ));
    }
    m
}

/// A roof panel: a thick quad whose top corners are `top`, `down` below it.
pub(crate) fn prism(
    top: [P; 4],
    down: [i32; 3],
    mat: crate::kit::Mat,
    tone: crate::kit::Tone,
) -> Mesh {
    let mut m = Mesh::new();
    let bot = top.map(|p| [p[0] - down[0], p[1] - down[1], p[2] - down[2]]);
    let mid: [i64; 3] = [0, 1, 2].map(|i| {
        (top.iter()
            .chain(bot.iter())
            .map(|p| i64::from(p[i]))
            .sum::<i64>())
            / 8
    });
    let mut face = |q: [P; 4]| {
        let f: [i64; 3] = [0, 1, 2].map(|i| q.iter().map(|p| i64::from(p[i])).sum::<i64>() / 4);
        let out = [f[0] - mid[0], f[1] - mid[1], f[2] - mid[2]];
        tri(&mut m, q[0], q[1], q[2], mat, tone, out);
        tri(&mut m, q[0], q[2], q[3], mat, tone, out);
    };
    face(top);
    face([bot[3], bot[2], bot[1], bot[0]]);
    for i in 0..4 {
        let j = (i + 1) % 4;
        face([top[i], top[j], bot[j], bot[i]]);
    }
    m
}

/// A house by the tables of its name (`house_small`, `house_large`).
pub fn house(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let d = |k: &str| c.d(&format!("{name}.{k}"));
    let (len, dep, wall_h, plinth, roof_h, eave) = (
        d("len"),
        d("depth"),
        d("wall_h"),
        d("plinth"),
        d("roof_h"),
        d("eave"),
    );
    let wt = d("wall_t");
    let (hl, hd) = (len / 2, dep / 2);
    let char_tone = [1000, c.d("house.tone_damaged"), c.d("house.tone_heavy")][cx.stage as usize];
    let mut m = Mesh::new();
    let wall = c.mat("plaster");
    // The walls: whole boxes, or columns of broken heights in the damaged stages.
    let broke = if cx.stage == 0 {
        0
    } else {
        c.d(&format!("house.break_{}", cx.stage))
    };
    let mut wall_part = |lo: P, hi: P, along_x: bool, seed: u32| {
        let cols = if broke > 0 && cx.lod.has(0) {
            if along_x { d("cols_x") } else { d("cols_z") }
        } else {
            1
        };
        let span = if along_x {
            hi[0] - lo[0]
        } else {
            hi[2] - lo[2]
        };
        for k in 0..cols {
            let (a, b) = (k * span / cols, (k + 1) * span / cols);
            let cut = if cols > 1 {
                (hm(seed, k as u32) * broke / 1000) * (wall_h - plinth) / 1000
            } else {
                0
            };
            let (l, h) = if along_x {
                ([lo[0] + a, lo[1], lo[2]], [lo[0] + b, hi[1] - cut, hi[2]])
            } else {
                ([lo[0], lo[1], lo[2] + a], [hi[0], hi[1] - cut, lo[2] + b])
            };
            m.add(block(
                l,
                h,
                if cut > 0 && hm(seed, k as u32 + 50) > 500 {
                    c.mat("plaster_dark")
                } else {
                    wall
                },
                char_tone as u16,
            ));
        }
    };
    wall_part([-hl, plinth, hd - wt], [hl, wall_h, hd], true, 1);
    wall_part([-hl, plinth, -hd], [hl, wall_h, -hd + wt], true, 2);
    wall_part(
        [-hl, plinth, -hd + wt],
        [-hl + wt, wall_h, hd - wt],
        false,
        3,
    );
    wall_part([hl - wt, plinth, -hd + wt], [hl, wall_h, hd - wt], false, 4);
    // The plinth of dark stone, a little proud.
    m.add(block(
        [-hl - 25, 0, -hd - 25],
        [hl + 25, plinth, hd + 25],
        c.mat("stone_dark"),
        940,
    ));
    // Doors and windows: dark frames proud of the wall, a dark pane in each.
    let proud = d("proud");
    for r in c.t(&format!("{name}.openings")) {
        let [side, at, y, w, h, last] = [0, 1, 2, 3, 4, 5].map(|k| r[k]);
        if cx.lod.0 as i32 > last {
            continue;
        }
        let (lo, hi, glass_lo, glass_hi) = match side {
            0 => (
                [at - w / 2, y, hd],
                [at + w / 2, y + h, hd + proud],
                [at - w / 2 + 50, y + 50, hd],
                [at + w / 2 - 50, y + h - 50, hd + proud + 12],
            ),
            1 => (
                [at - w / 2, y, -hd - proud],
                [at + w / 2, y + h, -hd],
                [at - w / 2 + 50, y + 50, -hd - proud - 12],
                [at + w / 2 - 50, y + h - 50, -hd],
            ),
            2 => (
                [-hl - proud, y, at - w / 2],
                [-hl, y + h, at + w / 2],
                [-hl - proud - 12, y + 50, at - w / 2 + 50],
                [-hl, y + h - 50, at + w / 2 - 50],
            ),
            _ => (
                [hl, y, at - w / 2],
                [hl + proud, y + h, at + w / 2],
                [hl, y + 50, at - w / 2 + 50],
                [hl + proud + 12, y + h - 50, at + w / 2 - 50],
            ),
        };
        m.add(block(lo, hi, c.mat("wood_dark"), 960));
        if cx.lod.has(0) {
            m.add(block(
                glass_lo,
                glass_hi,
                c.mat(if y == 0 { "wood" } else { "glass" }),
                1000,
            ));
        }
    }
    // Gable ends, in plaster, under the roof.
    if cx.lod.has(1) {
        for s in [-1, 1] {
            let x = s * (hl - wt / 2);
            let g = |dx: i32| -> [P; 3] {
                [
                    [x + dx, wall_h, -hd],
                    [x + dx, wall_h, hd],
                    [x + dx, wall_h + roof_h, 0],
                ]
            };
            let o = [i64::from(s), 0, 0];
            tri(
                &mut m,
                g(wt / 2)[0],
                g(wt / 2)[1],
                g(wt / 2)[2],
                wall,
                960,
                o,
            );
            let i = g(-wt / 2);
            tri(&mut m, i[0], i[1], i[2], wall, 880, [-o[0], 0, 0]);
        }
    }
    // The roof: panels in rows up the slope, cols along the ridge.
    let (cols, rws) = if cx.lod.has(0) {
        (d("roof_cols"), d("roof_rows"))
    } else {
        (1, 1)
    };
    let t = d("roof_t");
    let slope_dz = hd + eave;
    for side in [-1, 1] {
        for rr in 0..rws {
            for cc in 0..cols {
                let gone = c
                    .t(&format!("{name}.roof_gaps"))
                    .iter()
                    .any(|g| g[0] == cc && g[1] == rr && g[2] == side && cx.stage as i32 >= g[3]);
                if gone {
                    continue;
                }
                let (x0, x1) = (
                    -hl - eave + cc * (len + 2 * eave) / cols,
                    -hl - eave + (cc + 1) * (len + 2 * eave) / cols,
                );
                let (u0, u1) = (rr, rr + 1);
                // Eave at the bottom (u = 0), ridge at the top (u = rws).
                let z = |u: i32| side * (slope_dz * (rws - u) / rws);
                let y = |u: i32| wall_h - d("eave_drop") + (roof_h + d("eave_drop")) * u / rws;
                let top = [
                    [x0, y(u0), z(u0)],
                    [x1, y(u0), z(u0)],
                    [x1, y(u1), z(u1)],
                    [x0, y(u1), z(u1)],
                ];
                // Tilt the thickness down along the panel's normal: mostly -y.
                let sh = if side > 0 { -t / 4 } else { t / 4 };
                let mat = if (cc + rr + (side + 1) / 2) % 3 == 0 {
                    c.mat("roof_dark")
                } else {
                    c.mat("roof")
                };
                m.add(prism(
                    top,
                    [0, t, sh],
                    mat,
                    (940 + hm(33, (cc * 7 + rr * 3 + side + 5) as u32) / 12
                        - (cx.stage as i32 * 40)) as u16,
                ));
            }
        }
    }
    // The ridge beam, and in the damaged stages bare rafters where the panels are gone.
    if cx.lod.has(1) {
        m.add(block(
            [-hl - eave, wall_h + roof_h - 60, -50],
            [hl + eave, wall_h + roof_h + 60, 50],
            c.mat("wood_dark"),
            900,
        ));
    }
    if cx.stage > 0 && cx.lod.has(0) {
        for r in c.t(&format!("{name}.rafters")) {
            if cx.stage as i32 >= r[1] {
                let x = r[0];
                for side in [-1, 1] {
                    m.add(tube(
                        [x, wall_h - d("eave_drop"), side * slope_dz],
                        [x, wall_h + roof_h, 0],
                        45,
                        45,
                        4,
                        c.mat("wood_dark"),
                        900,
                    ));
                }
            }
        }
    }
    // Chimneys.
    for r in c.t(&format!("{name}.chimneys")) {
        let (x, z, w, h) = (r[0], r[1], r[2], r[3]);
        let h = if cx.stage == 2 && r[4] == 1 {
            h * 55 / 100
        } else {
            h
        };
        m.add(block(
            [x - w / 2, wall_h, z - w / 2],
            [x + w / 2, wall_h + h, z + w / 2],
            c.mat("brick"),
            char_tone as u16,
        ));
        if h == r[3] && cx.lod.has(1) {
            m.add(block(
                [x - w / 2 - 40, wall_h + h, z - w / 2 - 40],
                [x + w / 2 + 40, wall_h + h + 90, z + w / 2 + 40],
                c.mat("stone"),
                960,
            ));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, name));
    }
    m
}

/// What a house leaves: broken wall stubs along its footprint, a heap of masonry, beams and tile.
pub fn house_rubble(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let d = |k: &str| c.d(&format!("{name}.{k}"));
    let mut m = Mesh::new();
    let (hl, hd, wt) = (d("len") / 2, d("depth") / 2, d("wall_t"));
    for (i, r) in c.t(&format!("{name}.stubs")).iter().enumerate() {
        // `[x0, x1, z0, z1, height]`, broken along the top in columns.
        let n = if cx.lod.has(0) { 4 } else { 1 };
        let along_x = (r[1] - r[0]) > (r[3] - r[2]);
        for k in 0..n {
            let (a, b) = if along_x {
                (
                    r[0] + k * (r[1] - r[0]) / n,
                    r[0] + (k + 1) * (r[1] - r[0]) / n,
                )
            } else {
                (
                    r[2] + k * (r[3] - r[2]) / n,
                    r[2] + (k + 1) * (r[3] - r[2]) / n,
                )
            };
            let h = r[4] * (350 + hm(500 + i as u32, k as u32) * 65 / 100) / 1000;
            let (lo, hi) = if along_x {
                ([a, 0, r[2]], [b, h, r[3]])
            } else {
                ([r[0], 0, a], [r[1], h, b])
            };
            m.add(block(
                lo,
                hi,
                c.mat(if k % 2 == 0 {
                    "plaster_dark"
                } else {
                    "plaster"
                }),
                880,
            ));
        }
    }
    let _ = (hl, hd, wt);
    if cx.lod.has(1) {
        let h = &c.t(&format!("{name}.heaps"));
        for (i, r) in h.iter().enumerate() {
            m.add(heap(
                cx,
                [r[0], 0, r[1]],
                r[2],
                r[3],
                r[4],
                if cx.lod.has(0) { r[5] } else { r[5] / 3 },
                r[6],
                r[7],
                900 + i as u32,
            ));
        }
        // Scorched ground.
        m.add(patch(
            hl + 600,
            hd + 600,
            44,
            16,
            c.mat("char"),
            c.mat("soil"),
        ));
        if cx.lod.has(0) {
            for (i, r) in c.t(&format!("{name}.beams")).iter().enumerate() {
                let beam = tube(
                    [r[0], r[1], r[2]],
                    [r[3], r[4], r[5]],
                    70,
                    60,
                    4,
                    c.mat(if i % 2 == 0 { "wood_dark" } else { "char" }),
                    920,
                );
                m.add(beam);
            }
            for (i, r) in c.t(&format!("{name}.tiles")).iter().enumerate() {
                let t = stone(
                    [0, 0, 0],
                    [r[3], 30, r[3] * 6 / 10],
                    950 + i as u32,
                    c.mat("roof"),
                    900,
                    150,
                );
                m.add(turned(t, [0, 0, 0], r[2], r[4]).moved([r[0], 40 + r[3] / 6, r[1]]));
            }
        }
    }
    m
}

/// A rock: boulders `[x, y, z, rx, ry, rz, last_level, moss]` of the table `name`.
pub fn rock(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let (rings, segs) = cx.clump_detail();
    for (i, r) in c.t(&format!("{name}.boulders")).iter().enumerate() {
        if cx.lod.0 as i32 > r[6] {
            continue;
        }
        let seed = 800 + h32(name.len() as u32 * 31) % 50 + i as u32 * 19;
        let mut boulder = lump(&Lump {
            c: [r[0], r[1], r[2]],
            r: [r[3], r[4], r[5]],
            seed,
            rings,
            segs: segs.max(7),
            jitter: c.d("rock.jitter"),
            below: 260,
            mats: c.trio(["stone_dark", "stone", "stone_light"]),
            tone: 1000,
        });
        // Rocks keep their facets.
        boulder.tris.iter_mut().for_each(|t| t.lathed = false);
        m.add(boulder);
        // Moss on the top of the big ones.
        if r[7] == 1 && cx.lod.has(1) {
            m.add(lump(&Lump {
                c: [r[0], r[1] + r[4] * 55 / 100, r[2]],
                r: [r[3] * 6 / 10, r[4] * 5 / 10, r[5] * 6 / 10],
                seed: seed + 1,
                rings: 2,
                segs: 6,
                jitter: 200,
                below: 0,
                mats: c.trio(["moss", "moss", "grass"]),
                tone: 1000,
            }));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, name));
    } else {
        // The coarse level has few rings, so its lowest ring floats; sit it on the ground like the others.
        m = grounded(m, 0);
    }
    m
}

/// The cliff edge: strata blocks `[x, y, z, hx, hy, hz, last_level]`, rock on top, a talus heap at the foot.
pub fn cliff(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let mats = c.trio(["stone_dark", "stone", "stone_light"]);
    for (i, r) in c.t("cliff.strata").iter().enumerate() {
        if cx.lod.0 as i32 > r[6] {
            continue;
        }
        let s = stone(
            [r[0], r[1], r[2]],
            [r[3], r[4], r[5]],
            880 + i as u32,
            mats[(hm(880, i as u32) / 340) as usize],
            1000,
            c.d("cliff.chip"),
        );
        m.add(s);
    }
    m.add(rock(cx, "cliff"));
    if cx.lod.has(1) {
        let h = &c.t("cliff.talus")[0];
        m.add(heap(
            cx,
            [h[0], 0, h[1]],
            h[2],
            h[3],
            h[4],
            if cx.lod.has(0) { h[5] } else { h[5] / 2 },
            h[6],
            h[7],
            990,
        ));
    }
    m
}

/// The tank trap: three crossed steel beams (`tank_trap.beams` rows `[x0, y0, z0, x1, y1, z1]` through the middle).
pub fn tank_trap(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let r = c.d("tank_trap.r");
    for (i, b) in c.t("tank_trap.beams").iter().enumerate() {
        let mat = c.mat(if i == 1 { "steel" } else { "rust" });
        m.add(tube(
            [b[0], b[1], b[2]],
            [b[3], b[4], b[5]],
            r,
            r,
            if cx.lod.has(1) { 4 } else { 3 },
            mat,
            960,
        ));
        if cx.lod.has(0) {
            // A flange: a second, thinner beam laid on the first.
            let off = r * 6 / 10;
            m.add(tube(
                [b[0], b[1] + off, b[2]],
                [b[3], b[4] + off, b[5]],
                r / 2,
                r / 2,
                4,
                c.mat("steel"),
                900,
            ));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "tank_trap"));
    }
    m
}
