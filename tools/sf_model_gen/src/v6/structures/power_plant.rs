//! The Meridian power plant (WP11.12l-5). Hybrid mapping of the short sheet and the faction concept: a brick boiler hall
//! under a corrugated barrel vault with a roller door, two upright cooling tanks and two brick stacks behind it, two
//! transformers (tank, fins, insulators, conservator drum) in a yard of concrete barriers, a lattice pylon wired to
//! them. Every position and size is `power_plant` and `yard` of `assets/design/structures_v6.ron`; this file only puts
//! the pieces together.
//!
//! The game: `unit_defs.ron` kind 1, footprint 2 x 3, no exit side (nothing leaves it); the sim's low-power state has
//! no hook in the renderer, so the model carries no powered/unpowered parts. Anchors: `fx_chimney_<i>` over the stacks,
//! `fx_steam_<i>` over the tanks, `fx_fire_tank_<i>` on a holed tank, `light_door`, `light_flood_<i>`.
//!
//! Wear: 1 holes the vault, hangs the door skewed, holes one tank and takes the top off a stack; 2 opens the vault wide,
//! holes both tanks, breaks a stack (its top across the yard), bends the pylon at half its height and drops the wires.
//! The harness breaks the hall off jagged (its `volume`), never the yard. Bare (the scaffolding): the walls, the vault's
//! steel portal frames and the tanks' staves standing (`Built::standing`), the pylon's lower half, the stacks short.

use crate::kit::{Lod, Mat, Mesh, P, PLAIN};
use crate::v6::kit::architecture::{Opening, OpeningKind, WallSpec, wall};
use crate::v6::kit::props::{
    barrel_pile, crate_pile, floodlight_pole, lattice_mast, sagging_sheet,
};
use crate::v6::props::geo::{block, tube, turned};

use super::vehicle_factory::vault_strip;
use super::yard::{
    SiloForm, StackForm, arc_y, dirt, flag_pole, flat, gable_backs, pipe_run, ring_band,
    roller_door, silo, stack, stain, torn_floor, upright_tank, vault_ribs, vault_roof, wire,
};
use super::{Built, Ctx, Faction, Frame, Structure};

/// The power plant on its record.
pub const POWER_PLANT: Structure = Structure {
    faction: Faction::Meridian,
    record: "power_plant",
    build,
};

/// A transformer standing on y = 0: its tank, cooling fins on both x sides, insulators on top and the conservator drum
/// along x behind them.
fn transformer(
    p: &super::config::PowerPlant,
    lod: Lod,
    (paint, steel, porcelain): (Mat, Mat, Mat),
) -> Mesh {
    let mut m = Mesh::new();
    let (w, h, d) = p.transformer_mm;
    m.add(block([-w / 2, 0, -d / 2], [w / 2, h, d / 2], paint, PLAIN));
    if lod.0 >= 2 {
        return m;
    }
    let (out, th) = p.fin_mm;
    for s in [-1, 1] {
        for i in 0..p.fins {
            let z = -d / 2 + d * (2 * i + 1) / (2 * p.fins.max(1));
            let x0 = s * w / 2;
            let x1 = x0 + s * out;
            body_fin(
                &mut m,
                (x0.min(x1), x0.max(x1)),
                z,
                th,
                (h, p.fin_span_permille),
                steel,
            );
        }
    }
    let (ir, ih, n) = p.insulator_mm;
    let sides = if lod.0 == 0 { 6 } else { 4 };
    for i in 0..n {
        let x = -w / 2 + w * (2 * i + 1) / (2 * n.max(1));
        m.add(tube(
            [x, h, d / 4],
            [x, h + ih, d / 4],
            ir,
            ir * p.insulator_tip_permille / 1000,
            sides,
            porcelain,
            PLAIN,
        ));
    }
    let (dr, dl) = p.drum_mm;
    m.add(tube(
        [-dl / 2, h + dr, -d / 4],
        [dl / 2, h + dr, -d / 4],
        dr,
        dr,
        sides,
        paint,
        PLAIN,
    ));
    m
}

