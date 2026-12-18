//! The Meridian barracks (WP11.12l-3). Hybrid mapping (decision 17-12-2026): the body of the realistic barracks
//! concept (two plank huts under corrugated roofs on stone sills, offset along z, a tarp slung between them, plank steps,
//! stove pipes, duckboards, firewood, a telegraph pole with wires) with the role core of the faction sheet on top (a
//! sandbag MG nest, a roof antenna with a small dish, a flag, a floodlight). Every position and size is `barracks` and
//! `yard` of `assets/design/structures_v6.ron`; this file only puts the pieces together.
//!
//! Wear: 1 opens holes in both roofs (rafters show), tears one bay off the tarp; 2 opens the roofs wide, takes the tarp,
//! the antenna and the first hut's stove pipe, tilts the telegraph pole and drops its wires. The harness then breaks the
//! huts off jagged (their `volumes`); the nest and the yard are not cut. Bare (the scaffolding): the sills and plank
//! walls (cut at 60 % of the roof level by the harness) and the stud frames and rafters standing full height
//! (`Built::standing`).

use crate::kit::{Lod, Mat, Mesh, P, PLAIN};
use crate::v6::kit::arch_config::ArchConfig;
use crate::v6::kit::architecture::{
    Covering, Hole, Opening, OpeningKind, RoofSpec, WallSpec, pitched_roof, wall,
};
use crate::v6::kit::props::{
    barrel_pile, crate_pile, floodlight_pole, sagging_sheet, telegraph_pole,
};
use crate::v6::props::geo::{block, tri, tube, turned};

use super::config::Barracks;
use super::construction_center::lean_to;
use super::pieces::dish;
use super::yard::{duckboard, flag_pole, flat, log_stack, sandbag_ring, wire};
use super::{Built, Ctx, Faction, Structure};

/// The barracks on its record.
pub const BARRACKS: Structure = Structure {
    faction: Faction::Meridian,
    record: "barracks",
    build,
};

/// The roof of hut `hi` (ridge along z) as a kit roof spec, with the holes of `wear`.
pub fn roof_of(
    k: &ArchConfig,
    c: &Barracks,
    hi: usize,
    wear: u8,
    lod: Lod,
    bare: bool,
) -> RoofSpec {
    let (x0, x1, z0, z1) = c.huts_mm[hi];
    let mut roof = RoofSpec::reference(k, Covering::Corrugated);
    roof.len = z1 - z0 + 2 * c.gable_mm;
    roof.span = x1 - x0;
    roof.pitch = c.pitch;
    roof.eave = c.overhang_mm;
    roof.gables = false;
    let list = match wear {
        0 => &c.holes_0,
        1 => &c.holes_1,
        _ => &c.holes_2,
    };
    roof.holes = if bare || (wear == 0 && lod.0 > 0) {
        Vec::new()
    } else {
        list.iter()
            .filter(|h| h.0 == hi)
            .map(|&(_, side, a, b, r0, r1)| Hole {
                side,
                x0: a,
                x1: b,
                r0,
                r1,
            })
            .collect()
    };
    roof
}

