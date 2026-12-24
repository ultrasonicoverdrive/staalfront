//! WP11.12k: the wheeled vehicles and the vessels of set v6 (`v6/wheeled.rs`, `v6/vessels.rs`). Node trees and
//! anchors, triangles in the budget, the team colour (share, stripe widths), the layout numbers of
//! `model_paint_vehicle.ron` as literals (and the mapping from the file's numbers to the model: axles, tyres), the
//! tinted glass, the tread, the neutral models' colours, the painter's look per stem, and refusals of a bad file.

use std::sync::OnceLock;

use sf_model_gen::kit::{Model, Node};
use sf_model_gen::paint::config::Config;
use sf_model_gen::palette::slot::{ACCENT, METAL, RUBBER, STOWAGE, TEAM};
use sf_model_gen::stages::team_share;
use sf_model_gen::v6::kit::VehicleConfig;
use sf_model_gen::v6::kit::config::VEHICLE_RON;
use sf_model_gen::v6::{vessels, wheeled};

/// The eight stems: the six wheeled ones, then the two vessels.
const ALL: [&str; 8] = [
    "meridian_light_transport",
    "meridian_amphibious_transport",
    "meridian_repair_truck",
    "veyran_repair_truck",
    "veyran_transport_truck",
    "neutral_supply_truck",
    "veyran_gunboat",
    "neutral_ferry",
];

fn build(stem: &str) -> Model {
    if wheeled::parts_of(stem).is_some() {
        wheeled::model(stem)
    } else {
        vessels::model(stem)
    }
}

fn models() -> &'static [Model] {
    static M: OnceLock<Vec<Model>> = OnceLock::new();
    M.get_or_init(|| ALL.iter().map(|s| build(s)).collect())
}

fn model(stem: &str) -> &'static Model {
    models().iter().find(|m| m.stem == stem).expect(stem)
}

fn kit() -> VehicleConfig {
    VehicleConfig::shipped()
}

fn tree(n: &Node) -> Vec<(String, [i32; 3], usize)> {
    let mut v = vec![(n.name.clone(), n.at, n.children.len())];
    for c in &n.children {
        v.extend(tree(c));
    }
    v
}

#[test]
fn the_stems_kinds_and_factions_are_these() {
    assert_eq!(
        wheeled::STEMS,
        [
            "meridian_light_transport",
            "meridian_amphibious_transport",
            "meridian_repair_truck",
            "veyran_repair_truck",
            "veyran_transport_truck",
            "neutral_supply_truck",
        ]
    );
    assert_eq!(vessels::STEMS, ["veyran_gunboat", "neutral_ferry"]);
    assert_eq!(
        wheeled::Kind::ALL.map(wheeled::Kind::role),
        [
            "light_transport",
            "amphibious_transport",
            "repair_truck",
            "transport_truck",
            "supply_truck"
        ]
    );
    for (stem, faction) in [
        ("meridian_light_transport", "meridian"),
        ("veyran_repair_truck", "veyran"),
        ("neutral_supply_truck", "neutral"),
    ] {
        let (_, f, _) = wheeled::parts_of(stem).unwrap();
        assert_eq!(f, faction, "{stem}");
    }
    // Not these: a tank, a stem without a faction, a vehicle that is not wheeled, a stem of the other module.
    for s in [
        "meridian_heavy_tank",
        "repair_truck",
        "veyran_harvester",
        "veyran_gunboat",
    ] {
        assert!(wheeled::parts_of(s).is_none(), "{s}");
    }
    assert_eq!(model("neutral_ferry").stem, "neutral_ferry");
}

