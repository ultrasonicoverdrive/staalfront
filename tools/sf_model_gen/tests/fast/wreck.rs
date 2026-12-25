//! WP11.12n-2: the burnt-out heavy tanks (`v6/wreck.rs`): the two mesh tools they are made with, the node tree, how much
//! of the living tank's outline is left, what is open and what lies beside them, the triangles, and the paint (no team
//! mask, far from the living tank's colour, soot, rust and light edges all there). `tests/pins/wreck.rs` pins the files.

use std::sync::OnceLock;

use sf_model_gen::Vehicle;
use sf_model_gen::kit::{Lod, Mesh, Model, Node, TEAM, Tri};
use sf_model_gen::paint::{Config, Painter};
use sf_model_gen::palette::slot::PAINT;
use sf_model_gen::units::Style;
use sf_model_gen::v6::heavy_tank;
use sf_model_gen::v6::kit::{VehicleConfig, plain_box};
use sf_model_gen::v6::wreck::{self, STEMS, WRECK_RON, WreckConfig};

const STYLES: [Style; 2] = [Style::Round, Style::Angular];

/// The living tank and the wreck of each style, painted once.
fn pairs() -> &'static [(Vehicle, Vehicle); 2] {
    static V: OnceLock<[(Vehicle, Vehicle); 2]> = OnceLock::new();
    V.get_or_init(|| STYLES.map(|s| (heavy_tank::vehicle(s), wreck::vehicle(s))))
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
    for (style, stem) in STYLES.into_iter().zip(STEMS) {
        let (m, living) = (wreck::model(style), heavy_tank::model(style));
        assert_eq!(m.stem, stem);
        assert_eq!(wreck::style_of(stem), Some(style));
        assert_eq!(wreck::style_of(&living.stem), None);
        for (lod, was) in m.lods.iter().zip(&living.lods) {
            let roof = if style == Style::Round { 1160 } else { 1060 };
            let row = |n: &str, at, empty, kids| (n.to_owned(), at, empty, kids);
            assert_eq!(
                tree(&lod.children[0]),
                [
                    row("hull", [0, 0, 0], false, 3),
                    row("turret", [-300, 1550, 0], false, 2),
                    row("barrel", [1700, 450, 0], false, 0),
                    row("fx_fire_turret", [-250, roof, 260], true, 0),
                    row("fx_fire_engine", [-2420, 1400, 0], true, 0),
                    row("fx_smoke_0", [-2420, 1750, 0], true, 0),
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
    for (i, style) in STYLES.into_iter().enumerate() {
        let (living, dead) = (heavy_tank::model(style), wreck::model(style));
        for (lod, want) in OUTLINE[i].into_iter().enumerate() {
            let (a, b) = (from_above(&living, lod), from_above(&dead, lod));
            // Per cent of the living tank's cells the wreck still covers, and of the wreck's cells that lie outside it (the
            // thrown track, the wheel and the plates on the ground).
            let kept = a.intersection(&b).count() * 100 / a.len();
            let beside = b.difference(&a).count() * 100 / b.len();
            println!("{} LOD{lod}: {kept} % kept, {beside} % beside", dead.stem);
            assert_eq!((kept, beside), want, "{} LOD{lod}", dead.stem);
            assert!(kept >= 85, "{} LOD{lod}: {kept}", dead.stem);
        }
    }
}

/// `(kept, beside)` per wreck and level.
const OUTLINE: [[(usize, usize); 3]; 2] = [
    [(99, 14), (99, 13), (99, 11)],
    [(98, 13), (98, 13), (98, 11)],
];

#[test]
fn the_triangles_are_these_and_inside_the_vehicle_budget() {
    let counts = STYLES.map(|s| wreck::model(s).triangles());
    println!("{counts:?}");
    for t in &counts {
        assert!(t[0] <= 4000 && t[1] <= 1200 && t[2] <= 300, "{t:?}");
    }
    assert_eq!(counts, TRIANGLES);
}

const TRIANGLES: [[usize; 3]; 2] = [[3930, 1191, 166], [3853, 1117, 188]];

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
    for style in STYLES {
        for lod in Lod::ALL {
            let m = wreck::model(style);
            let tris = m.lods[usize::from(lod.0)].world_tris();
            // The commander's and the loader's hatch in the turret roof, the drivers' in the front deck, the tear in the
            // left side: what is seen from above there is the dark of a hole (at level 0 well under the plate round it).
            for (name, x, z, plate) in [
                ("commander", -550, 300, 2500),
                ("loader", -550, -350, 2500),
                ("driver right", 1830, 900, 1500),
                ("driver left", 1830, -900, 1450),
                ("tear", 900, -1450, 1450),
            ] {
                let (i, y) = top(&tris, x, z).unwrap();
                let dark = tris[i].tone <= WreckConfig::shipped().burnt.hole_tone;
                // Through the tear one looks past the hull's floor at the axles as well.
                let open = dark || name == "tear" && y < 700;
                assert!(open, "{} {lod:?}: {name} at {y}", m.stem);
                assert!(!lod.has(0) || y < plate - 250, "{} {name}: {y}", m.stem);
            }
        }
    }
}

#[test]
fn one_track_lies_beside_the_hull_and_the_other_is_still_on() {
    for style in STYLES {
        let tris = wreck::model(style).lods[0].world_tris();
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
        assert!(
            track(0, -2500),
            "the thrown track, clear of the hull (1990)"
        );
        assert!(track(0, 1550), "the right track under its wheels");
        assert!(!track(0, -1550), "none under the left wheels");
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
fn from_the_sky(style: Style, dead: bool) -> Vec<[f64; 3]> {
    let (m, cfg) = if dead {
        (wreck::model(style), wreck::paint_config(style))
    } else {
        let m = heavy_tank::model(style);
        let kit = VehicleConfig::shipped();
        let cfg = Config::shipped()
            .for_model(&m.stem)
            .with_vehicle_look(&m.stem, kit.paint);
        (m, cfg)
    };
    let p = Painter::new(&m, &cfg);
    let tris = m.lods[0].world_tris();
    let mut out = Vec::new();
    for x in (-3200..=3200).step_by(60) {
        for z in (-1950..=1950).step_by(60) {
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

fn skies() -> &'static [[Vec<[f64; 3]>; 2]; 2] {
    static V: OnceLock<[[Vec<[f64; 3]>; 2]; 2]> = OnceLock::new();
    V.get_or_init(|| STYLES.map(|s| [from_the_sky(s, false), from_the_sky(s, true)]))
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
