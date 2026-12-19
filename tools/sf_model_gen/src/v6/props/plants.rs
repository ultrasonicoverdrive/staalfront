//! Trees and hedges of set v6 (WP11.12o): the oak, the sapling, the pine, the hedge, standing, damaged, heavily damaged
//! and fallen. Every position and size is a row of `assets/design/props_v6.ron`; the code only reads rows.

use super::Ctx;
use super::cards::{outward, quad, spray, unit};
use super::geo::{Lump, hm, lump, patch, tube, tuft, turned};
use crate::kit::{Mat, Mesh, lathe, lathe_x, on_circle};

/// The material of leaf card `k` of a spray `seed` in damage stage `stage`: a share of the cards (`tree.dry_share`, per
/// mille per stage) is dry.
fn leaf_card(cx: &Ctx, seed: u32, k: u32) -> Mat {
    let share = cx.c.t("tree.dry_share")[0][cx.stage as usize];
    if hm(seed + 11, k) < share {
        cx.c.mat("card_dry")
    } else {
        cx.c.mat("card_leaf")
    }
}

/// A clump of foliage as leaf cards: a dark core lump when the clump is at least `<name>.core_min_r` (the cards are
/// cut out, the core keeps the crown from being see-through), and `<name>.cards` (per level) crossed cards along a branch
/// growing from `axis_off` (the clump's offset from the axis its branches grow from), `rise` sixty-fourths up.
#[allow(clippy::too_many_arguments)]
fn leaf_clump(
    cx: &Ctx,
    m: &mut Mesh,
    name: &str,
    at: [i32; 3],
    r: [i32; 3],
    axis_off: [i32; 3],
    seed: u32,
    tone: i32,
    needle: bool,
) {
    let c = cx.c;
    let rmax = r[0].max(r[1]).max(r[2]).max(1);
    let lod = cx.lod.0 as usize;
    if rmax >= c.d(&format!("{name}.core_min_r")) {
        let k = c.d(&format!("{name}.core"));
        let (rings, segs) = cx.clump_detail();
        let mats = if needle {
            c.trio(["needle_dark", "needle_dark", "needle"])
        } else {
            c.trio(["leaf_dark", "leaf_dark", "leaf_dark"])
        };
        m.add(lump(&Lump {
            c: at,
            r: r.map(|x| x * k / 1000),
            seed,
            rings: rings.saturating_sub(1).max(2),
            segs,
            jitter: c.d("tree.jitter"),
            below: c.d("tree.below"),
            mats,
            tone,
        }));
    }
    let n = c.t(&format!("{name}.cards"))[0][lod] as u32;
    let rise = c.d(&format!("{name}.card_rise")) + (hm(seed, 5) - 500) * 8 / 1000;
    let out = outward(axis_off, rise, seed);
    let stretch = r.map(|x| x * 1000 / rmax);
    let needle_mat = c.mat("card_needle");
    let mut cards = Mesh::new();
    spray(
        &mut cards,
        at,
        out,
        n,
        rmax * c.d(&format!("{name}.card_len")) / 1000,
        rmax * c.d(&format!("{name}.card_wide")) / 1000,
        stretch,
        seed,
        &|k| {
            if needle {
                needle_mat
            } else {
                leaf_card(cx, seed, k)
            }
        },
    );
    // A card never reaches under the ground (a fallen crown, the foot of a hedge): the spray is lifted clear of it.
    let low = cards
        .tris
        .iter()
        .flat_map(|t| t.v.iter().map(|v| v[1]))
        .min()
        .unwrap_or(0);
    let floor = c.d("tree.card_floor");
    m.add(if low < floor {
        cards.moved([0, floor - low, 0])
    } else {
        cards
    });
}

