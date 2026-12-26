//! Trees and hedges of set v6 (WP11.12o): the oak, the sapling, the pine, the hedge, standing, damaged, heavily damaged
//! and fallen. Every position and size is a row of `assets/design/props_v6.ron`; the code only reads rows.

use super::Ctx;
use super::cards::{
    CLOSE, FULL_VARIANTS, Lean, LevelCard, SprayLook, VARIANTS, level_cards, outward, quad, spray,
    unit,
};
use super::geo::{Lump, far_patch, hm, lump, patch, tube, tuft, turned};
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

/// Row `i` of a table of foliage clumps.
struct Clump {
    i: usize,
    at: [i32; 3],
    r: [i32; 3],
    /// The clump's offset from the axis its branches grow from.
    axis_off: [i32; 3],
    seed: u32,
    tone: i32,
    /// The coarsest level at which it has a core lump. Its cards are there at every level.
    last: i32,
}

/// A clump of a table with rows `[x, y, z, rx, ry, rz, last_level, ..]`, its branches growing sideways from the x axis.
fn lying(r: &[i32], i: usize, seed: u32, step: u32, tone: i32) -> Clump {
    Clump {
        i,
        at: [r[0], r[1], r[2]],
        r: [r[3], r[4], r[5]],
        axis_off: [0, 0, r[2]],
        seed: seed + i as u32 * step,
        tone,
        last: r[6],
    }
}

/// The cards of a clump at level 1 and 2, a row of `<name>.full`: `cards` crossed cards, `len` and `wide` per mille of
/// the clump's radius, on a branch raised `rise` sixty-fourths, the core lump or not, and a turn of the cards, the
/// other way on every second clump.
struct Full {
    cards: u32,
    len: i32,
    wide: i32,
    rise: i32,
    core: bool,
    turn: i32,
}

impl Full {
    fn of(cx: &Ctx, name: &str) -> Self {
        let r = &cx.c.t(&format!("{name}.full"))[usize::from(cx.lod.0) - 1];
        Self {
            cards: r[0] as u32,
            len: r[1],
            wide: r[2],
            rise: r[3],
            core: r[4] != 0,
            turn: r[5],
        }
    }
}

/// Whether the crown of `name` has nearly level cards at level 1 and 2 (`<name>.level_cards`) and not a spray
/// (`<name>.full`): the standing trees with leaves, whose clumps hang free, so an edge-on card would show as a streak.
fn is_level(name: &str) -> bool {
    matches!(name, "oak" | "sapling")
}

/// The nearly level cards of a clump: the rows `[level, height, len, wide, inner]` of `<name>.level_cards`. A card is
/// left out on a clump nearer the axis than `inner`, where the clumps above hide it.
fn level_rows(cx: &Ctx, name: &str, axis_off: [i32; 3]) -> Vec<LevelCard> {
    let grow = cx.c.t("tree.level_grow")[0][usize::from(cx.stage)];
    let far2 = i64::from(axis_off[0]).pow(2) + i64::from(axis_off[2]).pow(2);
    cx.c.t(&format!("{name}.level_cards"))
        .iter()
        .filter(|q| q[0] == i32::from(cx.lod.0) && far2 >= i64::from(q[4]).pow(2))
        .map(|q| LevelCard {
            height: q[1],
            len: q[2] * grow / 1000,
            wide: q[3] * grow / 1000,
        })
        .collect()
}

