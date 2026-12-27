//! WP11.12l-5: the Meridian power plant, radar and ore silo. Pinned on the real recipes through the same
//! `paint_structure` and `files` the set is written with: the numbers of `power_plant`, `radar`, `ore_silo` and
//! `yard.sheet` in `assets/design/structures_v6.ron` (literals), a bad file refused with the field named, the triangles of
//! every state and level, the team share and panels, one ground extent for all five states, the heavy break only inside
//! the volumes (the yard pieces keep their own wear forms) with its height per level, the scaffolding's standing parts,
//! the anchors the harness passes on, the checker's verdict and the committed files.

use std::sync::OnceLock;

use sf_model_gen::kit::{Lod, Mat, Model, Tri};
use sf_model_gen::v6::kit::arch_config::{ArchConfig, BUILDING_BUDGET};
use sf_model_gen::v6::structures::geom::{bounds, panel_width, team_panels, team_share};
use sf_model_gen::v6::structures::ore_silo::ORE_SILO;
use sf_model_gen::v6::structures::paint::PaintedSet;
use sf_model_gen::v6::structures::power_plant::POWER_PLANT;
use sf_model_gen::v6::structures::radar::RADAR;
use sf_model_gen::v6::structures::yard::{Belt, conveyor};
use sf_model_gen::v6::structures::{
    Built, Config, Ctx, Palette, Structure, files, paint_structure,
};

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

const ALL: [Structure; 3] = [POWER_PLANT, RADAR, ORE_SILO];

fn painted(i: usize) -> &'static (Vec<Model>, PaintedSet) {
    static P: [OnceLock<(Vec<Model>, PaintedSet)>; 3] =
        [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    P[i].get_or_init(|| {
        let f = fixture();
        paint_structure(&f.k, &f.c, &f.pal, &ALL[i])
    })
}

fn world(m: &Model, lod: usize) -> Vec<Tri> {
    m.lods[lod].world_tris()
}

fn built(f: &Fixture, s: &Structure, lod: u8, wear: u8, bare: bool) -> Built {
    (s.build)(&Ctx {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        lod: Lod(lod),
        wear,
        bare,
    })
}

/// The highest point of the triangles lying wholly inside the box `x0..x1`, `z0..z1`.
fn top_in(tris: &[Tri], (x0, x1): (i32, i32), (z0, z1): (i32, i32)) -> Option<i32> {
    tris.iter()
        .filter(|t| {
            t.v.iter()
                .all(|p| p[0] >= x0 && p[0] <= x1 && p[2] >= z0 && p[2] <= z1)
        })
        .flat_map(|t| t.v.iter().map(|p| p[1]))
        .max()
}

#[test]
fn the_shipped_records_and_the_shared_sheet_have_these_numbers() {
    let c = Config::shipped();
    let s = &c.yard.sheet;
    assert_eq!((s.grid, s.sag_mm, s.thick_mm), ((2, 2), (60, 40), 14));
    let rec = |id: &str| {
        let r = c.record(id);
        (r.kind, r.cells, r.team_aim_permille, r.tris)
    };
    assert_eq!(rec("power_plant"), (1, (2, 3), 90, (8000, 2400, 500)));
    assert_eq!(rec("radar"), (5, (2, 2), 90, (8000, 2400, 500)));
    assert_eq!(rec("ore_silo"), (43, (2, 2), 90, (8000, 2400, 500)));
}

#[test]
fn the_shipped_power_plant_has_these_numbers() {
    let p = &Config::shipped().power_plant;
    assert_eq!(
        (
            p.hall_x_mm,
            p.hall_z_mm,
            p.wall_mm,
            p.eave_mm,
            p.rise_mm,
            p.overhang_mm,
            p.roof_level_mm
        ),
        ((-500, 3700), (-1000, 4600), 300, 3400, 1300, 300, 3400)
    );
    assert_eq!(
        (
            p.door_mm,
            p.door_open_permille,
            p.door_skew_mm,
            p.windows_z_mm.as_slice(),
            p.window_mm,
            p.sill_mm
        ),
        (
            (2200, 2600),
            250,
            300,
            &[-1600, 1600][..],
            (900, 1100),
            1000
        )
    );
    assert_eq!(
        (p.tanks_mm.as_slice(), p.tank_mm, p.holed_1.as_slice()),
        (
            &[(-2500, -4300), (1000, -4300)][..],
            (1250, 4800, 500),
            &[1][..]
        )
    );
    assert_eq!(
        (
            p.stacks_mm.as_slice(),
            p.stack_mm,
            p.stack_loss_mm,
            p.stack_break_mm,
            p.stack_fall
        ),
        (
            &[(3300, -2000), (3300, -3000)][..],
            (300, 8000),
            2600,
            3800,
            32
        )
    );
    assert_eq!(
        (
            p.pylon_mm,
            p.arms_mm,
            p.bend_permille,
            p.bend_tilt,
            p.bend_turn
        ),
        ((-2700, -1800, 9000), (800, 1200, 120), 500, 20, 32)
    );
    assert_eq!(
        (
            p.transformers_mm.as_slice(),
            p.transformer_mm,
            p.fins,
            p.fin_mm,
            p.insulator_mm,
            p.drum_mm
        ),
        (
            &[(-2500, 1300), (-2500, 4200)][..],
            (1400, 1600, 1000),
            5,
            (150, 40),
            (70, 600, 3),
            (220, 1000)
        )
    );
    assert_eq!(
        (p.barriers_mm.as_slice(), p.barrier_h_mm),
        (
            &[
                (-3900, -500, -3600, 5800),
                (-3600, 5500, -1000, 5800),
                (-1300, 2600, -1000, 5500)
            ][..],
            1000
        )
    );
    assert_eq!(
        p.wires_mm,
        [
            ((-2700, 8200, -600), (-2500, 2300, 1300)),
            ((-2700, 8200, -600), (-2500, 2300, 4200)),
            ((-2700, 8200, -3000), (-500, 3200, -1000))
        ]
    );
    assert_eq!(
        p.pipes_mm,
        [
            vec![
                (-1250, 1800, -4300),
                (-600, 1800, -4300),
                (-600, 1800, -1300),
                (0, 1800, -1300),
                (0, 1800, -1000)
            ],
            vec![(1000, 1500, -3050), (1000, 1500, -1000)],
        ]
    );
    assert_eq!(
        (
            p.crates_mm.as_slice(),
            p.barrels_mm.as_slice(),
            p.floods_mm.as_slice(),
            p.flag_mm
        ),
        (
            &[(-300, 5300)][..],
            &[(1800, -5000)][..],
            &[(2500, 5300)][..],
            (-800, 0)
        )
    );
    assert_eq!(
        (
            p.apron_mm,
            p.ruts_mm,
            p.oil_mm,
            p.oil_seed,
            p.joints_mm,
            p.dirt_mm,
            p.dirt_seeds,
            p.lifts_mm
        ),
        (
            ((-3450, 3450), (-5450, 5450), 100),
            (1400, 380, 780),
            (2400, 5300, 500, 820),
            71,
            (3000, 40, 840),
            (450, 380),
            (13, 29, 41),
            (6, 8, 4)
        )
    );
    assert_eq!(
        (
            p.tarps.as_slice(),
            p.tarp_mm,
            p.tarp_lift_mm,
            p.team_band_mm,
            p.tank_band,
            p.stripes_mm,
            p.cloth_mm
        ),
        (
            &[(0, 150, 400), (1600, 600, 850), (2900, 200, 450)][..],
            1100,
            40,
            250,
            (720, 300, 8),
            (180, 650, 900, 400),
            (1100, 1000, 1250)
        )
    );
    assert_eq!(p.band_patches, [(60, 260), (400, 600), (740, 940)]);
    assert_eq!(
        (p.holes_1.as_slice(), p.holes_2.as_slice()),
        (
            &[(0, 800, 2200, 250, 450)][..],
            &[(0, -1300, 1500, 150, 700), (0, 2500, 4300, 400, 900)][..]
        )
    );
}

