//! The Meridian radar (WP11.12l-5). Hybrid mapping of the short sheet and the faction concept: a concrete bunker with a
//! chamfered roof edge and corner buttresses, firing slits and a door under an awning, carrying the big dish on a
//! pedestal and a radome on its roof; a lattice mast at the back corner; a small corrugated hut with stove pipes and a
//! radiator; sandbag runs in front. Every position and size is `radar` of `assets/design/structures_v6.ron`.
//!
//! The game: `unit_defs.ron` kind 5, footprint 2 x 2, no exit side. Nothing turns the dish: the engine reads only the
//! `muzzle` and `fx_` anchors of a model and structures have no turning part, so the dish's pose is fixed in the RON.
//! Anchors: `fx_chimney_<i>` over the hut's pipes, `fx_fire_dish` at the fallen dish, `light_door`, `light_mast`,
//! `light_flood_<i>`.
//!
//! Wear: 1 holes the hut vault, takes one stove pipe short and the mast's whips; 2 throws the dish off its pedestal onto
//! its rim in the front yard, folds the mast at half its height, opens the hut vault wide. The harness breaks the
//! bunker and the hut off jagged (their `volumes`). Bare: the bunker and hut walls, the hut's vault frames standing, the
//! mast's lower half.

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::architecture::{WallSpec, wall};
use crate::v6::kit::props::{barrel_pile, crate_pile, floodlight_pole, sandbag_run};
use crate::v6::props::geo::{block, tube, turned};

use super::config::Mast;
use super::pieces::{dish, mast};
use super::vehicle_factory::vault_strip;
use super::yard::{
    StackForm, arc_y, dirt, flag_pole, flat, gable_backs, pipe_run, stack, stain, vault_ribs,
    vault_roof,
};
use super::{Built, Ctx, Faction, Frame, Structure};

/// The radar on its record.
pub const RADAR: Structure = Structure {
    faction: Faction::Meridian,
    record: "radar",
    build,
};

/// The bunker body: a box to under the chamfer, the chamfer as four sloping faces meeting at the corners, a flat roof.
fn bunker(c: &super::config::Radar, concrete: Mat) -> Mesh {
    let ((x0, x1), (z0, z1), h, ch) = (c.bunker_x_mm, c.bunker_z_mm, c.bunker_h_mm, c.chamfer_mm);
    let mut m = block([x0, 0, z0], [x1, h - ch, z1], concrete, PLAIN);
    let lo = h - ch;
    let (a, b, cc, d) = ([x0, lo, z1], [x1, lo, z1], [x1, lo, z0], [x0, lo, z0]);
    let (ia, ib, ic, id) = (
        [x0 + ch, h, z1 - ch],
        [x1 - ch, h, z1 - ch],
        [x1 - ch, h, z0 + ch],
        [x0 + ch, h, z0 + ch],
    );
    m.face(&[a, b, ib, ia], concrete, [0, 1, 1]);
    m.face(&[b, cc, ic, ib], concrete, [1, 1, 0]);
    m.face(&[cc, d, id, ic], concrete, [0, 1, -1]);
    m.face(&[d, a, ia, id], concrete, [-1, 1, 0]);
    m.face(&[ia, ib, ic, id], concrete, [0, 1, 0]);
    m
}

