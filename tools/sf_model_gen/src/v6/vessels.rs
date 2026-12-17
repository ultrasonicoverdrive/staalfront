//! The vessels of set v6 (WP11.12k): the Veyran gunboat and the neutral ferry, built from the vehicle kit after their
//! concept art. A vessel's lowest point is the waterline, `Y = 0`.
//!
//! * The gunboat: a long wedge hull with a pointed bow, a faceted two-tier bridge with tinted windows and a lattice
//!   mast, a forward turret with a long gun (the `turret` node with its `barrel` and `muzzle`, as in set v5) and a
//!   fixed aft mount, rails, bollards, a life raft, a red band on the transom and thin diagonal team bands.
//! * The ferry: a barge with raised sides, a wooden deck with plank lines, a ramp at each end held by chains between
//!   two posts, a two-storey wheelhouse on one side with portholes, doors, a roof rail, a stair and a mast, and cargo
//!   (crates, barrels, a chest). No player colour.
//!
//! Numbers are in `assets/design/model_paint_vehicle.ron` (`hulls`, by stem); the recipes say where a piece sits.

use super::kit::{VehicleConfig, plain_box, plates, stowage};
use super::tracked::{lod_stripes, window_x, window_z};
use super::wheeled::Builder;
use crate::kit::{
    Lod, Mesh, Model, Node, chamfer_rect, extrude_z1, frame, hatch, lathe, lathe_x, lathe_z, loft,
    railing, seam_top,
};
use crate::models::{both_sides, team_strip, wedge};
use crate::palette::{Palette, slot::*};
use crate::units::Style;

/// The two stems.
pub const STEMS: [&str; 2] = ["veyran_gunboat", "neutral_ferry"];

/// The model of a stem of [`STEMS`].
///
/// # Panics
/// For any other stem.
pub fn model(stem: &str) -> Model {
    assert!(STEMS.contains(&stem), "{stem} is not a vessel of set v6");
    let k = VehicleConfig::shipped();
    let pal = Palette::shipped();
    let look = k.hull(stem).clone();
    let (faction, style) = if stem == "veyran_gunboat" {
        ("veyran", Style::Angular)
    } else {
        ("neutral", Style::Round)
    };
    let mats = if faction == "neutral" {
        pal.materials(faction)
    } else {
        pal.materials_with_stowage(faction)
    };
    Model::new(stem, mats, |lod| {
        let b = Builder {
            k: &k,
            look: &look,
            style,
            neutral: faction == "neutral",
            lod,
        };
        if stem == "veyran_gunboat" {
            gunboat(&b)
        } else {
            ferry(&b)
        }
    })
}

/// The painted vessel: the model painted with the shipped painter config and the kit's vehicle layers.
pub fn vehicle(stem: &str) -> crate::Vehicle {
    let kit = VehicleConfig::shipped();
    let model = model(stem);
    let cfg = crate::paint::Config::shipped()
        .for_model(&model.stem)
        .with_vehicle_look(&model.stem, kit.paint);
    let painted = crate::paint::paint_named(&model, &cfg, &model.stem);
    crate::Vehicle { model, painted }
}

/// Bollards along a line of `x` at `z`: short round posts with a flared head. Level 0.
fn bollards(lod: Lod, xs: &[i32], y: i32, z: i32) -> Mesh {
    let mut m = Mesh::new();
    if lod.has(0) {
        for &x in xs {
            m.add(
                lathe(
                    &[(90, 0), (90, 230), (130, 290)],
                    8,
                    &[METAL],
                    Some(METAL),
                    None,
                )
                .moved([x, y, z]),
            );
        }
    }
    m
}

/// A turned lattice mast `h` high at `at` with two yardarms and a radar bar on top (levels 0 and 1; the pole alone in
/// level 2, it sets the height).
fn mast(lod: Lod, at: [i32; 3], h: i32, radar: bool) -> Mesh {
    let mut m = lathe(&[(50, 0), (36, h)], 4, &[METAL], Some(METAL), None);
    if lod.has(1) {
        m.add(plain_box(
            [-30, h * 55 / 100, -330],
            [30, h * 55 / 100 + 50, 330],
            METAL,
        ));
        m.add(plain_box(
            [-30, h * 80 / 100, -220],
            [30, h * 80 / 100 + 40, 220],
            METAL,
        ));
        if radar {
            m.add(plain_box(
                [-60, h * 30 / 100, -40],
                [60, h * 30 / 100 + 380, 40],
                PAINT2,
            ));
        }
    }
    m.moved(at)
}

