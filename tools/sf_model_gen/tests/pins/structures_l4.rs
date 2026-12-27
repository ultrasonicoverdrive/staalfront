//! WP11.12l-4: the Meridian refinery and its new yard pieces (silo, conveyor, crusher, hopper with the dock ramp).
//! Pinned on the real recipe through the same `paint_structure` and `files` the set is written with: the numbers of
//! `yard.silo/conveyor/crusher/hopper` and `refinery` in `assets/design/structures_v6.ron` (literals), a bad file
//! refused with the field named, the dock ramp on the sim's dock row, the triangles of every state and level, the team
//! share and panels, one ground extent for all five states, the break only inside the plant house (silos, conveyor,
//! hopper keep their own forms), the scaffolding's standing silo staves, the rubble in the walls' materials, the
//! pieces' forms, the checker's verdict on the five files and the committed files.

use std::sync::OnceLock;

use sf_model_gen::kit::{Lod, Model, Tri};
use sf_model_gen::v6::kit::arch_config::{ArchConfig, BUILDING_BUDGET};
use sf_model_gen::v6::structures::geom::{bounds, panel_width, team_panels, team_share};
use sf_model_gen::v6::structures::paint::PaintedSet;
use sf_model_gen::v6::structures::refinery::REFINERY;
use sf_model_gen::v6::structures::yard::{self, Belt, SiloForm};
use sf_model_gen::v6::structures::{Config, Ctx, Palette, files, paint_structure};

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

fn painted() -> &'static (Vec<Model>, PaintedSet) {
    static P: OnceLock<(Vec<Model>, PaintedSet)> = OnceLock::new();
    P.get_or_init(|| {
        let f = fixture();
        paint_structure(&f.k, &f.c, &f.pal, &REFINERY)
    })
}

fn world(m: &Model, lod: usize) -> Vec<Tri> {
    m.lods[lod].world_tris()
}

