//! WP11.12n-2 and WP11.12n-5: the burnt-out heavy and light tanks (`v6/wreck.rs`): the two mesh tools they are made with,
//! the node tree, how much of the living tank's outline is left, what is open, the ring under the turret and what lies beside them, the triangles, and the paint (no team
//! mask, far from the living tank's colour, soot, rust and light edges all there). `tests/pins/wreck.rs` pins the files.

use std::sync::OnceLock;

use sf_model_gen::Vehicle;
use sf_model_gen::kit::{Lod, Mesh, Model, Node, TEAM, Tri};
use sf_model_gen::paint::{Config, Painter};
use sf_model_gen::palette::slot::PAINT;
use sf_model_gen::units::Style;
use sf_model_gen::v6::kit::{VehicleConfig, plain_box};
use sf_model_gen::v6::wreck::{self, Kind, STEMS, WRECK_RON, WreckConfig};
use sf_model_gen::v6::{heavy_tank, tracked};

/// The tanks among the wrecks: they have a turret on a ring.
fn tanks() -> impl Iterator<Item = (Kind, Style, &'static str)> {
    wrecks().filter(|(k, ..)| matches!(k, Kind::HeavyTank | Kind::LightTank))
}

/// The kind of the living recipe of a wreck that is no heavy tank.
fn living_kind(kind: Kind) -> tracked::Kind {
    match kind {
        Kind::HeavyTank => unreachable!("its own recipe"),
        Kind::LightTank => tracked::Kind::LightTank,
        Kind::SiegeArtillery => tracked::Kind::SiegeArtillery,
        Kind::Harvester => tracked::Kind::Harvester,
    }
}

/// Every wreck with its stem.
fn wrecks() -> impl Iterator<Item = (Kind, Style, &'static str)> {
    wreck::all().zip(STEMS).map(|((k, s), stem)| (k, s, stem))
}

fn living_model(kind: Kind, style: Style) -> Model {
    match kind {
        Kind::HeavyTank => heavy_tank::model(style),
        _ => tracked::model(living_kind(kind), style),
    }
}

fn living_vehicle(kind: Kind, style: Style) -> Vehicle {
    match kind {
        Kind::HeavyTank => heavy_tank::vehicle(style),
        _ => tracked::vehicle(living_kind(kind), style),
    }
}

/// The living tank and the wreck of each, painted once.
fn pairs() -> &'static [(Vehicle, Vehicle)] {
    static V: OnceLock<Vec<(Vehicle, Vehicle)>> = OnceLock::new();
    V.get_or_init(|| {
        wreck::all()
            .map(|(k, s)| (living_vehicle(k, s), wreck::vehicle(k, s)))
            .collect()
    })
}

fn volume6(m: &Mesh) -> i128 {
    let v = |p: [i32; 3]| p.map(i128::from);
    m.tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.v.map(v);
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum()
}

#[test]
fn a_mesh_turns_by_exact_fractions_and_comes_back() {
    let b = plain_box([100, 200, 300], [1100, 700, 600], PAINT);
    // tan(45) = 1/1: a quarter turn, X to Y about Z, Y to Z about X, Z to X about Y.
    let corner = |m: Mesh| m.tris.iter().flat_map(|t| t.v).max().unwrap();
    assert_eq!(corner(b.clone().turned(2, 1, 1)), [-200, 1100, 600]);
    assert_eq!(corner(b.clone().turned(0, 1, 1)), [1100, -300, 700]);
    assert_eq!(corner(b.clone().turned(1, 1, 1)), [600, 700, -100]);
    // 3-4-5: tan(half) = 1/2 is cosine 3/5, sine 4/5: no rounding on these corners.
    let t = plain_box([0, 0, 0], [1000, 500, 100], PAINT).turned(2, 1, 2);
    assert!(t.tris.iter().flat_map(|t| t.v).any(|p| p == [600, 800, 0]));
    assert!(t.tris.iter().flat_map(|t| t.v).any(|p| p == [200, 1100, 0]));
    // A solid stays closed and faces out (its volume), and the way back is the mesh within a millimetre.
    let (was, now) = (volume6(&b), volume6(&b.clone().turned(0, 1, 7)));
    assert!((was - now).abs() * 200 < was, "{was} {now}");
    let back = b.clone().turned(0, 1, 7).turned(0, -1, 7);
    for (p, q) in b.tris.iter().zip(&back.tris) {
        for (p, q) in p.v.iter().zip(&q.v) {
            assert!((0..3).all(|k| (p[k] - q[k]).abs() <= 1), "{p:?} {q:?}");
        }
    }
}

