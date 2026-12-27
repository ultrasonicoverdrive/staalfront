//! The Meridian ore silo (WP11.12l-5). The short sheet's two silos of the refinery (the same `silo` and `cone_band`
//! pieces) on a concrete pad, a walkway and a pipe between their tops, a flat-roofed loading shed with a chute out of
//! its front, a lying tank, crates under a cloth. Every position and size is `ore_silo` of
//! `assets/design/structures_v6.ron`.
//!
//! The game: `unit_defs.ron` kind 43, footprint 2 x 2, no function and no exit side: it stores ore, nothing docks at it,
//! so the model has no dock. Anchors: `fx_smoke_silo_<i>` over a torn silo, `fx_dust_chute` at the chute's foot,
//! `light_shed`, `light_flood_<i>`.
//!
//! Wear: 1 tears holes in both silos (ore at their feet) and lets the chute's belt hang; 2 tears one silo open (its top
//! gone, the rim jagged), brings the chute down, takes the walkway and the top pipe. The harness breaks the shed off
//! jagged (its `volume`), never the silos. Bare: the shed walls and the pad; the silos as staves (`Built::standing`).

use crate::kit::{Mesh, P, PLAIN};
use crate::v6::kit::architecture::{Opening, OpeningKind, WallSpec, wall};
use crate::v6::kit::props::{barrel_pile, crate_pile, floodlight_pole, sagging_sheet};
use crate::v6::props::geo::block;

use super::construction_center::lean_to;
use super::pieces::tank;
use super::yard::{
    Belt, SiloForm, cone_band, conveyor, dirt, flag_pole, flat, pipe_run, silo, stain, torn_floor,
};
use super::{Built, Ctx, Faction, Structure};

/// The ore silo on its record.
pub const ORE_SILO: Structure = Structure {
    faction: Faction::Meridian,
    record: "ore_silo",
    build,
};