#[test]
fn every_model_keeps_the_node_tree_and_the_anchors_of_set_v5() {
    for m in models() {
        for (l, lod) in m.lods.iter().enumerate() {
            let t = tree(lod);
            let mut want: Vec<(String, [i32; 3], usize)> = vec![
                (format!("{}_LOD{l}", m.stem), [0, 0, 0], 1),
                ("hull".into(), [0, 0, 0], 1),
            ];
            want.extend(match m.stem.as_str() {
                "veyran_gunboat" => vec![
                    ("turret".into(), [4000, 1400, 0], 1),
                    ("barrel".into(), [800, 300, 0], 1),
                    ("muzzle".into(), [2700, 0, 0], 0),
                ],
                "neutral_ferry" => vec![
                    ("turret".into(), [0, 1100, 0], 1),
                    ("barrel".into(), [0, 0, 0], 0),
                ],
                "meridian_amphibious_transport" => vec![
                    ("turret".into(), [0, 1580, 0], 1),
                    ("barrel".into(), [0, 0, 0], 0),
                ],
                _ => vec![
                    ("turret".into(), [0, 1000, 0], 1),
                    ("barrel".into(), [0, 0, 0], 0),
                ],
            });
            assert_eq!(t, want, "{} LOD{l}", m.stem);
        }
    }
    // The gunboat's muzzle anchor is the end of the file's barrel.
    let g = kit().hull("veyran_gunboat").clone();
    assert_eq!(
        model("veyran_gunboat").lods[0].find("muzzle").unwrap().at[0],
        g.muzzle_x
    );
}

/// The measured triangles per level, inside the budget of 4000 / 1200 / 300.
#[test]
fn the_models_are_inside_the_triangle_budget_and_pinned() {
    let (b0, b1, b2) = kit().budget;
    let pins: [(&str, [usize; 3]); 8] = [
        ("meridian_light_transport", [3116, 646, 248]),
        ("meridian_amphibious_transport", [3514, 774, 150]),
        ("meridian_repair_truck", [3510, 796, 284]),
        ("veyran_repair_truck", [3456, 766, 286]),
        ("veyran_transport_truck", [3540, 892, 216]),
        ("neutral_supply_truck", [2686, 590, 190]),
        ("veyran_gunboat", [2342, 654, 152]),
        ("neutral_ferry", [2356, 576, 260]),
    ];
    for (stem, want) in pins {
        let t = model(stem).triangles();
        assert_eq!(t, want, "{stem}");
        assert!(
            t[0] < b0 as usize && t[1] < b1 as usize && t[2] < b2 as usize,
            "{stem}: {t:?}"
        );
        assert!(t[0] > t[1] && t[1] > t[2], "{stem}: {t:?}");
    }
}

#[test]
fn the_models_are_the_same_every_time() {
    for stem in ALL {
        let again = build(stem);
        let first = model(stem);
        for (a, b) in first.lods.iter().zip(&again.lods) {
            assert_eq!(tree(a), tree(b), "{stem}");
            assert_eq!(a.world_tris(), b.world_tris(), "{stem}");
        }
    }
}

#[test]
fn the_team_colour_is_thin_worn_stripes_and_the_share_stays_in_the_rule() {
    // G-C1: no stripe wider than 1.2 m, the top-down share 10-18 % at level 0 (gate change of 17-12-2026) and what the
    // checker takes (5-40 %) at the others. The G-C1 share is held on the shipped file's painted mask in
    // `tests/vehicles.rs`; the unpainted `team` geometry measured here also stays inside 10-18 %. The two neutral models have no player colour at all.
    for m in models() {
        if m.stem.starts_with("neutral") {
            // The third slot is the second light paint, `paint3` (the neutral models' slot of `team`).
            assert!(m.team().is_none(), "{}", m.stem);
            assert_eq!(m.materials[TEAM.0 as usize].name, "paint3", "{}", m.stem);
            continue;
        }
        let share = team_share(&m.lods[0].world_tris(), 400);
        println!("{}: team share {share:.3}", m.stem);
        assert!((0.10..=0.18).contains(&share), "{}: {share}", m.stem);
        for lod in [1, 2] {
            let s = team_share(&m.lods[lod].world_tris(), 400);
            assert!((0.05..=0.40).contains(&s), "{} LOD{lod}: {s}", m.stem);
        }
        // Every team triangle is at most 1.2 m long in X, in every level.
        for lod in &m.lods {
            let strips: Vec<_> = lod
                .world_tris()
                .into_iter()
                .filter(|t| t.mat == TEAM)
                .collect();
            assert!(!strips.is_empty(), "{}", m.stem);
            for t in strips {
                let lo = t.v.iter().map(|p| p[0]).min().unwrap();
                let hi = t.v.iter().map(|p| p[0]).max().unwrap();
                assert!(hi - lo <= 1200, "{}: {lo}..{hi}", m.stem);
            }
        }
    }
}