/// The mast `p` cut at `at` mm: the lower part standing, the upper part as its own mast from there (same taper).
fn mast_part(
    k: &crate::v6::kit::arch_config::ArchConfig,
    p: &Mast,
    lod: crate::kit::Lod,
    lower: bool,
    at: i32,
) -> Mesh {
    let width = |y: i32| p.base_mm + (p.top_mm - p.base_mm) * y / p.height_mm.max(1);
    let part = if lower {
        Mast {
            height_mm: at,
            top_mm: width(at),
            bays: (p.bays / 2).max(1),
            whips_mm: (p.bar_mm, p.bar_mm, p.bar_mm),
            ..*p
        }
    } else {
        // The folded top has lost its whips (they would reach under the ground).
        Mast {
            height_mm: p.height_mm - at,
            base_mm: width(at),
            bays: (p.bays / 2).max(1),
            whips_mm: (p.bar_mm, p.bar_mm, p.bar_mm),
            ..*p
        }
    };
    mast(k, &part, lod)
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let (c, y) = (&cx.c.radar, &cx.c.yard);
    let pal = cx.pal;
    let team = pal.team();
    let (steel, dark, corr) = (
        k.mat("arch_steel"),
        k.mat("arch_dark"),
        k.mat("arch_corrugated"),
    );
    let plaster = k.mat("arch_plaster");
    let concrete = pal.mat("st_concrete");
    let ((ax0, ax1), (az0, az1), apron_h) = c.apron_mm;
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut fixtures = Vec::new();
    let ((bx0, bx1), (bz0, bz1), bh) = (c.bunker_x_mm, c.bunker_z_mm, c.bunker_h_mm);
    let bxm = (bx0 + bx1) / 2;
    let fit = !cx.bare;
    // ---- The bunker.
    body.add(bunker(c, concrete));
    let (bs, bhh) = c.buttress_mm;
    if lod.0 < 2 {
        for (x, z) in [(bx0, bz0), (bx1, bz0), (bx0, bz1), (bx1, bz1)] {
            body.add(block(
                [x - bs / 2, 0, z - bs / 2],
                [x + bs / 2, bhh, z + bs / 2],
                concrete,
                PLAIN,
            ));
        }
    }
    let (sy0, sy1) = c.slit_y_mm;
    let (hd, hh) = c.hood_mm;
    for &(sx, sw) in &c.slits_mm {
        let x = bxm + sx;
        let mut m = Mesh::new();
        m.face(
            &[
                [x - sw / 2, sy0, bz1 + 10],
                [x + sw / 2, sy0, bz1 + 10],
                [x + sw / 2, sy1, bz1 + 10],
                [x - sw / 2, sy1, bz1 + 10],
            ],
            dark,
            [0, 0, 1],
        );
        body.add(m);
        if lod.0 == 0 {
            body.add(block(
                [x - sw / 2 - hh, sy1, bz1],
                [x + sw / 2 + hh, sy1 + hh, bz1 + hd],
                concrete,
                PLAIN,
            ));
        }
    }
    let (dx, dw, dh) = c.door_mm;
    let door_x = bxm + dx;
    {
        let mut m = Mesh::new();
        m.face(
            &[
                [door_x - dw / 2, 0, bz1 + 12],
                [door_x + dw / 2, 0, bz1 + 12],
                [door_x + dw / 2, dh, bz1 + 12],
                [door_x - dw / 2, dh, bz1 + 12],
            ],
            dark,
            [0, 0, 1],
        );
        body.add(m);
    }
    let (aw_d, aw_lift, aw_drop) = c.awning_mm;
    let awning = |mat: Mat| {
        let mut m = Mesh::new();
        let yb = dh + aw_lift;
        m.face(
            &[
                [door_x - dw / 2 - 100, yb, bz1],
                [door_x + dw / 2 + 100, yb, bz1],
                [door_x + dw / 2 + 100, yb - aw_drop, bz1 + aw_d],
                [door_x - dw / 2 - 100, yb - aw_drop, bz1 + aw_d],
            ],
            mat,
            [0, i64::from(aw_d), i64::from(aw_drop)],
        );
        m
    };
    if fit {
        anchors.push(("light_door".into(), [door_x, dh + 300, bz1 + 400]));
    }
    // The roof furniture: hatch, ladder, the dish on its pedestal, the radome.
    if fit {
        let (hx, hz, hs, hhh) = c.hatch_mm;
        if lod.0 < 2 {
            body.add(block(
                [hx - hs / 2, bh, hz - hs / 2],
                [hx + hs / 2, bh + hhh, hz + hs / 2],
                steel,
                PLAIN,
            ));
        }
        if lod.0 == 0 {
            let (lz, lw, pitch) = c.ladder_mm;
            for s in [-1, 1] {
                body.add(block(
                    [bx1, 0, lz + s * lw / 2 - 25],
                    [bx1 + 60, bh + 400, lz + s * lw / 2 + 25],
                    steel,
                    PLAIN,
                ));
            }
            let mut yy = pitch;
            while yy < bh {
                body.add(block(
                    [bx1, yy, lz - lw / 2],
                    [bx1 + 60, yy + 40, lz + lw / 2],
                    steel,
                    PLAIN,
                ));
                yy += pitch;
            }
        }
        let (rx, rz, rr, rd, rh) = c.radome_mm;
        let from = body.tris.len();
        let sides = c.round_sides[usize::from(lod.0.min(2))];
        body.add(tube(
            [rx, bh, rz],
            [rx, bh + rd, rz],
            rr,
            rr,
            sides,
            steel,
            PLAIN,
        ));
        body.add(tube(
            [rx, bh + rd, rz],
            [rx, bh + rd + rh, rz],
            rr,
            rr * c.radome_tip_permille / 1000,
            sides,
            k.mat("arch_canvas"),
            PLAIN,
        ));
        fixtures.push(([rx, bh, rz], from..body.tris.len()));
    }
    let (dxx, dzz) = c.dish_at_mm;
    let (pr, ph) = c.pedestal_mm;
    if fit {
        let from = body.tris.len();
        let sides = c.round_sides[usize::from(lod.0.min(2))];
        body.add(tube(
            [dxx, bh, dzz],
            [dxx, bh + ph, dzz],
            pr,
            pr * c.pedestal_tip_permille / 1000,
            sides,
            steel,
            PLAIN,
        ));
        if cx.wear < 2 {
            body.add(dish(k, &c.dish, lod).moved([dxx, bh + ph, dzz]));
            fixtures.push(([dxx, bh, dzz], from..body.tris.len()));
        } else {
            // Fallen on its rim in the front yard: the dish's own head tipped over (`fallen_tilt` from up, turned
            // `fallen_turn`), its post left on the pedestal; its lowest point on the apron, its nearest edge at
            // `fallen_dish_mm.1` (past the bunker's break reach, so the break does not cut it).
            let f = super::config::Dish {
                turn: c.fallen_turn,
                tilt: c.fallen_tilt,
                ..c.dish
            };
            let post = c.dish.arm_mm;
            let mut m = dish(k, &f, lod);
            // The arm is the only part within its own radius of the axis under the arm's top.
            m.tris.retain(|t| {
                !t.v.iter()
                    .all(|p| p[1] <= post && p[0].abs() <= 100 && p[2].abs() <= 100)
            });
            let (lo, hi) = super::geom::bounds(&m.tris);
            let (fx, fz) = c.fallen_dish_mm;
            let m = m.moved([fx - (lo[0] + hi[0]) / 2, apron_h - lo[1], fz - lo[2]]);
            anchors.push((
                "fx_fire_dish".into(),
                [fx, apron_h + c.fire_dish_mm.0, fz + c.fire_dish_mm.1],
            ));
            scars.push(([dxx, bh + ph, dzz], pr * 2));
            body.add(m);
        }
    }
    // ---- The mast at the back corner.
    let (mx, mz) = c.mast_at_mm;
    let at = c.mast.height_mm * c.fold_permille / 1000;
    if cx.bare {
        standing.add(mast_part(k, &c.mast, lod, true, at).moved([mx, 0, mz]));
    } else if cx.wear >= 2 {
        body.add(mast_part(k, &c.mast, lod, true, at).moved([mx, 0, mz]));
        let top = turned(
            mast_part(k, &c.mast, lod, false, at),
            [0, 0, 0],
            c.fold_turn,
            c.fold_tilt,
        );
        body.add(top.moved([mx, at, mz]));
    } else {
        let p = if cx.wear == 1 {
            Mast {
                whips_mm: (c.mast.bar_mm, c.mast.bar_mm, c.mast.bar_mm),
                ..c.mast
            }
        } else {
            c.mast
        };
        body.add(mast(k, &p, lod).moved([mx, 0, mz]));
        anchors.push(("light_mast".into(), [mx, c.mast.height_mm, mz]));
    }
    // ---- The hut: plaster walls under a corrugated vault, its door, stove pipes, the radiator.
    let ((hx0, hx1), (hz0, hz1)) = (c.hut_x_mm, c.hut_z_mm);
    let (hxm, hzm) = ((hx0 + hx1) / 2, (hz0 + hz1) / 2);
    let t = k.d("wall.thick");
    let hw = c.hut_wall_mm;
    let spec = |len: i32| WallSpec {
        len,
        h: hw,
        thick: t,
        finish: "arch_plaster",
        openings: Vec::new(),
    };
    body.add(wall(k, lod, &spec(hx1 - hx0)).moved([hxm, 0, hz1 - t / 2]));
    body.add(
        wall(k, lod, &spec(hx1 - hx0))
            .turned_y(2)
            .moved([hxm, 0, hz0 + t / 2]),
    );
    body.add(
        wall(k, lod, &spec(hz1 - hz0 - 2 * t))
            .turned_y(1)
            .moved([hx1 - t / 2, 0, hzm]),
    );
    body.add(
        wall(k, lod, &spec(hz1 - hz0 - 2 * t))
            .turned_y(3)
            .moved([hx0 + t / 2, 0, hzm]),
    );
    let (hdw, hdh) = c.hut_door_mm;
    {
        let mut m = Mesh::new();
        let z = hz1 + 12;
        m.face(
            &[
                [hxm - hdw / 2, 0, z],
                [hxm + hdw / 2, 0, z],
                [hxm + hdw / 2, hdh, z],
                [hxm - hdw / 2, hdh, z],
            ],
            dark,
            [0, 0, 1],
        );
        body.add(m);
    }
    let vx = (hx0 - c.hut_overhang_mm / 2, hx1 + c.hut_overhang_mm / 2);
    let vz = (hz0 - c.hut_overhang_mm, hz1 + c.hut_overhang_mm);
    let holes: Vec<(i32, i32, i32, i32)> = match (cx.bare, cx.wear) {
        (true, _) | (false, 0) => Vec::new(),
        (false, 1) => c.holes_1.iter().map(|h| (h.1, h.2, h.3, h.4)).collect(),
        _ => c.holes_2.iter().map(|h| (h.1, h.2, h.3, h.4)).collect(),
    };
    if cx.bare {
        standing.add(vault_ribs(
            &y.vault,
            lod,
            (hx0 + t / 2, hx1 - t / 2),
            (hz0, hz1),
            (hw, c.hut_rise_mm),
            [2, 2, 1][usize::from(lod.0.min(2))],
            steel,
        ));
    } else {
        let mut vault = vault_roof(
            &y.vault,
            lod,
            vx,
            vz,
            (hw, c.hut_rise_mm),
            &holes,
            (corr, dark, Some(plaster), steel),
        );
        if cx.wear > 0 {
            // The harness shows the ribs where the vault is open (`Built::frames`); the rest are never seen.
            vault.tris.retain(|t| t.mat != steel);
        }
        body.add(vault);
        if cx.wear > 0 && lod.0 < 2 {
            let arch = (hw, c.hut_rise_mm);
            body.add(gable_backs(
                &y.vault,
                lod,
                (hx0, hx1),
                (hz0 + t / 2, hz1 - t / 2),
                arch,
                plaster,
            ));
        }
        for &(z0, z1, u0, u1) in &holes {
            let u = (u0 + u1) / 2;
            scars.push((
                [
                    vx.0 + (vx.1 - vx.0) * u / 1000,
                    hw + arc_y(c.hut_rise_mm, u),
                    (z0 + z1) / 2,
                ],
                ((z1 - z0) / 2).max((vx.1 - vx.0) * (u1 - u0) / 2000),
            ));
        }
        let (pr_, ph_) = c.pipe_mm;
        for (i, &(x, z)) in c.pipes_at_mm.iter().enumerate() {
            let u = (x - vx.0) * 1000 / (vx.1 - vx.0).max(1);
            let base = hw + arc_y(c.hut_rise_mm, u);
            let form = if cx.wear >= 1 && i == 1 {
                StackForm::Short(ph_ / 2)
            } else {
                StackForm::Whole
            };
            if cx.wear < 2 {
                body.add(
                    stack(&y.stack, lod, (pr_, ph_), form, (steel, dark, steel))
                        .moved([x, base, z]),
                );
                let top = if form == StackForm::Whole {
                    ph_
                } else {
                    ph_ / 2
                };
                anchors.push((format!("fx_chimney_{i}"), [x, base + top + 300, z]));
            }
        }
        let (rz, rl, rh, fins) = c.radiator_mm;
        if lod.0 < 2 {
            body.add(block(
                [hx1, 300, hzm + rz - rl / 2],
                [hx1 + 120, 300 + rh, hzm + rz + rl / 2],
                dark,
                PLAIN,
            ));
            if lod.0 == 0 {
                for i in 0..fins {
                    let z = hzm + rz - rl / 2 + rl * (2 * i + 1) / (2 * fins.max(1));
                    body.add(block(
                        [hx1 + 120, 350, z - 30],
                        [hx1 + 260, 250 + rh, z + 30],
                        steel,
                        PLAIN,
                    ));
                }
            }
        }
        let pts: Vec<P> = c.cable_mm.iter().map(|&(x, yy, z)| [x, yy, z]).collect();
        body.add(pipe_run(&y.pipe, lod, &pts, dark));
    }
    // ---- The apron and the yard.
    body.add(block([ax0, 0, az0], [ax1, apron_h, az1], concrete, PLAIN));
    let (lr, ls, lj) = c.lifts_mm;
    if lod.0 <= 1 {
        let (gap, rw, tone) = c.ruts_mm;
        for s in [-1, 1] {
            let x = door_x + s * gap / 2;
            body.add(flat(
                (x - rw / 2, bz1, x + rw / 2, az1),
                apron_h + lr,
                concrete,
                tone,
            ));
        }
        let (ox, oz, or, ot) = c.mud_mm;
        body.add(stain(
            ox,
            oz,
            or,
            apron_h + ls,
            (pal.mat("st_earth"), ot),
            c.mud_seed,
        ));
        if lod.0 == 0 {
            let (pitch, jw, jt) = c.joints_mm;
            let mut x = ax0 + pitch;
            while x < ax1 {
                body.add(flat(
                    (x - jw / 2, az0, x + jw / 2, az1),
                    apron_h + lj,
                    concrete,
                    jt,
                ));
                x += pitch;
            }
            let earth = pal.mat("st_earth");
            let (s0, s1, s2) = c.dirt_seeds;
            for (a, b, o, seed) in [
                ((ax0, az1), (ax1, az1), (0, 1), s0),
                ((ax0, az0), (ax0, az1), (-1, 0), s1),
                ((ax0, az0), (ax1, az0), (0, -1), s2),
            ] {
                body.add(dirt(a, b, o, c.dirt_mm, apron_h, earth, seed));
            }
        }
    }
    for &(x, z, len, q) in &c.sandbags_mm {
        {
            body.add(
                sandbag_run(k, lod, len, c.sandbag_courses)
                    .turned_y(q)
                    .moved([x, apron_h, z]),
            );
        }
    }
    if fit {
        let far_broken = cx.wear >= 2 && lod.0 >= 1;
        if lod.0 <= 1 && !far_broken {
            for &(x, z) in &c.crates_mm {
                body.add(crate_pile(k, lod).moved([x, apron_h, z]));
            }
            for &(x, z) in c.barrels_mm.iter().filter(|_| lod.0 == 0) {
                body.add(barrel_pile(k, lod).moved([x, apron_h, z]));
            }
        }
        let floods = if cx.wear >= 2 { 0 } else { c.floods_mm.len() };
        for (i, &(x, z)) in c.floods_mm.iter().enumerate().take(floods) {
            if lod.0 < 2 {
                body.add(floodlight_pole(k, lod, k.d("flood.h")).moved([x, apron_h, z]));
            }
            anchors.push((
                format!("light_flood_{i}"),
                [x, apron_h + k.d("flood.h") + 200, z],
            ));
        }
    }
    // ---- Team, muted and small: the flag on the roof, roof tarps beside the dish, the awning, the hut vault's edge
    // band and tarps, the stripes on the bunker front.
    let (fx, fz) = c.flag_mm;
    let fy = if cx.bare { apron_h } else { bh };
    // WP11.12l-6: the flag stands on the bunker roof, so it falls with it: none at wear 2 (it stood whole over the
    // rubble, and the coarsest level, which cuts that roof cell lower, made it pop: the `lod-size` warning).
    let mut cands = Vec::new();
    if cx.wear < 2 {
        let (pole, cloth) = flag_pole(&y.flag, lod, false, (k.mat("arch_timber"), team));
        let from = body.tris.len();
        body.add(pole.moved([fx, fy, fz]));
        fixtures.push(([fx, fy, fz], from..body.tris.len()));
        cands.push(cloth.moved([fx, fy, fz]));
    } else {
        // The torn flag lies over the sandbags in front of the bunker (x0, z0, x1, z1), the one team mark of the ruin
        // besides the harness's fallen boards.
        let (x0, z0, x1, z1) = c.fallen_flag_mm;
        let yy = apron_h + c.fallen_flag_up_mm;
        let mut m = Mesh::new();
        m.face(
            &[[x0, yy, z0], [x1, yy, z0], [x1, yy, z1], [x0, yy, z1]],
            team,
            [0, 1, 0],
        );
        cands.push(m);
    }
    if fit {
        for &(x0, z0, x1, z1) in &c.roof_tarps_mm {
            let mut m = Mesh::new();
            let yy = bh + c.tarp_lift_mm;
            m.face(
                &[[x0, yy, z0], [x1, yy, z0], [x1, yy, z1], [x0, yy, z1]],
                team,
                [0, 1, 0],
            );
            cands.push(m);
        }
        cands.push(awning(team));
        for &(u0, u1) in &c.band_patches {
            cands.push(vault_strip(
                vx,
                (u0, u1),
                (vz.1 - c.team_band_mm, vz.1),
                (hw, c.hut_rise_mm, c.tarp_lift_mm / 2),
                y.vault.segs.0,
                team,
            ));
        }
        for &(tz, u0, u1) in &c.hut_tarps {
            cands.push(vault_strip(
                vx,
                (u0, u1),
                (tz, tz + c.tarp_mm),
                (hw, c.hut_rise_mm, c.tarp_lift_mm),
                y.vault.segs.0,
                team,
            ));
        }
        let yc = bh - c.chamfer_mm - c.stripe_h_mm;
        for &(sx0, sx1) in &c.stripes_mm {
            let mut m = Mesh::new();
            let z = bz1 + c.tarp_lift_mm / 4;
            m.face(
                &[
                    [sx0, yc, z],
                    [sx1, yc, z],
                    [sx1, yc + c.stripe_h_mm, z],
                    [sx0, yc + c.stripe_h_mm, z],
                ],
                team,
                [0, 0, 1],
            );
            cands.push(m);
        }
    }
    if fit && lod.0 < 2 {
        // The awning's steel underside, a little under the team cloth.
        body.add(awning(steel).moved([0, -30, 0]));
    }
    Built {
        fixtures,
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[bxm, 0, (bz0 + bz1) / 2], [hxm, 0, hzm]],
        roof_level: Some(c.roof_level_mm),
        volumes: vec![
            ([bx0, 0, bz0], [bx1, bh, bz1]),
            ([hx0, 0, hz0], [hx1, hw, hz1]),
        ],
        ground: apron_h,
        standing,
        rubble: vec![concrete, plaster, corr],
        frames: vec![Frame {
            vol: 1,
            axis: 2,
            eave: hw,
            ridge: hw + c.hut_rise_mm,
            floor: 0,
            wall: t,
            vault: true,
            loft: false,
        }],
        mount: None,
    }
}