#[test]
fn a_cut_takes_the_prism_out_and_leaves_the_rest_alone() {
    let area2 = |m: &Mesh, up: bool| -> f64 {
        m.tris
            .iter()
            .map(|t| t.normal()[1] as f64)
            .filter(|n| (*n > 0.0) == up)
            .sum::<f64>()
            .abs()
    };
    let b = plain_box([0, 0, 0], [1000, 400, 1000], PAINT);
    for outline in [
        [[200, 200], [600, 200], [600, 700], [200, 700]],
        // The other way round: the winding of the outline does not matter.
        [[200, 700], [600, 700], [600, 200], [200, 200]],
    ] {
        let c = b.clone().cut(&outline, 200, 500);
        assert_eq!(area2(&c, true), 2.0 * (1_000_000.0 - 200_000.0));
        assert_eq!(area2(&c, false), 2_000_000.0, "the underside is whole");
    }
    // Clear of the box, and only touching it: not a triangle changes.
    for x in [1000, 1300] {
        let o = [[x, 0], [x + 200, 0], [x + 200, 900], [x, 900]];
        assert_eq!(b.clone().cut(&o, 0, 400), b);
    }
    assert_eq!(b.clone().cut(&[[0, 0], [900, 0], [900, 900]], 400, 900), b);
}

fn tree(n: &Node) -> Vec<(String, [i32; 3], bool, usize)> {
    let row = (n.name.clone(), n.at, n.mesh.is_empty(), n.children.len());
    let mut v = vec![row];
    for c in &n.children {
        v.extend(tree(c));
    }
    v
}

#[test]
fn the_wrecks_have_the_nodes_of_the_living_tank_and_the_fire_anchors() {
    for (kind, style, stem) in tanks() {
        let (m, living) = (wreck::model(kind, style), living_model(kind, style));
        assert_eq!(m.stem, stem);
        assert_eq!(wreck::parts_of(stem), Some((kind, style)));
        assert_eq!(wreck::parts_of(&living.stem), None);
        let round = style == Style::Round;
        // Where the turret, the guns and the three fires are.
        let (turret, barrel, hatch, engine, smoke) = match kind {
            Kind::HeavyTank => {
                let roof = if round { 1160 } else { 1060 };
                let hatch = [-250, roof, 260];
                (
                    [-300, 1550, 0],
                    [1700, 450, 0],
                    hatch,
                    [-2420, 1400, 0],
                    [-2420, 1750, 0],
                )
            }
            Kind::LightTank => {
                let hatch = [-250, 840, 250];
                (
                    [-100, 1150, 0],
                    [1250, 420, 0],
                    hatch,
                    [-1700, 1050, 0],
                    [-1700, 1350, 0],
                )
            }
            _ => unreachable!("tanks only"),
        };
        for (lod, was) in m.lods.iter().zip(&living.lods) {
            let row = |n: &str, at, empty, kids| (n.to_owned(), at, empty, kids);
            assert_eq!(
                tree(&lod.children[0]),
                [
                    row("hull", [0, 0, 0], false, 3),
                    row("turret", turret, false, 2),
                    row("barrel", barrel, false, 0),
                    row("fx_fire_turret", hatch, true, 0),
                    row("fx_fire_engine", engine, true, 0),
                    row("fx_smoke_0", smoke, true, 0),
                ],
                "{stem}"
            );
            for n in ["hull", "turret", "barrel"] {
                assert_eq!(lod.find(n).unwrap().at, was.find(n).unwrap().at, "{n}");
            }
        }
    }
}

/// The cells of 100 mm a level covers seen from above, as `(x, z)`.
fn from_above(m: &Model, lod: usize) -> std::collections::BTreeSet<(i32, i32)> {
    let mut out = std::collections::BTreeSet::new();
    for t in m.lods[lod].world_tris() {
        let p = t.v.map(|v| [i64::from(v[0]), i64::from(v[2])]);
        let (lo, hi) = (
            [0, 1].map(|k| p.iter().map(|q| q[k]).min().unwrap()),
            [0, 1].map(|k| p.iter().map(|q| q[k]).max().unwrap()),
        );
        for x in lo[0].div_euclid(100)..=hi[0].div_euclid(100) {
            for z in lo[1].div_euclid(100)..=hi[1].div_euclid(100) {
                let c = [x * 100 + 50, z * 100 + 50];
                let s = [0, 1, 2].map(|i| {
                    let (a, b) = (p[i], p[(i + 1) % 3]);
                    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
                });
                if s.iter().all(|&v| v > 0) || s.iter().all(|&v| v < 0) {
                    out.insert((x as i32, z as i32));
                }
            }
        }
    }
    out
}

#[test]
fn from_above_the_outline_is_still_that_tank() {
    let mut got = [[(0, 0); 3]; 8];
    for (i, (kind, style, _)) in wrecks().enumerate() {
        let (living, dead) = (living_model(kind, style), wreck::model(kind, style));
        for (lod, got) in got[i].iter_mut().enumerate() {
            let (a, b) = (from_above(&living, lod), from_above(&dead, lod));
            // Per cent of the living tank's cells the wreck still covers, and of the wreck's cells that lie outside it (the
            // thrown track, the wheel and the plates on the ground).
            let kept = a.intersection(&b).count() * 100 / a.len();
            let beside = b.difference(&a).count() * 100 / b.len();
            println!("{} LOD{lod}: {kept} % kept, {beside} % beside", dead.stem);
            *got = (kept, beside);
            assert!(kept >= 85, "{} LOD{lod}: {kept}", dead.stem);
        }
    }
    assert_eq!(got, OUTLINE);
}

