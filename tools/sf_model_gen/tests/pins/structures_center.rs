//! WP11.12l-2: the Meridian construction center, the first real structure of the harness. Pinned here, on the real
//! recipe through the same `derive_all`, `paint_structure` and `files` the set is written with: every number of the new
//! `pieces` and `construction_center` sections of `assets/design/structures_v6.ron` (literals) and the refusal of a bad
//! file with the field named; the triangles of the pieces and of every state at every level against the record's aim;
//! the roof level (the recipe's and the measured one); the slab foundation; the team share and panels of every state;
//! what each wear does; the 2048 texel image the five files share (its side from the config, joined triangles, texel
//! density); the engine loader and the asset checker. The harness rules this package changed (ambient occlusion by the
//! geometry the sharing files have in common, coincident triangles charted apart) are in `structures_v6.rs`.

use std::sync::OnceLock;

use sf_model_gen::kit::{Lod, Model, Tri};
use sf_model_gen::v6::kit::arch_config::{ArchConfig, BUILDING_BUDGET};
use sf_model_gen::v6::structures::config::{
    Annex, Awning, Center, Dish, Foundation, Gantry, House, Machine, Mast, Pieces, Tank,
};
use sf_model_gen::v6::structures::construction_center::CONSTRUCTION_CENTER;
use sf_model_gen::v6::structures::geom::{
    bounds, centroid, panel_width, roof_level, team_panels, team_share,
};
use sf_model_gen::v6::structures::paint::PaintedSet;
use sf_model_gen::v6::structures::pieces::{self, Crane};
use sf_model_gen::v6::structures::states::Setup;
use sf_model_gen::v6::structures::{Config, Ctx, Palette, cloth, files, paint_structure};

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
        s: &CONSTRUCTION_CENTER,
    }
}

/// The five models and the painted set (2048 texels), made once for the whole file.
fn painted() -> &'static (Vec<Model>, PaintedSet) {
    static P: OnceLock<(Vec<Model>, PaintedSet)> = OnceLock::new();
    P.get_or_init(|| {
        let f = fixture();
        paint_structure(&f.k, &f.c, &f.pal, &CONSTRUCTION_CENTER)
    })
}

fn world(m: &Model, lod: usize) -> Vec<Tri> {
    m.lods[lod].world_tris()
}

fn ctx<'a>(f: &'a Fixture, lod: u8, wear: u8, bare: bool) -> Ctx<'a> {
    Ctx {
        k: &f.k,
        c: &f.c,
        pal: &f.pal,
        lod: Lod(lod),
        wear,
        bare,
    }
}

#[test]
fn the_shipped_pieces_and_layout_have_these_numbers() {
    let c = Config::parse(RON).expect("parses");
    assert_eq!(
        c.pieces,
        Pieces {
            gantry: Gantry {
                span_mm: 7000,
                height_mm: 5600,
                base_mm: 2000,
                top_mm: 800,
                post_mm: 300,
                rung_mm: 170,
                rungs: 3,
                girder_mm: (560, 700),
                foot_mm: (2600, 300, 560),
                trolley_mm: (1500, 520, 1000),
                cable_mm: 34,
                drop_mm: 3000,
            },
            mast: Mast {
                height_mm: 9000,
                base_mm: 1500,
                top_mm: 450,
                bays: 3,
                leg_mm: 48,
                bar_mm: 26,
                whips_mm: (3200, 2300, 1500),
                whip_mm: 16,
            },
            dish: Dish {
                radius_mm: 900,
                depth_mm: 330,
                segs: 16,
                arm_mm: 1100,
                turn: 60,
                tilt: 6,
            },
            tank: Tank {
                len_mm: 3300,
                radius_mm: 640,
                cradle_mm: 380,
                cap_mm: 150,
                sides: 12,
            },
            machine: Machine {
                size_mm: (1900, 1150, 1300),
                skid_mm: 150,
                pipe_mm: (700, 60),
                vents: 4,
            },
        }
    );
    assert_eq!(
        c.construction_center,
        Center {
            house: House {
                len_mm: 9200,
                depth_mm: 5400,
                wall_mm: 4900,
                at_mm: (-2800, -4800),
                dormers_mm: (-4200, -1000),
                chimney_x_mm: -5600,
                door_x_mm: -1000,
                roof_level_mm: 4400,
            },
            annex: Annex {
                len_mm: 3600,
                depth_mm: 4000,
                wall_mm: 3000,
                roof_mm: 220,
                courses: 2,
            },
            apron_mm: ((-7600, 7600), (-2100, 7600), 100),
            gantry_at_mm: (4600, 2600),
            trolley_z_mm: 200,
            mast_stub_permille: 380,
            stack_at_mm: (4600, 2800),
            machine_at_mm: (2700, 5300),
            tank_at_mm: (-5800, 1500),
            dish_at_mm: (3600, -5400),
            mast_at_mm: (6700, -6300),
            crates_mm: vec![(-1500, 6200), (-3600, 6500), (2700, -2600)],
            floods_mm: vec![(-7300, 700), (7100, 7000)],
            sandbags_mm: vec![(-5200, -1700), (1300, -1700)],
            banner_mm: (-4500, 800, 4500, 1700),
            tarp_mm: 1100,
            tarps_x_mm: vec![-7200, -3100, 150],
            back_tarps_x_mm: vec![-6400, -2400],
            tarp_lift_mm: 90,
            tarp_slope_permille: (250, 770),
            stripes_mm: vec![
                (-6900, 6950, -4300, 7150),
                (-3700, 6950, -1100, 7150),
                (-500, 6950, 1700, 7150),
                (2300, 6950, 6900, 7150),
                (7000, -700, 7200, 2400),
                (7000, 3000, 7200, 6400),
                (-7200, -700, -7000, 2900),
                (-7200, 3500, -7000, 6400),
            ],
            awning: Awning {
                x_mm: (1950, 5250),
                bays: 3,
                team_bay: 1,
                z_mm: (-3500, -1350),
                y_mm: (2650, 2150),
            },
            table_at_mm: (4300, -2500),
            porch_mm: (1900, 1100, 2750, 2350),
            bricks_mm: vec![
                (-4500, 250, 650, 900),
                (2400, 300, 550, 800),
                (850, 3300, 1200, 650),
                (-2500, 2500, 600, 500),
            ],
            dirt_mm: (450, 380),
            // Pinned by `the_center_detail_numbers_are_these`.
            detail: c.construction_center.detail.clone(),
        }
    );
    let r = c.record("construction_center");
    assert_eq!(
        (r.kind, r.cells, r.team_aim_permille, r.foundation, r.tris),
        (0, (4, 4), 90, Foundation::Slab, (7000, 2400, 500))
    );
    // The material the generator and the tank are painted in.
    assert!(c.materials.iter().any(|m| m.name == "st_olive"));
}

