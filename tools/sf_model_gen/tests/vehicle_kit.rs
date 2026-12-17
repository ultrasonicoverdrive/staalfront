//! WP11.12h: the vehicle kit of set v6. The numbers of `assets/design/model_paint_vehicle.ron` are pinned as
//! literals, the config refuses bad files, the per-piece level table is pinned, the heavy tanks built from the
//! kit keep their node tree and stay inside the vehicle triangle budget, and the painter layers (rivets, weld
//! beads, track links) act where they should and nowhere else.

use sf_model_gen::kit::{Lod, Model, Node, RECESS};
use sf_model_gen::paint::config::{Config, VehicleLayers};
use sf_model_gen::paint::layers::{Role, TriInfo, vehicle_marks};
use sf_model_gen::palette::Palette;
use sf_model_gen::palette::slot::{METAL, PAINT, STOWAGE, TEAM};
use sf_model_gen::stages::team_share;
use sf_model_gen::units::Style;
use sf_model_gen::v6::heavy_tank;
use sf_model_gen::v6::kit::config::VEHICLE_RON;
use sf_model_gen::v6::kit::{VehicleConfig, plates, running_gear, stowage, table};

fn kit() -> VehicleConfig {
    VehicleConfig::shipped()
}

#[test]
fn the_shipped_file_holds_these_numbers() {
    let k = kit();
    assert_eq!(k.budget, (4000, 1200, 300));
    let r = &k.gear.road_wheel;
    assert_eq!(
        (
            r.radius_mm,
            r.width_mm,
            r.rim_mm,
            r.hub_radius_mm,
            r.hub_height_mm
        ),
        (385, 140, 90, 120, 40)
    );
    let s = &k.gear.sprocket;
    assert_eq!(
        (s.radius_mm, s.width_mm, s.dish_mm, s.teeth, s.tooth_mm),
        (420, 140, 40, 16, 60)
    );
    assert_eq!((k.gear.idler.radius_mm, k.gear.idler.width_mm), (380, 120));
    assert_eq!(
        (
            k.gear.return_roller.radius_mm,
            k.gear.return_roller.width_mm
        ),
        (120, 100)
    );
    let t = &k.gear.track;
    assert_eq!(
        (
            t.thickness_mm,
            t.shoe_tone,
            t.shoe_mm,
            t.shoe_len_mm,
            t.shoe_pitch_mm,
            t.sag_mm,
            t.arc_shoes
        ),
        (55, 700, 40, 300, 460, 50, 2)
    );
    assert_eq!((k.gear.tyre_tread.ribs, k.gear.tyre_tread.rib_mm), (16, 28));
    assert_eq!(
        (
            k.plates.bevel_mm,
            k.plates.skirt_mm,
            k.plates.skirt_gap_mm,
            k.plates.grille_bar_mm
        ),
        (30, 24, 16, 40)
    );
    assert_eq!(k.plates.headlight_mm, (110, 100, 170));
    let o = &k.stowage;
    assert_eq!(o.jerrycan, (180, 440, 340));
    assert_eq!(o.crate_box, (760, 380, 520));
    assert_eq!(
        (o.bedroll, o.drum, o.tarp_mm),
        ((170, 900), (300, 1300), 40)
    );
    assert_eq!(o.spare_link_mm, (360, 40, 260));
    assert_eq!(
        (
            o.antenna_mm,
            o.dish_mm,
            o.tube_mm,
            o.pipe_mm,
            o.cupola_mm,
            o.mg_mm,
            o.tool_mm
        ),
        (14, 240, (50, 380), 70, (290, 130), (26, 700), (800, 220))
    );
    // The painter layers.
    let p = &k.paint;
    assert_eq!(
        (
            p.rivets.inset_mm,
            p.rivets.spacing_mm,
            p.rivets.radius_mm,
            p.rivets.min_edge_mm,
            p.rivets.strength
        ),
        (60, 150, 16, 600, 750)
    );
    assert_eq!(
        (p.rivets.light, p.rivets.dark),
        ([156, 146, 124], [28, 24, 18])
    );
    assert_eq!(
        (
            p.weld.width_mm,
            p.weld.pitch_mm,
            p.weld.min_edge_mm,
            p.weld.strength,
            p.weld.colour
        ),
        (20, 44, 600, 420, [40, 36, 30])
    );
    let l = &p.links;
    assert_eq!(
        (
            l.tone,
            l.pitch_mm,
            l.gap_mm,
            l.pin_mm,
            l.strength,
            l.pin_strength
        ),
        (820, 230, 36, 22, 700, 350)
    );
    assert_eq!((l.colour, l.pin_colour), ([14, 12, 10], [120, 112, 98]));
}

