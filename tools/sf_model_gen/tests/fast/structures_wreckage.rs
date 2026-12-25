//! How the damaged and the heavily damaged state of a structure break (WP11.14l-4, `docs/rules/structures_v6.md`): on
//! the barracks (two timber huts) and the construction center (a house and a flat annex).

use sf_model_gen::kit::{Lod, Mat, Mesh, Tri};
use sf_model_gen::v6::kit::arch_config::ArchConfig;
use sf_model_gen::v6::kit::plain_box;
use sf_model_gen::v6::structures::geom::{
    Plane, bounds, centroid, clip_capped, shade_of, team_share,
};
use sf_model_gen::v6::structures::states::{
    Setup, State, breach_cells, break_cells, break_height, level, spots,
};
use sf_model_gen::v6::structures::{
    Built, Config, Ctx, Palette, SET, barracks::BARRACKS, construction_center::CONSTRUCTION_CENTER,
};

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

impl Fixture {
    fn both(&self) -> [Setup<'_>; 2] {
        [&BARRACKS, &CONSTRUCTION_CENTER].map(|s| Setup {
            k: &self.k,
            c: &self.c,
            pal: &self.pal,
            s,
        })
    }

    fn all(&self) -> Vec<Setup<'_>> {
        SET.iter()
            .map(|s| Setup {
                k: &self.k,
                c: &self.c,
                pal: &self.pal,
                s,
            })
            .collect()
    }

    fn built(&self, set: &Setup, wear: u8) -> Built {
        (set.s.build)(&Ctx {
            k: &self.k,
            c: &self.c,
            pal: &self.pal,
            lod: Lod(0),
            wear,
            bare: false,
        })
    }
}

/// Every wall breaks off in slants that meet on the cell lines: no level step, no wall end left open.
#[test]
fn the_break_slants_and_has_no_steps() {
    let f = fixture();
    for set in f.both() {
        let vols = f.built(&set, 0).volumes;
        for cells in [break_cells(&set, false), breach_cells(&set, Lod(0))] {
            for c in &cells {
                let Some(cut) = c.cut else { continue };
                // At least 5 cm a metre along the wall or across it.
                assert!(cut.n[0].abs().max(cut.n[2].abs()) >= 50, "{c:?} is level");
                for d in cells.iter().filter(|d| d.vol == c.vol && d.cut.is_some()) {
                    for (x, z) in [(c.hi[0], c.lo[1]), (c.lo[0], c.hi[1]), (c.hi[0], c.hi[1])] {
                        let on = |k: usize, v: i32| v == d.lo[k] || v == d.hi[k];
                        if on(0, x) && on(1, z) {
                            let other = d.cut.unwrap().height_at(x, z);
                            let step = (cut.height_at(x, z) - other).abs();
                            assert!(step <= 20, "{}: a step of {step} at {x},{z}", set.s.stem());
                        }
                    }
                }
            }
            // The teeth: along the front of the first volume the break rises and falls by half a metre and more.
            let (lo, hi) = vols[0];
            let heights: Vec<i32> = (0..=40)
                .filter_map(|i| {
                    let along = |k: usize| lo[k] + (hi[k] - lo[k]) * i / 40;
                    let p = if hi[0] - lo[0] > hi[2] - lo[2] {
                        [along(0), 0, hi[2] - 1]
                    } else {
                        [lo[0], 0, along(2)]
                    };
                    break_height(&cells, &vols, p)
                })
                .collect();
            let range = heights.iter().max().unwrap() - heights.iter().min().unwrap();
            assert!(range > 500, "{}: {heights:?}", set.s.stem());
        }
    }
}

/// The tops of the broken walls in the model itself lie slanted.
#[test]
fn the_wall_tops_of_the_heavy_model_are_not_level() {
    let f = fixture();
    let [barracks, center] = f.both();
    for (set, wall) in [(barracks, "arch_planks"), (center, "arch_plaster")] {
        let wall = f.pal.mat(wall);
        let (body, _) = level(&set, State::Heavy, Lod(0));
        let vols = f.built(&set, 0).volumes;
        let cells = break_cells(&set, false);
        // The caps: faces of the wall's material that lie in the break.
        let caps: Vec<&Tri> = body
            .tris
            .iter()
            .filter(|t| {
                t.mat == wall
                    && t.normal()[1] > 0
                    && t.v.iter().all(|&p| {
                        break_height(&cells, &vols, p).is_some_and(|h| (h - p[1]).abs() < 30)
                    })
            })
            .collect();
        let level = caps.iter().filter(|t| {
            let y = t.v.map(|p| p[1]);
            y[0] == y[1] && y[1] == y[2]
        });
        let level = level.count();
        assert!(caps.len() >= 20, "{}: {} caps", set.s.stem(), caps.len());
        assert!(level * 10 < caps.len(), "{level} of {} level", caps.len());
    }
}

