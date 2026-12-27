//! WP11.12l-0: the harness of the v6 player structures (`src/v6/structures/`, numbers in
//! `assets/design/structures_v6.ron`, rules in `docs/rules/structures_v6.md`). Pinned: every number of the file
//! (literals) and the refusal of a bad file with the field named; on the probe recipe (through the same `derive` and
//! `paint_set` the set uses): every state's team share in the band at every level, no team panel over the cap, no
//! state richer than the finished model, the footprint kept, the cut walls capped, the scaffolding and the breaks at
//! their heights, `light_*` dropped where the power is gone, soot painted into the state's own texels (debris tone as vertex colour), and the five files sharing one
//! image that paints to the same bytes twice.

use sf_model_gen::kit::{Lod, Mesh, Model, PLAIN, Tri};
use sf_model_gen::v6::kit::arch_config::ArchConfig;
use sf_model_gen::v6::props::geo::block;
use sf_model_gen::v6::props::paint::TeamPaint;
use sf_model_gen::v6::structures::config::{
    Foundation, Loose, Record, Rim, States, TeamRules, Wreck, Wreckage,
};
use sf_model_gen::v6::structures::geom::{
    Plane, Spot, bounds, clip_capped, panel_width, roof_level, shade_of, team_panels, team_share,
};
use sf_model_gen::v6::structures::paint::paint_set;
use sf_model_gen::v6::structures::probe::PROBE;
use sf_model_gen::v6::structures::states::{Setup, State, derive, derive_all, level, spots};
use sf_model_gen::v6::structures::{Config, Palette};

const RON: &str = include_str!("../../../../assets/design/structures_v6.ron");

struct Fixture {
    k: ArchConfig,
    c: Config,
    pal: Palette,
}

fn fixture() -> Fixture {
    let k = ArchConfig::shipped();
    let c = Config::shipped();
    let pal = Palette::new(&k, &c);
    Fixture { k, c, pal }
}

fn setup(f: &Fixture) -> Setup<'_> {
    Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &PROBE,
    }
}

fn all_spots(set: &Setup) -> Vec<Vec<sf_model_gen::v6::structures::geom::Spot>> {
    State::SHARED.iter().map(|&s| spots(set, s)).collect()
}

fn tris(m: &Model, lod: usize) -> Vec<Tri> {
    m.lods[lod].world_tris()
}

#[test]
fn the_shipped_file_has_these_numbers() {
    let c = Config::parse(RON).expect("parses");
    assert_eq!(c.cell_mm, 4000);
    assert_eq!(
        c.materials
            .iter()
            .map(|m| (m.name.as_str(), m.srgb, m.surface.as_str()))
            .collect::<Vec<_>>(),
        [
            ("team", [176, 174, 168], "team"),
            ("st_earth", [112, 96, 74], "earth"),
            ("st_concrete", [150, 150, 144], "concrete"),
            ("st_plate", [98, 110, 124], "plate"),
            ("st_plate_dark", [68, 78, 90], "plate"),
            ("st_trim", [126, 54, 50], "plain"),
            ("st_olive", [88, 94, 70], "plate"),
            // WP11.12l-3: the factory's dark olive for its machines and stacks' bands.
            ("st_olive_dark", [64, 70, 52], "plate"),
        ]
    );
    // WP11.14s1: the Meridian shipyard's sand concrete is the last entry of the whole palette, so no index moves.
    assert_eq!(
        c.ruin
            .materials
            .last()
            .map(|m| (m.name.as_str(), m.srgb, m.surface.as_str())),
        Some(("st_sand", [164, 150, 116], "concrete"))
    );
    assert_eq!(
        c.team,
        TeamRules {
            band_permille: (50, 150),
            floor_permille: 2,
            panel_cap_mm: 1200,
            // WP11.12l-6: worn, partial, soft-edged team paint.
            paint: TeamPaint {
                strength: 780,
                carrier: [128, 120, 100],
                carrier_mix: 450,
                dirt_cell_mm: 900,
                dirt_depth: 300,
                streak_cell_mm: 90,
                streak_len_mm: 1400,
                streak_depth: 260,
                fade_cell_mm: 1100,
                fade_from: 420,
                fade_depth: 150,
                chip_cell_mm: 70,
                chip_from: 760,
                edge_mm: 45,
                edge_jitter_mm: 30,
            },
        }
    );
    let rec = |kind, id: &str, cells, aim, foundation, tris| Record {
        kind,
        id: id.into(),
        cells,
        team_aim_permille: aim,
        foundation,
        tris,
        wreck: if id == "barracks" {
            Wreck::Timber
        } else {
            Wreck::Masonry
        },
    };
    assert_eq!(
        c.records,
        [
            rec(
                0,
                "construction_center",
                (4, 4),
                90,
                Foundation::Slab,
                (7000, 2400, 500)
            ),
            rec(
                2,
                "refinery",
                (3, 4),
                // WP11.12l-4: the real refinery (the aim its candidates run short of; the triangles measured plus room).
                90,
                Foundation::Earthwork,
                (6700, 2400, 450)
            ),
            rec(
                3,
                "barracks",
                (2, 3),
                90,
                Foundation::Earthwork,
                (6100, 2400, 500)
            ),
            rec(
                4,
                "vehicle_factory",
                (3, 4),
                85,
                Foundation::Slab,
                (7000, 2400, 500)
            ),
            // WP11.12l-5: the power plant, radar and ore silo (the budget of the brief; measured under it).
            rec(
                1,
                "power_plant",
                (2, 3),
                90,
                Foundation::Slab,
                (8000, 2400, 500)
            ),
            rec(5, "radar", (2, 2), 90, Foundation::Slab, (8000, 2400, 500)),
            rec(
                43,
                "ore_silo",
                (2, 2),
                90,
                Foundation::Earthwork,
                (8000, 2400, 500)
            ),
            // WP11.14s1: the shipyards.
            rec(
                8,
                "shipyard",
                (4, 5),
                85,
                Foundation::Slab,
                (8000, 2400, 500)
            ),
            rec(
                10,
                "fortified_bunker",
                (2, 2),
                90,
                Foundation::Slab,
                (8000, 2400, 500)
            ),
            rec(
                6,
                "defence_tower",
                (1, 1),
                80,
                Foundation::Slab,
                (8000, 2400, 500)
            ),
            rec(
                9,
                "decoy_emplacement",
                (1, 1),
                80,
                Foundation::Slab,
                (8000, 2400, 500)
            ),
            // WP11.14t2: the advanced defences.
            rec(
                7,
                "advanced_defences",
                (2, 2),
                85,
                Foundation::Slab,
                (8000, 2400, 500)
            ),
        ]
    );
    assert_eq!(
        c.states,
        States {
            slab_mm: 300,
            earthwork_mm: 220,
            inset_mm: 250,
            scaffold_cut_permille: 600,
            heavy_cells: (6, 2),
            heavy_jag_permille: (260, 900),
            cap_mm: 260,
            char_permille: 500,
            scar_reach_permille: 1500,
            break_band_mm: 900,
            break_soot_permille: 760,
            wreckage: Wreckage {
                lean_permille: 260,
                breach_low_permille: 420,
                breach_len_permille: 380,
                breach_cells: 4,
                breach_jag_mm: 420,
                soot_max_mm: 2400,
                rafter_pitch_mm: (900, 3000, 0),
                rafter_half_mm: 65,
                rafter_proud_mm: 700,
                spill_mm: 1600,
                spill_gap_mm: 800,
                spill_gap_permille: 250,
                share_permille: 1500,
                anchor_mm: 300,
                anchor_far_mm: 1500,
                heavy: Loose {
                    peak_mm: 900,
                    shards: (4, 1, 0),
                    lumps: (56, 3, 0),
                    steel: (0, 0, 0),
                    timber: (6, 1, 0)
                },
                timber: Loose {
                    peak_mm: 420,
                    shards: (0, 0, 0),
                    lumps: (14, 2, 0),
                    steel: (0, 0, 0),
                    timber: (16, 3, 0)
                },
                sheets: (5, 2, 1),
                sheet_mm: (1300, 2100),
                sheet_lift_mm: 700,
                sheet_drop_permille: 900,
                sheet_run_permille: (250, 750),
                sheet_sag_mm: (150, 45),
                dust_tone: 700,
                rib_pitch_mm: (1700, 0, 0),
                rib_half_mm: 60,
                purlins_at: (1, 2, 4, 5),
                purlin_permille: 667,
                rib_knee_permille: (180, 125),
                rib_end_permille: (420, 200),
                rib_rise_mm: (300, 350),
                tooth_pitch_mm: 1500,
                tooth_mm: (520, 380),
                splinter_mm: (190, 620),
                tooth_wide_permille: (400, 600),
                tooth_high_permille: (300, 700),
                tooth_low_permille: 250,
                tooth_sink_mm: 260,
                breach_heap_mm: 1800,
                damaged: Loose {
                    peak_mm: 650,
                    shards: (2, 0, 0),
                    lumps: (14, 0, 0),
                    steel: (0, 0, 0),
                    timber: (3, 0, 0)
                },
            },
            build_aim_div: c.states.build_aim_div,
            // These two are pinned by `the_site_numbers_are_these`.
            site: c.states.site,
        }
    );
    let silo = &c.yard.silo;
    assert_eq!((silo.teeth, silo.tooth_mm), (14, 520));
    assert_eq!(
        silo.rim,
        Rim {
            tooth_permille: (550, 1000),
            narrow_permille: 200,
            dip_at: 11,
            dip_half: 16,
            dip_mm: 1200,
            thick_mm: 30,
            inner_mm: 600,
        }
    );
    assert_eq!(c.paint.side, 2048);
}