// ---- The gunboat -----------------------------------------------------------------------------

fn gunboat(b: &Builder) -> Vec<Node> {
    let (k, lod, l) = (b.k, b.lod, b.look);
    let deck = l.dim("deck");
    let hz = l.dim("deck_half_z");
    // The hull: the wedge of its length with the pointed bow; the waterline band is the dark paint.
    let hull_rings = vec![
        (wedge(8200, 5000, 3600, 1000), -450),
        (wedge(8800, 5400, 3500, 1500), 0),
        (wedge(9000, 5600, 3400, 2300), 900),
        (wedge(9000, 5600, 3400, hz), deck),
    ];
    let mut hull = b.lofted(hull_rings, &[PAINT2, PAINT, PAINT], Some(PAINT));
    // Thin worn team stripes across the foredeck and the afterdeck, each up to the narrowing bow.
    let stern = l.dim("stern_x");
    let edge = |x: i32| hz - (x - 5600).max(0) * (hz / 2) / 3400;
    for (x0, x1) in lod_stripes(l.stripes("deck"), lod) {
        let half = edge(x1) - 220;
        hull.add(team_strip([x0, deck, -half], [x1, deck + 16, half], lod));
    }
    // Deck plates and hatches.
    if lod.has(0) {
        for (x, z) in [(-4600, 900), (-4600, -900), (1000, 800), (7600, 0)] {
            hull.add(hatch([x, deck, z], 280, 8, PAINT2));
        }
        hull.add(plates::armour_plate(
            k,
            lod,
            [6600, deck, -420],
            [7300, deck + 50, 420],
            PAINT2,
        ));
        for i in 0..4 {
            hull.add(seam_top(
                [2200 + i * 700, deck, -900],
                [2200 + i * 700, deck, 900],
                30,
                10,
                METAL,
            ));
        }
    }
    // The bridge: two tiers, a sloped front, a deep window band on both, a roof with a searchlight and a mast.
    let bx = l.dim("bridge_x");
    let (t1, t2) = (deck + 700, deck + 1300);
    let tiers = if lod.has(1) {
        vec![
            (wedge(1700, 800, 800, 1500), deck),
            (wedge(1700, 800, 800, 1500), t1),
            (wedge(1250, 520, 650, 1050), t2),
        ]
    } else {
        vec![
            (wedge(1700, 800, 800, 1500), deck),
            (wedge(1250, 520, 650, 1050), t2),
        ]
    };
    let bands = vec![PAINT; tiers.len() - 1];
    hull.add(loft(&tiers, &bands, Some(PAINT), None).moved([bx, 0, 0]));
    // Tinted windows: a band round the lower tier front and sides, a second round the upper tier.
    let wf = |x: i32, y: (i32, i32), z: (i32, i32)| window_x(Style::Angular, lod, x, y, z);
    hull.add(wf(bx + 1600, (deck + 250, deck + 620), (-620, -60)));
    hull.add(wf(bx + 1600, (deck + 250, deck + 620), (60, 620)));
    hull.add(both_sides(window_z(
        Style::Angular,
        lod,
        1500,
        (bx - 1400, bx + 500),
        (deck + 250, deck + 620),
    )));
    hull.add(wf(bx + 1170, (t1 + 120, t2 - 100), (-480, -40)));
    hull.add(wf(bx + 1170, (t1 + 120, t2 - 100), (40, 480)));
    hull.add(both_sides(window_z(
        Style::Angular,
        lod,
        1050,
        (bx - 950, bx + 420),
        (t1 + 120, t2 - 120),
    )));
    // A door in the lower tier's side with a porthole, as in the concept.
    if lod.has(0) {
        hull.add(both_sides(plain_box(
            [bx + 600, deck + 40, 1500],
            [bx + 1100, deck + 620, 1514],
            METAL,
        )));
        hull.add(both_sides(
            lathe_z(&[(70, 0), (70, 24)], 8, &[METAL], Some(PAINT), None)
                .toned(520)
                .moved([bx + 850, deck + 420, 1514]),
        ));
    }
    let roof = t2;
    // Team: a band across each tier's roof, diagonal bands down the lower tier's side.
    for (x0, x1) in lod_stripes(l.stripes("bridge"), lod) {
        hull.add(team_strip(
            [bx + x0, roof, -640],
            [bx + x1, roof + 16, 640],
            lod,
        ));
    }
    // The roof: a searchlight on a pedestal, a funnel-like vent, antennas and the mast.
    if lod.has(0) {
        hull.add(
            lathe(&[(110, 0), (110, 200)], 8, &[METAL], Some(METAL), None).moved([
                bx + 650,
                roof,
                0,
            ]),
        );
        hull.add(
            lathe_x(&[(170, 0), (190, 260)], 8, &[METAL], Some(ACCENT), None).moved([
                bx + 650,
                roof + 330,
                0,
            ]),
        );
    }
    hull.add(mast(lod, [bx - 250, roof, 0], l.dim("mast_h"), true));
    hull.add(stowage::antenna(k, lod, [bx - 900, roof, 480], 1500));
    hull.add(stowage::antenna(k, lod, [bx - 900, roof, -480], 1000));
    // A crate and a life raft on the bridge's side, a vent box on the afterdeck, a ladder.
    if lod.has(1) {
        hull.add(plain_box(
            [bx - 900, deck + 750, 1500],
            [bx - 450, deck + 1150, 1760],
            STOWAGE,
        ));
        hull.add(
            lathe_x(
                &[(240, 0), (270, 140), (270, 900), (240, 1040)],
                lod.segs(8),
                &[PAINT, PAINT, PAINT],
                Some(PAINT),
                Some(PAINT),
            )
            .moved([bx + 300, deck + 520, 1780]),
        );
    }
    // The aft mount: a faceted gun house on its platform with a short fixed barrel.
    let ax = l.dim("aft_x");
    hull.add(gun_house(lod, [ax, deck, 0], 640, 520));
    if lod.has(1) {
        hull.add(
            lathe_x(
                &[(100, 0), (100, 900), (130, 960), (130, 1200)],
                lod.segs(8),
                &[METAL],
                Some(METAL),
                None,
            )
            .moved([ax + 400, deck + 470, 0]),
        );
    }
    // A box on the afterdeck (the engine hatch), bollards, rails, anchor winch, a crimson band at the transom.
    if lod.has(0) {
        hull.add(plain_box(
            [-8000, deck, -700],
            [-6700, deck + 380, 700],
            PAINT2,
        ));
        for (x0, x1) in [(-8600, -5200), (2000, 5400)] {
            for s in [-1, 1] {
                hull.add(railing(
                    [x0, deck, s * (hz - 70)],
                    [x1, deck, s * (hz - 70)],
                    500,
                    9,
                    METAL,
                ));
            }
        }
        let xs = [-8800, -6000, 1600, 5200];
        hull.add(bollards(lod, &xs, deck, hz - 200));
        hull.add(bollards(lod, &xs, deck, -hz + 200));
        hull.add(
            lathe(&[(220, 0), (220, 360)], 8, &[METAL], Some(PAINT2), None).moved([6200, deck, 0]),
        );
        hull.add(plain_box(
            [7000, deck, -300],
            [7500, deck + 240, 300],
            METAL,
        ));
    }
    if lod.has(1) {
        hull.add(plain_box(
            [stern - 30, 950, -hz + 30],
            [stern + 20, deck, hz - 30],
            ACCENT,
        ));
    }
    // The diagonal team bands on the hull's side (the straight part of the side) and an accent line along it.
    let sz = (2300 + hz) / 2 + 30;
    for (x0, x1) in l.stripes("side") {
        hull.add(both_sides(super::tracked::side_band(
            lod,
            (*x0, x1 - x0, 500),
            (960, deck - 30),
            sz,
        )));
    }
    if lod.has(0) {
        hull.add(both_sides(plain_box(
            [-8600, 880, 2300 + 40],
            [5200, 940, 2300 + 54],
            PAINT2,
        )));
    }
    // The turret and its gun: the node tree of set v5 (`turret` at the forward mount, `barrel`, `muzzle`).
    let tw = |wedges: &[(Vec<[i32; 2]>, i32)]| {
        let bands = vec![PAINT; wedges.len() - 1];
        b.lofted(wedges.to_vec(), &bands, Some(PAINT))
    };
    let mut turret = tw(&[
        (wedge(1050, 500, 700, 860), 0),
        (wedge(1000, 480, 650, 800), 260),
        (wedge(850, 400, 500, 600), 600),
    ]);
    for (x0, x1) in lod_stripes(l.stripes("turret"), lod) {
        turret.add(team_strip([x0, 602, -540], [x1, 616, 540], lod));
    }
    if lod.has(1) {
        // The gun mantlet and the shield plates down the sides.
        turret.add(plain_box([850, 150, -300], [1060, 560, 300], PAINT2));
        for s in [-1, 1] {
            let (z0, z1) = if s > 0 { (850, 880) } else { (-880, -850) };
            turret.add(plain_box([-600, 140, z0], [500, 420, z1], PAINT2));
        }
    }
    if lod.has(0) {
        turret.add(hatch([-350, 600, 0], 200, 8, PAINT2));
        turret.add(stowage::cupola(k, lod, [-380, 590, 260]).moved([0, 0, 0]));
    }
    let mut barrel_mesh = lathe_x(
        &if lod.has(1) {
            l.barrel.clone()
        } else {
            let r = l.barrel.iter().map(|p| p.0).max().unwrap_or(140);
            vec![(r, 0), (r, l.muzzle_x)]
        },
        lod.segs(l.barrel_segs),
        &[METAL],
        Some(METAL),
        None,
    );
    if lod.has(1) {
        barrel_mesh.add(plain_box([2300, -190, -190], [2640, 190, 190], METAL));
    }
    let barrel = Node::part("barrel", [800, 300, 0], barrel_mesh)
        .child(Node::empty("muzzle", [l.muzzle_x, 0, 0]));
    let turret = Node::part("turret", [4000, deck, 0], turret).child(barrel);
    vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
}

