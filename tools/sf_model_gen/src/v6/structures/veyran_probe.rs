//! The two Veyran probes (WP11.14v0): a concrete hall with its gantry on the vehicle factory record and a plate shed
//! on the barracks record, made of [`super::veyran`] and the yard pieces. Not part of the set; they exist so the
//! shells are seen and tested in every state before the seven Veyran structures are built on them. Positions are
//! recipe (as in `probe.rs`).

use crate::kit::{Mesh, P, PLAIN};
use crate::v6::kit::props::{barrel_pile, crate_pile};
use crate::v6::props::geo::block;

use super::pieces::{machine, tank};
use super::veyran::{
    Skin, concrete_hall, flat_roof, ladder, lattice_gantry, plate_shed, tooth_y, vent,
};
use super::yard::{dirt, flat, pipe_run, stain};
use super::{Built, Ctx, Faction, Structure};

/// The concrete hall with a flat plate roof and a lattice gantry over its yard.
pub const HALL: Structure = Structure {
    faction: Faction::Veyran,
    record: "vehicle_factory",
    build: hall,
};

/// The saw-tooth plate shed.
pub const SHED: Structure = Structure {
    faction: Faction::Veyran,
    record: "barracks",
    build: shed,
};

/// A concrete apron with joints, stains and a worn earth edge.
fn apron(cx: &Ctx, s: Skin, (x0, z0, x1, z1): (i32, i32, i32, i32)) -> Mesh {
    let mut m = block([x0, 0, z0], [x1, 80, z1], s.concrete, 780);
    if cx.lod.0 >= 2 {
        return m;
    }
    let earth = cx.pal.mat("st_earth");
    for (a, b, o, seed) in [
        ((x0, z1), (x1, z1), (0, 1), 3),
        ((x0, z0), (x0, z1), (-1, 0), 5),
        ((x1, z0), (x1, z1), (1, 0), 9),
    ] {
        m.add(dirt(a, b, o, (450, 250), 80, earth, seed));
    }
    let mut z = z0 + 2000;
    while z < z1 {
        m.add(flat((x0, z, x1, z + 50), 86, s.concrete, 600));
        z += 2000;
    }
    for i in 0..14 {
        let h = crate::stages::hash(i * 13 + 2);
        let x = x0 + 600 + (h % (x1 - x0 - 1200) as u32) as i32;
        let z = z0 + 600 + (crate::stages::hash(i * 29 + 5) % (z1 - z0 - 1200) as u32) as i32;
        let (mat, tone) = if i % 3 == 0 {
            (earth, 750)
        } else {
            (s.void, 1300)
        };
        m.add(stain(
            x,
            z,
            250 + (h % 400) as i32,
            90 + i as i32 % 3,
            (mat, tone),
            i,
        ));
    }
    m
}

/// A worn stencil mark on the apron: two bands with a gap, one panel.
fn stencil(x: i32, z: i32, w: i32, d: i32, team: crate::kit::Mat) -> Mesh {
    let mut m = flat((x, z, x + w, z + d * 3 / 5), 100, team, PLAIN);
    m.add(flat((x, z + d * 7 / 10, x + w, z + d), 100, team, PLAIN));
    m
}

fn pipes(cx: &Ctx, s: Skin, pts: &[P]) -> Mesh {
    pipe_run(&cx.c.yard.pipe, cx.lod, pts, s.dark)
}