/// `(kept, beside)` per wreck and level.
const OUTLINE: [[(usize, usize); 3]; 8] = [
    [(99, 15), (99, 15), (99, 11)],
    [(98, 15), (98, 15), (98, 11)],
    [(98, 17), (99, 17), (99, 10)],
    [(97, 18), (98, 18), (99, 11)],
    [(95, 16), (96, 15), (96, 12)],
    [(96, 18), (96, 17), (95, 13)],
    [(97, 15), (98, 14), (98, 11)],
    [(97, 16), (98, 16), (98, 13)],
];

#[test]
fn the_triangles_are_these_and_inside_the_vehicle_budget() {
    let counts: Vec<Vec<usize>> = wreck::all()
        .map(|(k, s)| wreck::model(k, s).triangles())
        .collect();
    println!("{counts:?}");
    for t in &counts {
        assert!(t[0] <= 4000 && t[1] <= 1200 && t[2] <= 300, "{t:?}");
    }
    assert_eq!(counts, TRIANGLES);
}

const TRIANGLES: [[usize; 3]; 8] = [
    [3955, 1193, 186],
    [3843, 1096, 212],
    [3435, 1012, 154],
    [3313, 958, 182],
    [3730, 1173, 284],
    [3664, 1121, 300],
    [3065, 986, 269],
    [3080, 888, 223],
];

/// The highest face over a point of the ground: its index and height.
fn top(tris: &[Tri], x: i32, z: i32) -> Option<(usize, i32)> {
    let c = [f64::from(x) + 0.37, f64::from(z) + 0.41];
    let mut best: Option<(usize, f64)> = None;
    for (i, t) in tris.iter().enumerate().filter(|(_, t)| t.normal()[1] > 0) {
        let p = t.v.map(|v| v.map(f64::from));
        let side = |a: [f64; 3], b: [f64; 3], c: [f64; 2]| {
            (b[0] - a[0]) * (c[1] - a[2]) - (c[0] - a[0]) * (b[2] - a[2])
        };
        let d = side(p[0], p[1], [p[2][0], p[2][2]]);
        let v = side(p[0], p[1], c) / d;
        let u = side(p[2], p[0], c) / d;
        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
            let y = p[0][1] + u * (p[1][1] - p[0][1]) + v * (p[2][1] - p[0][1]);
            if best.is_none_or(|b| y > b.1) {
                best = Some((i, y));
            }
        }
    }
    best.map(|(i, y)| (i, y as i32))
}

#[test]
fn the_hatches_the_engine_deck_and_the_side_are_open_and_dark_inside() {
    for (kind, style, stem) in tanks() {
        // The commander's and the loader's hatch in the turret roof, the drivers' in the front deck, the tear in the left
        // side: what is seen from above there is the dark of a hole (at level 0 well under the plate round it).
        let holes = match kind {
            Kind::HeavyTank => [
                ("commander", -550, 300, 2500),
                ("loader", -550, -350, 2500),
                ("driver right", 1830, 900, 1500),
                ("driver left", 1830, -900, 1450),
                ("tear", 750, -1450, 1450),
            ],
            Kind::LightTank => [
                ("commander", -350, 290, 1900),
                ("loader", -400, -290, 1900),
                ("driver right", 1400, 760, 1100),
                ("driver left", 1400, -760, 1050),
                ("tear", -1000, -1180, 1050),
            ],
            _ => unreachable!("tanks only"),
        };
        for lod in Lod::ALL {
            let tris = wreck::model(kind, style).lods[usize::from(lod.0)].world_tris();
            for (name, x, z, plate) in holes {
                let (i, y) = top(&tris, x, z).unwrap();
                let dark = tris[i].tone <= WreckConfig::shipped().burnt.hole_tone;
                assert!(dark, "{stem} {lod:?}: {name} at {y}");
                assert!(!lod.has(0) || y < plate - 250, "{stem} {name}: {y}");
            }
        }
    }
}

/// The tear is over a fifth of the hull wide, in the strip beside the turret that the game camera sees, and torn plate
/// hangs out of it over the thrown track. Catches: the tear of WP11.12n-2 (1.2 m of 6 m), a lighter floor in it, the
/// strips of the sponson left out or bent the other way.
#[test]
fn the_tear_in_the_side_reads_from_above() {
    for (kind, style, stem) in tanks() {
        // The strip between the turret and the edge of the deck; how far out the plate has to reach; the hull's length.
        let (strip, out, long) = match kind {
            Kind::HeavyTank => (-1500, -2500, 6200),
            Kind::LightTank => (-1180, -2000, 5150),
            _ => unreachable!("tanks only"),
        };
        for lod in 0..2 {
            let tris = wreck::model(kind, style).lods[lod].world_tris();
            let hole = WreckConfig::shipped().burnt.hole_tone;
            let run = |z: i32, f: &dyn Fn(&Tri, i32) -> bool| {
                (-3000..=3000)
                    .step_by(50)
                    .filter(|&x| top(&tris, x, z).is_some_and(|(i, y)| f(&tris[i], y)))
                    .count() as i32
                    * 50
            };
            let dark = run(strip, &|t, _| t.tone <= hole);
            let plate = run(out, &|t, y| t.mat == PAINT && y > 250);
            println!("{stem} LOD{lod}: dark {dark} mm, plate over the track {plate} mm");
            assert!(dark * 100 >= long * 20, "{stem} LOD{lod}: dark {dark}");
            assert!(plate >= 700, "{stem} LOD{lod}: plate {plate}");
        }
    }
}