#[test]
fn the_shipped_radar_has_these_numbers() {
    let r = &Config::shipped().radar;
    assert_eq!(
        (
            r.bunker_x_mm,
            r.bunker_z_mm,
            r.bunker_h_mm,
            r.chamfer_mm,
            r.buttress_mm
        ),
        ((-3600, 900), (-2100, 1800), 2700, 450, (600, 1500))
    );
    assert_eq!(
        (
            r.slits_mm.as_slice(),
            r.slit_y_mm,
            r.hood_mm,
            r.door_mm,
            r.awning_mm,
            r.hatch_mm,
            r.ladder_mm
        ),
        (
            &[(-1500, 900), (1500, 700)][..],
            (1500, 1750),
            (250, 120),
            (300, 1100, 2100),
            (700, 250, 200),
            (-2800, -1300, 800, 400),
            (-400, 420, 350)
        )
    );
    let d = &r.dish;
    assert_eq!(
        (
            r.dish_at_mm,
            r.pedestal_mm,
            (d.radius_mm, d.depth_mm, d.segs, d.arm_mm, d.turn, d.tilt),
            r.radome_mm
        ),
        (
            (-1300, -100),
            (800, 700),
            (1900, 450, 16, 900, 8, 10),
            (300, -1500, 550, 250, 450)
        )
    );
    let m = &r.mast;
    assert_eq!(
        (
            r.mast_at_mm,
            (
                m.height_mm,
                m.base_mm,
                m.top_mm,
                m.bays,
                m.leg_mm,
                m.bar_mm,
                m.whips_mm,
                m.whip_mm
            )
        ),
        (
            (2300, -3100),
            (8000, 1200, 400, 5, 55, 24, (1500, 1000, 700), 16)
        )
    );
    assert_eq!(
        (
            r.fold_permille,
            r.fold_tilt,
            r.fold_turn,
            r.fallen_dish_mm,
            r.fallen_tilt,
            r.fallen_turn
        ),
        (500, 26, 0, (-1300, 2500), 12, 16)
    );
    assert_eq!(
        (
            r.hut_x_mm,
            r.hut_z_mm,
            r.hut_wall_mm,
            r.hut_rise_mm,
            r.hut_overhang_mm,
            r.hut_door_mm
        ),
        ((1700, 3400), (-1300, 2300), 1800, 900, 200, (900, 1700))
    );
    assert_eq!(
        (r.pipes_at_mm.as_slice(), r.pipe_mm, r.radiator_mm),
        (
            &[(2400, 600), (3000, 600)][..],
            (110, 1100),
            (0, 1600, 1300, 6)
        )
    );
    assert_eq!(
        r.cable_mm,
        [
            (1700, 200, 2200),
            (1300, 200, 2200),
            (1300, 200, 1500),
            (900, 200, 1500)
        ]
    );
    assert_eq!(
        (r.sandbags_mm.as_slice(), r.sandbag_courses),
        (&[(-3500, 2400, 1400, 1), (1400, 3500, 1400, 0)][..], 3)
    );
    assert_eq!(
        (
            r.crates_mm.as_slice(),
            r.barrels_mm.as_slice(),
            r.floods_mm.as_slice(),
            r.flag_mm,
            r.roof_level_mm
        ),
        (
            &[(2500, 3300)][..],
            &[(2000, 2900)][..],
            &[(-3300, -3300)][..],
            (-3000, 1300),
            2700
        )
    );
    assert_eq!(
        (
            r.apron_mm,
            r.ruts_mm,
            r.mud_mm,
            r.mud_seed,
            r.joints_mm,
            r.dirt_mm,
            r.dirt_seeds,
            r.lifts_mm
        ),
        (
            ((-3450, 3450), (-3450, 3450), 80),
            (1300, 360, 780),
            (2600, 3500, 700, 760),
            53,
            (2600, 40, 840),
            (450, 380),
            (19, 37, 59),
            (6, 8, 4)
        )
    );
    assert_eq!(
        (
            r.roof_tarps_mm.as_slice(),
            r.hut_tarps.as_slice(),
            r.tarp_mm,
            r.tarp_lift_mm,
            r.team_band_mm
        ),
        (
            &[
                (-3100, 600, -2200, 1300),
                (-300, -1600, 400, -700),
                (-400, 700, 400, 1300)
            ][..],
            &[(-800, 200, 450), (1000, 550, 800)][..],
            1000,
            40,
            250
        )
    );
    assert_eq!(
        (
            r.band_patches.as_slice(),
            r.stripes_mm.as_slice(),
            r.stripe_h_mm
        ),
        (
            &[(20, 230), (270, 480), (520, 730), (770, 980)][..],
            &[(-3500, -2600), (-300, 700)][..],
            200
        )
    );
    assert_eq!(
        (r.holes_1.as_slice(), r.holes_2.as_slice()),
        (
            &[(0, 0, 1200, 300, 550)][..],
            &[(0, -1300, 1500, 100, 700), (0, 1800, 2900, 300, 900)][..]
        )
    );
}

#[test]
fn the_shipped_ore_silo_has_these_numbers() {
    let o = &Config::shipped().ore_silo;
    assert_eq!(
        (
            o.silos_mm.as_slice(),
            o.silo_mm,
            o.ladder_silo,
            o.walkway_mm
        ),
        (
            &[(-1800, -1800), (1600, -300)][..],
            (1450, 5200, 1000, 750),
            1,
            (900, 1000)
        )
    );
    assert_eq!(
        o.top_pipe_mm,
        [
            (-1800, 6950, -1800),
            (-1800, 7500, -1800),
            (1600, 7500, -1800),
            (1600, 7500, -300),
            (1600, 6950, -300)
        ]
    );
    assert_eq!(
        (
            o.shed_x_mm,
            o.shed_z_mm,
            o.shed_h_mm,
            o.wall_mm,
            o.roof_mm,
            o.opening_mm,
            o.roof_level_mm,
            o.chute_mm
        ),
        (
            (-3500, -800),
            (700, 3300),
            2600,
            250,
            200,
            (1600, 2000),
            2600,
            ((-1400, 800, 3900), (-1400, 2700, 2600))
        )
    );
    assert_eq!(
        (
            o.pipes_mm.as_slice(),
            o.tank_mm,
            o.crates_mm.as_slice(),
            o.barrels_mm.as_slice(),
            o.floods_mm.as_slice(),
            o.flag_mm
        ),
        (
            &[vec![
                (-350, 600, -1500),
                (600, 600, -1500),
                (600, 600, -1000)
            ]][..],
            (2300, 2900, 0),
            &[(2300, -2500)][..],
            &[(-200, 1600)][..],
            &[(3000, 1800)][..],
            (300, -3400)
        )
    );
    assert_eq!(
        (
            o.apron_mm,
            o.ruts_mm,
            o.dust_tone,
            o.dust_seed,
            o.joints_mm,
            o.dirt_mm,
            o.dirt_seeds,
            o.lifts_mm
        ),
        (
            ((-3450, 3450), (-3450, 3450), 100),
            (1400, 380, 780),
            900,
            83,
            (2600, 40, 840),
            (450, 380),
            (17, 31, 43),
            (6, 8, 4)
        )
    );
    assert_eq!(
        o.dust_mm,
        [(-2150, 3000, 800), (900, 900, 1000), (-1000, -400, 700)]
    );
    assert_eq!(
        (
            o.roof_tarps_mm.as_slice(),
            o.tarp_lift_mm,
            o.cone_band_mm,
            o.cone_band_segs,
            o.cloth_mm
        ),
        (
            &[(-3300, 900, -2300, 1900), (-1900, 2100, -1000, 3100)][..],
            40,
            450,
            16,
            (1100, 1000, 1250)
        )
    );
    assert_eq!(
        (
            o.silo_holes.as_slice(),
            o.torn_silo,
            o.torn_permille,
            o.spill_mm,
            o.bend_permille
        ),
        (
            &[(0, 20, 3200, 800, 1200), (1, 40, 1800, 600, 700)][..],
            1,
            550,
            (700, 350, 71),
            450
        )
    );
}

#[test]
fn a_bad_number_is_refused_with_the_field_named() {
    for (from, to, field) in [
        (
            "bend_permille: 500",
            "bend_permille: 950",
            "power_plant.bend_permille",
        ),
        ("holed_1: [1]", "holed_1: [2]", "power_plant.holed_1[0]"),
        (
            "tarps: [(0, 150, 400)",
            "tarps: [(0, 150, 900)",
            "power_plant.tarps[0] arc",
        ),
        (
            "flag_mm: (-800, 0)",
            "flag_mm: (-800, 6500)",
            "power_plant.a placed piece",
        ),
        ("chamfer_mm: 450", "chamfer_mm: 50", "radar.chamfer_mm"),
        (
            "roof_tarps_mm: [(-3100, 600, -2200, 1300)",
            "roof_tarps_mm: [(-3900, 700, -2200, 1400)",
            "radar.roof_tarps_mm[0] leaves the roof",
        ),
        (
            "mast_at_mm: (2300, -3100)",
            "mast_at_mm: (2300, -4100)",
            "radar.a placed piece",
        ),
        ("torn_silo: 1", "torn_silo: 2", "ore_silo.torn_silo"),
        (
            "silos_mm: [(-1800, -1800), (1600, -300)]",
            "silos_mm: [(-2800, -1800), (1600, -300)]",
            "ore_silo.silos_mm",
        ),
        (
            "cone_band_mm: 450,\n        cone_band_segs: 16,\n        cloth_mm: (1100, 1000, 1250)",
            "cone_band_mm: 1450,\n        cone_band_segs: 16,\n        cloth_mm: (1100, 1000, 1250)",
            "ore_silo.cone_band_mm",
        ),
    ] {
        let ron = RON.replace("\r\n", "\n");
        assert!(ron.contains(from), "{from}");
        let e = Config::parse(&ron.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains(field), "{field}: {e}");
    }
}

/// Triangles per state and level (measured 18-12-2026): every one under the record's aim and the kit's budget.
#[test]
fn the_triangles_fit_the_aims_and_the_budget() {
    let f = fixture();
    let mut all = Vec::new();
    for (i, s) in ALL.iter().enumerate() {
        let aim = f.c.record(s.record).tris;
        let (models, _) = painted(i);
        let counts: Vec<[usize; 3]> = models
            .iter()
            .map(|m| {
                let t = m.triangles();
                [t[0], t[1], t[2]]
            })
            .collect();
        for (l, a) in [aim.0, aim.1, aim.2].into_iter().enumerate() {
            // WP11.14l-4: the aim is the finished model's; every state fits the budget (the damaged states pass the aim).
            for (k, (m, c)) in models.iter().zip(&counts).enumerate() {
                assert!(
                    (k != 0 || c[l] <= a) && c[l] <= BUILDING_BUDGET[l],
                    "{} LOD{l}: {}",
                    m.stem,
                    c[l]
                );
            }
        }
        all.push(counts);
    }
    assert_eq!(all, TRIS);
}