/// A faceted gun house of wedges `w` long half and `h` high, centre at `at`, on a round ring (levels 0 and 1).
fn gun_house(lod: Lod, at: [i32; 3], w: i32, h: i32) -> Mesh {
    let mut m = Mesh::new();
    let rings = vec![
        (wedge(w + 360, w / 2 + 120, w / 2, w + 160), 0),
        (
            wedge(w + 300, w / 2 + 100, w / 2 - 20, w + 120),
            h * 55 / 100,
        ),
        (wedge(w + 80, w / 2, w / 2 - 60, w - 120), h + 40),
    ];
    let rings = if lod.has(1) {
        rings
    } else {
        vec![rings[0].clone(), rings[2].clone()]
    };
    let bands = vec![PAINT; rings.len() - 1];
    m.add(loft(&rings, &bands, Some(PAINT), None));
    if lod.has(1) {
        m.add(plain_box(
            [w / 2 + 330, h / 5, -w / 3],
            [w / 2 + 500, h * 4 / 5, w / 3],
            PAINT2,
        ));
    }
    m.moved(at)
}

// ---- The ferry -------------------------------------------------------------------------------

fn ferry(b: &Builder) -> Vec<Node> {
    let (k, lod, l) = (b.k, b.lod, b.look);
    let deck = l.dim("deck");
    let top = l.dim("bulwark_top");
    let (hx, hz) = (l.dim("half_x"), l.dim("half_z"));
    let c = |v: i32| lod.bevel(v);
    // The hull: a barge with raised sides (open on top), a blunt rounded end; the dark band is below the water.
    let hull_ring = |inset: i32, x_grow: i32, z_grow: i32| {
        chamfer_rect(hx - inset + x_grow, hz - inset + z_grow, c(1700))
    };
    let rings = vec![
        (hull_ring(0, -900, -850), -350),
        (hull_ring(0, -500, -450), 0),
        (hull_ring(0, 0, 0), 700),
        (hull_ring(0, 0, 0), deck),
        (hull_ring(0, 0, 0), top),
    ];
    let mut hull = if lod.has(1) {
        loft(&rings, &[PAINT2, PAINT2, PAINT, PAINT], None, None)
    } else {
        loft(&[rings[0].clone(), rings[4].clone()], &[PAINT], None, None)
    };
    hull.add(frame(
        &hull_ring(0, 0, 0),
        &hull_ring(110, 0, 0),
        top - 40,
        top,
        PAINT2,
    ));
    // Inside: the bulwark's inner wall and the wooden deck.
    if lod.has(1) {
        let inner = vec![
            (hull_ring(110, 0, 0), deck),
            (hull_ring(110, 0, 0), top - 40),
        ];
        hull.add(super::tracked::flipped(loft(&inner, &[PAINT], None, None)));
    }
    let mut floor = Mesh::new();
    let pts: Vec<[i32; 3]> = hull_ring(110, 0, 0)
        .iter()
        .map(|p| [p[0], deck, p[1]])
        .collect();
    floor.face(&pts, ACCENT, [0, 1, 0]);
    hull.add(floor.toned(780));
    if lod.has(0) {
        // Plank lines along the deck.
        for i in 0..14 {
            let z = -hz + 500 + i * ((2 * hz - 1000) / 13);
            hull.add(seam_top([-hx + 900, deck, z], [hx - 900, deck, z], 24, 8, ACCENT).toned(560));
        }
    }
    // The ramps at both ends: a plank deck sloping down to the water, with cheeks and two chains each.
    for sign in [-1, 1] {
        let edge = sign * (hx - 400);
        let tip = sign * (hx + 500);
        let ramp = [
            [edge, deck + 20],
            [tip, deck - 420],
            [tip, deck - 330],
            [edge, deck + 110],
        ];
        let mut pts = ramp.to_vec();
        if sign < 0 {
            pts.reverse();
        }
        hull.add(extrude_z1(&pts, -(hz - 1050), hz - 1050, ACCENT));
        if lod.has(1) {
            for s in [-1, 1] {
                let z = s * (hz - 1050);
                let mut cheek = [
                    [edge, deck + 110],
                    [tip, deck - 330],
                    [tip, deck - 250],
                    [edge, deck + 190],
                ]
                .to_vec();
                if sign < 0 {
                    cheek.reverse();
                }
                hull.add(extrude_z1(&cheek, z - 40, z + 40, PAINT2));
            }
        }
        // The posts at the ramp's corners and the chain from each post's top to the ramp's tip.
        for s in [-1, 1] {
            let z = s * (hz - 600);
            let px = sign * (hx - 450);
            hull.add(plain_box(
                [px - 160, deck, z - 160],
                [px + 160, deck + 1250, z + 160],
                PAINT2,
            ));
            if lod.has(0) {
                hull.add(plain_box(
                    [px - 190, deck + 1250, z - 190],
                    [px + 190, deck + 1330, z + 190],
                    METAL,
                ));
                let tx = sign * (hx + 400);
                let (a, bb) = if sign > 0 { (px, tx) } else { (tx, px) };
                let (ya, yb) = if sign > 0 {
                    (deck + 1150, deck - 280)
                } else {
                    (deck - 280, deck + 1150)
                };
                hull.add(extrude_z1(
                    &[[a, ya], [bb, yb], [bb, yb + 50], [a, ya + 50]],
                    z - 25,
                    z + 25,
                    METAL,
                ));
            }
        }
    }
    // The wheelhouse on the +Z side: a lower cabin with doors and portholes, a roof rail, an upper bridge with
    // tinted windows all round, a roof, a mast with a crossbar and a lamp, a stair at the back.
    let wz = l.dim("house_z");
    let (lx, lz, lh) = (l.dim("house_hx"), l.dim("house_hz"), l.dim("house_h"));
    let up = deck + lh;
    let cabin = |hxx: i32, hzz: i32, y0: i32, y1: i32, cc: i32| {
        loft(
            &[
                (chamfer_rect(hxx, hzz, c(cc)), y0),
                (chamfer_rect(hxx, hzz, c(cc)), y1),
            ],
            &[PAINT],
            Some(PAINT2),
            None,
        )
    };
    let mut house = cabin(lx, lz, deck, up, 160);
    // The upper bridge, narrower, with a roof that overhangs.
    let (ux, uz, uh) = (l.dim("bridge_hx"), l.dim("bridge_hz"), l.dim("bridge_h"));
    house.add(cabin(ux, uz, up, up + uh, 140));
    house.add(loft(
        &[
            (chamfer_rect(ux + 160, uz + 160, c(100)), up + uh),
            (chamfer_rect(ux + 160, uz + 160, c(100)), up + uh + 90),
        ],
        &[PAINT2],
        Some(PAINT2),
        None,
    ));
    // Windows round the bridge (the right and the left wall are one window mirrored; the back too).
    let gl = |hh: i32| (up + 140, up + uh - hh);
    let mut win = window_x(Style::Angular, lod, ux, gl(120), (-uz + 150, -60));
    win.add(window_x(Style::Angular, lod, ux, gl(120), (60, uz - 150)));
    house.add(win.clone());
    house.add(win.turned_y(2));
    let sw = window_z(Style::Angular, lod, uz, (-ux + 220, ux - 220), gl(120));
    house.add(sw.clone());
    house.add(sw.mirrored_z());
    // Doors and portholes on the lower cabin's walls (the outer side +Z and the inner side -Z).
    if lod.has(0) {
        let z_out = lz;
        for (i, x) in [-lx + 400, lx - 1000].into_iter().enumerate() {
            let _ = i;
            for z in [z_out, -z_out] {
                let (z0, z1) = if z > 0 { (z, z + 14) } else { (z - 14, z) };
                house.add(plain_box(
                    [x, deck + 20, z0],
                    [x + 600, deck + 1150, z1],
                    METAL,
                ));
            }
        }
        for x in [-lx + 1300, -lx + 1800, lx - 1900, lx - 1500] {
            for z in [z_out, -z_out] {
                let ring =
                    lathe_z(&[(130, 0), (130, 30)], 8, &[METAL], Some(PAINT), None).toned(520);
                house.add(ring.moved([x, deck + 800, if z > 0 { z } else { z - 30 }]));
            }
        }
    }
    hull.add(house.moved([0, 0, wz]));
    // The rail round the lower cabin's roof, three sides; a stair up at the back.
    if lod.has(0) {
        let y = up;
        let (zl, zr) = (wz - lz, wz + lz);
        hull.add(railing([-lx, y, zr], [lx, y, zr], 700, 8, METAL));
        hull.add(railing([-lx, y, zl], [lx, y, zl], 700, 8, METAL));
        hull.add(railing([lx, y, zl], [lx, y, zr], 700, 6, METAL));
        // The stair: a sloped plate with a rail, up the lower cabin's back.
        let sx = -lx - 700;
        hull.add(extrude_z1(
            &[[sx, deck], [-lx, up], [-lx, up - 90], [sx + 120, deck]],
            wz + lz - 700,
            wz + lz - 280,
            METAL,
        ));
    }
    // The mast on the bridge roof: a pole, a crossbar and a lamp.
    let my = up + uh + 90;
    let mut mm = lathe(&[(40, 0), (30, 1400)], 4, &[METAL], Some(METAL), None);
    mm.add(plain_box([-30, 1000, -300], [30, 1060, 300], METAL));
    hull.add(mm.moved([ux - 300, my, wz]));
    if lod.has(0) {
        hull.add(
            lathe_z(&[(90, 0), (90, 90)], 8, &[METAL], Some(PAINT2), None).moved([
                ux - 200,
                my + 100,
                wz + uz - 250,
            ]),
        );
    }
    // The funnel behind the bridge.
    hull.add(
        lathe(
            &[(210, 0), (210, 900)],
            lod.segs(8),
            &[METAL],
            Some(RUBBER),
            None,
        )
        .moved([lx - 900, up, wz - lz + 500]),
    );
    // Cargo on the deck: crates, barrels, a bedroll and a chest, a winch drum, cleats on the bulwark.
    let (cx, cy, cz) = k.stowage.crate_box;
    let cargo_z = -hz + 1300;
    hull.add(b.crate_box([3400, deck, cargo_z]));
    hull.add(b.crate_box([3400, deck + cy, cargo_z + 30]));
    hull.add(b.crate_box([4400, deck, cargo_z - 100]));
    let _ = (cx, cz);
    for (i, x) in [5500, 6200].into_iter().enumerate() {
        let _ = i;
        hull.add(
            lathe(
                &[(280, 0), (300, 40), (300, 740), (280, 780)],
                lod.segs(16),
                &[PAINT3],
                Some(PAINT2),
                None,
            )
            .moved([x, deck, -hz + 1100]),
        );
    }
    hull.add(b.bedroll([3000, deck + 170, -hz + 2500]));
    hull.add(plain_box(
        [-hx + 2000, deck, -hz + 700],
        [-hx + 3000, deck + 480, -hz + 1400],
        PAINT2,
    ));
    if lod.has(0) {
        hull.add(plain_box(
            [-hx + 1990, deck + 480, -hz + 690],
            [-hx + 3010, deck + 520, -hz + 1410],
            METAL,
        ));
        let xs: Vec<i32> = (0..7).map(|i| -hx + 1400 + i * 3000).collect();
        hull.add(bollards(lod, &xs, deck, hz - 300));
        hull.add(bollards(lod, &xs, deck, -hz + 300));
        hull.add(
            lathe(
                &[(300, 0), (300, 600), (200, 660)],
                8,
                &[METAL, METAL],
                Some(METAL),
                None,
            )
            .moved([-hx + 1800, deck, wz - lz - 700]),
        );
    }
    let deck_node = deck;
    let turret = Node::empty("turret", [0, deck_node, 0]).child(Node::empty("barrel", [0, 0, 0]));
    vec![Node::part("hull", [0, 0, 0], hull).child(turret)]
}
