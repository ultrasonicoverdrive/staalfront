//! The Veyran refinery (WP11.14v3, `docs/rules/structures_v6.md`): a concrete crusher hall with an open docking bay on
//! +x (where the harvester unloads), a ramp down to the edge, a taller plant block with a steel stack behind it, two
//! tall plate silos at the back left joined by a pipe, a conveyor up from the hall to them and a low service wing in
//! front on -x. Sizes and places are `veyran_refinery` of `assets/design/structures_v6.ron`; the shells are
//! [`super::veyran`].
//!
//! The game: kind 2, footprint 3 x 4, the sim docks at model `(+8000, +2000)`, so the ramp runs down to the `+x` edge
//! on that row. Anchors: `fx_chimney_0` over the stack, `fx_steam_0` over the vent of the plant roof, `light_door`
//! over the bay, `light_flood_0` and `_1` on their lamp posts. Wear: 1 holes two roofs and silo 1 (ore at its foot),
//! hangs the belt and breaks windows; 2 opens the roofs, tears silo 1 open, drops the conveyor and takes one lamp.
//! Bare: walls, ramp and the silos as staves.

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::{block, tube};

use super::veyran::{
    Seat, Skin, add_slits, chamfered, concrete_hall_slits, flat_roof, ladder, prism, seat, stencil,
    vent,
};
use super::yard::{Belt, SiloForm, conveyor, dirt, flat, pipe_run, silo, stain, torn_floor};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran refinery on the refinery's record.
pub const VEYRAN_REFINERY: Structure = Structure {
    faction: Faction::Veyran,
    record: "refinery",
    build,
};

/// The apron's top.
const APRON: i32 = 100;

/// Window glass: its own material, dark for now (lit later).
const GLASS: &str = "arch_glass";

/// The ore: warm orange.
const ORE: &str = "st_ore";

/// A window: one flat quad just proud of a wall, `at` its foot centre on the wall face, `out` the face's normal.
fn window([x, y, z]: P, (ox, oz): (i32, i32), (w, h): (i32, i32), glass: Mat) -> Mesh {
    let (ax, az) = (oz.abs(), ox.abs());
    let q = |u: i32, v: i32| -> P { [x + ax * u + ox * 35, y + v, z + az * u + oz * 35] };
    let mut m = Mesh::new();
    m.face(
        &[q(-w / 2, 0), q(w / 2, 0), q(w / 2, h), q(-w / 2, h)],
        glass,
        [i64::from(ox), 0, i64::from(oz)],
    );
    m
}

/// A lamp on a post: the post, an arm toward `(dx, dz)` and a housing with a pale lens under it. Returns it and the
/// lamp's place.
fn lamp_post(cx: &Ctx, s: Skin, (x, z): (i32, i32), (dx, dz): (i32, i32), h: i32) -> (Mesh, P) {
    let mut m = Mesh::new();
    let (hx, hz) = (x + dx, z + dz);
    if cx.lod.0 < 2 {
        m.add(tube([x, APRON, z], [x, h, z], 80, 60, 4, s.dark, PLAIN));
        m.add(tube([x, h, z], [hx, h, hz], 45, 45, 4, s.dark, PLAIN));
        m.add(block(
            [hx - 200, h - 160, hz - 200],
            [hx + 200, h + 60, hz + 200],
            s.dark,
            PLAIN,
        ));
        let lens = cx.k.mat("arch_lamp");
        m.add(block(
            [hx - 130, h - 200, hz - 130],
            [hx + 130, h - 160, hz + 130],
            lens,
            PLAIN,
        ));
    }
    (m, [hx, h - 220, hz])
}

