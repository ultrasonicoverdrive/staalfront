//! The Meridian construction center (WP11.12l-2), the first real recipe of the structures harness. Hybrid mapping of the
//! plan (decision Tijmen 17-12-2026): the body and materials of the "realistic" farmhouse concept (a two-floor plaster
//! farmhouse with a tile roof, dormers, a chimney, shutters; a brick annex with a flat terrace, sandbags and a dish), the
//! role core of the Meridian faction sheet (a timber gantry crane over a concrete crane yard, a radio mast, a generator, a
//! fuel tank, floodlights). Every position and size is `construction_center` and `pieces` of
//! `assets/design/structures_v6.ron`; this file only puts the pieces together.
//!
//! Wear (the recipe opens its own roofs): 1 opens two holes in the roof, blows the shutters; 2 opens three large holes,
//! drops the dormers and the chimney, brings the crane down (one leg and the girder), cuts the mast to a stub and takes
//! one floodlight. Bare (the scaffolding): only the walls of the house and the annex and the apron; no roofs, fittings or
//! yard.

use crate::kit::{Mesh, P, PLAIN};
use crate::v6::kit::architecture::{
    Covering, Hole, Opening, OpeningKind, RoofSpec, WallSpec, chimney, dormer, pitched_roof, wall,
};
use crate::v6::kit::props::{crate_pile, floodlight_pole, sagging_sheet, sandbag_run};
use crate::v6::props::geo::block;

use super::cloth::draped_stack;
use super::pieces::{Crane, dish, gantry, machine, mast, tank};
use super::yard::dirt;
use super::{Built, Ctx, Faction, Frame, Structure};

/// The construction center on its record.
pub const CONSTRUCTION_CENTER: Structure = Structure {
    faction: Faction::Meridian,
    record: "construction_center",
    build,
};

/// The roof holes of each wear (along x from the house's middle; `detail.holes_mm`): at 0 a few missing tiles on a
/// whole roof (rafters show), away from the tarps and dormers.
fn holes(d: &super::config::CenterDetail, wear: u8) -> Vec<Hole> {
    let list = match wear {
        0 => &d.holes_mm.0,
        1 => &d.holes_mm.1,
        _ => &d.holes_mm.2,
    };
    list.iter()
        .map(|&(side, x0, x1, r0, r1)| Hole {
            side,
            x0,
            x1,
            r0,
            r1,
        })
        .collect()
}

/// The centre of a hole on the roof (model space) and its radius.
fn scar(roof: &RoofSpec, h: &Hole, rows: i32, wall_h: i32, at: (i32, i32)) -> (P, i32) {
    let t = (h.r0 + h.r1) * 1000 / (2 * rows);
    let (z, y) = roof.at(t);
    let r = ((h.x1 - h.x0) / 2).max((h.r1 - h.r0) * roof.half() / rows / 2);
    ([at.0 + (h.x0 + h.x1) / 2, wall_h + y, at.1 + h.side * z], r)
}

fn put(m: Mesh, quarters: u8, at: P) -> Mesh {
    m.turned_y(quarters).moved(at)
}

/// A flat quad on the front (`side` 1) or back (-1) slope of the roof, `w` wide from `x`, between fractions `t0` and
/// `t1` per mille from the ridge, `lift` mm over the nominal slope (a roof tarp: one team panel).
#[allow(clippy::too_many_arguments)]
fn slope_panel(
    roof: &RoofSpec,
    wall_h: i32,
    at: (i32, i32),
    (x, w, side): (i32, i32, i32),
    (t0, t1): (i32, i32),
    lift: i32,
    team: crate::kit::Mat,
) -> Mesh {
    let (z0, y0) = roof.at(t0);
    let (z1, y1) = roof.at(t1);
    // The slope's normal (0, half, ridge - eave_y), lifted along it.
    let (ny, nz) = (
        i64::from(roof.half()),
        i64::from(roof.ridge() - roof.eave_y()),
    );
    let len = ((ny * ny + nz * nz) as f64).sqrt();
    let (ly, lz) = (
        (ny as f64 / len * f64::from(lift)) as i32,
        (nz as f64 / len * f64::from(lift)) as i32,
    );
    let p = |xx: i32, z: i32, y: i32| [xx, wall_h + y + ly, at.1 + side * (z + lz)];
    let mut m = Mesh::new();
    m.face(
        &[
            p(x, z0, y0),
            p(x + w, z0, y0),
            p(x + w, z1, y1),
            p(x, z1, y1),
        ],
        team,
        [0, ny, i64::from(side) * nz],
    );
    m
}