#[test]
fn the_records_match_the_footprints_of_unit_defs() {
    let defs = include_str!("../../../../assets/config/unit_defs.ron");
    for r in &Config::shipped().records {
        let at = defs
            .find(&format!("kind: {}, id: \"{}\"", r.kind, r.id))
            .unwrap_or_else(|| panic!("unit_defs.ron has no kind {} `{}`", r.kind, r.id));
        let rest = &defs[at..];
        let fp = rest.find("footprint: (width: ").expect("a footprint");
        let want = format!("footprint: (width: {}, height: {})", r.cells.0, r.cells.1);
        assert!(rest[fp..].starts_with(&want), "{}: {want}", r.id);
    }
}

#[test]
fn a_bad_file_is_refused_with_the_field_named() {
    for (from, to, field) in [
        ("cell_mm: 4000", "cell_mm: 40", "cell_mm"),
        (
            "band_permille: (50, 150)",
            "band_permille: (50, 40)",
            "team.band_permille.1",
        ),
        (
            "team_aim_permille: 90",
            "team_aim_permille: 400",
            "team_aim_permille",
        ),
        (
            "scaffold_cut_permille: 600",
            "scaffold_cut_permille: 1600",
            "states.scaffold_cut_permille",
        ),
        (
            "purlins_at: (1, 2, 4, 5)",
            "purlins_at: (1, 2, 4, 7)",
            "states.wreckage.purlins_at.3",
        ),
        (
            "tooth_sink_mm: 260",
            "tooth_sink_mm: 0",
            "states.wreckage.tooth_sink_mm",
        ),
        ("dip_at: 11", "dip_at: 64", "yard.silo.rim.dip_at"),
        ("teeth: 14", "teeth: 2", "yard.silo.teeth"),
        (
            "char_permille: 500",
            "char_permille: 110",
            "states.char_permille",
        ),
        ("side: 2048", "side: 3000", "paint.side"),
        ("surface: \"earth\"", "surface: \"lava\"", "surface `lava`"),
        (
            "tris: (7000, 2400, 500)",
            "tris: (9000, 2000, 420)",
            "construction_center",
        ),
    ] {
        assert!(RON.contains(from), "{from}");
        let e = Config::parse(&RON.replacen(from, to, 1)).expect_err(field);
        assert!(e.contains(field), "{field}: {e}");
    }
}

#[test]
fn the_finished_model_keeps_the_band_and_every_state_the_floor_at_every_level() {
    let f = fixture();
    let set = setup(&f);
    let team = f.pal.team();
    let (lo, hi) = f.c.team.band_permille;
    let floor = f.c.team.floor_permille;
    for state in [
        State::Finished,
        State::Foundation,
        State::Scaffolding,
        State::Damaged,
        State::Heavy,
    ] {
        let m = derive(&set, state);
        for lod in 0..3 {
            let s = team_share(&tris(&m, lod), team, 400);
            let low = if state == State::Finished { lo } else { floor };
            assert!(
                (low..=hi).contains(&s),
                "{} LOD{lod}: team {s} per mille",
                m.stem
            );
        }
    }
}

#[test]
fn no_team_panel_is_wider_than_the_cap() {
    let f = fixture();
    let set = setup(&f);
    for m in derive_all(&set) {
        for lod in 0..3 {
            for p in team_panels(&tris(&m, lod), f.pal.team()) {
                let w = panel_width(p);
                assert!(
                    w <= f.c.team.panel_cap_mm,
                    "{} LOD{lod}: a panel {w} mm wide",
                    m.stem
                );
            }
        }
    }
}

#[test]
fn the_panel_cap_test_sees_a_wide_panel() {
    let f = fixture();
    let team = f.pal.team();
    let wide = block([0, 0, 0], [3000, 20, 1500], team, PLAIN);
    let w = team_panels(&wide.tris, team)
        .into_iter()
        .map(panel_width)
        .max();
    assert_eq!(w, Some(1500));
}

#[test]
fn every_state_of_the_probe_fits_the_budget_of_buildings() {
    // WP11.14l-4: a broken state may have more triangles than the whole one (its rubble is loose pieces), never more
    // than a building may have.
    let f = fixture();
    for m in derive_all(&setup(&f)) {
        for (lod, (n, cap)) in m.triangles().iter().zip([8000, 2400, 500]).enumerate() {
            assert!(*n <= cap, "{} LOD{lod}: {n} > {cap}", m.stem);
        }
    }
    // The finished, damaged and heavily damaged probe, exactly.
    let models = derive_all(&setup(&f));
    assert_eq!(
        [0, 3, 4].map(|i| models[i].triangles()),
        [[1690, 790, 164], [1402, 646, 164], [1662, 834, 154]]
    );
}

#[test]
fn every_state_stays_inside_the_footprint() {
    let f = fixture();
    let set = setup(&f);
    let (hx, hz) = set.half();
    for m in derive_all(&set) {
        for lod in 0..3 {
            let (lo, hi) = bounds(&tris(&m, lod));
            assert!(
                // The kit sets a door step and plinths up to 200 mm into the ground.
                lo[0] >= -hx && hi[0] <= hx && lo[2] >= -hz && hi[2] <= hz && lo[1] >= -200,
                "{} LOD{lod}: {lo:?}..{hi:?} outside {hx} x {hz}",
                m.stem
            );
        }
    }
}

#[test]
fn a_cut_wall_gets_a_cap_on_its_outside_only() {
    // A wall 400 thick, both faces, cut at half its height.
    let wall = sf_model_gen::v6::kit::plain_box(
        [-2000, 0, 800],
        [2000, 3000, 1200],
        sf_model_gen::kit::Mat(0),
    );
    let c = clip_capped(&wall, Plane::level(1500), &[[0, 0, 0]], 300, 500);
    // The outside (+z) and the two ends look away from the centre (two triangles each); the inside (-z) does not.
    assert_eq!(c.caps, 6);
    let (lo, hi) = bounds(&c.mesh.tris);
    assert_eq!((lo[1], hi[1]), (0, 1500));
    let tops: Vec<&Tri> = c
        .mesh
        .tris
        .iter()
        .filter(|t| t.v.iter().all(|p| p[1] == 1500) && t.normal()[1] > 0)
        .collect();
    assert!(!tops.is_empty() && tops.iter().all(|t| t.tone == 500));
}

#[test]
fn the_scaffolding_and_the_breaks_stand_at_their_heights() {
    let f = fixture();
    let set = setup(&f);
    let fin = derive(&set, State::Finished);
    let roof = roof_level(&tris(&fin, 0), 0);
    let st = &f.c.states;
    // The building's own walls end at the cut; the scaffold poles stand 1100 above it.
    let sc = derive(&set, State::Scaffolding);
    let cut = roof * st.scaffold_cut_permille / 1000;
    let top = bounds(&tris(&sc, 0)).1[1];
    assert_eq!(top, cut + 1100, "roof level {roof}");
    let plaster = f.pal.mat("arch_plaster");
    assert!(
        tris(&sc, 0)
            .iter()
            .filter(|t| t.mat == plaster)
            .all(|t| t.v.iter().all(|p| p[1] <= cut))
    );
    let heavy = derive(&set, State::Heavy);
    // The probe has no volumes of its own: it breaks off level, one cell, at the mean of the jag (the jag itself is
    // tested on the construction center, structures_center.rs).
    let cells = sf_model_gen::v6::structures::states::break_cells(&set);
    let lvl = set.roof_level();
    assert_eq!(cells.len(), 1);
    let h = cells[0].h.expect("cut");
    assert!(
        (lvl * st.heavy_jag_permille.0 / 1000..=lvl * st.heavy_jag_permille.1 / 1000).contains(&h)
    );
    assert!(
        tris(&heavy, 0)
            .iter()
            .filter(|t| t.mat == plaster)
            .all(|t| t.v.iter().all(|p| p[1] <= h))
    );
    // The cut walls are capped in the heavy state: plaster faces up at the break.
    for m in [&sc, &heavy] {
        let caps = tris(m, 0)
            .iter()
            .filter(|t| t.mat == plaster && t.normal()[1] > 0 && t.v.iter().all(|p| p[1] > 1000))
            .count();
        assert!(caps >= 8, "{}: {caps} capped faces", m.stem);
    }
}

#[test]
fn lights_go_where_the_power_goes() {
    let f = fixture();
    let set = setup(&f);
    for (state, lit) in [
        (State::Finished, true),
        (State::Foundation, false),
        (State::Scaffolding, false),
        (State::Damaged, true),
        (State::Heavy, false),
        (State::Ruin, false),
    ] {
        let m = derive(&set, state);
        for lod in 0..3 {
            assert_eq!(
                m.lods[lod].find("light_door").is_some(),
                lit,
                "{} LOD{lod}",
                m.stem
            );
            assert!(
                m.lods[lod].find("fx_smoke_0").is_some(),
                "{} LOD{lod}",
                m.stem
            );
        }
    }
}

#[test]
fn damage_opens_the_recipes_roof_and_soots_its_scars() {
    let f = fixture();
    let set = setup(&f);
    let tile = f.pal.mat("arch_roof_tile");
    let fin = derive(&set, State::Finished);
    let dam = derive(&set, State::Damaged);
    // Seen from above, less of the roof is tile: the holes show the rafters and the dark underlay.
    let tile_share = |m: &Model| team_share(&tris(m, 0), tile, 400);
    assert!(
        tile_share(&dam) + 20 < tile_share(&fin),
        "{} vs {}",
        tile_share(&dam),
        tile_share(&fin)
    );
    // Soot: none on the finished model; round every hole of the damaged one, char at its centre, none at its reach.
    let st = &f.c.states;
    assert!(spots(&set, State::Finished).is_empty());
    let soot = spots(&set, State::Damaged);
    assert_eq!(soot.len(), 2);
    for s in &soot {
        let Spot::Ball { c, r, tone } = *s else {
            panic!("a ball")
        };
        assert_eq!(tone, st.char_permille);
        assert_eq!(s.shade(c), i32::from(st.char_permille));
        assert_eq!(shade_of(&soot, [c[0], c[1] + 100_000, c[2]]), 1000);
        assert_eq!(s.shade([c[0] + r, c[1], c[2]]), 1000);
    }
    let touched = tris(&dam, 0)
        .iter()
        .filter(|t| t.mat == tile && soot.iter().any(|s| s.touches(t)))
        .count();
    assert!(touched >= 10, "{touched} roof triangles sooted");
    // The broken states darken a band under the break as well.
    assert!(
        spots(&set, State::Heavy)
            .iter()
            .any(|s| matches!(s, Spot::Band { .. }))
    );
}

