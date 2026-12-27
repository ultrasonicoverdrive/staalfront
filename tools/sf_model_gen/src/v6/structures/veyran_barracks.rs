//! The Veyran barracks (WP11.14v2, `docs/rules/structures_v6.md`): a two-storey concrete dormitory block with two rows
//! of small windows, a low saw-tooth plate mess wing on +x, a steel lattice watch tower with a plate cabin at the back
//! and a walled drill yard in front. Sizes and places are `veyran_barracks` of `assets/design/structures_v6.ron`; the
//! shells are [`super::veyran`].
//!
//! The game: kind 3, footprint 2 x 3. Anchors: `light_door`, `light_flood_0` on the tower, `fx_chimney_0` over the mess
//! wing. Wear: 1 holes both roofs and breaks windows; 2 opens the roofs wide and brings the tower cabin down.
//! Bare: walls only.

use crate::kit::{Mat, Mesh, P, PLAIN};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::{block, tube};

use super::veyran::{Skin, concrete_hall_slits, flat_roof, ladder, plate_shed, prism, vent};
use super::veyran_power::wall_band;
use super::yard::{dirt, flat, stain};
use super::{Built, Ctx, Faction, Structure};

/// The Veyran barracks on the barracks' record.
pub const VEYRAN_BARRACKS: Structure = Structure {
    faction: Faction::Veyran,
    record: "barracks",
    build,
};

const APRON: i32 = 90;

/// A dark window with a concrete sill on a wall: `at` is its foot centre on the wall face, `out` the face's normal
/// (one of the four axes).
fn window(
    s: Skin,
    lod: u8,
    (x, y, z): (i32, i32, i32),
    (ox, oz): (i32, i32),
    broken: bool,
) -> Mesh {
    let (ax, az) = (oz.abs(), ox.abs());
    let q = |u: i32, d: i32, v: i32| -> P { [x + ax * u + ox * d, y + v, z + az * u + oz * d] };
    let mut m = Mesh::new();
    let out = [i64::from(ox), 0, i64::from(oz)];
    let h = if broken { 420 } else { 650 };
    m.face(
        &[q(-250, 30, 0), q(250, 30, 0), q(250, 30, h), q(-250, 30, h)],
        s.glass,
        out,
    );
    if lod == 0 {
        let (a, b) = (q(-320, 0, -110), q(320, 120, 0));
        m.add(block(
            [a[0].min(b[0]), a[1], a[2].min(b[2])],
            [a[0].max(b[0]), b[1], a[2].max(b[2])],
            s.concrete,
            760,
        ));
    }
    m
}

/// Slanted stripes across a strip `w` wide at `x`, running along z from `z0` to `z1`, lying at `y`.
fn edge_stripes(x: i32, w: i32, (z0, z1): (i32, i32), y: i32, team: Mat) -> Mesh {
    let (pitch, bar, skew) = (1100, 700, 300);
    let mut m = Mesh::new();
    let mut z = z0;
    while z + bar + skew <= z1 {
        m.face(
            &[
                [x, y, z],
                [x + w, y, z + skew],
                [x + w, y, z + skew + bar],
                [x, y, z + bar],
            ],
            team,
            [0, 1, 0],
        );
        z += pitch;
    }
    m
}

/// The one painted bay of the drill yard: three broad slanted bars from `(x, z)`.
fn bay((x, z): (i32, i32), y: i32, team: Mat) -> Mesh {
    let mut m = Mesh::new();
    for i in 0..3 {
        let x = x + i * 1000;
        m.face(
            &[
                [x, y, z],
                [x + 650, y, z],
                [x + 1050, y, z + 1300],
                [x + 400, y, z + 1300],
            ],
            team,
            [0, 1, 0],
        );
    }
    m
}