/// The banner on the front wall (its face at `z`): a team cloth from `top` down `drop`, hanging a little out at the
/// hem, on a timber pole (level 0).
fn banner(
    k: &crate::v6::kit::arch_config::ArchConfig,
    d: &super::config::CenterDetail,
    lod: crate::kit::Lod,
    (x, w, top, drop): (i32, i32, i32, i32),
    z: i32,
    team: crate::kit::Mat,
) -> Mesh {
    let mut m = Mesh::new();
    let (mid, hem) = (top - drop / 2, top - drop);
    let (oa, ob, oc) = d.banner_out_mm;
    for (y0, y1, o0, o1) in [(top, mid, oa, ob), (mid, hem, ob, oc)] {
        m.face(
            &[
                [x, y0, z + o0],
                [x + w, y0, z + o0],
                [x + w, y1, z + o1],
                [x, y1, z + o1],
            ],
            team,
            [0, 0, 1],
        );
    }
    if lod.0 == 0 {
        let (po, ph, pd) = d.banner_pole_mm;
        m.add(block(
            [x - po, top - ph, z],
            [x + w + po, top + ph, z + pd],
            k.mat("arch_timber"),
            PLAIN,
        ));
    }
    m
}

/// A lean-to slab of `mat` from the wall edge (`y0` at `z0`) to the front edge (`y1` at `z1`), `x0..x1`, `thick` deep
/// (also the barracks' porch roofs).
pub fn lean_to(
    x: (i32, i32),
    (z0, y0): (i32, i32),
    (z1, y1): (i32, i32),
    thick: i32,
    mat: crate::kit::Mat,
) -> Mesh {
    let mut m = Mesh::new();
    let (ny, nz) = (i64::from(z1 - z0), i64::from(y0 - y1));
    let q = |dy: i32| {
        [
            [x.0, y0 + dy, z0],
            [x.1, y0 + dy, z0],
            [x.1, y1 + dy, z1],
            [x.0, y1 + dy, z1],
        ]
    };
    m.face(&q(0), mat, [0, ny, nz]);
    m.face(&q(-thick), mat, [0, -ny, -nz]);
    m.face(
        &[
            [x.0, y1, z1],
            [x.1, y1, z1],
            [x.1, y1 - thick, z1],
            [x.0, y1 - thick, z1],
        ],
        mat,
        [0, 0, 1],
    );
    for (xx, o) in [(x.0, -1), (x.1, 1)] {
        m.face(
            &[
                [xx, y0, z0],
                [xx, y1, z1],
                [xx, y1 - thick, z1],
                [xx, y0 - thick, z0],
            ],
            mat,
            [o, 0, 0],
        );
    }
    m
}

