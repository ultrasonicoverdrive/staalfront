//! WP11.12j2: the light tanks, the siege artillery and the harvesters of set v6 (`v6/tracked.rs`). Node trees and
//! anchors, triangles in the budget, the team colour (share, stripe widths, which surface a stripe lies on), the
//! look numbers of `model_paint_vehicle.ron` as literals (and the mapping from the file's numbers to the model),
//! the painter's look per stem, and refusals of a bad file.

use std::sync::OnceLock;

use sf_model_gen::kit::{Model, Node};
use sf_model_gen::paint::config::Config;
use sf_model_gen::palette::slot::{STOWAGE, TEAM};
use sf_model_gen::stages::team_share;
use sf_model_gen::units::Style;
use sf_model_gen::v6::kit::VehicleConfig;
use sf_model_gen::v6::kit::config::{UnitLook, VEHICLE_RON};
use sf_model_gen::v6::tracked::{self, Kind, STEMS};

fn kit() -> VehicleConfig {
    VehicleConfig::shipped()
}

/// The six models, in the order of [`STEMS`].
fn models() -> &'static [Model] {
    static M: OnceLock<Vec<Model>> = OnceLock::new();
    M.get_or_init(|| {
        STEMS
            .iter()
            .map(|s| {
                let (kind, style) = tracked::parts_of(s).expect("a stem of the module");
                tracked::model(kind, style)
            })
            .collect()
    })
}

fn model(stem: &str) -> &'static Model {
    models().iter().find(|m| m.stem == stem).expect(stem)
}

fn tree(n: &Node) -> Vec<(String, [i32; 3], usize)> {
    let mut v = vec![(n.name.clone(), n.at, n.children.len())];
    for c in &n.children {
        v.extend(tree(c));
    }
    v
}

#[test]
fn the_stems_and_their_kinds_and_styles_are_these() {
    assert_eq!(
        STEMS,
        [
            "meridian_light_tank",
            "veyran_light_tank",
            "meridian_siege_artillery",
            "veyran_siege_artillery",
            "meridian_harvester",
            "veyran_harvester",
        ]
    );
    for (i, s) in STEMS.iter().enumerate() {
        let (kind, style) = tracked::parts_of(s).unwrap();
        assert_eq!(kind, Kind::ALL[i / 2], "{s}");
        assert_eq!(
            style,
            if i % 2 == 0 {
                Style::Round
            } else {
                Style::Angular
            },
            "{s}"
        );
        assert_eq!(model(s).stem, *s);
    }
    assert_eq!(
        Kind::ALL.map(Kind::role),
        ["light_tank", "siege_artillery", "harvester"]
    );
    // Not these: the heavy tanks, the other vehicles, a stem without a faction.
    for s in ["meridian_heavy_tank", "meridian_repair_truck", "harvester"] {
        assert!(tracked::parts_of(s).is_none(), "{s}");
    }
}

#[test]
fn every_model_keeps_the_node_tree_and_the_anchors_of_set_v5() {
    for m in models() {
        let (kind, _) = tracked::parts_of(&m.stem).unwrap();
        for (l, lod) in m.lods.iter().enumerate() {
            let t = tree(lod);
            let root = (format!("{}_LOD{l}", m.stem), [0, 0, 0], 1);
            let mut want: Vec<(String, [i32; 3], usize)> = vec![root];
            want.extend(match kind {
                Kind::LightTank => vec![
                    ("hull".into(), [0, 0, 0], 1),
                    ("turret".into(), [-100, 1150, 0], 1),
                    ("barrel".into(), [1250, 420, 0], 1),
                    ("muzzle".into(), [2300, 0, 0], 0),
                ],
                Kind::SiegeArtillery => vec![
                    ("hull".into(), [0, 0, 0], 1),
                    ("turret".into(), [-1000, 1100, 0], 1),
                    ("barrel".into(), [300, 1450, 0], 1),
                    ("muzzle".into(), [4000, 0, 0], 0),
                ],
                Kind::Harvester => vec![
                    ("hull".into(), [0, 0, 0], 2),
                    ("turret".into(), [0, 1580, 0], 1),
                    ("barrel".into(), [0, 0, 0], 0),
                    ("load".into(), [-1450, 2560, 0], 0),
                ],
            });
            assert_eq!(t, want, "{} LOD{l}", m.stem);
        }
        // The barrel and the muzzle anchor are the file's numbers.
        let look = kit().unit(&m.stem).clone();
        if kind != Kind::Harvester {
            let muzzle = m.lods[0].find("muzzle").unwrap();
            assert_eq!(muzzle.at[0], look.muzzle_x, "{}", m.stem);
        }
    }
}