/// A round tree's lumps by name of table: rows `[x, y, z, r, last_level, drop_stage]`.
fn crown_lumps(cx: &Ctx, name: &str, fork: i32) -> Mesh {
    let c = cx.c;
    let squash = c.d(&format!("{name}.squash"));
    let tone = [1000, c.d("tree.tone_damaged"), c.d("tree.tone_heavy")][cx.stage as usize];
    let mut m = Mesh::new();
    for (i, row) in c.t(&format!("{name}.crown")).iter().enumerate() {
        let [x, y, z, r, last, drop] = [0, 1, 2, 3, 4, 5].map(|k| row[k]);
        if cx.lod.0 as i32 > last {
            continue;
        }
        let at = [x, y, z];
        if drop != 0 && cx.stage as i32 >= drop {
            // What was shot away leaves a snapped bough.
            if cx.lod.has(0) {
                let to = [x * 45 / 100, fork + (y - fork) * 45 / 100, z * 45 / 100];
                m.add(tube(
                    [0, fork - 150, 0],
                    to,
                    c.d(&format!("{name}.bough_r0")),
                    c.d(&format!("{name}.bough_r1")) + 20,
                    5,
                    c.mat("bark"),
                    900,
                ));
            }
            continue;
        }
        let r = r * [1000, c.d("tree.grow1"), c.d("tree.grow2")][cx.lod.0 as usize] / 1000;
        leaf_clump(
            cx,
            &mut m,
            name,
            at,
            [r, r * squash / 1000, r],
            [x, 0, z],
            100 + i as u32 * 13,
            tone,
            false,
        );
        // A bough to every big lump.
        if cx.lod.has(0) && r >= c.d(&format!("{name}.bough_min_r")) && drop == 0 {
            let to = [x * 6 / 10, y - r * 4 / 10, z * 6 / 10];
            m.add(tube(
                [0, fork - 100, 0],
                to,
                c.d(&format!("{name}.bough_r0")),
                c.d(&format!("{name}.bough_r1")),
                5,
                c.mat("bark"),
                920,
            ));
        }
    }
    m
}

/// A broadleaf tree: the oak (`oak`) or the sapling (`sapling`), by the tables of that name.
pub fn broadleaf(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let fork = c.d(&format!("{name}.fork_y"));
    let mut m = Mesh::new();
    let prof: Vec<(i32, i32)> = c
        .t(&format!("{name}.trunk"))
        .iter()
        .map(|r| (r[0], r[1]))
        .collect();
    m.add(lathe(
        &prof,
        cx.lod.segs(8),
        &[c.mat("bark")],
        Some(c.mat("bark_dark")),
        None,
    ));
    if cx.lod.has(0) {
        for (i, r) in c.t(&format!("{name}.roots")).iter().enumerate() {
            let (x, z) = (r[0], r[1]);
            m.add(tube(
                [x * 3 / 10, c.d(&format!("{name}.root_y")), z * 3 / 10],
                [x, 20, z],
                c.d(&format!("{name}.root_r0")),
                c.d(&format!("{name}.root_r1")),
                5,
                c.mat(if i % 2 == 0 { "bark" } else { "bark_dark" }),
                940,
            ));
        }
    }
    m.add(crown_lumps(cx, name, fork));
    if cx.stage == 2 && cx.lod.has(1) {
        splinters(cx, &mut m, [0, fork - 300, 0], "tree.splinters");
    }
    if cx.lod.has(1) {
        m.add(ground(cx, name));
    }
    m
}

/// Jagged splinters standing up from a broken trunk: rows `[x, z, length, radius]`.
fn splinters(cx: &Ctx, m: &mut Mesh, at: [i32; 3], table: &str) {
    for r in cx.c.t(table) {
        m.add(tube(
            [at[0] + r[0], at[1], at[2] + r[1]],
            [at[0] + r[0] / 2, at[1] + r[2], at[2] + r[1] / 2],
            r[3],
            0,
            3,
            cx.c.mat("wood_pale"),
            1020,
        ));
    }
}

/// The patch of soil and grass round a foot, with a few tufts: `<name>.patch` is `[rx, rz]`.
fn ground(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let p = &c.t(&format!("{name}.patch"))[0];
    let mut m = patch(
        p[0],
        p[1],
        31 + name.len() as u32,
        12,
        c.mat("soil"),
        c.mat("grass"),
    );
    if cx.lod.has(0) {
        for k in 0..p[2] {
            let a = k * 64 / p[2].max(1);
            let [x, z] = on_circle(p[0] * 7 / 10, a, 64);
            m.add(tuft(
                [x, 30, z * p[1] / p[0].max(1)],
                p[3],
                3,
                7 + k as u32,
                c.mat("grass"),
            ));
        }
    }
    m
}