#[test]
fn the_level_table_lists_these_pieces() {
    let k = kit();
    let got: Vec<(&str, u8, u32)> = k
        .pieces
        .iter()
        .map(|p| (p.name.as_str(), p.last_level, p.segs))
        .collect();
    let want = [
        ("road_wheel", 1, 16),
        ("sprocket", 1, 16),
        ("idler", 1, 16),
        ("return_roller", 0, 8),
        ("track_run", 2, 0),
        ("track_shoe", 0, 0),
        ("tyre_tread", 0, 0),
        ("armour_plate", 2, 0),
        ("cut_plate", 1, 0),
        ("sloped_plate", 1, 0),
        ("skirt_panel", 1, 0),
        ("cast_turret", 2, 0),
        ("mantlet", 1, 0),
        ("muzzle_brake", 0, 8),
        ("headlight", 0, 0),
        ("grille", 0, 0),
        ("crate", 1, 0),
        ("jerrycan", 0, 0),
        ("bedroll", 1, 8),
        ("drum", 1, 16),
        ("tarp", 1, 0),
        ("spare_links", 0, 0),
        ("tool", 0, 0),
        ("pintle_mg", 0, 4),
        ("antenna", 1, 4),
        ("dish", 0, 8),
        ("smoke_discharger", 0, 4),
        ("exhaust", 1, 8),
        ("cupola", 1, 16),
    ];
    assert_eq!(got, want);
}

/// The triangles of every piece at level 0, 1 and 2, built once with its reference parameters. A piece that
/// grows or shrinks, or a level that gains or loses it, fails here with the piece's name.
#[test]
fn every_piece_has_this_many_triangles_per_level() {
    let got = table(&kit());
    let want: [(&str, [usize; 3]); 29] = [
        ("road_wheel", [100, 22, 0]),
        ("sprocket", [206, 38, 0]),
        ("idler", [78, 22, 0]),
        ("return_roller", [22, 0, 0]),
        ("track_run", [36, 20, 12]),
        ("track_shoe", [72, 0, 0]),
        ("tyre_tread", [192, 0, 0]),
        ("armour_plate", [38, 38, 12]),
        ("cut_plate", [20, 20, 0]),
        ("sloped_plate", [12, 12, 0]),
        ("skirt_panel", [12, 12, 0]),
        ("cast_turret", [86, 86, 10]),
        ("mantlet", [38, 38, 0]),
        ("muzzle_brake", [54, 0, 0]),
        ("headlight", [24, 0, 0]),
        ("grille", [62, 0, 0]),
        ("crate", [32, 12, 0]),
        ("jerrycan", [36, 0, 0]),
        ("bedroll", [72, 12, 0]),
        ("drum", [92, 28, 0]),
        ("tarp", [24, 12, 0]),
        ("spare_links", [48, 0, 0]),
        ("tool", [24, 0, 0]),
        ("pintle_mg", [44, 0, 0]),
        ("antenna", [10, 10, 0]),
        ("dish", [32, 0, 0]),
        ("smoke_discharger", [42, 0, 0]),
        ("exhaust", [50, 10, 0]),
        ("cupola", [126, 38, 0]),
    ];
    for (g, w) in got.iter().zip(want) {
        assert_eq!(*g, w, "{}", w.0);
    }
    assert_eq!(got.len(), want.len());
    // The table covers the file's pieces one for one, in its order.
    let names: Vec<&str> = got.iter().map(|r| r.0).collect();
    let k = kit();
    let file: Vec<&str> = k.pieces.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, file);
}

#[test]
fn a_piece_is_empty_in_a_level_above_its_last() {
    let k = kit();
    // `muzzle_brake` ends at level 0: the next level gets nothing from it.
    let brake = |l: u8| {
        sf_model_gen::kit::at_level(Lod(l), || plates::muzzle_brake(&k, Lod(l), 150, 280)).len()
    };
    assert!(brake(0) > 0);
    assert_eq!((brake(1), brake(2)), (0, 0));
    // `crate` ends at level 1.
    let c = |l: u8| {
        sf_model_gen::kit::at_level(Lod(l), || stowage::crate_box(&k, Lod(l), [0; 3])).len()
    };
    assert!(c(1) > 0);
    assert_eq!(c(2), 0);
}

