//! The wrecks of the wheeled vehicles (WP11.12n-6). Each is the living recipe's own body ([`crate::v6::wheeled`] with
//! `dead`: no tyres, black windows, no loose gear), without the player's colour and the stowage, leaning and sagging to
//! the left, a hole through the cab's roof and the engine hood, its doors hanging open, the right tyres flat and the
//! left ones burnt off their rims. No turret: nodes `hull` with the three fire anchors, like the harvester's.

use super::*;
use crate::kit::lathe_z;
use crate::palette::slot::{METAL, PAINT, RUBBER, STOWAGE, TEAM};
use crate::v6::wheeled::{self as living, Builder};

/// The stems, the order of the last six of [`super::STEMS`].
pub const STEMS: [&str; 6] = [
    "meridian_wreck_light_transport",
    "meridian_wreck_amphibious_transport",
    "meridian_wreck_repair_truck",
    "veyran_wreck_repair_truck",
    "veyran_wreck_transport_truck",
    "neutral_wreck_supply_truck",
];

/// The half-angle tangent of the lean to the left, how far the body dropped and how far the flat tyres are pressed in
/// (per cent of the radius).
const LEAN: (i32, i32) = (1, 26);
const SAG: i32 = 110;
const FLAT: i32 = 26;

/// Where one wheeled wreck is broken, in model space.
struct Broken {
    /// The door: from `x` to `x` (hinged at the front), from `y` to `y`, on the wall at `z`.
    door: (i32, i32, i32, i32, i32),
    /// The hole burnt through the cab's roof: its middle `(x, z)`, its radius and the roof's height.
    roof: ([i32; 2], i32, i32),
    /// The hole in the engine hood or deck: `x` from and to, half its width, its floor and its top.
    hood: (i32, i32, i32, i32, i32),
}

/// The living stem of a wreck's stem.
fn living_stem(stem: &str) -> String {
    stem.replace("_wreck_", "_")
}

fn broken(stem: &str) -> Broken {
    let kit = VehicleConfig::shipped();
    let living = living_stem(stem);
    let l = kit.hull(&living);
    let d = |n: &str| l.dim(n);
    let (kind, _, _) = living::parts_of(&living).expect("a wheeled stem");
    match kind {
        living::Kind::LightTransport => Broken {
            door: (
                d("cab_back") + 380,
                d("cab_back") + 950,
                900,
                d("belt_high"),
                d("belt_half"),
            ),
            roof: ([750, -250], 340, d("cab_roof")),
            hood: (
                d("screen_base") + 150,
                d("hood_front") - 100,
                480,
                d("belt_low"),
                d("belt_high") + 100,
            ),
        },
        living::Kind::AmphibiousTransport => Broken {
            door: (
                d("cab_back") + 560,
                d("cab_back") + 1250,
                d("rim") + 80,
                2080,
                d("hull_half_z") - 55,
            ),
            roof: ([1300, 0], 420, d("cab_roof")),
            hood: (
                d("cab_front") + 150,
                d("bow") - 250,
                620,
                d("rim") - 350,
                d("rim") + 100,
            ),
        },
        living::Kind::RepairTruck => Broken {
            door: (
                d("cab_back") + 150,
                d("cab_front") - 180,
                d("deck") + 60,
                d("cab_roof") - 560,
                1000,
            ),
            roof: ([750, -200], 340, d("cab_roof")),
            hood: (
                d("cab_front") + 220,
                d("front") - 280,
                420,
                d("hood_top") - 320,
                d("hood_top") + 60,
            ),
        },
        living::Kind::TransportTruck => Broken {
            door: (
                d("cab_back") + 180,
                d("cab_front") - 250,
                d("deck") + 60,
                d("cab_roof") - 620,
                1050,
            ),
            roof: ([d("cab_back") + 600, -150], 380, d("cab_roof")),
            hood: (
                d("cab_front") + 220,
                d("front") - 300,
                400,
                d("hood_top") - 320,
                d("hood_top") + 60,
            ),
        },
        living::Kind::SupplyTruck => Broken {
            door: (
                d("cab_back") + 150,
                d("cab_front") - 220,
                d("deck") + 60,
                d("cab_roof") - 480,
                1000,
            ),
            roof: (
                [(d("cab_back") + d("cab_front")) / 2 - 80, -150],
                360,
                d("cab_roof"),
            ),
            hood: (
                d("cab_front") + 220,
                d("front") - 250,
                340,
                d("hood_top") - 300,
                d("hood_top") + 60,
            ),
        },
    }
}