/// The pine: a trunk and tiers of drooping branches, rows `[y, r_out, drop, last_level, drop_stage]`; each tier a dark
/// core cone of `pine.detail` star points per level and needle cards (`pine_branches`).
pub fn pine(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let top = c.d("pine.top_y") - if cx.stage == 2 { c.d("pine.snap") } else { 0 };
    let prof: Vec<(i32, i32)> = c
        .t("pine.trunk")
        .iter()
        .filter(|r| r[1] <= top)
        .map(|r| (r[0], r[1]))
        .collect();
    m.add(lathe(
        &prof,
        cx.lod.segs(8),
        &[c.mat("bark")],
        Some(c.mat("bark_dark")),
        None,
    ));
    let detail = &c.t("pine.detail")[cx.lod.0 as usize];
    let points = detail[0] as u32;
    let mats = c.trio(["needle_dark", "needle_dark", "needle"]);
    let ratio = c.d("pine.star_permille");
    for (i, r) in c.t("pine.tiers").iter().enumerate() {
        let [y, rout, drop, last, gone] = [0, 1, 2, 3, 4].map(|k| r[k]);
        if cx.lod.0 as i32 > last {
            continue;
        }
        if gone != 0 && cx.stage as i32 >= gone {
            continue;
        }
        let n = points * 2;
        let off = (i as i32 * 5) % 8;
        pine_branches(cx, &mut m, i as u32, y, rout, drop, off);
        // The core of the tier: a dark cone inside the cards, so the tier is not see-through.
        let rout = rout * c.d("pine.core") / 1000;
        let ring = |f: i32, star: bool| -> Vec<[i32; 2]> {
            (0..n)
                .map(|j| {
                    let rr = if star && j % 2 == 1 {
                        f * ratio / 1000
                    } else {
                        f
                    };
                    let rr = rr * (880 + hm(77 + i as u32, j) * 120 / 1000) / 1000;
                    // Corners of a ring of `n` steps, turned by `off` sixty-fourths.
                    let k = (j as i32 * 64) / n as i32 + off;
                    [
                        crate::kit::scale(rr, crate::kit::cos64(k)),
                        crate::kit::scale(rr, crate::kit::sin64(k)),
                    ]
                })
                .collect()
        };
        // Since round 3 the tier's needles are cards; the core is a plain cone of two rings.
        let rings = vec![(ring(rout, true), y), (ring(rout / 8, false), y + drop)];
        let mut sk = super::geo::skin(&rings, [0, 0], 500 + i as u32, mats, true);
        // The underside, dark.
        let under = &rings[0];
        let mid_y = y - c.d("pine.under");
        for j in 0..n as usize {
            let j1 = (j + 1) % n as usize;
            super::geo::tri(
                &mut sk,
                [0, mid_y, 0],
                [under.0[j][0], y, under.0[j][1]],
                [under.0[j1][0], y, under.0[j1][1]],
                c.mat("needle_dark"),
                860,
                [0, -1, 0],
            );
        }
        m.add(sk);
    }
    if cx.stage == 2 && cx.lod.has(1) {
        splinters(cx, &mut m, [0, top - 400, 0], "tree.splinters");
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "pine"));
    }
    m
}

/// The branches of a pine tier as needle cards: `pine.branches` (per level) branches round the trunk, each a flat card
/// from near the trunk (`pine.branch_root` per mille of the tier radius, `pine.branch_root_h` per mille of the tier's
/// height up) out and down to `pine.branch_tip` per mille, `pine.branch_sag` per mille of the tier's height below its
/// foot; `pine.branch_wide` per mille of the radius wide; at levels with `pine.crossed` a second, upright card crosses it
/// (`pine.cross_wide`).
fn pine_branches(cx: &Ctx, m: &mut Mesh, tier: u32, y: i32, rout: i32, drop: i32, off: i32) {
    let c = cx.c;
    let lod = cx.lod.0 as usize;
    let nb = c.t("pine.branches")[0][lod];
    let crossed = c.t("pine.crossed")[0][lod] != 0;
    let mat = c.mat("card_needle");
    for b in 0..nb {
        let seed = 700 + tier * 31 + b as u32;
        let k = b * 64 / nb.max(1) + off * 2 + (hm(seed, 1) - 500) * 4 / 1000;
        let (cs, sn) = (crate::kit::cos64(k), crate::kit::sin64(k));
        let at = |pm: i32| -> [i32; 2] {
            let r = rout * pm / 1000 * (900 + hm(seed, 2) * 200 / 1000) / 1000;
            [crate::kit::scale(r, cs), crate::kit::scale(r, sn)]
        };
        let (r0, r1) = (at(c.d("pine.branch_root")), at(c.d("pine.branch_tip")));
        let root = [r0[0], y + drop * c.d("pine.branch_root_h") / 1000, r0[1]];
        let tip = [r1[0], y - drop * c.d("pine.branch_sag") / 1000, r1[1]];
        let wide = i64::from(rout * c.d("pine.branch_wide") / 1000);
        let flat = unit([-i64::from(sn), 0, i64::from(cs)], wide);
        let variant = (hm(seed, 3) % 4) as u8;
        quad(m, mat, root, tip, flat, variant);
        if crossed {
            let along = [0, 1, 2].map(|q| i64::from(tip[q] - root[q]));
            let up = [
                along[1] * flat[2] - along[2] * flat[1],
                along[2] * flat[0] - along[0] * flat[2],
                along[0] * flat[1] - along[1] * flat[0],
            ];
            let side = unit(up, i64::from(rout * c.d("pine.cross_wide") / 1000));
            quad(m, mat, root, tip, side, (variant + 1) % 4);
        }
    }
}