/// The soot is painted into texels of the state's own triangles: the damaged file's sooted roof is darker in the
/// shared image than the same roof of the finished file.
#[test]
fn soot_is_painted_into_the_damaged_files_own_texels() {
    let f = fixture();
    let set = setup(&f);
    let models = derive_all(&set);
    let a = paint_set(&models, &all_spots(&set), &f.c, 256);
    let owned: Vec<usize> = a.index[3][0]
        .iter()
        .copied()
        .filter(|i| !a.index[0][0].contains(i))
        .collect();
    assert!(owned.len() >= 10, "{} triangles of its own", owned.len());
    // The same spots with no darkening (tone 1000) give the same charts and a brighter image.
    let none: Vec<Vec<Spot>> = all_spots(&set)
        .into_iter()
        .map(|v| {
            v.into_iter()
                .map(|s| match s {
                    Spot::Ball { c, r, .. } => Spot::Ball { c, r, tone: 1000 },
                    Spot::Band {
                        plane, depth, area, ..
                    } => Spot::Band {
                        plane,
                        depth,
                        tone: 1000,
                        area,
                    },
                })
                .collect()
        })
        .collect();
    let b = paint_set(&models, &none, &f.c, 256);
    assert_eq!(a.joined, b.joined);
    let sum = |png: &[u8]| {
        image_rgba(png)
            .chunks(4)
            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
            .sum::<u64>()
    };
    assert!(sum(&a.png) < sum(&b.png));
}

#[test]
fn the_five_files_share_one_image_and_paint_the_same_twice() {
    let f = fixture();
    let set = setup(&f);
    let models = derive_all(&set);
    let a = paint_set(&models, &all_spots(&set), &f.c, 256);
    assert_eq!(a.glbs.len(), 5);
    assert_eq!(
        a.glbs.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        [
            "meridian_barracks.glb",
            "meridian_barracks_foundation.glb",
            "meridian_barracks_scaffolding.glb",
            "meridian_barracks_damaged.glb",
            "meridian_barracks_heavily_damaged.glb",
        ]
    );
    // One image, written once beside the files (WP11.12l-3): every file names it, none embeds it.
    assert_eq!(a.png_name, "meridian_barracks_basecolor.png");
    let uri = format!("\"uri\":\"{}\"", a.png_name);
    for (n, glb) in &a.glbs {
        assert!(
            glb.windows(uri.len()).any(|w| w == uri.as_bytes()),
            "{n} does not name the shared image"
        );
        assert!(
            !glb.windows(a.png.len()).any(|w| w == a.png.as_slice()),
            "{n} embeds the shared image"
        );
    }
    // Shared triangles are charted once: the joined level is smaller than the five summed.
    for lod in 0..3 {
        let sum: usize = models.iter().map(|m| m.triangles()[lod]).sum();
        assert!(a.joined[lod] < sum, "LOD{lod}: {} of {sum}", a.joined[lod]);
    }
    // Ambient occlusion: a triangle is occluded by the geometry every file that shows it has (11.12l-2 re-pin: it was the
    // first file that has it, which left the shadows of a prop on the ground of a state that lacks the prop). So the
    // scene of a triangle includes its own file; the foundation's pad is occluded by the foundation alone, never by
    // the rubble of the heavy state; a triangle two files show has one scene that includes both.
    for lod in 0..3 {
        let mut shown_by: Vec<u8> = vec![0; a.scene[lod].len()];
        for (mi, ids) in a.index.iter().enumerate() {
            for &j in &ids[lod] {
                shown_by[j] |= 1 << mi;
                assert!(
                    a.scene_of(lod, j) >> mi & 1 == 1,
                    "LOD{lod}: triangle {j} of file {mi} is occluded by {:#b}",
                    a.scene_of(lod, j)
                );
            }
        }
        for (j, &files) in shown_by.iter().enumerate() {
            assert_eq!(a.scene_of(lod, j), files, "LOD{lod}: triangle {j}");
        }
    }
    assert!(a.index[1][0].iter().any(|&j| a.scene_of(0, j) == 0b10));
    // The finished file's triangles are the first of the joined level, in order (a state reuses them).
    assert_eq!(
        a.index[0][0],
        (0..models[0].triangles()[0]).collect::<Vec<_>>()
    );
    let b = paint_set(&models, &all_spots(&set), &f.c, 256);
    assert_eq!(a.png, b.png);
    assert_eq!(a.glbs, b.glbs);
}

#[test]
fn the_team_mask_is_painted_where_the_team_is() {
    let f = fixture();
    let models = derive_all(&setup(&f));
    let a = paint_set(&models[..1], &[Vec::new()], &f.c, 256);
    let img = image_rgba(&a.png);
    // WP11.12l-6: the team texels are a partial mask now (worn paint, `team.paint`): alpha under 128 counts as team
    // (sf_render's TEAM_ALPHA_BELOW), the soft edge and chips lie between.
    let masked = img.chunks(4).filter(|p| p[3] < 128).count();
    let share = masked * 1000 / (img.len() / 4);
    assert!(share > 0, "no team mask texel");
    assert!(
        img.chunks(4).all(|p| p[3] > 0),
        "no texel is a full mask any more"
    );
}

fn image_rgba(png: &[u8]) -> Vec<u8> {
    let d = png::Decoder::new(std::io::Cursor::new(png));
    let mut r = d.read_info().expect("png");
    let mut buf = vec![0; r.output_buffer_size().expect("size")];
    let info = r.next_frame(&mut buf).expect("frame");
    buf.truncate(info.buffer_size());
    buf
}

#[test]
fn the_share_raster_counts_the_highest_triangle() {
    let team = sf_model_gen::kit::Mat(9);
    let floor = block(
        [0, 0, 0],
        [4000, 100, 4000],
        sf_model_gen::kit::Mat(0),
        PLAIN,
    );
    let mut m = Mesh::new();
    m.add(floor.clone());
    m.add(block([0, 100, 0], [1000, 120, 4000], team, PLAIN));
    let s = team_share(&m.tris, team, 400);
    assert!((245..=255).contains(&s), "{s}");
    // Under the floor it is hidden.
    let mut hidden = Mesh::new();
    hidden.add(floor);
    hidden.add(block([0, -50, 0], [1000, -30, 4000], team, PLAIN));
    assert_eq!(team_share(&hidden.tris, team, 400), 0);
    let _ = Lod(0);
}