/// Under the turret the hull is open. Catches: the cut of the deck left out (the deck covers the ring), the lining or its
/// floor left out (one looks through the hull), a floor on the deck, a collar that closes the hole.
#[test]
fn the_ring_under_the_turret_is_open_and_has_a_floor() {
    for (kind, style, stem) in tanks() {
        let ([cx, deck, cz], r) = kind.ring();
        for lod in 0..3 {
            let hull = &wreck::model(kind, style).lods[lod].children[0].mesh;
            let hole = WreckConfig::shipped().burnt.hole_tone;
            let inside = r * 85 / 100;
            for dx in (-inside..=inside).step_by(100) {
                for dz in (-inside..=inside).step_by(100) {
                    if dx * dx + dz * dz > inside * inside {
                        continue;
                    }
                    let (i, y) = top(&hull.tris, cx + dx, cz + dz).expect("a floor");
                    let t = &hull.tris[i];
                    if lod == 2 {
                        assert!(t.tone <= hole, "{stem}: LOD2 {dx} {dz} is plate");
                    } else {
                        assert!(y < deck - 100, "{stem} LOD{lod}: covered at {dx} {dz}, {y}");
                        assert!(
                            y > deck - 600,
                            "{stem} LOD{lod}: no floor at {dx} {dz}, {y}"
                        );
                        assert!(t.tone < 500, "{stem} LOD{lod}: {dx} {dz} is not dark");
                    }
                }
            }
            // The deck round it is still there, and the wall of the ring under it.
            let (_, y) = top(&hull.tris, cx + r + 190, cz).unwrap();
            assert!((y - deck).abs() < 60, "{stem} LOD{lod}: {y}");
            let wall = |t: &&Tri| {
                let n = t.normal();
                let mid = t.v.iter().map(|p| i64::from(p[0] - cx)).sum::<i64>() * n[0]
                    + t.v.iter().map(|p| i64::from(p[2] - cz)).sum::<i64>() * n[2];
                n[1].abs() * 4 < n[0].abs() + n[2].abs()
                    && mid < 0
                    && t.v.iter().all(|p| {
                        let d = (p[0] - cx).pow(2) + (p[2] - cz).pow(2);
                        d < (r + 60).pow(2) && d > (r - 60).pow(2)
                    })
            };
            let walls = hull.tris.iter().filter(wall).count();
            assert!(lod == 2 || walls >= 16, "{stem} LOD{lod}: {walls}");
        }
    }
}

/// A turret that lies tipped has an underside. Catches: the plate left out (one looks into the shell), the ring in it
/// left out or its dark roof missing.
#[test]
fn the_turret_has_an_underside_with_a_dark_ring() {
    for (kind, style, stem) in tanks() {
        let (_, r) = kind.ring();
        for lod in 0..3 {
            let hull = &wreck::model(kind, style).lods[lod].children[0];
            let turret = &hull.children[0].mesh;
            // Upside down: the highest face over a point is now the lowest one that looks down.
            let over: Vec<Tri> = turret.clone().turned(0, 1, 0).tris;
            let hole = WreckConfig::shipped().burnt.hole_tone;
            for k in 0..16 {
                let at = |d: i32| {
                    let [x, z] = sf_model_gen::kit::on_circle(d, k, 16);
                    top(&over, x, z).map(|(i, y)| (over[i].tone, -y))
                };
                let (tone, y) = at(r / 2).expect("a roof in the ring");
                assert!(tone <= hole, "{stem} LOD{lod}: {tone} in the ring");
                assert!(lod > 0 || y > 150, "{stem} LOD{lod}: the ring is {y} deep");
                let (tone, y) = at(r + 40).expect("a plate round it");
                assert!(tone > 500 && y.abs() < 80, "{stem} LOD{lod}: {tone} at {y}");
            }
        }
    }
}