#[test]
fn a_bad_file_is_refused_with_the_field_named() {
    for (from, to, field) in [
        ("span_mm: 7000", "span_mm: 100", "pieces.gantry.span_mm"),
        ("bays: 3,", "bays: 1,", "pieces.mast.bays"),
        ("segs: 16", "segs: 2", "pieces.dish.segs"),
        (
            "roof_level_mm: 4400",
            "roof_level_mm: 90",
            "house.roof_level_mm",
        ),
        // Everything stands inside its footprint.
        (
            "mast_at_mm: (6700, -6300)",
            "mast_at_mm: (9000, -6300)",
            "mast_at_mm",
        ),
        (
            "floods_mm: [(-7300, 700), (7100, 7000)]",
            "floods_mm: [(-7300, 700), (7100, 9000)]",
            "a placed piece",
        ),
        // An edge line, an awning bay and the banner are no wider than the team panel cap.
        (
            "(-6900, 6950, -4300, 7150)",
            "(-6900, 6950, -4300, 8400)",
            "stripes_mm[0]",
        ),
        ("bays: 3, team_bay", "bays: 1, team_bay", "awning bay width"),
        (
            "banner_mm: (-4500, 800,",
            "banner_mm: (-4500, 1800,",
            "banner_mm width",
        ),
        // The tarp numbers moved from the recipe into the file.
        ("tarp_lift_mm: 90", "tarp_lift_mm: 900", "tarp_lift_mm"),
        (
            "tarp_slope_permille: (250, 770)",
            "tarp_slope_permille: (250, 300)",
            "tarp_slope_permille.1",
        ),
    ] {
        assert!(RON.contains(from), "{from}");
        let e = Config::parse(&RON.replacen(from, to, 1)).expect_err(field);
        assert!(e.contains(field), "{field}: {e}");
    }
}

/// The triangles of every piece the recipe is made of at each level: a piece that grows shows here first.
#[test]
fn every_piece_has_its_triangles_and_falls_by_level() {
    let f = fixture();
    let (k, p) = (&f.k, &f.c.pieces);
    let paint = k.mat("arch_steel");
    let row = |g: &dyn Fn(Lod) -> sf_model_gen::kit::Mesh| [0u8, 1, 2].map(|l| g(Lod(l)).len());
    let got = [
        row(&|l| pieces::gantry(k, &p.gantry, l, 200, Crane::Whole)),
        row(&|l| pieces::gantry(k, &p.gantry, l, 200, Crane::Fallen)),
        row(&|l| pieces::mast(k, &p.mast, l)),
        row(&|l| pieces::dish(k, &p.dish, l)),
        row(&|l| pieces::tank(k, &p.tank, l, paint)),
        row(&|l| pieces::machine(k, &p.machine, l, paint)),
    ];
    assert_eq!(
        got,
        [
            [453, 177, 96],
            [180, 108, 96],
            [339, 159, 57],
            [147, 60, 20],
            // 11.12l-2 look round: bands, a drain valve (tank) and a muffler, filler cap and end ribs (generator) at level 0.
            [198, 60, 36],
            [186, 60, 12],
        ]
    );
    for g in got {
        assert!(g[0] > g[1] && g[1] > g[2], "{g:?}");
    }
}