/// The crusher hall with its open bay on +x: thick walls, a plate roof slab, two sloped buttresses at the mouth, the
/// ore pit inside.
fn bay(cx: &Ctx, s: Skin) -> (Mesh, Vec<(P, i32)>) {
    let p = &cx.c.veyran_refinery;
    let lod = cx.lod.0;
    let (x0, z0, x1, z1) = p.bay_mm;
    let (h, t) = (p.bay_h_mm, p.bay_wall_mm);
    let mut m = Mesh::new();
    m.add(block([x0, 0, z0], [x0 + t, h, z1], s.concrete, PLAIN));
    m.add(block([x0 + t, 0, z0], [x1, h, z0 + t], s.concrete, PLAIN));
    m.add(block([x0 + t, 0, z1 - t], [x1, h, z1], s.concrete, PLAIN));
    // The lintel over the mouth.
    m.add(block(
        [x1 - t, h - p.lintel_mm, z0 + t],
        [x1, h, z1 - t],
        s.concrete,
        880,
    ));
    // The dark back of the bay and its floor.
    // Far off the floor alone is dark.
    if lod < 2 {
        m.add(block(
            [x0 + t, 0, z0 + t],
            [x0 + t + 60, h - 200, z1 - t],
            s.void,
            PLAIN,
        ));
    }
    m.add(flat((x0 + t, z0 + t, x1, z1 - t), APRON + 20, s.void, 1200));
    // Sloped buttresses at the mouth and along the front wall.
    let tall = h * 9 / 10;
    for z in [z0, z1 - t].into_iter().filter(|_| cx.wear < 2 || lod < 2) {
        m.add(prism(
            &[(x1, z), (x1 + 550, z), (x1 + 550, z + t), (x1, z + t)],
            0,
            move |(px, _)| if px == x1 { tall } else { tall - 1200 },
            s.concrete,
            960,
        ));
    }
    if lod < 2 {
        for x in [x0 + 300, (x0 + x1) / 2] {
            m.add(prism(
                &[(x, z1), (x + 400, z1), (x + 400, z1 + 500), (x, z1 + 500)],
                0,
                move |(_, pz)| if pz == z1 { tall } else { tall - 1400 },
                s.concrete,
                960,
            ));
        }
    }
    let mut scars = Vec::new();
    if !cx.bare {
        let holes: &[i32] = match cx.wear {
            0 => &[],
            1 => &[1],
            _ => &[0, 1, 3],
        };
        let (roof, sc) = flat_roof(
            cx,
            s,
            (x0 + 100, z0 + 100, x1 - 100, z1 - 100),
            h + 130,
            (2, 2),
            holes,
        );
        m.add(roof);
        // The low parapet round the roof.
        let (top, w) = (h + p.parapet_mm, p.strip_mm);
        for (a, b) in [
            ((x0, z0), (x1, z0 + w)),
            ((x0, z1 - w), (x1, z1)),
            ((x0, z0 + w), (x0 + w, z1 - w)),
            ((x1 - w, z0 + w), (x1, z1 - w)),
        ]
        .into_iter()
        .filter(|_| lod < 2)
        {
            m.add(block([a.0, h, a.1], [b.0, top, b.1], s.concrete, 850));
        }
        scars.extend(sc);
    }
    (m, scars)
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p, y) = (cx.lod, &cx.c.veyran_refinery, &cx.c.yard);
    let team = cx.pal.team();
    let (ore, glass) = (cx.pal.mat(ORE), cx.k.mat(GLASS));
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    let mut standing = Mesh::new();
    // ---- The apron: joints, ruts up the ramp, oil, worn earth.
    let mut body = block([ax0, 0, az0], [ax1, APRON, az1], s.concrete, 760);
    let (x0, z0, x1, z1) = p.bay_mm;
    let bh = p.bay_h_mm;
    let zc = (z0 + z1) / 2;
    if lod.0 < 2 {
        let earth = cx.pal.mat("st_earth");
        for (a, b, o, seed) in [
            ((ax0, az1), (ax1, az1), (0, 1), 7),
            ((ax0, az0), (ax0, az1), (-1, 0), 13),
            ((ax0, az0), (ax1, az0), (0, -1), 19),
        ] {
            if lod.0 == 0 {
                body.add(dirt(a, b, o, (350, 260), APRON, earth, seed));
            }
        }
        let mut z = az0 + 2400;
        while z < az1 {
            body.add(flat((ax0, z, ax1, z + 45), APRON + 6, s.concrete, 560));
            z += 2400;
        }
        for i in 0..if lod.0 == 0 { 7 } else { 3 } {
            let r = |k: u32| crate::stages::hash(i * 41 + k);
            let x = ax0 + 600 + (r(1) % (ax1 - ax0 - 1200) as u32) as i32;
            let z = z1 + 800 + (r(2) % (az1 - z1 - 1400) as u32) as i32;
            let (mat, tone) = if i % 4 == 0 { (ore, 760) } else { (earth, 720) };
            body.add(stain(
                x,
                z,
                200 + (r(3) % 420) as i32,
                APRON + 8 + i as i32 % 3,
                (mat, tone),
                i,
            ));
        }
    }
    // The plant, the wing and the roofs have sharper corners and a lower parapet than the other halls.
    let mut sharp_c = cx.c.clone();
    sharp_c.veyran.chamfer_mm = p.chamfer_mm;
    sharp_c.veyran.parapet_mm = p.parapet_mm;
    if cx.wear >= 2 {
        sharp_c.veyran.lift_mm = p.broken_lift_mm;
    }
    let sharp = &Ctx {
        k: cx.k,
        c: &sharp_c,
        pal: cx.pal,
        lod: cx.lod,
        wear: cx.wear,
        bare: cx.bare,
    };
    // Heavily damaged, the halls take the far level's plain shell from the middle level on (triangle budget: the
    // breaking cuts every detail into many pieces).
    let shell = &Ctx {
        lod: if cx.wear >= 2 && lod.0 == 1 {
            crate::kit::Lod(2)
        } else {
            lod
        },
        k: sharp.k,
        c: sharp.c,
        pal: sharp.pal,
        wear: sharp.wear,
        bare: sharp.bare,
    };
    // ---- The crusher hall with the dock.
    let (hall, hall_scars) = bay(sharp, s);
    body.add(hall);
    scars.extend(hall_scars);
    // The ore heaped in the bay, spilling onto the ramp.
    if !cx.bare {
        let t = p.bay_wall_mm;
        for (i, &(x, z, r, h)) in p.ore_mm.iter().enumerate() {
            if lod.0 >= 2 && i > usize::from(cx.wear < 2) {
                continue;
            }
            body.add(crate::stages::chunk(
                [x, APRON, z],
                r,
                h,
                61 + i as u32,
                ore,
                lod,
            ));
        }
        if lod.0 == 0 {
            // Heavily damaged draws one lump less (triangle budget).
            for i in 0..if cx.wear >= 2 { 4u32 } else { 5 } {
                let r = |k: u32| crate::stages::hash(i * 53 + k) as i32;
                let x = x0 + t + 400 + (x1 - x0 - t - 700) * r(1) / 1000;
                let z = z0 + t + 300 + (z1 - z0 - 2 * t - 600) * r(2) / 1000;
                body.add(crate::stages::chunk(
                    [x, APRON + 450, z],
                    240 + r(3) % 120,
                    260,
                    71 + i,
                    ore,
                    lod,
                ));
            }
        }
    }
    // ---- The dock ramp from the sill down to the +x edge.
    let (end_x, top, w) = p.ramp_mm;
    let (za, zb) = (zc - w / 2, zc + w / 2);
    let steel = s.dark;
    let up = [i64::from(top), i64::from(end_x - x1), 0];
    body.face(
        &[
            [x1, top, za],
            [end_x, APRON + 20, za],
            [end_x, APRON + 20, zb],
            [x1, top, zb],
        ],
        s.plate,
        up,
    );
    body.add(block([x1 - 300, 0, za], [x1, top, zb], s.concrete, 860));
    for (z, out) in [(za, -1), (zb, 1)] {
        body.face(
            &[
                [x1, 0, z],
                [end_x, 0, z],
                [end_x, APRON + 20, z],
                [x1, top, z],
            ],
            s.concrete,
            [0, 0, out],
        );
        if lod.0 < 2 {
            body.add(tube(
                [x1, top + 380, z],
                [end_x - 80, APRON + 380, z],
                60,
                60,
                4,
                steel,
                PLAIN,
            ));
        }
    }
    if lod.0 == 0 {
        let mut x = x1 + 350;
        while x < end_x - 150 {
            let yy = top + (APRON + 20 - top) * (x - x1) / (end_x - x1);
            body.add(block(
                [x - 35, yy, za + 80],
                [x + 35, yy + 45, zb - 80],
                steel,
                PLAIN,
            ));
            x += 640;
        }
        for i in 0..3u32 {
            let r = |k: u32| crate::stages::hash(i * 29 + k) as i32;
            let x = x1 + 200 + (end_x - x1 - 600) * r(1) / 1000;
            let z = za + 300 + (w - 600) * r(2) / 1000;
            let yy = top + (APRON + 20 - top) * (x - x1) / (end_x - x1);
            body.add(crate::stages::chunk([x, yy, z], 150, 120, 91 + i, ore, lod));
        }
    }
    // A hall going up has no crimson trim yet: the scaffolding's cut runs through it and the two cut faces fight.
    let hall_skin = Skin {
        trim: if cx.bare { s.concrete } else { s.trim },
        ..s
    };
    // ---- The plant block behind the hall, its stack and roof vent.
    let wall = cx.c.veyran.wall_mm;
    let (px0, pz0, px1, pz1) = p.plant_mm;
    let ph = p.plant_h_mm;
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[2],
        _ => &[0, 2, 3],
    };
    // Far off a standing hall is one closed block; its holes are dark patches on the top.
    let far = lod.0 >= 2 && !cx.bare;
    if lod.0 < 2 {
        body.add(concrete_hall_slits(
            shell,
            hall_skin,
            p.plant_mm,
            ph,
            p.plant_gate_mm,
            |_| None,
        ));
    } else if cx.bare {
        // Going up, far off: the block alone (the walls of the shell are over the far budget).
        body.add(prism(
            &chamfered(p.plant_mm, p.chamfer_mm),
            0,
            |_| ph,
            s.concrete,
            850,
        ));
    }
    let (roof, sc) = flat_roof(
        sharp,
        s,
        (px0 + wall, pz0 + wall, px1 - wall, pz1 - wall),
        ph + p.parapet_mm,
        (2, 2),
        holes,
    );
    if !cx.bare {
        if far {
            let top = ph + p.parapet_mm + 140;
            body.add(far_hall(s, p.plant_mm, p.chamfer_mm, ph, top));
            body.add(far_holes(s, px0, pz0, px1, pz1, (2, 2), holes, top + 10));
        } else {
            body.add(roof);
        }
        scars.extend(sc);
        if lod.0 == 0 && cx.wear < 2 {
            // The duct along the roof from the stack to the dock hall.
            body.add(block(
                [px0 + 1900, ph, pz0 + 700],
                [px1 - 500, ph + 750, pz0 + 1700],
                s.plate,
                900,
            ));
        }
        let (sx, sz, sr, sh) = p.stack_mm;
        let high = if cx.wear >= 2 { sh / 3 } else { sh };
        let sides = if lod.0 == 0 { 10 } else { 5 };
        body.add(tube(
            [sx, ph, sz],
            [sx, ph + high, sz],
            sr,
            sr * 85 / 100,
            sides,
            s.plate,
            PLAIN,
        ));
        if lod.0 < 2 {
            for k in [3, 6] {
                let yy = ph + high * k / 8;
                body.add(tube(
                    [sx, yy, sz],
                    [sx, yy + 120, sz],
                    sr + 60,
                    sr + 60,
                    sides,
                    s.dark,
                    PLAIN,
                ));
            }
            body.add(tube(
                [sx, ph + high - 200, sz],
                [sx, ph + high, sz],
                sr + 40,
                sr + 40,
                sides,
                s.dark,
                PLAIN,
            ));
        }
        anchors.push(("fx_chimney_0".into(), [sx, ph + high + 300, sz]));
        if cx.wear < 2 {
            let (vx, vz) = p.vent_mm;
            if lod.0 < 2 {
                body.add(vent(cx, s, [vx, ph, vz], 700, 650));
            }
            anchors.push(("fx_steam_0".into(), [vx, ph + 950, vz]));
        }
        if lod.0 == 0 && cx.wear < 2 {
            body.add(ladder(cx, s, px1, pz1 - 700, ph, 1));
        }
    }
    // Windows: two on the plant's front and two on its +x side, and a row in the wing.
    let (wx0, wz0, wx1, wz1) = p.wing_mm;
    let wh = p.wing_h_mm;
    let mut windows = Vec::new();
    if !cx.bare && lod.0 < 2 {
        let size = |k: u32| {
            let broken = cx.wear > 0 && crate::stages::hash(k * 7) % 3 < u32::from(cx.wear);
            (620, if broken { 340 } else { 650 })
        };
        let mut k = 0;
        for x in [px0 + 1200, px1 - 1200] {
            k += 1;
            windows.push(([x, ph - 1500, pz0], (0, -1), size(k)));
        }
        for z in [pz0 + 1200, pz1 - 1200] {
            k += 1;
            windows.push(([px1, ph - 1500, z], (1, 0), size(k)));
        }
        for x in [wx0 + 1400, wx0 + 2300, wx0 + 3200] {
            k += 1;
            windows.push(([x, 1000, wz0], (0, -1), size(k)));
        }
        for z in [wz0 + 1500, wz0 + 2800] {
            k += 1;
            windows.push(([wx1, 1000, z], (1, 0), size(k)));
        }
    }
    // ---- The service wing in front on -x.
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[1],
        _ => &[0, 1, 3],
    };
    // Far off a standing hall is one closed block; its holes are dark patches on the top.
    let far = lod.0 >= 2 && !cx.bare;
    if lod.0 < 2 {
        body.add(concrete_hall_slits(
            shell,
            hall_skin,
            p.wing_mm,
            wh,
            p.wing_gate_mm,
            |_| None,
        ));
    } else if cx.bare {
        // Going up, far off: the block alone (the walls of the shell are over the far budget).
        body.add(prism(
            &chamfered(p.wing_mm, p.chamfer_mm),
            0,
            |_| wh,
            s.concrete,
            850,
        ));
    }
    let (roof, sc) = flat_roof(
        sharp,
        s,
        (wx0 + wall, wz0 + wall, wx1 - wall, wz1 - wall),
        wh + p.parapet_mm,
        (3, 2),
        holes,
    );
    if !cx.bare {
        if far {
            let top = wh + p.parapet_mm + 140;
            body.add(far_hall(s, p.wing_mm, p.chamfer_mm, wh, top));
            body.add(far_holes(s, wx0, wz0, wx1, wz1, (3, 2), holes, top + 10));
        } else {
            body.add(roof);
        }
        scars.extend(sc);
        if lod.0 == 0 && cx.wear < 2 {
            let y = wh + p.parapet_mm;
            let zm = (wz0 + wz1) / 2;
            for x in [wx0 + 800, wx0 + 3000] {
                body.add(block(
                    [x, y - 100, zm - 700],
                    [x + 1400, y + 450, zm + 700],
                    s.plate,
                    900,
                ));
            }
            body.add(block(
                [wx0 + 4400, y - 100, zm - 250],
                [wx1 - 700, y + 300, zm + 250],
                s.plate,
                860,
            ));
        }
    }
    // ---- The silos.
    let (r, h, legs, cone) = p.silo_mm;
    for (i, &(x, z)) in p.silos_mm.iter().enumerate() {
        let form = if cx.bare {
            SiloForm::Staves
        } else if cx.wear >= 2 && i == 1 {
            SiloForm::Torn(p.torn_permille)
        } else {
            SiloForm::Whole
        };
        let holes: &[(i32, i32, i32, i32)] = if cx.wear == 1 && i == 1 {
            &[(14, 2200, 800, 1200)]
        } else {
            &[]
        };
        let m = silo(
            &y.silo,
            lod,
            (r, h, legs, cone),
            form,
            i == 0,
            holes,
            (s.plate, s.dark, s.dark, s.void),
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
                [x, torn_floor(&y.silo, h, legs, keep) + 600, z],
            ));
        }
        if !holes.is_empty() {
            let at = crate::kit::on_circle(r + 500, holes[0].0, 64);
            scars.push(([x + at[0], legs + holes[0].1, z + at[1] - 500], 600));
            if lod.0 < 2 {
                body.add(crate::stages::chunk(
                    [x + at[0], APRON, z + at[1]],
                    750,
                    420,
                    97,
                    ore,
                    lod,
                ));
            }
        }
    }
    let top_y = legs + h;
    let (a, b) = (p.silos_mm[0], p.silos_mm[1]);
    if !cx.bare && lod.0 < 2 && cx.wear < 2 {
        // The pipe bridge over the two cones.
        let yy = top_y + cone + 500;
        body.add(pipe_run(
            &y.pipe,
            lod,
            &[
                [a.0, top_y + cone - 200, a.1],
                [a.0, yy, a.1],
                [b.0, yy, b.1],
                [b.0, top_y + cone - 200, b.1],
            ],
            s.dark,
        ));
        if lod.0 == 0 {
            body.add(pipe_run(
                &y.pipe,
                lod,
                &[[b.0, 2400, b.1 + r - 100], [b.0, 2400, pz0 + 200]],
                s.plate,
            ));
        }
    }
    // ---- The conveyor from the hall's roof up to the silos.
    if !cx.bare {
        let ((cx0, cy0, cz0), (cx1, cy1, cz1)) = p.conveyor_mm;
        let form = match cx.wear {
            0 => Belt::Whole,
            1 => Belt::Hanging,
            _ => Belt::Fallen(400),
        };
        body.add(conveyor(
            &y.conveyor,
            lod,
            [cx0, cy0, cz0],
            [cx1, cy1, cz1],
            form,
            (s.dark, s.void),
        ));
        if cx.wear == 0 {
            body.add(casing(
                [cx0, cy0, cz0],
                [cx1, cy1, cz1],
                p.casing_mm,
                s.plate,
            ));
        }
        if lod.0 < 2 && cx.wear < 2 {
            let (mx, my, mz) = ((cx0 + cx1) / 2, (cy0 + cy1) / 2, (cz0 + cz1) / 2);
            for dx in [-420, 420] {
                body.add(tube(
                    [mx + dx, APRON, mz],
                    [mx + dx, my - 700, mz],
                    90,
                    70,
                    4,
                    s.dark,
                    PLAIN,
                ));
            }
        }
    }
    // ---- Lamps, the yard.
    if !cx.bare {
        let lamps = if cx.wear >= 2 { 1 } else { p.lamps_mm.len() };
        for (i, &(x, z, dx, dz)) in p.lamps_mm.iter().enumerate().take(lamps) {
            let (m, at) = lamp_post(cx, s, (x, z), (dx, dz), p.lamp_h_mm);
            body.add(m);
            anchors.push((format!("light_flood_{i}"), at));
        }
        // The lamp over the bay: a housing on the lintel.
        let y0 = bh - p.lintel_mm;
        if lod.0 < 2 {
            body.add(block(
                [x1, y0 + 100, zc - 260],
                [x1 + 320, y0 + 360, zc + 260],
                s.dark,
                PLAIN,
            ));
            body.add(block(
                [x1 + 60, y0 + 60, zc - 200],
                [x1 + 260, y0 + 100, zc + 200],
                cx.k.mat("arch_lamp"),
                PLAIN,
            ));
        }
        anchors.push(("light_door".into(), [x1 + 200, y0, zc]));
        if lod.0 == 0 {
            let [a, b, c] = p.clutter_mm;
            body.add(crate_pile(cx.k, lod).moved([a.0, APRON, a.1]));
            body.add(barrel_pile(cx.k, lod).moved([b.0, APRON, b.1]));
            body.add(barrel_pile(cx.k, lod).moved([c.0, APRON, c.1]));
        }
    }
    // ---- Team: a few large bands: one round each silo, long strips on the halls' parapets (the upright ones first,
    // the build card looks at them).
    let mut cands = Vec::new();
    let c = p.chamfer_mm;
    let o = 35;
    let bh2 = p.band_mm;
    if !cx.bare {
        for (i, &(x, z)) in p.silos_mm.iter().enumerate() {
            if cx.wear < 2 || i == 0 {
                cands.push(silo_band(cx, (x, z), team));
            }
        }
        // Along the wing's long wall and over the dock mouth.
        cands.push(long_band(
            (wx0 + c, wz0 - o),
            (wx1 - c, wz0 - o),
            (wh - 200 - bh2, wh - 200),
            (0, -1),
            team,
        ));
        cands.push(long_band(
            (x1 + o, z0 + 100),
            (x1 + o, z1 - 100),
            (bh - 100 - bh2, bh - 100),
            (1, 0),
            team,
        ));
        // The strips on the parapets' caps.
        let w = p.strip_mm;
        let lift = p.parapet_mm + 160;
        for (ax, bx, z, y) in [
            (wx0 + c, wx1 - c, wz0 - 60, wh + lift),
            (wx0 + c, wx1 - c, wz1 - w + 60, wh + lift),
            (px0 + c, px1 - c, pz0 - 60, ph + lift),
            (px0 + c, px1 - c, pz1 - w + 60, ph + lift),
            (x0 + 50, x1 - 50, z0, bh + p.parapet_mm + 20),
            (x0 + 50, x1 - 50, z1 - w, bh + p.parapet_mm + 20),
        ] {
            cands.push(strip((ax, bx), (z, z + w), y, team));
        }
    }
    if cx.bare || cx.wear >= 2 {
        for &(x, z) in &p.marks_mm {
            cands.push(stencil(lod.0, x, z, 1100, 900, APRON + 20, team));
        }
    }
    // Last: every window goes where nothing built above stands in front of it.
    if lod.0 < 2 {
        add_slits(&mut body, shell, hall_skin, p.plant_mm, ph);
        add_slits(&mut body, shell, hall_skin, p.wing_mm, wh);
    }
    for ([x, y, z], out, size) in windows {
        let wish = Seat {
            at: [x, y, z],
            out,
            half: size.0 / 2,
            height: size.1,
        };
        if let Some(at) = seat(&body, wish) {
            body.add(window(at, out, size, glass));
        }
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors,
        scars,
        // The wing first: the breach takes its front corner and leaves the dock and the silos.
        hearts: vec![
            [(wx0 + wx1) / 2, 0, (wz0 + wz1) / 2],
            [(px0 + px1) / 2, 0, (pz0 + pz1) / 2],
            [(x0 + x1) / 2, 0, zc],
        ],
        roof_level: Some(ph),
        volumes: vec![
            ([wx0, 0, wz0], [wx1, wh, wz1]),
            ([px0, 0, pz0], [px1, ph, pz1]),
            ([x0, 0, z0], [x1, bh, z1]),
        ],
        ground: APRON,
        standing,
        rubble: vec![s.concrete, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
        mount: None,
    }
}