/// The layout numbers of the file, as literals: tyres, axles, the named numbers and the stripes of every stem.
#[test]
fn the_layout_numbers_of_the_file_are_these() {
    let k = kit();
    let stems: Vec<&str> = k.hulls.iter().map(|h| h.stem.as_str()).collect();
    assert_eq!(
        stems,
        [
            "meridian_light_transport",
            "meridian_amphibious_transport",
            "meridian_repair_truck",
            "veyran_repair_truck",
            "veyran_transport_truck",
            "neutral_supply_truck",
            "veyran_gunboat",
            "neutral_ferry",
        ]
    );
    let row = |s: &str| {
        let h = k.hull(s);
        (h.tyre, h.z_out, h.axles.clone())
    };
    assert_eq!(
        row("meridian_light_transport"),
        ((500, 300), 1150, vec![-1800, -700, 1700])
    );
    assert_eq!(
        row("meridian_amphibious_transport"),
        ((520, 380), 1500, vec![-1900, 0, 1900])
    );
    assert_eq!(
        row("meridian_repair_truck"),
        ((500, 380), 1200, vec![-2000, -850, 1700])
    );
    assert_eq!(
        row("veyran_repair_truck"),
        ((500, 380), 1200, vec![-2000, -850, 1700])
    );
    assert_eq!(
        row("veyran_transport_truck"),
        ((500, 380), 1200, vec![-2000, -900, 1700])
    );
    assert_eq!(
        row("neutral_supply_truck"),
        ((500, 380), 1200, vec![-1400, 1750])
    );
    assert_eq!(row("veyran_gunboat"), ((0, 0), 0, vec![]));
    assert_eq!(row("neutral_ferry"), ((0, 0), 0, vec![]));
    let dims = |s: &str| -> Vec<(String, i32)> { k.hull(s).dims.clone() };
    let d = |v: &[(&str, i32)]| -> Vec<(String, i32)> {
        v.iter().map(|(n, x)| ((*n).to_owned(), *x)).collect()
    };
    assert_eq!(
        dims("meridian_light_transport"),
        d(&[
            ("deck", 1000),
            ("cab_roof", 2150),
            ("back", -2750),
            ("nose", 2800),
            ("belt_low", 1300),
            ("belt_high", 1700),
            ("hood_front", 2560),
            ("screen_base", 1550),
            ("screen_top", 1150),
            ("low_half", 820),
            ("belt_half", 1100),
            ("roof_half", 900),
            ("cab_back", -300),
            ("ring_x", 350)
        ])
    );
    assert_eq!(
        dims("meridian_amphibious_transport"),
        d(&[
            ("stern", -3300),
            ("bow", 3350),
            ("rim", 1500),
            ("hull_half_z", 1250),
            ("cab_back", 100),
            ("cab_front", 2650),
            ("cab_roof", 2600),
            ("roof_half_z", 600)
        ])
    );
    for s in ["meridian_repair_truck", "veyran_repair_truck"] {
        assert_eq!(
            dims(s),
            d(&[
                ("back", -2900),
                ("front", 2950),
                ("cab_back", 200),
                ("cab_front", 1500),
                ("deck", 1000),
                ("cab_roof", 2300),
                ("hood_top", 1700)
            ]),
            "{s}"
        );
    }
    assert_eq!(
        dims("veyran_transport_truck"),
        d(&[
            ("back", -2900),
            ("front", 2950),
            ("cab_back", 400),
            ("cab_front", 1550),
            ("deck", 1000),
            ("cab_roof", 2300),
            ("hood_top", 1700),
            ("box_top", 2650)
        ])
    );
    assert_eq!(
        dims("neutral_supply_truck"),
        d(&[
            ("back", -2850),
            ("front", 2950),
            ("cab_back", 200),
            ("cab_front", 1450),
            ("deck", 1000),
            ("cab_roof", 2300),
            ("hood_top", 1650),
            ("board_top", 1850),
            ("bed_half_z", 1000)
        ])
    );
    assert_eq!(
        dims("veyran_gunboat"),
        d(&[
            ("deck", 1400),
            ("deck_half_z", 2450),
            ("stern_x", -9000),
            ("bridge_x", -300),
            ("mast_h", 1450),
            ("aft_x", -2500),
            ("fc_x", 4900),
            ("fc_h", 650),
            ("rake", 400),
            ("bulwark_h", 250),
            ("house_back", 3000),
            ("house_front", 1100),
            ("house_half_z", 1950),
            ("house_h", 1100),
            ("bridge_dx", 200),
            ("bridge_h", 850)
        ])
    );
    assert_eq!(
        dims("neutral_ferry"),
        d(&[
            ("deck", 1100),
            ("bulwark_top", 1800),
            ("half_x", 10500),
            ("half_z", 4450),
            ("house_z", 2800),
            ("house_hx", 2500),
            ("house_hz", 1400),
            ("house_h", 1700),
            ("bridge_hx", 1700),
            ("bridge_hz", 1150),
            ("bridge_h", 1000)
        ])
    );
    // The stripes, by stem and group.
    let st = |s: &str, g: &str| k.hull(s).stripes(g).to_vec();
    assert_eq!(
        st("meridian_light_transport", "bonnet"),
        [(1750, 1900), (2050, 2200)]
    );
    assert_eq!(st("meridian_light_transport", "roof"), [(800, 950)]);
    assert_eq!(
        st("meridian_light_transport", "floor"),
        [(-2300, -2100), (-1500, -1300)]
    );
    assert_eq!(st("meridian_light_transport", "side"), [(-520, -340)]);
    assert_eq!(st("meridian_light_transport", "cab_side"), [(-260, -180)]);
    assert_eq!(st("meridian_amphibious_transport", "bow"), [(2750, 3050)]);
    assert_eq!(st("meridian_amphibious_transport", "roof"), [(500, 800)]);
    assert_eq!(
        st("meridian_amphibious_transport", "hold"),
        [(-2900, -2600), (-1700, -1400), (-500, -200)]
    );
    assert_eq!(
        st("meridian_amphibious_transport", "cab_side"),
        [(450, 750)]
    );
    assert_eq!(
        st("meridian_amphibious_transport", "hull_side"),
        [(-1900, -1600)]
    );
    for s in ["meridian_repair_truck", "veyran_repair_truck"] {
        assert_eq!(st(s, "hood"), [(1800, 2050), (2250, 2500)], "{s}");
        assert_eq!(st(s, "roof"), [(350, 600), (800, 1050)], "{s}");
        assert_eq!(st(s, "cab_side"), [(300, 600)], "{s}");
        assert_eq!(st(s, "boom"), [(450, 700), (950, 1200)], "{s}");
        assert_eq!(st(s, "bed"), [(-2200, -1950), (-1600, -1350)], "{s}");
    }
    assert_eq!(st("veyran_transport_truck", "side"), [(-1900, -1600)]);
    assert_eq!(
        st("veyran_transport_truck", "hood"),
        [(1800, 2100), (2300, 2600)]
    );
    assert_eq!(
        st("veyran_transport_truck", "box"),
        [(-2650, -2350), (-1250, -950)]
    );
    assert_eq!(st("veyran_transport_truck", "cab_side"), [(550, 850)]);
    assert!(k.hull("neutral_supply_truck").stripes.is_empty());
    assert!(k.hull("neutral_ferry").stripes.is_empty());
    assert_eq!(
        st("veyran_gunboat", "deck"),
        [
            (-8700, -8400),
            (-8100, -7800),
            (-5800, -5500),
            (-5200, -4900),
            (2200, 2500),
            (2900, 3200)
        ]
    );
    assert_eq!(st("veyran_gunboat", "bow"), [(6000, 6300), (6700, 7000)]);
    assert_eq!(st("veyran_gunboat", "bridge"), [(-400, -150), (50, 300)]);
    assert_eq!(
        st("veyran_gunboat", "house"),
        [(-2300, -2050), (-1700, -1450)]
    );
    assert_eq!(st("veyran_gunboat", "turret"), [(-500, -250), (0, 250)]);
    assert_eq!(st("veyran_gunboat", "side"), [(-7600, -7340), (2600, 2860)]);
    let g = k.hull("veyran_gunboat");
    assert_eq!(
        g.barrel,
        [
            (140, 0),
            (140, 1700),
            (180, 1760),
            (180, 2200),
            (140, 2260),
            (140, 2700)
        ]
    );
    assert_eq!((g.barrel_segs, g.muzzle_x), (8, 2700));
    for s in ALL {
        if s != "veyran_gunboat" {
            assert!(k.hull(s).barrel.is_empty(), "{s}");
            assert_eq!(k.hull(s).muzzle_x, 0, "{s}");
        }
    }
}

