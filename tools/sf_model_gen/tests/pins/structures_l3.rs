//! WP11.12l-3: the Meridian vehicle factory and barracks, and the shared yard pieces. Pinned on the real recipes through
//! the same `paint_structure` and `files` the set is written with: the numbers of `yard`, `vehicle_factory` and
//! `barracks` in `assets/design/structures_v6.ron` (literals), a bad file refused with the field named, the triangles
//! of every state and level under the records' aims and the budget, the team share and panels, one ground extent for
//! all five states, the break only inside the halls and huts (yard pieces keep their height), the scaffolding's
//! standing ribs and studs, the rubble in the walls' materials, and the committed files.

use std::sync::OnceLock;

use sf_model_gen::kit::{Lod, Model, Tri};
use sf_model_gen::v6::kit::arch_config::{ArchConfig, BUILDING_BUDGET};
use sf_model_gen::v6::structures::barracks::BARRACKS;
use sf_model_gen::v6::structures::geom::{bounds, panel_width, team_panels, team_share};
use sf_model_gen::v6::structures::paint::PaintedSet;
use sf_model_gen::v6::structures::vehicle_factory::VEHICLE_FACTORY;
use sf_model_gen::v6::structures::yard::{self, StackForm};
use sf_model_gen::v6::structures::{Config, Ctx, Palette, Structure, files, paint_structure};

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

fn painted(i: usize) -> &'static (Vec<Model>, PaintedSet) {
    static P: [OnceLock<(Vec<Model>, PaintedSet)>; 2] = [OnceLock::new(), OnceLock::new()];
    P[i].get_or_init(|| {
        let f = fixture();
        paint_structure(&f.k, &f.c, &f.pal, &[VEHICLE_FACTORY, BARRACKS][i])
    })
}

fn world(m: &Model, lod: usize) -> Vec<Tri> {
    m.lods[lod].world_tris()
}

fn built(
    f: &Fixture,
    s: &Structure,
    lod: u8,
    wear: u8,
    bare: bool,
) -> sf_model_gen::v6::structures::Built {
    (s.build)(&Ctx {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        lod: Lod(lod),
        wear,
        bare,
    })
}