/// The finished model meets the record's triangle aim at every level (never over, never far under) and every state is
/// the size the harness makes it. 11.12l-2 re-pinned the aim from the plan's guess (5700, 2000, 420) to what the
/// kit's pieces cost (a house wall with windows and shutters is 440 triangles at level 1 alone).
#[test]
fn the_triangles_follow_the_records_aim() {
    let f = fixture();
    let aim = f.c.record("construction_center").tris;
    let (models, _) = painted();
    let counts: Vec<Vec<usize>> = models.iter().map(Model::triangles).collect();
    assert_eq!(
        counts,
        [
            [6907, 2388, 475],
            [826, 202, 82],
            [1922, 1060, 248],
            // WP11.14l-4: the damaged and the heavily damaged state break in the new look (more rubble and
            // rafters): the damaged state passes the finished one at level 0 (7940 against 6907), as the plan's budget allows.
            [7940, 2346, 473],
            [6941, 2304, 447],
        ]
    );
    for (l, a) in [aim.0, aim.1, aim.2].into_iter().enumerate() {
        let n = counts[0][l];
        assert!(
            n <= a && n * 100 >= a * 95,
            "LOD{l}: {n} against the aim {a}"
        );
        // WP11.14l-4: every state fits the kit's building budget (8000/2400/500); the aim is the finished model's.
        for (i, c) in counts.iter().enumerate() {
            assert!(
                c[l] <= BUILDING_BUDGET[l],
                "{}: LOD{l} {} > budget {}",
                models[i].stem,
                c[l],
                BUILDING_BUDGET[l]
            );
        }
    }
}

#[test]
fn every_state_stays_inside_the_footprint() {
    let f = fixture();
    let (hx, hz) = setup(&f).half();
    let (models, _) = painted();
    for m in models {
        for lod in 0..3 {
            let (lo, hi) = bounds(&world(m, lod));
            assert!(
                // The kit sets a door step 120 mm into the ground.
                lo[0] >= -hx && hi[0] <= hx && lo[2] >= -hz && hi[2] <= hz && lo[1] >= -200,
                "{} LOD{lod}: {lo:?}..{hi:?} outside {hx} x {hz}",
                m.stem
            );
        }
    }
}

/// The roof level the scaffolding and the breaks are cut from is the recipe's (a literal of the file); measured on the
/// finished body (the median height of its upward faces) it lands at 4900, at the eaves, because the yard and the annex
/// roof weigh in; the recipe's 4400 puts the scaffolding's cut at 2640 mm, between the ground-floor lintels (2400) and
/// the first-floor sills (2900), and the cut is where the walls stop.
#[test]
fn the_roof_level_is_the_recipes_and_the_scaffolding_is_cut_there() {
    let f = fixture();
    let set = setup(&f);
    assert_eq!(set.roof_level(), 4400);
    let whole = (CONSTRUCTION_CENTER.build)(&ctx(&f, 0, 0, false));
    assert_eq!(whole.roof_level, Some(4400));
    // 4822 since the look round: the missing tiles and the porch roof pull the median of the upward faces down.
    assert_eq!(roof_level(&whole.body.tris, 0), 4822);
    let (models, _) = painted();
    let scaffold = &models[2];
    let walls = |lod: usize| -> i32 {
        let plaster = f.k.mat("arch_plaster");
        let brick = f.k.mat("arch_brick");
        world(scaffold, lod)
            .iter()
            .filter(|t| t.mat == plaster || t.mat == brick)
            .flat_map(|t| t.v.iter().map(|p| p[1]))
            .max()
            .expect("walls")
    };
    for lod in 0..3 {
        assert_eq!(walls(lod), 2640, "LOD{lod}");
    }
}

/// The slab foundation (`Foundation::Slab`, never run on the harness's earthwork probe): a concrete slab 300 high inset
/// 250 from the footprint, formwork boards round it from level 1, rebar stubs on a 2 m grid from level 0, survey stakes
/// on the corners, setting-out stripes as team, the anchors on the ground.
#[test]
fn the_slab_foundation_is_a_slab_with_formwork_and_rebar() {
    let f = fixture();
    let (models, _) = painted();
    let found = &models[1];
    let (hx, hz) = (8000 - 250, 8000 - 250);
    let (planks, steel, stone) = (
        f.k.mat("arch_planks"),
        f.k.mat("arch_steel"),
        f.k.mat("arch_stone"),
    );
    for lod in 0..3 {
        let tris = world(found, lod);
        // The slab: its top at 300 spans the footprint less the inset.
        let top: Vec<&Tri> = tris
            .iter()
            .filter(|t| t.mat == stone && t.v.iter().all(|p| p[1] == 300))
            .collect();
        let (lo, hi) = bounds(&top.iter().map(|t| **t).collect::<Vec<_>>());
        assert_eq!(
            ([lo[0], lo[2]], [hi[0], hi[2]]),
            ([-hx, -hz], [hx, hz]),
            "LOD{lod}"
        );
        let formwork = tris.iter().filter(|t| t.mat == planks).count();
        let rebar = tris.iter().filter(|t| t.mat == steel).count();
        // Formwork from level 1 (four boards, 12 triangles each), rebar stubs from level 0 (a grid of 20 x 600 stubs).
        assert_eq!((formwork > 0, rebar > 0), (lod <= 1, lod == 0), "LOD{lod}");
        if lod == 0 {
            assert_eq!(formwork, 48);
            // 8 x 8 stubs? The grid is 2 m apart from 1000 inside the edge: x in -6750.., so 7 by 7.
            assert_eq!(rebar % 12, 0);
            let stubs = rebar / 12;
            assert!(stubs >= 49, "{stubs}");
            assert!(
                tris.iter()
                    .any(|t| t.mat == steel && t.v.iter().any(|p| p[1] == 300 + 600))
            );
        }
        // The top of the formwork stands 120 over the slab.
        if lod <= 1 {
            assert_eq!(
                tris.iter()
                    .filter(|t| t.mat == planks)
                    .map(|t| t.v[0][1].max(t.v[1][1]).max(t.v[2][1]))
                    .max(),
                Some(300 + 120)
            );
        }
        // Survey stakes on the corners (timber, 900 over the slab).
        let timber = f.k.mat("arch_timber");
        assert_eq!(
            tris.iter()
                .filter(|t| t.mat == timber)
                .flat_map(|t| t.v.iter().map(|p| p[1]))
                .max(),
            Some(300 + 900)
        );
    }
}