/// The metal discs of the tyres on the `+Z` side: `(centre x, diameter)` of every connected group of metal triangles
/// lying in the plane `z = z_out` (a tyre's outer face), the way the sheet test finds road wheels.
fn tyre_faces(m: &Model, z_out: i32) -> Vec<(i32, i32)> {
    let tris: Vec<_> = m.lods[0]
        .world_tris()
        .into_iter()
        .filter(|t| t.mat == METAL && t.v.iter().all(|p| p[2] == z_out))
        .collect();
    // Union the triangles that share a corner.
    let mut parent: Vec<usize> = (0..tris.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut seen: std::collections::BTreeMap<[i32; 3], usize> = std::collections::BTreeMap::new();
    for (i, t) in tris.iter().enumerate() {
        for v in &t.v {
            if let Some(&j) = seen.get(v) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            } else {
                seen.insert(*v, i);
            }
        }
    }
    let mut boxes: std::collections::BTreeMap<usize, (i32, i32)> =
        std::collections::BTreeMap::new();
    for (i, t) in tris.iter().enumerate() {
        let r = root(&mut parent, i);
        let (lo, hi) = (
            t.v.iter().map(|p| p[0]).min().unwrap(),
            t.v.iter().map(|p| p[0]).max().unwrap(),
        );
        let e = boxes.entry(r).or_insert((lo, hi));
        *e = (e.0.min(lo), e.1.max(hi));
    }
    let mut faces: Vec<(i32, i32)> = boxes
        .values()
        .map(|b| ((b.0 + b.1) / 2, b.1 - b.0))
        .collect();
    faces.sort_unstable();
    faces
}