fn body_fin(
    m: &mut Mesh,
    (x0, x1): (i32, i32),
    z: i32,
    th: i32,
    (h, (f0, f1)): (i32, (i32, i32)),
    steel: Mat,
) {
    m.add(block(
        [x0, h * f0 / 1000, z - th / 2],
        [x1, h * f1 / 1000, z + th / 2],
        steel,
        PLAIN,
    ));
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let (c, y) = (&cx.c.power_plant, &cx.c.yard);
    let pal = cx.pal;
    let team = pal.team();
    let (brick, steel, dark) = (k.mat("arch_brick"), k.mat("arch_steel"), k.mat("arch_dark"));
    let corr = k.mat("arch_corrugated");
    let (olive, olive_dark) = (pal.mat("st_olive"), pal.mat("st_olive_dark"));
    let concrete = pal.mat("st_concrete");
    let ((ax0, ax1), (az0, az1), apron_h) = c.apron_mm;
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let (x0, x1) = c.hall_x_mm;
    let (z0, z1) = c.hall_z_mm;
    let t = c.wall_mm;
    let (xm, zm) = ((x0 + x1) / 2, (z0 + z1) / 2);
    let fit = !cx.bare;
    // ---- The hall: brick walls, the roller door in the front gable, windows on +x.
    let spec = |len: i32, openings: Vec<Opening>| WallSpec {
        len,
        h: c.eave_mm,
        thick: t,
        finish: "arch_brick",
        openings,
    };
    let (dw, dh) = c.door_mm;
    let w = x1 - x0;
    if lod.0 >= 2 {
        body.add(wall(k, lod, &spec(w, Vec::new())).moved([xm, 0, z1 - t / 2]));
    } else {
        let side = (w - dw) / 2;
        for sx in [-1, 1] {
            body.add(wall(k, lod, &spec(side, Vec::new())).moved([
                xm + sx * (dw + side) / 2,
                0,
                z1 - t / 2,
            ]));
        }
        body.add(
            wall(
                k,
                lod,
                &WallSpec {
                    len: dw,
                    h: c.eave_mm - dh,
                    thick: t,
                    finish: "arch_brick",
                    openings: Vec::new(),
                },
            )
            .moved([xm, dh, z1 - t / 2]),
        );
    }
    body.add(
        wall(k, lod, &spec(w, Vec::new()))
            .turned_y(2)
            .moved([xm, 0, z0 + t / 2]),
    );
    let windows: Vec<Opening> = c
        .windows_z_mm
        .iter()
        .map(|&z| Opening {
            kind: OpeningKind::Window,
            x: z,
            w: c.window_mm.0,
            y: c.sill_mm,
            h: c.window_mm.1,
            shutters: false,
        })
        .collect();
    body.add(
        wall(k, lod, &spec(z1 - z0 - 2 * t, windows))
            .turned_y(1)
            .moved([x1 - t / 2, 0, zm]),
    );
    body.add(
        wall(k, lod, &spec(z1 - z0 - 2 * t, Vec::new()))
            .turned_y(3)
            .moved([x0 + t / 2, 0, zm]),
    );
    if fit {
        let skew = if cx.wear == 1 { c.door_skew_mm } else { 0 };
        if lod.0 < 2 {
            body.add(
                roller_door(
                    &y.roller,
                    lod,
                    c.door_mm,
                    c.door_open_permille,
                    skew,
                    (steel, steel, dark),
                )
                .moved([xm, 0, z1]),
            );
        }
        anchors.push(("light_door".into(), [xm, dh + 300, z1 + 400]));
    }
    // ---- The vault.
    let vx = (x0 - c.overhang_mm / 2, x1 + c.overhang_mm / 2);
    let vz = (z0 - c.overhang_mm, z1 + c.overhang_mm);
    let holes: Vec<(i32, i32, i32, i32)> = match (cx.bare, cx.wear) {
        (true, _) | (false, 0) => Vec::new(),
        (false, 1) => c.holes_1.iter().map(|h| (h.1, h.2, h.3, h.4)).collect(),
        _ => c.holes_2.iter().map(|h| (h.1, h.2, h.3, h.4)).collect(),
    };
    if cx.bare {
        standing.add(vault_ribs(
            &y.vault,
            lod,
            (x0 + t / 2, x1 - t / 2),
            (z0, z1),
            (c.eave_mm, c.rise_mm),
            [3, 2, 1][usize::from(lod.0.min(2))],
            steel,
        ));
    } else if cx.wear < 2 {
        let mut vault = vault_roof(
            &y.vault,
            lod,
            vx,
            vz,
            (c.eave_mm, c.rise_mm),
            &holes,
            (corr, dark, Some(brick), steel),
        );
        if cx.wear > 0 {
            // The harness shows the ribs where the vault is open (`Built::frames`); the rest are never seen.
            vault.tris.retain(|t| t.mat != steel);
        }
        body.add(vault);
        if cx.wear > 0 && lod.0 < 2 {
            let arch = (c.eave_mm, c.rise_mm);
            body.add(gable_backs(
                &y.vault,
                lod,
                (x0, x1),
                (z0 + t / 2, z1 - t / 2),
                arch,
                brick,
            ));
        }
    }
    // WP11.12l-6: wear 2 caves the vault in. Its `holes_2` took every sheet course over the cell the harness keeps
    // whole, so only the vault's end trim stood there, a thin arc over the gable; now no vault stands, its sheets lie
    // in the rubble (`Built::rubble`), the holes still mark the soot.
    if !cx.bare {
        for &(hz0, hz1, hu0, hu1) in &holes {
            let u = (hu0 + hu1) / 2;
            scars.push((
                [
                    vx.0 + (vx.1 - vx.0) * u / 1000,
                    c.eave_mm + arc_y(c.rise_mm, u),
                    (hz0 + hz1) / 2,
                ],
                ((hz1 - hz0) / 2).max((vx.1 - vx.0) * (hu1 - hu0) / 2000),
            ));
        }
    }
    // ---- The stacks.
    let (sr, sh) = c.stack_mm;
    for (i, &(x, z)) in c.stacks_mm.iter().enumerate() {
        let form = if cx.bare {
            StackForm::Short(sh - c.stack_break_mm)
        } else {
            match (cx.wear, i) {
                (1, 1) => StackForm::Short(c.stack_loss_mm),
                (2, 0) => StackForm::Broken(c.stack_break_mm, c.stack_fall),
                (2, _) => StackForm::Short(c.stack_loss_mm),
                _ => StackForm::Whole,
            }
        };
        body.add(
            stack(
                &y.stack,
                lod,
                (sr, sh),
                form,
                (brick, dark, k.mat("arch_stone")),
            )
            .moved([x, 0, z]),
        );
        let top = match form {
            StackForm::Whole => sh,
            StackForm::Short(l) => sh - l,
            StackForm::Broken(at, _) => at,
        };
        anchors.push((format!("fx_chimney_{i}"), [x, top + 400, z]));
    }
    // ---- The cooling tanks: staves while building, holed when damaged.
    let (tr, th, tl) = c.tank_mm;
    for (i, &(x, z)) in c.tanks_mm.iter().enumerate() {
        if cx.bare {
            standing.add(
                silo(
                    &y.silo,
                    lod,
                    (tr, th, tl, 0),
                    SiloForm::Staves,
                    false,
                    &[],
                    (olive, olive_dark, steel, dark),
                )
                .moved([x, 0, z]),
            );
            continue;
        }
        let holed = cx.wear >= 2 || (cx.wear == 1 && c.holed_1.contains(&i));
        if cx.wear >= 2 && i == c.torn_tank.0 {
            body.add(
                silo(
                    &y.silo,
                    lod,
                    (tr, th, tl, 0),
                    SiloForm::Torn(c.torn_tank.1),
                    false,
                    &[],
                    (olive, olive_dark, steel, dark),
                )
                .moved([x, 0, z]),
            );
            let hy = tl + th * c.torn_tank.1 / 1000;
            scars.push(([x, hy, z], tr));
            // It burns on the floor of what is left of the tank.
            let fire = torn_floor(&y.silo, th, tl, c.torn_tank.1) + c.tank_anchor_mm.1;
            anchors.push((format!("fx_fire_tank_{i}"), [x, fire, z]));
            continue;
        }
        body.add(
            upright_tank(
                &y.upright,
                lod,
                (tr, th, tl),
                holed,
                (olive, olive_dark, steel, dark),
            )
            .moved([x, 0, z]),
        );
        let top = tl + th + y.upright.dome_mm;
        if holed {
            let (hole_h, fire_out, _) = c.tank_anchor_mm;
            let hy = tl + th * hole_h / 1000;
            scars.push(([x, hy, z + tr], tr / 2));
            anchors.push((format!("fx_fire_tank_{i}"), [x, hy, z + tr + fire_out]));
        } else {
            anchors.push((format!("fx_steam_{i}"), [x, top + c.tank_anchor_mm.2, z]));
        }
    }
    if !cx.bare {
        for run in c.pipes_mm.iter().filter(|_| cx.wear < 2 || lod.0 == 0) {
            let pts: Vec<P> = run.iter().map(|&(x, yy, z)| [x, yy, z]).collect();
            body.add(pipe_run(&y.pipe, lod, &pts, steel));
        }
    }
    // ---- The pylon: whole with its cross arms; bent at wear 2 (the top leaning over); its lower half going up.
    let (px, pz, ph) = c.pylon_mm;
    let bend = ph * c.bend_permille / 1000;
    if cx.bare {
        standing.add(lattice_mast(k, lod, bend).moved([px, 0, pz]));
    } else if cx.wear >= 2 {
        body.add(lattice_mast(k, lod, bend).moved([px, 0, pz]));
        let top = turned(
            lattice_mast(k, lod, ph - bend),
            [0, 0, 0],
            c.bend_turn,
            c.bend_tilt,
        );
        body.add(top.moved([px, bend, pz]));
    } else {
        body.add(lattice_mast(k, lod, ph).moved([px, 0, pz]));
        let (under, half, depth) = c.arms_mm;
        if lod.0 < 2 {
            body.add(block(
                [px - depth, ph - under - depth, pz - half],
                [px + depth, ph - under, pz + half],
                steel,
                PLAIN,
            ));
        }
        for &((ax, ay, az), (bx, by, bz)) in &c.wires_mm {
            body.add(wire(&y.wire, lod, [ax, ay, az], [bx, by, bz], dark));
        }
    }
    // ---- The transformer yard: barriers and transformers.
    for &(bx0, bz0, bx1, bz1) in &c.barriers_mm {
        body.add(block(
            [bx0, 0, bz0],
            [bx1, c.barrier_h_mm, bz1],
            concrete,
            PLAIN,
        ));
    }
    if !cx.bare {
        for &(x, z) in &c.transformers_mm {
            body.add(
                transformer(c, lod, (olive_dark, steel, k.mat("arch_insulator")))
                    .moved([x, apron_h, z]),
            );
        }
    }
    // ---- The apron: ruts out of the door, an oil stain, joints, worn edges.
    body.add(block([ax0, 0, az0], [ax1, apron_h, az1], concrete, PLAIN));
    let (lr, ls, lj) = c.lifts_mm;
    if lod.0 <= 1 {
        let (gap, rw, tone) = c.ruts_mm;
        for s in [-1, 1] {
            let x = xm + s * gap / 2;
            body.add(flat(
                (x - rw / 2, z1, x + rw / 2, az1),
                apron_h + lr,
                concrete,
                tone,
            ));
        }
        let (ox, oz, or, ot) = c.oil_mm;
        body.add(stain(ox, oz, or, apron_h + ls, (concrete, ot), c.oil_seed));
        if lod.0 == 0 {
            let (pitch, jw, jt) = c.joints_mm;
            let mut z = az0 + pitch;
            while z < az1 {
                body.add(flat(
                    (ax0, z - jw / 2, ax1, z + jw / 2),
                    apron_h + lj,
                    concrete,
                    jt,
                ));
                z += pitch;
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
    if !cx.bare {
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
    // ---- Team, muted and small: the flag, the vault tarps and edge band, the tank rings, the barrier stripes, the
    // crate cloth.
    let (fx, fz) = c.flag_mm;
    let (pole, cloth) = flag_pole(&y.flag, lod, cx.wear >= 2, (k.mat("arch_timber"), team));
    body.add(pole.moved([fx, apron_h, fz]));
    let mut cands = vec![cloth.moved([fx, apron_h, fz])];
    if !cx.bare {
        for &(tz, u0, u1) in &c.tarps {
            cands.push(vault_strip(
                vx,
                (u0, u1),
                (tz, tz + c.tarp_mm),
                (c.eave_mm, c.rise_mm, c.tarp_lift_mm),
                y.vault.segs.0,
                team,
            ));
        }
        for &(u0, u1) in &c.band_patches {
            cands.push(vault_strip(
                vx,
                (u0, u1),
                (vz.1 - c.team_band_mm, vz.1),
                (c.eave_mm, c.rise_mm, c.tarp_lift_mm / 2),
                y.vault.segs.0,
                team,
            ));
        }
        let (bc, bh, bs) = c.tank_band;
        for &(x, z) in &c.tanks_mm {
            let yc = tl + th * bc / 1000;
            cands.push(
                ring_band(tr, (yc - bh / 2, yc + bh / 2), (bs, c.tarp_lift_mm), team)
                    .moved([x, 0, z]),
            );
        }
        if cx.wear >= 2 {
            // A cloth thrown over the first barrier: seen from above at every level.
            let (bx0, _, bx1, bz1) = c.barriers_mm[0];
            let (back, l) = c.barrier_cloth_mm;
            cands.push(flat(
                (bx0, bz1 - back - l, bx1, bz1 - back),
                c.barrier_h_mm + lr,
                team,
                PLAIN,
            ));
        }
        let (sh_, sy, seg, gap) = c.stripes_mm;
        for &(bx0, bz0, bx1, bz1) in &c.barriers_mm {
            let along_x = bx1 - bx0 > bz1 - bz0;
            let len = if along_x { bx1 - bx0 } else { bz1 - bz0 };
            let mut s = gap / 2;
            while s + seg <= len {
                let mut m = Mesh::new();
                let (ya, yb) = (sy - sh_ / 2, sy + sh_ / 2);
                if along_x {
                    let z = bz1 + c.tarp_lift_mm / 4;
                    let (a, b) = (bx0 + s, bx0 + s + seg);
                    m.face(
                        &[[a, ya, z], [b, ya, z], [b, yb, z], [a, yb, z]],
                        team,
                        [0, 0, 1],
                    );
                } else {
                    let x = bx0 - c.tarp_lift_mm / 4;
                    let (a, b) = (bz0 + s, bz0 + s + seg);
                    m.face(
                        &[[x, ya, a], [x, ya, b], [x, yb, b], [x, yb, a]],
                        team,
                        [-1, 0, 0],
                    );
                }
                cands.push(m);
                s += seg + gap;
            }
        }
        if let Some(&(x, z)) = c.crates_mm.first()
            && lod.0 <= 1
            && !(cx.wear >= 2 && lod.0 >= 1)
        {
            let (w, d, h) = c.cloth_mm;
            let corners = [
                [x - w / 2, apron_h + h, z - d / 2],
                [x + w / 2, apron_h + h, z - d / 2],
                [x + w / 2, apron_h + h, z + d / 2],
                [x - w / 2, apron_h + h, z + d / 2],
            ];
            cands.push(sagging_sheet(
                corners,
                y.sheet.grid,
                y.sheet.sag_mm,
                y.sheet.thick_mm,
                (team, k.mat("arch_canvas_dark")),
            ));
        }
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[xm, 0, zm]],
        roof_level: Some(c.roof_level_mm),
        volumes: vec![([x0, 0, z0], [x1, c.eave_mm, z1])],
        ground: apron_h,
        standing,
        rubble: vec![brick, corr, k.mat("arch_stone")],
        frames: vec![Frame {
            vol: 0,
            axis: 2,
            eave: c.eave_mm,
            ridge: c.eave_mm + c.rise_mm,
            floor: 0,
            wall: t,
            vault: true,
            loft: false,
        }],
        mount: None,
    }
}