/// The watch tower: four steel legs, braces and a plate cabin with a slot window.
fn tower(cx: &Ctx, s: Skin) -> (Mesh, P) {
    let p = &cx.c.veyran_barracks;
    let ((x, z), h) = (p.tower_at_mm, p.tower_h_mm);
    let lod = cx.lod.0;
    let h = if cx.wear >= 2 { h * 6 / 10 } else { h };
    let r = 750;
    let mut m = Mesh::new();
    for (i, (dx, dz)) in [(-1, -1), (1, -1), (1, 1), (-1, 1)].into_iter().enumerate() {
        m.add(tube(
            [x + dx * r, 0, z + dz * r],
            [x + dx * r * 8 / 10, h, z + dz * r * 8 / 10],
            80,
            70,
            4,
            s.dark,
            PLAIN,
        ));
        if lod == 0 {
            let (ex, ez) = [(1, -1), (1, 1), (-1, 1), (-1, -1)][i];
            for (y0, y1) in [(200, h / 2), (h / 2, h - 200)] {
                m.add(tube(
                    [x + dx * r * 9 / 10, y0, z + dz * r * 9 / 10],
                    [x + ex * r * 9 / 10, y1, z + ez * r * 9 / 10],
                    35,
                    35,
                    3,
                    s.dark,
                    PLAIN,
                ));
            }
        }
    }
    let top = [x, h + 1500, z];
    if cx.wear < 2 {
        m.add(block(
            [x - 850, h, z - 850],
            [x + 850, h + 1100, z + 850],
            s.plate,
            960,
        ));
        m.add(block(
            [x - 1000, h + 1100, z - 1000],
            [x + 1000, h + 1260, z + 1000],
            s.dark,
            PLAIN,
        ));
        m.face(
            &[
                [x - 600, h + 550, z + 870],
                [x + 600, h + 550, z + 870],
                [x + 600, h + 900, z + 870],
                [x - 600, h + 900, z + 870],
            ],
            s.glass,
            [0, 0, 1],
        );
    } else {
        m.add(block(
            [x - 850, h, z - 850],
            [x + 850, h + 120, z + 850],
            s.plate,
            700,
        ));
    }
    (m, top)
}