/// A tree that fell: the oak (`oak_fallen`) or the sapling (`sapling_fallen`). The root plate is at the origin, the trunk
/// and the crown lie along +x.
pub fn fallen_broadleaf(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let lift = c.d(&format!("{name}.lift"));
    let prof: Vec<(i32, i32)> = c
        .t(&format!("{name}.trunk"))
        .iter()
        .map(|r| (r[0], r[1]))
        .collect();
    m.add(
        lathe_x(
            &prof,
            cx.lod.segs(8),
            &[c.mat("bark")],
            Some(c.mat("bark_dark")),
            None,
        )
        .moved([0, lift, 0]),
    );
    // The root plate: a ragged lump of earth standing at the foot, roots sticking out of it.
    let pr = c.d(&format!("{name}.plate_r"));
    let pt = c.d(&format!("{name}.plate_t"));
    m.add(lump(&Lump {
        c: [-pt / 3, pr * 85 / 100, 0],
        r: [pt, pr, pr * 95 / 100],
        seed: 77,
        rings: cx.clump_detail().0 + 2,
        segs: cx.clump_detail().1 + 6,
        jitter: c.d(&format!("{name}.plate_jitter")),
        below: 700,
        mats: c.trio(["soil", "soil", "grass"]),
        tone: 1000,
    }));
    if cx.lod.has(0) {
        // Thin root strands over the plate's face, out past its rim and hanging a little (rows: start, end,
        // radius): a tangle, not spikes.
        for (i, r) in c.t(&format!("{name}.roots")).iter().enumerate() {
            let (a, b) = ([r[0], r[1], r[2]], [r[3], r[4], r[5]]);
            let hang = [
                b[0] - 60,
                (b[1] - 220 - (i as i32 % 3) * 110).max(20),
                b[2] + (b[2] - a[2]) / 8,
            ];
            m.add(tube(a, b, r[6], r[6] * 2 / 3, 4, c.mat("bark"), 960));
            m.add(tube(
                b,
                hang,
                r[6] * 2 / 3,
                r[6] / 3,
                4,
                c.mat("bark_dark"),
                940,
            ));
        }
    }
    for (i, r) in c.t(&format!("{name}.crown")).iter().enumerate() {
        if cx.lod.0 as i32 > r[6] {
            continue;
        }
        // The crown keeps its leaf cards; its branches grow sideways and up from the lying trunk.
        leaf_clump(
            cx,
            &mut m,
            name,
            [r[0], r[1], r[2]],
            [r[3], r[4], r[5]],
            [0, 0, r[2]],
            200 + i as u32 * 11,
            960,
            false,
        );
        if cx.lod.has(0) && i < 4 {
            m.add(tube(
                [r[0] - r[3], lift + 60, r[2] / 2],
                [r[0] + r[3] / 2, r[1] + r[4] / 3, r[2]],
                c.d(&format!("{name}.bough_r")),
                30,
                5,
                c.mat("bark_dark"),
                930,
            ));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, name));
    }
    m
}

