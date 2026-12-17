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
use super::{Built, Ctx, Faction, Structure};

/// The construction center on its record.
pub const CONSTRUCTION_CENTER: Structure = Structure {
    faction: Faction::Meridian,
    record: "construction_center",
    build,
};

/// The roof holes of each wear (along x from the house's middle), none at 0.
fn holes(wear: u8) -> Vec<Hole> {
    let h = |side, x0, x1, r0, r1| Hole {
        side,
        x0,
        x1,
        r0,
        r1,
    };
    match wear {
        // A few missing tiles on a whole roof (rafters show), away from the tarps and dormers.
        0 => vec![h(1, 1300, 1800, 2, 4), h(-1, 2200, 2700, 5, 7)],
        1 => vec![h(1, 1500, 3100, 0, 4), h(-1, -3600, -2200, 3, 7)],
        _ => vec![
            h(1, -4600, -1500, 0, 9),
            h(1, 800, 4400, 2, 8),
            h(-1, -4600, 4600, 0, 9),
        ],
    }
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
    lod: crate::kit::Lod,
    (x, w, top, drop): (i32, i32, i32, i32),
    z: i32,
    team: crate::kit::Mat,
) -> Mesh {
    let mut m = Mesh::new();
    let (mid, hem) = (top - drop / 2, top - drop);
    for (y0, y1, o0, o1) in [(top, mid, 50, 90), (mid, hem, 90, 170)] {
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
        m.add(block(
            [x - 120, top - 30, z],
            [x + w + 120, top + 30, z + 80],
            k.mat("arch_timber"),
            PLAIN,
        ));
    }
    m
}