/// A flat team quad on hut `hi`'s roof slope `side` (1: towards `+x` once turned), from `x` along the ridge (local),
/// `w` wide, between `t0` and `t1` per mille from the ridge, `lift` over the slope.
fn roof_tarp(
    roof: &RoofSpec,
    (x, w, side): (i32, i32, i32),
    (t0, t1): (i32, i32),
    lift: i32,
    team: Mat,
) -> Mesh {
    let (z0, y0) = roof.at(t0);
    let (z1, y1) = roof.at(t1);
    let (ny, nz) = (
        i64::from(roof.half()),
        i64::from(roof.ridge() - roof.eave_y()),
    );
    let p = |xx: i32, z: i32, yy: i32| [xx, yy + lift, side * z];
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

/// The stud frame of a plank wall going up: posts every `pitch` along `len` (x, centred), `h` high, a top plate.
fn studs(len: i32, h: i32, pitch: i32, timber: Mat) -> Mesh {
    let mut m = Mesh::new();
    let n = (len / pitch).max(1);
    for i in 0..=n {
        let x = -len / 2 + len * i / n;
        m.add(block([x - 45, 0, -45], [x + 45, h, 45], timber, PLAIN));
    }
    m.add(block(
        [-len / 2, h - 90, -50],
        [len / 2, h, 50],
        timber,
        PLAIN,
    ));
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let (c, y) = (&cx.c.barracks, &cx.c.yard);
    let pal = cx.pal;
    let team = pal.team();
    let (timber, corr, dark, stone) = (
        k.mat("arch_timber"),
        k.mat("arch_corrugated"),
        k.mat("arch_dark"),
        k.mat("arch_stone"),
    );
    let old = k.mat("arch_planks_old");
    let fit = !cx.bare;
    let t = c.wall_mm;
    let mut body = Mesh::new();
    let mut standing = Mesh::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut volumes = Vec::new();
    let mut hearts = Vec::new();
    let mut roof_cands: Vec<Mesh> = Vec::new();
    let mut board_cands: Vec<Mesh> = Vec::new();
    let top = c.sill_mm + c.eave_mm;
    for (hi, &(x0, x1, z0, z1)) in c.huts_mm.iter().enumerate() {
        let finish: &'static str = if c.planks[hi] == "arch_planks_old" {
            "arch_planks_old"
        } else {
            "arch_planks"
        };
        let planks = k.mat(finish);
        let (xm, zm) = ((x0 + x1) / 2, (z0 + z1) / 2);
        let (w, l) = (x1 - x0, z1 - z0);
        volumes.push(([x0, 0, z0], [x1, top, z1]));
        hearts.push([xm, 0, zm]);
        body.add(block([x0, 0, z0], [x1, c.sill_mm, z1], stone, PLAIN));
        // ---- Walls on the sill: the front gable with its door, the back gable, the sides with windows.
        let spec = |len: i32, openings: Vec<Opening>| WallSpec {
            len,
            h: c.eave_mm,
            thick: t,
            finish,
            openings,
        };
        let door = Opening {
            kind: OpeningKind::Door,
            x: 0,
            w: c.door_mm.0,
            y: 0,
            h: c.door_mm.1,
            shutters: false,
        };
        let windows: Vec<Opening> = c
            .windows_z_mm
            .iter()
            .map(|&z| Opening {
                kind: OpeningKind::Window,
                x: z,
                w: c.window_mm.0,
                y: c.window_sill_mm,
                h: c.window_mm.1,
                shutters: false,
            })
            .collect();
        let lift = [0, c.sill_mm, 0];
        body.add(
            wall(k, lod, &spec(w, vec![door]))
                .moved([xm, 0, z1 - t / 2])
                .moved(lift),
        );
        body.add(
            wall(k, lod, &spec(w, Vec::new()))
                .turned_y(2)
                .moved([xm, 0, z0 + t / 2])
                .moved(lift),
        );
        for (q, x) in [(3u8, x0 + t / 2), (1, x1 - t / 2)] {
            body.add(
                wall(k, lod, &spec(l - 2 * t, windows.clone()))
                    .turned_y(q)
                    .moved([x, 0, zm])
                    .moved(lift),
            );
        }
        let roof = roof_of(k, c, hi, cx.wear, lod, cx.bare);
        let ridge = roof.ridge();
        if cx.bare {
            // The stud frames along the sides and the bare rafters, standing full height (not cut).
            let pitch = match lod.0 {
                0 => 600,
                1 => 1200,
                _ => l,
            };
            for (q, x) in [(3u8, x0 + t / 2), (1, x1 - t / 2)] {
                standing.add(
                    studs(l - 2 * t, c.eave_mm, pitch, timber)
                        .turned_y(q)
                        .moved([x, c.sill_mm, zm]),
                );
            }
            if lod.0 <= 1 {
                let n = (l / (pitch * 2)).max(1);
                for i in 0..=n {
                    let z = z0 + l * i / n;
                    for s in [-1, 1] {
                        standing.add(tube(
                            [xm + s * (w / 2 + c.overhang_mm), top + roof.eave_y(), z],
                            [xm, top + ridge, z],
                            50,
                            50,
                            4,
                            timber,
                            PLAIN,
                        ));
                    }
                }
            }
        } else {
            body.add(pitched_roof(k, lod, &roof).turned_y(1).moved([xm, top, zm]));
            // Plank gables under the roof at both ends.
            for (z, o) in [(z1, 1i64), (z0, -1)] {
                let zf = z - (o as i32) * t / 2;
                let g = [[x0, top, zf], [x1, top, zf], [xm, top + ridge, zf]];
                tri(&mut body, g[0], g[1], g[2], planks, PLAIN, [0, 0, o]);
                tri(&mut body, g[0], g[2], g[1], planks, PLAIN, [0, 0, -o]);
            }
            for h in &roof.holes {
                // Local ridge x maps to z' = -x after the quarter turn; side 1 to +x.
                scars.push((
                    [xm + h.side * w / 4, top + ridge / 2, zm - (h.x0 + h.x1) / 2],
                    ((h.x1 - h.x0) / 2).max(w / 4),
                ));
            }
            // The porch over the door on two posts, the plank steps.
            let (pw, pd, py0, py1) = c.porch_mm;
            let face = z1;
            // A broken hut seen from mid range has lost its porch (the break costs the triangles).
            if lod.0 == 0 || (lod.0 == 1 && cx.wear < 2) {
                body.add(lean_to(
                    (xm - pw / 2, xm + pw / 2),
                    (face, py0),
                    (face + pd, py1),
                    80,
                    corr,
                ));
                if lod.0 == 0 {
                    for x in [xm - pw / 2 + 80, xm + pw / 2 - 80] {
                        body.add(block(
                            [x - 50, 0, face + pd - 150],
                            [x + 50, py1 - 80, face + pd - 50],
                            timber,
                            PLAIN,
                        ));
                    }
                }
            }
            let (n, tread, rise, sw) = c.steps_mm;
            for i in (0..n).filter(|_| lod.0 == 0 || cx.wear < 2) {
                let h = c.sill_mm * (n - i) / (n + 1) + rise / 3;
                body.add(block(
                    [xm - sw / 2, 0, face + i * tread],
                    [xm + sw / 2, h.min(c.sill_mm), face + (i + 1) * tread],
                    old,
                    PLAIN,
                ));
            }
            // The stove pipe.
            let (sx, sz) = c.stoves_mm[hi];
            if !(cx.wear >= 2 && hi == 0) {
                let (r, above) = c.stove_mm;
                body.add(tube(
                    [xm + sx, top, zm + sz],
                    [xm + sx, top + ridge + above, zm + sz],
                    r,
                    r,
                    if lod.0 == 0 { 8 } else { 4 },
                    dark,
                    PLAIN,
                ));
                anchors.push((
                    format!("fx_smoke_{hi}"),
                    [xm + sx, top + ridge + above + 300, zm + sz],
                ));
            }
            anchors.push((
                format!("light_door_{hi}"),
                [xm, c.sill_mm + c.door_mm.1 + 300, face + 300],
            ));
            // Team: roof tarps on this hut's slopes, a board over the door.
            for &(th, side, x, a, b) in &c.roof_tarps {
                if th == hi {
                    roof_cands.push(
                        roof_tarp(&roof, (x, c.roof_tarp_mm, side), (a, b), 60, team)
                            .turned_y(1)
                            .moved([xm, top, zm]),
                    );
                }
            }
            let (bw, bh) = c.board_mm;
            let by = c.sill_mm + c.door_mm.1 + 80;
            let mut board = Mesh::new();
            board.face(
                &[
                    [xm - bw / 2, by, face + 15],
                    [xm + bw / 2, by, face + 15],
                    [xm + bw / 2, by + bh, face + 15],
                    [xm - bw / 2, by + bh, face + 15],
                ],
                team,
                [0, 0, 1],
            );
            board_cands.push(board);
        }
    }
    // ---- Between and round the huts.
    let mut tarp_cands: Vec<Mesh> = Vec::new();
    if fit && cx.wear < 2 && lod.0 <= 1 {
        let (tx0, tx1) = c.tarp_x_mm;
        let (tz0, tz1) = c.tarp_z_mm;
        let canvas = (k.mat("arch_canvas"), k.mat("arch_canvas_dark"));
        let grid = if lod.0 == 0 { (2, 4) } else { (1, 1) };
        for i in 0..c.tarp_bays {
            // The damaged state has lost its last bay.
            if cx.wear >= 1 && i == c.tarp_bays - 1 {
                continue;
            }
            let (za, zb) = (
                tz0 + (tz1 - tz0) * i / c.tarp_bays,
                tz0 + (tz1 - tz0) * (i + 1) / c.tarp_bays,
            );
            let corners = [
                [tx0, c.tarp_y_mm, za],
                [tx1, c.tarp_y_mm, za],
                [tx1, c.tarp_y_mm, zb],
                [tx0, c.tarp_y_mm, zb],
            ];
            let sheet = |m| {
                sagging_sheet(
                    corners,
                    grid,
                    (y.flag.fold_mm * 4, if lod.0 == 0 { 40 } else { 0 }),
                    14,
                    m,
                )
            };
            body.add(sheet(canvas));
            if c.tarp_team_bays.contains(&i) {
                tarp_cands.push(sheet((team, canvas.1)).moved([0, 12, 0]));
            }
        }
    }
    if fit {
        if lod.0 == 0 {
            for &(x, z, len, q) in &c.ducks_mm {
                body.add(
                    duckboard(&y.duck, lod, len, old)
                        .turned_y(q)
                        .moved([x, 0, z]),
                );
            }
            let earth = pal.mat("st_earth");
            for &(x, z, rx, rz) in &c.mud_mm {
                body.add(flat((x - rx, z - rz, x + rx, z + rz), 6, earth, 780));
            }
            let (lx, lz, ll, ln) = c.logs_mm;
            body.add(log_stack(lod, ll, ln, k.mat("arch_timber")).moved([lx, 0, lz]));
        }
        // A broken camp seen from mid range keeps its ring and huts; the loose runs and piles go (the jagged huts cost
        // the triangles), and from far the loose runs go in every state.
        let loose = lod.0 == 0 || (lod.0 == 1 && cx.wear < 2);
        // The MG nest: a sandbag ring with a gun, a team cloth over its back.
        let (nx, nz, nr, gap) = c.nest_mm;
        // Broken and seen from mid range, the ring takes its far form (fewer runs).
        let ring_lod = if loose { lod } else { Lod(2) };
        body.add(sandbag_ring(k, &y.ring, ring_lod, nr, gap).moved([nx, 0, nz]));
        let ring_h = k.d("sandbag.h") * y.ring.courses;
        if lod.0 == 0 || (lod.0 == 1 && cx.wear < 2) {
            body.add(block(
                [nx - 80, 0, nz - 80],
                [nx + 80, ring_h - 100, nz + 80],
                k.mat("arch_steel"),
                PLAIN,
            ));
            body.add(tube(
                [nx, ring_h, nz],
                [nx, ring_h, nz + nr],
                30,
                30,
                4,
                k.mat("arch_steel"),
                PLAIN,
            ));
        }
        let (cw, cd) = c.nest_cloth_mm;
        let ch = ring_h + 40;
        let nest_cloth = sagging_sheet(
            [
                [nx - cw / 2, ch, nz - nr - cd / 3],
                [nx + cw / 2, ch, nz - nr - cd / 3],
                [nx + cw / 2, ch, nz - nr + cd * 2 / 3],
                [nx - cw / 2, ch, nz - nr + cd * 2 / 3],
            ],
            (2, 2),
            (60, 30),
            14,
            (team, k.mat("arch_canvas_dark")),
        );
        for &(x, z, len, q) in c.sandbags_mm.iter().filter(|_| loose) {
            body.add(
                crate::v6::kit::props::sandbag_run(k, lod, len, k.d("sandbag.courses"))
                    .turned_y(q)
                    .moved([x, 0, z]),
            );
        }
        // The roof antenna on the second hut: a whip and a small dish.
        if cx.wear < 2 && lod.0 <= 1 {
            let (axx, az) = c.antenna_mm;
            let roof = roof_of(k, c, 1, 0, lod, false);
            let base = top + roof.ridge() * 4 / 10;
            body.add(tube(
                [axx, base, az],
                [axx, base + c.whip_mm, az],
                25,
                12,
                4,
                k.mat("arch_steel"),
                PLAIN,
            ));
            let mut d = cx.c.pieces.dish;
            d.depth_mm = d.depth_mm * c.dish_mm / d.radius_mm.max(1);
            d.arm_mm = c.dish_mm;
            d.radius_mm = c.dish_mm;
            body.add(dish(k, &d, lod).moved([axx, base, az + 200]));
        }
        // The telegraph pole and its wires to the second hut's back gable and away.
        let (px, pz, ph) = c.pole_mm;
        let pole = telegraph_pole(k, lod, ph).turned_y(1);
        let pole = if cx.wear >= 2 {
            turned(pole, [0, 0, 0], 8, c.pole_tilt)
        } else {
            pole
        };
        if loose || cx.wear < 2 {
            body.add(pole.moved([px, 0, pz]));
        }
        if cx.wear < 2 {
            for &(wx, wy, wz) in &c.wires_mm {
                body.add(wire(
                    &y.wire,
                    lod,
                    [px, ph - 300, pz],
                    [wx, wy, wz],
                    k.mat("arch_wire"),
                ));
            }
        }
        if loose {
            for &(x, z) in &c.crates_mm {
                body.add(crate_pile(k, lod).moved([x, 0, z]));
            }
            for &(x, z) in &c.barrels_mm {
                body.add(barrel_pile(k, lod).moved([x, 0, z]));
            }
        }
        let floods = if cx.wear >= 2 { 0 } else { c.floods_mm.len() };
        for (i, &(x, z)) in c.floods_mm.iter().enumerate().take(floods) {
            body.add(floodlight_pole(k, lod, k.d("flood.h")).moved([x, 0, z]));
            anchors.push((format!("light_flood_{i}"), [x, k.d("flood.h") + 200, z]));
        }
        // Team order: the flag, the roof tarps, the tarp's team bays, the nest cloth, the door boards.
        let (fx, fz) = c.flag_mm;
        let (pole, cloth) = flag_pole(&y.flag, lod, cx.wear >= 2, (timber, team));
        body.add(pole.moved([fx, 0, fz]));
        let mut cands = vec![cloth.moved([fx, 0, fz])];
        cands.extend(roof_cands);
        cands.extend(tarp_cands);
        cands.push(nest_cloth);
        cands.extend(board_cands);
        return Built {
            body,
            team: cands,
            anchors,
            scars,
            hearts,
            roof_level: Some(c.roof_level_mm),
            volumes,
            ground: 0,
            standing,
            rubble: vec![old, k.mat("arch_planks"), corr],
        };
    }
    // The scaffolding: the flag stands already (the site is claimed), nothing else of the yard.
    let (fx, fz) = c.flag_mm;
    let (pole, cloth) = flag_pole(&y.flag, lod, false, (timber, team));
    body.add(pole.moved([fx, 0, fz]));
    Built {
        body,
        team: vec![cloth.moved([fx, 0, fz])],
        anchors,
        scars,
        hearts,
        roof_level: Some(c.roof_level_mm),
        volumes,
        ground: 0,
        standing,
        rubble: vec![old, k.mat("arch_planks"), corr],
    }
}
