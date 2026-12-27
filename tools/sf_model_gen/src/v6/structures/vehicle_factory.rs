//! The Meridian vehicle factory (WP11.12l-3). Hybrid mapping (decision 17-12-2026): the body and materials of the
//! realistic workshop barn (brick walls, rusty corrugated sheet, timber and steel), the silhouette of the faction sheet
//! (two parallel halls under corrugated **barrel vaults**, roller doors with hoist beams, twin brick stacks, upright tanks
//! with pipes, a lying tank, a generator, floodlights). Every position and size is `vehicle_factory` and `yard` of
//! `assets/design/structures_v6.ron`; this file only puts the pieces together.
//!
//! Wear: 1 opens holes in the vaults (ribs show), hangs one roller door skewed and takes the top off a stack; 2 opens
//! the vaults wide, drops sheets into hall A, breaks a stack (its top across the yard behind), tilts one upright tank and
//! holes the other, and takes a floodlight. The harness then breaks the halls off jagged (their `volumes`), never the
//! yard. Bare (the scaffolding): the walls, the apron and the steel portal frames of the vaults standing full height
//! (`Built::standing`, not cut), the stacks at 40 %.

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::architecture::{Opening, OpeningKind, WallSpec, wall};
use crate::v6::kit::props::{barrel_pile, crate_pile, floodlight_pole, sagging_sheet};
use crate::v6::props::geo::{block, tri, turned};

use super::pieces::{machine, tank};
use super::yard::{
    StackForm, arc_y, dirt, flag_pole, flat, gable_backs, hoist_beam, pipe_run, roller_door, stack,
    stain, upright_tank, vault_ribs, vault_roof,
};
use super::{Built, Ctx, Faction, Frame, Structure};

/// The vehicle factory on its record.
pub const VEHICLE_FACTORY: Structure = Structure {
    faction: Faction::Meridian,
    record: "vehicle_factory",
    build,
};

/// A wall `len` long along x (front `+z`), `h` high, in `finish`, with a gap `gap_w` x `gap_h` at `gap_x` (the roller
/// door): the kit's wall on both sides and over it.
fn gable_wall(
    k: &crate::v6::kit::arch_config::ArchConfig,
    lod: crate::kit::Lod,
    (len, h, thick): (i32, i32, i32),
    (gap_x, gap_w, gap_h): (i32, i32, i32),
) -> Mesh {
    let mut m = Mesh::new();
    let spec = |l: i32, hh: i32| WallSpec {
        len: l,
        h: hh,
        thick,
        finish: "arch_brick",
        openings: Vec::new(),
    };
    // Seen from far (level 2) the door is a few pixels: the gable is one block, as the kit's far wall.
    if gap_w <= 0 || lod.0 >= 2 {
        return wall(k, lod, &spec(len, h));
    }
    let (a, b) = (gap_x - gap_w / 2, gap_x + gap_w / 2);
    let left = a + len / 2;
    let right = len / 2 - b;
    if left > 0 {
        m.add(wall(k, lod, &spec(left, h)).moved([-len / 2 + left / 2, 0, 0]));
    }
    if right > 0 {
        m.add(wall(k, lod, &spec(right, h)).moved([b + right / 2, 0, 0]));
    }
    m.add(wall(k, lod, &spec(gap_w, h - gap_h)).moved([gap_x, gap_h, 0]));
    m
}