// WP11.12l-6 re-pin, measured: the power plant -4 a level (three vault band patches, not five), heavy -408 at level
// 0 (no vault, tank 0 torn, fallen boards on two heaps a shell); the radar's heavy state -70 (no flag on the roof, the
// torn cloth on the apron, fewer boards); the ore silo +2 (the corrugated lean-to and the gable fills for the slab).
const TRIS: [[[usize; 3]; 5]; 3] = [
    [
        [4377, 1682, 456],
        [418, 202, 82],
        [2441, 1284, 477],
        [4970, 1696, 430],
        [5456, 2137, 480],
    ],
    [
        [3154, 899, 393],
        [346, 202, 82],
        [1253, 669, 386],
        [3581, 916, 381],
        [4679, 1496, 392],
    ],
    [
        [2860, 798, 268],
        [334, 250, 82],
        [1292, 664, 304],
        [3651, 934, 268],
        [3988, 1177, 352],
    ],
];

/// The team: every finished model in the band (50, 150) at every level, every state at most the top and at least the
/// floor, no panel over the cap; the shares pinned.
#[test]
fn the_team_share_and_panels_follow_the_rules() {
    let f = fixture();
    let team = f.pal.team();
    let (lo, hi) = f.c.team.band_permille;
    assert_eq!((lo, hi), (50, 150));
    let mut all = Vec::new();
    for i in 0..3 {
        let (models, _) = painted(i);
        let mut shares = Vec::new();
        for (si, m) in models.iter().enumerate() {
            let low = if si == 0 { lo } else { f.c.team.floor_permille };
            let mut row = [0; 3];
            for (lod, r) in row.iter_mut().enumerate() {
                let tris = world(m, lod);
                let s = team_share(&tris, team, 200);
                assert!((low..=hi).contains(&s), "{} LOD{lod}: {s}", m.stem);
                for p in team_panels(&tris, team) {
                    assert!(
                        panel_width(p) <= f.c.team.panel_cap_mm,
                        "{} LOD{lod}: {p:?}",
                        m.stem
                    );
                }
                *r = s;
            }
            shares.push(row);
        }
        all.push(shares);
    }
    assert_eq!(all, SHARES);
}

// WP11.12l-6 re-pin, measured: the power plant -4 finished (three vault band patches, not five) and its heavy state
// 23 -> 16 at level 0 (the fallen boards); the radar's heavy state 22/18/13 -> 11/16/22 (the flag cloth now lies flat on
// the apron, the boards on two heaps a shell); the ore silo -1 to -3 (its roof tarps follow the sloped roof, less
// top-down area).
// WP11.14l-4 re-pin, measured: the damaged and heavily damaged states of the three structures in the new break (more
// triangles; the power plant's and the radar's damaged shares fall to 14-41 and 18-57).
const SHARES: [[[i32; 3]; 5]; 3] = [
    [
        [64, 68, 56],
        [6, 6, 6],
        [28, 34, 45],
        [14, 15, 41],
        [21, 8, 8],
    ],
    [
        [65, 71, 77],
        [9, 9, 9],
        [40, 27, 33],
        [18, 20, 57],
        [7, 9, 9],
    ],
    [
        [103, 114, 118],
        [9, 9, 9],
        [22, 38, 47],
        [105, 94, 118],
        [35, 38, 39],
    ],
];

/// Every state at every level has the footprint as its ground extent.
#[test]
fn every_state_has_the_footprint_as_its_ground_extent() {
    for (i, half) in [(4000, 6000), (4000, 4000), (4000, 4000)]
        .into_iter()
        .enumerate()
    {
        let (models, _) = painted(i);
        for m in models {
            for lod in 0..3 {
                let (lo, hi) = bounds(&world(m, lod));
                assert_eq!(
                    ([lo[0], lo[2]], [hi[0], hi[2]]),
                    ([-half.0, -half.1], [half.0, half.1]),
                    "{} LOD{lod}",
                    m.stem
                );
                assert!(lo[1] >= -200, "{} LOD{lod}", m.stem);
            }
        }
    }
}

/// The top-down area (mm^2) of the triangles lying wholly over `y` and wholly inside the box `x0..x1`, `z0..z1`: what
/// is left of a roof.
fn area_above(tris: &[Tri], (x0, x1): (i32, i32), (z0, z1): (i32, i32), y: i32) -> i64 {
    tris.iter()
        .filter(|t| {
            t.v.iter()
                .all(|p| p[1] >= y && p[0] >= x0 && p[0] <= x1 && p[2] >= z0 && p[2] <= z1)
        })
        .map(|t| {
            let (a, b, c) = (t.v[0], t.v[1], t.v[2]);
            let (ux, uz) = (i64::from(b[0] - a[0]), i64::from(b[2] - a[2]));
            let (vx, vz) = (i64::from(c[0] - a[0]), i64::from(c[2] - a[2]));
            (ux * vz - uz * vx).abs()
        })
        .sum()
}

/// A box seen from above: (x0, x1), (z0, z1) in mm.
type Plan = ((i32, i32), (i32, i32));

/// The highest point over the volume boxes (shrunk by `inset`) per state file at level 0.
fn top_over(tris: &[Tri], vols: &[Plan], inset: i32) -> i32 {
    vols.iter()
        .filter_map(|&((x0, x1), (z0, z1))| {
            top_in(tris, (x0 + inset, x1 - inset), (z0 + inset, z1 - inset))
        })
        .max()
        .unwrap()
}

/// The power plant's heavy break: the hall is lower than finished (the vault's crown is gone), the yard keeps its
/// pieces in their own wear forms: a tank stands to its dome, the stack is broken under its finished height, the pylon's
/// top no longer stands over its foot.
#[test]
fn the_power_plant_breaks_the_hall_and_wears_the_yard() {
    let f = fixture();
    let p = &f.c.power_plant;
    let (models, _) = painted(0);
    let (fin, heavy) = (world(&models[0], 0), world(&models[4], 0));
    // The vault over the eave: none of it is left (WP11.12l-6: wear 2 caves it in; before, `holes_2` took its sheets
    // over the kept cell and its end trim stood alone there, a thin arc over the gable). What is measured over the
    // eave in the grown box is the stacks' and pipes' (4.5 %).
    let (vf, vh) = (
        area_above(
            &fin,
            (p.hall_x_mm.0 - 400, p.hall_x_mm.1 + 400),
            (p.hall_z_mm.0 - 400, p.hall_z_mm.1 + 400),
            p.eave_mm,
        ),
        area_above(
            &heavy,
            (p.hall_x_mm.0 - 400, p.hall_x_mm.1 + 400),
            (p.hall_z_mm.0 - 400, p.hall_z_mm.1 + 400),
            p.eave_mm,
        ),
    );
    assert!(
        vf > 0 && vh * 10 < vf,
        "the vault is not broken: {vh} of {vf}"
    );
    let (tr, th, tl) = p.tank_mm;
    let (tx, tz) = p.tanks_mm[0];
    // WP11.12l-6: wear 2 tears tank 0 open (`torn_tank`): standing in the finished file to over its cylinder, under
    // its cylinder's top in the heavy one (the old `>= tl + th` held for the whole tank too).
    assert_eq!(p.torn_tank.0, 0);
    let box_ = ((tx - tr, tx + tr), (tz - tr, tz + tr));
    let whole_top = top_in(&fin, box_.0, box_.1).unwrap();
    let tank_top = top_in(&heavy, box_.0, box_.1).unwrap();
    assert!(whole_top >= tl + th, "{whole_top}");
    assert!(tank_top < tl + th && tank_top > tl, "{tank_top}");
    let (sx, sz) = p.stacks_mm[0];
    let r = p.stack_mm.0 * 2;
    let s_fin = top_in(&fin, (sx - r, sx + r), (sz - r, sz + r)).unwrap();
    let s_heavy = top_in(&heavy, (sx - r, sx + r), (sz - r, sz + r)).unwrap();
    assert!(
        s_fin >= p.stack_mm.1 && s_heavy < p.stack_break_mm + 600,
        "{s_fin} {s_heavy}"
    );
    let (px, pz, ph) = p.pylon_mm;
    let over = |t: &[Tri]| top_in(t, (px - 300, px + 300), (pz - 300, pz + 300)).unwrap_or(0);
    assert!(
        over(&fin) >= ph - 100 && over(&heavy) < ph * p.bend_permille / 1000 + 600,
        "{} {}",
        over(&fin),
        over(&heavy)
    );
}