/// The hall.
pub fn hall(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let lod = cx.lod;
    let rect = (-5000, -7200, 4600, 2400);
    let h = 5600;
    let mut body = apron(cx, s, (-5300, -7350, 5300, 7350));
    body.add(concrete_hall(cx, s, rect, h, (4000, 4000)));
    let holes: &[i32] = match cx.wear {
        0 => &[],
        1 => &[5, 10],
        _ => &[1, 4, 5, 8, 9, 10],
    };
    let inner = (-4550, -6750, 4150, 1950);
    let (roof, scars) = flat_roof(cx, s, inner, h, (3, 4), holes);
    // The roof is not on yet while the walls go up.
    if !cx.bare {
        body.add(roof);
    }
    let fit = !cx.bare && cx.wear < 2 && lod.0 < 2;
    if fit {
        // Roof plant: a raised monitor, vents, a duct, a hatch.
        body.add(block(
            [-3900, h, -5900],
            [-900, h + 700, -3900],
            s.plate,
            900,
        ));
        body.add(block(
            [-4050, h + 700, -6050],
            [-750, h + 860, -3750],
            s.dark,
            PLAIN,
        ));
        for i in 0..5 {
            let x = -3700 + i * 580;
            body.add(block(
                [x, h + 120, -3900],
                [x + 420, h + 540, -3870],
                s.void,
                PLAIN,
            ));
        }
        for (x, z) in [(1700, -5300), (3100, -5300), (3100, -3600)] {
            body.add(vent(cx, s, [x, h, z], 800, 800));
        }
        body.add(pipes(
            cx,
            s,
            &[
                [-900, h + 350, -4800],
                [700, h + 350, -4800],
                [700, h + 350, -900],
                [700, h, -900],
            ],
        ));
        body.add(block([2100, h, -900], [3300, h + 220, 300], s.dark, PLAIN));
    }
    if !cx.bare {
        body.add(ladder(cx, s, 4600, -900, h + 500, 1));
        body.add(pipes(
            cx,
            s,
            &[
                [4850, 0, -5200],
                [4850, 4300, -5200],
                [4850, 4300, -2500],
                [4550, 4300, -2500],
            ],
        ));
        body.add(pipes(
            cx,
            s,
            &[
                [5150, 0, -4800],
                [5150, 3000, -4800],
                [5150, 3000, -2900],
                [4600, 3000, -2900],
            ],
        ));
        body.add(
            machine(cx.k, &cx.c.pieces.machine, lod, s.plate)
                .turned_y(1)
                .moved([5100, 80, -1200]),
        );
        if lod.0 < 2 {
            body.add(
                tank(cx.k, &cx.c.pieces.tank, lod, s.plate)
                    .turned_y(1)
                    .moved([-5300, 80, -3600]),
            );
        }
        if lod.0 == 0 {
            body.add(crate_pile(cx.k, lod).moved([-4600, 80, 3900]));
            body.add(barrel_pile(cx.k, lod).moved([4000, 80, 3700]));
        }
    }
    body.add(lattice_gantry(
        cx,
        s,
        (-4600, 4600),
        5300,
        5200,
        1500,
        cx.wear >= 2,
    ));
    // Team: worn stencil plates on the roof, the front parapet band and the apron.
    let team = cx.pal.team();
    let plate = |x0: i32, z0: i32, x1: i32, z1: i32, y: i32| flat((x0, z0, x1, z1), y, team, PLAIN);
    let mut cands = Vec::new();
    if !cx.bare {
        for &(x0, z0, x1, z1) in &[
            (-4000, -2900, -2900, 1300),
            (-2500, -2900, -1400, 1300),
            (1500, -2900, 2600, -1300),
        ] {
            cands.push(plate(x0, z0, x1, z1, h + 45));
        }
        for x in [-3500, 2500] {
            let mut m = block([x, h + 80, 2400], [x + 900, h + 420, 2425], team, PLAIN);
            if cx.wear >= 2 {
                m = Mesh::new();
                m.add(plate(x, 3000, x + 900, 3900, 100));
            }
            cands.push(m);
        }
    }
    for x in [-5100, -3600, 2600, 4200] {
        cands.push(stencil(x, 5900, 900, 1300, team));
    }
    for x in [-1900, 800] {
        cands.push(stencil(x, 3000, 1100, 1400, team));
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors: vec![
            ("fx_smoke_0".into(), [3100, h + 1300, -3600]),
            ("light_gate".into(), [0, 4600, 2800]),
        ],
        scars,
        hearts: vec![[-200, 0, -2400]],
        roof_level: Some(h),
        volumes: vec![([rect.0, 0, rect.1], [rect.2, h, rect.3])],
        ground: 80,
        standing: Mesh::new(),
        rubble: vec![s.concrete, s.concrete, s.plate, s.dark],
        frames: Vec::new(),
    }
}