/// The engine's own loader reads every painted file (three levels, the anchors as nodes) and the asset checker passes
/// it; its findings are listed so a change in them shows here.
#[test]
fn the_engine_loads_the_painted_set_and_the_checker_passes_it() {
    use sf_asset_check::{Checker, Status};
    use sf_render::glb::{AxisConvention, load_glb_in};
    let f = fixture();
    let models = derive_all(&setup(&f));
    let set = paint_set(&models, &all_spots(&setup(&f)), &f.c, 256);
    let checker = Checker::embedded();
    let mut rules = Vec::new();
    // The files name their image beside them: load and check them from a folder that holds it.
    let dir = std::env::temp_dir().join(format!("sf_probe_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(&set.png_name), &set.png).unwrap();
    for (name, glb) in &set.glbs {
        let m = load_glb_in(glb, &AxisConvention::ENGINE, Some(&dir))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(m.levels.len(), 3, "{name}");
        let r = checker.check_bytes_in(name, glb, Some(&dir));
        assert_ne!(r.status(), Status::Fail, "{name}: {:#?}", r.findings);
        for x in &r.findings {
            assert_eq!(x.severity, sf_asset_check::Severity::Warn, "{name}: {x:?}");
            rules.push(format!("{} {}", name.trim_end_matches(".glb"), x.rule));
        }
    }
    // The probe's door step sits 120 mm in the ground (a kit piece). (l2: the scaffolding's `team-mask` warning of l0
    // (2.7 % of the shared image at the test's 256 texels) is gone: measured by putting the old `charts.rs` back, the
    // warning returns; coincident triangles of two states are now charted apart, so the scaffolding's own team
    // panels keep their own texels instead of being painted over by the twin of another state.) Also l2: one atlas
    // node per owner (shared, or charted for one file alone) moved the packing at 256 texels: the foundation's team
    // chart now lies in the top rows of the image, three `team-mask-top` warnings (measured: the node split back to
    // one node gives the old list).
    // (l1: the two `lod-size` warnings of l0 are gone: the scaffolding keeps its poles at level 2, so it is as high at
    // every level, and the heavily damaged state's caps are 400 wide and found from the hull's middle.)
    // 11.12l-2 look round: the muted team rule (aim 100, build and damage states a quarter of it) puts the shared
    // image's mask under the checker's 3 % (`team-mask`) and the build and broken states under its 5 % top-down share
    // (`team-mask-top`) on purpose.
    // 11.12l-3: the barracks record's aim went from 100 to 90 (the real barracks' sheet); the probe stands on that
    // record, so its damaged state's mask drops under 3 % too (`meridian_barracks_damaged team-mask`; measured: aim
    // 100 gives the old list).
    assert_eq!(
        rules,
        [
            "meridian_barracks team-mask",
            "meridian_barracks ground",
            "meridian_barracks ground",
            "meridian_barracks_foundation team-mask-top",
            "meridian_barracks_foundation team-mask-top",
            "meridian_barracks_foundation team-mask-top",
            "meridian_barracks_foundation team-mask",
            "meridian_barracks_scaffolding team-mask-top",
            "meridian_barracks_scaffolding team-mask-top",
            "meridian_barracks_scaffolding team-mask-top",
            "meridian_barracks_scaffolding team-mask",
            "meridian_barracks_scaffolding ground",
            "meridian_barracks_scaffolding ground",
            "meridian_barracks_damaged team-mask",
            "meridian_barracks_damaged ground",
            "meridian_barracks_damaged ground",
            "meridian_barracks_heavily_damaged team-mask-top",
            "meridian_barracks_heavily_damaged team-mask-top",
            "meridian_barracks_heavily_damaged team-mask-top",
            "meridian_barracks_heavily_damaged team-mask",
            "meridian_barracks_heavily_damaged ground",
            "meridian_barracks_heavily_damaged ground",
        ]
    );
}

/// Writes the painted probe set (and its ruin) into `SF_SAVE_PROBE` for a look in the renderer
/// (`crates/sf_render/tests/concept_views.rs`); a development aid, not part of the set.
#[test]
#[ignore = "writes files: SF_SAVE_PROBE=<dir> cargo test -p sf_model_gen --test fast -- structures_v6:: --ignored"]
fn write_the_probe_set() {
    let Ok(dir) = std::env::var("SF_SAVE_PROBE") else {
        return;
    };
    let f = fixture();
    let set = setup(&f);
    let mut models = derive_all(&set);
    models.push(derive(&set, State::Ruin));
    let mut soot = all_spots(&set);
    soot.push(spots(&set, State::Ruin));
    let side = std::env::var("SF_PROBE_SIDE").map_or(1024, |s| s.parse().expect("a side"));
    let painted = paint_set(&models, &soot, &f.c, side);
    std::fs::create_dir_all(&dir).expect("dir");
    for (name, glb) in painted.glbs {
        std::fs::write(std::path::Path::new(&dir).join(name), glb).expect("write");
    }
}

// ---- WP11.12l-1: the l0 defects of the sweep (A3, A4) ----

/// A3: the outside of a wall is found from the middle of its volume, not from the origin. A wall at z = -10400..-10000
/// of a hut whose middle is at z = -12000 has its outside at +z; the origin as centre (the l0 rule) took -z.
#[test]
fn a_wall_off_the_origin_is_capped_on_its_outside() {
    use sf_model_gen::kit::Mat;
    use sf_model_gen::v6::kit::plain_box;
    let wall = plain_box([-2000, 0, -10_400], [2000, 3000, -10_000], Mat(0));
    // The z range of the cap strips: the upward triangles lying in the plane.
    let strip_z = |centres: &[[i32; 3]], cap: i32| {
        let c = clip_capped(&wall, Plane::level(1500), centres, cap, 500);
        let ts: Vec<Tri> = c
            .mesh
            .tris
            .iter()
            .filter(|t| t.v.iter().all(|p| p[1] == 1500) && t.normal()[1] > 0)
            // Only the strips of the two long faces (the end faces' strips run across the wall).
            .filter(|t| {
                t.v.iter().map(|p| p[0]).max() > t.v.iter().map(|p| p[0]).min().map(|m| m + 1000)
            })
            .copied()
            .collect();
        let (lo, hi) = bounds(&ts);
        (lo[2], hi[2])
    };
    // A strip narrower than the wall hangs inwards from the face that got it.
    assert_eq!(strip_z(&[[0, 0, -12_000]], 150), (-10_150, -10_000));
    assert_eq!(strip_z(&[[0, 0, 0]], 150), (-10_400, -10_250));
    // A strip as wide as the wall closes the whole top.
    assert_eq!(strip_z(&[[0, 0, -12_000]], 400), (-10_400, -10_000));
    // With several middles the nearest one counts: a second hut's middle at z = -8000 makes -z the outside.
    assert_eq!(
        strip_z(&[[0, 0, -12_000], [0, 0, -8000]], 150),
        (-10_150, -10_000)
    );
    assert_eq!(
        strip_z(&[[0, 0, -8000], [0, 0, 30_000]], 150),
        (-10_400, -10_250)
    );
}

/// A3: a face on the line through the middle (away == 0) ties and is decided by its direction: of two such faces
/// (the two ends of two walls meeting at the middle) the one looking towards +x caps, the one looking towards -x does not.
#[test]
fn a_face_on_the_line_through_the_middle_ties_by_direction() {
    use sf_model_gen::kit::Mat;
    use sf_model_gen::v6::kit::plain_box;
    let caps = |lo: [i32; 3], hi: [i32; 3]| {
        clip_capped(
            &plain_box(lo, hi, Mat(0)),
            Plane::level(1500),
            &[[0, 0, 0]],
            150,
            500,
        )
        .caps
    };
    // Walls 400 thick centred on z = 0: both long faces look away from the middle (4 triangles), plus the far end.
    // [0, 4000]: the +x end caps (2), the -x end (on the line, looks -x) does not.
    assert_eq!(caps([0, 0, -200], [4000, 3000, 200]), 6);
    // [-4000, 0]: the -x end caps (2), the +x end (on the line, looks +x) caps too (a tie goes to +x).
    assert_eq!(caps([-4000, 0, -200], [0, 3000, 200]), 8);
}

/// A3: the cap is never narrower than the kit's wall (400): no open strip is left on a cut wall.
#[test]
fn the_cap_covers_the_wall_thickness() {
    use sf_model_gen::v6::structures::states::cap_width;
    let f = fixture();
    let set = setup(&f);
    assert_eq!(f.c.states.cap_mm, 260);
    assert_eq!(f.k.d("wall.thick"), 400);
    assert_eq!(cap_width(&set), 400);
}

/// A4: the scaffolding keeps four corner poles at level 2, so it is as high at every level.
#[test]
fn the_scaffolding_keeps_its_poles_at_level_two() {
    let f = fixture();
    let set = setup(&f);
    let m = derive(&set, State::Scaffolding);
    let top = |lod: usize| bounds(&tris(&m, lod)).1[1];
    assert_eq!(top(2), top(0));
    assert_eq!(top(1), top(0));
    // Four poles of 60 mm at the corners reach the top at level 2.
    let steel = f.pal.mat("arch_steel");
    let high: Vec<Tri> = tris(&m, 2)
        .into_iter()
        .filter(|t| t.mat == steel && t.v.iter().any(|p| p[1] == top(2)))
        .collect();
    assert!(high.len() >= 4, "{}", high.len());
}

/// WP11.12l-4: the harness's foundation furniture, corner marks and build-state aim divisor moved out of `states.rs`
/// (the files did not move), pinned as literals.
#[test]
fn the_site_numbers_are_these() {
    let s = Config::parse(RON).expect("parses").states;
    assert_eq!(s.build_aim_div, 4);
    let t = &s.site;
    assert_eq!(
        (t.corner_mark_mm, t.formwork_mm, t.rebar_mm),
        ((300, 4), (60, 120), (1000, 900, 2000, 20, 600))
    );
    assert_eq!(
        (t.pegs_mm, t.line_mm, t.stakes_mm),
        ((30, 500, 2000), (420, 436, 8), (40, 40, 900))
    );
    assert_eq!(
        (t.strings_permille, t.strings_mm, t.marker_mm),
        (
            (-400, 100, 600),
            (300, 450, 380, 396),
            (700, 40, 700, 450, 300)
        )
    );
}

/// WP11.12l-6: the worn team paint is checked on load: a strength that would leave a faded texel outside the asset
/// checker's team count (mask 500 and below), or a flat full mask, is refused.
#[test]
fn the_team_paint_is_checked_on_load() {
    for (from, to) in [
        ("            strength: 780,", "            strength: 950,"),
        ("            strength: 780,", "            strength: 560,"),
        ("            chip_from: 760,", "            chip_from: 300,"),
        ("            edge_mm: 45,", "            edge_mm: 900,"),
    ] {
        assert!(RON.contains(from));
        let bad = RON.replacen(from, to, 1);
        let err = Config::parse(&bad).expect_err(to);
        assert!(err.contains("team.paint"), "{to}: {err}");
    }
}

/// The seven Meridian structures whose shared image the team tests read (WP11.12l-6).
const MERIDIAN: [&str; 7] = [
    "construction_center",
    "refinery",
    "barracks",
    "vehicle_factory",
    "power_plant",
    "radar",
    "ore_silo",
];

/// The shipped image of a structure: (width, RGBA).
fn shipped_png(stem: &str) -> (u32, Vec<u8>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../assets/set_v6/meridian_{stem}_basecolor.png"));
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut r = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba, "{stem}");
    buf.truncate(info.buffer_size());
    (info.width, buf)
}

fn lin(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// CIE Lab (D65) of a linear RGB colour.
fn lab(c: [f64; 3]) -> [f64; 3] {
    let x = (0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2]) / 0.95047;
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let z = (0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2]) / 1.08883;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    [
        116.0 * f(y) - 16.0,
        500.0 * (f(x) - f(y)),
        200.0 * (f(y) - f(z)),
    ]
}

