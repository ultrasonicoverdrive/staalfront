//! The Meridian refinery (WP11.12l-4). Hybrid mapping of the build sheet: the plant house in plaster over a brick
//! plinth (the realistic supply depot's body and materials), the role core of the faction sheet round it: two tall
//! pale concrete silos (the concept's light silos; look round) with cone roofs, a walkway and a ladder, an inclined belt conveyor up to them from a crusher, a dumping hopper
//! with the harvester's dock ramp, a lean-to, lying tanks, an ore heap, a camo net over the crates, floodlights. Every
//! position and size is `refinery` and `yard` of `assets/design/structures_v6.ron`; this file only puts the pieces
//! together.
//!
//! The dock: the sim's refinery (`unit_defs.ron` kind 2) has `exit_side: PosX`, and `sf_sim::harvest` docks a harvester
//! at the middle of the cell next to the middle of that side (`placement::exit_cell`: x one past the footprint, y
//! `anchor + height / 2`); for the 3 x 4 footprint that is model `(+8000, +2000)` (sim y is model z). So the ramp runs
//! down to the `+x` edge on the row z `+2000`, and the hopper is centred on it.
//!
//! Wear: 1 tears holes in silo 2 (ore at its foot), lets the belt hang, takes one roof stack and holes the lean-to; 2
//! brings the conveyor down (its high end on the ground), tears silo 2 open (its top gone, the rim jagged), takes both
//! stacks, a floodlight and the camo net. The harness then breaks the plant house off jagged (its `volume`), never the
//! yard: the silos, the conveyor, the crusher and the hopper are not cut. Bare (the scaffolding): the house walls, the
//! hopper, the crusher's frame and the apron; the silos as legs, ring beams and staves (`Built::standing`, not cut).

use crate::kit::{Mesh, P, PLAIN};
use crate::v6::kit::architecture::{Opening, OpeningKind, WallSpec, wall};
use crate::v6::kit::props::{barrel_pile, camo_net, crate_pile, floodlight_pole, sagging_sheet};
use crate::v6::props::geo::{block, tube};

use super::construction_center::lean_to;
use super::pieces::tank;
use super::yard::{
    Belt, SiloForm, StackForm, cone_band, conveyor, crusher, dirt, flag_pole, flat, hopper_ramp,
    pipe_run, silo, stack, stain, torn_floor,
};
use super::{Built, Ctx, Faction, Structure};