/// The shed.
pub fn shed(cx: &Ctx) -> Built {
    let s = Skin::new(cx, cx.pal);
    let lod = cx.lod;
    let rect = (-3200, -5200, 2800, 1600);
    let (eave, teeth) = (3300, 3);
    let mut body = apron(cx, s, (-3350, -5400, 3350, 5400));
    let holes: &[(i32, i32)] = match cx.wear {
        0 => &[],
        1 => &[(2, 0), (0, 2)],
        _ => &[(2, 0), (2, 1), (1, 1), (1, 2), (0, 0), (0, 2)],
    };
    let (shell, scars) = plate_shed(cx, s, rect, eave, teeth, holes);
    body.add(shell);
    let rise = cx.c.veyran.tooth_rise_mm;
    if !cx.bare {
        body.add(ladder(cx, s, -3200, -2000, eave, -1));
        body.add(pipes(
            cx,
            s,
            &[
                [2950, 0, -4600],
                [2950, 2900, -4600],
                [2950, 2900, -600],
                [2950, 0, -600],
            ],
        ));
        body.add(pipes(
            cx,
            s,
            &[
                [3150, 1500, -4600],
                [3150, 1500, -2200],
                [2800, 1500, -2200],
            ],
        ));
        if cx.wear < 2 {
            body.add(vent(cx, s, [3200, 80, -3400], 700, 1800));
            body.add(tube_stack(s, [-2000, eave, -4600], 2900));
        }
        body.add(
            machine(cx.k, &cx.c.pieces.machine, lod, s.plate)
                .turned_y(1)
                .moved([3250, 80, -200]),
        );
        if lod.0 < 2 {
            body.add(tank(cx.k, &cx.c.pieces.tank, lod, s.plate).moved([-1800, 80, 3200]));
        }
        if lod.0 == 0 {
            body.add(crate_pile(cx.k, lod).moved([2300, 80, 2900]));
            body.add(barrel_pile(cx.k, lod).moved([2000, 80, 4600]));
        }
    }
    let team = cx.pal.team();
    let mut cands = Vec::new();
    if !cx.bare {
        let len = (rect.3 - rect.1) / teeth;
        for k in 0..teeth {
            if holes.contains(&(k, 1)) {
                continue;
            }
            let (z0, z1) = (rect.1 + len * k + 500, rect.1 + len * k + 1400);
            let y = |z: i32| tooth_y(rect, teeth, eave, rise, k, z) + 70;
            let mut m = Mesh::new();
            let q = [
                [-1900, y(z0), z0],
                [1500, y(z0), z0],
                [1500, y(z1), z1],
                [-1900, y(z1), z1],
            ];
            m.face(&q, team, [0, 1, 0]);
            cands.push(m);
        }
    }
    for x in [-3100, -1800, 800, 2200] {
        cands.push(stencil(x, 4200, 800, 1200, team));
    }
    Built {
        fixtures: Vec::new(),
        body,
        team: cands,
        anchors: vec![
            ("fx_smoke_0".into(), [-2000, eave + 3100, -4600]),
            ("light_door".into(), [-200, 2900, 2100]),
        ],
        scars,
        hearts: vec![[-200, 0, -1800]],
        roof_level: Some(eave + rise / 2),
        volumes: vec![([rect.0, 0, rect.1], [rect.2, eave, rect.3])],
        ground: 80,
        standing: Mesh::new(),
        rubble: vec![s.plate, s.plate, s.concrete, s.dark],
        frames: Vec::new(),
    }
}

/// An exhaust stack through a roof with a crimson ring and a cap.
fn tube_stack(s: Skin, [x, y, z]: P, h: i32) -> Mesh {
    use crate::v6::props::geo::tube;
    let mut m = tube([x, y, z], [x, y + h, z], 260, 220, 8, s.dark, PLAIN);
    m.add(tube(
        [x, y + h - 500, z],
        [x, y + h - 380, z],
        270,
        270,
        8,
        s.trim,
        PLAIN,
    ));
    m.add(tube(
        [x, y + h, z],
        [x, y + h + 160, z],
        320,
        300,
        8,
        s.plate,
        PLAIN,
    ));
    m
}