/// The three fire anchors: the cab, the engine and the smoke over it.
pub fn anchors(stem: &str) -> [P; 3] {
    let b = broken(stem);
    let ([x, z], _, roof) = b.roof;
    let (x0, x1, _, floor, top) = b.hood;
    let engine = [(x0 + x1) / 2, (floor + top) / 2, 0];
    [[x, roof + 60, z], engine, [engine[0], top + 350, 0]]
}

/// A door on the right side, swung out on its front hinge and hanging: the panel with its empty window, and the black
/// opening it left in the wall.
fn door(lod: Lod, b: &Broken, swing: (i32, i32), droop: (i32, i32)) -> Mesh {
    let (x0, x1, y0, y1, z) = b.door;
    let (w, h) = (x1 - x0, y1 - y0);
    let mut m = Mesh::new();
    let quad = |z: i32, x: (i32, i32), y: (i32, i32), out: i64| {
        let mut q = Mesh::new();
        q.face(
            &[[x.0, y.0, z], [x.1, y.0, z], [x.1, y.1, z], [x.0, y.1, z]],
            PAINT,
            [0, 0, out],
        );
        q
    };
    m.add(quad(z + 6, (x0, x1), (y0, y1), 1).toned(DARK));
    // The far level has the leaf as one face a side.
    let leaf = if lod.has(1) {
        let mut leaf = plain_box([-w, 0, 0], [0, h, 45], PAINT).toned(TORN);
        for (at, out) in [(52, 1), (-7, -1)] {
            leaf.add(quad(at, (-w + 90, -90), (h * 11 / 20, h - 80), out).toned(DARK));
        }
        leaf
    } else {
        quad(45, (-w, 0), (0, h), 1)
            .with(quad(0, (-w, 0), (0, h), -1))
            .toned(TORN)
    };
    m.add(
        leaf.turned(2, droop.0, droop.1)
            .turned(1, swing.0, swing.1)
            .moved([x1, y0, z + 14]),
    );
    m
}