/// The player colours of the game: the standard set (`units.ron`) and the colour-blind set, as sRGB.
fn player_sets() -> Vec<Vec<[u8; 3]>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/config");
    let grab = |file: &str, from: &str, to: &str| -> Vec<[u8; 3]> {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let a = text.find(from).unwrap();
        let b = a + text[a..].find(to).unwrap();
        text[a..b]
            .split("srgb: (")
            .skip(1)
            .map(|s| {
                let v: Vec<u8> = s
                    .split(')')
                    .next()
                    .unwrap()
                    .split(',')
                    .map(|n| n.trim().parse().unwrap())
                    .collect();
                [v[0], v[1], v[2]]
            })
            .collect()
    };
    let sets = vec![
        grab("units.ron", "palette: [", "shapes:"),
        grab("palette_colour_blind.ron", "players: [", "minimap:"),
    ];
    assert!(sets.iter().all(|s| s.len() == 4), "{sets:?}");
    sets
}

/// The closest pair of team colours per light preset (neutral, day, overcast, dusk, clear_day, low_dusk, grey_day) and case (sun-lit roof, roof in a
/// structure's shadow, upright out of the sun), dE76 after the preset's grade, measured 18-12-2026 (WP11.12l-6 fix
/// round). The floors the fix plan proposed (12 on a sun-lit roof, the owner's 10.5 in shadow, 6 upright) hold only for
/// `neutral` and for overcast upright; the graded `day`, `overcast` and `dusk` fall under them. Every closest pair is
/// on the refinery: vermilion against reddish purple (colour-blind set) or the standard blue against magenta. Not
/// retuned in this package: the gap is in `docs/rules/structures_v6.md`. Without the grade (printed by the test) all
/// twelve of the four older lights reach their floor: sun 14.41 / 12.78 / 13.14 / 13.14, shadow 11.79 / 10.72 / 11.91 / 10.89, upright 8.57 /
/// 7.20 / 7.99 / 6.29; the grades of day, overcast and dusk take 1.4 to 2.3 dE off the closest pair.
/// The looks of WP11.18a take less off it: `clear_day` and `grey_day` are clear of the looks they follow in all three
/// cases, `low_dusk` in shadow only (upright 4.23 against 4.53). Without the grade `grey_day` reaches its floors (13.16 / 11.98 /
/// 8.57), `clear_day` misses the one in shadow by 0.03 (12.86 / 10.47 / 6.78) and `low_dusk` all three (11.60 / 10.43 / 5.82).
// WP11.14l-4: re-measured on the repacked image (every value within 0.1 dE of the old pin; the floors hold).
const TEAM_DE: [[f64; 3]; 7] = [
    [14.36, 11.75, 8.54],
    [10.62, 8.62, 5.77],
    [11.61, 10.23, 6.50],
    [10.88, 8.54, 4.51],
    [11.73, 9.46, 6.01],
    [10.79, 9.58, 4.20],
    [12.54, 11.14, 7.68],
];