/// A lean-to slab of `mat` from the wall edge (`y0` at `z0`) to the front edge (`y1` at `z1`), `x0..x1`, `thick` deep.
fn lean_to(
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

/// A worn earth edge over the apron border `a -> b` (along x or z): flat quads from `inward` mm onto the apron down
/// to the ground `outward` mm past it, every run a little different (hashed), gaps between.
fn dirt(
    a: (i32, i32),
    b: (i32, i32),
    out: (i32, i32),
    (inward, outward): (i32, i32),
    y: i32,
    mat: crate::kit::Mat,
    seed: u32,
) -> Mesh {
    let mut m = Mesh::new();
    let len = (b.0 - a.0).abs() + (b.1 - a.1).abs();
    let (dx, dz) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    let mut at = 0;
    let mut i = 0u32;
    while at < len {
        let h = crate::stages::hash(seed.wrapping_add(i)) as i32;
        let run = (1400 + h * 2).min(len - at);
        let (i0, o0) = (
            inward * (500 + h / 2) / 1000,
            outward * (600 + h * 2 / 5) / 1000,
        );
        let p = |t: i32, d: i32, yy: i32| [a.0 + dx * t + out.0 * d, yy, a.1 + dz * t + out.1 * d];
        // Flat on the apron to just past its edge, then down to the ground.
        let (i1, o1) = (i0 * 7 / 10, o0 * 8 / 10);
        m.face(
            &[
                p(at, -i0, y + 8),
                p(at + run, -i1, y + 8),
                p(at + run, 60, y + 8),
                p(at, 60, y + 8),
            ],
            mat,
            [0, 1, 0],
        );
        m.face(
            &[
                p(at, 60, y + 8),
                p(at + run, 60, y + 8),
                p(at + run, o1, 6),
                p(at, o0, 6),
            ],
            mat,
            [0, 1, 0],
        );
        at += run + 60 + h / 8;
        i += 1;
    }
    m
}

/// A flat team stripe on the apron.
fn stripe(r: (i32, i32, i32, i32), y: i32, team: crate::kit::Mat) -> Mesh {
    let y = y + 18;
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
    let (hs, an) = (&c.house, &c.annex);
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
    let (g0, g1) = (k.d("window.sill"), k.d("window.sill") + 1900);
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
    let front = spec(
        l,
        wall_h,
        "arch_plaster",
        vec![
            win(-3300, g0, true),
            win(-1500, g0, false),
            win(3500, g0, true),
            door(door_x),
            win(-3300, g1, true),
            win(100, g1, false),
            win(3500, g1, true),
        ],
    );
    let back = spec(
        l,
        wall_h,
        "arch_plaster",
        vec![win(-2500, g1, false), win(2500, g1, false)],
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
    roof.len = l + 400;
    roof.span = d;
    // The missing tiles of a whole roof are a level-0 detail.
    roof.holes = if cx.bare || (cx.wear == 0 && lod.0 > 0) {
        Vec::new()
    } else {
        holes(cx.wear)
    };
    if !cx.bare {
        body.add(pitched_roof(k, lod, &roof).moved([hx, wall_h, hz]));
        if cx.wear < 2 {
            body.add(
                chimney(k, lod, k.d("chimney.w"), k.d("chimney.d"), k.d("chimney.h")).moved([
                    hs.chimney_x_mm,
                    wall_h + roof.ridge() - 500,
                    hz,
                ]),
            );
            if lod.0 <= 1 {
                let (zs, ys) = roof.at(560);
                for x in [hs.dormers_mm.0, hs.dormers_mm.1] {
                    body.add(
                        dormer(
                            k,
                            lod,
                            k.d("dormer.w"),
                            k.d("dormer.h"),
                            k.d("dormer.depth"),
                        )
                        .moved([x, wall_h + ys - 120, hz + zs]),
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
            90,
            k.mat("arch_roof_tile"),
        ));
        if lod.0 == 0 {
            for x in [px.0 + 80, px.1 - 80] {
                body.add(block(
                    [x - 60, 0, face_z + pd - 180],
                    [x + 60, py1 - 90, face_z + pd - 60],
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
        vec![win(-900, g0, true), door(900)],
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
            [ax + an.len_mm / 2 + 150, top, az + an.depth_mm / 2 + 150],
            k.mat("arch_stone"),
            PLAIN,
        ));
        if lod.0 <= 1 {
            body.add(sandbag_run(k, lod, an.len_mm - 1000, an.courses).moved([
                ax,
                top,
                az + an.depth_mm / 2 - 100,
            ]));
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
                    sagging_sheet(corners, n, (90, if lod.0 == 0 { 50 } else { 0 }), 14, mats)
                };
                if i == aw.team_bay {
                    body.add(sheet(canvas));
                    awning_team = Some(sheet((team, canvas.1)).moved([0, 12, 0]));
                } else {
                    body.add(sheet(canvas));
                }
            }
            for i in 0..=aw.bays {
                if lod.0 >= 1 && i != 0 && i != aw.bays {
                    continue;
                }
                let x = aw.x_mm.0 + i * bay;
                body.add(block(
                    [x - 50, apron_h, aw.z_mm.1 - 50],
                    [x + 50, aw.y_mm.1, aw.z_mm.1 + 50],
                    k.mat("arch_timber"),
                    PLAIN,
                ));
            }
            if lod.0 == 0 {
                let (tx, tz) = c.table_at_mm;
                body.add(block(
                    [tx - 700, apron_h + 720, tz - 400],
                    [tx + 700, apron_h + 780, tz + 400],
                    k.mat("arch_planks"),
                    PLAIN,
                ));
                for (sx, sz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
                    let (lx, lz) = (tx + sx * 620, tz + sz * 330);
                    body.add(block(
                        [lx - 40, apron_h, lz - 40],
                        [lx + 40, apron_h + 720, lz + 40],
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
            [gx, apron_h + p.gantry.height_mm - 400, gz + c.trolley_z_mm],
        ));
        anchors.push((
            "fx_steam_0".into(),
            [
                c.machine_at_mm.0 - p.machine.size_mm.0 * 3 / 10,
                apron_h + p.machine.skid_mm + p.machine.size_mm.1 + p.machine.pipe_mm.0 + 200,
                c.machine_at_mm.1 - p.machine.size_mm.2 / 6,
            ],
        ));
    }
    // Team, muted and small (switched on in this order until the record's aim): the banner on the front wall, the
    // roof tarps (front slope, then back), the awning's team bay, then thin worn edge lines on the apron (so a
    // building under construction has a little too).
    if !cx.bare {
        team_cands.push(banner(k, lod, c.banner_mm, face_z, team));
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
    team_cands.extend(c.stripes_mm.iter().map(|&r| stripe(r, apron_h, team)));
    anchors.push(("light_door".into(), [hs.door_x_mm, 2500, hz + d / 2 + 300]));
    anchors.push((
        "fx_smoke_0".into(),
        [hs.chimney_x_mm, wall_h + roof.ridge() + 1500, hz],
    ));
    let mut scars: Vec<(P, i32)> = roof
        .holes
        .iter()
        .map(|h| scar(&roof, h, k.d("roof.rows"), wall_h, hs.at_mm))
        .collect();
    if cx.wear >= 2 {
        // Fire came out of the openings: soot round the ground-floor windows and the door of the front.
        let (wh, ww) = (k.d("window.h"), k.d("window.w"));
        for (x, y) in [
            (-3300, g0 + wh / 2),
            (-1500, g0 + wh / 2),
            (3500, g0 + wh / 2),
            (door_x, k.d("door.h") * 2 / 3),
        ] {
            scars.push(([hx + x, y, face_z], ww));
        }
    }
    Built {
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
    }
}