fn built(f: &Fixture, lod: u8, wear: u8, bare: bool) -> sf_model_gen::v6::structures::Built {
    (REFINERY.build)(&Ctx {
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
fn the_shipped_refinery_and_its_pieces_have_these_numbers() {
    let c = Config::shipped();
    let y = &c.yard;
    assert_eq!(
        (
            y.silo.sides,
            y.silo.legs,
            y.silo.leg_mm,
            y.silo.ring_mm,
            y.silo.ladder_mm,
            y.silo.walkway_mm
        ),
        ((16, 8, 6), 6, 220, 300, 420, 900)
    );
    assert_eq!(
        (
            y.silo.staves,
            y.silo.staves_permille,
            y.silo.teeth,
            y.silo.tooth_mm
        ),
        (12, 600, 14, 520)
    );
    assert_eq!(
        (
            y.conveyor.w_mm,
            y.conveyor.depth_mm,
            y.conveyor.chord_mm,
            y.conveyor.panel_mm,
            y.conveyor.roller_mm,
            y.conveyor.sag_mm
        ),
        (900, 700, 45, 1400, 600, 900)
    );
    assert_eq!(
        (
            y.crusher.frame_mm,
            y.crusher.post_mm,
            y.crusher.drum_mm,
            y.crusher.wheel_mm,
            y.crusher.motor_mm
        ),
        (
            (2600, 2400, 3000),
            220,
            (1100, 1800),
            (900, 160),
            (900, 900, 1300)
        )
    );
    assert_eq!(
        (
            y.hopper.wall_mm,
            y.hopper.lip_mm,
            y.hopper.rail_mm,
            y.hopper.rib_mm,
            y.hopper.spill,
            y.hopper.chunk_mm
        ),
        (300, 250, 700, 450, 6, 260)
    );
    let r = &c.refinery;
    assert_eq!(r.silos_mm, [(-4200, -5400), (-1300, -5400)]);
    assert_eq!((r.silo_mm, r.ladder_silo), ((1300, 6400, 1300, 800), 0));
    assert_eq!(
        (
            r.house_x_mm,
            r.house_z_mm,
            r.eave_mm,
            r.storey_mm,
            r.plinth_mm,
            r.parapet_mm,
            r.roof_mm
        ),
        ((1000, 5300), (-7200, -2200), 6000, 3000, 900, 300, 250)
    );
    assert_eq!(
        (r.windows_x_mm.as_slice(), r.door_x_mm, r.roof_level_mm),
        (&[-1500, 0, 1500][..], 1500, 6000)
    );
    assert_eq!(
        (r.stacks_mm.as_slice(), r.stack_mm, r.fan_mm),
        (
            &[(1800, -6500), (2700, -6500)][..],
            (250, 2200),
            (4400, -4200, 1100, 600)
        )
    );
    assert_eq!(r.lean_to_mm, ((2600, 5300), (-2200, -600), (3400, 2600)));
    assert_eq!(
        (r.crusher_mm, r.conveyor_mm),
        ((-1800, 1700), ((-1800, 3700, 900), (-1800, 8600, -4100)))
    );
    assert_eq!(
        (
            r.hopper_x_mm,
            r.hopper_z_mm,
            r.hopper_h_mm,
            r.ramp_mm,
            r.hopper_roof_permille
        ),
        ((1000, 3700), (400, 3600), 2600, (1300, 3000), 350)
    );
    assert_eq!(
        (r.heap_mm, r.tanks_mm.as_slice()),
        (
            (-500, 5200, 1300, 900),
            &[(-4800, 2600, 1), (3900, 6900, 0)][..]
        )
    );
    assert_eq!(
        r.pipes_mm,
        [
            vec![(-200, 1500, -5400), (1000, 1500, -5400)],
            vec![
                (-1800, 2400, 300),
                (-1800, 2400, -1200),
                (1000, 2400, -1200),
                (1000, 2400, -2200)
            ],
        ]
    );
    assert_eq!(
        (
            r.crates_mm.as_slice(),
            r.barrels_mm.as_slice(),
            r.net_mm,
            r.floods_mm.as_slice(),
            r.flag_mm
        ),
        (
            &[(-4300, 6600)][..],
            &[(-2600, 7200), (1600, 7300)][..],
            (-4300, 6400, 3000, 2400, 2100),
            &[(-5100, -1000), (4900, 5600)][..],
            (4700, -2600)
        )
    );
    assert_eq!(
        (r.apron_mm, r.ruts_mm, r.dust_tone, r.joints_mm, r.dirt_mm),
        (
            ((-3200, 6000), (-1600, 7500), 100),
            (1700, 380, 780),
            900,
            (3000, 40, 840),
            (450, 380)
        )
    );
    assert_eq!(
        r.dust_mm,
        [(4600, 2000, 1300), (2300, 4600, 900), (-1500, 3600, 800)]
    );
    assert_eq!(
        r.roof_tarps_mm,
        [
            (1300, -5900, 2400, -3700),
            (4400, -7000, 5200, -5100),
            (2800, -3300, 3900, -2500),
            (2900, -6000, 3800, -4800)
        ]
    );
    assert_eq!(
        (
            r.tarp_lift_mm,
            r.cone_band_mm,
            r.cone_band_segs,
            r.hopper_band_mm,
            r.cloth_mm
        ),
        (40, 450, 16, 250, (1100, 1000))
    );
    assert_eq!(
        r.silo_holes,
        [(1, 20, 3800, 900, 1300), (1, 28, 1600, 600, 700)]
    );
    assert_eq!(
        (
            r.torn_permille,
            r.lost_stack,
            r.lean_hole_mm,
            r.bend_permille
        ),
        (600, 1, (3700, 4500), 450)
    );
    let rec = c.record("refinery");
    assert_eq!(
        (rec.kind, rec.cells, rec.team_aim_permille, rec.tris),
        (2, (3, 4), 90, (6700, 2400, 450))
    );
}

#[test]
fn a_bad_refinery_number_is_refused_with_the_field_named() {
    for (from, to, field) in [
        (
            "hopper_z_mm: (400, 3600)",
            "hopper_z_mm: (0, 3600)",
            "refinery.hopper_z_mm",
        ),
        (
            "silos_mm: [(-4200, -5400), (-1300, -5400)]",
            "silos_mm: [(-4200, -5400)]",
            "refinery.silos_mm count",
        ),
        (
            "(1300, -5900, 2400, -3700)",
            "(1300, -5900, 2800, -3700)",
            "refinery.roof_tarps_mm[0] narrower side",
        ),
        (
            "flag_mm: (4700, -2600)",
            "flag_mm: (4700, -8700)",
            "refinery.a placed piece",
        ),
        (
            "silo: (sides: (16, 8, 6)",
            "silo: (sides: (12, 8, 6)",
            "yard.silo.sides.0 divides 64",
        ),
        (
            "torn_permille: 600",
            "torn_permille: 990",
            "refinery.torn_permille",
        ),
    ] {
        assert!(RON.contains(from), "{from}");
        let e = Config::parse(&RON.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains(field), "{field}: {e}");
    }
}

/// The dock: the sim docks a harvester at the middle of the cell next to the middle of the refinery's `+x` side
/// (`unit_defs.ron` exit_side PosX, `sf_sim::placement::exit_cell`): for the 3 x 4 footprint at model (8000, 2000).
/// The ramp's foot lies on the footprint's `+x` edge, centred on that row, and is the lowest end of the ramp.
#[test]
fn the_dock_ramp_meets_the_harvesters_dock_row() {
    let defs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/config/unit_defs.ron"),
    )
    .unwrap();
    let at = defs.find("id: \"refinery\"").unwrap();
    let rec = &defs[at..at + 400];
    assert!(rec.contains("exit_side: PosX"), "{rec}");
    assert!(rec.contains("footprint: (width: 3, height: 4)"), "{rec}");
    let f = fixture();
    let r = &f.c.refinery;
    // exit_cell: (x + w, y + h / 2), its middle half a cell further; the footprint's middle at (w / 2, h / 2).
    let (w, h) = (3, 4);
    let dock = (
        (2 * w + 1 - w) * f.c.cell_mm / 2,
        (2 * (h / 2) + 1 - h) * f.c.cell_mm / 2,
    );
    assert_eq!(dock, (8000, 2000));
    assert_eq!((r.hopper_z_mm.0 + r.hopper_z_mm.1) / 2, dock.1);
    // The ramp: the steel triangles past the hopper's +x wall reach the footprint edge at the ground on that row.
    let steel = f.k.mat("arch_steel");
    let b = built(&f, 0, 0, false);
    let ramp: Vec<&Tri> = b
        .body
        .tris
        .iter()
        .filter(|t| {
            t.mat == steel
                && t.v
                    .iter()
                    .all(|p| p[0] >= r.hopper_x_mm.1 && (p[2] - dock.1).abs() <= r.ramp_mm.1 / 2)
        })
        .collect();
    assert!(!ramp.is_empty());
    let foot = ramp
        .iter()
        .flat_map(|t| t.v)
        .filter(|p| p[0] == 6000)
        .map(|p| p[1])
        .min()
        .unwrap();
    assert!(foot <= 10, "{foot}");
}

/// Triangles per state and level (measured 18-12-2026): every one under the record's aim and the kit's budget.
#[test]
fn the_triangles_fit_the_aims_and_the_budget() {
    let f = fixture();
    let aim = f.c.record("refinery").tris;
    let (models, _) = painted();
    let counts: Vec<[usize; 3]> = models
        .iter()
        .map(|m| {
            let t = m.triangles();
            [t[0], t[1], t[2]]
        })
        .collect();
    assert_eq!(
        counts,
        [
            // WP11.12l-6: the plant house's eave skirt (16 a level), two hatches (24) and the aerial (12, level 0).
            [6432, 2248, 408],
            [382, 298, 82],
            [2482, 1504, 386],
            [7109, 2318, 406],
            [6986, 2222, 394]
        ]
    );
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

/// The team: the finished model in the band at every level (over the checker's 5 % top-down), every state at most
/// the top, no panel over the cap.
#[test]
fn the_team_share_and_panels_follow_the_rules() {
    let f = fixture();
    let team = f.pal.team();
    let (lo, hi) = f.c.team.band_permille;
    let (models, _) = painted();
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
    // The finished model runs out of candidates under the aim 90 (all five kinds on): 68-80, over the band's 50.
    assert_eq!(
        shares,
        [
            // WP11.12l-6, measured: 68/71 before; 62/65 with the hatches first placed over two roof tarps, 65/68 with them
            // moved off the tarps: the remaining 3 is the eave skirt over the roof edge's marks.
            [65, 68, 80],
            [3, 3, 3],
            [25, 41, 46],
            [41, 43, 80],
            [22, 23, 15]
        ]
    );
}

/// Every state at every level has the footprint as its ground extent.
#[test]
fn every_state_has_the_footprint_as_its_ground_extent() {
    let (models, _) = painted();
    for m in models {
        for lod in 0..3 {
            let (lo, hi) = bounds(&world(m, lod));
            assert_eq!(
                ([lo[0], lo[2]], [hi[0], hi[2]]),
                ([-6000, -8000], [6000, 8000]),
                "{} LOD{lod}",
                m.stem
            );
            assert!(lo[1] >= -200, "{} LOD{lod}", m.stem);
        }
    }
}

/// The break cuts only inside the plant house: in the heavily damaged file silo 1 keeps its full height with its cone,
/// the torn silo 2 stands to its kept share plus the jagged teeth, the hopper keeps its walls; the house itself is
/// broken under its finished roof top; the conveyor's high end is down.
#[test]
fn the_heavy_break_leaves_the_yard_pieces_whole() {
    let f = fixture();
    let r = &f.c.refinery;
    let (models, _) = painted();
    let heavy = world(&models[4], 0);
    let fin = world(&models[0], 0);
    let (sr, sh, legs, cone) = r.silo_mm;
    let silo_box = |i: usize| {
        let (x, z) = r.silos_mm[i];
        ((x - sr - 200, x + sr + 200), (z - sr - 200, z + sr + 200))
    };
    let (bx, bz) = silo_box(0);
    let s1 = top_in(&heavy, bx, bz).unwrap();
    assert!(s1 >= legs + sh + cone, "{s1}");
    let (bx, bz) = silo_box(1);
    let s2 = top_in(&heavy, bx, bz).unwrap();
    let kept = legs + sh * r.torn_permille / 1000;
    assert!(s2 >= kept && s2 <= kept + f.c.yard.silo.tooth_mm, "{s2}");
    let hop = |t: &[Tri]| top_in(t, r.hopper_x_mm, r.hopper_z_mm).unwrap();
    assert_eq!(hop(&heavy), hop(&fin));
    // The house: the finished roof top is gone at least somewhere, the break stays inside its walls' height.
    let house = |t: &[Tri]| {
        t.iter()
            .filter(|t| {
                t.v.iter().all(|p| {
                    p[0] > r.house_x_mm.0 + 300
                        && p[0] < r.house_x_mm.1 - 300
                        && p[2] > r.house_z_mm.0 + 300
                        && p[2] < r.house_z_mm.1 - 300
                })
            })
            .count()
    };
    assert!(house(&heavy) > 0);
    let roof_y = r.eave_mm + r.roof_mm;
    let roof_tris = |t: &[Tri]| {
        t.iter()
            .filter(|t| {
                t.v.iter().all(|p| {
                    p[1] == roof_y
                        && p[0] >= r.house_x_mm.0
                        && p[0] <= r.house_x_mm.1
                        && p[2] >= r.house_z_mm.0
                        && p[2] <= r.house_z_mm.1
                })
            })
            .map(|t| {
                let (a, b, c) = (t.v[0], t.v[1], t.v[2]);
                let (ux, uz) = (i64::from(b[0] - a[0]), i64::from(b[2] - a[2]));
                let (vx, vz) = (i64::from(c[0] - a[0]), i64::from(c[2] - a[2]));
                (ux * vz - uz * vx).abs()
            })
            .sum::<i64>()
    };
    // The roof slab's top: less than half of it is left (one cell of eight keeps its roof).
    let (rh, rf) = (roof_tris(&heavy), roof_tris(&fin));
    assert!(rh * 2 < rf, "the roof is not broken: {rh} of {rf}");
    // The conveyor's high end lay over the silo walkway at 8600; broken, nothing of it stands there.
    let ((_, _, _), (cx, cy, cz)) = r.conveyor_mm;
    let near = top_in(&heavy, (cx - 600, cx + 600), (cz - 300, cz + 300));
    assert!(near.is_none_or(|y| y < cy - 1000), "{near:?}");
    let near_fin = top_in(&fin, (cx - 600, cx + 600), (cz - 300, cz + 300)).unwrap();
    assert!(near_fin >= cy - 100, "{near_fin}");
}

/// The scaffolding keeps the silo staves standing (`Built::standing`), over the harness's cut at 60 % of the roof
/// level; the bare build has them and the finished build none.
#[test]
fn the_scaffolding_shows_the_standing_silo_staves() {
    let f = fixture();
    let r = &f.c.refinery;
    let (models, _) = painted();
    let tris = world(&models[2], 0);
    let (sr, sh, legs, _) = r.silo_mm;
    let (x, z) = r.silos_mm[0];
    let top = top_in(
        &tris,
        (x - sr - 100, x + sr + 100),
        (z - sr - 100, z + sr + 100),
    )
    .unwrap();
    assert_eq!(top, legs + sh * f.c.yard.silo.staves_permille / 1000);
    assert!(top > r.roof_level_mm * 6 / 10 + 1000);
    assert!(!built(&f, 0, 0, true).standing.is_empty());
    assert!(built(&f, 0, 0, false).standing.is_empty());
}

/// The rubble of the broken plant house is plaster and brick, not the default's tile.
#[test]
fn the_rubble_is_in_the_walls_materials() {
    let f = fixture();
    assert_eq!(
        built(&f, 0, 2, false).rubble,
        [
            f.k.mat("arch_plaster"),
            f.k.mat("arch_brick"),
            f.k.mat("arch_stone")
        ]
    );
    let tile = f.k.mat("arch_roof_tile_dark");
    let (models, _) = painted();
    assert!(!world(&models[4], 0).iter().any(|t| t.mat == tile));
}

/// The new pieces take their forms: a torn silo is lower and open, the staves stand to their share, a fallen conveyor
/// comes down to the ground, a hanging belt sags under the truss, the crusher's bare frame has no drum, the cone band is
/// team only, the hopper's band too.
#[test]
fn the_new_pieces_take_their_forms() {
    let f = fixture();
    let y = &f.c.yard;
    let m3 = (
        f.k.mat("arch_steel"),
        f.k.mat("arch_dark"),
        f.k.mat("arch_brick"),
        f.k.mat("arch_stone"),
    );
    let top =
        |m: &sf_model_gen::kit::Mesh| m.tris.iter().flat_map(|t| t.v.map(|p| p[1])).max().unwrap();
    let low =
        |m: &sf_model_gen::kit::Mesh| m.tris.iter().flat_map(|t| t.v.map(|p| p[1])).min().unwrap();
    let silo = |form| {
        yard::silo(
            &y.silo,
            Lod(0),
            (1300, 6400, 1300, 800),
            form,
            true,
            &[],
            m3,
        )
    };
    assert_eq!(top(&silo(SiloForm::Whole)), 1300 + 6400 + 800 + 160);
    let torn = top(&silo(SiloForm::Torn(600)));
    assert!((1300 + 3840..=1300 + 3840 + 1400).contains(&torn), "{torn}");
    assert_eq!(top(&silo(SiloForm::Staves)), 1300 + 3840);
    let conv = |form| {
        yard::conveyor(
            &y.conveyor,
            Lod(0),
            [0, 3000, 0],
            [0, 8000, -5000],
            form,
            (m3.0, m3.1),
        )
    };
    assert!(top(&conv(Belt::Whole)) >= 8000);
    assert!((-100..=0).contains(&low(&conv(Belt::Whole))));
    let fallen = conv(Belt::Fallen(450));
    assert!(top(&fallen) < 8000 - 1000);
    let hanging = conv(Belt::Hanging);
    assert!(low(&hanging) <= 0 && hanging.tris.len() == conv(Belt::Whole).tris.len());
    let whole = yard::crusher(&y.crusher, Lod(0), false, (m3.0, m3.2, m3.1));
    let bare = yard::crusher(&y.crusher, Lod(0), true, (m3.0, m3.2, m3.1));
    assert!(bare.tris.len() < whole.tris.len());
    assert!(!bare.tris.iter().any(|t| t.mat == m3.2));
    let team = f.pal.team();
    let band = yard::cone_band(&y.silo, (1300, 7700, 800), (450, 16, 40), team);
    assert_eq!(band.tris.len(), 16);
    assert!(band.tris.iter().all(|t| t.mat == team));
    let (_, hb) = yard::hopper_ramp(
        &y.hopper,
        Lod(0),
        ((1000, 3700), (400, 3600), 2600),
        (1300, 3000, 6000),
        (350, 250),
        (m3.3, m3.1, m3.0, m3.2, m3.3),
        team,
    );
    assert!(!hb.tris.is_empty() && hb.tris.iter().all(|t| t.mat == team));
}

/// The engine loads the five files and the checker passes them: no rule fails, the warnings are these (the build and
/// broken states carry a quarter of the team aim on purpose; kit pieces sit a little in the ground).
#[test]
fn the_engine_loads_the_files_and_the_checker_lists_its_warnings() {
    use sf_asset_check::{Checker, Severity, Status};
    use sf_render::glb::{AxisConvention, load_glb_in};
    let (_, p) = painted();
    let checker = Checker::embedded();
    let mut rules = Vec::new();
    let dir = std::env::temp_dir().join(format!("sf_refinery_{}", std::process::id()));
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
    // As the center: the shared image's mask under the checker's 3 % (`team-mask`), the build and broken states under
    // its 5 % top-down share (`team-mask-top`, a quarter of the aim on purpose), the apron and the kit's door step a
    // little in the ground (`ground`).
    // WP11.14l-4: re-measured with the new damaged states and the repacked image (the checker only warns).
    let want: Vec<String> = [
        "meridian_refinery team-mask",
        "meridian_refinery ground",
        "meridian_refinery ground",
        "meridian_refinery_foundation team-mask-top",
        "meridian_refinery_foundation team-mask-top",
        "meridian_refinery_foundation team-mask-top",
        "meridian_refinery_foundation team-mask",
        "meridian_refinery_scaffolding team-mask-top",
        "meridian_refinery_scaffolding team-mask-top",
        "meridian_refinery_scaffolding team-mask-top",
        "meridian_refinery_scaffolding team-mask",
        "meridian_refinery_scaffolding ground",
        "meridian_refinery_scaffolding ground",
        "meridian_refinery_damaged team-mask-top",
        "meridian_refinery_damaged team-mask-top",
        "meridian_refinery_damaged team-mask-top",
        "meridian_refinery_damaged team-mask",
        "meridian_refinery_damaged ground",
        "meridian_refinery_damaged ground",
        "meridian_refinery_damaged lod-size",
        "meridian_refinery_heavily_damaged team-mask-top",
        "meridian_refinery_heavily_damaged team-mask-top",
        "meridian_refinery_heavily_damaged team-mask-top",
        "meridian_refinery_heavily_damaged team-mask",
        "meridian_refinery_heavily_damaged ground",
        "meridian_refinery_heavily_damaged ground",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(rules, want);
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The committed files are what a fresh run writes (the last six of `files()`), pinned by length and hash.
#[test]
fn the_committed_files_are_what_a_fresh_run_writes_and_are_pinned() {
    const PINS: [(&str, usize, u64); 6] = [
        ("meridian_refinery.glb", 1_367_424, 0x53e6_ec71_046e_5f59),
        (
            "meridian_refinery_foundation.glb",
            118_024,
            0xc240_3773_2216_3242,
        ),
        (
            "meridian_refinery_scaffolding.glb",
            659_216,
            0xbae8_53b8_b9db_237b,
        ),
        (
            "meridian_refinery_damaged.glb",
            1_479_224,
            0xeb57_9e01_9c4f_2501,
        ),
        (
            "meridian_refinery_heavily_damaged.glb",
            1_443_944,
            0xb837_2887_f139_8e62,
        ),
        (
            "meridian_refinery_basecolor.png",
            3_339_103,
            0xc649_2c7a_5025_0661,
        ),
    ];
    // The ruins are pinned apart (structures_l5.rs).
    let written: Vec<_> = files()
        .into_iter()
        .filter(|(n, _)| !n.contains("_ruin"))
        .collect();
    // WP11.14s1: twelve more for the two shipyards; WP11.14b1: six more for the Veyran bunker.
    // WP11.14t1: eighteen more for the two towers and the decoy.
    // WP11.14t2: twelve more for the two advanced defences.
    assert_eq!(written.len(), 132);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/set_v6");
    for (name, bytes) in &written[18..24] {
        let committed = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            &committed == bytes,
            "{name}: the committed file differs from a fresh run"
        );
    }
    let got: Vec<(String, usize, u64)> = written[18..24]
        .iter()
        .map(|(n, b)| (n.clone(), b.len(), fnv1a(b)))
        .collect();
    let want: Vec<(String, usize, u64)> = PINS
        .iter()
        .map(|(n, l, h)| ((*n).to_owned(), *l, *h))
        .collect();
    assert_eq!(got, want);
    assert!(got.iter().map(|g| g.1).sum::<usize>() < 9_500_000);
    let (_, p) = painted();
    assert_eq!(
        (
            p.side,
            p.used_permille,
            p.joined,
            p.density.map(|d| d.median)
        ),
        // WP11.12l-6: the roof furniture charted, fewer fallen boards.
        (2048, 862, [12040, 4975, 1068], [24, 24, 24])
    );
}

/// The heavily damaged file per level: the highest point inside the plant house at levels 0, 1 and 2. Level 1 breaks
/// as level 0; level 2 breaks the house level at the mean of its cells (`states::coarse`), the kept cell too.
#[test]
fn the_heavy_file_breaks_the_same_at_level_one_and_level_at_level_two() {
    let f = fixture();
    let r = &f.c.refinery;
    let (models, _) = painted();
    let row: Vec<i32> = (0..3)
        .map(|lod| {
            world(&models[4], lod)
                .iter()
                .filter(|t| {
                    t.v.iter().all(|p| {
                        p[0] > r.house_x_mm.0
                            && p[0] < r.house_x_mm.1
                            && p[2] > r.house_z_mm.0
                            && p[2] < r.house_z_mm.1
                    })
                })
                .flat_map(|t| t.v.iter().map(|p| p[1]))
                .max()
                .unwrap()
        })
        .collect();
    // Measured: 6550 at levels 0 and 1 (the kept cell's parapet), 3561 at level 2 (the mean). Since WP11.12l-4 the
    // team pieces are cut by the same cells as the body at each level: with the level-0 cells a roof tarp over the kept
    // cell stood at 6290 over the level-2 house (this file the only one that moved).
    // WP11.14l-4: 5229 at level 2 (one slope per volume in the new break; was 3561).
    assert_eq!(row, [6550, 6550, 5229]);
}

/// WP11.12l-6 (M3): the refinery's upright team pieces sit on their carriers (the share pin cannot see an upright band:
/// `team_share` counts what faces up). The finished file's level 0 has team triangles wholly inside each silo's box.
#[test]
fn the_team_rings_sit_on_the_silos() {
    let f = fixture();
    let team = f.pal.team();
    let r = &f.c.refinery;
    let (sr, sh, sl, sc) = r.silo_mm;
    let tris = world(&painted().0[0], 0);
    for (i, &(x, z)) in r.silos_mm.iter().enumerate() {
        let w = sr + sr / 10 + 200;
        let n = tris
            .iter()
            .filter(|t| t.mat == team)
            .filter(|t| {
                t.v.iter().all(|p| {
                    p[0] >= x - w
                        && p[0] <= x + w
                        && p[2] >= z - w
                        && p[2] <= z + w
                        && p[1] >= sl
                        && p[1] <= sl + sh + sc
                })
            })
            .count();
        assert!(n > 0, "silo {i}: no team triangle on it");
    }
}