/// A strip on a vault's top surface between the arc fractions `u0..u1` (per mille of the span `x0..x1`) and
/// `z0..z1`, `lift` over it: the worn band along the front edge or a tarp patched over the sheets (a team candidate
/// each). It follows the finest vault's polyline (`segs` = level 0's pieces, a break at every vertex inside it) at every
/// level: a coarser vault lies under that polyline, so the strip stays on the sheets, and the strip is the same at
/// every level, so the coarser levels' team triangles take the level-0 team charts (measured: following the coarser
/// vault instead, the checker saw 2.5 % team top-down at level 1, under its 5 %).
pub fn vault_strip(
    (x0, x1): (i32, i32),
    (u0, u1): (i32, i32),
    (z0, z1): (i32, i32),
    (y, rise, lift): (i32, i32, i32),
    segs: i32,
    team: Mat,
) -> Mesh {
    let mut m = Mesh::new();
    let mid = (x0 + x1) / 2;
    let segs = segs.max(1);
    // The vault polyline's height at `u`: linear between its vertices.
    let on_vault = |u: i32| {
        let k = (u * segs / 1000).min(segs - 1);
        let (ua, ub) = (k * 1000 / segs, (k + 1) * 1000 / segs);
        let (ya, yb) = (arc_y(rise, ua), arc_y(rise, ub));
        ya + (yb - ya) * (u - ua) / (ub - ua).max(1)
    };
    let pt = |u: i32, z: i32| [x0 + (x1 - x0) * u / 1000, y + on_vault(u) + lift, z];
    let mut us = vec![u0];
    us.extend(
        (1..segs)
            .map(|k| k * 1000 / segs)
            .filter(|&u| u > u0 && u < u1),
    );
    us.push(u1);
    for w in us.windows(2) {
        let (ua, ub) = (w[0], w[1]);
        let out = [
            i64::from(pt((ua + ub) / 2, z0)[0] - mid),
            i64::from(rise) * 4,
            0,
        ];
        let (a, b, c, d) = (pt(ua, z0), pt(ub, z0), pt(ub, z1), pt(ua, z1));
        tri(&mut m, a, b, c, team, PLAIN, out);
        tri(&mut m, a, c, d, team, PLAIN, out);
    }
    m
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let (k, lod) = (cx.k, cx.lod);
    let (c, y) = (&cx.c.vehicle_factory, &cx.c.yard);
    let pal = cx.pal;
    let team = pal.team();
    let (brick, steel, dark) = (k.mat("arch_brick"), k.mat("arch_steel"), k.mat("arch_dark"));
    let (corr, plaster) = (k.mat("arch_corrugated"), k.mat("arch_plaster_dark"));
    let (olive, olive_dark) = (pal.mat("st_olive"), pal.mat("st_olive_dark"));
    let d = &c.detail;
    let (z0, z1) = c.hall_z_mm;
    let t = c.wall_mm;
    let len = z1 - z0;
    let zmid = (z0 + z1) / 2;
    let ((ax0, ax1), (az0, az1), apron_h) = c.apron_mm;
    let mut body = Mesh::new();
    let mut team_cands: Vec<Mesh> = Vec::new();
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut standing = Mesh::new();
    let fit = !cx.bare;
    let holes: &[super::config::VaultHole] = match (cx.bare, cx.wear) {
        (true, _) | (false, 0) => &[],
        (false, 1) => &c.holes_1,
        _ => &c.holes_2,
    };
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut volumes = Vec::new();
    let mut hearts = Vec::new();
    let mut frames = Vec::new();
    let segs = match lod.0 {
        0 => y.vault.segs.0,
        1 => y.vault.segs.1,
        _ => y.vault.segs.2,
    };
    for (hi, &(x0, x1)) in c.halls_x_mm.iter().enumerate() {
        let w = x1 - x0;
        let xm = (x0 + x1) / 2;
        volumes.push(([x0, 0, z0], [x1, c.eave_mm, z1]));
        hearts.push([xm, 0, zmid]);
        frames.push(Frame {
            vol: hi,
            axis: 2,
            eave: c.eave_mm,
            ridge: c.eave_mm + c.rise_mm,
            floor: 0,
            wall: t,
            vault: true,
            loft: false,
        });
        // ---- Walls: the front gable with its roller door, the back gable, the two sides (windows on the outer one).
        let outer_x = if hi == 0 { x0 } else { x1 };
        let inner_x = if hi == 0 { x1 } else { x0 };
        body.add(
            gable_wall(k, lod, (w, c.eave_mm, t), (0, c.door_mm.0, c.door_mm.1)).moved([
                xm,
                0,
                z1 - t / 2,
            ]),
        );
        body.add(
            gable_wall(k, lod, (w, c.eave_mm, t), (0, 0, 0))
                .turned_y(2)
                .moved([xm, 0, z0 + t / 2]),
        );
        let side = |windows: bool| WallSpec {
            len: len - 2 * t,
            h: c.eave_mm,
            thick: t,
            finish: "arch_brick",
            openings: if windows {
                c.windows_z_mm
                    .iter()
                    .map(|&z| Opening {
                        kind: OpeningKind::Window,
                        x: z,
                        w: c.window_mm.0,
                        y: c.sill_mm,
                        h: c.window_mm.1,
                        shutters: false,
                    })
                    .collect()
            } else {
                Vec::new()
            },
        };
        // A wall along x turned a quarter (`x' = z, z' = -x`): its front looks to +x (1) or -x (3).
        let (q_out, q_in) = if hi == 0 { (3, 1) } else { (1, 3) };
        let o = if hi == 0 { 1 } else { -1 };
        body.add(
            wall(k, lod, &side(true))
                .turned_y(q_out)
                .moved([outer_x + o * t / 2, 0, zmid]),
        );
        body.add(
            wall(k, lod, &side(false))
                .turned_y(q_in)
                .moved([inner_x - o * t / 2, 0, zmid]),
        );
        // Pilasters at the front corners.
        let (pw, pp) = c.pilaster_mm;
        for x in [x0, x1 - pw].into_iter().filter(|_| lod.0 < 2) {
            body.add(block(
                [x, 0, z1 - d.pilaster_in_mm],
                [x + pw, c.eave_mm, z1 + pp],
                brick,
                PLAIN,
            ));
        }
        // ---- The door and its hoist.
        let open = c.door_open_permille.get(hi).copied().unwrap_or(0);
        let skew = if cx.wear >= 1 && hi == 1 && fit {
            c.door_skew_mm
        } else {
            0
        };
        if fit {
            body.add(if lod.0 >= 2 {
                Mesh::new()
            } else {
                roller_door(
                    &y.roller,
                    lod,
                    c.door_mm,
                    open,
                    skew,
                    (steel, k.mat("arch_steel"), dark),
                )
                .moved([xm, 0, z1])
            });
            if open > 0 && lod.0 == 0 && cx.wear < 2 {
                // A hull standing inside the open door (the lit interior's tenant).
                let (hw, back, front, hh) = d.hull_mm;
                body.add(block(
                    [xm - hw, 0, z1 - back],
                    [xm + hw, hh, z1 - front],
                    olive_dark,
                    PLAIN,
                ));
            }
            if (cx.wear < 2 || hi == 1) && lod.0 < 2 {
                body.add(
                    hoist_beam(&y.hoist, lod, c.hoist_mm.0, c.hoist_mm.1, steel).moved([
                        xm + c.door_mm.0 / 4,
                        0,
                        z1,
                    ]),
                );
            }
            anchors.push((
                format!("light_door_{hi}"),
                [xm, c.door_mm.1 + d.light_mm.0, z1 + d.light_mm.1],
            ));
        }
        // ---- The vault: sheets with their holes, gables, the plaster band, the vent box.
        let vx = (x0 - c.overhang_mm / 2, x1 + c.overhang_mm / 2);
        let vz = (z0 - c.overhang_mm, z1 + c.overhang_mm);
        let mine: Vec<(i32, i32, i32, i32)> = holes
            .iter()
            .filter(|h| h.0 == hi)
            .map(|h| (h.1, h.2, h.3, h.4))
            .collect();
        if cx.bare {
            standing.add(vault_ribs(
                &y.vault,
                lod,
                (x0 + t / 2, x1 - t / 2),
                (z0, z1),
                (c.eave_mm, c.rise_mm),
                [d.ribs.0, d.ribs.1, d.ribs.2][usize::from(lod.0.min(2))],
                steel,
            ));
        } else {
            let mut vault = vault_roof(
                &y.vault,
                lod,
                vx,
                vz,
                (c.eave_mm, c.rise_mm),
                &mine,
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
            for &(hz0, hz1, hu0, hu1) in &mine {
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
            if lod.0 <= 1 {
                // The plaster band under the vault's front edge (a curved strip on the gable face).
                for i in 0..segs {
                    let (ua, ub) = (1000 * i / segs, 1000 * (i + 1) / segs);
                    let p = |u: i32, dy: i32| {
                        [
                            vx.0 + (vx.1 - vx.0) * u / 1000,
                            c.eave_mm + arc_y(c.rise_mm, u) - dy,
                            z1 + d.band_mm.1,
                        ]
                    };
                    let drop = d.band_mm.0;
                    let (a, b) = (p(ua, drop), p(ub, drop));
                    let (cc, dd) = (p(ub, drop + c.band_mm), p(ua, drop + c.band_mm));
                    tri(&mut body, a, b, cc, plaster, PLAIN, [0, 0, 1]);
                    tri(&mut body, a, cc, dd, plaster, PLAIN, [0, 0, 1]);
                }
            }
            if cx.wear < 2 && lod.0 <= 1 {
                let (vw, vh, vl) = c.vent_mm;
                let top = c.eave_mm + c.rise_mm;
                body.add(block(
                    [xm - vw / 2, top - d.vent_sink_mm, zmid - vl / 2],
                    [xm + vw / 2, top + vh, zmid + vl / 2],
                    corr,
                    PLAIN,
                ));
            }
            // Team: the worn band along the vault's front edge, in five patches (worn through between them; each
            // under the panel cap, which a band rising the whole vault would not be).
            for &(u0, u1) in &d.band_patches {
                team_cands.push(vault_strip(
                    vx,
                    (u0, u1),
                    (vz.1 - c.team_band_mm, vz.1),
                    (c.eave_mm, c.rise_mm, c.tarp_lift_mm / 2),
                    y.vault.segs.0,
                    team,
                ));
            }
        }
    }
    if !cx.bare {
        // The valley gutter between the halls.
        let (gx0, gx1) = (c.halls_x_mm[0].1, c.halls_x_mm[1].0);
        body.add(if lod.0 >= 2 {
            Mesh::new()
        } else {
            block(
                [gx0 - d.gutter_mm.0, c.gutter_mm, z0 - c.overhang_mm],
                [
                    gx1 + d.gutter_mm.0,
                    c.gutter_mm + d.gutter_mm.1,
                    z1 + c.overhang_mm,
                ],
                steel,
                PLAIN,
            )
        });
        if cx.wear >= 2 && lod.0 < 2 {
            // Sheets fallen into the halls, slanting from the floor to the broken wall heads.
            for &(fx0, fy0, fx1, fy1, fz, fw) in &c.fallen_mm {
                let mut m = Mesh::new();
                let q = [
                    [fx0, fy0, fz],
                    [fx1, fy1, fz],
                    [fx1, fy1, fz + fw],
                    [fx0, fy0, fz + fw],
                ];
                let up = [i64::from(fy0 - fy1), i64::from((fx1 - fx0).abs()), 0];
                tri(&mut m, q[0], q[1], q[2], corr, PLAIN, up);
                tri(&mut m, q[0], q[2], q[3], corr, PLAIN, up);
                let dn = [-up[0], -up[1], 0];
                tri(&mut m, q[0], q[2], q[1], dark, PLAIN, dn);
                tri(&mut m, q[0], q[3], q[2], dark, PLAIN, dn);
                body.add(m);
            }
        }
    }
    // ---- The stacks behind hall A.
    let (sr, sh) = c.stack_mm;
    for (i, &(x, z)) in c.stacks_mm.iter().enumerate() {
        let form = if cx.bare {
            StackForm::Short(sh * d.bare_stack_permille / 1000)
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
        anchors.push((format!("fx_chimney_{i}"), [x, top + d.smoke_mm, z]));
    }
    // ---- The yard: upright tanks, pipes, the apron and what stands on it.
    if !cx.bare {
        let (tr, th, tl) = c.tank_mm;
        for (i, &(x, z)) in c.tanks_mm.iter().enumerate() {
            let m = upright_tank(
                &y.upright,
                lod,
                (tr, th, tl),
                cx.wear >= 2 && i == 1,
                (olive, olive_dark, steel, dark),
            );
            let m = if cx.wear >= 2 && i == 0 {
                turned(m, [0, 0, 0], 0, c.tank_tilt)
            } else {
                m
            };
            body.add(m.moved([x, 0, z]));
        }
        for run in c.pipes_mm.iter().filter(|_| cx.wear < 2 || lod.0 == 0) {
            let pts: Vec<P> = run.iter().map(|&(x, yy, z)| [x, yy, z]).collect();
            body.add(pipe_run(&y.pipe, lod, &pts, steel));
        }
    }
    body.add(block(
        [ax0, 0, az0],
        [ax1, apron_h, az1],
        pal.mat("st_concrete"),
        PLAIN,
    ));
    if lod.0 <= 1 {
        // Ruts out of each door, an oil stain, cracked joints: the apron is worn, never a clean slab.
        let concrete = pal.mat("st_concrete");
        let (gap, rw, tone) = c.ruts_mm;
        for &(x0, x1) in &c.halls_x_mm {
            let xm = (x0 + x1) / 2;
            for s in [-1, 1] {
                let x = xm + s * gap / 2;
                body.add(flat(
                    (x - rw / 2, az0, x + rw / 2, az1),
                    apron_h + d.lifts_mm.0,
                    concrete,
                    tone,
                ));
            }
        }
        let (ox, oz, or, ot) = c.oil_mm;
        body.add(stain(
            ox,
            oz,
            or,
            apron_h + d.lifts_mm.1,
            (concrete, ot),
            d.oil_seed,
        ));
        if lod.0 == 0 {
            let (pitch, jw, jt) = c.joints_mm;
            let mut x = ax0 + pitch;
            while x < ax1 {
                body.add(flat(
                    (x - jw / 2, az0, x + jw / 2, az1),
                    apron_h + d.lifts_mm.2,
                    concrete,
                    jt,
                ));
                x += pitch;
            }
            let earth = pal.mat("st_earth");
            body.add(dirt(
                (ax0, az1),
                (ax1, az1),
                (0, 1),
                c.dirt_mm,
                apron_h,
                earth,
                d.dirt_seeds.0,
            ));
            body.add(dirt(
                (ax0, az0),
                (ax0, az1),
                (-1, 0),
                c.dirt_mm,
                apron_h,
                earth,
                d.dirt_seeds.1,
            ));
            body.add(dirt(
                (ax1, az0),
                (ax1, az1),
                (1, 0),
                c.dirt_mm,
                apron_h,
                earth,
                d.dirt_seeds.2,
            ));
        }
    }
    if !cx.bare {
        let (lx, lz) = c.lying_tank_mm;
        if cx.wear < 2 || lod.0 == 0 {
            body.add(
                tank(k, &cx.c.pieces.tank, lod, olive)
                    .turned_y(1)
                    .moved([lx, apron_h, lz]),
            );
        }
        let (mx, mz) = c.machine_mm;
        // A broken yard keeps its generator, crates and barrels near only (the jagged halls cost the triangles).
        let far_broken = cx.wear >= 2 && lod.0 >= 1;
        {
            body.add(
                machine(k, &cx.c.pieces.machine, lod, olive)
                    .turned_y(1)
                    .moved([mx, apron_h, mz]),
            );
        }
        anchors.push(("fx_steam_0".into(), [mx, apron_h + d.steam_mm, mz]));
        if lod.0 <= 1 && !far_broken {
            for &(x, z) in &c.crates_mm {
                body.add(crate_pile(k, lod).moved([x, apron_h, z]));
            }
            for &(x, z) in &c.barrels_mm {
                body.add(barrel_pile(k, lod).moved([x, apron_h, z]));
            }
        }
        if lod.0 == 0 {
            // A loose track run lying on the apron: links on two runners.
            let (tx, tz, tlen) = c.track_mm;
            let (lw, lh, ll, pitch) = d.link_mm;
            let mut z = tz - tlen / 2;
            while z < tz + tlen / 2 {
                body.add(block(
                    [tx - lw, apron_h, z],
                    [tx + lw, apron_h + lh, z + ll],
                    steel,
                    PLAIN,
                ));
                z += pitch;
            }
        }
        let floods = if cx.wear >= 2 { 1 } else { c.floods_mm.len() };
        for (i, &(x, z)) in c.floods_mm.iter().enumerate().take(floods) {
            // Seen from far the pole is a few pixels: the light anchor stays.
            if lod.0 < 2 {
                body.add(floodlight_pole(k, lod, k.d("flood.h")).moved([x, apron_h, z]));
            }
            anchors.push((
                format!("light_flood_{i}"),
                [x, apron_h + k.d("flood.h") + d.flood_light_mm, z],
            ));
        }
    }
    // ---- Team, muted and small: the flag first, then the vault tarps and edge bands, the crate cloth.
    let (fx, fz) = c.flag_mm;
    let (pole, cloth) = flag_pole(&y.flag, lod, cx.wear >= 2, (k.mat("arch_timber"), team));
    let from = body.tris.len();
    body.add(pole.moved([fx, apron_h, fz]));
    let fixtures = vec![([fx, apron_h, fz], from..body.tris.len())];
    let mut cands = vec![cloth.moved([fx, apron_h, fz])];
    if !cx.bare {
        for &(hi, tz, u0, u1) in &c.tarps {
            let (x0, x1) = c.halls_x_mm[hi];
            let vx = (x0 - c.overhang_mm / 2, x1 + c.overhang_mm / 2);
            cands.push(vault_strip(
                vx,
                (u0, u1),
                (tz, tz + c.tarp_mm),
                (c.eave_mm, c.rise_mm, c.tarp_lift_mm),
                y.vault.segs.0,
                team,
            ));
        }
        cands.extend(team_cands);
        if let Some(&(x, z)) = c.crates_mm.first()
            && lod.0 <= 1
        {
            let (w, dd) = c.cloth_mm;
            let h = d.cloth_h_mm;
            let corners = [
                [x - w / 2, apron_h + h, z - dd / 2],
                [x + w / 2, apron_h + h, z - dd / 2],
                [x + w / 2, apron_h + h, z + dd / 2],
                [x - w / 2, apron_h + h, z + dd / 2],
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
    if cx.wear >= 2 {
        // A cloth over the generator: what a broken factory still shows its owner by, at every level.
        let ((mx, mz), p) = (c.machine_mm, &cx.c.pieces.machine);
        let (w, l, back) = d.machine_cloth_mm;
        let y = apron_h + p.skid_mm + p.size_mm.1;
        cands.push(flat(
            (mx - w / 2, mz - back - l / 2, mx + w / 2, mz - back + l / 2),
            y + d.lifts_mm.0,
            team,
            PLAIN,
        ));
    }
    Built {
        fixtures,
        body,
        team: cands,
        anchors,
        scars,
        hearts,
        roof_level: Some(c.roof_level_mm),
        volumes,
        ground: apron_h,
        standing,
        rubble: vec![brick, corr, k.mat("arch_stone")],
        frames,
        mount: None,
    }
}