/// A slanted cut closes a wall as a level one does: a strip on its outside and its ends, lying in the plane.
#[test]
fn a_slanted_cut_is_closed() {
    let wall = plain_box([-2000, 0, 800], [2000, 3000, 1200], Mat(0));
    let plane = Plane::slant(1500, 300, 150);
    let c = clip_capped(&wall, plane, &[[0, 0, 0]], 400, 1000);
    assert_eq!(c.caps, 6);
    // From above the whole top is closed: the strip of the outer face covers the wall's thickness.
    for x in (-1900..=1900).step_by(200) {
        for z in [820, 1000, 1180] {
            let y = sf_model_gen::v6::structures::ruin::surface_at(&c.mesh.tris, x, z);
            let want = plane.height_at(x, z);
            assert!(
                y.is_some_and(|y| (y - want).abs() <= 3),
                "{x},{z}: {y:?}, {want}"
            );
        }
    }
}

/// No player colour lies on the rubble inside a broken building, and what still stands shows it.
#[test]
fn no_team_boards_lie_on_the_heaps() {
    let f = fixture();
    let team = f.pal.team();
    for set in f.both() {
        let vols = f.built(&set, 0).volumes;
        let cells = break_cells(&set, false);
        for lod in 0..3 {
            let (body, _) = level(&set, State::Heavy, Lod(lod));
            let teamed: Vec<&Tri> = body.tris.iter().filter(|t| t.mat == team).collect();
            assert!(!teamed.is_empty(), "{} LOD{lod}: no owner", set.s.stem());
            for t in teamed {
                let p = centroid(t);
                let inside = vols.iter().any(|(lo, hi)| {
                    [0, 2]
                        .iter()
                        .all(|&k| p[k] > lo[k] + 100 && p[k] < hi[k] - 100)
                });
                // A tarp on the roof that is kept is the only thing inside a volume's box.
                let kept = break_height(&cells, &vols, p).is_none();
                assert!(
                    !inside || kept,
                    "{} LOD{lod}: a board at {p:?}",
                    set.s.stem()
                );
            }
        }
    }
}

/// Brick and concrete stay readable: no texel is darker than half and no loose piece darker than 0.6.
#[test]
fn soot_never_goes_under_its_floor() {
    let f = fixture();
    for set in f.both() {
        for state in [State::Damaged, State::Heavy] {
            let soot = spots(&set, state);
            let (body, _) = level(&set, state, Lod(0));
            for t in &body.tris {
                let shade = shade_of(&soot, centroid(t));
                assert!(shade >= 500, "{state:?}: {shade}");
                assert!(t.tone >= 600, "{state:?}: tone {}", t.tone);
            }
        }
    }
}

/// The blown-out corner takes nothing of the other volumes: the second hut and the annex keep every triangle.
#[test]
fn the_breach_leaves_the_other_volumes_whole() {
    let f = fixture();
    for set in f.both() {
        let b = f.built(&set, 1);
        let (lo, hi) = b.volumes[1];
        let over = |m: &Mesh, dark: bool| {
            m.tris
                .iter()
                .filter(|t| dark || t.mat != f.pal.mat("arch_dark"))
                .filter(|t| {
                    let p = centroid(t);
                    [0, 2]
                        .iter()
                        .all(|&k| p[k] > lo[k] + 50 && p[k] < hi[k] - 50)
                })
                .count()
        };
        let (body, _) = level(&set, State::Damaged, Lod(0));
        assert!(over(&body, true) >= over(&b.body, false));
    }
}

/// Every state of all seven fits the budget of buildings.
#[test]
fn the_broken_states_fit_the_budget() {
    let f = fixture();
    for set in f.all() {
        for state in [State::Damaged, State::Heavy] {
            for (lod, most) in [(0, 8000), (1, 2400), (2, 500)] {
                let n = level(&set, state, Lod(lod)).0.tris.len();
                assert!(n <= most, "{} {state:?} LOD{lod}: {n}", set.s.stem());
            }
        }
    }
}