/// The casing over the conveyor from `a` to `b`: a plate roof and two sides.
fn casing(a: P, b: P, (w, h): (i32, i32), plate: Mat) -> Mesh {
    let (dx, dz) = (i64::from(b[0] - a[0]), i64::from(b[2] - a[2]));
    let len = (dx * dx + dz * dz).isqrt().max(1);
    let half = i64::from(w / 2);
    let (ox, oz) = ((dz * half / len) as i32, (-dx * half / len) as i32);
    let q = |p: P, side: i32, up: i32| -> P { [p[0] + side * ox, p[1] + up, p[2] + side * oz] };
    let mut m = Mesh::new();
    m.face(
        &[q(a, -1, h), q(a, 1, h), q(b, 1, h), q(b, -1, h)],
        plate,
        [0, 1, 0],
    );
    for side in [-1, 1] {
        m.face(
            &[q(a, side, 0), q(b, side, 0), q(b, side, h), q(a, side, h)],
            plate,
            [i64::from(side * ox), 0, i64::from(side * oz)],
        );
    }
    m
}

/// A hall far off: the chamfered block up to `top` and the trim line on its two seen sides.
fn far_hall(s: Skin, rect: (i32, i32, i32, i32), c: i32, h: i32, top: i32) -> Mesh {
    let mut m = prism(&chamfered(rect, c), 0, |_| top, s.concrete, 850);
    let (x0, z0, x1, z1) = rect;
    let y = (h - 130, h);
    m.add(long_band(
        (x0 + c, z0 - 30),
        (x1 - c, z0 - 30),
        y,
        (0, -1),
        s.trim,
    ));
    m.add(long_band(
        (x1 + 30, z0 + c),
        (x1 + 30, z1 - c),
        y,
        (1, 0),
        s.trim,
    ));
    m
}