/// The file's tyres and axles reach the model: on every wheeled model there is one tyre face of the file's diameter at
/// each axle (the metal cap of the tyre, three quarters of the tyre's radius), at the file's outer face, on the right side.
#[test]
fn the_files_axles_and_tyres_are_what_the_models_stand_on() {
    let k = kit();
    for stem in wheeled::STEMS {
        let h = k.hull(stem);
        let faces: Vec<(i32, i32)> = tyre_faces(model(stem), h.z_out)
            .into_iter()
            .filter(|f| f.1 == 2 * (h.tyre.0 * 3 / 4))
            .collect();
        let want: Vec<(i32, i32)> = h
            .axles
            .iter()
            .map(|&x| (x, 2 * (h.tyre.0 * 3 / 4)))
            .collect();
        assert_eq!(faces, want, "{stem}");
    }
}

/// The kit's tread ribs are on every tyre at level 0 (16 ribs of 12 triangles on each of the tyres of both sides) and
/// not in the others.
#[test]
fn the_tyres_carry_the_kits_tread_at_level_zero_only() {
    let k = kit();
    let ribs = k.gear.tyre_tread.ribs as usize;
    for stem in wheeled::STEMS {
        let n = k.hull(stem).axles.len();
        let rubber = |lod: usize| {
            model(stem).lods[lod]
                .world_tris()
                .iter()
                .filter(|t| t.mat == RUBBER)
                .count()
        };
        assert!(rubber(0) >= 2 * n * ribs * 12, "{stem}: {}", rubber(0));
        // The ribs add `ribs * 12` triangles to a tyre; the far levels have the tyre's cylinder only.
        assert!(rubber(1) < 2 * n * 40, "{stem}: {}", rubber(1));
    }
}