/// A flat team stripe on the apron, `lift` over it.
fn stripe(r: (i32, i32, i32, i32), y: i32, lift: i32, team: crate::kit::Mat) -> Mesh {
    let y = y + lift;
    let mut m = Mesh::new();
    m.face(
        &[[r.0, y, r.1], [r.2, y, r.1], [r.2, y, r.3], [r.0, y, r.3]],
        team,
        [0, 1, 0],
    );
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let (c, p) = (&cx.c.construction_center, &cx.c.pieces);
    let (hs, an, dt) = (&c.house, &c.annex, &c.detail);
    let t = k.d("wall.thick");
    let fit = !cx.bare && cx.wear == 0;
    let (l, d, wall_h) = (hs.len_mm, hs.depth_mm, hs.wall_mm);
    let (hx, hz) = hs.at_mm;
    let win = |x: i32, y: i32, shutters: bool| Opening {
        kind: OpeningKind::Window,
        x,
        w: k.d("window.w"),
        y,
        h: k.d("window.h"),
        shutters: shutters && fit,
    };
    let (g0, g1) = (k.d("window.sill"), k.d("window.sill") + dt.upper_mm);
    let spec = |len: i32, h: i32, finish: &'static str, openings: Vec<Opening>| WallSpec {
        len,
        h,
        thick: t,
        finish,
        openings,
    };
    let door = |x: i32| Opening {
        kind: OpeningKind::Door,
        x,
        w: k.d("door.w"),
        y: 0,
        h: k.d("door.h"),
        shutters: false,
    };
    let mut body = Mesh::new();
    // ---- The farmhouse --------------------------------------------------------------------------------------------
    let door_x = hs.door_x_mm - hx;
    // The ground floor's windows, the door, then the first floor's (the kit cuts them in this order).
    let floor = |f: i32| {
        dt.front_windows
            .iter()
            .filter(move |w| w.1 == f)
            .map(|&(x, f, s)| win(x, if f == 0 { g0 } else { g1 }, s == 1))
    };
    let mut fronts: Vec<Opening> = floor(0).collect();
    fronts.push(door(door_x));
    fronts.extend(floor(1));
    let front = spec(l, wall_h, "arch_plaster", fronts);
    let back = spec(
        l,
        wall_h,
        "arch_plaster",
        dt.back_windows_x_mm
            .iter()
            .map(|&x| win(x, g1, false))
            .collect(),
    );
    let end = |upper_only: bool| {
        let mut o = vec![win(0, g1, true)];
        if !upper_only {
            o.push(win(0, g0, true));
        }
        spec(d - t, wall_h, "arch_plaster", o)
    };
    body.add(wall(k, lod, &front).moved([hx, 0, hz + d / 2 - t / 2]));
    let face_z = hz + d / 2;
    if lod.0 == 0 {
        // Bare brick where the plaster has fallen off, a little proud of it.
        for &(x, y, w, h) in &c.bricks_mm {
            body.add(block(
                [hx + x, y, face_z - 10],
                [hx + x + w, y + h, face_z + 22],
                k.mat("arch_brick"),
                PLAIN,
            ));
        }
    }
    body.add(put(wall(k, lod, &back), 2, [hx, 0, hz - d / 2 + t / 2]));
    body.add(put(
        wall(k, lod, &end(false)),
        3,
        [hx - l / 2 + t / 2, 0, hz],
    ));
    body.add(put(
        wall(k, lod, &spec(d - t, wall_h, "arch_plaster", Vec::new())),
        1,
        [hx + l / 2 - t / 2, 0, hz],
    ));
    let mut roof = RoofSpec::reference(k, Covering::Tile);
    roof.len = l + dt.roof_over_mm;
    roof.span = d;
    // The missing tiles of a whole roof are a level-0 detail.
    roof.holes = if cx.bare || (cx.wear == 0 && lod.0 > 0) {
        Vec::new()
    } else {
        holes(dt, cx.wear)
    };
    if !cx.bare {
        body.add(pitched_roof(k, lod, &roof).moved([hx, wall_h, hz]));
        if cx.wear < 2 {
            body.add(
                chimney(k, lod, k.d("chimney.w"), k.d("chimney.d"), k.d("chimney.h")).moved([
                    hs.chimney_x_mm,
                    wall_h + roof.ridge() - dt.chimney_drop_mm,
                    hz,
                ]),
            );
            if lod.0 <= 1 {
                let (zs, ys) = roof.at(dt.dormer_permille);
                for x in [hs.dormers_mm.0, hs.dormers_mm.1] {
                    body.add(
                        dormer(
                            k,
                            lod,
                            k.d("dormer.w"),
                            k.d("dormer.h"),
                            k.d("dormer.depth"),
                        )
                        .moved([
                            x,
                            wall_h + ys - dt.dormer_drop_mm,
                            hz + zs,
                        ]),
                    );
                }
            }
        }
    }
    if !cx.bare && lod.0 <= 1 {
        // The tiled porch roof over the door on two timber posts.
        let (pw, pd, py0, py1) = c.porch_mm;
        let px = (hs.door_x_mm - pw / 2, hs.door_x_mm + pw / 2);
        body.add(lean_to(
            px,
            (face_z, py0),
            (face_z + pd, py1),
            dt.porch_thick_mm,
            k.mat("arch_roof_tile"),
        ));
        if lod.0 == 0 {
            let (pi, pw2, pf, pt) = dt.porch_post_mm;
            for x in [px.0 + pi, px.1 - pi] {
                body.add(block(
                    [x - pw2, 0, face_z + pd - pf],
                    [x + pw2, py1 - dt.porch_thick_mm, face_z + pd - pt],
                    k.mat("arch_timber"),
                    PLAIN,
                ));
            }
        }
    }
    // ---- The annex ---------------------------------------------------------------------------------------------
    let (ax, az) = (hx + l / 2 + an.len_mm / 2, hz - d / 2 + an.depth_mm / 2);
    let afront = spec(
        an.len_mm,
        an.wall_mm,
        "arch_brick",
        vec![
            win(dt.annex_window_x_mm, g0, true),
            door(dt.annex_door_x_mm),
        ],
    );
    let aback = spec(an.len_mm, an.wall_mm, "arch_brick", Vec::new());
    let aend = spec(
        an.depth_mm - t,
        an.wall_mm,
        "arch_brick",
        vec![win(0, g0, true)],
    );
    body.add(wall(k, lod, &afront).moved([ax, 0, az + an.depth_mm / 2 - t / 2]));
    body.add(put(
        wall(k, lod, &aback),
        2,
        [ax, 0, az - an.depth_mm / 2 + t / 2],
    ));
    body.add(put(
        wall(k, lod, &aend),
        1,
        [ax + an.len_mm / 2 - t / 2, 0, az],
    ));
    let top = an.wall_mm + an.roof_mm;
    if !cx.bare {
        body.add(block(
            [ax - an.len_mm / 2, an.wall_mm, az - an.depth_mm / 2],
            [
                ax + an.len_mm / 2 + dt.annex_over_mm,
                top,
                az + an.depth_mm / 2 + dt.annex_over_mm,
            ],
            k.mat("arch_stone"),
            PLAIN,
        ));
        if lod.0 <= 1 {
            body.add(
                sandbag_run(k, lod, an.len_mm - dt.parapet_mm.0, an.courses).moved([
                    ax,
                    top,
                    az + an.depth_mm / 2 - dt.parapet_mm.1,
                ]),
            );
        }
        if lod.0 <= 1 {
            body.add(dish(k, &p.dish, lod).moved([c.dish_at_mm.0, top, c.dish_at_mm.1]));
        }
    }
    // ---- The yard -------------------------------------------------------------------------------------------------
    let ((x0, x1), (z0, z1), apron_h) = c.apron_mm;
    body.add(block(
        [x0, 0, z0],
        [x1, apron_h, z1],
        cx.pal.mat("st_concrete"),
        PLAIN,
    ));
    if lod.0 == 0 {
        // Worn earth over the apron's front and side edges (the back runs into the house).
        let earth = cx.pal.mat("st_earth");
        body.add(dirt(
            (x0, z1),
            (x1, z1),
            (0, 1),
            c.dirt_mm,
            apron_h,
            earth,
            11,
        ));
        body.add(dirt(
            (x0, z0),
            (x0, z1),
            (-1, 0),
            c.dirt_mm,
            apron_h,
            earth,
            23,
        ));
        body.add(dirt(
            (x1, z0),
            (x1, z1),
            (1, 0),
            c.dirt_mm,
            apron_h,
            earth,
            37,
        ));
    }
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut team_cands: Vec<Mesh> = Vec::new();
    let team = cx.pal.team();
    let aw = &c.awning;
    let bay = (aw.x_mm.1 - aw.x_mm.0) / aw.bays;
    let mut awning_team: Option<Mesh> = None;
    if !cx.bare {
        let (gx, gz) = c.gantry_at_mm;
        let crane = if cx.wear >= 2 {
            Crane::Fallen
        } else {
            Crane::Whole
        };
        body.add(gantry(k, &p.gantry, lod, c.trolley_z_mm, crane).moved([gx, apron_h, gz]));
        // A heavily damaged structure keeps the tank, the generator and the draped stack at level 0 only (a jagged
        // shell costs more triangles than the whole one: its cuts and caps).
        if cx.wear < 2 || lod.0 == 0 {
            body.add(draped_stack(k, &cx.c.cloth, lod).moved([
                c.stack_at_mm.0,
                apron_h,
                c.stack_at_mm.1,
            ]));
            body.add(machine(k, &p.machine, lod, cx.pal.mat("st_olive")).moved([
                c.machine_at_mm.0,
                apron_h,
                c.machine_at_mm.1,
            ]));
            body.add(tank(k, &p.tank, lod, cx.pal.mat("st_olive")).moved([
                c.tank_at_mm.0,
                apron_h,
                c.tank_at_mm.1,
            ]));
        }
        let stub = if cx.wear >= 2 {
            let mut m = p.mast;
            m.height_mm = m.height_mm * c.mast_stub_permille / 1000;
            m
        } else {
            p.mast
        };
        body.add(mast(k, &stub, lod).moved([c.mast_at_mm.0, apron_h, c.mast_at_mm.1]));
        if lod.0 <= 1 {
            // The crates past the first two (under the awning) are a level-0 detail.
            for &(x, z) in c
                .crates_mm
                .iter()
                .take(if lod.0 == 0 { usize::MAX } else { 2 })
            {
                body.add(crate_pile(k, lod).moved([x, apron_h, z]));
            }
        }
        if lod.0 <= 1 {
            for &(x, z) in &c.sandbags_mm {
                body.add(
                    sandbag_run(k, lod, k.d("sandbag.run"), k.d("sandbag.courses"))
                        .moved([x, apron_h, z]),
                );
            }
        }
        // The awning against the annex: canvas bays on timber poles (one bay team), a table under it.
        if cx.wear < 2 && lod.0 <= 1 {
            let canvas = (k.mat("arch_canvas"), k.mat("arch_canvas_dark"));
            let n = if lod.0 == 0 { (2, 3) } else { (1, 1) };
            for i in 0..aw.bays {
                let xa = aw.x_mm.0 + i * bay;
                let corners = [
                    [xa, aw.y_mm.0, aw.z_mm.0],
                    [xa + bay, aw.y_mm.0, aw.z_mm.0],
                    [xa + bay, aw.y_mm.1, aw.z_mm.1],
                    [xa, aw.y_mm.1, aw.z_mm.1],
                ];
                let sheet = |mats| {
                    sagging_sheet(
                        corners,
                        n,
                        (
                            dt.awning_sag_mm.0,
                            if lod.0 == 0 { dt.awning_sag_mm.1 } else { 0 },
                        ),
                        dt.awning_thick_mm,
                        mats,
                    )
                };
                if i == aw.team_bay {
                    body.add(sheet(canvas));
                    awning_team =
                        Some(sheet((team, canvas.1)).moved([0, dt.awning_team_lift_mm, 0]));
                } else {
                    body.add(sheet(canvas));
                }
            }
            for i in 0..=aw.bays {
                if lod.0 >= 1 && i != 0 && i != aw.bays {
                    continue;
                }
                let x = aw.x_mm.0 + i * bay;
                let q = dt.awning_pole_mm;
                body.add(block(
                    [x - q, apron_h, aw.z_mm.1 - q],
                    [x + q, aw.y_mm.1, aw.z_mm.1 + q],
                    k.mat("arch_timber"),
                    PLAIN,
                ));
            }
            if lod.0 == 0 {
                let (tx, tz) = c.table_at_mm;
                let (tl, tb, tt, td) = dt.table_mm;
                body.add(block(
                    [tx - tl, apron_h + tb, tz - td],
                    [tx + tl, apron_h + tt, tz + td],
                    k.mat("arch_planks"),
                    PLAIN,
                ));
                let (gx, gz, gw) = dt.table_legs_mm;
                for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
                    let (lx, lz) = (tx + sx * gx, tz + sz * gz);
                    body.add(block(
                        [lx - gw, apron_h, lz - gw],
                        [lx + gw, apron_h + tb, lz + gw],
                        k.mat("arch_timber"),
                        PLAIN,
                    ));
                }
            }
        }
        let floods = if cx.wear >= 2 { 1 } else { c.floods_mm.len() };
        for (i, &(x, z)) in c.floods_mm.iter().enumerate().take(floods) {
            body.add(floodlight_pole(k, lod, k.d("flood.h")).moved([x, apron_h, z]));
            anchors.push((
                format!("light_flood_{i}"),
                [x, apron_h + k.d("flood.h") + 200, z],
            ));
        }
        anchors.push((
            "light_gantry".into(),
            [
                gx,
                apron_h + p.gantry.height_mm - dt.gantry_light_mm,
                gz + c.trolley_z_mm,
            ],
        ));
        let (sn, sd, sz, sl) = dt.steam_mm;
        anchors.push((
            "fx_steam_0".into(),
            [
                c.machine_at_mm.0 - p.machine.size_mm.0 * sn / sd,
                apron_h + p.machine.skid_mm + p.machine.size_mm.1 + p.machine.pipe_mm.0 + sl,
                c.machine_at_mm.1 - p.machine.size_mm.2 / sz,
            ],
        ));
    }
    // Team, muted and small (switched on in this order until the record's aim): the banner on the front wall, the
    // roof tarps (front slope, then back), the awning's team bay, then thin worn edge lines on the apron (so a
    // building under construction has a little too).
    if !cx.bare {
        team_cands.push(banner(k, dt, lod, c.banner_mm, face_z, team));
        let slopes = c
            .tarps_x_mm
            .iter()
            .map(|&x| (x, 1))
            .chain(c.back_tarps_x_mm.iter().map(|&x| (x, -1)));
        for (x, side) in slopes {
            team_cands.push(
                slope_panel(
                    &roof,
                    wall_h,
                    hs.at_mm,
                    (x - hx, c.tarp_mm, side),
                    c.tarp_slope_permille,
                    c.tarp_lift_mm,
                    team,
                )
                .moved([hx, 0, 0]),
            );
        }
        team_cands.extend(awning_team);
    }
    team_cands.extend(
        c.stripes_mm
            .iter()
            .map(|&r| stripe(r, apron_h, dt.stripe_lift_mm, team)),
    );
    let (dl_y, dl_out) = dt.door_light_mm;
    anchors.push((
        "light_door".into(),
        [hs.door_x_mm, dl_y, hz + d / 2 + dl_out],
    ));
    anchors.push((
        "fx_chimney_0".into(),
        [hs.chimney_x_mm, wall_h + roof.ridge() + dt.smoke_mm, hz],
    ));
    let mut scars: Vec<(P, i32)> = roof
        .holes
        .iter()
        .map(|h| scar(&roof, h, k.d("roof.rows"), wall_h, hs.at_mm))
        .collect();
    if cx.wear >= 2 {
        // Fire came out of the openings: soot round the ground-floor windows and the door of the front.
        let (wh, ww) = (k.d("window.h"), k.d("window.w"));
        let (dn, dd) = dt.soot_door;
        let spots = dt
            .soot_windows_x_mm
            .iter()
            .map(|&x| (x, g0 + wh / 2))
            .chain([(door_x, k.d("door.h") * dn / dd)]);
        for (x, y) in spots {
            scars.push(([hx + x, y, face_z], ww));
        }
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: team_cands,
        anchors,
        scars,
        hearts: vec![[hx, 0, hz], [ax, 0, az]],
        roof_level: Some(hs.roof_level_mm),
        volumes: vec![
            (
                [hx - l / 2, 0, hz - d / 2],
                [hx + l / 2, wall_h, hz + d / 2],
            ),
            (
                [ax - an.len_mm / 2, 0, az - an.depth_mm / 2],
                [ax + an.len_mm / 2, an.wall_mm, az + an.depth_mm / 2],
            ),
        ],
        ground: apron_h,
        standing: Mesh::new(),
        rubble: Vec::new(),
        frames: vec![Frame {
            vol: 0,
            axis: 0,
            eave: wall_h,
            ridge: wall_h + roof.ridge(),
            floor: 0,
            wall: t,
            vault: false,
            loft: true,
        }],
        mount: None,
    }
}