/// The body without its tyres, as the wreck has it (before it leans).
fn body(stem: &str, lod: Lod) -> Mesh {
    let kit = VehicleConfig::shipped();
    let living_stem = living_stem(stem);
    let look = kit.hull(&living_stem).clone();
    let (kind, faction, style) = living::parts_of(&living_stem).expect("a wheeled stem");
    let mut builder = Builder {
        k: &kit,
        look: &look,
        style,
        neutral: faction == "neutral",
        lod,
        dead: true,
    };
    let mut m = match kind {
        living::Kind::LightTransport => builder.light_transport(),
        living::Kind::AmphibiousTransport => builder.amphibious_transport(),
        living::Kind::RepairTruck => builder.repair_truck(),
        living::Kind::TransportTruck => builder.transport_truck(),
        living::Kind::SupplyTruck => builder.supply_truck(),
    };
    // No player colour, and the loose gear burnt away.
    m.tris.retain(|t| t.mat != TEAM && t.mat != STOWAGE);

    let b = broken(stem);
    let ([rx, rz], rr, roof) = b.roof;
    let (x0, x1, hz, floor, top) = b.hood;
    let hood = [
        [x0, -hz],
        [x1, -hz * 3 / 4],
        [x1 - 90, hz * 2 / 3],
        [x0 + 60, hz],
    ];
    if lod.has(1) {
        m = m.cut(&hood, floor, top);
        // The walls stop under the hole's lowest rim, so nothing stands proud of the plate.
        m.add(lining(
            &hood,
            &[0, 1, 2, 3],
            (floor, floor + (top - floor) / 2),
            true,
        ));
        // The lid of the hood, thrown up and back over the cab.
        m.add(
            bent(
                [
                    [x0, top - 60, -hz],
                    [x0 - 40, top - 60, hz * 3 / 4],
                    [x0 + 260, top + 340, hz / 2],
                    [x0 + 330, top + 420, -hz * 2 / 3],
                ],
                [1, 1, 0],
                PAINT,
            )
            .toned(TORN),
        );
        open_hatch(&mut m, lod, ([rx, rz], rr, (3, 5)), roof, 40, true);
        if matches!(kind, living::Kind::SupplyTruck) {
            // Boards of the left side of the bed burnt through.
            let back = look.dim("back");
            let (deck, board) = (look.dim("deck"), look.dim("board_top"));
            let w = look.dim("bed_half_z");
            let gap = [
                [back + 500, -w - 80],
                [back + 1650, -w - 80],
                [back + 1350, -w + 90],
                [back + 800, -w + 90],
            ];
            m = m.cut(&gap, deck + 200, board + 80);
        }
        if matches!(kind, living::Kind::TransportTruck) {
            // The box burnt out through its roof.
            let cab = look.dim("cab_back");
            let box_top = look.dim("box_top");
            let hole = [
                [cab - 2100, -620],
                [cab - 650, -500],
                [cab - 800, 380],
                [cab - 1900, 600],
            ];
            m = m.cut(&hole, box_top - 420, box_top + 400);
            m.add(lining(
                &hole,
                &[0, 1, 2, 3],
                (box_top - 420, box_top - 10),
                true,
            ));
        }
    } else {
        let mut dark = Mesh::new();
        let pts: Vec<P> = hood.iter().map(|q| [q[0], top, q[1]]).collect();
        dark.face(&pts, PAINT, [0, 1, 0]);
        m.add(dark.toned(DARK));
        // The far level keeps the thrown lid, the highest thing on most of them.
        open_hatch(&mut m, lod, ([rx, rz], rr, (3, 5)), roof, 40, true);
    }
    m.add(door(lod, &b, (1, 2), (1, 24)));
    m.add(door(lod, &b, (1, 3), (-1, 14)).mirrored_z());
    m
}

/// The tyres: flat on the right, burnt off their rims on the left, with the rest of the rubber on the ground.
fn wheels(stem: &str, lod: Lod) -> Mesh {
    let kit = VehicleConfig::shipped();
    let living_stem = living_stem(stem);
    let look = kit.hull(&living_stem).clone();
    let (_, faction, style) = living::parts_of(&living_stem).expect("a wheeled stem");
    let builder = Builder {
        k: &kit,
        look: &look,
        style,
        neutral: faction == "neutral",
        lod,
        dead: false,
    };
    let (r, w) = look.tyre;
    let z_in = look.z_out - w;
    let press = r * FLAT / 100;
    // Pressed down on to the ground, the sidewalls bulging where they meet it.
    let mut m = builder.tyres(&look.axles).map(|[x, y, z]| {
        let y = (y - press).max(0);
        let bulge = if y < r / 4 {
            if z > z_in + w / 2 { 60 } else { -40 }
        } else {
            0
        };
        [x, y, z + bulge]
    });
    m.tris.retain(|t| t.normal() != [0, 0, 0]);
    let rim = r * 58 / 100;
    let mut left = Mesh::new();
    for (i, &x) in look.axles.iter().enumerate() {
        let disc = lathe_z(
            &[(rim, 0), (rim, w * 2 / 3)],
            lod.segs(8),
            &[METAL],
            Some(METAL),
            Some(METAL),
        );
        left.add(disc.moved([x, rim, z_in]));
        if lod.has(1) {
            // What is left of the tyre: a ragged ring of char and wire round the foot of the rim.
            let out = r + 30 + (i as i32 % 2) * 60;
            left.add(
                lathe(
                    &[(out, 0), (out - 110, 70)],
                    lod.segs(8),
                    &[RUBBER],
                    Some(RUBBER),
                    None,
                )
                .moved([x + (i as i32 - 1) * 40, 0, z_in + w / 2])
                .toned(600),
            );
        }
    }
    m.add(left.mirrored_z());
    {
        // Two plates on the ground at the burnt side; the far level keeps their tops, for the checker's `lod-size`.
        let z = look.z_out;
        for (at, turn, half) in [
            ([look.axles[0] + 650, 4, -z - 320], (1, 4), (330, 200)),
            (
                [look.axles[look.axles.len() - 1] - 500, 4, -z - 180],
                (-1, 3),
                (220, 150),
            ),
        ] {
            let o = vec![
                [half.0, -half.1],
                [half.0 * 2 / 3, half.1],
                [-half.0, half.1 * 3 / 4],
                [-half.0 * 3 / 4, -half.1 * 2 / 3],
            ];
            let plate = if lod.has(1) {
                loft(&[(o.clone(), 0), (o, 30)], &[PAINT], Some(PAINT), None)
            } else {
                let mut top = Mesh::new();
                let pts: Vec<P> = o.iter().map(|q| [q[0], 30, q[1]]).collect();
                top.face(&pts, PAINT, [0, 1, 0]);
                top
            };
            m.add(plate.turned(1, turn.0, turn.1).moved(at));
        }
    }
    m
}