/// Tinted glass: Meridian's glass is its dark accent, Veyran's and the neutral models' the paint darkened to a blue-grey
/// (tone 520). The triangles of glass in levels 0 and 1 are pinned per model (on the Meridian models the count is the
/// accent slot, which also holds a few small dark parts).
#[test]
fn every_model_has_tinted_glass_in_the_first_two_levels() {
    let want: [(&str, usize, usize); 8] = [
        ("meridian_light_transport", 144, 48),
        ("meridian_amphibious_transport", 84, 48),
        ("meridian_repair_truck", 140, 48),
        ("veyran_repair_truck", 48, 48),
        ("veyran_transport_truck", 144, 48),
        ("neutral_supply_truck", 48, 48),
        ("veyran_gunboat", 116, 72),
        ("neutral_ferry", 248, 72),
    ];
    for (stem, g0, g1) in want {
        let m = model(stem);
        let glass = |lod: usize| -> usize {
            m.lods[lod]
                .world_tris()
                .iter()
                .filter(|t| {
                    if stem.starts_with("meridian") {
                        t.mat == ACCENT
                    } else {
                        t.tone == 520
                    }
                })
                .count()
        };
        assert_eq!((glass(0), glass(1)), (g0, g1), "{stem}");
    }
}

#[test]
fn the_materials_are_seven_with_the_brown_and_six_on_the_neutral_models() {
    for m in models() {
        let n = if m.stem.starts_with("neutral") { 6 } else { 7 };
        assert_eq!(m.materials.len(), n, "{}", m.stem);
        let brown = m.lods[0]
            .world_tris()
            .iter()
            .filter(|t| t.mat == STOWAGE)
            .count();
        if m.stem.starts_with("neutral") {
            assert_eq!(brown, 0, "{}", m.stem);
        } else if m.stem.contains("transport") || m.stem.contains("repair") {
            assert!(brown >= 12, "{}: {brown}", m.stem);
        }
    }
    // The neutral truck's wood (boards, crates) is the accent slot, a brown on that faction.
    let wood = model("neutral_supply_truck").lods[0]
        .world_tris()
        .iter()
        .filter(|t| t.mat == ACCENT && t.tone != 520)
        .count();
    assert!(wood >= 100, "{wood}");
    assert_eq!(
        model("neutral_supply_truck").materials[5].srgb,
        [122, 74, 48]
    );
}

/// The ferry has its wheelhouse on the `+Z` side, a ramp at each end; the gunboat's forward turret sits at 4000.
#[test]
fn the_ferry_has_its_house_on_one_side_and_a_ramp_at_each_end() {
    let m = model("neutral_ferry");
    let tris = m.lods[0].world_tris();
    // Everything above the cabin's roof (y over 2900) is the bridge and its mast: all on the +Z side.
    assert!(
        tris.iter()
            .filter(|t| t.v.iter().all(|p| p[1] > 2900))
            .all(|t| t.v.iter().all(|p| p[2] > 0)),
        "the bridge is on the +Z side"
    );
    // A ramp: a plank (accent) face sloping below the deck at each end.
    for sign in [-1, 1] {
        let ramp = tris
            .iter()
            .filter(|t| {
                t.mat == ACCENT
                    && t.v.iter().all(|p| p[0] * sign > 10100)
                    && t.v.iter().any(|p| p[1] < 1100)
            })
            .count();
        assert!(ramp >= 2, "ramp at {sign}: {ramp}");
    }
}

#[test]
fn the_painter_takes_the_look_of_the_stem_for_all_eight() {
    let k = kit();
    let base = Config::shipped();
    for stem in ALL {
        assert!(k.paint.looks.iter().any(|l| l.stem == stem), "{stem}");
        let cfg = base.for_model(stem).with_vehicle_look(stem, kit().paint);
        // WP11.19a: the gunboat alone is a pale cool grey, so its body reads on the moving water (terrain_readability).
        let want = if stem.starts_with("meridian") {
            [172, 154, 116]
        } else if stem == "veyran_gunboat" {
            [214, 222, 240]
        } else if stem.starts_with("veyran") {
            [150, 162, 176]
        } else {
            [176, 178, 170]
        };
        assert_eq!(cfg.camo.base, want, "{stem}");
        assert_eq!(cfg.team.min_ny, -1000, "{stem}");
        assert!(cfg.vehicle.as_ref().unwrap().team_wear.is_some(), "{stem}");
    }
}