/// The finished model keeps the team share in the band near the aim, every other state between the floor and the top, and no connected team
/// panel is wider than the cap (the harness's rules, on the real structure).
#[test]
fn every_state_keeps_the_team_share_and_panels_of_the_rules() {
    let f = fixture();
    let team = f.pal.team();
    let (lo, hi) = f.c.team.band_permille;
    let aim = f.c.record("construction_center").team_aim_permille;
    let (models, _) = painted();
    let mut shares = Vec::new();
    for (i, m) in models.iter().enumerate() {
        let mut row = Vec::new();
        // The finished model lands in the band, every other state between the floor and the band's top.
        let low = if i == 0 { lo } else { f.c.team.floor_permille };
        for lod in 0..3 {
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
            row.push(s);
        }
        shares.push(row);
    }
    assert_eq!(
        shares,
        [
            [67, 70, 62],
            [2, 2, 2],
            [18, 24, 25],
            // WP11.14l-4: the damaged state keeps tarps and cloths in the new break (52/54/46 before).
            [52, 55, 54],
            [19, 22, 22],
        ]
    );
    // Every candidate is on and the finished model stays under the aim (muted: 6.2 to 7.0 % of the top-down view).
    assert!((aim - 30..=aim).contains(&shares[0][0]));
}

/// What the wear does: the roof is opened by the recipe (2 then 3 scars, none bare), the crane comes down, the mast
/// becomes a stub, a floodlight goes; the lights follow the state.
#[test]
fn the_wear_opens_the_roof_and_brings_the_yard_down() {
    let f = fixture();
    let b = |wear, bare| (CONSTRUCTION_CENTER.build)(&ctx(&f, 0, wear, bare));
    let (w0, w1, w2, bare) = (b(0, false), b(1, false), b(2, false), b(0, true));
    assert_eq!(
        [
            w0.scars.len(),
            w1.scars.len(),
            w2.scars.len(),
            bare.scars.len()
        ],
        [2, 2, 7, 0]
    );
    // A scar lies on the roof (above the eaves at 4900, under the ridge at 6860), inside the house's footprint.
    // (Wear 2 adds four soot scars at the front openings after its three roof holes.)
    for (c, r) in w1.scars.iter().chain(&w2.scars[..3]) {
        assert!((4900..=6900).contains(&c[1]), "{c:?}");
        assert!(*r > 600, "{r}");
        assert!(
            c[0] > -7500 && c[0] < 1900 && c[2] > -7700 && c[2] < -2100,
            "{c:?}"
        );
    }
    // The holes are cut out of the tile rows: the cut rows cost triangles (264, 360, 504 for 0, 2, 3 holes); a bare shell has no roof.
    let roof_tris = |m: &sf_model_gen::kit::Mesh| {
        m.tris
            .iter()
            .filter(|t| t.mat == f.k.mat("arch_roof_tile"))
            .count()
    };
    assert_eq!(
        [
            roof_tris(&w0.body),
            roof_tris(&w1.body),
            roof_tris(&w2.body)
        ],
        [322, 370, 514]
    );
    assert_eq!(roof_tris(&bare.body), 0);
    // The chimney and the dormers are gone at wear 2 (the highest brick is the annex's or the walls').
    let height = |m: &sf_model_gen::kit::Mesh| bounds(&m.tris).1[1];
    // The mast: 9000 + the longest whip 3200 over the apron's 100, and a stub of 38 % at wear 2.
    assert_eq!(height(&w0.body), 12_300);
    assert_eq!(height(&w1.body), 12_300);
    // The mast is a stub, the highest thing left is the house (chimney over the ridge): 7465.
    assert_eq!(height(&w2.body), 7465);
    // The fallen crane lies low: nothing of the yard but the mast stub and the house stands over 3500 east of the house.
    let crane_high = |m: &sf_model_gen::kit::Mesh| {
        m.tris
            .iter()
            .filter(|t| {
                t.v.iter()
                    .all(|p| p[0] > 3000 && p[0] < 6000 && p[2] > -800 && p[2] < 6400)
            })
            .flat_map(|t| t.v.iter().map(|p| p[1]))
            .max()
            .unwrap_or(0)
    };
    assert!(crane_high(&w1.body) > 5600, "{}", crane_high(&w1.body));
    // One leg of the fallen crane is left standing (6257), under the whole crane's hook and girder.
    assert_eq!(crane_high(&w2.body), 6257);
    assert!(crane_high(&w2.body) < crane_high(&w1.body));
    // Anchors: the lights belong to the powered states (the harness drops them from a heavily damaged one).
    fn names(b: &sf_model_gen::v6::structures::Built) -> Vec<&str> {
        let mut n: Vec<&str> = b.anchors.iter().map(|a| a.0.as_str()).collect();
        n.sort_unstable();
        n
    }
    assert_eq!(
        names(&w0),
        [
            "fx_chimney_0",
            "fx_steam_0",
            "light_door",
            "light_flood_0",
            "light_flood_1",
            "light_gantry"
        ]
    );
    assert_eq!(
        names(&w2),
        [
            "fx_chimney_0",
            "fx_steam_0",
            "light_door",
            "light_flood_0",
            "light_gantry"
        ]
    );
    assert_eq!(names(&bare), ["fx_chimney_0", "light_door"]);
    // The anchors stand where the things are: the door lamp before the door, the smoke over the chimney.
    let at = |b: &sf_model_gen::v6::structures::Built, n: &str| {
        b.anchors.iter().find(|a| a.0 == n).expect(n).1
    };
    assert_eq!(at(&w0, "light_door"), [-1000, 2500, -2100 + 300]);
    assert_eq!(at(&w0, "fx_chimney_0")[0], -5600);
    assert_eq!(
        at(&w0, "light_gantry"),
        [4600, 100 + 5600 - 400, 2600 + 200]
    );
    let (models, _) = painted();
    for (m, lights) in models.iter().zip([true, false, false, true, false]) {
        for lod in 0..3 {
            assert_eq!(
                m.lods[lod].find("light_door").is_some(),
                lights,
                "{} LOD{lod}",
                m.stem
            );
            assert!(
                m.lods[lod].find("fx_chimney_0").is_some(),
                "{} LOD{lod}",
                m.stem
            );
        }
    }
}