/// The closest pair of player colours per light preset of `light_look.ron` in three cases: (a) a face looking up in
/// the sun, (b) the same face in a structure's full shadow, (c) an upright face out of the sun. Each the smallest over
/// the seven Meridian structures and the 12 pairs inside the two colour sets (the sets never mix).
fn team_de_per_preset(
    lights: &sf_data::light_look::LightLook,
    graded: bool,
) -> Vec<(String, [f64; 3])> {
    use sf_render::glam::Vec3;
    use sf_render::scene::Lighting;
    use sf_render::sun_shadow::SunShadow;
    let grades = sf_data::grade_look::GradeLook::embedded();
    lights.check_grades(&grades).unwrap();
    // Per structure: its team texels as (linear colour, mask).
    type Texels = Vec<([f64; 3], f64)>;
    let images: Vec<(&str, Texels)> = MERIDIAN
        .iter()
        .map(|stem| {
            let (_, rgba) = shipped_png(stem);
            let team: Vec<([f64; 3], f64)> = rgba
                .chunks_exact(4)
                .filter(|p| p[3] < 128)
                .map(|p| {
                    (
                        [lin(p[0]), lin(p[1]), lin(p[2])],
                        1.0 - f64::from(p[3]) / 255.0,
                    )
                })
                .collect();
            assert!(team.len() > 1000, "{stem}: {} team texels", team.len());
            (*stem, team)
        })
        .collect();
    let sets = player_sets();
    let mut out = Vec::new();
    for preset in &lights.presets {
        let light = Lighting::from_params(&preset.light);
        let shadow = SunShadow::from_params(&preset.shadow, &lights.shadow_map);
        let look = grades.preset(&preset.grade).unwrap();
        let up = Vec3::Y;
        let cases = [
            light.lit(up),
            shadow.in_full_shadow(&light).lit(up),
            light.ambient_for(0.0),
        ];
        let mut worst = [f64::MAX; 3];
        for (stem, team) in &images {
            for set in &sets {
                // The shader's blend (`scene.wgsl`, vertex colour 1): mix(texel, mute(player) x luma(texel), mask),
                // averaged over the team texels of the image.
                let means: Vec<[f64; 3]> = set
                    .iter()
                    .map(|&pc| {
                        let c = pc.map(lin);
                        let pl = light.mute_team(Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32));
                        let pl = [f64::from(pl.x), f64::from(pl.y), f64::from(pl.z)];
                        let mut acc = [0.0; 3];
                        for (t, m) in team {
                            let shade = 0.2126 * t[0] + 0.7152 * t[1] + 0.0722 * t[2];
                            for k in 0..3 {
                                acc[k] += t[k] * (1.0 - m) + pl[k] * shade * m;
                            }
                        }
                        acc.map(|v| v / team.len() as f64)
                    })
                    .collect();
                for (n, lit) in cases.iter().enumerate() {
                    let seen: Vec<[f64; 3]> = means
                        .iter()
                        .map(|m| {
                            let c = [
                                (m[0] * f64::from(lit.x)) as f32,
                                (m[1] * f64::from(lit.y)) as f32,
                                (m[2] * f64::from(lit.z)) as f32,
                            ];
                            let c = if graded {
                                sf_render::grade::display(look, c)
                            } else {
                                c
                            };
                            lab(c.map(f64::from))
                        })
                        .collect();
                    for i in 0..seen.len() {
                        for j in i + 1..seen.len() {
                            let d = (0..3)
                                .map(|k| (seen[i][k] - seen[j][k]).powi(2))
                                .sum::<f64>()
                                .sqrt();
                            if d < worst[n] {
                                worst[n] = d;
                                if graded {
                                    eprintln!(
                                        "{} case {n} {stem}: {:?} vs {:?}: {d:.2} dE",
                                        preset.name, set[i], set[j]
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        out.push((preset.name.clone(), worst));
    }
    out
}

fn light_look_text() -> String {
    std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/config/light_look.ron"),
    )
    .unwrap()
}

/// WP11.12l-6, the M3 of team identification, measured under the game's own lights. For every light preset of
/// `light_look.ron` with the grade it names, the closest of the 12 pairs inside the two player-colour sets (`units.ron`
/// and the colour-blind set; 6 pairs each, the sets never mix) over the seven Meridian structures, in three cases:
/// (a) a mark on a face looking up in the sun (`Lighting::lit`), (b) the same mark in a structure's full shadow
/// (`SunShadow::in_full_shadow`), (c) an upright mark out of the sun (`Lighting::ambient_for(0)`). The numbers are
/// pinned in `TEAM_DE` (+-0.05); which of them reach 12 / 10.5 / 6 is written there.
/// The colour of a mark is the mean of the shader's blend over all team texels of the shipped image (each preset's mute
/// by `Lighting::mute_team`), times the light, then the preset's grade (`sf_render::grade::display`): not a rendered
/// pixel. No haze, no bloom, no zoom; a dark or dirty spot of a mark is averaged away. CIE76. The ungraded numbers are
/// printed for comparison.
#[test]
fn every_pair_of_team_colours_stays_apart_on_every_structure() {
    let lights = sf_data::light_look::LightLook::parse(&light_look_text()).unwrap();
    for (name, w) in team_de_per_preset(&lights, false) {
        eprintln!(
            "{name} ungraded: sun {:.2}, shadow {:.2}, upright {:.2}",
            w[0], w[1], w[2]
        );
    }
    let got = team_de_per_preset(&lights, true);
    for (name, w) in &got {
        eprintln!(
            "{name}: sun {:.2}, shadow {:.2}, upright {:.2}",
            w[0], w[1], w[2]
        );
    }
    let names: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "neutral",
            "day",
            "overcast",
            "dusk",
            "clear_day",
            "low_dusk",
            "grey_day"
        ]
    );
    for ((name, w), pin) in got.iter().zip(TEAM_DE) {
        for n in 0..3 {
            assert!(
                (w[n] - pin[n]).abs() <= 0.05,
                "{name} case {n}: {:.2} dE, pinned {:.2}",
                w[n],
                pin[n]
            );
        }
    }
}

/// WP11.12l-6: the team marks of the structures are muted. Over the team texels of every Meridian image the mean
/// mask lies between 550 and 800 per mille (the old flat mask was 1000 everywhere: a saturated rectangle), some texels
/// are chipped through to the undercoat or soft at the edge (mask under 500), and the texels under the paint are not
/// one flat grey (the spread of their brightness, dirt and streaks, is at least 8 levels).
#[test]
fn the_team_marks_are_muted_worn_and_soft_edged() {
    for stem in MERIDIAN {
        let (_, rgba) = shipped_png(stem);
        let px: Vec<&[u8]> = rgba.chunks_exact(4).filter(|p| p[3] < 255).collect();
        let masks: Vec<i64> = px
            .iter()
            .map(|p| 1000 - i64::from(p[3]) * 1000 / 255)
            .collect();
        let mean = masks.iter().sum::<i64>() / masks.len() as i64;
        assert!((550..=800).contains(&mean), "{stem}: mean team mask {mean}");
        let worn = masks.iter().filter(|&&m| m < 500).count() * 1000 / masks.len();
        assert!(
            worn >= 20,
            "{stem}: only {worn} per mille of team texels chipped or soft"
        );
        let mut g: Vec<i32> = px
            .iter()
            .filter(|p| p[3] < 128)
            .map(|p| i32::from(p[1]))
            .collect();
        g.sort_unstable();
        let spread = g[g.len() * 9 / 10] - g[g.len() / 10];
        assert!(spread >= 8, "{stem}: team texels flat (spread {spread})");
    }
}

/// Writes the files of some structures of the set, for looking at a change without the whole run:
/// `SF_OUT=<dir> SF_STEMS=meridian_barracks,...`.
#[test]
#[ignore = "writes files only; run with SF_OUT=<dir> and --ignored"]
fn write_some_structures() {
    let dir = std::path::PathBuf::from(std::env::var_os("SF_OUT").expect("set SF_OUT"));
    let stems = std::env::var("SF_STEMS").expect("set SF_STEMS");
    std::fs::create_dir_all(&dir).unwrap();
    let f = fixture();
    for s in sf_model_gen::v6::structures::SET {
        if !stems.split(',').any(|x| x == s.stem()) {
            continue;
        }
        let (models, set) = sf_model_gen::v6::structures::paint_structure(&f.k, &f.c, &f.pal, &s);
        for m in &models {
            println!("{}: {:?}", m.stem, m.triangles());
        }
        let team = f.pal.team();
        let setup = Setup {
            k: &f.k,
            c: &f.c,
            pal: &f.pal,
            s: &s,
        };
        for state in State::SHARED {
            let share = [0, 1, 2].map(|l| {
                let (body, _) = level(&setup, state, Lod(l));
                team_share(&body.tris, team, 200)
            });
            println!(
                "team {} {state:?}: {share:?} (floor {})",
                s.stem(),
                f.c.team.floor_permille
            );
        }
        if sf_model_gen::v6::structures::remains::has_yard(&f.c, &s) {
            let ruin = sf_model_gen::v6::structures::remains::paint_ruin(&setup).1;
            std::fs::write(dir.join(&ruin.png_name), &ruin.png).unwrap();
            for (name, bytes) in &ruin.glbs {
                std::fs::write(dir.join(name), bytes).unwrap();
            }
        }
        std::fs::write(dir.join(&set.png_name), &set.png).unwrap();
        for (name, bytes) in &set.glbs {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
}

/// WP11.14v0: the two Veyran probes through the same `derive` and `paint_set` as the set; writes their files into
/// `SF_OUT`. `SF_OUT=<dir> cargo test -p sf_model_gen --test fast -- write_the_veyran_probes --ignored`
#[test]
#[ignore = "writes files only; run with SF_OUT=<dir> and --ignored"]
fn write_the_veyran_probes() {
    use sf_model_gen::v6::structures::veyran_probe::{HALL, SHED};
    let dir = std::path::PathBuf::from(std::env::var_os("SF_OUT").expect("set SF_OUT"));
    std::fs::create_dir_all(&dir).unwrap();
    let f = fixture();
    for s in [HALL, SHED] {
        let (models, set) = sf_model_gen::v6::structures::paint_structure(&f.k, &f.c, &f.pal, &s);
        for m in &models {
            println!("{}: {:?}", m.stem, m.triangles());
        }
        std::fs::write(dir.join(&set.png_name), &set.png).unwrap();
        for (name, bytes) in &set.glbs {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
}

/// WP11.14v0: every measure of the Veyran shells as a literal, and a bad one refused with its field named.
#[test]
fn the_veyran_shell_measures_are_pinned_and_checked() {
    let v = Config::shipped().veyran;
    assert_eq!(
        (
            v.wall_mm,
            v.lift_mm,
            v.chamfer_mm,
            v.parapet_mm,
            v.tooth_rise_mm
        ),
        (450, 750, 1100, 550, 1300)
    );
    assert_eq!(v.buttress_mm, (600, 750, 250, 2800));
    assert_eq!((v.plinth_mm, v.trim_mm), ((700, 180), (130, 60)));
    assert_eq!(v.plate_mm, (1100, 60, 70, 360));
    assert_eq!(v.lattice_mm, (900, 650, 70, 850, 800));
    assert_eq!(v.check(), Vec::<String>::new());
    let bad = RON.replacen(
        "lift_mm: 750, chamfer_mm: 1100",
        "lift_mm: 100, chamfer_mm: 1100",
        1,
    );
    assert_ne!(bad, RON);
    let e = Config::parse(&bad).expect_err("a lift of 100 mm");
    assert!(format!("{e:?}").contains("veyran.lift_mm"), "{e:?}");
}

/// WP11.14v0: the two Veyran probes keep the harness's rules in every state and level, on the same `level` the set
/// uses: team share in the band (finished), between the floor and the top (states) or none (ruin), no panel over the
/// cap, inside the footprint, and every state and the ruin within the kit's building budget at every level.
#[test]
fn the_veyran_probes_keep_the_state_rules() {
    use sf_model_gen::v6::structures::veyran_probe::{HALL, SHED};
    let f = fixture();
    let team = f.pal.team();
    let (lo, hi) = f.c.team.band_permille;
    for s in [HALL, SHED] {
        let set = Setup {
            k: &f.k,
            c: &f.c,
            pal: &f.pal,
            s: &s,
        };
        let cells = f.c.record(s.record).cells;
        for state in State::SHARED.into_iter().chain([State::Ruin]) {
            for (l, budget) in sf_model_gen::v6::kit::arch_config::BUILDING_BUDGET
                .into_iter()
                .enumerate()
            {
                let (body, _) = level(&set, state, Lod(l as u8));
                let share = team_share(&body.tris, team, 200);
                let what = format!("{} {state:?} level {l}", s.stem());
                let floor = if state == State::Finished {
                    lo
                } else {
                    f.c.team.floor_permille
                };
                // A ruin carries no player colour.
                let floor = if state == State::Ruin { 0 } else { floor };
                assert!((floor..=hi).contains(&share), "{what}: team {share}");
                for p in team_panels(&body.tris, team) {
                    assert!(panel_width(p) <= f.c.team.panel_cap_mm, "{what}: {p:?}");
                }
                let (a, b) = bounds(&body.tris);
                let (hx, hz) = (cells.0 * f.c.cell_mm / 2, cells.1 * f.c.cell_mm / 2);
                assert!(
                    a[0] >= -hx && b[0] <= hx && a[2] >= -hz && b[2] <= hz,
                    "{what}: {a:?} {b:?}"
                );
                let n = body.tris.len();
                assert!(n <= budget, "{what}: {n} triangles");
            }
        }
    }
}

/// WP11.14v0: a Veyran structure on a Timber record (the barracks) breaks as masonry, heavy and ruin: no charred or
/// plank wood of a timber house; the same recipe as Meridian does break as timber.
#[test]
fn a_veyran_house_on_a_timber_record_breaks_as_masonry() {
    use sf_model_gen::v6::structures::{Faction, Structure, veyran_probe::SHED};
    let f = fixture();
    let meridian = Structure {
        faction: Faction::Meridian,
        ..SHED
    };
    // The heavy heap of masonry has its dust (a timber one earth); the timber ruin keeps planks.
    let (dust, planks) = (f.pal.mat("ruin_rubble"), f.pal.mat("arch_planks_old"));
    let used = |s: &Structure, state, mat| {
        let set = Setup {
            k: &f.k,
            c: &f.c,
            pal: &f.pal,
            s,
        };
        level(&set, state, Lod(0))
            .0
            .tris
            .iter()
            .any(|t| t.mat == mat)
    };
    assert!(
        used(&SHED, State::Heavy, f.pal.mat("st_rubble")),
        "Veyran heavy: masonry dust"
    );
    assert!(
        !used(&meridian, State::Heavy, dust),
        "a timber heap has none"
    );
    assert!(!used(&SHED, State::Ruin, planks), "Veyran ruin: no planks");
    assert!(
        used(&meridian, State::Ruin, planks),
        "the Meridian ruin has planks"
    );
}

/// WP11.14v0: a yard `veyran_<record>` passes the load check (it stands on that record's footprint); an unknown id
/// does not.
#[test]
fn a_veyran_yard_id_is_accepted_and_an_unknown_one_refused() {
    // The last `id: "barracks",` of the file is the yard's (the first is the record's).
    let at = RON.rfind("id: \"barracks\",").expect("the barracks yard");
    let yard = |id: &str| {
        let tail = RON[at..].replacen("barracks", id, 1);
        format!("{}{tail}", &RON[..at])
    };
    let own = yard("veyran_barracks");
    assert_ne!(own, RON);
    let c = Config::parse(&own).expect("veyran_barracks names the barracks footprint");
    use sf_model_gen::v6::structures::{Faction, Structure, remains, veyran_probe::SHED};
    let meridian = Structure {
        faction: Faction::Meridian,
        ..SHED
    };
    assert!(remains::has_yard(&c, &SHED));
    assert!(!remains::has_yard(&c, &meridian));
    let bad = yard("veyran_shed");
    let e = Config::parse(&bad).expect_err("no such record");
    assert!(e.contains("veyran_shed"), "{e}");
}

/// WP11.14v0: the far (level 2) hall keeps its inner wall faces, looking into the hall.
#[test]
fn the_far_hall_has_inner_faces_that_look_inwards() {
    use sf_model_gen::v6::structures::{Ctx, veyran};
    let f = fixture();
    let cx = Ctx {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        lod: Lod(2),
        wear: 0,
        bare: false,
    };
    let s = veyran::Skin::new(&cx, &f.pal);
    let (hx, t) = (4000, f.c.veyran.wall_mm);
    let m = veyran::concrete_hall(&cx, s, (-hx, -hx, hx, hx), 3000, (2000, 2000));
    // The inner face of the +x wall: at x = hx - wall, its normal towards -x.
    let inner: Vec<_> = m
        .tris
        .iter()
        .filter(|tri| tri.v.iter().all(|v| v[0] == hx - t))
        .collect();
    assert!(!inner.is_empty());
    assert!(inner.iter().all(|tri| tri.normal()[0] < 0));
}

/// WP11.14v1 and v2: the Veyran power plant, barracks, refinery and vehicle factory keep the harness's rules in every state and the ruin at every level: team share,
/// panel cap, footprint and the building budget; its ruin is concrete and plate, no brick, timber or char.
#[test]
fn the_veyran_structures_keep_the_state_rules() {
    use sf_model_gen::v6::structures::veyran_barracks::VEYRAN_BARRACKS;
    use sf_model_gen::v6::structures::veyran_center::VEYRAN_CENTER;
    use sf_model_gen::v6::structures::veyran_factory::VEYRAN_FACTORY;
    use sf_model_gen::v6::structures::veyran_power::VEYRAN_POWER;
    use sf_model_gen::v6::structures::veyran_radar::VEYRAN_RADAR;
    use sf_model_gen::v6::structures::veyran_refinery::VEYRAN_REFINERY;
    use sf_model_gen::v6::structures::veyran_silo::VEYRAN_ORE_SILO;
    let f = fixture();
    let team = f.pal.team();
    let (lo, hi) = f.c.team.band_permille;
    for s in [
        VEYRAN_POWER,
        VEYRAN_BARRACKS,
        VEYRAN_REFINERY,
        VEYRAN_CENTER,
        VEYRAN_FACTORY,
        VEYRAN_RADAR,
        VEYRAN_ORE_SILO,
    ] {
        let set = Setup {
            k: &f.k,
            c: &f.c,
            pal: &f.pal,
            s: &s,
        };
        let cells = f.c.record(s.record).cells;
        let (hx, hz) = (cells.0 * f.c.cell_mm / 2, cells.1 * f.c.cell_mm / 2);
        for state in State::SHARED.into_iter().chain([State::Ruin]) {
            let budgets = sf_model_gen::v6::kit::arch_config::BUILDING_BUDGET;
            for (l, budget) in budgets.into_iter().enumerate() {
                let (body, _) = level(&set, state, Lod(l as u8));
                let what = format!("{} {state:?} level {l}", s.stem());
                let share = team_share(&body.tris, team, 200);
                let floor = match state {
                    State::Finished => lo,
                    State::Ruin => 0,
                    _ => f.c.team.floor_permille,
                };
                assert!((floor..=hi).contains(&share), "{what}: team {share}");
                for p in team_panels(&body.tris, team) {
                    assert!(panel_width(p) <= f.c.team.panel_cap_mm, "{what}: {p:?}");
                }
                let (a, b) = bounds(&body.tris);
                assert!(
                    a[0] >= -hx && b[0] <= hx && a[2] >= -hz && b[2] <= hz,
                    "{what}: {a:?} {b:?}"
                );
                let n = body.tris.len();
                assert!(n <= budget, "{what}: {n} triangles");
                if matches!(state, State::Heavy | State::Ruin) {
                    for name in ["ruin_brick", "arch_brick", "arch_planks_old", "ruin_char"] {
                        let m = f.pal.mat(name);
                        assert!(body.tris.iter().all(|t| t.mat != m), "{what}: {name}");
                    }
                }
            }
        }
    }
}

/// WP11.14v3: the named points of the finished Veyran refinery, by name and place (`structures_v6.md`), at the finest
/// level; no other prefix on the working building.
#[test]
fn the_veyran_refinery_names_its_points() {
    use sf_model_gen::v6::structures::veyran_refinery::VEYRAN_REFINERY;
    let f = fixture();
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_REFINERY,
    };
    let (_, anchors) = level(&set, State::Finished, Lod(0));
    let got: Vec<(String, [i32; 3])> = anchors.into_iter().collect();
    let want: Vec<(String, [i32; 3])> = ANCHORS.iter().map(|&(n, p)| (n.to_owned(), p)).collect();
    assert_eq!(got, want);
}

const ANCHORS: [(&str, [i32; 3]); 5] = [
    ("fx_chimney_0", [-4000, 8300, 5600]),
    ("fx_steam_0", [-1600, 5150, 4000]),
    ("light_flood_0", [5000, 2980, -400]),
    ("light_flood_1", [-4600, 2980, 7300]),
    ("light_door", [3500, 2800, 2000]),
];

/// WP11.14v3: the ramp of the Veyran refinery runs down to the `+x` edge on the harvester's dock row (`unit_defs.ron`:
/// exit_side PosX, `sf_sim::placement::exit_cell`), and nothing stands on it below the lamp over the bay.
#[test]
fn the_veyran_ramp_is_on_the_dock_row_and_clear() {
    use sf_model_gen::v6::structures::veyran_refinery::VEYRAN_REFINERY;
    let defs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/config/unit_defs.ron"),
    )
    .unwrap();
    let at = defs.find("id: \"refinery\"").unwrap();
    let rec = &defs[at..at + 400];
    assert!(rec.contains("exit_side: PosX"), "{rec}");
    assert!(rec.contains("footprint: (width: 3, height: 4)"), "{rec}");
    let f = fixture();
    // exit_cell (x + w, y + h / 2), its middle half a cell further, from the footprint's middle.
    let (w, h) = (3, 4);
    let dock = (
        (2 * w + 1 - w) * f.c.cell_mm / 2,
        (2 * (h / 2) + 1 - h) * f.c.cell_mm / 2,
    );
    assert_eq!(dock, (8000, 2000));
    let p = &f.c.veyran_refinery;
    let (end_x, top, wide) = p.ramp_mm;
    let sill = p.bay_mm.2;
    let (za, zb) = (dock.1 - wide / 2, dock.1 + wide / 2);
    // The footprint's +x edge, and the foot on the apron (100 mm).
    assert_eq!(end_x, 3 * f.c.cell_mm / 2);
    let foot = 120;
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_REFINERY,
    };
    let (body, _) = level(&set, State::Finished, Lod(0));
    let plate = f.pal.mat("st_plate");
    let face: std::collections::BTreeSet<[i32; 3]> = body
        .tris
        .iter()
        .filter(|t| {
            t.mat == plate
                && t.v.iter().all(|&v| {
                    [
                        [sill, top, za],
                        [sill, top, zb],
                        [end_x, foot, za],
                        [end_x, foot, zb],
                    ]
                    .contains(&v)
                })
        })
        .flat_map(|t| t.v)
        .collect();
    assert_eq!(face.len(), 4, "the ramp's face: {face:?}");
    for state in [State::Finished, State::Damaged, State::Heavy] {
        let (body, _) = level(&set, state, Lod(0));
        for t in &body.tris {
            let middle: [i32; 3] =
                std::array::from_fn(|i| t.v.iter().map(|v| v[i]).sum::<i32>() / 3);
            for [x, y, z] in t.v.into_iter().chain([middle]) {
                // Inside the rails; the ore spilt on the ramp and its ribs are lower than 250 mm.
                let over = x > sill + 100 && x < end_x - 100 && z > za + 150 && z < zb - 150;
                let surface = top + (foot - top) * (x - sill) / (end_x - sill);
                assert!(
                    !(over && y > surface + 250 && y < 2800),
                    "{state:?}: {:?} stands on the ramp",
                    t.v
                );
            }
        }
    }
}

/// WP11.14v5: the named points of the finished Veyran construction center (`structures_v6.md`), at the finest level.
#[test]
fn the_veyran_center_names_its_points() {
    use sf_model_gen::v6::structures::veyran_center::VEYRAN_CENTER;
    let f = fixture();
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_CENTER,
    };
    let (_, anchors) = level(&set, State::Finished, Lod(0));
    let got: Vec<(String, [i32; 3])> = anchors.into_iter().collect();
    let want = [
        ("fx_chimney_0", [-4700, 5500, -3500]),
        ("fx_steam_0", [1500, 4150, -600]),
        ("light_flood_0", [-6300, 3580, 6300]),
        ("light_flood_1", [3100, 3580, 6400]),
        ("light_door", [-2300, 2300, 4080]),
    ];
    let want: Vec<(String, [i32; 3])> = want.iter().map(|&(n, p)| (n.to_owned(), p)).collect();
    assert_eq!(got, want);
}

/// WP11.14v4: the named points of the finished Veyran vehicle factory, by name and place (`structures_v6.md`), at the
/// finest level; no other prefix on the working building.
#[test]
fn the_veyran_factory_names_its_points() {
    use sf_model_gen::v6::structures::veyran_factory::VEYRAN_FACTORY;
    let f = fixture();
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_FACTORY,
    };
    let (_, anchors) = level(&set, State::Finished, Lod(0));
    let got: Vec<(String, [i32; 3])> = anchors.into_iter().collect();
    let want: Vec<(String, [i32; 3])> = [
        ("fx_steam_0", [1700, 5800, 600]),
        ("fx_chimney_0", [-2700, 6450, -4550]),
        ("fx_chimney_1", [-1600, 6450, -4550]),
        ("light_flood_0", [4900, 2980, 4800]),
        ("light_flood_1", [-4800, 2980, 7000]),
        ("light_door", [-850, 2700, 4650]),
    ]
    .iter()
    .map(|&(n, p)| (n.to_owned(), p))
    .collect();
    assert_eq!(got, want);
}

/// WP11.14v4: the open south door, which the game camera looks at, has nothing standing in front of it (only the low
/// yard fence) in a finished or damaged factory.
#[test]
fn the_veyran_factory_south_door_is_not_hidden() {
    use sf_model_gen::v6::structures::veyran_factory::VEYRAN_FACTORY;
    let f = fixture();
    let p = &f.c.veyran_factory;
    let (dx0, dx1, dh) = p.door_south_mm;
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_FACTORY,
    };
    for state in [State::Finished, State::Damaged] {
        let (body, _) = level(&set, state, Lod(0));
        for t in &body.tris {
            let middle: [i32; 3] =
                std::array::from_fn(|i| t.v.iter().map(|v| v[i]).sum::<i32>() / 3);
            for [x, y, z] in t.v.into_iter().chain([middle]) {
                let over = x > dx0 + 100 && x < dx1 - 100 && z > p.hall_mm.3 + 400;
                assert!(!(over && y > 900 && y < dh), "{state:?}: {:?}", t.v);
            }
        }
    }
}

/// WP11.14v4: the lane out of the gate (the exit cell's row, model z +2000, `exit_side: PosX`) holds nothing that
/// stands between the apron and the canopy, in the states a finished factory has.
#[test]
fn the_veyran_factory_lane_is_clear() {
    use sf_model_gen::v6::structures::veyran_factory::VEYRAN_FACTORY;
    let f = fixture();
    let p = &f.c.veyran_factory;
    let (gz0, gz1, gh) = p.gate_mm;
    assert_eq!((gz0 + gz1) / 2, 2000);
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_FACTORY,
    };
    for state in [State::Finished, State::Damaged, State::Heavy] {
        let (body, _) = level(&set, state, Lod(0));
        for t in &body.tris {
            let middle: [i32; 3] =
                std::array::from_fn(|i| t.v.iter().map(|v| v[i]).sum::<i32>() / 3);
            for [x, y, z] in t.v.into_iter().chain([middle]) {
                let over = x > p.hall_mm.2 + 200 && z > gz0 + 100 && z < gz1 - 100;
                assert!(!(over && y > 300 && y < gh), "{state:?}: {:?}", t.v);
            }
        }
    }
}

/// WP11.14v6: the named points of the finished Veyran radar (`structures_v6.md`), at the finest level.
#[test]
fn the_veyran_radar_names_its_points() {
    use sf_model_gen::v6::structures::veyran_radar::VEYRAN_RADAR;
    let f = fixture();
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_RADAR,
    };
    let (_, anchors) = level(&set, State::Finished, Lod(0));
    let got: Vec<(String, [i32; 3])> = anchors.into_iter().collect();
    let want = [
        ("fx_chimney_0", [3050, 3350, -450]),
        ("light_flood_0", [-3300, 2780, 3350]),
        ("light_flood_1", [3250, 2780, -3300]),
        ("light_door", [-800, 1940, 1860]),
    ];
    let want: Vec<(String, [i32; 3])> = want.iter().map(|&(n, p)| (n.to_owned(), p)).collect();
    assert_eq!(got, want);
}