#[test]
fn the_shipped_yard_factory_and_barracks_have_these_numbers() {
    let c = Config::shipped();
    let y = &c.yard;
    assert_eq!(y.vault.segs, (10, 5, 3));
    assert_eq!(
        (
            y.vault.sheet_mm,
            y.vault.rib_mm,
            y.vault.rib_r_mm,
            y.vault.thick_mm,
            y.vault.lap_tone
        ),
        (1800, 2400, 60, 60, 900)
    );
    assert_eq!(
        (y.roller.slat_mm, y.roller.rail_mm, y.roller.box_mm),
        (250, 140, 420)
    );
    assert_eq!(
        (y.stack.sides, y.stack.cap_mm, y.stack.plinth_mm),
        ((8, 6, 4), 900, 700)
    );
    assert_eq!(
        (
            y.upright.sides,
            y.upright.leg_mm,
            y.upright.dome_mm,
            y.upright.ladder_mm
        ),
        ((12, 8, 6), 140, 450, 420)
    );
    assert_eq!((y.pipe.r_mm, y.pipe.flange_mm), (80, 130));
    assert_eq!(
        (y.hoist.beam_mm, y.hoist.chain_mm, y.hoist.hook_mm),
        ((300, 200), 1300, 220)
    );
    assert_eq!(
        (
            y.flag.pole_mm,
            y.flag.pole_r_mm,
            y.flag.cloth_mm,
            y.flag.folds,
            y.flag.fold_mm
        ),
        (4500, 50, (1000, 650), 2, 70)
    );
    assert_eq!(
        (y.ring.courses, y.ring.runs, y.duck.slat_mm, y.duck.w_mm),
        (3, 6, 260, 700)
    );
    assert_eq!((y.wire.sag_mm, y.wire.w_mm, y.wire.segs), (600, 18, 6));
    let f = &c.vehicle_factory;
    assert_eq!(f.halls_x_mm, [(-5400, -200), (200, 5400)]);
    assert_eq!(
        (
            f.hall_z_mm,
            f.wall_mm,
            f.eave_mm,
            f.rise_mm,
            f.overhang_mm,
            f.gutter_mm,
            f.roof_level_mm
        ),
        ((-5600, 4000), 360, 4200, 1700, 250, 3900, 4800)
    );
    assert_eq!(
        (f.door_mm, f.door_open_permille.as_slice(), f.door_skew_mm),
        ((3600, 3400), &[0, 550][..], 380)
    );
    assert_eq!(
        (f.windows_z_mm.as_slice(), f.window_mm, f.sill_mm),
        (&[-3300, -1100, 1100, 3300][..], (1200, 900), 1800)
    );
    assert_eq!(
        (f.pilaster_mm, f.band_mm, f.hoist_mm, f.vent_mm),
        ((500, 120), 300, (2400, 3750), (600, 400, 5200))
    );
    assert_eq!(
        (
            f.stacks_mm.as_slice(),
            f.stack_mm,
            f.stack_loss_mm,
            f.stack_break_mm,
            f.stack_fall
        ),
        (
            &[(-4100, -7000), (-1900, -7300)][..],
            (450, 9000),
            1500,
            4000,
            60
        )
    );
    assert_eq!(
        (f.tanks_mm.as_slice(), f.tank_mm, f.tank_tilt),
        (&[(2500, -7000), (4600, -6900)][..], (850, 3000, 900), 3)
    );
    assert_eq!(f.pipes_mm.len(), 2);
    assert_eq!(
        f.pipes_mm[1],
        [
            (4600, 1600, -6050),
            (4600, 1600, -5800),
            (5700, 1600, -5800),
            (5700, 4300, -5800),
            (5700, 4300, -3800),
            (5300, 4300, -3800)
        ]
    );
    assert_eq!(
        (f.lying_tank_mm, f.machine_mm, f.track_mm, f.flag_mm),
        (
            (5000, 6000),
            (-5000, 6200),
            (450, 6100, 2600),
            (-5600, 4400)
        )
    );
    assert_eq!(
        (
            f.crates_mm.as_slice(),
            f.barrels_mm.as_slice(),
            f.floods_mm.as_slice()
        ),
        (
            &[(-500, 5200)][..],
            &[(-500, 7200), (3900, 7400)][..],
            &[(-5300, 7300), (4600, 4350)][..]
        )
    );
    assert_eq!(
        (f.apron_mm, f.ruts_mm, f.oil_mm, f.joints_mm, f.dirt_mm),
        (
            ((-5600, 5600), (4000, 7600), 100),
            (1100, 320, 780),
            (1500, 6100, 650, 560),
            (3000, 40, 840),
            (450, 380)
        )
    );
    assert_eq!(
        f.tarps,
        [
            (0, -3600, 180, 470),
            (1, -1200, 530, 820),
            (0, 900, 560, 840),
            (1, 2200, 160, 440),
            (0, -1700, 560, 820),
            (1, 400, 140, 420)
        ]
    );
    assert_eq!(
        (f.tarp_mm, f.tarp_lift_mm, f.team_band_mm, f.cloth_mm),
        (1100, 70, 250, (1100, 1000))
    );
    assert_eq!(
        f.holes_1,
        [
            (0, -2200, -800, 220, 480),
            (1, 400, 1800, 540, 820),
            (1, -4200, -3200, 180, 420)
        ]
    );
    assert_eq!(
        f.holes_2,
        [
            (0, -4600, 3600, 120, 880),
            (1, -1200, 3600, 500, 900),
            (1, -4200, -2400, 150, 450)
        ]
    );
    assert_eq!(
        f.fallen_mm,
        [
            (-5000, 300, -2600, 2900, -1800, 1800),
            (-3000, 2600, -800, 200, 1200, 1800)
        ]
    );
    let b = &c.barracks;
    assert_eq!(
        b.huts_mm,
        [(-3400, -700, -5300, 3000), (700, 3400, -4000, 4400)]
    );
    assert_eq!(b.planks, ["arch_planks_old", "arch_planks"]);
    assert_eq!(
        (
            b.wall_mm,
            b.eave_mm,
            b.sill_mm,
            b.pitch,
            b.overhang_mm,
            b.gable_mm,
            b.roof_level_mm
        ),
        (120, 2500, 450, 577, 300, 300, 3300)
    );
    assert_eq!(
        (b.door_mm, b.porch_mm, b.steps_mm),
        ((1000, 2000), (1400, 900, 2600, 2350), (3, 300, 150, 1100))
    );
    assert_eq!(
        (b.windows_z_mm.as_slice(), b.window_mm, b.window_sill_mm),
        (&[-3000, -1000, 1000, 3000][..], (800, 900), 900)
    );
    assert_eq!(
        (b.stoves_mm.as_slice(), b.stove_mm),
        (&[(500, -1800), (-500, 1500)][..], (100, 900))
    );
    assert_eq!(
        b.holes_0,
        [(0, 1, 1200, 2200, 0, 3), (1, -1, -2600, -1600, 0, 3)]
    );
    assert_eq!(
        b.holes_1,
        [
            (0, 1, 800, 2600, 0, 6),
            (0, -1, -3000, -1600, 0, 6),
            (1, 1, -1000, 800, 0, 6)
        ]
    );
    assert_eq!(
        b.holes_2,
        [
            (0, 1, -3600, 2700, 0, 9),
            (0, -1, -1000, 2300, 0, 9),
            (1, -1, -3800, 0, 0, 9)
        ]
    );
    assert_eq!(
        (
            b.tarp_x_mm,
            b.tarp_z_mm,
            b.tarp_y_mm,
            b.tarp_bays,
            b.tarp_team_bays.as_slice()
        ),
        ((-430, 430), (-3600, 2700), 2810, 3, &[0, 1][..])
    );
    assert_eq!(
        (b.sandbags_mm.as_slice(), b.nest_mm, b.nest_cloth_mm),
        (
            &[(1350, 5600, 1000, 0), (3150, 5600, 900, 0)][..],
            (-2300, 4900, 950, 10),
            (1000, 800)
        )
    );
    assert_eq!(
        (b.antenna_mm, b.whip_mm, b.dish_mm, b.pole_mm, b.pole_tilt),
        ((2700, -2600), 3000, 450, (3150, -5500, 6500), 4)
    );
    assert_eq!(b.wires_mm, [(2100, 3600, -4000), (-3800, 5200, -5900)]);
    assert_eq!(
        b.ducks_mm,
        [
            (0, -1000, 5200, 1),
            (-2100, 3500, 1000, 1),
            (2100, 4900, 900, 1)
        ]
    );
    assert_eq!(
        (
            b.logs_mm,
            b.crates_mm.as_slice(),
            b.barrels_mm.as_slice(),
            b.floods_mm.as_slice(),
            b.flag_mm
        ),
        (
            (3300, 5500, 1100, 6),
            &[(2400, -4850)][..],
            &[(1500, -5300)][..],
            &[(-300, -5300)][..],
            (0, 5300)
        )
    );
    assert_eq!(
        b.mud_mm,
        [
            (0, 4800, 1400, 900),
            (-2100, -5700, 1200, 300),
            (2400, 5600, 700, 350)
        ]
    );
    assert_eq!((b.board_mm, b.roof_tarp_mm), ((900, 300), 1100));
    assert_eq!(
        b.roof_tarps,
        [
            (0, -1, -3200, 300, 750),
            (1, 1, 1600, 250, 700),
            (0, 1, -600, 250, 700),
            (1, -1, -1000, 300, 750)
        ]
    );
    let r = |id: &str| (c.record(id).team_aim_permille, c.record(id).tris);
    assert_eq!(r("vehicle_factory"), (85, (7000, 2400, 500)));
    assert_eq!(r("barracks"), (90, (6100, 2400, 500)));
    let olive = c
        .materials
        .iter()
        .find(|m| m.name == "st_olive_dark")
        .unwrap();
    assert_eq!(
        (olive.srgb, olive.surface.as_str()),
        ([64, 70, 52], "plate")
    );
}