/// The yard sits on the harness's ground: debris and rubble are put beside and inside the house and the annex, never in
/// the yard between (`Built::volumes`), and rest on the apron (`Built::ground`).
#[test]
fn rubble_lies_inside_the_shells_on_the_apron() {
    let f = fixture();
    let (models, _) = painted();
    let heavy = &models[4];
    let finished = &models[0];
    let fin: std::collections::BTreeSet<_> = world(finished, 0).iter().map(|t| t.v).collect();
    let new: Vec<Tri> = world(heavy, 0)
        .into_iter()
        .filter(|t| !fin.contains(&t.v))
        .collect();
    // WP11.14l-4: the rubble of `ruin::rubble_bed` (slabs, lumps, shards) is toned under the plain tone, the body is not.
    let chunks: Vec<&Tri> = new
        .iter()
        .filter(|t| t.tone < sf_model_gen::kit::PLAIN && t.v.iter().all(|p| p[1] < 3500))
        .collect();
    assert!(!chunks.is_empty());
    // Every chunk triangle rests on the apron (100) at its lowest and lies inside the house or the annex ground box.
    // The heap spills `spill_mm` past the walls (WP11.14l-4), so the boxes of the shells grow by that.
    let sp = f.c.states.wreckage.spill_mm;
    let inside = |p: &[i32; 3]| {
        (p[0] >= -7400 - sp && p[0] <= 1800 && p[2] >= -7500 - sp && p[2] <= -2100)
            || (p[0] >= 1800 && p[0] <= 5400 + sp && p[2] >= -7500 - sp && p[2] <= -3500)
    };
    let (lo, _) = bounds(&chunks.iter().map(|t| **t).collect::<Vec<_>>());
    assert_eq!(lo[1], 0, "the rubble rests on the ground, none below it");
    let in_shell = chunks.iter().filter(|t| t.v.iter().all(inside)).count();
    assert!(
        in_shell * 10 >= chunks.len() * 7,
        "{in_shell} of {}",
        chunks.len()
    );
}