/// The radar's heavy break: the bunker and the hut are lower than finished, the dish is off its pedestal and lies in the
/// front yard (inside the footprint, touching the ground), the mast's top no longer stands over its foot.
#[test]
fn the_radar_breaks_the_bunker_and_throws_the_dish() {
    let f = fixture();
    let r = &f.c.radar;
    let (models, _) = painted(1);
    let (fin, heavy) = (world(&models[0], 0), world(&models[4], 0));
    // The dish stands on its pedestal far over the roof finished; broken, the pedestal is bare.
    let (dx, dz) = r.dish_at_mm;
    let over_pedestal =
        |t: &[Tri]| top_in(t, (dx - 400, dx + 400), (dz - 400, dz + 400)).unwrap_or(0);
    let pedestal = r.bunker_h_mm + r.pedestal_mm.1;
    let canvas = f.k.mat("arch_canvas");
    let high_dish = |t: &[Tri]| {
        t.iter()
            .filter(|t| t.mat == canvas && t.v.iter().all(|p| p[1] > pedestal))
            .count()
    };
    assert!(
        high_dish(&fin) > 10 && high_dish(&heavy) == 0,
        "{} {}",
        high_dish(&fin),
        high_dish(&heavy)
    );
    assert!(
        over_pedestal(&heavy) <= pedestal,
        "{}",
        over_pedestal(&heavy)
    );
    // The bunker roof and the hut vault: less than half of each is left.
    for (x, z, y) in [
        (r.bunker_x_mm, r.bunker_z_mm, r.bunker_h_mm - r.chamfer_mm),
        (r.hut_x_mm, r.hut_z_mm, r.hut_wall_mm),
    ] {
        let grow = |(a, b): (i32, i32)| (a - 300, b + 300);
        let (af, ah) = (
            area_above(&fin, grow(x), grow(z), y),
            area_above(&heavy, grow(x), grow(z), y),
        );
        assert!(af > 0 && ah * 2 < af, "{x:?}: {ah} of {af}");
    }
    // The dish in the yard: white canvas triangles in front of the bunker, the lowest on the ground.
    let yard: Vec<&Tri> = heavy
        .iter()
        .filter(|t| t.mat == canvas && t.v.iter().all(|p| p[2] > r.bunker_z_mm.1))
        .collect();
    assert!(yard.len() > 10, "{}", yard.len());
    let low = yard.iter().flat_map(|t| t.v.map(|p| p[1])).min().unwrap();
    let high = yard.iter().flat_map(|t| t.v.map(|p| p[1])).max().unwrap();
    assert!(
        low <= r.apron_mm.2 + 200 && high < 2 * r.dish.radius_mm + 200,
        "{low} {high}"
    );
    // Wholly past the bunker's break reach (700): nothing of it is cut.
    let near = yard.iter().flat_map(|t| t.v.map(|p| p[2])).min().unwrap();
    assert!(near >= r.bunker_z_mm.1 + 700, "{near}");
    assert!(
        !fin.iter()
            .any(|t| t.mat == canvas && t.v.iter().all(|p| p[2] > r.bunker_z_mm.1))
    );
    let (mx, mz) = r.mast_at_mm;
    let over = |t: &[Tri]| top_in(t, (mx - 300, mx + 300), (mz - 300, mz + 300)).unwrap_or(0);
    let at = r.mast.height_mm * r.fold_permille / 1000;
    assert!(
        // WP11.12l-6: and the stump stands (the old check held for no mast at all).
        over(&fin) >= r.mast.height_mm && over(&heavy) < at + 300 && over(&heavy) >= at - 300,
        "{} {}",
        over(&fin),
        over(&heavy)
    );
}

/// The ore silo's heavy break: the shed is lower than finished; the kept silo keeps its cone, the torn one stands to its
/// share plus the teeth. The chute's fall is held on the piece in `the_ore_silo_chute_falls_at_its_high_end`.
#[test]
fn the_ore_silo_breaks_the_shed_and_tears_one_silo() {
    let f = fixture();
    let o = &f.c.ore_silo;
    let (models, _) = painted(2);
    let (fin, heavy) = (world(&models[0], 0), world(&models[4], 0));
    let grow = |(a, b): (i32, i32)| (a - 300, b + 300);
    let (af, ah) = (
        area_above(&fin, grow(o.shed_x_mm), grow(o.shed_z_mm), o.shed_h_mm),
        area_above(&heavy, grow(o.shed_x_mm), grow(o.shed_z_mm), o.shed_h_mm),
    );
    assert!(
        af > 0 && ah * 2 < af,
        "the shed roof is not broken: {ah} of {af}"
    );
    let (r, h, legs, cone) = o.silo_mm;
    let bx = |i: usize| {
        let (x, z) = o.silos_mm[i];
        ((x - r - 200, x + r + 200), (z - r - 200, z + r + 200))
    };
    let kept = 1 - o.torn_silo;
    let (x, z) = bx(kept);
    assert!(top_in(&heavy, x, z).unwrap() >= legs + h + cone);
    let (x, z) = bx(o.torn_silo);
    let torn = top_in(&heavy, x, z).unwrap();
    let share = legs + h * o.torn_permille / 1000;
    assert!(
        torn >= share && torn <= share + f.c.yard.silo.tooth_mm,
        "{torn}"
    );
    assert!(top_in(&fin, x, z).unwrap() >= legs + h + cone);
}

/// WP11.12l-6 (fix round): the ore silo's chute (`chute_mm`, low end `a`, high end `b`) reaches its high end whole and
/// is down there when it has fallen. Held on the piece the silo builds (`yard::conveyor` with the silo's own numbers),
/// not on the world model: at `b` the shed roof (`roof_level_mm`) stands as high as the chute, so a world probe there
/// sees the roof.
#[test]
fn the_ore_silo_chute_falls_at_its_high_end() {
    let f = fixture();
    let o = &f.c.ore_silo;
    let cv = &f.c.yard.conveyor;
    let ((ax, ay, az), (bx, by, bz)) = o.chute_mm;
    let (a, b) = ([ax, ay, az], [bx, by, bz]);
    let near = |form: Belt, r: i32| -> Option<i32> {
        conveyor(cv, Lod(0), a, b, form, (Mat(0), Mat(1)))
            .tris
            .iter()
            .flat_map(|t| t.v)
            .filter(|p| (p[0] - bx).abs() <= r && (p[2] - bz).abs() <= r)
            .map(|p| p[1])
            .max()
    };
    let whole = near(Belt::Whole, 400).expect("the whole chute has no vertex near its high end");
    let fallen = near(Belt::Fallen(o.bend_permille), 600).unwrap_or(0);
    let top = conveyor(
        cv,
        Lod(0),
        a,
        b,
        Belt::Fallen(o.bend_permille),
        (Mat(0), Mat(1)),
    )
    .tris
    .iter()
    .flat_map(|t| t.v)
    .map(|p| p[1])
    .max()
    .unwrap();
    eprintln!("chute: whole {whole} near b, fallen {fallen} near b, fallen top {top}");
    assert!(whole >= by - cv.depth_mm - 100, "{whole}");
    assert!(
        top <= ay + (by - ay) * o.bend_permille / 1000 + cv.depth_mm + cv.chord_mm,
        "{top}"
    );
    assert!(
        fallen <= cv.depth_mm + cv.chord_mm + cv.sag_mm,
        "the fallen chute stands {fallen} near its high end"
    );
}

/// The heavily damaged files per level: the highest point over the volumes at levels 0, 1 and 2 (level 2 breaks level
/// at the mean of the cells).
#[test]
fn the_heavy_files_per_level() {
    let f = fixture();
    let p = &f.c.power_plant;
    let r = &f.c.radar;
    let o = &f.c.ore_silo;
    let vols: [Vec<Plan>; 3] = [
        vec![(p.hall_x_mm, p.hall_z_mm)],
        vec![(r.bunker_x_mm, r.bunker_z_mm), (r.hut_x_mm, r.hut_z_mm)],
        vec![(o.shed_x_mm, o.shed_z_mm)],
    ];
    let mut all = Vec::new();
    for (i, v) in vols.iter().enumerate() {
        let (models, _) = painted(i);
        let row: Vec<i32> = (0..3)
            .map(|l| top_over(&world(&models[4], l), v, 400))
            .collect();
        all.push(row);
    }
    assert_eq!(all, HEAVY);
}

// WP11.12l-6 re-pin, measured: the power plant 4648 -> 1920 (no vault: the old top was its kept arc), the radar 7260 ->
// 3100 (no flag on the kept bunker cell: the cause of the old `lod-size` warning), the ore silo 2600 -> 1090 / 983 (by reading, not measured apart: the
// shed's flat slab, kept whole over its first cell, was the old top; the lean-to roof is one sheet across the cells and
// is cut with them).
// WP11.14l-4: re-measured in the new break (hall, bunker and shed cut in slanted cells, rafters standing over them).
const HEAVY: [[i32; 3]; 3] = [[3067, 1714, 1066], [3100, 3100, 1428], [3196, 3196, 875]];