/// The refinery on its record.
pub const REFINERY: Structure = Structure {
    faction: Faction::Meridian,
    record: "refinery",
    build,
};

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let (c, y) = (&cx.c.refinery, &cx.c.yard);
    let d = &c.detail;
    let pal = cx.pal;
    let team = pal.team();
    let (steel, dark, corr) = (
        k.mat("arch_steel"),
        k.mat("arch_dark"),
        k.mat("arch_corrugated"),
    );
    let (brick, plaster) = (k.mat("arch_brick"), k.mat("arch_plaster"));
    let (olive, olive_dark) = (pal.mat("st_olive"), pal.mat("st_olive_dark"));
    let concrete = pal.mat("st_concrete");
    // The ore: the blue-grey plate tone (no new material: a new one would renumber every structure's palette).
    let ore = pal.mat("st_plate_dark");
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut cands: Vec<Mesh> = Vec::new();
    let ((ax0, ax1), (az0, az1), apron_h) = c.apron_mm;
    // ---- The plant house: two storeys of plaster on a brick plinth, a flat roof behind a parapet.
    let (hx0, hx1) = c.house_x_mm;
    let (hz0, hz1) = c.house_z_mm;
    let (hl, hd) = (hx1 - hx0, hz1 - hz0);
    let (hxm, hzm) = ((hx0 + hx1) / 2, (hz0 + hz1) / 2);
    let t = k.d("wall.thick");
    let fit = !cx.bare && cx.wear == 0;
    let win = |x: i32, yy: i32| Opening {
        kind: OpeningKind::Window,
        x,
        w: k.d("window.w"),
        y: yy,
        h: k.d("window.h"),
        shutters: false,
    };
    let (g0, g1) = (k.d("window.sill"), k.d("window.sill") + c.storey_mm);
    let spec = |len: i32, openings: Vec<Opening>| WallSpec {
        len,
        h: c.eave_mm,
        thick: t,
        finish: "arch_plaster",
        openings,
    };
    let mut front_o: Vec<Opening> = c
        .windows_x_mm
        .iter()
        .flat_map(|&x| [win(x, g0), win(x, g1)])
        .filter(|o| o.y != g0 || (o.x - c.door_x_mm).abs() > k.d("door.w"))
        .collect();
    front_o.push(Opening {
        kind: OpeningKind::Door,
        x: c.door_x_mm,
        w: k.d("door.w"),
        y: 0,
        h: k.d("door.h"),
        shutters: false,
    });
    let side_o: Vec<Opening> = vec![win(0, g1)];
    body.add(wall(k, lod, &spec(hl, front_o)).moved([hxm, 0, hz1 - t / 2]));
    body.add(
        wall(k, lod, &spec(hl, vec![win(0, g1)]))
            .turned_y(2)
            .moved([hxm, 0, hz0 + t / 2]),
    );
    body.add(
        wall(k, lod, &spec(hd - t, side_o.clone()))
            .turned_y(3)
            .moved([hx0 + t / 2, 0, hzm]),
    );
    body.add(
        wall(k, lod, &spec(hd - t, side_o))
            .turned_y(1)
            .moved([hx1 - t / 2, 0, hzm]),
    );
    if lod.0 < 2 {
        // The brick plinth, a little proud of the plaster all round.
        body.add(block(
            [hx0 - d.plinth_proud_mm, 0, hz0 - d.plinth_proud_mm],
            [
                hx1 + d.plinth_proud_mm,
                c.plinth_mm,
                hz1 + d.plinth_proud_mm,
            ],
            brick,
            PLAIN,
        ));
    }
    let roof_top = c.eave_mm + c.roof_mm;
    if !cx.bare {
        body.add(block(
            [hx0, c.eave_mm, hz0],
            [hx1, roof_top, hz1],
            dark,
            PLAIN,
        ));
        if lod.0 < 2 {
            let (p, pw) = (c.parapet_mm, d.parapet_w_mm);
            for (lo, hi) in [
                ([hx0, roof_top, hz0], [hx1, roof_top + p, hz0 + pw]),
                ([hx0, roof_top, hz1 - pw], [hx1, roof_top + p, hz1]),
                ([hx0, roof_top, hz0], [hx0 + pw, roof_top + p, hz1]),
                ([hx1 - pw, roof_top, hz0], [hx1, roof_top + p, hz1]),
            ] {
                body.add(block(lo, hi, plaster, PLAIN));
            }
            // The eave skirt: four sloping corrugated sheets out and down from the roof edge, both faces.
            let (ov, drop) = c.cornice_mm;
            let (yt, yl) = (roof_top, roof_top - drop);
            let skirts = [
                (
                    [
                        [hx0, yt, hz1],
                        [hx1, yt, hz1],
                        [hx1 + ov, yl, hz1 + ov],
                        [hx0 - ov, yl, hz1 + ov],
                    ],
                    [0, ov, drop],
                ),
                (
                    [
                        [hx1, yt, hz0],
                        [hx0, yt, hz0],
                        [hx0 - ov, yl, hz0 - ov],
                        [hx1 + ov, yl, hz0 - ov],
                    ],
                    [0, ov, -drop],
                ),
                (
                    [
                        [hx1, yt, hz1],
                        [hx1, yt, hz0],
                        [hx1 + ov, yl, hz0 - ov],
                        [hx1 + ov, yl, hz1 + ov],
                    ],
                    [drop, ov, 0],
                ),
                (
                    [
                        [hx0, yt, hz0],
                        [hx0, yt, hz1],
                        [hx0 - ov, yl, hz1 + ov],
                        [hx0 - ov, yl, hz0 - ov],
                    ],
                    [-drop, ov, 0],
                ),
            ];
            // Not at wear 2: the break takes the roof edge (and the heavy state's level 1 is at the budget).
            for (q, n) in skirts.into_iter().filter(|_| cx.wear < 2) {
                body.face(&q, corr, n.map(i64::from));
                body.face(&[q[3], q[2], q[1], q[0]], corr, n.map(|v| -i64::from(v)));
            }
            for &(x, z, w, dd, h) in &c.hatches_mm {
                if cx.wear < 2 {
                    body.add(block(
                        [x - w / 2, roof_top, z - dd / 2],
                        [x + w / 2, roof_top + h, z + dd / 2],
                        dark,
                        PLAIN,
                    ));
                }
            }
            let (ax, az, ah, ar) = c.antenna_mm;
            if cx.wear < 2 && lod.0 == 0 {
                body.add(tube(
                    [ax, roof_top, az],
                    [ax, roof_top + ah, az],
                    ar,
                    ar * 4 / 10,
                    4,
                    steel,
                    PLAIN,
                ));
            }
            let (fx, fz, fs, fh) = c.fan_mm;
            if cx.wear < 2 {
                body.add(block(
                    [fx - fs / 2, roof_top, fz - fs / 2],
                    [fx + fs / 2, roof_top + fh, fz + fs / 2],
                    steel,
                    PLAIN,
                ));
            }
        }
        // The steel stacks on the roof: wear 1 takes one, wear 2 both.
        let (sr, sh) = c.stack_mm;
        for (i, &(x, z)) in c.stacks_mm.iter().enumerate() {
            let gone = cx.wear >= 2 || (cx.wear == 1 && i == c.lost_stack);
            if gone {
                continue;
            }
            body.add(
                stack(
                    &y.stack,
                    lod,
                    (sr, sh),
                    StackForm::Whole,
                    (steel, dark, steel),
                )
                .moved([x, roof_top, z]),
            );
            anchors.push((
                format!("fx_chimney_{i}"),
                [x, roof_top + sh + d.smoke_mm.0, z],
            ));
        }
        // The lean-to on the house front, its corrugated roof holed when damaged.
        let ((lx0, lx1), (lz0, lz1), (ly0, ly1)) = c.lean_to_mm;
        let pieces: Vec<(i32, i32)> = if cx.wear >= 1 {
            let (h0, h1) = c.lean_hole_mm;
            scars.push(([(h0 + h1) / 2, ly0, (lz0 + lz1) / 2], (h1 - h0) / 2));
            vec![(lx0, h0), (h1, lx1)]
        } else {
            vec![(lx0, lx1)]
        };
        for (a, b) in pieces {
            body.add(lean_to((a, b), (lz0, ly0), (lz1, ly1), d.lean_mm.0, corr));
        }
        if lod.0 == 0 || (lod.0 == 1 && cx.wear < 2) {
            let (_, inset, half, (zb, zf), drop) = d.lean_mm;
            for x in [lx0 + inset, lx1 - inset] {
                body.add(block(
                    [x - half, 0, lz1 - zb],
                    [x + half, ly1 - drop, lz1 - zf],
                    steel,
                    PLAIN,
                ));
            }
        }
        anchors.push((
            "light_door".into(),
            [
                hx0 + hl / 2 + c.door_x_mm,
                k.d("door.h") + d.light_mm.0,
                hz1 + d.light_mm.1,
            ],
        ));
    }
    // ---- The silos with their walkway and ladder.
    let (r, h, legs, cone) = c.silo_mm;
    for (i, &(x, z)) in c.silos_mm.iter().enumerate() {
        let form = if cx.bare {
            SiloForm::Staves
        } else if cx.wear >= 2 && i == 1 {
            SiloForm::Torn(c.torn_permille)
        } else {
            SiloForm::Whole
        };
        // The tears of wear 1; at wear 2 silo 2 is torn open instead.
        let holes: Vec<(i32, i32, i32, i32)> = if cx.bare || cx.wear != 1 {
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
            anchors.push((
                format!("fx_smoke_silo_{i}"),
                [x, torn_floor(&y.silo, h, legs, keep) + d.smoke_mm.1, z],
            ));
        }
        if !holes.is_empty() && lod.0 < 2 {
            // Ore run out at the foot under the tear.
            let (sr, sh, seed) = d.spill_mm;
            let p = crate::kit::on_circle(r + sr, holes[0].0, 64);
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
    if !cx.bare && c.silos_mm.len() >= 2 && lod.0 < 2 {
        // The walkway between the silo tops (gone with the torn silo).
        let (a, b) = (c.silos_mm[0], c.silos_mm[1]);
        let wy = legs + h;
        let ww = y.silo.walkway_mm / 2;
        let (inr, (under, over), (rail, rail_h)) = d.walkway;
        let inr = r * inr / 1000;
        if cx.wear < 2 {
            body.add(block(
                [a.0 + inr, wy - under, a.1 - ww],
                [b.0 - inr, wy + over, b.1 + ww],
                steel,
                PLAIN,
            ));
            if lod.0 == 0 {
                for zz in [a.1 - ww, b.1 + ww] {
                    body.add(block(
                        [a.0 + inr, wy + over, zz - rail],
                        [b.0 - inr, wy + rail_h, zz + rail],
                        steel,
                        PLAIN,
                    ));
                }
            }
        }
    }
    // ---- The crusher, the conveyor up to the silos.
    let (crx, crz) = c.crusher_mm;
    body.add(crusher(&y.crusher, lod, cx.bare, (steel, olive, dark)).moved([crx, apron_h, crz]));
    anchors.push((
        "fx_fire_crusher".into(),
        [crx, apron_h + y.crusher.frame_mm.2, crz],
    ));
    if !cx.bare {
        let ((ax, ay, az), (bx, by, bz)) = c.conveyor_mm;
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
    }
    // ---- The hopper and the dock ramp, the ore heap.
    let (hop, band) = hopper_ramp(
        &y.hopper,
        lod,
        (c.hopper_x_mm, c.hopper_z_mm, c.hopper_h_mm),
        (
            c.ramp_mm.0,
            c.ramp_mm.1,
            cx.c.record("refinery").cells.0 * cx.c.cell_mm / 2,
        ),
        (c.hopper_roof_permille, c.hopper_band_mm),
        (concrete, dark, steel, corr, ore),
        team,
    );
    body.add(hop);
    if !cx.bare {
        let (ex, ez, er, eh) = c.heap_mm;
        // A broken yard seen from further keeps the heap's core only (the jagged house costs the triangles).
        if lod.0 == 0 || (lod.0 == 1 && cx.wear < 2) {
            let ((n0, n1), ring, (cr, ch), (seed, _)) = d.heap;
            let n = if lod.0 == 0 { n0 } else { n1 };
            for i in 0..n {
                let p = crate::kit::on_circle(er * ring / 1000, i * 64 / n, 64);
                body.add(crate::stages::chunk(
                    [ex + p[0], apron_h, ez + p[1]],
                    er * cr / 1000,
                    eh * ch / 1000,
                    seed + i as u32,
                    ore,
                    lod,
                ));
            }
        }
        body.add(crate::stages::chunk(
            [ex, apron_h, ez],
            er,
            eh,
            d.heap.3.1,
            ore,
            lod,
        ));
    }
    // ---- The apron: ruts up to the ramp, ore dust, cracked joints, worn edges.
    body.add(block([ax0, 0, az0], [ax1, apron_h, az1], concrete, PLAIN));
    if lod.0 <= 1 {
        let (gap, rw, tone) = c.ruts_mm;
        let zc = (c.hopper_z_mm.0 + c.hopper_z_mm.1) / 2;
        for s in [-1, 1] {
            let z = zc + s * gap / 2;
            body.add(flat(
                (c.hopper_x_mm.1, z - rw / 2, ax1, z + rw / 2),
                apron_h + d.lifts_mm.0,
                concrete,
                tone,
            ));
        }
        for (i, &(x, z, rr)) in c.dust_mm.iter().enumerate() {
            body.add(stain(
                x,
                z,
                rr,
                apron_h + d.lifts_mm.1,
                (ore, c.dust_tone),
                d.dust_seed + i as u32,
            ));
        }
        if lod.0 == 0 {
            let (pitch, jw, jt) = c.joints_mm;
            let mut z = az0 + pitch;
            while z < az1 {
                body.add(flat(
                    (ax0, z - jw / 2, ax1, z + jw / 2),
                    apron_h + d.lifts_mm.2,
                    concrete,
                    jt,
                ));
                z += pitch;
            }
            let earth = pal.mat("st_earth");
            let (s0, s1, s2) = d.dirt_seeds;
            for (a, b, o, seed) in [
                ((ax0, az1), (ax1, az1), (0, 1), s0),
                ((ax0, az0), (ax0, az1), (-1, 0), s1),
                ((ax0, az0), (ax1, az0), (0, -1), s2),
            ] {
                body.add(dirt(a, b, o, c.dirt_mm, apron_h, earth, seed));
            }
        }
    }
    // ---- The yard: lying tanks, pipes, crates under the camo net, barrels, floodlights.
    if !cx.bare {
        let far_broken = cx.wear >= 2 && lod.0 >= 1;
        for &(x, z, along_z) in &c.tanks_mm {
            // Seen from far the lying tanks go (the budget of level 2).
            if lod.0 >= 2 {
                continue;
            }
            let m = tank(k, &cx.c.pieces.tank, lod, olive);
            let m = if along_z == 1 { m.turned_y(1) } else { m };
            body.add(m.moved([x, apron_h, z]));
        }
        for run in c.pipes_mm.iter().filter(|_| cx.wear < 2 || lod.0 == 0) {
            let pts: Vec<P> = run.iter().map(|&(x, yy, z)| [x, yy, z]).collect();
            body.add(pipe_run(&y.pipe, lod, &pts, steel));
        }
        if lod.0 <= 1 && !far_broken {
            for &(x, z) in &c.crates_mm {
                body.add(crate_pile(k, lod).moved([x, apron_h, z]));
            }
            // The barrels are a level-0 detail (the budget of level 1).
            for &(x, z) in c.barrels_mm.iter().filter(|_| lod.0 == 0) {
                body.add(barrel_pile(k, lod).moved([x, apron_h, z]));
            }
        }
        let (nx, nz, nw, nd, nh) = c.net_mm;
        if cx.wear < 2 && lod.0 <= 1 {
            body.add(camo_net(k, lod, nw, nd, nh).moved([nx, apron_h, nz]));
        }
        let floods = if cx.wear >= 2 { 1 } else { c.floods_mm.len() };
        for (i, &(x, z)) in c.floods_mm.iter().enumerate().take(floods) {
            if lod.0 == 0 || (lod.0 == 1 && cx.wear < 2) {
                body.add(floodlight_pole(k, lod, k.d("flood.h")).moved([x, apron_h, z]));
            }
            anchors.push((
                format!("light_flood_{i}"),
                [x, apron_h + k.d("flood.h") + d.flood_light_mm, z],
            ));
        }
    }
    // ---- Team, muted and small: the flag on the roof, the roof tarps, the silo cone rings, the hopper roof's edge,
    // the cloth over the crates.
    let (fx, fz) = c.flag_mm;
    let fy = if cx.bare { apron_h } else { roof_top };
    let (pole, cloth) = flag_pole(&y.flag, lod, cx.wear >= 2, (k.mat("arch_timber"), team));
    let from = body.tris.len();
    body.add(pole.moved([fx, fy, fz]));
    let fixtures = vec![([fx, fy, fz], from..body.tris.len())];
    cands.push(cloth.moved([fx, fy, fz]));
    if !cx.bare {
        for &(x0, z0, x1, z1) in &c.roof_tarps_mm {
            let mut m = Mesh::new();
            let yy = roof_top + c.tarp_lift_mm;
            m.face(
                &[[x0, yy, z0], [x1, yy, z0], [x1, yy, z1], [x0, yy, z1]],
                team,
                [0, 1, 0],
            );
            cands.push(m);
        }
        for (i, &(x, z)) in c.silos_mm.iter().enumerate() {
            if cx.wear >= 2 && i == 1 {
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
        cands.push(band);
        if let Some(&(x, z)) = c.crates_mm.first()
            && lod.0 <= 1
        {
            let (w, dd) = c.cloth_mm;
            let hh = d.cloth_h_mm;
            let corners = [
                [x - w / 2, apron_h + hh, z - dd / 2],
                [x + w / 2, apron_h + hh, z - dd / 2],
                [x + w / 2, apron_h + hh, z + dd / 2],
                [x - w / 2, apron_h + hh, z + dd / 2],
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
    let _ = fit;
    Built {
        fixtures,
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![[hxm, 0, hzm]],
        roof_level: Some(c.roof_level_mm),
        volumes: vec![([hx0, 0, hz0], [hx1, c.eave_mm, hz1])],
        ground: apron_h,
        standing,
        rubble: vec![plaster, brick, k.mat("arch_stone")],
        frames: Vec::new(),
        mount: None,
    }
}