/// The set writes five files, every one of them embedding the one image whose side is the config's (`paint.side`).
#[test]
fn the_set_writes_five_files_that_share_one_2048_image() {
    let f = fixture();
    let (_, p) = painted();
    assert_eq!(p.side, f.c.paint.side);
    assert_eq!(p.side, 2048);
    let names: Vec<&str> = p.glbs.iter().map(|g| g.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "meridian_construction_center.glb",
            "meridian_construction_center_foundation.glb",
            "meridian_construction_center_scaffolding.glb",
            "meridian_construction_center_damaged.glb",
            "meridian_construction_center_heavily_damaged.glb",
        ]
    );
    // The PNG header says what the config said.
    assert_eq!(&p.png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(u32::from_be_bytes(p.png[16..20].try_into().unwrap()), 2048);
    assert_eq!(u32::from_be_bytes(p.png[20..24].try_into().unwrap()), 2048);
    // WP11.12l-3: no file embeds the image; each names the one PNG beside it, which is written once.
    assert_eq!(p.png_name, "meridian_construction_center_basecolor.png");
    let uri = format!("\"uri\":\"{}\"", p.png_name);
    for (n, glb) in &p.glbs {
        assert!(!glb.windows(64).any(|w| w == &p.png[..64]), "{n}");
        assert!(glb.windows(uri.len()).any(|w| w == uri.as_bytes()), "{n}");
    }
    // What `files()` (the generator's write) returns is that same set and the PNG, the center's files first.
    let written = files();
    assert_eq!(written[..5], p.glbs[..]);
    assert_eq!(written[5], (p.png_name.clone(), p.png.clone()));
}

/// Joined triangles and texel density at 2048 texels (measured 17-12-2026 after the look round): the five files join
/// to 14250 / 5572 / 1145 (WP11.12l-6: 2 fewer, the heavy state's fallen boards) triangles for the three levels (shared triangles are charted once, so fewer than the sum of the
/// files) and the charted triangles have 22 texels a metre at the median, 20 at the 10th percentile at level 0 (25 and 22 before the look round:
/// the jagged break, the porch, awning, bricks and dirt share the same 2048 image).
#[test]
fn the_joined_levels_and_the_texel_density_at_2048() {
    let (models, p) = painted();
    assert_eq!(p.joined, [15643, 5650, 1169]);
    for lod in 0..3 {
        let sum: usize = models.iter().map(|m| m.triangles()[lod]).sum();
        assert!(p.joined[lod] < sum, "LOD{lod}");
    }
    assert_eq!(
        p.density.map(|d| (d.p10, d.median, d.p90)),
        [(18, 21, 21), (19, 21, 21), (18, 21, 21)]
    );
    // WP11.12l-6: 2 fewer charted (the heavy state's fallen boards).
    assert_eq!(p.density.map(|d| d.charted), [13494, 4921, 1085]);
    assert!(p.density[0].hidden < p.density[0].charted / 4);
    // The charts cover 90.2 % of the image: no room to grow without a coarser texel.
    assert_eq!(p.used_permille, 903);
}

#[test]
fn the_engine_loads_the_files_and_the_checker_lists_its_warnings() {
    use sf_asset_check::{Checker, Severity, Status};
    use sf_render::glb::{AxisConvention, load_glb_in};
    let (_, p) = painted();
    let checker = Checker::embedded();
    let mut rules = Vec::new();
    // The files name their image beside them: load and check them from a folder that holds it.
    let dir = std::env::temp_dir().join(format!("sf_center_{}", std::process::id()));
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
    // The apron's edge and the door step sit 100 and 120 mm in the ground (kit pieces); two `ground` findings a file.
    // Since the look round (muted team colour) the shared image's mask is under the checker's 3 % texel share
    // (`team-mask`), and the build and damage states keep under its 5 % top-down share (`team-mask-top`, one per
    // level under it): on purpose, they carry a marker or a few boards (docs/rules/structures_v6.md, Team colour).
    assert_eq!(
        rules,
        [
            // WP11.14l-4: the finished model's third level now falls under the checker's 5 % too (repacked image).
            "meridian_construction_center team-mask-top",
            "meridian_construction_center team-mask",
            "meridian_construction_center ground",
            "meridian_construction_center ground",
            "meridian_construction_center_foundation team-mask-top",
            "meridian_construction_center_foundation team-mask-top",
            "meridian_construction_center_foundation team-mask-top",
            "meridian_construction_center_foundation team-mask",
            "meridian_construction_center_scaffolding team-mask-top",
            "meridian_construction_center_scaffolding team-mask-top",
            "meridian_construction_center_scaffolding team-mask-top",
            "meridian_construction_center_scaffolding team-mask",
            "meridian_construction_center_scaffolding ground",
            "meridian_construction_center_scaffolding ground",
            "meridian_construction_center_damaged team-mask-top",
            "meridian_construction_center_damaged team-mask-top",
            // WP11.12l-6: the worn paint's chips and soft edges (alpha 128 and up) are not team texels to the
            // checker, so the damaged state's third level falls under its 5 % too.
            "meridian_construction_center_damaged team-mask-top",
            "meridian_construction_center_damaged team-mask",
            "meridian_construction_center_damaged ground",
            "meridian_construction_center_damaged ground",
            "meridian_construction_center_heavily_damaged team-mask-top",
            "meridian_construction_center_heavily_damaged team-mask-top",
            "meridian_construction_center_heavily_damaged team-mask-top",
            "meridian_construction_center_heavily_damaged team-mask",
            "meridian_construction_center_heavily_damaged ground",
            "meridian_construction_center_heavily_damaged ground",
        ]
    );
}