/// The measured triangles per level of the six models, inside the budget of 4000 / 1200 / 300.
#[test]
fn the_models_are_inside_the_triangle_budget_and_pinned() {
    let (b0, b1, b2) = kit().budget;
    let pins: [(&str, [usize; 3]); 6] = [
        ("meridian_light_tank", [3790, 984, 114]),
        ("veyran_light_tank", [3678, 916, 138]),
        ("meridian_siege_artillery", [3918, 1132, 260]),
        ("veyran_siege_artillery", [3750, 1032, 236]),
        ("meridian_harvester", [3994, 1190, 286]),
        ("veyran_harvester", [3620, 1012, 240]),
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
    for stem in STEMS {
        let (kind, style) = tracked::parts_of(stem).unwrap();
        let again = tracked::model(kind, style);
        let first = model(stem);
        for (a, b) in first.lods.iter().zip(&again.lods) {
            assert_eq!(tree(a), tree(b), "{stem}");
            assert_eq!(a.world_tris(), b.world_tris(), "{stem}");
        }
    }
}

#[test]
fn the_team_colour_is_thin_worn_stripes_and_the_share_stays_in_the_rule() {
    // G-C1: no stripe wider than 1.2 m. The top-down team share of 10-18 % (gate change of 17-12-2026) is held on the
    // shipped file's painted mask (`tests/vehicles.rs`); the unpainted `team` geometry measured here sits lower, as the
    // painter grows the mask into its border (heavy tanks: 8.4 % geometry against 16.0 % mask), so 8-18 % at level 0
    // and what the checker takes (5-40 %) at the others.
    for m in models() {
        let share = team_share(&m.lods[0].world_tris(), 400);
        println!("{}: team share {share:.3}", m.stem);
        assert!((0.08..=0.18).contains(&share), "{}: {share}", m.stem);
        for lod in [1, 2] {
            let s = team_share(&m.lods[lod].world_tris(), 400);
            assert!((0.05..=0.40).contains(&s), "{} LOD{lod}: {s}", m.stem);
        }
        // Every team triangle of the hull is at most 1.2 m long in X, in every level.
        for lod in &m.lods {
            let hull = lod.find("hull").unwrap();
            let strips: Vec<_> = hull.mesh.tris.iter().filter(|t| t.mat == TEAM).collect();
            assert!(!strips.is_empty(), "{}", m.stem);
            for t in strips {
                let lo = t.v.iter().map(|p| p[0]).min().unwrap();
                let hi = t.v.iter().map(|p| p[0]).max().unwrap();
                assert!(hi - lo <= 1200, "{}: {lo}..{hi}", m.stem);
            }
        }
    }
    // Every stripe of the file is at most 1.2 m wide, and the file has them.
    let k = kit();
    for u in &k.units {
        let n: usize = [&u.deck_stripes, &u.roof_stripes, &u.flank_stripes]
            .iter()
            .map(|v| v.len())
            .sum();
        assert!(n >= 6, "{}", u.stem);
        for (a, b) in u
            .deck_stripes
            .iter()
            .chain(&u.roof_stripes)
            .chain(&u.flank_stripes)
        {
            assert!(*b - *a <= 1200 && *b > *a, "{}", u.stem);
        }
    }
}

/// The light tank's and the siege artillery's flank stripes lie on the turret's or casemate's walls in levels 0
/// and 1 and are none in level 2; the harvester's lie on the bin's walls.
#[test]
fn the_flank_stripes_exist_in_levels_zero_and_one_and_not_in_level_two() {
    for m in models() {
        let flank = |lod: usize| {
            m.lods[lod]
                .world_tris()
                .iter()
                .filter(|t| t.mat == TEAM && t.v.iter().all(|p| p[2].abs() > 800 && p[1] > 700))
                .filter(|t| {
                    // A stripe quad stands on a wall: its normal looks sideways or up-and-out, not straight up.
                    let n = t.normal();
                    n[2] != 0 && n[1].abs() < n[2].abs() * 8
                })
                .count()
        };
        assert!(flank(0) >= 8, "{}: {}", m.stem, flank(0));
        assert!(flank(1) >= 8, "{}: {}", m.stem, flank(1));
        assert_eq!(flank(2), 0, "{}", m.stem);
    }
}

/// On the harvester a roof stripe lies on the cab roof when it begins in front of the cab's front (x under 1650)
/// and on the bonnet from there on: two heights, 2350 and 1450 (+ 14 mm of stripe).
#[test]
fn the_harvesters_roof_stripes_lie_on_the_cab_roof_and_on_the_bonnet() {
    for stem in ["meridian_harvester", "veyran_harvester"] {
        let u = kit().unit(stem).clone();
        let hull = model(stem).lods[0].find("hull").unwrap().mesh.clone();
        for (x0, x1) in &u.roof_stripes {
            let want = if *x0 >= 1650 { 1464 } else { 2364 };
            let found = hull.tris.iter().any(|t| {
                t.mat == TEAM
                    && t.v.iter().all(|p| p[1] == want)
                    && t.v.iter().all(|p| p[0] >= *x0 && p[0] <= *x1)
            });
            assert!(found, "{stem}: stripe {x0}..{x1} at {want}");
        }
    }
}

#[test]
fn the_stowage_is_brown_on_every_model() {
    for m in models() {
        let brown: usize = m
            .lods
            .iter()
            .map(|l| l.world_tris().iter().filter(|t| t.mat == STOWAGE).count())
            .sum();
        assert!(brown >= 20, "{}: {brown}", m.stem);
        // The harvesters have three more: the ore in their bin.
        let want = if m.stem.ends_with("harvester") { 10 } else { 7 };
        assert_eq!(m.materials.len(), want, "{}: the seventh material", m.stem);
    }
}

#[test]
fn the_look_numbers_of_the_file_are_these() {
    let k = kit();
    let stems: Vec<&str> = k.units.iter().map(|u| u.stem.as_str()).collect();
    assert_eq!(stems, STEMS);
    let row = |u: &UnitLook| {
        (
            u.gear_permille,
            u.barrel_segs,
            u.brake,
            u.muzzle_x,
            u.deck_half_z,
            u.roof_half_z,
        )
    };
    let by = |s: &str| k.unit(s).clone();
    assert_eq!(
        row(&by("meridian_light_tank")),
        (800, 16, (100, 170), 2300, 1350, 400)
    );
    assert_eq!(
        row(&by("veyran_light_tank")),
        (800, 8, (0, 0), 2300, 1350, 560)
    );
    assert_eq!(
        row(&by("meridian_siege_artillery")),
        (700, 16, (230, 280), 4000, 1450, 800)
    );
    assert_eq!(
        row(&by("veyran_siege_artillery")),
        (700, 8, (240, 280), 4000, 1450, 800)
    );
    assert_eq!(
        row(&by("meridian_harvester")),
        (600, 8, (0, 0), 0, 1550, 800)
    );
    assert_eq!(row(&by("veyran_harvester")), (600, 8, (0, 0), 0, 1550, 700));
    assert_eq!(
        by("meridian_light_tank").barrel,
        [(110, 0), (110, 1100), (128, 1160), (128, 2110)]
    );
    assert_eq!(
        by("veyran_light_tank").barrel,
        [(150, 0), (150, 1200), (115, 1280), (115, 2300)]
    );
    assert_eq!(
        by("meridian_siege_artillery").barrel,
        [
            (250, 0),
            (250, 1100),
            (165, 1160),
            (165, 3000),
            (205, 3060),
            (205, 3700)
        ]
    );
    assert_eq!(
        by("veyran_siege_artillery").barrel,
        [
            (260, 0),
            (260, 1100),
            (185, 1160),
            (185, 3100),
            (215, 3160),
            (215, 3700)
        ]
    );
    assert!(by("meridian_harvester").barrel.is_empty());
    assert!(by("veyran_harvester").barrel.is_empty());
    // The thin stripes of every unit (deck, roof, flank), as the file has them.
    type Row = (&'static str, &'static str, &'static [(i32, i32)]);
    let stripes: [Row; 18] = [
        ("meridian_light_tank", "deck_stripes", &[(-2400, -2150)]),
        (
            "meridian_light_tank",
            "roof_stripes",
            &[(-520, -270), (-120, 130), (280, 530)],
        ),
        (
            "meridian_light_tank",
            "flank_stripes",
            &[(-520, -270), (280, 530)],
        ),
        ("veyran_light_tank", "deck_stripes", &[(-2400, -2150)]),
        (
            "veyran_light_tank",
            "roof_stripes",
            &[(-600, -350), (-200, 50), (200, 450)],
        ),
        (
            "veyran_light_tank",
            "flank_stripes",
            &[(-600, -350), (200, 450)],
        ),
        (
            "meridian_siege_artillery",
            "deck_stripes",
            &[(-2700, -2450), (-1900, -1650)],
        ),
        (
            "meridian_siege_artillery",
            "roof_stripes",
            &[(700, 950), (1150, 1400), (1600, 1850)],
        ),
        (
            "meridian_siege_artillery",
            "flank_stripes",
            &[(700, 950), (1150, 1400), (1600, 1850)],
        ),
        (
            "veyran_siege_artillery",
            "deck_stripes",
            &[(-2700, -2450), (-1900, -1650)],
        ),
        (
            "veyran_siege_artillery",
            "roof_stripes",
            &[(700, 950), (1150, 1400), (1600, 1850)],
        ),
        (
            "veyran_siege_artillery",
            "flank_stripes",
            &[(700, 950), (1150, 1400), (1600, 1850)],
        ),
        (
            "meridian_harvester",
            "deck_stripes",
            &[(-2100, -1850), (-1500, -1250)],
        ),
        (
            "meridian_harvester",
            "roof_stripes",
            &[(850, 1100), (1250, 1500), (1950, 2200), (2400, 2650)],
        ),
        ("meridian_harvester", "flank_stripes", &[(-1600, -1350)]),
        (
            "veyran_harvester",
            "deck_stripes",
            &[(-2100, -1850), (-1500, -1250)],
        ),
        (
            "veyran_harvester",
            "roof_stripes",
            &[(500, 750), (900, 1150), (1950, 2200), (2250, 2480)],
        ),
        ("veyran_harvester", "flank_stripes", &[(-1600, -1350)]),
    ];
    for (stem, field, want) in stripes {
        let u = by(stem);
        let got = match field {
            "deck_stripes" => &u.deck_stripes,
            "roof_stripes" => &u.roof_stripes,
            _ => &u.flank_stripes,
        };
        assert_eq!(got.as_slice(), want, "{stem}.{field}");
    }
    // The side band (x0, width, slant) and the glacis band (x0, x1) of every unit.
    let bands = [
        ("meridian_light_tank", (-200, 260, 240), (1750, 2000)),
        ("veyran_light_tank", (-200, 260, 240), (1750, 2000)),
        ("meridian_siege_artillery", (-300, 260, 300), (0, 0)),
        ("veyran_siege_artillery", (-300, 260, 300), (0, 0)),
        ("meridian_harvester", (0, 0, 0), (0, 0)),
        ("veyran_harvester", (0, 0, 0), (0, 0)),
    ];
    for (stem, side, glacis) in bands {
        let u = by(stem);
        assert_eq!((u.side_band, u.glacis_band), (side, glacis), "{stem}");
    }
}

/// The file's gear sizes reach the model: a size in permille of the kit's wheels, the sprocket, the idler and
/// the roller; the track keeps its thickness.
#[test]
fn the_running_gear_is_scaled_by_the_files_permille() {
    let k = kit();
    let g = tracked::geared(&k, 800);
    assert_eq!(
        (
            g.gear.road_wheel.radius_mm,
            g.gear.road_wheel.width_mm,
            g.gear.road_wheel.rim_mm,
            g.gear.road_wheel.hub_radius_mm,
            g.gear.road_wheel.hub_height_mm
        ),
        (308, 112, 72, 96, 32)
    );
    assert_eq!(
        (g.gear.sprocket.radius_mm, g.gear.sprocket.tooth_mm),
        (336, 48)
    );
    assert_eq!(g.gear.idler.radius_mm, 304);
    assert_eq!(g.gear.return_roller.radius_mm, 96);
    assert_eq!(g.gear.track, k.gear.track);
    // 700 and 600 for the artillery and the harvester.
    assert_eq!(tracked::geared(&k, 700).gear.road_wheel.radius_mm, 269);
    assert_eq!(tracked::geared(&k, 600).gear.road_wheel.radius_mm, 231);
    // The sheet test's wheel count needs the hub clearly smaller than the face: still so when scaled.
    for p in [800, 700, 600] {
        let w = tracked::geared(&k, p).gear.road_wheel;
        assert!(w.hub_radius_mm * 10 < (w.radius_mm - w.rim_mm) * 9, "{p}");
    }
}

/// The wheels of each model: their number and where they stand are the file's recipe numbers, found in the
/// model by the sheet's measure (metal discs).
#[test]
fn the_road_wheels_are_counted_on_every_model() {
    let want = [5, 5, 6, 6, 3, 4];
    for (stem, n) in STEMS.iter().zip(want) {
        let m = sf_model_gen::v6::sheet::measure(model(stem));
        assert_eq!(m.road_wheels, n, "{stem}");
    }
}

#[test]
fn the_painter_takes_the_look_of_the_stem_for_all_six() {
    let k = kit();
    let base = Config::shipped();
    // 8 for the tanks and the harvesters, 8 more for the wheeled vehicles and vessels (WP11.12k).
    assert_eq!(k.paint.looks.len(), 16);
    for stem in STEMS {
        let cfg = base
            .for_model(stem)
            .with_vehicle_look(stem, VehicleConfig::shipped().paint);
        let sand = stem.starts_with("meridian");
        assert_eq!(
            cfg.camo.base,
            if sand {
                [172, 154, 116]
            } else {
                [150, 162, 176]
            },
            "{stem}"
        );
        assert_eq!(cfg.team.min_ny, -1000, "{stem}");
        assert!(cfg.vehicle.as_ref().unwrap().team_wear.is_some(), "{stem}");
    }
    // A model with no row in the file (every vehicle has one since WP11.12k) takes none of it.
    let other = base
        .for_model("meridian_barracks")
        .with_vehicle_look("meridian_barracks", VehicleConfig::shipped().paint);
    assert_eq!(other.team.min_ny, 300);
}

fn replace(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn a_bad_unit_look_is_refused_with_the_field_named() {
    let t = VEHICLE_RON;
    let err = |bad: String| VehicleConfig::parse(&bad).unwrap_err();
    // A stripe wider than 1.2 m (G-C1).
    let e = err(replace(t, "(-2400, -2150)", "(-2400, 100)"));
    assert!(e.contains("units.meridian_light_tank.deck_stripes"), "{e}");
    // A side band wider than 1.2 m, and a glacis band that runs backwards.
    let e = err(replace(
        t,
        "side_band: (-200, 260, 240)",
        "side_band: (-200, 1300, 240)",
    ));
    assert!(e.contains("units.meridian_light_tank.side_band"), "{e}");
    let e = err(replace(
        t,
        "glacis_band: (1750, 2000)",
        "glacis_band: (2000, 1750)",
    ));
    assert!(e.contains("units.meridian_light_tank.glacis_band"), "{e}");
    // A muzzle anchor that is not where barrel plus brake end.
    let e = err(replace(t, "muzzle_x: 2300,", "muzzle_x: 2400,"));
    assert!(
        e.contains("units.meridian_light_tank") && e.contains("muzzle"),
        "{e}"
    );
    // A gear size out of range.
    let e = err(replace(t, "gear_permille: 800", "gear_permille: 2000"));
    assert!(e.contains("gear_permille"), "{e}");
    // A harvester with a muzzle but no barrel.
    let e = err(replace(t, "muzzle_x: 0,", "muzzle_x: 5,"));
    assert!(e.contains("no barrel"), "{e}");
    // A stem twice, and a stem the file does not have.
    let e = err(replace(
        t,
        "stem: \"veyran_light_tank\",",
        "stem: \"meridian_light_tank\",",
    ));
    assert!(e.contains("twice"), "{e}");
    let caught = std::panic::catch_unwind(|| {
        VehicleConfig::shipped()
            .unit("meridian_heavy_tank")
            .stem
            .len()
    });
    assert!(caught.is_err());
}