fn fnv(m: &Mesh, h: u64) -> u64 {
    let eat = |h: u64, v: i32| {
        v.to_le_bytes()
            .iter()
            .fold(h, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
    };
    m.tris.iter().fold(h, |h, t| {
        let h = t.v.iter().flatten().fold(h, |h, &v| eat(h, v));
        eat(eat(h, t.mat.0.into()), t.tone.into())
    })
}

/// The whole building and the two building stages are what they were before the damaged states changed: every corner,
/// material and tone of every level (the numbers were taken from the code before WP11.14l-4).
#[test]
fn the_whole_and_the_construction_stages_are_unchanged() {
    let f = fixture();
    let got: Vec<(String, u64)> = SET
        .iter()
        .map(|s| {
            let set = Setup {
                k: &f.k,
                c: &f.c,
                pal: &f.pal,
                s,
            };
            let mut h = 0xcbf2_9ce4_8422_2325;
            for state in [State::Finished, State::Foundation, State::Scaffolding] {
                for lod in 0..3 {
                    h = fnv(&level(&set, state, Lod(lod)).0, h);
                }
            }
            (s.stem(), h)
        })
        .collect();
    let want: Vec<(String, u64)> = UNCHANGED.iter().map(|(n, h)| ((*n).into(), *h)).collect();
    assert_eq!(got, want);
}

const UNCHANGED: [(&str, u64); 7] = [
    ("meridian_construction_center", 0xefa934fdbb0bfe6e),
    ("meridian_vehicle_factory", 0xde10d8626bcb0649),
    ("meridian_barracks", 0x81b42858512720d1),
    ("meridian_refinery", 0x1654fe7b78b8fad0),
    ("meridian_power_plant", 0xb0118c7ffef60260),
    ("meridian_radar", 0xe8ce6c553201075a),
    ("meridian_ore_silo", 0x4364a4ce09c88ac5),
];

/// The owner shows in both damaged states of every structure, at every level: at least the floor of the team rules.
#[test]
fn every_broken_state_shows_its_owner() {
    let f = fixture();
    let floor = f.c.team.floor_permille;
    assert_eq!(floor, 2);
    for set in f.all() {
        for state in [State::Damaged, State::Heavy] {
            for lod in 0..3 {
                let (body, _) = level(&set, state, Lod(lod));
                let share = team_share(&body.tris, f.pal.team(), 200);
                assert!(
                    share >= floor,
                    "{} {state:?} LOD{lod}: {share}",
                    set.s.stem()
                );
            }
        }
    }
}

/// Nothing of a broken building lies outside its footprint.
#[test]
fn the_broken_states_stay_in_the_footprint() {
    let f = fixture();
    for set in f.all() {
        let (hx, hz) = set.half();
        for state in [State::Damaged, State::Heavy] {
            for lod in 0..3 {
                let (lo, hi) = bounds(&level(&set, state, Lod(lod)).0.tris);
                assert_eq!(
                    (lo[0], lo[2], hi[0], hi[2]),
                    (-hx, -hz, hx, hz),
                    "{} {state:?} LOD{lod}",
                    set.s.stem()
                );
            }
        }
    }
}

/// The alley between the two broken huts stays open: its middle line has nothing over knee height but the duckboards'
/// ends and the flag pole.
#[test]
fn the_alley_of_the_broken_barracks_stays_open() {
    let f = fixture();
    let [barracks, _] = f.both();
    let vols = f.built(&barracks, 0).volumes;
    let (body, _) = level(&barracks, State::Heavy, Lod(0));
    let x = (vols[0].1[0] + vols[1].0[0]) / 2;
    for z in (-3800..2800).step_by(200) {
        let y = sf_model_gen::v6::structures::ruin::surface_at(&body.tris, x, z).unwrap_or(0);
        assert!(y <= 300, "{y} at {z}");
    }
}

/// The vaults of the factory, the power plant and the radar hut show rusty ribs where they are open, a gable none.
#[test]
fn open_vaults_show_their_ribs() {
    let f = fixture();
    let rust = f.pal.mat("ruin_rust");
    for set in f.all() {
        let vault = f.built(&set, 0).frames.iter().any(|f| f.vault);
        let named = [
            "meridian_vehicle_factory",
            "meridian_power_plant",
            "meridian_radar",
        ]
        .contains(&set.s.stem().as_str());
        assert_eq!(vault, named, "{}", set.s.stem());
        for state in [State::Damaged, State::Heavy] {
            let n = level(&set, state, Lod(0))
                .0
                .tris
                .iter()
                .filter(|t| t.mat == rust)
                .count();
            assert_eq!(n > 0, vault, "{} {state:?}: {n}", set.s.stem());
        }
    }
}