/// The heavily damaged state breaks off jagged inside the shells only: cells at several heights within the jag shares
/// of the roof level, the end bay of the house keeping its roof (bare rafters), every plaster triangle of a cut cell
/// under its cell's break; the yard is not cut (the shipped file still has the fallen crane's standing leg at 6257 and
/// the mast stub), so no tank or crane is sliced and capped.
#[test]
fn the_heavy_break_is_jagged_inside_the_shells_and_leaves_the_yard() {
    let f = fixture();
    let set = setup(&f);
    let st = &f.c.states;
    let cells = sf_model_gen::v6::structures::states::break_cells(&set, false);
    let lvl = set.roof_level();
    assert_eq!(cells.len(), 24);
    assert_eq!(cells.iter().filter(|c| c.h.is_none()).count(), 2);
    let mut hs: Vec<i32> = cells.iter().filter_map(|c| c.h).collect();
    // WP11.14l-4: a cell is slanted across the wall by `lean_permille` of the height, so its height is the line's up or
    // down by half that; the two cells next to the kept roof stand on its top plus the fall (6004, 5432 measured).
    let fall = lvl * st.wreckage.lean_permille / 1000;
    let (lo, hi) = (
        lvl * st.heavy_jag_permille.0 / 1000 - fall / 2,
        lvl * st.heavy_jag_permille.1 / 1000 + fall / 2,
    );
    assert_eq!(hs.iter().filter(|&&h| h > hi).count(), 2, "{hs:?}");
    assert!(hs.iter().all(|&h| h >= lo), "{hs:?}");
    hs.sort_unstable();
    hs.dedup();
    assert!(hs.len() >= 8, "{hs:?}");
    let (models, _) = painted();
    let heavy = world(&models[4], 0);
    let plaster = f.k.mat("arch_plaster");
    let vols = (CONSTRUCTION_CENTER.build)(&ctx(&f, 0, 0, false)).volumes;
    let mut checked = 0;
    for t in heavy.iter().filter(|t| t.mat == plaster) {
        // WP11.14l-4: the cut planes are slanted, so a triangle is held to the plane at its centroid (its corners lie on
        // other cells' planes when a cell line runs through it): the centroid is under the plane, no corner is more than
        // the whole fall above it.
        let c = centroid(t);
        // Only what stands inside a volume's box is cut (the porch and the gable ends beside it stand whole).
        let inside = vols
            .iter()
            .any(|(lo, hi)| c[0] >= lo[0] && c[0] <= hi[0] && c[2] >= lo[2] && c[2] <= hi[2]);
        if !inside {
            continue;
        }
        if let Some(h) = sf_model_gen::v6::structures::states::break_height(&cells, &vols, c) {
            checked += 1;
            let fall = lvl * st.wreckage.lean_permille / 1000;
            // The end face of the kept cell stands on its neighbour's line: half the lean above that plane at most.
            assert!(c[1] <= h + fall / 2, "{t:?} over {h}");
            assert!(t.v.iter().all(|p| p[1] <= h + fall), "{t:?} over {h}");
        }
    }
    assert!(checked > 300, "{checked} corners checked");
    // The yard on the shipped file: east of the house nothing is cut (the standing leg of the fallen crane).
    let crane_high = heavy
        .iter()
        .filter(|t| {
            t.v.iter()
                .all(|p| p[0] > 3000 && p[0] < 6000 && p[2] > -800 && p[2] < 6400)
        })
        .flat_map(|t| t.v.iter().map(|p| p[1]))
        .max();
    assert_eq!(crane_high, Some(6257));
}

/// A piece drawn into the structure is the piece the tests above count: the draped stack stands where the recipe puts it.
#[test]
fn the_cloth_stack_stands_under_the_hook() {
    let f = fixture();
    let stack = cloth::draped_stack(&f.k, &f.c.cloth, Lod(0));
    let (lo, hi) = bounds(&stack.tris);
    let cc = &f.c.construction_center;
    let (sx, sz) = cc.stack_at_mm;
    let (gx, gz) = cc.gantry_at_mm;
    // The hook hangs at the gantry's x and the trolley's z; the stack is under it within its own size.
    assert!(sx + lo[0] < gx && gx < sx + hi[0]);
    assert!(sz + lo[2] < gz + cc.trolley_z_mm && gz + cc.trolley_z_mm < sz + hi[2]);
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The five committed files and their one PNG are what a fresh run writes, pinned by length and hash (a change of any
/// number of the recipe, the pieces or the painter shows here and is re-pinned on purpose). WP11.12l-3 moved the image
/// out of the five files into one sibling PNG (the same 3,641,249 bytes each file embedded before; the geometry chunks
/// unchanged, measured): the set is 8.5 MB in the repository, was 23.1 MB.
#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    const PINS: [(&str, usize, u64); 6] = [
        (
            "meridian_construction_center.glb",
            1_469_772,
            0xbfa9_c4fd_a253_75b7,
        ),
        (
            "meridian_construction_center_foundation.glb",
            170_104,
            0x6301_2be6_bbbe_17b8,
        ),
        (
            "meridian_construction_center_scaffolding.glb",
            487_972,
            0x07d9_4895_3779_7b8d,
        ),
        (
            "meridian_construction_center_damaged.glb",
            1_618_344,
            0x5762_d412_c1c9_5982,
        ),
        (
            "meridian_construction_center_heavily_damaged.glb",
            1_457_876,
            0xabc8_6a76_e44e_5dc1,
        ),
        (
            "meridian_construction_center_basecolor.png",
            3_943_738,
            0xe23e_6133_2b2a_5858,
        ),
    ];
    let (_, p) = painted();
    let mut written = p.glbs.clone();
    written.push((p.png_name.clone(), p.png.clone()));
    assert_eq!(written.len(), PINS.len());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/set_v6");
    let mut total = 0;
    for ((name, bytes), (pin, len, hash)) in written.iter().zip(PINS) {
        assert_eq!(name, pin);
        let committed = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            &committed == bytes,
            "{name}: the committed file differs from a fresh run"
        );
        assert_eq!((bytes.len(), fnv1a(bytes)), (len, hash), "{name}");
        total += bytes.len();
    }
    assert!(total < 9_500_000, "{total}");
}