/// The wreck of `stem` (one of [`STEMS`]), unpainted.
///
/// # Panics
/// For any other stem.
pub fn model(stem: &str) -> Model {
    let (_, faction, _) = living::parts_of(&living_stem(stem)).expect("a wheeled wreck");
    let pal = Palette::shipped();
    let mut materials = if faction == "neutral" {
        pal.materials(faction)
    } else {
        pal.materials_with_stowage(faction)
    };
    materials[2].name = "paint3".to_owned();
    let [cab, engine, smoke] = anchors(stem);
    Model::new(stem, materials, |lod| {
        let hull = body(stem, lod)
            .turned(0, -LEAN.0, LEAN.1)
            .moved([0, -SAG, 0])
            .with(wheels(stem, lod));
        vec![
            Node::part("hull", [0, 0, 0], hull)
                .child(Node::empty("fx_fire_turret", cab))
                .child(Node::empty("fx_fire_engine", engine))
                .child(Node::empty("fx_smoke_0", smoke)),
        ]
    })
}

/// The painter's numbers for the wreck of `stem`.
pub fn paint_config(stem: &str) -> crate::paint::Config {
    let k = VehicleConfig::shipped();
    let w = WreckConfig::shipped();
    let mut cfg = crate::paint::Config::shipped()
        .for_model(stem)
        .with_vehicle(k.paint.clone());
    cfg.side = w.side;
    let mut burnt = w.burnt;
    let look = w.looks.iter().find(|l| l.stem == stem);
    let look = look.expect("checked on load");
    burnt.paint = look.paint;
    cfg.seed = cfg.seed.wrapping_add(look.seed);
    let s = w.soot_reach;
    let [cab, engine, _] = anchors(stem);
    let living = living_stem(stem);
    let hull = k.hull(&living);
    burnt.spots = vec![(engine, s.engine * 3 / 4), (cab, s.tear)];
    for &x in &hull.axles {
        burnt.spots.push(([x, 0, -hull.z_out], s.commander * 3 / 4));
    }
    // What the vehicle carried burnt as well: the boat's open hold, the repair trucks' bed.
    if living == "meridian_amphibious_transport" {
        burnt.spots.push((
            [hull.dim("cab_back") - 1600, hull.dim("rim") - 500, 0],
            s.engine,
        ));
    } else if living.ends_with("repair_truck") {
        let x = hull.dim("back") + 1300;
        burnt.spots.push(([x, hull.dim("deck") + 300, 0], s.engine));
    }
    cfg.burnt = Some(burnt);
    cfg
}

/// The painted wreck of `stem`.
pub fn vehicle(stem: &str) -> crate::Vehicle {
    let model = model(stem);
    let painted = crate::paint::paint_named(&model, &paint_config(stem), &model.stem);
    crate::Vehicle { model, painted }
}