/// The recipe.
pub fn build(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let (lod, p) = (cx.lod, &cx.c.veyran_barracks);
    let team = cx.pal.team();
    let ((ax0, ax1), (az0, az1)) = p.apron_mm;
    let (x0, z0, x1, z1) = p.hall_mm;
    let h = p.hall_h_mm;
    let (mx0, mz0, mx1, mz1) = p.mess_mm;
    let eave = p.mess_eave_mm;
    let mut anchors: Vec<(String, P)> = Vec::new();
    let mut scars: Vec<(P, i32)> = Vec::new();
    // Apron: the drill yard's joints, worn earth, oil.
    let mut body = block([ax0, 0, az0], [ax1, APRON, az1], s.concrete, 760);
    if lod.0 < 2 {
        let earth = cx.pal.mat("st_earth");
        for (a, b, o, seed) in [
            ((ax0, az1), (ax1, az1), (0, 1), 11),
            ((ax0, az0), (ax0, az1), (-1, 0), 17),
            ((ax1, az0), (ax1, az1), (1, 0), 23),
        ] {
            if lod.0 == 0 {
                body.add(dirt(a, b, o, (350, 220), APRON, earth, seed));
            }
        }
        let mut z = z1 + 700;
        while z < az1 {
            body.add(flat((ax0, z, ax1, z + 45), APRON + 6, s.concrete, 560));
            z += 1100;
        }
        for i in 0..if lod.0 == 0 { 12 } else { 0 } {
            let r = |k: u32| crate::stages::hash(i * 37 + k);
            let x = ax0 + 500 + (r(1) % (ax1 - ax0 - 1000) as u32) as i32;
            let z = z1 + 400 + (r(2) % (az1 - z1 - 900) as u32) as i32;
            body.add(stain(
                x,
                z,
                200 + (r(3) % 380) as i32,
                APRON + 8 + i as i32 % 3,
                (earth, 720),
                i,
            ));
        }
    }
    // The dormitory block.
    body.add(concrete_hall_slits(cx, s, p.hall_mm, h, p.gate_mm, |_| {
        None
    }));
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[2, 5],
        _ => &[1, 2, 3, 4, 5],
    };
    let (roof, hole_scars) = flat_roof(
        cx,
        s,
        (x0 + 300, z0 + 300, x1 - 300, z1 - 300),
        h,
        (2, 4),
        holes,
    );
    if !cx.bare {
        body.add(roof);
        scars.extend(hole_scars);
    }
    // Two rows of windows: the barracks' mark. Far off a few dark squares stay.
    let (first, row) = p.window_rows_mm;
    for (j, y) in [first, first + row].into_iter().enumerate() {
        let mut k = 0u32;
        let mut put = |body: &mut Mesh, at: (i32, i32), out: (i32, i32)| {
            k += 1;
            let broken =
                cx.wear > 0 && crate::stages::hash(k * 7 + j as u32) % 3 < u32::from(cx.wear);
            if lod.0 == 0 || (lod.0 == 1 && out != (-1, 0)) || (k % 2 == 1 && j == 1) {
                body.add(window(s, lod.0, (at.0, y, at.1), out, broken));
            }
        };
        // Only where the wall is flat and no buttress stands before it; the front face is the door's.
        for z in p.side_windows_mm {
            put(&mut body, (x1, z), (1, 0));
            if lod.0 < 2 {
                put(&mut body, (x0, z), (-1, 0));
            }
        }
        if j == 1 {
            put(&mut body, ((x0 + x1) / 2, z1), (0, 1));
        }
    }
    // The door canopy and steps.
    let xm = (x0 + x1) / 2;
    if !cx.bare && lod.0 == 0 {
        let g = p.gate_mm;
        body.add(block(
            [xm - g.0 / 2 - 300, g.1 + 340, z1],
            [xm + g.0 / 2 + 300, g.1 + 440, z1 + 900],
            s.dark,
            PLAIN,
        ));
        for i in 0..if lod.0 == 0 { 3 } else { 0 } {
            body.add(block(
                [xm - g.0 / 2 - 100, APRON, z1 + 100 + i * 250],
                [xm + g.0 / 2 + 100, APRON + 270 - i * 80, z1 + 350 + i * 250],
                s.concrete,
                880,
            ));
        }
    }
    // The mess wing under its saw-tooth roof.
    let mess_holes: &[(i32, i32)] = match cx.wear {
        0 => &[],
        1 => &[(1, 1)],
        _ => &[(0, 1), (1, 1), (2, 2)],
    };
    if cx.bare {
        body.add(block([mx0, 0, mz0], [mx1, eave / 2, mz1], s.plate, PLAIN));
    } else if lod.0 >= 2 {
        // Far off: the box and its three teeth.
        body.add(block([mx0, 0, mz0], [mx1, eave, mz1], s.plate, PLAIN));
        let len = (mz1 - mz0) / 3;
        for i in (0..3).filter(|i| cx.wear < 2 || *i == 0) {
            let z = mz0 + len * i;
            let y = eave + cx.c.veyran.tooth_rise_mm;
            body.add(prism(
                &[(mx0, z), (mx1, z), (mx1, z + len), (mx0, z + len)],
                eave,
                move |(_, pz)| if pz == z { y } else { eave },
                s.plate,
                900,
            ));
        }
    } else {
        let (m, sc) = plate_shed(cx, s, p.mess_mm, eave, 3, mess_holes);
        body.add(m);
        scars.extend(sc);
    }
    if !cx.bare {
        let (cxm, czm) = (mx1 - 500, mz0 + 500);
        let top = if cx.wear >= 2 {
            eave + 700
        } else {
            eave + 1700
        };
        body.add(tube(
            [cxm, eave, czm],
            [cxm, top, czm],
            170,
            150,
            if lod.0 >= 1 { 4 } else { 8 },
            s.dark,
            PLAIN,
        ));
        anchors.push(("fx_chimney_0".into(), [cxm, top + 300, czm]));
    }
    // Roof fittings: the stair head and vents.
    if !cx.bare && cx.wear < 2 && lod.0 < 2 {
        body.add(block(
            [x0 + 500, h, z0 + 500],
            [x0 + 1900, h + 900, z0 + 2000],
            s.concrete,
            900,
        ));
        body.add(block(
            [x0 + 420, h + 900, z0 + 420],
            [x0 + 1980, h + 1040, z0 + 2080],
            s.dark,
            PLAIN,
        ));
        if lod.0 == 0 {
            for z in [z0 + 3100, z0 + 5200] {
                body.add(vent(cx, s, [x0 + 700, h, z], 550, 450));
            }
            body.add(ladder(cx, s, x1, z0 + 500, h, 1));
        }
    }
    // The watch tower.
    let (t, top) = tower(cx, s);
    if !cx.bare {
        body.add(t);
        if cx.wear < 2 {
            anchors.push(("light_flood_0".into(), top));
        }
        anchors.push(("light_door".into(), [xm, p.gate_mm.1 + 300, z1 + 500]));
        // The yard lamp on the door side, and the steam of the mess kitchen off a roof vent.
        // Arm and pole sizes are the lamp's shape. The steam sits over the first mess-side roof vent below.
        let (lx, lz, lh) = p.yard_lamp_mm;
        body.add(tube([lx, 0, lz], [lx, lh, lz], 60, 45, 4, s.dark, PLAIN));
        body.add(block(
            [lx, lh - 80, lz - 90],
            [lx + 420, lh + 40, lz + 90],
            s.dark,
            PLAIN,
        ));
        if cx.wear < 2 {
            anchors.push(("light_flood_1".into(), [lx + 300, lh - 100, lz]));
            anchors.push(("fx_steam_0".into(), [x0 + 700, h + 900, z0 + 3100]));
        }
    }
    // The yard: concrete blast walls at the front corners, a flag staff, kit.
    for x in [ax0 + 500, ax1 - 500] {
        body.add(block(
            [x - 200, 0, az1 - 2200],
            [x + 200, 1100, az1 - 300],
            s.concrete,
            900,
        ));
    }
    // Yard clutter: drums at the tower's foot, a cable tray along the dormitory and stacked crates.
    if !cx.bare && lod.0 == 0 {
        let ((bx, bz), (kx, kz)) = (p.barrels_at_mm, p.crates_at_mm);
        body.add(barrel_pile(cx.k, lod).moved([bx, APRON, bz]));
        body.add(crate_pile(cx.k, lod).moved([kx, APRON, kz]));
        // The tray hugs the dormitory wall: only its run is data.
        let (tray0, tray1) = p.cable_tray_z_mm;
        body.add(block(
            [x1 + 60, APRON, tray0],
            [x1 + 260, APRON + 90, tray1],
            s.dark,
            850,
        ));
    }
    if !cx.bare && lod.0 == 0 {
        body.add(tube(
            [1700, APRON, 4200],
            [1700, 4200, 4200],
            60,
            40,
            4,
            s.dark,
            PLAIN,
        ));
        if lod.0 == 0 {
            body.add(crate_pile(cx.k, lod).moved([2300, APRON, 2200]));
            body.add(barrel_pile(cx.k, lod).moved([1800, APRON, 3500]));
            // Benches beside the mess wing.
            for z in [1900, 2700] {
                body.add(block(
                    [900, APRON + 320, z],
                    [1900, APRON + 420, z + 300],
                    s.plate,
                    900,
                ));
                for x in [950, 1750] {
                    body.add(block(
                        [x, APRON, z + 60],
                        [x + 100, APRON + 320, z + 240],
                        s.dark,
                        PLAIN,
                    ));
                }
            }
        }
    }
    // Team: a few large slanted stencil bands, upright first (the build card looks at them), then the roof edge and
    // one painted bay in the yard.
    let mut cands = Vec::new();
    let c = cx.c.veyran.chamfer_mm;
    if !cx.bare {
        let (y, o) = ((h - 900, h - 350), 30);
        let low = (eave - 800, eave - 250);
        for (a, b, y, out) in [
            ((x1 + o, z0 + c), (x1 + o, z1 - c), y, (1, 0)),
            ((x0 + c, z1 + o), (x1 - c, z1 + o), y, (0, 1)),
            ((x0 - o, z0 + c), (x0 - o, z1 - c), y, (-1, 0)),
            ((x1 - c, z0 - o), (x0 + c, z0 - o), y, (0, -1)),
            ((mx1 + 45, mz0 + 150), (mx1 + 45, mz1 - 150), low, (1, 0)),
        ] {
            cands.push(wall_band(a, b, y, out, team));
        }
        if cx.wear < 2 {
            let ((tx, tz), th) = (p.tower_at_mm, p.tower_h_mm);
            let y = (th + 250, th + 950);
            cands.push(wall_band(
                (tx - 800, tz - 870),
                (tx + 800, tz - 870),
                y,
                (0, -1),
                team,
            ));
            cands.push(wall_band(
                (tx + 870, tz - 800),
                (tx + 870, tz + 800),
                y,
                (1, 0),
                team,
            ));
        }
        // The roof edge: warning stripes on the parapet cap of the two long sides.
        let top = h + cx.c.veyran.parapet_mm + 150;
        for x in [x1 - 450, x0] {
            cands.push(edge_stripes(x, 450, (z0 + c, z1 - c), top, team));
        }
    }
    cands.push(bay((-2900, az1 - 1600), APRON + 20, team));
    if !cx.bare {
        cands.push(wall_band(
            (mx0 + 150, mz1 + 45),
            (mx1 - 150, mz1 + 45),
            (eave - 850, eave - 350),
            (0, 1),
            team,
        ));
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors,
        scars,
        hearts: vec![
            [xm, 0, (z0 + z1) / 2],
            [(mx0 + mx1) / 2, 0, (mz0 + mz1) / 2],
        ],
        roof_level: Some(h),
        volumes: vec![
            ([x0, 0, z0], [x1, h, z1]),
            ([mx0, 0, mz0], [mx1, eave, mz1]),
        ],
        ground: APRON,
        standing: Mesh::new(),
        rubble: vec![s.concrete, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
        mount: None,
    }
}