/// The holed plates of a far hall's roof (index x + nx * z, as [`flat_roof`] counts them), as dark patches.
#[allow(clippy::too_many_arguments)]
fn far_holes(
    s: Skin,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    (nx, nz): (i32, i32),
    holes: &[i32],
    y: i32,
) -> Mesh {
    let mut m = Mesh::new();
    for &k in holes {
        let (i, j) = (k % nx, k / nx);
        let (ax, bx) = (x0 + (x1 - x0) * i / nx, x0 + (x1 - x0) * (i + 1) / nx);
        let (az, bz) = (z0 + (z1 - z0) * j / nz, z0 + (z1 - z0) * (j + 1) / nz);
        m.add(strip((ax + 150, bx - 150), (az + 150, bz - 150), y, s.void));
    }
    m
}

/// A solid band along a wall from `a` to `b` between the heights, facing `out`.
fn long_band(
    a: (i32, i32),
    b: (i32, i32),
    (y0, y1): (i32, i32),
    out: (i64, i64),
    team: Mat,
) -> Mesh {
    let mut m = Mesh::new();
    m.face(
        &[
            [a.0, y0, a.1],
            [b.0, y0, b.1],
            [b.0, y1, b.1],
            [a.0, y1, a.1],
        ],
        team,
        [out.0, 0, out.1],
    );
    m
}