/// The light tank's wreck is clearly the smaller, and broken elsewhere. Catches: a wreck made from the wrong tank, and one
/// plan used for both.
#[test]
fn the_light_wreck_is_smaller_and_broken_elsewhere() {
    for style in [Style::Round, Style::Angular] {
        let [heavy, light] = [Kind::HeavyTank, Kind::LightTank].map(|k| wreck::model(k, style));
        let (a, b) = (from_above(&heavy, 0), from_above(&light, 0));
        assert!(b.len() * 100 < a.len() * 75, "{} {}", b.len(), a.len());
        // The middle of the dark in the strip beside the turret, from the hull's middle: before it and behind it.
        let middle = |m: &Model, z: i32| {
            let tris = m.lods[0].world_tris();
            let hole = WreckConfig::shipped().burnt.hole_tone;
            let xs: Vec<i32> = (-2800..=2800)
                .step_by(50)
                .filter(|&x| top(&tris, x, z).is_some_and(|(i, _)| tris[i].tone <= hole))
                .collect();
            xs.iter().sum::<i32>() / xs.len() as i32
        };
        let (h, l) = (middle(&heavy, -1500), middle(&light, -1180));
        assert!(h > 300 && l < -300, "{h} {l}");
    }
}

#[test]
fn one_track_lies_beside_the_hull_and_the_other_is_still_on() {
    for (kind, style, stem) in wrecks() {
        let tris = wreck::model(kind, style).lods[0].world_tris();
        let track = |x: i32, z: i32| {
            tris.iter()
                .filter(|t| t.mat == sf_model_gen::palette::slot::RUBBER)
                .filter(|t| t.v.iter().all(|p| p[1] < 260))
                .any(|t| {
                    let r = |k: usize| {
                        (
                            t.v.iter().map(|p| p[k]).min(),
                            t.v.iter().map(|p| p[k]).max(),
                        )
                    };
                    r(0).0 <= Some(x) && r(0).1 >= Some(x) && r(2).0 <= Some(z) && r(2).1 >= Some(z)
                })
        };
        // Clear of the hull (1990 and 1520), and the band under the wheels.
        let (beside, under) = match kind {
            Kind::HeavyTank => (-2500, 1550),
            Kind::LightTank => (-2080, 1130),
            Kind::SiegeArtillery => (-1900, 1220),
            Kind::Harvester if style == Style::Round => (-2200, 1320),
            Kind::Harvester => (-2150, 1320),
        };
        assert!(track(0, beside), "{stem}: the thrown track");
        assert!(track(0, under), "{stem}: the right track under its wheels");
        assert!(!track(0, -under), "{stem}: none under the left wheels");
    }
}

// ---- The paint ---------------------------------------------------------------------------------

fn lab(rgb: [f64; 3]) -> [f64; 3] {
    let l = rgb.map(|c| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let x = f((0.4124 * l[0] + 0.3576 * l[1] + 0.1805 * l[2]) / 0.95047);
    let y = f(0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]);
    let z = f((0.0193 * l[0] + 0.1192 * l[1] + 0.9505 * l[2]) / 1.08883);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// The colours a player sees from above: the painter's own colour at the highest point of level 0 over a grid of 60 mm over
/// the hull, without the team mask.
fn from_the_sky(kind: Kind, style: Style, dead: bool) -> Vec<[f64; 3]> {
    let (m, cfg) = if dead {
        (wreck::model(kind, style), wreck::paint_config(kind, style))
    } else {
        let m = living_model(kind, style);
        let kit = VehicleConfig::shipped();
        let cfg = Config::shipped()
            .for_model(&m.stem)
            .with_vehicle_look(&m.stem, kit.paint);
        (m, cfg)
    };
    let (hx, hz) = match kind {
        Kind::HeavyTank => (3200, 1950),
        Kind::LightTank => (2640, 1500),
        Kind::SiegeArtillery => (2900, 1550),
        Kind::Harvester => (2900, 1550),
    };
    let p = Painter::new(&m, &cfg);
    let tris = m.lods[0].world_tris();
    let mut out = Vec::new();
    for x in (-hx..=hx).step_by(60) {
        for z in (-hz..=hz).step_by(60) {
            if let Some((i, y)) = top(&tris, x, z) {
                let c = p.colour_at(0, i, [x, y, z]);
                if c[3] == 255 {
                    out.push([0, 1, 2].map(|k| f64::from(c[k])));
                }
            }
        }
    }
    assert!(out.len() > 3000, "{}: {}", m.stem, out.len());
    out
}

fn skies() -> &'static [[Vec<[f64; 3]>; 2]] {
    static V: OnceLock<Vec<[Vec<[f64; 3]>; 2]>> = OnceLock::new();
    V.get_or_init(|| {
        wreck::all()
            .map(|(k, s)| [from_the_sky(k, s, false), from_the_sky(k, s, true)])
            .collect()
    })
}

#[test]
fn a_wreck_has_no_player_colour() {
    for (living, dead) in pairs() {
        assert!(living.painted.stats.team_share > 0.05);
        assert_eq!(dead.painted.stats.team_share, 0.0, "{}", dead.model.stem);
        assert!(dead.painted.rgba.chunks_exact(4).all(|c| c[3] == 255));
        assert!(dead.model.materials.iter().all(|m| m.name != TEAM));
    }
}