/// The scaffolding keeps what stands while the walls go up (`Built::standing`): the plant's tank staves and vault frames,
/// the radar's hut frames and mast stump, the ore silo's staves (asserted over the harness's cut for the
/// plant's tank only; the silo's staves at their height, the radar's stump at least at its fold). The finished builds have none.
#[test]
fn the_scaffolding_shows_the_standing_parts() {
    let f = fixture();
    for s in &ALL {
        assert!(
            !built(&f, s, 0, 0, true).standing.is_empty(),
            "{}",
            s.record
        );
        assert!(
            built(&f, s, 0, 0, false).standing.is_empty(),
            "{}",
            s.record
        );
    }
    let p = &f.c.power_plant;
    let (models, _) = painted(0);
    let sc = world(&models[2], 0);
    let (tr, th, tl) = p.tank_mm;
    let (tx, tz) = p.tanks_mm[0];
    let top = top_in(
        &sc,
        (tx - tr - 100, tx + tr + 100),
        (tz - tr - 100, tz + tr + 100),
    )
    .unwrap();
    assert_eq!(top, tl + th * f.c.yard.silo.staves_permille / 1000);
    assert!(top > p.roof_level_mm * f.c.states.scaffold_cut_permille / 1000 + 500);
    let o = &f.c.ore_silo;
    let (models, _) = painted(2);
    let sc = world(&models[2], 0);
    let (r, h, legs, _) = o.silo_mm;
    let (x, z) = o.silos_mm[0];
    let top = top_in(&sc, (x - r - 100, x + r + 100), (z - r - 100, z + r + 100)).unwrap();
    assert_eq!(top, legs + h * f.c.yard.silo.staves_permille / 1000);
    let rd = &f.c.radar;
    let (models, _) = painted(1);
    let sc = world(&models[2], 0);
    let (mx, mz) = rd.mast_at_mm;
    let stump = top_in(&sc, (mx - 700, mx + 700), (mz - 700, mz + 700)).unwrap();
    assert!(
        stump >= rd.mast.height_mm * rd.fold_permille / 1000,
        "{stump}"
    );
}

/// The anchors each state passes on: smoke and steam whole, fire where broken, lights only while not heavily damaged.
#[test]
fn the_anchors_are_these() {
    let mut all = Vec::new();
    for i in 0..3 {
        let (models, _) = painted(i);
        for m in models {
            let mut names: Vec<String> = m.lods[0]
                .children
                .iter()
                .flat_map(|n| n.children.iter().map(|c| c.name.clone()))
                .collect();
            names.sort();
            all.push(format!("{}: {}", m.stem, names.join(" ")));
        }
    }
    assert_eq!(all, ANCHORS.map(String::from));
}

// WP11.12l-6: chimneys are `fx_chimney_*` (the game's damage smoke takes the first `fx_smoke*` anchor, so a chimney
// was the damage smoke); every damaged and heavily damaged state has its own `fx_smoke*` (the harness adds
// `fx_smoke_scar` at the first scar when the recipe gives none) and every heavy one an `fx_fire*` (`fx_fire_break`).
const ANCHORS: [&str; 15] = [
    "meridian_power_plant: fx_chimney_0 fx_chimney_1 fx_steam_0 fx_steam_1 light_door light_flood_0",
    "meridian_power_plant_foundation: fx_chimney_0 fx_chimney_1 fx_steam_0 fx_steam_1",
    "meridian_power_plant_scaffolding: fx_chimney_0 fx_chimney_1",
    "meridian_power_plant_damaged: fx_chimney_0 fx_chimney_1 fx_fire_tank_1 fx_smoke_scar fx_steam_0 light_door light_flood_0",
    "meridian_power_plant_heavily_damaged: fx_chimney_0 fx_chimney_1 fx_fire_tank_0 fx_fire_tank_1 fx_smoke_scar",
    "meridian_radar: fx_chimney_0 fx_chimney_1 light_door light_flood_0 light_mast",
    "meridian_radar_foundation: fx_chimney_0 fx_chimney_1",
    "meridian_radar_scaffolding: ",
    "meridian_radar_damaged: fx_chimney_0 fx_chimney_1 fx_smoke_scar light_door light_flood_0 light_mast",
    "meridian_radar_heavily_damaged: fx_fire_dish fx_smoke_scar",
    "meridian_ore_silo: fx_dust_chute light_flood_0 light_shed",
    "meridian_ore_silo_foundation: fx_dust_chute",
    "meridian_ore_silo_scaffolding: ",
    "meridian_ore_silo_damaged: fx_dust_chute fx_smoke_scar light_flood_0 light_shed",
    "meridian_ore_silo_heavily_damaged: fx_dust_chute fx_fire_break fx_smoke_silo_1",
];

/// The rubble of the broken volumes is in their walls' materials.
#[test]
fn the_rubble_is_in_the_walls_materials() {
    let f = fixture();
    let m = |n: &str| f.k.mat(n);
    let c = |n: &str| f.pal.mat(n);
    assert_eq!(
        built(&f, &POWER_PLANT, 0, 2, false).rubble,
        [m("arch_brick"), m("arch_corrugated"), m("arch_stone")]
    );
    assert_eq!(
        built(&f, &RADAR, 0, 2, false).rubble,
        [c("st_concrete"), m("arch_plaster"), m("arch_corrugated")]
    );
    assert_eq!(
        built(&f, &ORE_SILO, 0, 2, false).rubble,
        [m("arch_plaster"), c("st_concrete"), m("arch_steel")]
    );
    let tile = m("arch_roof_tile_dark");
    for i in 0..3 {
        assert!(!world(&painted(i).0[4], 0).iter().any(|t| t.mat == tile));
    }
}