/// The snapped pine: a stump with splinters at the origin, the top lying along +x with its needles, splinters on the
/// ground.
pub fn fallen_pine(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let stump: Vec<(i32, i32)> = c
        .t("pine_fallen.stump")
        .iter()
        .map(|r| (r[0], r[1]))
        .collect();
    m.add(lathe(
        &stump,
        cx.lod.segs(8),
        &[c.mat("bark")],
        Some(c.mat("wood_pale")),
        None,
    ));
    if cx.lod.has(1) {
        splinters(
            cx,
            &mut m,
            [0, c.d("pine_fallen.stump_top") - 500, 0],
            "pine_fallen.splinters",
        );
        // The break: boards of pale wood standing round the top of the stump, torn to different heights and leaning.
        let top = c.d("pine_fallen.stump_top");
        let ring = c.d("pine_fallen.board_ring");
        for (i, r) in c.t("pine_fallen.boards").iter().enumerate() {
            let board = super::geo::stone(
                [ring, top - 200 + r[1] / 2, 0],
                [60, r[1] / 2 + 200, r[2]],
                (950 + i) as u32,
                c.mat("wood_pale"),
                1000,
                c.d("pine_fallen.board_jitter"),
            );
            let leaned = turned(board, [ring, top - 200, 0], 0, r[3]);
            m.add(turned(leaned, [0, 0, 0], r[0], 0));
        }
    }
    let lift = c.d("pine_fallen.lift");
    let trunk: Vec<(i32, i32)> = c
        .t("pine_fallen.trunk")
        .iter()
        .map(|r| (r[0], r[1]))
        .collect();
    let [tx, tz, tilt] = [
        c.d("pine_fallen.x0"),
        c.d("pine_fallen.z0"),
        c.d("pine_fallen.turn64"),
    ];
    let lying = lathe_x(
        &trunk,
        cx.lod.segs(8),
        &[c.mat("bark")],
        Some(c.mat("wood_pale")),
        Some(c.mat("wood_pale")),
    );
    m.add(turned(lying, [0, 0, 0], tilt, 0).moved([tx, lift, tz]));
    for (i, r) in c.t("pine_fallen.crown").iter().enumerate() {
        if cx.lod.0 as i32 > r[6] {
            continue;
        }
        // The needles stay on the lying top: a dark core and needle cards growing sideways from it.
        let mut l = Mesh::new();
        leaf_clump(
            cx,
            &mut l,
            "pine_fallen",
            [r[0], r[1], r[2]],
            [r[3], r[4], r[5]],
            [0, 0, r[2]],
            300 + i as u32 * 17,
            950,
            true,
        );
        m.add(turned(l, [0, 0, 0], tilt, 0).moved([tx, 0, tz]));
    }
    if cx.lod.has(0) {
        for r in c.t("pine_fallen.shards") {
            let s = super::geo::stone(
                [0, 0, 0],
                [r[2] / 2, r[3], r[4]],
                (900 + r[0]) as u32,
                c.mat("wood_pale"),
                1000,
                120,
            );
            m.add(turned(s, [0, 0, 0], r[5], r[6]).moved([r[0], r[3] + 6, r[1]]));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "pine_fallen"));
    }
    m
}

/// The hedge: clumps in rows `[x, y, z, rx, ry, rz, last_level, drop_stage]` over bare stems; shot away, a clump leaves
/// the stems and the dark inside showing.
pub fn hedge(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    let tone = [1000, c.d("tree.tone_damaged"), c.d("tree.tone_heavy")][cx.stage as usize];
    for (i, r) in c.t("hedge.stems").iter().enumerate() {
        if cx.lod.has(1) {
            m.add(tube(
                [r[0], 0, r[1]],
                [r[0] + r[3], r[2], r[1]],
                70,
                38,
                5,
                c.mat("bark_dark"),
                880 + (i as u16 % 3) * 30,
            ));
        }
    }
    for (i, r) in c.t("hedge.clumps").iter().enumerate() {
        if cx.lod.0 as i32 > r[6] {
            continue;
        }
        if r[7] != 0 && cx.stage as i32 >= r[7] {
            continue;
        }
        // A dense shell: a core lump in every clump and leaf cards round it, growing out of the hedge to its side.
        leaf_clump(
            cx,
            &mut m,
            "hedge",
            [r[0], r[1], r[2]],
            [r[3], r[4], r[5]],
            [0, 0, r[2]],
            400 + i as u32 * 7,
            tone,
            false,
        );
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "hedge"));
    }
    m
}

/// What a hedge leaves: low heaps of broken clumps, rows `[x, y, z, rx, ry, rz, last_level]`, and snapped stems.
pub fn fallen_hedge(cx: &Ctx) -> Mesh {
    let c = cx.c;
    let mut m = Mesh::new();
    // Torn-down clumps: their cards as on a damaged hedge (`tree.dry_share` of stage 1).
    let torn = Ctx {
        c: cx.c,
        lod: cx.lod,
        stage: 1,
    };
    for (i, r) in c.t("hedge_fallen.clumps").iter().enumerate() {
        if cx.lod.0 as i32 > r[6] {
            continue;
        }
        leaf_clump(
            &torn,
            &mut m,
            "hedge_fallen",
            [r[0], r[1], r[2]],
            [r[3], r[4], r[5]],
            [0, 0, r[2]],
            450 + i as u32 * 5,
            940,
            false,
        );
    }
    if cx.lod.has(0) {
        for r in c.t("hedge_fallen.stems") {
            m.add(tube(
                [r[0], 0, r[1]],
                [r[0] + r[3], r[2], r[1] + r[4]],
                60,
                20,
                4,
                c.mat("bark_dark"),
                900,
            ));
        }
    }
    if cx.lod.has(1) {
        m.add(ground(cx, "hedge_fallen"));
    }
    m
}