#[test]
fn a_wreck_is_far_from_the_colour_of_the_living_tank() {
    for ([living, dead], stem) in skies().iter().zip(STEMS) {
        let mean = |t: &Vec<[f64; 3]>| {
            [0, 1, 2].map(|k| t.iter().map(|c| c[k]).sum::<f64>() / t.len() as f64)
        };
        let (a, b) = (mean(living), mean(dead));
        let (la, lb) = (lab(a), lab(b));
        let d = (0..3).map(|k| (la[k] - lb[k]).powi(2)).sum::<f64>().sqrt();
        println!("{stem}: {b:.0?} against {a:.0?}, {d:.1}");
        assert!(d >= 12.0, "{stem}: {d}");
        // Darker at one glance, not only another colour.
        assert!(la[0] - lb[0] >= 12.0, "{stem}: {la:?} {lb:?}");
    }
}

#[test]
fn soot_rust_and_light_steel_are_all_there_to_read() {
    for ([_, t], stem) in skies().iter().zip(STEMS) {
        let share = |f: &dyn Fn(&[f64; 3]) -> bool| {
            t.iter().filter(|c| f(c)).count() as f64 * 100.0 / t.len() as f64
        };
        let soot = share(&|c| lab(*c)[0] < 14.0);
        let rust = share(&|c| {
            let l = lab(*c);
            l[0] >= 14.0 && l[1] > 7.0
        });
        let light = share(&|c| lab(*c)[0] > 35.0);
        println!("{stem}: soot {soot:.1}, rust {rust:.1}, light {light:.1} %");
        assert!(soot > 30.0 && soot < 60.0, "{stem}: soot {soot}");
        assert!(rust > 5.0, "{stem}: rust {rust}");
        assert!(light > 3.0, "{stem}: light {light}");
    }
}

#[test]
fn a_bad_config_is_refused_with_the_field_named() {
    let c = WreckConfig::shipped();
    assert_eq!((c.side, c.hull_list), (512, (1, 60)));
    for (from, to, name) in [
        ("side: 512", "side: 500", "side"),
        ("hull_list: (1, 60)", "hull_list: (1, 9)", "hull_list"),
        ("gun_droop: (1, 28)", "gun_droop: (1, 0)", "gun_droop"),
        ("hole_tone: 100", "hole_tone: 900", "burnt.hole_tone"),
        ("steel_mm: 46", "steel_mm: 0", "burnt.steel_mm"),
        (
            "soot_strength: 960",
            "soot_strength: 1001",
            "burnt.soot_strength",
        ),
        ("stem: \"veyran_wreck", "stem: \"other_wreck", "looks"),
    ] {
        assert!(WRECK_RON.contains(from), "{from}");
        let e = WreckConfig::parse(&WRECK_RON.replace(from, to)).unwrap_err();
        assert!(e.contains(name), "{to}: {e}");
    }
}

// ---- The siege artillery and the harvester (WP11.12n-5b) ----------------------------------------

/// The siege artillery keeps its gun mount on the hull with a broken barrel; the harvester has no turret and no ore
/// node. Catches: a turret on the harvester, the load node or the muzzle taken along.
#[test]
fn the_siege_and_harvester_wrecks_have_these_nodes() {
    for style in [Style::Round, Style::Angular] {
        let row = |n: &str, at, empty, kids| (n.to_owned(), at, empty, kids);
        for lod in &wreck::model(Kind::SiegeArtillery, style).lods {
            assert_eq!(
                tree(&lod.children[0]),
                [
                    row("hull", [0, 0, 0], false, 3),
                    row("turret", [-1000, 1100, 0], false, 2),
                    row("barrel", [300, 1450, 0], false, 0),
                    row("fx_fire_turret", [0, 1900, 0], true, 0),
                    row("fx_fire_engine", [-2350, 1050, 0], true, 0),
                    row("fx_smoke_0", [-2350, 1400, 0], true, 0),
                ]
            );
        }
        let cab = if style == Style::Round { 1150 } else { 850 };
        for lod in &wreck::model(Kind::Harvester, style).lods {
            assert_eq!(
                tree(&lod.children[0]),
                [
                    row("hull", [0, 0, 0], false, 3),
                    row("fx_fire_turret", [cab, 2410, 0], true, 0),
                    row("fx_fire_engine", [2280, 1350, 0], true, 0),
                    row("fx_smoke_0", [2280, 1800, 0], true, 0),
                ]
            );
        }
    }
}

/// Each is torn elsewhere than the tanks: the siege artillery at the front, casemate and all, the harvester in its
/// bin's left wall. Catches: the cuts left out, the plan of a tank used.
#[test]
fn the_siege_is_torn_at_the_front_and_the_harvester_in_its_bin() {
    let hole = WreckConfig::shipped().burnt.hole_tone;
    for style in [Style::Round, Style::Angular] {
        for lod in 0..2 {
            let tris = wreck::model(Kind::SiegeArtillery, style).lods[lod].world_tris();
            // The casemate's blown corner and the engine deck behind the mount.
            for (name, x, z, under) in [
                ("casemate", 1750, -900, 1400),
                ("engine", -2070, -420, 1100),
            ] {
                let (i, y) = top(&tris, x, z).unwrap();
                assert!(tris[i].tone <= hole && y < under, "{name} LOD{lod}: {y}");
            }
        }
        for lod in 0..2 {
            let tris = wreck::model(Kind::Harvester, style).lods[lod].world_tris();
            // The wall of the bin is gone there: nothing stands at rim height, as it does on the right.
            let height = |z| top(&tris, -650, z).map_or(0, |(_, y)| y);
            assert!(height(-1450) < 2000, "LOD{lod}: {}", height(-1450));
            assert!(height(1450) > 2550, "LOD{lod}: {}", height(1450));
            let (i, y) = top(&tris, 2200, -450).unwrap();
            assert!(y < 1000, "the bonnet LOD{lod}: {y} {}", tris[i].tone);
        }
    }
}