/// A deck `w` wide from `a` to `b` (x, z) at height `y`, `th` thick: top and underside.
fn deck(a: (i32, i32), b: (i32, i32), (w, y, th): (i32, i32, i32), mat: crate::kit::Mat) -> Mesh {
    let (dx, dz) = (i64::from(b.0 - a.0), i64::from(b.1 - a.1));
    let len = ((dx * dx + dz * dz) as f64).sqrt().max(1.0) as i64;
    let (px, pz) = (
        (-dz * i64::from(w) / 2 / len) as i32,
        (dx * i64::from(w) / 2 / len) as i32,
    );
    let q = |yy: i32| {
        [
            [a.0 + px, yy, a.1 + pz],
            [b.0 + px, yy, b.1 + pz],
            [b.0 - px, yy, b.1 - pz],
            [a.0 - px, yy, a.1 - pz],
        ]
    };
    let mut m = Mesh::new();
    m.face(&q(y), mat, [0, 1, 0]);
    let mut under = q(y - th);
    under.reverse();
    m.face(&under, mat, [0, -1, 0]);
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let (c, y) = (&cx.c.ore_silo, &cx.c.yard);
    let pal = cx.pal;
    let team = pal.team();
    let (steel, dark) = (k.mat("arch_steel"), k.mat("arch_dark"));
    let plaster = k.mat("arch_plaster");
    let (olive, olive_dark) = (pal.mat("st_olive"), pal.mat("st_olive_dark"));
    let concrete = pal.mat("st_concrete");
    let ore = pal.mat("st_plate_dark");
    let ((ax0, ax1), (az0, az1), apron_h) = c.apron_mm;
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let fit = !cx.bare;
    // ---- The silos.
    let (r, h, legs, cone) = c.silo_mm;
    for (i, &(x, z)) in c.silos_mm.iter().enumerate() {
        let form = if cx.bare {
            SiloForm::Staves
        } else if cx.wear >= 2 && i == c.torn_silo {
            SiloForm::Torn(c.torn_permille)
        } else {
            SiloForm::Whole
        };
        let holes: Vec<(i32, i32, i32, i32)> = if cx.bare || cx.wear == 0 || form != SiloForm::Whole
        {
            Vec::new()
        } else {
            c.silo_holes
                .iter()
                .filter(|o| o.0 == i)
                .map(|o| (o.1, o.2, o.3, o.4))
                .collect()
        };
        for &(a, hy, hw, _) in &holes {
            let p = crate::kit::on_circle(r, a, 64);
            scars.push(([x + p[0], legs + hy, z + p[1]], hw));
        }
        let m = silo(
            &y.silo,
            lod,
            (r, h, legs, cone),
            form,
            i == c.ladder_silo,
            &holes,
            (concrete, olive_dark, steel, dark),
        )
        .moved([x, 0, z]);
        if cx.bare {
            standing.add(m);
        } else {
            body.add(m);
        }
        if let SiloForm::Torn(keep) = form {
            let top = legs + h * keep / 1000;
            anchors.push((
                format!("fx_smoke_silo_{i}"),
                [x, torn_floor(&y.silo, h, legs, keep) + c.anchor_mm.0, z],
            ));
            scars.push(([x, top, z], r));
        }
        let (sr, sh, seed) = c.spill_mm;
        if let Some(&(a, ..)) = holes.first().filter(|_| lod.0 < 2) {
            let p = crate::kit::on_circle(r + sr, a, 64);
            body.add(crate::stages::chunk(
                [x + p[0], apron_h, z + p[1]],
                sr,
                sh,
                seed + i as u32,
                ore,
                lod,
            ));
        }
    }
    // The walkway and the pipe between the tops (gone with a torn silo).
    if fit && cx.wear < 2 && lod.0 < 2 {
        let (a, b) = (c.silos_mm[0], c.silos_mm[1]);
        let (ww, rail) = c.walkway_mm;
        let wy = legs + h;
        // From cone foot to cone foot: pulled in by the radius along the line.
        let (dx, dz) = (i64::from(b.0 - a.0), i64::from(b.1 - a.1));
        let len = ((dx * dx + dz * dz) as f64).sqrt().max(1.0) as i64;
        let pull = |p: (i32, i32), s: i64| {
            (
                p.0 + (s * dx * i64::from(r) / len) as i32,
                p.1 + (s * dz * i64::from(r) / len) as i32,
            )
        };
        let (pa, pb) = (pull(a, 1), pull(b, -1));
        body.add(deck(pa, pb, (ww, wy, y.hopper.lip_mm / 4), steel));
        if lod.0 == 0 {
            body.add(deck(pa, pb, (ww, wy + rail, y.hopper.lip_mm / 4), steel));
        }
        let pts: Vec<P> = c.top_pipe_mm.iter().map(|&(x, yy, z)| [x, yy, z]).collect();
        body.add(pipe_run(&y.pipe, lod, &pts, steel));
    }
    // ---- The loading shed: plaster walls, a flat roof, the opening on +z; the chute out of it.
    let ((sx0, sx1), (sz0, sz1)) = (c.shed_x_mm, c.shed_z_mm);
    let (sxm, szm) = ((sx0 + sx1) / 2, (sz0 + sz1) / 2);
    let t = c.wall_mm;
    let spec = |len: i32, openings: Vec<Opening>| WallSpec {
        len,
        h: c.shed_h_mm,
        thick: t,
        finish: "arch_plaster",
        openings,
    };
    let (ow, oh) = c.opening_mm;
    let front = vec![Opening {
        kind: OpeningKind::Door,
        x: 0,
        w: ow,
        y: 0,
        h: oh,
        shutters: false,
    }];
    body.add(wall(k, lod, &spec(sx1 - sx0, front)).moved([sxm, 0, sz1 - t / 2]));
    body.add(
        wall(k, lod, &spec(sx1 - sx0, Vec::new()))
            .turned_y(2)
            .moved([sxm, 0, sz0 + t / 2]),
    );
    body.add(
        wall(k, lod, &spec(sz1 - sz0 - 2 * t, Vec::new()))
            .turned_y(1)
            .moved([sx1 - t / 2, 0, szm]),
    );
    body.add(
        wall(k, lod, &spec(sz1 - sz0 - 2 * t, Vec::new()))
            .turned_y(3)
            .moved([sx0 + t / 2, 0, szm]),
    );
    // WP11.12l-6: a mono-pitch corrugated roof (it was a flat black slab), high at the back, overhanging all round,
    // the side walls' tops filled up to it.
    let (ov, rise) = c.shed_roof_mm;
    let (yb, yf) = (c.shed_h_mm + c.roof_mm + rise, c.shed_h_mm + c.roof_mm);
    let roof_y = |z: i32| yb + (yf - yb) * (z - (sz0 - ov)) / (sz1 - sz0 + 2 * ov);
    if fit {
        body.add(lean_to(
            (sx0 - ov, sx1 + ov),
            (sz0 - ov, yb),
            (sz1 + ov, yf),
            c.roof_mm,
            k.mat("arch_corrugated"),
        ));
        for (x, o) in [(sx0, -1), (sx1, 1)] {
            body.face(
                &[
                    [x, c.shed_h_mm, sz1],
                    [x, c.shed_h_mm, sz0],
                    [x, roof_y(sz0) - c.roof_mm, sz0],
                    [x, roof_y(sz1) - c.roof_mm, sz1],
                ],
                plaster,
                [o, 0, 0],
            );
        }
        anchors.push((
            "light_shed".into(),
            [sxm, oh + c.anchor_mm.1, sz1 + c.anchor_mm.2],
        ));
        let ((ax, ay, az), (bx, by, bz)) = c.chute_mm;
        let form = match cx.wear {
            0 => Belt::Whole,
            1 => Belt::Hanging,
            _ => Belt::Fallen(c.bend_permille),
        };
        body.add(conveyor(
            &y.conveyor,
            lod,
            [ax, ay, az],
            [bx, by, bz],
            form,
            (steel, dark),
        ));
        anchors.push(("fx_dust_chute".into(), [ax, ay + c.anchor_mm.3, az]));
    }
    // ---- The pad and the yard.
    body.add(block([ax0, 0, az0], [ax1, apron_h, az1], concrete, PLAIN));
    let (lr, ls, lj) = c.lifts_mm;
    if lod.0 <= 1 {
        let (gap, rw, tone) = c.ruts_mm;
        for s in [-1, 1] {
            let x = sxm + s * gap / 2;
            body.add(flat(
                (x - rw / 2, sz1, x + rw / 2, az1),
                apron_h + lr,
                concrete,
                tone,
            ));
        }
        for (i, &(x, z, rr)) in c.dust_mm.iter().enumerate() {
            body.add(stain(
                x,
                z,
                rr,
                apron_h + ls,
                (ore, c.dust_tone),
                c.dust_seed + i as u32,
            ));
        }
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
    if fit {
        for run in c.pipes_mm.iter() {
            let pts: Vec<P> = run.iter().map(|&(x, yy, z)| [x, yy, z]).collect();
            body.add(pipe_run(&y.pipe, lod, &pts, steel));
        }
        let (tx, tz, along_z) = c.tank_mm;
        if lod.0 < 2 {
            let m = tank(k, &cx.c.pieces.tank, lod, olive);
            let m = if along_z == 1 { m.turned_y(1) } else { m };
            body.add(m.moved([tx, apron_h, tz]));
        }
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
                [x, apron_h + k.d("flood.h") + c.anchor_mm.4, z],
            ));
        }
    }
    // ---- Team, muted and small: the flag, the shed roof tarps, the cone rings, the crate cloth.
    let (fx, fz) = c.flag_mm;
    let (pole, cloth) = flag_pole(&y.flag, lod, cx.wear >= 2, (k.mat("arch_timber"), team));
    body.add(pole.moved([fx, apron_h, fz]));
    let mut cands = vec![cloth.moved([fx, apron_h, fz])];
    if fit {
        for &(x0, z0, x1, z1) in &c.roof_tarps_mm {
            let mut m = Mesh::new();
            let (y0, y1) = (roof_y(z0) + c.tarp_lift_mm, roof_y(z1) + c.tarp_lift_mm);
            m.face(
                &[[x0, y0, z0], [x1, y0, z0], [x1, y1, z1], [x0, y1, z1]],
                team,
                [0, 1, 0],
            );
            cands.push(m);
        }
        for (i, &(x, z)) in c.silos_mm.iter().enumerate() {
            if cx.wear >= 2 && i == c.torn_silo {
                continue;
            }
            cands.push(
                cone_band(
                    &y.silo,
                    (r, legs + h, cone),
                    (c.cone_band_mm, c.cone_band_segs, c.tarp_lift_mm),
                    team,
                )
                .moved([x, 0, z]),
            );
        }
        if let Some(&(x, z)) = c.crates_mm.first()
            && lod.0 <= 1
            && !(cx.wear >= 2 && lod.0 >= 1)
        {
            let (w, d, hh) = c.cloth_mm;
            let corners = [
                [x - w / 2, apron_h + hh, z - d / 2],
                [x + w / 2, apron_h + hh, z - d / 2],
                [x + w / 2, apron_h + hh, z + d / 2],
                [x - w / 2, apron_h + hh, z + d / 2],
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
        hearts: vec![[sxm, 0, szm]],
        roof_level: Some(c.roof_level_mm),
        volumes: vec![([sx0, 0, sz0], [sx1, c.shed_h_mm, sz1])],
        ground: apron_h,
        standing,
        rubble: vec![plaster, concrete, steel],
        frames: Vec::new(),
        mount: None,
    }
}