/// WP11.14v7: the named points of the finished Veyran ore silo, by name and place, at the finest level.
#[test]
fn the_veyran_silo_names_its_points() {
    use sf_model_gen::v6::structures::veyran_silo::VEYRAN_ORE_SILO;
    let f = fixture();
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &VEYRAN_ORE_SILO,
    };
    let (_, anchors) = level(&set, State::Finished, Lod(0));
    let got: Vec<(String, [i32; 3])> = anchors.into_iter().collect();
    let want = [
        ("light_door", [-2450, 1540, 1700]),
        ("fx_steam_0", [-1800, 3286, 300]),
        ("light_flood_0", [3050, 2780, 2600]),
    ];
    let want: Vec<(String, [i32; 3])> = want.iter().map(|&(n, p)| (n.to_owned(), p)).collect();
    assert_eq!(got, want);
}

/// The named points of the finished `s` at the finest level are exactly `want` (WP11.14v8).
fn names_its_points(s: sf_model_gen::v6::structures::Structure, want: &[(&str, [i32; 3])]) {
    let f = fixture();
    let set = Setup {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        s: &s,
    };
    let (_, anchors) = level(&set, State::Finished, Lod(0));
    let got: Vec<(String, [i32; 3])> = anchors.into_iter().collect();
    let want: Vec<(String, [i32; 3])> = want.iter().map(|&(n, p)| (n.to_owned(), p)).collect();
    assert_eq!(got, want);
}