/// A broken barrel: what is left on the mount ends far short of the living muzzle, and its front lies ahead on the
/// right. Catches: the whole tube left on.
#[test]
fn the_barrel_of_the_siege_wreck_is_broken() {
    for style in [Style::Round, Style::Angular] {
        let far = |m: &Model| {
            let tris = &m.lods[0].children[0].children[0].children[0].mesh.tris;
            tris.iter().flat_map(|t| t.v).map(|p| p[0]).max().unwrap()
        };
        let dead = far(&wreck::model(Kind::SiegeArtillery, style));
        let living = far(&living_model(Kind::SiegeArtillery, style));
        assert!(dead < living / 2, "{dead} {living}");
    }
}

/// The harvester's wreck is empty: no ore material, no ore triangle and not a pixel of the ore's orange.
#[test]
fn the_harvester_wreck_holds_no_ore() {
    let ore = lab(sf_model_gen::v6::load::stone_color().map(f64::from));
    for (i, (kind, ..)) in wrecks().enumerate() {
        if kind != Kind::Harvester {
            continue;
        }
        let dead = &pairs()[i].1;
        assert!(
            dead.model
                .materials
                .iter()
                .all(|m| !m.name.starts_with("ore"))
        );
        assert!(dead.model.lods.iter().all(|l| l.find("load").is_none()));
        let near = dead
            .painted
            .rgba
            .chunks_exact(4)
            .filter(|c| {
                let l = lab([0, 1, 2].map(|k| f64::from(c[k])));
                (0..3).map(|k| (l[k] - ore[k]).powi(2)).sum::<f64>().sqrt() < 20.0
            })
            .count();
        assert_eq!(near, 0, "{}", dead.model.stem);
    }
}

/// The wreck of the siege artillery and of the harvester is no higher than the living vehicle and hardly longer.
#[test]
fn a_wreck_is_no_bigger_than_the_living_vehicle() {
    for (kind, style, stem) in wrecks() {
        // The tanks' thrown turrets and lids are measured by their own tests.
        if matches!(kind, Kind::HeavyTank | Kind::LightTank) {
            continue;
        }
        let bounds = |m: Model| {
            let v: Vec<[i32; 3]> = m.lods[0].world_tris().iter().flat_map(|t| t.v).collect();
            [0, 1].map(|k| {
                (
                    v.iter().map(|p| p[k]).min().unwrap(),
                    v.iter().map(|p| p[k]).max().unwrap(),
                )
            })
        };
        let (a, b) = (
            bounds(living_model(kind, style)),
            bounds(wreck::model(kind, style)),
        );
        println!("{stem}: {a:?} {b:?}");
        assert!(b[1].1 <= a[1].1 + 100, "{stem}: higher {a:?} {b:?}");
        assert!(b[1].0 >= -200, "{stem}: under the ground {b:?}");
        assert!(
            b[0].0 >= a[0].0 - 600 && b[0].1 <= a[0].1 + 200,
            "{stem}: {a:?} {b:?}"
        );
    }
}

// ---- The wheeled wrecks (WP11.12n-6) ------------------------------------------------------------

mod wheeled_wrecks {
    use super::*;
    use sf_model_gen::v6::wheeled as living;
    use sf_model_gen::v6::wreck::wheeled::{self, STEMS as WHEELED};

    fn living_stem(stem: &str) -> String {
        stem.replace("_wreck_", "_")
    }