/// The engine loads the fifteen files and the checker passes them; the warnings are these.
#[test]
fn the_engine_loads_the_files_and_the_checker_lists_its_warnings() {
    use sf_asset_check::{Checker, Severity, Status};
    use sf_render::glb::{AxisConvention, load_glb_in};
    let checker = Checker::embedded();
    let mut rules = Vec::new();
    let dir = std::env::temp_dir().join(format!("sf_l5_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..3 {
        let (_, p) = painted(i);
        std::fs::write(dir.join(&p.png_name), &p.png).unwrap();
        for (name, glb) in &p.glbs {
            let m = load_glb_in(glb, &AxisConvention::ENGINE, Some(&dir))
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(m.levels.len(), 3, "{name}");
            let r = checker.check_bytes_in(name, glb, Some(&dir));
            let fails: Vec<String> = r
                .findings
                .iter()
                .filter(|x| x.severity != Severity::Warn)
                .map(|x| format!("{} {}", x.rule, x.message))
                .collect();
            assert_ne!(r.status(), Status::Fail, "{name}: {fails:?}");
            for x in &r.findings {
                assert_eq!(x.severity, Severity::Warn, "{name}: {x:?}");
                rules.push(format!("{} {}", name.trim_end_matches(".glb"), x.rule));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(rules, WARNINGS.map(String::from).to_vec());
}

// WP11.12l-6: the worn paint's chips and soft edges (alpha 128 and up) are not team texels to the checker, so the
// finished power plant and radar and the radar's damaged state fall under its 5 % top-down share on one more level;
// the radar's heavy `lod-size` is gone (no flag on the kept roof cell).
// WP11.14l-4: the new damaged states add a `ground` finding on the radar's heavy file and the checker lists them as measured.
const WARNINGS: [&str; 59] = [
    "meridian_power_plant team-mask-top",
    "meridian_power_plant team-mask",
    "meridian_power_plant_foundation team-mask-top",
    "meridian_power_plant_foundation team-mask-top",
    "meridian_power_plant_foundation team-mask-top",
    "meridian_power_plant_foundation team-mask",
    "meridian_power_plant_scaffolding team-mask-top",
    "meridian_power_plant_scaffolding team-mask-top",
    "meridian_power_plant_scaffolding team-mask-top",
    "meridian_power_plant_scaffolding team-mask",
    "meridian_power_plant_damaged team-mask-top",
    "meridian_power_plant_damaged team-mask-top",
    "meridian_power_plant_damaged team-mask-top",
    "meridian_power_plant_damaged team-mask",
    "meridian_power_plant_heavily_damaged team-mask-top",
    "meridian_power_plant_heavily_damaged team-mask-top",
    "meridian_power_plant_heavily_damaged team-mask-top",
    "meridian_power_plant_heavily_damaged team-mask",
    "meridian_radar team-mask-top",
    "meridian_radar team-mask",
    "meridian_radar_foundation team-mask-top",
    "meridian_radar_foundation team-mask-top",
    "meridian_radar_foundation team-mask-top",
    "meridian_radar_foundation team-mask",
    "meridian_radar_scaffolding team-mask-top",
    "meridian_radar_scaffolding team-mask-top",
    "meridian_radar_scaffolding team-mask-top",
    "meridian_radar_scaffolding team-mask",
    "meridian_radar_damaged team-mask-top",
    "meridian_radar_damaged team-mask-top",
    "meridian_radar_damaged team-mask-top",
    "meridian_radar_damaged team-mask",
    "meridian_radar_heavily_damaged team-mask-top",
    "meridian_radar_heavily_damaged team-mask-top",
    "meridian_radar_heavily_damaged team-mask-top",
    "meridian_radar_heavily_damaged team-mask",
    "meridian_radar_heavily_damaged ground",
    "meridian_ore_silo team-mask",
    "meridian_ore_silo ground",
    "meridian_ore_silo ground",
    "meridian_ore_silo_foundation team-mask-top",
    "meridian_ore_silo_foundation team-mask-top",
    "meridian_ore_silo_foundation team-mask-top",
    "meridian_ore_silo_foundation team-mask",
    "meridian_ore_silo_scaffolding team-mask-top",
    "meridian_ore_silo_scaffolding team-mask-top",
    "meridian_ore_silo_scaffolding team-mask-top",
    "meridian_ore_silo_scaffolding team-mask",
    "meridian_ore_silo_scaffolding ground",
    "meridian_ore_silo_scaffolding ground",
    "meridian_ore_silo_damaged team-mask",
    "meridian_ore_silo_damaged ground",
    "meridian_ore_silo_damaged ground",
    "meridian_ore_silo_heavily_damaged team-mask-top",
    "meridian_ore_silo_heavily_damaged team-mask-top",
    "meridian_ore_silo_heavily_damaged team-mask-top",
    "meridian_ore_silo_heavily_damaged team-mask",
    "meridian_ore_silo_heavily_damaged ground",
    "meridian_ore_silo_heavily_damaged ground",
];

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The committed files are what a fresh run writes (the last thirty-six of `files()`), pinned by length and hash.
#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    // The ruins are pinned apart (structures_l5.rs).
    let written: Vec<_> = files()
        .into_iter()
        .filter(|(n, _)| !n.contains("_ruin"))
        .collect();
    // WP11.14s1: twelve more for the two shipyards.
    // WP11.14b1: six more for the Veyran bunker.
    // WP11.14t1: eighteen more for the two towers and the decoy.
    // WP11.14t2: twelve more for the two advanced defences.
    assert_eq!(written.len(), 132);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/set_v6");
    for (name, bytes) in &written[24..] {
        let committed = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            &committed == bytes,
            "{name}: the committed file differs from a fresh run"
        );
    }
    let got: Vec<String> = written[24..]
        .iter()
        .map(|(n, b)| format!("{n} {} {:#018x}", b.len(), fnv1a(b)))
        .collect();
    assert_eq!(got, PINS.map(String::from).to_vec());
    for i in 0..3 {
        let (_, p) = painted(i);
        assert!(p.glbs.iter().map(|g| g.1.len()).sum::<usize>() + p.png.len() < 9_500_000);
    }
}

const PINS: [&str; 108] = [
    "meridian_power_plant.glb 981444 0xd5fac7f4829eac35",
    "meridian_power_plant_foundation.glb 109156 0x2dd73ca32e1384b6",
    "meridian_power_plant_scaffolding.glb 633900 0xaee5c081e6c22f42",
    "meridian_power_plant_damaged.glb 1068832 0x6225f159c5fb95c2",
    "meridian_power_plant_heavily_damaged.glb 1215112 0xc3e6e71eeadf5753",
    "meridian_power_plant_basecolor.png 3220874 0x23a48c0e2a29230e",
    "meridian_radar.glb 670904 0x41dea53d33393d9c",
    "meridian_radar_foundation.glb 97992 0xec2567455958ce36",
    "meridian_radar_scaffolding.glb 349396 0x4a17cc5aa672f18f",
    "meridian_radar_damaged.glb 735936 0x59d0f0f360f343ec",
    "meridian_radar_heavily_damaged.glb 988668 0x926419b57f8df000",
    "meridian_radar_basecolor.png 3204406 0xd90a3ca7033b7ef0",
    "meridian_ore_silo.glb 592572 0x00eabb2a28d709e3",
    "meridian_ore_silo_foundation.glb 103268 0x4a3ed8953e818b48",
    "meridian_ore_silo_scaffolding.glb 342196 0xbcc551fffb0b2e1c",
    "meridian_ore_silo_damaged.glb 731852 0x69bbf95f19e496f8",
    "meridian_ore_silo_heavily_damaged.glb 831360 0x53cf1010591b5a4e",
    "meridian_ore_silo_basecolor.png 3142661 0xf32211391c35c5a5",
    "veyran_power_plant.glb 1390960 0x11813e3c4b7ab96c",
    "veyran_power_plant_foundation.glb 108996 0x59862d881bb8a61f",
    "veyran_power_plant_scaffolding.glb 550552 0x435c1925eec66eda",
    "veyran_power_plant_damaged.glb 1436788 0xe3a446b8643f9c92",
    "veyran_power_plant_heavily_damaged.glb 1448196 0xe0fa581a51b2d8d4",
    "veyran_power_plant_basecolor.png 3341954 0x7adc0f6053c13a18",
    "veyran_barracks.glb 1434428 0x8006bcfd213bb577",
    "veyran_barracks_foundation.glb 103416 0x3a2147197ec71a2d",
    "veyran_barracks_scaffolding.glb 329428 0xcbc830ba51002ed5",
    "veyran_barracks_damaged.glb 1460456 0x66242cd95b1fb371",
    "veyran_barracks_heavily_damaged.glb 1454472 0x875a2841a6560ad6",
    "veyran_barracks_basecolor.png 3427965 0x9f8e25a8ae7e27c0",
    "veyran_refinery.glb 1492460 0x79e0669b060d882e",
    "veyran_refinery_foundation.glb 117812 0xbbea32f8e576ecc2",
    "veyran_refinery_scaffolding.glb 779588 0x623eb6d8e444486e",
    "veyran_refinery_damaged.glb 1595280 0x7463ff257bd0be03",
    "veyran_refinery_heavily_damaged.glb 1596648 0x5141154089ecd39d",
    "veyran_refinery_basecolor.png 3519142 0xce70542cf191046c",
    "veyran_construction_center.glb 1094444 0x09a551f954e6fb80",
    "veyran_construction_center_foundation.glb 170088 0xcd960c9ae45c31bd",
    "veyran_construction_center_scaffolding.glb 421892 0x7b0d7b306b7e828e",
    "veyran_construction_center_damaged.glb 1177768 0x1f711ff5892e46c0",
    "veyran_construction_center_heavily_damaged.glb 1142372 0x21612e46da09b9e9",
    "veyran_construction_center_basecolor.png 3458567 0xb5fd7b6ffe8193ee",
    "veyran_vehicle_factory.glb 984944 0x6b6eba8ec13e8a45",
    "veyran_vehicle_factory_foundation.glb 145036 0x494883bc89cf955e",
    "veyran_vehicle_factory_scaffolding.glb 305620 0x81a6e1b0a962ad2b",
    "veyran_vehicle_factory_damaged.glb 1060312 0x734fdab15b171a75",
    "veyran_vehicle_factory_heavily_damaged.glb 1139824 0x8ccb283b49e2af16",
    "veyran_vehicle_factory_basecolor.png 3047514 0xa597e28c80577b32",
    "veyran_radar.glb 884956 0xf22b11c4329ed7dc",
    "veyran_radar_foundation.glb 97832 0x0c370ca3fd9320bd",
    "veyran_radar_scaffolding.glb 392856 0xb19067babac99816",
    "veyran_radar_damaged.glb 952376 0x76428b47c2e58ef1",
    "veyran_radar_heavily_damaged.glb 890288 0x3d369cc9f8b2d751",
    "veyran_radar_basecolor.png 3308160 0x0f0481e80898f9de",
    "veyran_ore_silo.glb 839492 0x3e9daa3593655a63",
    "veyran_ore_silo_foundation.glb 103244 0xf77e78cbd5f4a629",
    "veyran_ore_silo_scaffolding.glb 520384 0xa8667c026bc12b2b",
    "veyran_ore_silo_damaged.glb 905860 0xfeed40cab50f53c2",
    "veyran_ore_silo_heavily_damaged.glb 938712 0xaf6149646a9e84ed",
    "veyran_ore_silo_basecolor.png 3254396 0x0a275a0c847f76d3",
    "meridian_shipyard.glb 1260468 0x5e35d1b9ed165316",
    "meridian_shipyard_foundation.glb 195388 0xaf91473b9c81c76b",
    "meridian_shipyard_scaffolding.glb 661920 0xcca754dfd30b9b54",
    "meridian_shipyard_damaged.glb 1368056 0x06a631972f857446",
    "meridian_shipyard_heavily_damaged.glb 1352256 0xf2c1184139de62c8",
    "meridian_shipyard_basecolor.png 2826518 0x6812b2ab4ef0adbe",
    "veyran_shipyard.glb 549100 0xad155c6ed5edd54f",
    "veyran_shipyard_foundation.glb 195368 0xd28bc14a31cf9955",
    "veyran_shipyard_scaffolding.glb 542200 0x3813138c3e8dea78",
    "veyran_shipyard_damaged.glb 661496 0xd57c87bd4f1c314a",
    "veyran_shipyard_heavily_damaged.glb 930740 0x65e01233c87e5174",
    "veyran_shipyard_basecolor.png 3222581 0x07e8e53ac92fd431",
    "veyran_fortified_bunker.glb 355288 0x2497a623b3f3a62e",
    "veyran_fortified_bunker_foundation.glb 98048 0x5bf451bca7b64ea9",
    "veyran_fortified_bunker_scaffolding.glb 190780 0x2ddd06d9010b6447",
    "veyran_fortified_bunker_damaged.glb 480276 0x93dd3e0d731bbb0a",
    "veyran_fortified_bunker_heavily_damaged.glb 538364 0x7d41745ce9616b27",
    "veyran_fortified_bunker_basecolor.png 3097574 0xbc007361b8bc97be",
    "meridian_defence_tower.glb 248820 0xa67c0b1bbccd314b",
    "meridian_defence_tower_foundation.glb 83632 0xb60bd4a35c524365",
    "meridian_defence_tower_scaffolding.glb 136472 0xe5938e7182dfe972",
    "meridian_defence_tower_damaged.glb 351768 0xcfc09f1bd8ef18b4",
    "meridian_defence_tower_heavily_damaged.glb 468828 0x031cbe012e1d7eee",
    "meridian_defence_tower_basecolor.png 2898046 0x636e5b5c8c120ae2",
    "veyran_defence_tower.glb 198408 0x17031017b27e53d6",
    "veyran_defence_tower_foundation.glb 83620 0x6a1905a9b1a61c36",
    "veyran_defence_tower_scaffolding.glb 164060 0xf1f4734a99b1aab0",
    "veyran_defence_tower_damaged.glb 299116 0x1cc9a3f826534c56",
    "veyran_defence_tower_heavily_damaged.glb 417520 0x8a5e884c533e50eb",
    "veyran_defence_tower_basecolor.png 2551519 0x54b941403c096bf6",
    "meridian_decoy_emplacement.glb 248844 0xd65e303ca0307d0f",
    "meridian_decoy_emplacement_foundation.glb 83656 0xe8e03c5e04100a15",
    "meridian_decoy_emplacement_scaffolding.glb 136496 0x35dc57524c1fb66c",
    "meridian_decoy_emplacement_damaged.glb 350888 0x2ed1cfa075f3ff6f",
    "meridian_decoy_emplacement_heavily_damaged.glb 498704 0xea58575c487b1fa6",
    "meridian_decoy_emplacement_basecolor.png 2848967 0xa88d36b22a421919",
    "meridian_advanced_defences.glb 393732 0xf3d04022f3a658aa",
    "meridian_advanced_defences_foundation.glb 98064 0xdf2223d72c481268",
    "meridian_advanced_defences_scaffolding.glb 143684 0x35164ea5667b6b6d",
    "meridian_advanced_defences_damaged.glb 511080 0x588d1625f684842b",
    "meridian_advanced_defences_heavily_damaged.glb 609992 0x095fe0fe65d5589f",
    "meridian_advanced_defences_basecolor.png 3170310 0x76d5406403329945",
    "veyran_advanced_defences.glb 377536 0x10f951973f3c6f12",
    "veyran_advanced_defences_foundation.glb 98052 0xbec98396e634491c",
    "veyran_advanced_defences_scaffolding.glb 161676 0x01f2736cc391567c",
    "veyran_advanced_defences_damaged.glb 509436 0xffe6040225c7acdc",
    "veyran_advanced_defences_heavily_damaged.glb 587192 0x3e21d78ddcff4d97",
    "veyran_advanced_defences_basecolor.png 2989226 0x5f788209c6ee59cd",
];

/// The small numbers that moved out of the factory's, barracks' and refinery's Rust into RON (sweep #252 D4, sweep #255):
/// the literals they were. The l3 and l4 hash pins show the files did not move.
#[test]
fn the_detail_blocks_hold_the_old_literals() {
    let c = Config::shipped();
    let f = &c.vehicle_factory.detail;
    assert_eq!(
        (
            f.hull_mm,
            f.pilaster_in_mm,
            f.band_mm,
            f.vent_sink_mm,
            f.gutter_mm,
            f.ribs,
            f.bare_stack_permille
        ),
        (
            (1300, 4200, 900, 1700),
            10,
            (60, 25),
            60,
            (60, 260),
            (4, 2, 1),
            600
        )
    );
    assert_eq!(
        f.band_patches,
        [(15, 185), (215, 385), (415, 585), (615, 785), (815, 985)]
    );
    assert_eq!(
        (
            f.light_mm,
            f.smoke_mm,
            f.steam_mm,
            f.flood_light_mm,
            f.lifts_mm,
            f.oil_seed,
            f.dirt_seeds,
            f.link_mm,
            f.cloth_h_mm
        ),
        (
            (300, 400),
            400,
            2400,
            200,
            (6, 8, 4),
            71,
            (13, 29, 41),
            (260, 70, 150, 190),
            1250
        )
    );
    let b = &c.barracks.detail;
    assert_eq!(
        (
            b.stud_mm,
            b.stud_pitch_mm,
            b.rafter_mm,
            b.porch_mm,
            b.stove_sides,
            b.smoke_mm,
            b.light_mm,
            b.flood_light_mm
        ),
        (
            (45, 90, 50),
            (600, 1200),
            50,
            (80, 80, 50, (150, 50), 80),
            (8, 4),
            300,
            (300, 300),
            200
        )
    );
    assert_eq!(
        (
            b.tarp_lift_mm,
            b.board_mm,
            b.tarp_hem_mm,
            b.sheet_lift_mm,
            b.mud,
            b.gun_mm,
            b.nest_cloth_lift_mm,
            b.nest_cloth_sag_mm
        ),
        (60, (80, 15), 40, 12, (6, 780), (80, 100, 30), 40, (60, 30))
    );
    assert_eq!(
        (b.antenna_mm, b.wire_drop_mm, b.pole_turn),
        ((400, 25, 12, 200), 300, 8)
    );
    let r = &c.refinery.detail;
    assert_eq!(
        (
            r.plinth_proud_mm,
            r.parapet_w_mm,
            r.smoke_mm,
            r.lean_mm,
            r.light_mm,
            r.spill_mm
        ),
        (
            40,
            200,
            (400, 600),
            (80, 100, 60, (160, 40), 80),
            (300, 400),
            (700, 350, 71)
        )
    );
    assert_eq!(
        (
            r.walkway,
            r.heap,
            r.lifts_mm,
            r.dust_seed,
            r.dirt_seeds,
            r.flood_light_mm,
            r.cloth_h_mm
        ),
        (
            (600, (60, 20), (20, 1000)),
            ((6, 3), 500, (600, 700), (120, 119)),
            (6, 8, 4),
            83,
            (17, 31, 43),
            200,
            1250
        )
    );
}

/// WP11.12l-6 (M3): the team pieces sit on the pieces that carry them. The share pin cannot see this: `team_share`
/// counts only what faces up (an upright band adds 0), so a ring band moved off its tank kept the share. Per structure
/// the finished file's level 0 has team triangles (every corner) inside the box of each carrier: the power plant's
/// tanks (their ring bands) and barriers (their stripes), the radar's bunker front (its stripes), the ore silo's silos
/// (their cone rings).
#[test]
fn the_team_pieces_sit_on_their_carriers() {
    let f = fixture();
    let team = f.pal.team();
    let in_box = |tris: &[Tri], lo: [i32; 3], hi: [i32; 3]| {
        tris.iter()
            .filter(|t| t.mat == team)
            .filter(|t| {
                t.v.iter()
                    .all(|p| (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]))
            })
            .count()
    };
    let slack = 200;
    let mut carriers: Vec<(usize, String, [i32; 3], [i32; 3])> = Vec::new();
    let p = &f.c.power_plant;
    let (tr, th, tl) = p.tank_mm;
    for (i, &(x, z)) in p.tanks_mm.iter().enumerate() {
        let r = tr + slack;
        carriers.push((
            0,
            format!("power_plant tank {i}"),
            [x - r, tl, z - r],
            [x + r, tl + th, z + r],
        ));
    }
    for (i, &(x0, z0, x1, z1)) in p.barriers_mm.iter().enumerate() {
        carriers.push((
            0,
            format!("power_plant barrier {i}"),
            [x0 - slack, 0, z0 - slack],
            [x1 + slack, 2000, z1 + slack],
        ));
    }
    let r = &f.c.radar;
    carriers.push((
        1,
        "radar bunker front".into(),
        [r.bunker_x_mm.0, 0, r.bunker_z_mm.1 - slack],
        [r.bunker_x_mm.1, r.bunker_h_mm, r.bunker_z_mm.1 + slack],
    ));
    let o = &f.c.ore_silo;
    let (sr, sh, sl, sc) = o.silo_mm;
    for (i, &(x, z)) in o.silos_mm.iter().enumerate() {
        let r = sr + sr / 10 + slack;
        carriers.push((
            2,
            format!("ore_silo silo {i}"),
            [x - r, sl, z - r],
            [x + r, sl + sh + sc, z + r],
        ));
    }
    for (s, name, lo, hi) in &carriers {
        let tris = world(&painted(*s).0[0], 0);
        assert!(
            in_box(&tris, *lo, *hi) > 0,
            "{name}: no team triangle on it"
        );
    }
}

/// WP11.12l-6: the numbers this round moved into RON or added, as literals, and each one checked on load (a bad value is
/// refused with its field named).
#[test]
fn the_l6_numbers_are_these_and_checked() {
    let c = Config::shipped();
    // WP11.14l-4: the cloths that keep a team share on the standing parts of the heavily damaged states, as literals.
    assert_eq!(c.radar.fallen_flag_up_mm, 700);
    for (id, w) in [
        (
            "barracks",
            sf_model_gen::v6::structures::config::Wreck::Timber,
        ),
        (
            "construction_center",
            sf_model_gen::v6::structures::config::Wreck::Masonry,
        ),
        (
            "refinery",
            sf_model_gen::v6::structures::config::Wreck::Masonry,
        ),
        (
            "vehicle_factory",
            sf_model_gen::v6::structures::config::Wreck::Masonry,
        ),
    ] {
        assert_eq!(c.record(id).wreck, w, "{id}");
    }
    assert_eq!(c.vehicle_factory.detail.machine_cloth_mm, (900, 1000, 250));
    assert_eq!(c.power_plant.barrier_cloth_mm, (900, 2200));
    let (p, r, o, rf) = (&c.power_plant, &c.radar, &c.ore_silo, &c.refinery);
    assert_eq!(
        (
            p.insulator_tip_permille,
            p.fin_span_permille,
            p.tank_anchor_mm,
            p.torn_tank
        ),
        (700, (100, 900), (600, 200, 300), (0, 550))
    );
    assert_eq!(
        (
            r.round_sides,
            r.radome_tip_permille,
            r.pedestal_tip_permille,
            r.fallen_flag_mm,
            r.fire_dish_mm
        ),
        ([12, 8, 6], 200, 800, (900, 3300, 1900, 3750), (300, -350))
    );
    assert_eq!(
        (o.shed_roof_mm, o.anchor_mm),
        ((250, 500), (600, 300, 400, 400, 200))
    );
    assert_eq!(
        (rf.cornice_mm, rf.hatches_mm.as_slice(), rf.antenna_mm),
        (
            (350, 600),
            &[(1700, -2800, 900, 700, 350), (4700, -2900, 700, 700, 300)][..],
            (1300, -6900, 2600, 40)
        )
    );
    for (from, to, field) in [
        (
            "torn_tank: (0, 550)",
            "torn_tank: (5, 550)",
            "power_plant.torn_tank.0",
        ),
        (
            "insulator_tip_permille: 700",
            "insulator_tip_permille: 5000",
            "power_plant.insulator_tip_permille",
        ),
        (
            "round_sides: (12, 8, 6)",
            "round_sides: (12, 8, 1)",
            "radar.round_sides[2]",
        ),
        (
            "fallen_flag_mm: (900, 3300, 1900, 3750)",
            "fallen_flag_mm: (900, 3300, 9000, 3750)",
            "radar.fallen_flag_mm.2",
        ),
        (
            "shed_roof_mm: (250, 500)",
            "shed_roof_mm: (250, 9000)",
            "ore_silo.shed_roof_mm.1",
        ),
        (
            "anchor_mm: (600, 300, 400, 400, 200)",
            "anchor_mm: (600, 300, 400, 400, -5)",
            "ore_silo.anchor_mm.4",
        ),
        (
            "cornice_mm: (350, 600)",
            "cornice_mm: (350, 4000)",
            "refinery.cornice_mm.1",
        ),
        (
            "antenna_mm: (1300, -6900, 2600, 40)",
            "antenna_mm: (1300, -6900, 2600, 0)",
            "refinery.antenna_mm.3",
        ),
        (
            "hut_tarps: [(-800, 200, 450)",
            "hut_tarps: [(-800, 200, 1500)",
            "radar.hut_tarps[0].2",
        ),
    ] {
        assert!(RON.contains(from), "{from}");
        let bad = RON.replacen(from, to, 1);
        let err = Config::parse(&bad).expect_err(to);
        assert!(err.contains(field), "{to}: {err}");
    }
}

/// The twenty-four ruin files (WP11.14l-5) are what a fresh run writes, pinned by length and hash.
#[test]
fn the_committed_ruin_files_are_what_a_fresh_run_writes_and_are_pinned() {
    const PINS: [(&str, usize, u64); 44] = [
        (
            "meridian_advanced_defences_ruin.glb",
            228952,
            11944676909795531130,
        ),
        (
            "meridian_advanced_defences_ruin_basecolor.png",
            706981,
            7198919142003953142,
        ),
        ("meridian_barracks_ruin.glb", 716_404, 0x55b8_d4b1_d59d_666e),
        (
            "meridian_barracks_ruin_basecolor.png",
            1_054_877,
            0x7388_f0a6_90fd_12f6,
        ),
        (
            "meridian_construction_center_ruin.glb",
            846_088,
            0x4959_c10c_74b6_3dee,
        ),
        (
            "meridian_construction_center_ruin_basecolor.png",
            968_338,
            0xfadc_40fe_7005_8ae6,
        ),
        (
            "meridian_decoy_emplacement_ruin.glb",
            207504,
            9327370130432500236,
        ),
        (
            "meridian_decoy_emplacement_ruin_basecolor.png",
            636416,
            6366749081784977954,
        ),
        (
            "meridian_defence_tower_ruin.glb",
            207480,
            2693042701259222206,
        ),
        (
            "meridian_defence_tower_ruin_basecolor.png",
            626818,
            8901592170781231438,
        ),
        ("meridian_ore_silo_ruin.glb", 567_460, 0x4444_63b3_d9db_682d),
        (
            "meridian_ore_silo_ruin_basecolor.png",
            790_377,
            0x8a36_8d90_c211_2e42,
        ),
        (
            "meridian_power_plant_ruin.glb",
            638_108,
            0x9852_4398_5681_4dd4,
        ),
        (
            "meridian_power_plant_ruin_basecolor.png",
            839_329,
            0x4391_f64e_43f6_b08d,
        ),
        ("meridian_radar_ruin.glb", 718_040, 0xa3e6_8b0b_5638_e127),
        (
            "meridian_radar_ruin_basecolor.png",
            930_314,
            0x1a87_836a_b324_d204,
        ),
        ("meridian_refinery_ruin.glb", 824_252, 0x32ea_36b4_3784_870e),
        (
            "meridian_refinery_ruin_basecolor.png",
            901_144,
            0x4324_4b09_b4c5_16d7,
        ),
        ("meridian_shipyard_ruin.glb", 565500, 0x46f5ebcc5b0f38f1),
        (
            "meridian_shipyard_ruin_basecolor.png",
            877588,
            0xde2a7597d6d87a16,
        ),
        (
            "meridian_vehicle_factory_ruin.glb",
            871_536,
            0x167a_179a_5b85_d8dc,
        ),
        (
            "meridian_vehicle_factory_ruin_basecolor.png",
            1_027_836,
            0x69c7_a182_9fee_0c8e,
        ),
        (
            "veyran_advanced_defences_ruin.glb",
            228940,
            4819856107373689552,
        ),
        (
            "veyran_advanced_defences_ruin_basecolor.png",
            693369,
            14828193697193362253,
        ),
        ("veyran_barracks_ruin.glb", 687580, 0x4793e9a3827c3646),
        (
            "veyran_barracks_ruin_basecolor.png",
            856173,
            0xcb699c5105cae3cb,
        ),
        (
            "veyran_construction_center_ruin.glb",
            763120,
            0x9ff451399e4eef67,
        ),
        (
            "veyran_construction_center_ruin_basecolor.png",
            877739,
            0x40bfe9b32f7e51c5,
        ),
        ("veyran_defence_tower_ruin.glb", 207468, 4182564373103495235),
        (
            "veyran_defence_tower_ruin_basecolor.png",
            585737,
            18196623642096077624,
        ),
        (
            "veyran_fortified_bunker_ruin.glb",
            231028,
            0x5adfc4bffda645b8,
        ),
        (
            "veyran_fortified_bunker_ruin_basecolor.png",
            745428,
            0x4cd75a66134befe8,
        ),
        ("veyran_ore_silo_ruin.glb", 542696, 0xfc014f97290e694d),
        (
            "veyran_ore_silo_ruin_basecolor.png",
            764810,
            0xeb7fd2a08a4b7462,
        ),
        ("veyran_power_plant_ruin.glb", 669592, 0x5e3268f3afa6c80f),
        (
            "veyran_power_plant_ruin_basecolor.png",
            864003,
            0x625173bee88719ec,
        ),
        ("veyran_radar_ruin.glb", 461340, 0xeea6cb5b62f882bb),
        (
            "veyran_radar_ruin_basecolor.png",
            836139,
            0x3175979b8feed7af,
        ),
        ("veyran_refinery_ruin.glb", 898656, 0x8bfae0913f2b3dcb),
        (
            "veyran_refinery_ruin_basecolor.png",
            952525,
            0xa571fda79acac2f6,
        ),
        ("veyran_shipyard_ruin.glb", 562208, 0x7603f24d847a857c),
        (
            "veyran_shipyard_ruin_basecolor.png",
            907176,
            0x518665606ad55857,
        ),
        (
            "veyran_vehicle_factory_ruin.glb",
            767452,
            0x1589b6450aedfcda,
        ),
        (
            "veyran_vehicle_factory_ruin_basecolor.png",
            950373,
            0xc55e5aa921d77940,
        ),
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/set_v6");
    let mut got: Vec<(String, usize, u64)> = Vec::new();
    for (name, bytes) in files().into_iter().filter(|(n, _)| n.contains("_ruin")) {
        let committed = std::fs::read(dir.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            committed == bytes,
            "{name}: the committed file differs from a fresh run"
        );
        got.push((name, bytes.len(), fnv1a(&bytes)));
    }
    got.sort();
    let want: Vec<(String, usize, u64)> = PINS
        .iter()
        .map(|(n, l, h)| ((*n).to_owned(), *l, *h))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn window_panes_file_is_current() {
    let text = sf_model_gen::v6::structures::window_panes();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/config/window_panes.ron"
    );
    if std::env::var_os("SF_WRITE_PANES").is_some() {
        std::fs::write(path, &text).unwrap();
    }
    let have = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert_eq!(have, text, "window_panes.ron is not what the recipes give");
}