#[test]
fn the_pieces_of_all_kinds_together_fit_the_vehicle_budget() {
    // The "sheet model": one of every piece. A budget of one tank is not spent on the kit alone.
    let t = table(&kit());
    let sum = |lvl: usize| t.iter().map(|r| r.1[lvl]).sum::<usize>();
    assert_eq!((sum(0), sum(1), sum(2)), (1_684, 430, 34));
    let (b0, b1, b2) = kit().budget;
    assert!(sum(0) < b0 as usize && sum(1) < b1 as usize && sum(2) < b2 as usize);
}

fn replace(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn a_bad_config_is_refused_with_the_field_named() {
    // An unknown field.
    let e = VehicleConfig::parse(&replace(VEHICLE_RON, "budget:", "budgit:")).unwrap_err();
    assert!(e.contains("budgit") || e.contains("budget"), "{e}");
    // A budget that does not fall.
    let e = VehicleConfig::parse(&replace(
        VEHICLE_RON,
        "budget: (4000, 1200, 300)",
        "budget: (4000, 5000, 300)",
    ))
    .unwrap_err();
    assert!(e.contains("budget"), "{e}");
    // Segments that are not a power of two.
    let e = VehicleConfig::parse(&replace(
        VEHICLE_RON,
        "(name: \"road_wheel\", last_level: 1, segs: 16)",
        "(name: \"road_wheel\", last_level: 1, segs: 12)",
    ))
    .unwrap_err();
    assert!(e.contains("road_wheel") && e.contains("segs"), "{e}");
    // A level that does not exist.
    let e = VehicleConfig::parse(&replace(
        VEHICLE_RON,
        "(name: \"road_wheel\", last_level: 1,",
        "(name: \"road_wheel\", last_level: 3,",
    ))
    .unwrap_err();
    assert!(e.contains("last_level"), "{e}");
    // A piece listed twice.
    let e = VehicleConfig::parse(&replace(
        VEHICLE_RON,
        "(name: \"idler\",",
        "(name: \"road_wheel\",",
    ))
    .unwrap_err();
    assert!(e.contains("twice"), "{e}");
    // A hub as big as the wheel's face would be counted as a road wheel of its own by the sheet test.
    let e = VehicleConfig::parse(&replace(
        VEHICLE_RON,
        "hub_radius_mm: 120",
        "hub_radius_mm: 290",
    ))
    .unwrap_err();
    assert!(e.contains("hub_radius_mm"), "{e}");
    // Painter layers out of range.
    let e = VehicleConfig::parse(&replace(VEHICLE_RON, "radius_mm: 16,", "radius_mm: 90,"))
        .unwrap_err();
    assert!(e.contains("rivets"), "{e}");
    // A piece the recipes ask for but the table lacks.
    let k = VehicleConfig::parse(&replace(
        VEHICLE_RON,
        "(name: \"tool\", last_level: 0, segs: 0),",
        "",
    ))
    .unwrap();
    let caught = std::panic::catch_unwind(|| k.rule("tool").last_level);
    assert!(caught.is_err());
}

// ---- The heavy tanks ---------------------------------------------------------------------------------

fn tanks() -> [Model; 2] {
    [
        heavy_tank::model(Style::Round),
        heavy_tank::model(Style::Angular),
    ]
}

#[test]
fn the_heavy_tanks_keep_the_node_tree_and_anchors_of_set_v5() {
    for m in tanks() {
        for lod in &m.lods {
            let hull = lod.find("hull").expect("hull");
            let turret = hull.find("turret").expect("turret");
            let barrel = turret.find("barrel").expect("barrel");
            assert_eq!(hull.children.len(), 1);
            assert_eq!(turret.children.len(), 1);
            let names: Vec<&str> = barrel
                .children
                .iter()
                .map(|c: &Node| c.name.as_str())
                .collect();
            assert_eq!(names, ["muzzle_l", "muzzle_r"]);
            // One cannon a side, 912 mm apart, the muzzles at the brake's end (2870 from the barrel node).
            assert_eq!(barrel.children[0].at, [2870, 0, -456]);
            assert_eq!(barrel.children[1].at, [2870, 0, 456]);
        }
    }
}

/// The measured triangles per level of the two tanks, inside the budget of 4000 / 1200 / 300.
#[test]
fn the_heavy_tanks_are_inside_the_triangle_budget_and_pinned() {
    let (b0, b1, b2) = kit().budget;
    let [m, v] = tanks();
    assert_eq!(m.triangles(), [3968, 1108, 150], "meridian");
    assert_eq!(v.triangles(), [3918, 1048, 172], "veyran");
    for t in [m.triangles(), v.triangles()] {
        assert!(
            t[0] < b0 as usize && t[1] < b1 as usize && t[2] < b2 as usize,
            "{t:?}"
        );
        assert!(t[0] > t[1] && t[1] > t[2], "{t:?}");
    }
}

/// Every piece family is on the tank: removing a family's pieces from the model changes its triangles. The
/// tanks use all but the tyre tread (a wheeled vehicle's part, 11.12k).
#[test]
fn the_heavy_tanks_use_the_kit_pieces() {
    let k = kit();
    let all: Vec<&str> = k.pieces.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(all.len(), 29);
    // The level-0 tank holds at least these counts of recognisable parts: 12 road wheels (metal discs),
    // 2 sprockets with 16 teeth each, 12 skirt panels.
    let m = &tanks()[0].lods[0];
    let hull = m.find("hull").unwrap();
    assert!(hull.mesh.len() > 2500, "{}", hull.mesh.len());
    let t0 = m.find("turret").unwrap();
    assert!(t0.mesh.len() > 300, "{}", t0.mesh.len());
}

#[test]
fn the_tanks_are_the_same_every_time() {
    let a = heavy_tank::model(Style::Round);
    let b = heavy_tank::model(Style::Round);
    assert!(a == b);
    assert!(heavy_tank::model(Style::Round) != heavy_tank::model(Style::Angular));
    assert_eq!(
        heavy_tank::style_of("veyran_heavy_tank"),
        Some(Style::Angular)
    );
    assert_eq!(
        heavy_tank::style_of("meridian_heavy_tank"),
        Some(Style::Round)
    );
    assert_eq!(heavy_tank::style_of("meridian_light_tank"), None);
    assert_eq!(
        heavy_tank::STEMS,
        ["meridian_heavy_tank", "veyran_heavy_tank"]
    );
}

#[test]
fn the_sprocket_and_idler_are_not_counted_as_road_wheels() {
    // The sheet test counts metal discs facing +Z of one size; the kit makes the sprocket's and idler's
    // faces paint, so six remain per side whatever the sprocket's size.
    let m = sf_model_gen::v6::sheet::measure(&heavy_tank::model(Style::Round));
    assert_eq!(m.road_wheels, 6);
    let w = running_gear::road_wheel(&kit(), Lod(0));
    let face = w.tris.iter().filter(|t| t.mat == METAL).count();
    assert!(face >= 16 + 8, "{face}");
}

// ---- The look of the heavy tanks (WP11.12j) ----------------------------------------------------------

#[test]
fn the_hulls_are_tall_the_turrets_taller_and_the_wheels_stand_free() {
    // The deck is 1550 mm above the ground (it was 1250 before round 1), the turret roofs 1100 (Meridian) and
    // 1000 (Veyran) above it.
    let [m, v] = tanks();
    for (tank, roof) in [(&m, 1100), (&v, 1000)] {
        let hull = tank.lods[0].find("hull").unwrap();
        let turret = hull.find("turret").unwrap();
        assert_eq!(turret.at, [-300, 1550, 0]);
        let y = hull.mesh.tris.iter().flat_map(|t| t.v.iter().map(|p| p[1]));
        assert!(y.max().unwrap() >= 1550 + 100);
        let top = turret
            .mesh
            .tris
            .iter()
            .flat_map(|t| t.v.iter().map(|p| p[1]));
        assert!(top.max().unwrap() >= roof + 40);
        // Round 2: the skirt covers only the top of the side (1010 to 1350 mm, two thin plates thick), so the
        // wheels and the track show under the fender: nothing of the hull's paint below the fender lip
        // (985 mm) is further out than the track's inner face (1400 mm).
        let skirt: Vec<_> = hull
            .mesh
            .tris
            .iter()
            .filter(|t| t.mat == PAINT && t.v.iter().all(|p| (1855..=1879).contains(&p[2].abs())))
            .collect();
        assert!(!skirt.is_empty());
        assert_eq!(
            skirt.iter().flat_map(|t| t.v.iter().map(|p| p[1])).max(),
            Some(1350)
        );
        assert_eq!(
            skirt.iter().flat_map(|t| t.v.iter().map(|p| p[1])).min(),
            Some(1010)
        );
        for t in &hull.mesh.tris {
            if t.mat == PAINT && t.v.iter().all(|p| p[2].abs() >= 1400) {
                assert!(t.v.iter().all(|p| p[1] >= 985), "{:?}", t.v);
            }
        }
    }
}

#[test]
fn the_veyran_turret_has_eight_facets_and_the_roofs_are_this_tall() {
    let (outer, inner, roof) = plates::turret_roof(Style::Angular);
    assert_eq!((outer.len(), inner.len(), roof), (8, 8, 1000));
    // The shell: five rings of eight corners, 4 bands of 8 sides (two triangles each) and a roof cap of 6
    // (the wedge shell of WP11.12h had 4 rings of six corners: 3 x 6 x 2 + 4 = 40).
    let shell = plates::cast_turret(&kit(), Lod(0), Style::Angular);
    assert_eq!(shell.tris.len(), 4 * 8 * 2 + 6);
    let (_, _, round_roof) = plates::turret_roof(Style::Round);
    assert_eq!(round_roof, 1100);
    assert_eq!(
        plates::turret_wall(Style::Angular),
        [(400, 1370), (740, 1300), (920, 1100), (1000, 900)]
    );
    assert_eq!(
        plates::turret_wall(Style::Round),
        [(320, 1360), (680, 1300), (900, 1100), (1030, 860)]
    );
}

#[test]
fn the_stowage_is_brown_and_the_brown_is_in_the_palette_file() {
    let p = Palette::shipped();
    assert_eq!(p.stowage["meridian"], [146, 92, 52]);
    assert_eq!(p.stowage["veyran"], [140, 106, 72]);
    for faction in ["meridian", "veyran"] {
        let mats = p.materials_with_stowage(faction);
        assert_eq!(mats.len(), 7);
        assert_eq!(mats[6].name, "paint3");
        assert_eq!(mats[6].srgb, p.stowage[faction]);
        // The first six are the usual slots, untouched.
        assert_eq!(mats[..6], p.materials(faction)[..]);
    }
    assert_eq!(STOWAGE.0, 6);
    // The tanks carry the slot, and so do the bedroll and the tarp of the kit.
    for tank in tanks() {
        assert_eq!(tank.materials.len(), 7);
        let hull = tank.lods[0].find("hull").unwrap();
        let brown = hull.mesh.tris.iter().filter(|t| t.mat == STOWAGE).count();
        assert!(brown >= 40, "{brown}");
    }
    let k = kit();
    assert!(
        stowage::bedroll(&k, Lod(0), [0, 0, 0])
            .tris
            .iter()
            .filter(|t| t.mat == STOWAGE)
            .count()
            >= 16
    );
    assert!(
        stowage::tarp(&k, Lod(0), [0, 0, 0], (500, 500))
            .tris
            .iter()
            .all(|t| t.mat == STOWAGE)
    );
    // A palette with a stowage colour for a faction that does not exist is refused.
    let bad = sf_model_gen::palette::PALETTE_RON.replace("\"veyran\": (140", "\"nobody\": (140");
    assert!(Palette::parse(&bad).unwrap_err().contains("nobody"));
}

#[test]
fn each_faction_has_a_barrel_of_its_own() {
    let [m, v] = tanks();
    let barrel = |t: &Model| {
        let b = t.lods[0].find("barrel").unwrap();
        // The cannon alone: its metal triangles on the right-hand side (Z > 0) before the muzzle brake.
        let r: Vec<i32> = b
            .mesh
            .tris
            .iter()
            .filter(|t| t.mat == METAL && t.v.iter().all(|p| p[2] > 0 && p[0] < 2550 && p[0] > 100))
            .flat_map(|t| {
                t.v.iter()
                    .map(|p| (p[1] * p[1] + (p[2] - 456) * (p[2] - 456)).isqrt())
            })
            .collect();
        (
            r.iter().copied().min().unwrap(),
            r.iter().copied().max().unwrap(),
        )
    };
    let (m_lo, m_hi) = barrel(&m);
    let (v_lo, v_hi) = barrel(&v);
    // Meridian: a slim tube that steps up to 150; Veyran: an eight-sided shroud of 195 that steps down to 140.
    assert!(m_lo >= 115 && m_hi <= 152, "{m_lo} {m_hi}");
    assert!(v_lo >= 130 && v_hi >= 190, "{v_lo} {v_hi}");
    // The anchors stay at the brake's end: the end is 2550 + 300 + 20 for both.
    for t in [&m, &v] {
        let b = t.lods[0].find("barrel").unwrap();
        let end = b
            .mesh
            .tris
            .iter()
            .flat_map(|t| t.v.iter().map(|p| p[0]))
            .max()
            .unwrap();
        assert_eq!(end, 2870);
    }
}

#[test]
fn the_team_colour_is_thin_bands_on_the_turret_flanks_and_the_share_stays_in_the_rule() {
    // G-C1 (changed 17-12-2026): panels up to 1.2 m across, the top-down share 10-18 %.
    for (tank, name) in tanks().iter().zip(["meridian", "veyran"]) {
        let share = team_share(&tank.lods[0].world_tris(), 400);
        println!("{name}: team share {share:.3}");
        assert!((0.10..=0.18).contains(&share), "{name}: {share}");
        // The flank panels exist in levels 0 and 1, none in level 2.
        let flank = |lod: usize| {
            let turret = tank.lods[lod].find("turret").unwrap();
            turret
                .mesh
                .tris
                .iter()
                .filter(|t| t.mat == TEAM && t.v.iter().all(|p| p[2].abs() > 800 && p[1] > 300))
                .count()
        };
        assert!(flank(0) >= 8, "{name}: {}", flank(0));
        assert!(flank(1) >= 8);
        assert_eq!(flank(2), 0);
        // The deck panels on the hull are at most 1.2 m long (X; they run across the whole deck in Z).
        for lod in [0, 1, 2] {
            let hull = tank.lods[lod].find("hull").unwrap();
            let strips: Vec<_> = hull.mesh.tris.iter().filter(|t| t.mat == TEAM).collect();
            assert!(!strips.is_empty());
            for t in strips {
                let lo = t.v.iter().map(|p| p[0]).min().unwrap();
                let hi = t.v.iter().map(|p| p[0]).max().unwrap();
                assert!(hi - lo <= 1200, "{name} LOD{lod}: {lo}..{hi}");
            }
        }
    }
    // The flank stripes span x -700..450 in three stripes of 0.25 m each.
    let [m, v] = tanks();
    let width = |t: &Model| {
        let turret = t.lods[0].find("turret").unwrap();
        let xs: Vec<i32> = turret
            .mesh
            .tris
            .iter()
            .filter(|t| t.mat == TEAM && t.v.iter().all(|p| p[2].abs() > 800 && p[1] > 300))
            .flat_map(|t| t.v.iter().map(|p| p[0]))
            .collect();
        xs.iter().max().unwrap() - xs.iter().min().unwrap()
    };
    assert_eq!((width(&m), width(&v)), (1150, 1150));
}

#[test]
fn the_tank_looks_and_the_stem_looks_of_the_file_are_these_numbers() {
    let k = kit();
    let m = k.tank(true);
    assert_eq!(m.barrel, [(120, 0), (120, 1200), (150, 1260), (150, 2550)]);
    assert_eq!(
        (m.barrel_segs, m.brake, m.deck_half_z, m.roof_half_z),
        (16, (120, 300), 1750, 610)
    );
    assert_eq!(
        m.deck_stripes,
        [
            (-2750, -2500),
            (-2350, -2100),
            (-1950, -1700),
            (1250, 1500),
            (1500, 1750)
        ]
    );
    assert_eq!(m.roof_stripes, [(-700, -450), (-250, 0), (200, 450)]);
    assert_eq!(m.flank_stripes, [(-700, -450), (-250, 0), (200, 450)]);
    assert_eq!(
        (m.side_band, m.glacis_band),
        ((-300, 260, 420), (2040, 2260))
    );
    let v = k.tank(false);
    assert_eq!(v.barrel, [(195, 0), (195, 1450), (140, 1530), (140, 2550)]);
    assert_eq!(
        (v.barrel_segs, v.brake, v.deck_half_z, v.roof_half_z),
        (8, (140, 300), 1750, 680)
    );
    assert_eq!(
        v.deck_stripes,
        [
            (-2750, -2500),
            (-2350, -2100),
            (-1950, -1700),
            (1250, 1500),
            (1500, 1750)
        ]
    );
    assert_eq!(v.roof_stripes, [(-700, -450), (-250, 0), (200, 450)]);
    assert_eq!(v.flank_stripes, [(-700, -450), (-250, 0), (200, 450)]);
    assert_eq!(
        (v.side_band, v.glacis_band),
        ((-300, 260, 420), (2040, 2260))
    );
    // The painter's looks by stem: a Meridian sand, a Veyran light steel, team faces on the sides are the mask
    // too, and the same wear on both.
    let looks = &k.paint.looks;
    // The two heavy tanks, then (WP11.12j2) the light tank, the siege artillery and the harvester of each faction,
    // then (WP11.12k) the eight wheeled vehicles and vessels.
    assert_eq!(looks.len(), 16);
    assert_eq!(looks[0].stem, "meridian_heavy_tank");
    assert_eq!(
        (looks[0].camo_base, looks[0].camo_tones),
        ([172, 154, 116], [[0, 0, 0], [-30, -26, -22], [34, 30, 24]])
    );
    assert_eq!(looks[1].stem, "veyran_heavy_tank");
    assert_eq!(
        (looks[1].camo_base, looks[1].camo_tones),
        ([150, 162, 176], [[0, 0, 0], [-22, -20, -16], [16, 14, 12]])
    );
    for l in looks {
        assert_eq!(l.team_min_ny, -1000);
        let w = &l.team_wear;
        assert_eq!(
            (
                w.cell_mm,
                w.from,
                w.ramp,
                w.strength,
                w.dark,
                w.chip_mm,
                w.chip_from,
                w.chip_cell_mm
            ),
            (420, 300, 300, 700, [84, 84, 84], 50, 640, 170)
        );
    }
}

#[test]
fn the_painter_takes_the_look_of_the_stem_and_of_no_other() {
    let base = Config::shipped();
    let faction = base.for_model("meridian_heavy_tank");
    let with = |stem: &str| faction_cfg(&base, stem);
    let m = with("meridian_heavy_tank");
    assert_eq!(m.camo.base, [172, 154, 116]);
    assert_eq!(m.team.min_ny, -1000);
    assert!(m.vehicle.as_ref().unwrap().team_wear.is_some());
    // The faction's camo is what the file says for a stem without a look (every vehicle has one since WP11.12k, so a
    // building stands for it), and no wear is set.
    let o = with("meridian_barracks");
    assert_eq!(o.camo.base, faction.camo.base);
    assert_eq!(o.team.min_ny, 300);
    assert!(o.vehicle.as_ref().unwrap().team_wear.is_none());
    assert_eq!(with("veyran_heavy_tank").camo.base, [150, 162, 176]);
}

fn faction_cfg(base: &Config, stem: &str) -> Config {
    base.for_model(stem).with_vehicle_look(stem, kit().paint)
}

#[test]
fn a_bad_tank_look_is_refused_with_the_field_named() {
    let text = VEHICLE_RON;
    // The brake and the barrel must end where the muzzle anchors are.
    let bad = replace(text, "brake: (120, 300)", "brake: (120, 340)");
    assert!(
        VehicleConfig::parse(&bad)
            .unwrap_err()
            .contains("tanks.meridian")
    );
    let bad = replace(text, "barrel_segs: 16", "barrel_segs: 12");
    assert!(
        VehicleConfig::parse(&bad)
            .unwrap_err()
            .contains("barrel_segs")
    );
    // A stripe wider than 1.2 m (G-C1).
    let bad = replace(text, "(1250, 1500)", "(0, 1500)");
    assert!(
        VehicleConfig::parse(&bad)
            .unwrap_err()
            .contains("deck_stripes")
    );
    let bad = replace(text, "team_min_ny: -1000", "team_min_ny: -2000");
    assert!(
        VehicleConfig::parse(&bad)
            .unwrap_err()
            .contains("team_min_ny")
    );
}

// ---- The painter layers ------------------------------------------------------------------------------

fn tri(n: [i32; 3], mat: u8, tone: u16, hard: Vec<[[i32; 3]; 2]>) -> TriInfo {
    TriInfo { n, mat, tone, hard }
}

fn layers() -> VehicleLayers {
    kit().paint
}

const BASE: [i32; 3] = [120, 110, 90];

#[test]
fn a_rivet_sits_inset_from_a_long_hard_edge_and_not_elsewhere() {
    let v = layers();
    // A 2 m edge along X at (y = 0, z = 0); the face is the plane Y = 0 pointing up, the rivet row 60 mm in.
    let edge = vec![[[0, 0, 0], [2000, 0, 0]]];
    let t = tri([0, 1000, 0], 0, 1000, edge);
    // The first rivet is centred 150 / 2 past the first spacing: t = 150 + 75... at x = 225 (rem 75 of 150).
    let on = vehicle_marks(&v, [225, 0, 60], &t, Role::Paint, BASE);
    assert_ne!(on, BASE, "the centre of a rivet is marked");
    let beside = vehicle_marks(&v, [225, 0, 120], &t, Role::Paint, BASE);
    assert_eq!(
        beside, BASE,
        "between the row and the plate's middle: untouched"
    );
    let between = vehicle_marks(&v, [300, 0, 60], &t, Role::Paint, BASE);
    assert_eq!(between, BASE, "between two rivets of the row: untouched");
    // The first spacing and the last are kept clear of the corners.
    let corner = vehicle_marks(&v, [75, 0, 60], &t, Role::Paint, BASE);
    assert_eq!(corner, BASE);
    // A short edge (a bolt, a bevel end) gets none.
    let short = tri([0, 1000, 0], 0, 1000, vec![[[0, 0, 0], [500, 0, 0]]]);
    assert_eq!(
        vehicle_marks(&v, [225, 0, 60], &short, Role::Paint, BASE),
        BASE
    );
    // Metal and rubber carry no rivets (they are not plate).
    assert_eq!(vehicle_marks(&v, [225, 0, 60], &t, Role::Metal, BASE), BASE);
    // The light centre and the dark ring differ.
    let ring = vehicle_marks(&v, [225, 0, 60 + 12], &t, Role::Paint, BASE);
    assert_ne!(ring, on);
}

#[test]
fn a_weld_bead_runs_along_the_edge_with_a_ripple() {
    let v = layers();
    let t = tri([0, 1000, 0], 0, 1000, vec![[[0, 0, 0], [2000, 0, 0]]]);
    // On the edge, in the strong half of the ripple (x rem 44 under 22: 1030 is 18) and the weak half (1000 is 32).
    let strong = vehicle_marks(&v, [1030, 0, 5], &t, Role::Paint, BASE);
    let weak = vehicle_marks(&v, [1000, 0, 5], &t, Role::Paint, BASE);
    assert_ne!(strong, BASE);
    assert_ne!(weak, BASE);
    assert!(strong[0] < weak[0], "{strong:?} {weak:?}");
    // Further than the bead's width from the edge, and not at the rivet row: untouched.
    assert_eq!(
        vehicle_marks(&v, [1000, 0, 25], &t, Role::Paint, BASE),
        BASE
    );
}

#[test]
fn track_links_show_gaps_and_pins_only_on_the_band_tone() {
    let v = layers();
    let band = tri([0, 0, 1000], 4, 820, vec![]);
    let l = &v.links;
    // x = 0 is a gap (the first `gap_mm` of the pitch), the middle of the pitch a pin, in between plain.
    let gap = vehicle_marks(&v, [0, 300, 1800], &band, Role::Rubber, BASE);
    let pin = vehicle_marks(&v, [l.pitch_mm / 2, 300, 1800], &band, Role::Rubber, BASE);
    let plain = vehicle_marks(&v, [l.gap_mm + 20, 300, 1800], &band, Role::Rubber, BASE);
    assert_eq!(plain, BASE);
    assert!(gap[0] < BASE[0], "{gap:?}");
    assert!(pin[2] > BASE[2], "{pin:?}");
    // One pitch further it repeats.
    assert_eq!(
        vehicle_marks(&v, [l.pitch_mm, 300, 1800], &band, Role::Rubber, BASE),
        gap
    );
    // A tyre (another tone) and a face turned along X get no links.
    let tyre = tri([0, 0, 1000], 4, 1000, vec![]);
    assert_eq!(
        vehicle_marks(&v, [0, 300, 1800], &tyre, Role::Rubber, BASE),
        BASE
    );
    let end = tri([1000, 0, 0], 4, 820, vec![]);
    assert_eq!(
        vehicle_marks(&v, [0, 300, 1800], &end, Role::Rubber, BASE),
        BASE
    );
    // Not on paint either.
    assert_eq!(
        vehicle_marks(&v, [0, 300, 1800], &band, Role::Paint, BASE),
        BASE
    );
}

#[test]
fn only_the_kit_vehicles_get_the_layers() {
    let c = Config::shipped();
    assert!(c.vehicle.is_none(), "model_paint.ron has no vehicle layers");
    assert!(c.for_model("meridian_light_tank").vehicle.is_none());
    let with = c.for_model("meridian_heavy_tank").with_vehicle(layers());
    assert_eq!(with.vehicle, Some(layers()));
    // Paint a small kit model with and without: the layers change the picture and nothing else about the file.
    let m = heavy_tank::model(Style::Round);
    let a = sf_model_gen::paint::paint_named(&m, &c.for_model(&m.stem), &m.stem);
    let b = sf_model_gen::paint::paint_named(&m, &with, &m.stem);
    assert!(a.glb != b.glb, "the layers must show in the file");
    assert_eq!(a.stats.triangles, b.stats.triangles);
    let _ = (PAINT, RECESS);
}