/// WP11.14v8: the named points of the Veyran power plant (`structures_v6.md`).
#[test]
fn the_veyran_power_names_its_points() {
    use sf_model_gen::v6::structures::veyran_power::VEYRAN_POWER;
    names_its_points(
        VEYRAN_POWER,
        &[
            ("fx_chimney_0", [2600, 8200, -1100]),
            ("fx_steam_0", [-1850, 6900, -3600]),
            ("fx_steam_1", [1800, 6900, -3600]),
            ("light_flood_0", [-1300, 3950, 4700]),
            ("light_flood_1", [-1300, 3950, -600]),
            ("light_door", [1150, 2900, 5100]),
        ],
    );
}

/// WP11.14v8: the named points of the Veyran barracks (`structures_v6.md`).
#[test]
fn the_veyran_barracks_names_its_points() {
    use sf_model_gen::v6::structures::veyran_barracks::VEYRAN_BARRACKS;
    names_its_points(
        VEYRAN_BARRACKS,
        &[
            ("fx_chimney_0", [3000, 4300, -1600]),
            ("light_flood_0", [2200, 6500, -3200]),
            ("light_door", [-1450, 2500, 3300]),
            ("light_flood_1", [-2900, 3000, 3100]),
            ("fx_steam_0", [-2450, 5300, -2100]),
        ],
    );
}

/// WP11.14v8: the shipped places of the new Veyran details, and their checks.
#[test]
fn the_veyran_detail_places_are_pinned_and_checked() {
    let c = Config::shipped();
    let (power, barracks) = (&c.veyran_power, &c.veyran_barracks);
    assert_eq!(power.clerestory_mm, [-600, -100, 400]);
    assert_eq!(power.monitor_slits_mm, [-550, -50]);
    assert_eq!(power.jumpers_mm, [-400, 400]);
    assert_eq!(barracks.side_windows_mm, [-2900, -2100, -300, 500]);
    assert_eq!(barracks.yard_lamp_mm, (-3200, 3100, 3100));
    assert_eq!(barracks.barrels_at_mm, (1700, -4600));
    assert_eq!(barracks.crates_at_mm, (1200, 4900));
    assert_eq!(barracks.cable_tray_z_mm, (-4100, 1500));

    let mut p = power.clone();
    (p.clerestory_mm, p.monitor_slits_mm, p.jumpers_mm) = ([0, 200, 600], [0, 300], [-700, 0]);
    assert_eq!(
        p.check(),
        ["clerestory_mm", "monitor_slits_mm", "jumpers_mm"]
            .map(|f| format!("veyran_power.{f}: out of range"))
    );
    let mut b = barracks.clone();
    b.side_windows_mm = [0, 600, 1400, 2200];
    b.yard_lamp_mm = (-3600, 3100, 3100);
    b.barrels_at_mm = (1700, -5700);
    b.crates_at_mm = (3600, 4900);
    b.cable_tray_z_mm = (1500, -4100);
    assert_eq!(
        b.check(),
        [
            "yard_lamp_mm",
            "barrels_at_mm",
            "crates_at_mm",
            "cable_tray_z_mm",
            "side_windows_mm",
        ]
        .map(|f| format!("veyran_barracks.{f}: out of range"))
    );
}

/// WP11.14b1: the Veyran bunker's numbers as literals, and bad ones refused with their fields named.
#[test]
fn the_veyran_bunker_numbers_are_pinned_and_checked() {
    let b = Config::shipped().veyran_bunker;
    assert_eq!((b.apron_mm, b.roof_mm), ((3850, 150), (320, 120)));
    assert_eq!(b.hull_mm, (2900, 2450, 850, 420, 800, 1750));
    assert_eq!(b.slit_mm, (950, 200, 1000, 420));
    assert_eq!(
        (b.slits_x_mm.as_slice(), b.slits_z_mm.as_slice()),
        ([-1500, 1500].as_slice(), [-850, 850].as_slice())
    );
    assert_eq!(
        (b.door_mm, b.cheek_mm),
        ((1100, 1350), (1450, 950, 850, 1150))
    );
    assert_eq!(b.stripe_mm, (280, 170, 520));
    assert_eq!(
        b.teeth_mm,
        [
            (-3450, -3200, 320, 750),
            (3450, -3200, 320, 750),
            (-3450, 3200, 320, 750),
            (3450, 3200, 320, 750),
            (-3450, -2500, 260, 550),
            (3450, -2500, 260, 550),
        ]
    );
    assert_eq!(b.sandbags_mm, [(-2500, 3450, 1500), (2500, 3450, 1500)]);
    assert_eq!(b.sandbag_courses, 3);
    assert_eq!((b.crates_mm, b.drum_mm), ((-3200, -600), (3400, -1500)));
    assert_eq!(b.cupola_mm, (-900, -500, 650, 520));
    assert_eq!(b.hatch_mm, (800, 600, 420));
    assert_eq!(b.vents_mm, [(1100, -900), (200, -1200)]);
    assert_eq!((b.antenna_mm, b.ladder_z_mm), ((1900, -1200, 2200), -900));
    assert_eq!(b.check(), Vec::<String>::new());
    let mut bad = b.clone();
    bad.sandbag_courses = 7;
    bad.stripe_mm = (280, 170, 280);
    bad.ladder_z_mm = 2450;
    assert_eq!(
        bad.check(),
        ["stripe_mm", "sandbag_courses", "ladder_z_mm"]
            .map(|f| format!("veyran_bunker.{f}: out of range"))
    );
}

#[test]
fn the_towers_team_rings_are_these_widths() {
    let c = Config::parse(RON).expect("parses");
    assert_eq!(c.defence_tower.meridian.team_ring_mm, (260, 170));
    assert_eq!(c.defence_tower.veyran.team_ring_mm, (300, 260));
}