/// A flat strip facing up.
fn strip((x0, x1): (i32, i32), (z0, z1): (i32, i32), y: i32, team: Mat) -> Mesh {
    let mut m = Mesh::new();
    m.face(
        &[[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]],
        team,
        [0, 1, 0],
    );
    m
}

/// The band round the upper part of a silo, one panel on every side (a hair apart, so no panel passes the cap).
fn silo_band(cx: &Ctx, (x, z): (i32, i32), team: Mat) -> Mesh {
    let p = &cx.c.veyran_refinery;
    let (r, h, legs, _) = p.silo_mm;
    let n = [16, 8, 6][usize::from(cx.lod.0.min(2))];
    let (y0, y1) = (legs + h - 900 - p.band_mm, legs + h - 900);
    let at = |k: i32, y: i32| -> P {
        let [a, b] = crate::kit::on_circle(r + 35, k * 64 / n, 64);
        [x + a, y, z + b]
    };
    let mix = |a: P, b: P, t: i32| -> P { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t / 100) };
    let mut m = Mesh::new();
    for k in 0..n {
        let low = |t: i32| mix(at(k, y0), at(k + 1, y0), t);
        let high = |t: i32| mix(at(k, y1), at(k + 1, y1), t);
        let (a, b) = (at(k, y0), at(k + 1, y0));
        let out = [
            i64::from(a[0] + b[0] - 2 * x),
            0,
            i64::from(a[2] + b[2] - 2 * z),
        ];
        m.face(&[low(0), low(96), high(96), high(0)], team, out);
    }
    m
}