#[test]
fn the_vehicles_of_the_module_are_painted_with_their_own_look() {
    // `sf_model_gen::vehicles()` takes the wheeled and vessel recipes: the first level's triangles of a painted
    // model are those of the recipe's model.
    for stem in ["meridian_light_transport", "neutral_ferry"] {
        let v = if wheeled::parts_of(stem).is_some() {
            wheeled::vehicle(stem)
        } else {
            vessels::vehicle(stem)
        };
        assert_eq!(v.model.triangles(), model(stem).triangles(), "{stem}");
        assert!(v.painted.glb.len() > 100_000, "{stem}");
    }
}

fn replace(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn a_bad_hull_look_is_refused_with_the_field_named() {
    let text = VEHICLE_RON.replace("\r\n", "\n");
    let t = text.as_str();
    let err = |bad: String| VehicleConfig::parse(&bad).unwrap_err();
    // A stripe wider than 1.2 m (G-C1).
    let e = err(replace(t, "(1750, 1900)", "(1750, 3500)"));
    assert!(
        e.contains("hulls.meridian_light_transport.stripes.bonnet"),
        "{e}"
    );
    // Axles that do not rise, and fewer than two.
    let e = err(replace(
        t,
        "axles: [-1800, -700, 1700]",
        "axles: [-700, -1800, 1700]",
    ));
    assert!(e.contains("hulls.meridian_light_transport.axles"), "{e}");
    let e = err(replace(t, "axles: [-1400, 1750]", "axles: [1750]"));
    assert!(e.contains("hulls.neutral_supply_truck.axles"), "{e}");
    // A tyre out of range, a vessel with axles, a muzzle that is not the barrel's end, a muzzle without a barrel.
    let e = err(replace(t, "tyre: (500, 300)", "tyre: (5, 300)"));
    assert!(e.contains("hulls.meridian_light_transport.tyre"), "{e}");
    let e = err(replace(
        t,
        "stem: \"veyran_gunboat\",\n            tyre: (0, 0),\n            z_out: 0,\n            axles: [],",
        "stem: \"veyran_gunboat\",\n            tyre: (0, 0),\n            z_out: 0,\n            axles: [1000, 2000],",
    ));
    assert!(
        e.contains("hulls.veyran_gunboat") && e.contains("vessel"),
        "{e}"
    );
    let e = err(replace(t, "muzzle_x: 2700", "muzzle_x: 2800"));
    assert!(
        e.contains("hulls.veyran_gunboat") && e.contains("muzzle"),
        "{e}"
    );
    let e = err(replace(
        t,
        "barrel: [],\n            barrel_segs: 8,\n            muzzle_x: 0,",
        "barrel: [],\n            barrel_segs: 8,\n            muzzle_x: 7,",
    ));
    assert!(e.contains("no barrel"), "{e}");
    // A dim twice, a stem twice, and a stem or a name the file does not have.
    let e = err(replace(
        t,
        "(\"deck\", 1000), (\"cab_roof\", 2150)",
        "(\"deck\", 1000), (\"deck\", 2150)",
    ));
    assert!(e.contains("twice"), "{e}");
    let e = err(replace(
        t,
        "stem: \"veyran_repair_truck\",",
        "stem: \"meridian_repair_truck\",",
    ));
    assert!(e.contains("twice"), "{e}");
    assert!(
        std::panic::catch_unwind(|| VehicleConfig::shipped()
            .hull("meridian_heavy_tank")
            .stem
            .len())
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| VehicleConfig::shipped().hull("neutral_ferry").dim("wing"))
            .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| VehicleConfig::shipped()
            .hull("neutral_ferry")
            .stripes("deck")
            .len())
        .is_err()
    );
}

/// The eight committed files pass the checker with no finding (the `lod-size` rule among them: the far level keeps the
/// whip antenna as a thin box, the `team-mask` rule: 3 to 18 % of the visible texels).
#[test]
fn the_eight_committed_files_pass_the_checker_with_no_finding() {
    let checker = sf_asset_check::Checker::embedded();
    for stem in ALL {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/set_v6")
            .join(format!("{stem}.glb"));
        let r = checker.check_bytes(&format!("{stem}.glb"), &std::fs::read(path).unwrap());
        assert_eq!(
            r.status(),
            sf_asset_check::Status::Pass,
            "{stem}: {:#?}",
            r.findings
        );
        assert!(r.findings.is_empty(), "{stem}: {:#?}", r.findings);
    }
}