/// A clump of foliage as leaf cards: a dark core lump when the clump is at least `<name>.core_min_r` (the cards are
/// cut out, the core keeps the crown from being see-through), and cards. Level 0: `<name>.cards` crossed cards along a
/// branch growing out from the axis. Level 1 and 2: fewer cards with the full pictures ([`is_level`], [`Full`]).
fn leaf_clump(cx: &Ctx, m: &mut Mesh, name: &str, clump: &Clump, needle: bool) {
    let c = cx.c;
    let Clump {
        i,
        at,
        r,
        axis_off,
        seed,
        tone,
        last,
    } = *clump;
    let rmax = r[0].max(r[1]).max(r[2]).max(1);
    let lod = i32::from(cx.lod.0);
    let level = lod > 0 && is_level(name);
    let full = (lod > 0 && !level).then(|| Full::of(cx, name));
    let core = match &full {
        Some(f) => f.core,
        None if level => lod <= c.d(&format!("{name}.core_last")),
        None => true,
    };
    if core && lod <= last && rmax >= c.d(&format!("{name}.core_min_r")) {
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
    let stretch = r.map(|x| x * 1000 / rmax);
    let raised = |rise: i32| outward(axis_off, rise + (hm(seed, 5) - 500) * 8 / 1000, seed);
    let mut cards = Mesh::new();
    if level {
        let q = &c.t("tree.level_lean")[0];
        let lean = Lean {
            from: q[0],
            to: q[1],
            roll: q[2],
            twist: q[3],
        };
        let rows = level_rows(cx, name, axis_off);
        let mat = c.mat("card_leaf");
        level_cards(&mut cards, at, r, axis_off, seed, lean, &rows, mat);
    } else if let Some(f) = full {
        let look = SprayLook {
            first: VARIANTS,
            pictures: FULL_VARIANTS,
            turn: if i % 2 == 0 { f.turn } else { -f.turn },
            jitter: c.d("tree.full_jitter"),
        };
        // The dry leaves of a damaged plant are in the full picture itself (`leafpaint::full_picture`).
        let mat = c.mat(if needle { "card_needle" } else { "card_leaf" });
        spray(
            &mut cards,
            at,
            raised(f.rise),
            f.cards,
            rmax * f.len / 1000,
            rmax * f.wide / 1000,
            stretch,
            seed,
            look,
            &|_| mat,
        );
    } else {
        spray(
            &mut cards,
            at,
            raised(c.d(&format!("{name}.card_rise"))),
            c.t(&format!("{name}.cards"))[0][0] as u32,
            rmax * c.d(&format!("{name}.card_len")) / 1000,
            rmax * c.d(&format!("{name}.card_wide")) / 1000,
            stretch,
            seed,
            CLOSE,
            &|k| {
                if needle {
                    c.mat("card_needle")
                } else {
                    leaf_card(cx, seed, k)
                }
            },
        );
    }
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

/// A round tree's lumps by name of table: rows `[x, y, z, r, last_level, drop_stage]`. Every row has its cards at every
/// level, so the outline stays, and a core lump up to `last_level`.
fn crown_lumps(cx: &Ctx, name: &str, fork: i32) -> Mesh {
    let c = cx.c;
    let squash = c.d(&format!("{name}.squash"));
    let tone = [1000, c.d("tree.tone_damaged"), c.d("tree.tone_heavy")][cx.stage as usize];
    let mut m = Mesh::new();
    for (i, row) in c.t(&format!("{name}.crown")).iter().enumerate() {
        let [x, y, z, r, last, drop] = [0, 1, 2, 3, 4, 5].map(|k| row[k]);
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
        let clump = Clump {
            i,
            at,
            r: [r, r * squash / 1000, r],
            axis_off: [x, 0, z],
            seed: 100 + i as u32 * 13,
            tone,
            last,
        };
        leaf_clump(cx, &mut m, name, &clump, false);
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

/// The trunk profile `(radius, height)` of a level: every row, at level 2 only the first two and the last.
fn trunk_rows(cx: &Ctx, rows: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    if cx.lod.has(1) || rows.len() < 4 {
        return rows;
    }
    vec![rows[0], rows[1], rows[rows.len() - 1]]
}

/// The limbs of the oak: rows `[x, y, z]` where they end, inside the big clumps, from `oak.limb_y` up the trunk. At
/// level 2 each is a spike of three triangles.
fn limbs(cx: &Ctx, m: &mut Mesh) {
    let c = cx.c;
    let tip = if cx.lod.has(1) { c.d("oak.limb_r1") } else { 0 };
    for r in c.t("oak.limbs") {
        m.add(tube(
            [0, c.d("oak.limb_y"), 0],
            [r[0], r[1], r[2]],
            c.d("oak.limb_r0"),
            tip,
            if cx.lod.has(0) { 6 } else { 3 },
            c.mat("bark"),
            920,
        ));
    }
}

/// A broadleaf tree: the oak (`oak`) or the sapling (`sapling`), by the tables of that name. The trunk runs up into the
/// crown; that of a heavily damaged tree is broken off at `<name>.break_y`.
pub fn broadleaf(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let fork = c.d(&format!("{name}.fork_y"));
    let broken = c.d(&format!("{name}.break_y"));
    let mut m = Mesh::new();
    let prof: Vec<(i32, i32)> = c
        .t(&format!("{name}.trunk"))
        .iter()
        .filter(|r| cx.stage < 2 || r[1] <= broken)
        .map(|r| (r[0], r[1]))
        .collect();
    m.add(lathe(
        &trunk_rows(cx, prof),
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
    if name == "oak" {
        limbs(cx, &mut m);
    }
    m.add(crown_lumps(cx, name, fork));
    if cx.stage == 2 && cx.lod.has(1) {
        splinters(cx, &mut m, [0, fork - 300, 0], "tree.splinters");
    }
    m.add(ground(cx, name));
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

/// The patch of soil and grass round a foot, with a few tufts at level 0: `<name>.patch` is `[rx, rz, tufts, height]`.
fn ground(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let p = &c.t(&format!("{name}.patch"))[0];
    if !cx.lod.has(1) {
        return far_patch(
            p[0],
            p[1],
            31 + name.len() as u32,
            (
                c.d("tree.far_patch_segs") as u32,
                c.d("tree.far_patch_grow"),
            ),
            c.mat("soil"),
            c.mat("grass"),
        );
    }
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

/// The pine: a trunk and tiers of drooping branches, rows `[y, r_out, drop, last_level, drop_stage]`. Level 0: each tier
/// a dark core cone of `pine.detail` star points and needle cards ([`pine_branches`]). Level 1 and 2, a row of
/// `pine.full` each, `[least last_level of a tier, branches, root, root_h, wide, core]`: those tiers with branches of
/// full cards, and one plain dark cone over the whole height, `core` per mille of the lowest tier's radius.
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
        &trunk_rows(cx, prof),
        cx.lod.segs(8),
        &[c.mat("bark")],
        Some(c.mat("bark_dark")),
        None,
    ));
    let points = c.t("pine.detail")[0][0] as u32;
    let mats = c.trio(["needle_dark", "needle_dark", "needle"]);
    let ratio = c.d("pine.star_permille");
    let full = (!cx.lod.has(0)).then(|| &c.t("pine.full")[usize::from(cx.lod.0) - 1]);
    let look = match full {
        Some(f) => Branches {
            count: f[1],
            root: f[2],
            root_h: f[3],
            wide: f[4],
            full: true,
        },
        None => Branches {
            count: c.t("pine.branches")[0][0],
            root: c.d("pine.branch_root"),
            root_h: c.d("pine.branch_root_h"),
            wide: c.d("pine.branch_wide"),
            full: false,
        },
    };
    // The cone of level 1 and 2: `[y, radius]` of the lowest tier, the top of the highest.
    let mut foot = None;
    let mut tip_y = 0;
    for (i, r) in c.t("pine.tiers").iter().enumerate() {
        let [y, rout, drop, last, gone] = [0, 1, 2, 3, 4].map(|k| r[k]);
        if gone != 0 && cx.stage as i32 >= gone {
            continue;
        }
        if full.is_some_and(|f| last < f[0]) {
            continue;
        }
        let n = points * 2;
        let off = (i as i32 * 5) % 8;
        pine_branches(cx, &mut m, &look, i as u32, [y, rout, drop], off);
        if full.is_some() {
            foot.get_or_insert([y, rout]);
            tip_y = y + drop;
            continue;
        }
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
    if let (Some(f), Some([y, rout])) = (full, foot) {
        m.add(pine_cone(
            y,
            rout * f[5] / 1000,
            tip_y,
            c.mat("needle_dark"),
        ));
    }
    if cx.stage == 2 && cx.lod.has(1) {
        splinters(cx, &mut m, [0, top - 400, 0], "tree.splinters");
    }
    m.add(ground(cx, "pine"));
    m
}

/// The dark inside of a pine at level 1 and 2: six sides from a ring of radius `r` at `y` to a point at `top`.
fn pine_cone(y: i32, r: i32, top: i32, mat: Mat) -> Mesh {
    let mut m = Mesh::new();
    let ring: Vec<[i32; 3]> = (0..6u32)
        .map(|j| {
            let k = (j * 64 / 6) as i32;
            let r = r * (880 + hm(77, j) * 120 / 1000) / 1000;
            [
                crate::kit::scale(r, crate::kit::cos64(k)),
                y,
                crate::kit::scale(r, crate::kit::sin64(k)),
            ]
        })
        .collect();
    for j in 0..6 {
        let (a, b) = (ring[j], ring[(j + 1) % 6]);
        let out = [i64::from(a[0] + b[0]), 0, i64::from(a[2] + b[2])];
        super::geo::tri(&mut m, a, b, [0, top, 0], mat, 1000, out);
    }
    m
}

/// How the branches of a pine tier hang ([`pine_branches`]).
struct Branches {
    count: i32,
    root: i32,
    root_h: i32,
    wide: i32,
    /// The full pictures of level 1 and 2, and no upright card.
    full: bool,
}

/// The branches of a pine tier (`[y, radius, height]`) as needle cards: `count` branches round the trunk, each a flat
/// card from near the trunk (`root` per mille of the tier radius, `root_h` per mille of the tier's height up) out and
/// down to `pine.branch_tip` per mille, `pine.branch_sag` per mille of the tier's height below its foot; `wide` per
/// mille of the radius wide; at level 0 a second, upright card crosses it (`pine.cross_wide`).
fn pine_branches(
    cx: &Ctx,
    m: &mut Mesh,
    look: &Branches,
    tier: u32,
    [y, rout, drop]: [i32; 3],
    off: i32,
) {
    let c = cx.c;
    let nb = look.count;
    let mat = c.mat("card_needle");
    for b in 0..nb {
        let seed = 700 + tier * 31 + b as u32;
        let k = b * 64 / nb.max(1) + off * 2 + (hm(seed, 1) - 500) * 4 / 1000;
        let (cs, sn) = (crate::kit::cos64(k), crate::kit::sin64(k));
        let at = |pm: i32| -> [i32; 2] {
            let r = rout * pm / 1000 * (900 + hm(seed, 2) * 200 / 1000) / 1000;
            [crate::kit::scale(r, cs), crate::kit::scale(r, sn)]
        };
        let (r0, r1) = (at(look.root), at(c.d("pine.branch_tip")));
        let root = [r0[0], y + drop * look.root_h / 1000, r0[1]];
        let tip = [r1[0], y - drop * c.d("pine.branch_sag") / 1000, r1[1]];
        let wide = i64::from(rout * look.wide / 1000);
        let flat = unit([-i64::from(sn), 0, i64::from(cs)], wide);
        if look.full {
            let variant = VARIANTS + (hm(seed, 3) % i32::from(FULL_VARIANTS)) as u8;
            quad(m, mat, root, tip, flat, variant);
            continue;
        }
        let variant = (hm(seed, 3) % i32::from(VARIANTS)) as u8;
        quad(m, mat, root, tip, flat, variant);
        let along = [0, 1, 2].map(|q| i64::from(tip[q] - root[q]));
        let up = [
            along[1] * flat[2] - along[2] * flat[1],
            along[2] * flat[0] - along[0] * flat[2],
            along[0] * flat[1] - along[1] * flat[0],
        ];
        let side = unit(up, i64::from(rout * c.d("pine.cross_wide") / 1000));
        quad(m, mat, root, tip, side, (variant + 1) % VARIANTS);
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
            &trunk_rows(cx, prof),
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
    let (rings, segs) = if cx.lod.has(1) {
        let (rings, segs) = cx.clump_detail();
        (rings + 2, segs + 6)
    } else {
        (3, 8)
    };
    m.add(lump(&Lump {
        c: [-pt / 3, pr * 85 / 100, 0],
        r: [pt, pr, pr * 95 / 100],
        seed: 77,
        rings,
        segs,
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
        // The crown keeps its leaf cards; its branches grow sideways and up from the lying trunk.
        leaf_clump(cx, &mut m, name, &lying(r, i, 200, 11, 960), false);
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
    m.add(ground(cx, name));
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
    let log = lathe_x(
        &trunk,
        cx.lod.segs(8),
        &[c.mat("bark")],
        Some(c.mat("wood_pale")),
        Some(c.mat("wood_pale")),
    );
    m.add(turned(log, [0, 0, 0], tilt, 0).moved([tx, lift, tz]));
    for (i, r) in c.t("pine_fallen.crown").iter().enumerate() {
        // The needles stay on the lying top: a dark core and needle cards growing sideways from it.
        let mut l = Mesh::new();
        leaf_clump(cx, &mut l, "pine_fallen", &lying(r, i, 300, 17, 950), true);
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
    m.add(ground(cx, "pine_fallen"));
    m
}

/// The hedge: clumps in rows `[x, y, z, rx, ry, rz, last_level, drop_stage]` over bare stems; shot away, a clump leaves
/// the stems and the dark inside showing. Level 2 has only the first `hedge.far_rows` rows (the wall, without the low
/// twigs beside it).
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
        if !cx.lod.has(1) && i as i32 >= c.d("hedge.far_rows") {
            continue;
        }
        if r[7] != 0 && cx.stage as i32 >= r[7] {
            continue;
        }
        // A dense shell: a core lump in every clump and leaf cards round it, growing out of the hedge to its side.
        leaf_clump(cx, &mut m, "hedge", &lying(r, i, 400, 7, tone), false);
    }
    m.add(ground(cx, "hedge"));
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
        let clump = lying(r, i, 450, 5, 940);
        leaf_clump(&torn, &mut m, "hedge_fallen", &clump, false);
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
    m.add(ground(cx, "hedge_fallen"));
    m
}

/// A tree after a fire (WP11.12u): the trunk, its boughs and twigs, black, with no leaf and no card. `name` is `oak`,
/// `sapling` or `pine`; the sizes are the tables of the standing tree and the `burnt.*` rows.
pub fn burnt(cx: &Ctx, name: &str) -> Mesh {
    let c = cx.c;
    let pine = name == "pine";
    let top = c.d(&format!("burnt.{name}_top"));
    let mut m = Mesh::new();
    let mut prof: Vec<(i32, i32)> = c
        .t(&format!("{name}.trunk"))
        .iter()
        .filter(|r| r[1] < top)
        .map(|r| (r[0], r[1]))
        .collect();
    prof.push((c.d("burnt.tip_r"), top));
    m.add(lathe(
        &trunk_rows(cx, prof),
        cx.lod.segs(8),
        &[c.mat("char")],
        Some(c.mat("char_ash")),
        None,
    ));
    // Rows `[y, reach, rise, radius, angle]`, the angle in sixty-fourths of a turn.
    for (i, r) in c.t(&format!("burnt.{name}")).iter().enumerate() {
        let [y, reach, rise, radius, angle] = [0, 1, 2, 3, 4].map(|k| r[k]);
        // At the coarsest level only every third bough, in one piece.
        if !cx.lod.has(1) && i % 3 != 0 {
            continue;
        }
        // The pine has the most boughs: one in five goes from the second level on.
        if pine && !cx.lod.has(0) && i % 5 == 4 {
            continue;
        }
        let [x, z] = on_circle(reach, angle, 64);
        let mid = [x * 55 / 100, y + rise * 40 / 100, z * 55 / 100];
        let end = [x, y + rise, z];
        let sides = if cx.lod.has(0) { 5 } else { 3 };
        let mat = c.mat(if i % 3 == 0 { "char_ash" } else { "char" });
        if !cx.lod.has(1) {
            m.add(tube([0, y, 0], end, radius, 0, 3, mat, 920));
            continue;
        }
        m.add(tube(
            [0, y, 0],
            mid,
            radius,
            radius * 6 / 10,
            sides,
            mat,
            920,
        ));
        m.add(tube(
            mid,
            end,
            radius * 6 / 10,
            if pine { 8 } else { 14 },
            3,
            mat,
            920,
        ));
        if cx.lod.has(0) {
            // A twig that forks off the bough, to one side and then the other.
            let [tx, tz] = on_circle(reach * 4 / 10, angle + if i % 2 == 0 { 9 } else { 55 }, 64);
            m.add(tube(
                mid,
                [mid[0] + tx, mid[1] + rise * 6 / 10 + 150, mid[2] + tz],
                radius * 4 / 10,
                0,
                3,
                c.mat("char"),
                920,
            ));
        }
    }
    // A scorched ring of soil with ash in its middle, ragged as the grass patch of the standing tree.
    let p = &c.t(&format!("{name}.patch"))[0];
    let (rx, rz, seed) = (p[0] * 8 / 10, p[1] * 8 / 10, 31 + name.len() as u32);
    let (soil, ash) = (c.mat("soil"), c.mat("char_ash"));
    m.add(if cx.lod.has(1) {
        patch(rx, rz, seed, 12, soil, ash)
    } else {
        far_patch(rx, rz, seed, (8, 1000), soil, ash)
    });
    m
}