#[test]
fn a_bad_yard_factory_or_barracks_number_is_refused_with_the_field_named() {
    for (from, to, field) in [
        (
            "tarp_mm: 1100,\n        tarp_lift_mm",
            "tarp_mm: 1500,\n        tarp_lift_mm",
            "vehicle_factory.tarp_mm",
        ),
        (
            "door_open_permille: [0, 550]",
            "door_open_permille: [0]",
            "vehicle_factory.door_open_permille count",
        ),
        (
            "planks: [\"arch_planks_old\", \"arch_planks\"]",
            "planks: [\"arch_brick\", \"arch_planks\"]",
            "barracks.planks[0]",
        ),
        (
            "tarp_team_bays: [0, 1]",
            "tarp_team_bays: [0, 3]",
            "barracks.tarp_team_bays[1]",
        ),
        (
            "flag_mm: (0, 5300)",
            "flag_mm: (0, 6300)",
            "barracks.a placed piece",
        ),
        (
            "vault: (segs: (10, 5, 3)",
            "vault: (segs: (10, 12, 3)",
            "yard.vault.segs.1",
        ),
    ] {
        assert!(RON.contains(from), "{from}");
        let e = Config::parse(&RON.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains(field), "{field}: {e}");
    }
}

/// Triangles per state and level (measured 18-12-2026), every state under the record's aim and the kit's building
/// budget. (Not every state is under the finished one: the barracks' heavy state and the damaged and heavy states at
/// level 1 pass it; the aims are set by the most expensive state.)
#[test]
fn the_triangles_fit_the_aims_and_the_budget() {
    let f = fixture();
    for (i, (id, want)) in [
        (
            "vehicle_factory",
            [
                [6982, 2188, 432],
                [658, 202, 82],
                [2810, 1530, 420],
                [6969, 2283, 432],
                [7765, 2381, 458],
            ],
        ),
        (
            "barracks",
            [
                [5813, 2228, 492],
                [334, 250, 82],
                [3908, 1846, 438],
                [6573, 2354, 490],
                [6303, 2160, 426],
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let aim = f.c.record(id).tris;
        let (models, _) = painted(i);
        let counts: Vec<[usize; 3]> = models
            .iter()
            .map(|m| {
                let t = m.triangles();
                [t[0], t[1], t[2]]
            })
            .collect();
        assert_eq!(counts, want, "{id}");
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
    }
}

/// The team: the finished model in the band at every level, every state at most the top, no panel over the cap.
#[test]
fn the_team_share_and_panels_follow_the_rules() {
    let f = fixture();
    let team = f.pal.team();
    let (lo, hi) = f.c.team.band_permille;
    for (i, want) in [
        [
            [81, 84, 82],
            [3, 3, 3],
            [36, 31, 33],
            // WP11.14l-4: the vault bands and tarps stay on the damaged hall (44/52/36 before).
            [75, 77, 82],
            [11, 12, 5],
        ],
        [
            [93, 97, 67],
            [6, 6, 6],
            [38, 28, 30],
            // WP11.14l-4: the damaged hut keeps its cloths and boards (39/44/26 before).
            [65, 98, 54],
            [9, 14, 14],
        ],
    ]
    .into_iter()
    .enumerate()
    {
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
        assert_eq!(shares, want, "{}", models[0].stem);
    }
}

/// Every state at every level has the footprint as its ground extent (the corner marks), so the game fits all five at
/// one scale.
#[test]
fn every_state_has_the_footprint_as_its_ground_extent() {
    for (i, half) in [(6000, 8000), (4000, 6000)].into_iter().enumerate() {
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

/// The break cuts only inside the halls and huts: in the heavily damaged factory the second stack (outside every hall,
/// short by `stack_loss_mm`) still stands to 7500 and the broken first lies on the ground; the upright tanks keep their
/// height. Nothing in the broken file stands over the stack.
#[test]
fn the_heavy_break_leaves_the_yard_pieces_whole() {
    let f = fixture();
    let c = &f.c.vehicle_factory;
    let (models, _) = painted(0);
    let heavy = world(&models[4], 0);
    let (x, z) = c.stacks_mm[1];
    let top = heavy
        .iter()
        .filter(|t| {
            t.v.iter()
                .all(|p| (p[0] - x).abs() < 700 && (p[2] - z).abs() < 700)
        })
        .flat_map(|t| t.v.iter().map(|p| p[1]))
        .max()
        .unwrap();
    assert_eq!(top, c.stack_mm.1 - c.stack_loss_mm);
    let (tx, tz) = c.tanks_mm[1];
    let tank_top = heavy
        .iter()
        .filter(|t| {
            t.v.iter()
                .all(|p| (p[0] - tx).abs() < 1000 && (p[2] - tz).abs() < 1000)
        })
        .flat_map(|t| t.v.iter().map(|p| p[1]))
        .max()
        .unwrap();
    assert!(tank_top >= c.tank_mm.1 + c.tank_mm.2, "{tank_top}");
    // The halls are broken: nothing inside their volumes stands at the finished crown (sweep #252 D2: the old bound,
    // the stack's height, held whether or not they broke).
    let inside = |t: &&Tri| {
        c.halls_x_mm.iter().any(|&(x0, x1)| {
            t.v.iter()
                .all(|p| p[0] > x0 && p[0] < x1 && p[2] > c.hall_z_mm.0 && p[2] < c.hall_z_mm.1)
        })
    };
    let halls = heavy
        .iter()
        .filter(inside)
        .flat_map(|t| t.v.iter().map(|p| p[1]))
        .max()
        .unwrap();
    assert!(halls < c.eave_mm + c.rise_mm, "{halls}");
    // And the vaults themselves are mostly gone (sweep #255 item 1: the bound above holds for a whole vault too, whose
    // crown is the eave plus the rise less the sheet's sag): less than half of the top-down area over the eave inside
    // the halls is left of the finished vaults.
    let fin = world(&models[0], 0);
    let over_eave = |tris: &[Tri]| -> i64 {
        c.halls_x_mm
            .iter()
            .map(|&x| area_above(tris, x, c.hall_z_mm, c.eave_mm))
            .sum()
    };
    let (rf, rh) = (over_eave(&fin), over_eave(&heavy));
    assert!(rf > 0 && rh * 2 < rf, "finished {rf}, heavy {rh}");
    // The first stack is broken: its stump stands to the break and its teeth, its top lies on the ground.
    let (x0, z0) = c.stacks_mm[0];
    // (Over vertices: the harness splits the stump's long faces where the soot chart of the break band starts.)
    let stump = heavy
        .iter()
        .flat_map(|t| t.v)
        .filter(|p| (p[0] - x0).abs() < 700 && (p[2] - z0).abs() < 700)
        .map(|p| p[1])
        .max()
        .unwrap();
    assert!(
        stump >= c.stack_break_mm && stump <= c.stack_break_mm + 500,
        "{stump}"
    );
    // A barracks yard piece: the telegraph pole (outside the huts) keeps its length, tilted, while the huts
    // break under their eaves.
    let b = &f.c.barracks;
    let (bm, _) = painted(1);
    let bh = world(&bm[4], 0);
    let (px, pz, ph) = b.pole_mm;
    let pole = bh
        .iter()
        .flat_map(|t| t.v)
        .filter(|p| (p[0] - px).abs() < 3000 && (p[2] - pz).abs() < 3000)
        .map(|p| p[1])
        .max()
        .unwrap();
    // Tilted by `pole_tilt` sixty-fourths (22.5 degrees): its top at about cos 22.5 of its height, over every hut.
    assert!(pole >= ph * 85 / 100, "{pole}");
}

/// The scaffolding keeps what the recipe stands up full height (`Built::standing`): the factory's steel ribs reach the
/// vault crown and the barracks' studs the eaves, over the harness's cut at 60 % of the roof level.
#[test]
fn the_scaffolding_shows_the_standing_ribs_and_studs() {
    let f = fixture();
    let fc = &f.c.vehicle_factory;
    let b = &f.c.barracks;
    for (i, crown, cut) in [
        (0, fc.eave_mm + fc.rise_mm, fc.roof_level_mm * 6 / 10),
        (1, b.sill_mm + b.eave_mm, b.roof_level_mm * 6 / 10),
    ] {
        let (models, _) = painted(i);
        let tris = world(&models[2], 0);
        // Only inside the halls' or huts' boxes (the flag pole of 4500 stands outside them; sweep #252 D1).
        let s = [VEHICLE_FACTORY, BARRACKS][i];
        let boxes = built(&f, &s, 0, 0, false).volumes;
        let top = tris
            .iter()
            .filter(|t| {
                boxes.iter().any(|(lo, hi)| {
                    t.v.iter()
                        .all(|p| p[0] >= lo[0] && p[0] <= hi[0] && p[2] >= lo[2] && p[2] <= hi[2])
                })
            })
            .flat_map(|t| t.v.iter().map(|p| p[1]))
            .max()
            .unwrap();
        assert!(
            top >= crown - 200 && top > cut + 1000,
            "{}: {top}",
            models[2].stem
        );
        assert!(!built(&f, &s, 0, 0, true).standing.is_empty());
        assert!(built(&f, &s, 0, 0, false).standing.is_empty());
    }
}

/// The rubble and debris of a broken state are in the walls' materials (brick and sheet, planks), not the plaster and
/// tile of the default.
#[test]
fn the_rubble_is_in_the_walls_materials() {
    let f = fixture();
    let (brick, planks) = (f.k.mat("arch_brick"), f.k.mat("arch_planks_old"));
    assert_eq!(built(&f, &VEHICLE_FACTORY, 0, 2, false).rubble[0], brick);
    assert_eq!(built(&f, &BARRACKS, 0, 2, false).rubble[0], planks);
    let tile = f.k.mat("arch_roof_tile_dark");
    for i in 0..2 {
        let (models, _) = painted(i);
        assert!(
            !world(&models[4], 0).iter().any(|t| t.mat == tile),
            "{}",
            models[4].stem
        );
    }
}

/// The shared pieces: a stack's forms, the vault's holes and the flag cloth as the team candidate.
#[test]
fn the_yard_pieces_take_their_forms() {
    let f = fixture();
    let y = &f.c.yard;
    let mats = (
        f.k.mat("arch_brick"),
        f.k.mat("arch_dark"),
        f.k.mat("arch_stone"),
    );
    let top = |form| {
        let m = yard::stack(&y.stack, Lod(0), (450, 9000), form, mats);
        m.tris
            .iter()
            .flat_map(|t| t.v.iter().map(|p| p[1]))
            .max()
            .unwrap()
    };
    assert_eq!(top(StackForm::Whole), 9000);
    assert_eq!(top(StackForm::Short(1500)), 7500);
    assert!(top(StackForm::Broken(4000, 32)) < 4600);
    let v = |holes: &[(i32, i32, i32, i32)]| {
        yard::vault_roof(
            &y.vault,
            Lod(0),
            (0, 5000),
            (0, 9000),
            (4000, 1700),
            holes,
            (mats.0, mats.1, None, mats.2),
        )
        .tris
        .len()
    };
    assert!(v(&[(1000, 3000, 200, 600)]) < v(&[]));
    assert_eq!(yard::arc_y(1700, 500), 1700);
    assert_eq!(yard::arc_y(1700, 0), 0);
    let (_, cloth) = yard::flag_pole(&y.flag, Lod(0), false, (mats.0, f.pal.team()));
    assert!(cloth.tris.iter().all(|t| t.mat == f.pal.team()));
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The committed files are what a fresh run writes (in `files()` order, after the construction center), pinned by
/// length and hash.
#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    const PINS: [(&str, usize, u64); 12] = [
        (
            "meridian_vehicle_factory.glb",
            1_444_696,
            0xa789_3936_b753_4646,
        ),
        (
            "meridian_vehicle_factory_foundation.glb",
            145_032,
            0xfc8f_ff59_6628_d803,
        ),
        (
            "meridian_vehicle_factory_scaffolding.glb",
            717_620,
            0x6fdb_9577_d449_f18a,
        ),
        (
            "meridian_vehicle_factory_damaged.glb",
            1_457_224,
            0x2a06_bcc7_ea15_0425,
        ),
        (
            "meridian_vehicle_factory_heavily_damaged.glb",
            1_594_784,
            0x0cc5_8750_7b75_1b93,
        ),
        (
            "meridian_vehicle_factory_basecolor.png",
            3_907_634,
            0x5a0d_4014_2786_0e74,
        ),
        ("meridian_barracks.glb", 1_284_024, 0xeab1_01bb_c5d8_0140),
        (
            "meridian_barracks_foundation.glb",
            103_444,
            0x7d3c_956c_8275_0a58,
        ),
        (
            "meridian_barracks_scaffolding.glb",
            932_008,
            0x3061_0a01_e6ec_6cf2,
        ),
        (
            "meridian_barracks_damaged.glb",
            1_416_852,
            0xc3ba_8f64_d6c3_27bc,
        ),
        (
            "meridian_barracks_heavily_damaged.glb",
            1_337_176,
            0xff35_0bae_ec01_dd1b,
        ),
        (
            "meridian_barracks_basecolor.png",
            3_428_419,
            0x8794_00c4_5acb_c740,
        ),
    ];
    // The ruins are pinned apart (structures_l5.rs).
    let written: Vec<_> = files()
        .into_iter()
        .filter(|(n, _)| !n.contains("_ruin"))
        .collect();
    // Six files a structure: the center, these two, the refinery (WP11.12l-4).
    // WP11.14s1: twelve more for the two shipyards; WP11.14b1: six more for the Veyran bunker.
    // WP11.14t1: eighteen more for the two towers and the decoy.
    // WP11.14t2: twelve more for the two advanced defences.
    assert_eq!(written.len(), 132);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/set_v6");
    let got: Vec<(String, usize, u64)> = written[6..18]
        .iter()
        .map(|(n, b)| (n.clone(), b.len(), fnv1a(b)))
        .collect();
    for (name, bytes) in &written[6..18] {
        let committed = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            &committed == bytes,
            "{name}: the committed file differs from a fresh run"
        );
    }
    let want: Vec<(String, usize, u64)> = PINS
        .iter()
        .map(|(n, l, h)| ((*n).to_owned(), *l, *h))
        .collect();
    assert_eq!(got, want);
    // Each structure, five files and its one image, stays under 9.5 MB (9.27 MB the factory, measured; 9 MB before WP11.14l-4).
    for half in got.chunks(6) {
        assert!(half.iter().map(|g| g.1).sum::<usize>() < 9_500_000);
    }
    let measured: Vec<(u32, i32, [usize; 3], [i32; 3])> = (0..2)
        .map(|i| {
            let (_, p) = painted(i);
            (
                p.side,
                p.used_permille,
                p.joined,
                p.density.map(|d| d.median),
            )
        })
        .collect();
    assert_eq!(
        measured,
        [
            // WP11.12l-6: fewer fallen boards in the heavy states (charted triangles and image use).
            (2048, 884, [15770, 5784, 1371], [20, 21, 21]),
            (2048, 890, [14632, 6388, 1328], [28, 28, 28])
        ]
    );
}

/// The engine loads the ten files and the checker passes them: no rule fails, the warnings are these (sweep #252 D6,
/// the center's test for the factory and the barracks).
#[test]
fn the_engine_loads_the_files_and_the_checker_lists_its_warnings() {
    use sf_asset_check::{Checker, Severity, Status};
    use sf_render::glb::{AxisConvention, load_glb_in};
    let checker = Checker::embedded();
    let mut rules = Vec::new();
    for i in 0..2 {
        let (_, p) = painted(i);
        let dir = std::env::temp_dir().join(format!("sf_l3_{i}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(&p.png_name), &p.png).unwrap();
        for (name, glb) in &p.glbs {
            let m = load_glb_in(glb, &AxisConvention::ENGINE, Some(&dir))
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(m.levels.len(), 3, "{name}");
            let r = checker.check_bytes_in(name, glb, Some(&dir));
            assert_ne!(r.status(), Status::Fail, "{name}: {:#?}", r.findings);
            for x in &r.findings {
                assert_eq!(x.severity, Severity::Warn, "{name}: {x:?}");
                rules.push(format!("{} {}", name.trim_end_matches(".glb"), x.rule));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    // Measured 18-12-2026: the shared image's mask under 3 % (`team-mask`), the build and broken states under the 5 %
    // top-down share (`team-mask-top`), the broken factory's fallen sheets and stack top a little in the ground
    // (`ground`), the broken barracks' levels closer in size than the checker likes (`lod-size`).
    // WP11.14l-4: re-measured with the new damaged states and the repacked image (the checker only warns).
    let want: Vec<String> = [
        "meridian_vehicle_factory team-mask",
        "meridian_vehicle_factory_foundation team-mask-top",
        "meridian_vehicle_factory_foundation team-mask-top",
        "meridian_vehicle_factory_foundation team-mask-top",
        "meridian_vehicle_factory_foundation team-mask",
        "meridian_vehicle_factory_scaffolding team-mask-top",
        "meridian_vehicle_factory_scaffolding team-mask-top",
        "meridian_vehicle_factory_scaffolding team-mask-top",
        "meridian_vehicle_factory_scaffolding team-mask",
        "meridian_vehicle_factory_damaged team-mask",
        "meridian_vehicle_factory_heavily_damaged team-mask-top",
        "meridian_vehicle_factory_heavily_damaged team-mask-top",
        "meridian_vehicle_factory_heavily_damaged team-mask-top",
        "meridian_vehicle_factory_heavily_damaged team-mask",
        "meridian_vehicle_factory_heavily_damaged ground",
        "meridian_vehicle_factory_heavily_damaged ground",
        "meridian_vehicle_factory_heavily_damaged ground",
        "meridian_barracks team-mask",
        "meridian_barracks_foundation team-mask-top",
        "meridian_barracks_foundation team-mask-top",
        "meridian_barracks_foundation team-mask-top",
        "meridian_barracks_foundation team-mask",
        "meridian_barracks_scaffolding team-mask-top",
        "meridian_barracks_scaffolding team-mask-top",
        "meridian_barracks_scaffolding team-mask-top",
        "meridian_barracks_scaffolding team-mask",
        "meridian_barracks_damaged team-mask-top",
        "meridian_barracks_damaged team-mask",
        "meridian_barracks_heavily_damaged team-mask-top",
        "meridian_barracks_heavily_damaged team-mask-top",
        "meridian_barracks_heavily_damaged team-mask-top",
        "meridian_barracks_heavily_damaged team-mask",
        "meridian_barracks_heavily_damaged lod-size",
        "meridian_barracks_heavily_damaged lod-size",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(rules, want);
}

/// The heavily damaged files per level (sweep #252 D9): the highest point inside the volumes at levels 0, 1 and 2.
/// The barracks' level 1 breaks as level 0 (the same cells, the cell that keeps its roof included); the factory's level
/// 1 has no vault over the eave left at all (measured below, sweep #255 item 3: kept as a documented level drop, the
/// level-1 vault has two sheet courses a hall and the wear-2 holes take whole courses); level 2 breaks every volume
/// level at the mean of its cells (`states::coarse`), the kept cell too, so it lies under level 0.
#[test]
fn the_heavy_files_per_level_of_the_factory_and_the_barracks() {
    let f = fixture();
    let mut got = Vec::new();
    for (i, s) in [VEHICLE_FACTORY, BARRACKS].iter().enumerate() {
        let vols = built(&f, s, 0, 2, false).volumes;
        let (models, _) = painted(i);
        let mut row = [0; 3];
        for (lod, r) in row.iter_mut().enumerate() {
            *r = world(&models[4], lod)
                .iter()
                .filter(|t| {
                    vols.iter().any(|(lo, hi)| {
                        t.v.iter()
                            .all(|p| p[0] > lo[0] && p[0] < hi[0] && p[2] > lo[2] && p[2] < hi[2])
                    })
                })
                .flat_map(|t| t.v.iter().map(|p| p[1]))
                .max()
                .unwrap();
        }
        got.push(row);
    }
    // Measured: the factory 5840 / 4200 / 3282 (level 0's 5840 is the top of a bare vault rib: only ribs and two eave
    // strips stand over the kept cell; level 1 stands to the eave, 4200, so the kept cell is not cut; its vault is
    // gone because hall 0's `holes_2` hole overlaps every level-1 sheet course, sweep of #258), the barracks 3838 /
    // 3838 / 2040.
    // WP11.14l-4: re-measured in the new break (slanted cells, rafters): the factory 5829 / 4200 / 4110, the barracks 3838 / 3838 / 3113.
    assert_eq!(got, [[5829, 4200, 4110], [3838, 3838, 3113]]);
    // The factory's level drop, measured: the vault triangles wholly over the eave inside the halls, heavy, per level.
    let c = &f.c.vehicle_factory;
    let (models, _) = painted(0);
    let over: Vec<i64> = (0..2)
        .map(|lod| {
            let t = world(&models[4], lod);
            c.halls_x_mm
                .iter()
                .map(|&x| area_above(&t, x, c.hall_z_mm, c.eave_mm + 1))
                .sum()
        })
        .collect();
    assert!(over[0] > 0 && over[1] == 0, "{over:?}");
    // The control: the finished model has vault over the eave at level 1, so the heavy state's 0 is the break's doing.
    let t = world(&models[0], 1);
    let whole: i64 = c
        .halls_x_mm
        .iter()
        .map(|&x| area_above(&t, x, c.hall_z_mm, c.eave_mm + 1))
        .sum();
    assert!(
        whole > 0,
        "the finished factory has no vault over the eave at level 1"
    );
    for r in &got {
        assert!(r[2] < r[0] && r[1] <= r[0], "{r:?}");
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