/// The roof tarps are team colour only where there is a roof: the finished model has team triangles up on the front
/// slope (over the 4900 eaves), the scaffolding (`bare`: walls and apron) has none over its 2640 cut and 600 of poles.
#[test]
fn the_roof_tarps_are_team_colour_on_a_roof_only() {
    let f = fixture();
    let team = f.pal.team();
    let (models, _) = painted();
    let top = |m: &Model, lod: usize| -> i32 {
        world(m, lod)
            .iter()
            .filter(|t| t.mat == team)
            .flat_map(|t| t.v.iter().map(|p| p[1]))
            .max()
            .expect("team triangles")
    };
    // The finished model at level 0 puts a tarp on the roof, and the scaffolding's team stays below its planks.
    assert!(top(&models[0], 0) > 4900, "{}", top(&models[0], 0));
    for lod in 0..3 {
        assert!(
            top(&models[2], lod) < 3300,
            "LOD{lod}: {}",
            top(&models[2], lod)
        );
    }
}

/// Every state has the same ground extent at every level (the corner marks on the footprint's corners), so the game,
/// which fits each file to the footprint on its own, draws all five at the same scale.
#[test]
fn every_state_has_the_footprint_as_its_ground_extent() {
    let (models, _) = painted();
    for m in models {
        for lod in 0..3 {
            let (lo, hi) = bounds(&world(m, lod));
            assert_eq!(
                ([lo[0], lo[2]], [hi[0], hi[2]]),
                ([-8000, -8000], [8000, 8000]),
                "{} LOD{lod}",
                m.stem
            );
        }
    }
}

/// WP11.12l-4: the recipe's remaining numbers moved out of `construction_center.rs` into `detail` (the files did not
/// move: the hash pins above), pinned as literals.
#[test]
fn the_center_detail_numbers_are_these() {
    let d = &Config::shipped().construction_center.detail;
    assert_eq!(
        d.holes_mm,
        (
            vec![(1, 1300, 1800, 2, 4), (-1, 2200, 2700, 5, 7)],
            vec![(1, 1500, 3100, 0, 4), (-1, -3600, -2200, 3, 7)],
            vec![
                (1, -4600, -1500, 0, 9),
                (1, 800, 4400, 2, 8),
                (-1, -4600, 4600, 0, 9)
            ],
        )
    );
    assert_eq!(d.upper_mm, 1900);
    assert_eq!(
        d.front_windows,
        [
            (-3300, 0, 1),
            (-1500, 0, 0),
            (3500, 0, 1),
            (-3300, 1, 1),
            (100, 1, 0),
            (3500, 1, 1)
        ]
    );
    assert_eq!(
        (
            d.back_windows_x_mm.as_slice(),
            d.annex_window_x_mm,
            d.annex_door_x_mm
        ),
        (&[-2500, 2500][..], -900, 900)
    );
    assert_eq!(
        (
            d.roof_over_mm,
            d.chimney_drop_mm,
            d.dormer_permille,
            d.dormer_drop_mm
        ),
        (400, 500, 560, 120)
    );
    assert_eq!(
        (
            d.porch_thick_mm,
            d.porch_post_mm,
            d.annex_over_mm,
            d.parapet_mm
        ),
        (90, (80, 60, 180, 60), 150, (1000, 100))
    );
    assert_eq!(
        (d.stripe_lift_mm, d.banner_out_mm, d.banner_pole_mm),
        (18, (50, 90, 170), (120, 30, 80))
    );
    assert_eq!(
        (
            d.awning_sag_mm,
            d.awning_thick_mm,
            d.awning_team_lift_mm,
            d.awning_pole_mm
        ),
        ((90, 50), 14, 12, 50)
    );
    assert_eq!(
        (d.table_mm, d.table_legs_mm),
        ((700, 720, 780, 400), (620, 330, 40))
    );
    assert_eq!(
        (d.door_light_mm, d.smoke_mm, d.gantry_light_mm, d.steam_mm),
        ((2500, 300), 1500, 400, (3, 10, 6, 200))
    );
    assert_eq!(
        (d.soot_windows_x_mm.as_slice(), d.soot_door),
        (&[-3300, -1500, 3500][..], (2, 3))
    );
}