    fn built() -> &'static [(Vehicle, Vehicle)] {
        static V: OnceLock<Vec<(Vehicle, Vehicle)>> = OnceLock::new();
        V.get_or_init(|| {
            WHEELED
                .iter()
                .map(|s| (living::vehicle(&living_stem(s)), wheeled::vehicle(s)))
                .collect()
        })
    }

    #[test]
    fn there_is_one_for_every_wheeled_vehicle() {
        assert_eq!(WHEELED.map(living_stem), living::STEMS.map(str::to_owned));
        assert_eq!(&STEMS[8..], &WHEELED);
    }

    #[test]
    fn a_hull_with_the_three_fires_and_no_turret() {
        for stem in WHEELED {
            let [cab, engine, smoke] = wheeled::anchors(stem);
            let row = |n: &str, at, empty, kids| (n.to_owned(), at, empty, kids);
            for lod in &wheeled::model(stem).lods {
                assert_eq!(
                    tree(&lod.children[0]),
                    [
                        row("hull", [0, 0, 0], false, 3),
                        row("fx_fire_turret", cab, true, 0),
                        row("fx_fire_engine", engine, true, 0),
                        row("fx_smoke_0", smoke, true, 0),
                    ],
                    "{stem}"
                );
            }
            assert!(cab[1] > 1500 && smoke[1] > engine[1], "{stem}");
        }
    }

    #[test]
    fn the_outline_the_budget_and_the_paint() {
        let mut triangles = Vec::new();
        for ((was, dead), stem) in built().iter().zip(WHEELED) {
            for lod in 0..3 {
                let (a, b) = (from_above(&was.model, lod), from_above(&dead.model, lod));
                let kept = a.intersection(&b).count() * 100 / a.len();
                println!("{stem} LOD{lod}: {kept} % kept");
                assert!(kept >= 85, "{stem} LOD{lod}: {kept}");
            }
            let t = dead.model.triangles();
            assert!(t[0] <= 4000 && t[1] <= 1200 && t[2] <= 300, "{stem} {t:?}");
            triangles.push(t);
            assert_eq!(dead.painted.stats.team_share, 0.0, "{stem}");
            assert!(dead.painted.rgba.chunks_exact(4).all(|c| c[3] == 255));
            assert!(dead.model.materials.iter().all(|m| m.name != TEAM));
        }
        println!("{triangles:?}");
        assert_eq!(triangles, COUNTS);
    }

    const COUNTS: [[usize; 3]; 6] = [
        [2389, 570, 252],
        [2833, 740, 170],
        [2844, 786, 282],
        [2786, 758, 284],
        [3078, 936, 240],
        [2310, 692, 194],
    ];

    /// The body sags to the left: on a flat stretch of each side the left stands lower than the right. And the tyres
    /// there are gone: nothing of rubber stands higher than the rim's foot on the left, while the right tyres, though
    /// flat, still do.
    #[test]
    fn the_body_sags_to_the_side_of_the_burst_tyres() {
        for stem in WHEELED {
            let m = wheeled::model(stem);
            let tris = m.lods[0].world_tris();
            // The front bumper (the boat's stern deck) at both ends of its width.
            let kit = VehicleConfig::shipped();
            let hull = kit.hull(&living_stem(stem));
            let x = match stem {
                "meridian_wreck_light_transport" => hull.dim("nose") + 90,
                "meridian_wreck_amphibious_transport" => hull.dim("stern") + 70,
                _ => hull.dim("front") + 90,
            };
            let high = |side: i32| top(&tris, x, side * 950).expect(stem).1;
            println!("{stem}: right {} left {}", high(1), high(-1));
            assert!(
                high(1) - high(-1) >= 100,
                "{stem}: {} {}",
                high(1),
                high(-1)
            );
            let tyre = |side: i32| {
                tris.iter()
                    .filter(|t| t.mat == sf_model_gen::palette::slot::RUBBER)
                    .flat_map(|t| t.v)
                    // Within the tyre's room over an axle: the exhaust beside the cab is rubber too.
                    .filter(|p| p[2] * side > hull.z_out - 150 && p[1] > 500)
                    .filter(|p| {
                        hull.axles
                            .iter()
                            .any(|x| (p[0] - x).abs() < hull.tyre.0 * 3 / 4)
                    })
                    .count()
            };
            assert!(tyre(1) > 0, "{stem}: a flat tyre on the right");
            assert_eq!(tyre(-1), 0, "{stem}: burnt off on the left");
        }
    }

    /// Seen from above each is darker than the living vehicle and another colour.
    #[test]
    fn each_is_far_from_the_colour_of_the_living_vehicle() {
        for ((was, dead), stem) in built().iter().zip(WHEELED) {
            let kit = VehicleConfig::shipped();
            let living_cfg = Config::shipped()
                .for_model(&was.model.stem)
                .with_vehicle_look(&was.model.stem, kit.paint);
            let cfg = wheeled::paint_config(stem);
            let mean = |m: &Model, c: &Config| {
                let p = Painter::new(m, c);
                let tris = m.lods[0].world_tris();
                let (mut sum, mut n) = ([0.0; 3], 0.0);
                for x in (-3400..=3400).step_by(60) {
                    for z in (-1600..=1600).step_by(60) {
                        if let Some((i, y)) = top(&tris, x, z) {
                            let c = p.colour_at(0, i, [x, y, z]);
                            if c[3] == 255 {
                                (0..3).for_each(|k| sum[k] += f64::from(c[k]));
                                n += 1.0;
                            }
                        }
                    }
                }
                lab(sum.map(|s| s / n))
            };
            let (a, b) = (mean(&was.model, &living_cfg), mean(&dead.model, &cfg));
            let d = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
            println!("{stem}: {d:.1}, L {:.1} to {:.1}", a[0], b[0]);
            assert!(d >= 12.0 && a[0] - b[0] >= 12.0, "{stem}: {d}");
        }
    }
}
