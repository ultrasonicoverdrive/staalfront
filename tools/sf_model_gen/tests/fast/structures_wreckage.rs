//! How the damaged and the heavily damaged state of a structure break (WP11.14l-4, `docs/rules/structures_v6.md`): on
//! the barracks (two timber huts) and the construction center (a house and a flat annex).

use sf_model_gen::kit::{Lod, Mat, Mesh, Tri};
use sf_model_gen::v6::kit::arch_config::ArchConfig;
use sf_model_gen::v6::kit::plain_box;
use sf_model_gen::v6::structures::geom::{
    Plane, bounds, centroid, clip_capped, shade_of, team_share,
};
use sf_model_gen::v6::structures::ruin::surface_at;
use sf_model_gen::v6::structures::states::{
    Setup, State, breach_cells, break_cells, break_height, level, spots,
};
use sf_model_gen::v6::structures::yard::{SiloForm, silo, torn_floor};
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
        self.built_at(set, wear, Lod(0))
    }

    fn built_at(&self, set: &Setup, wear: u8, lod: Lod) -> Built {
        (set.s.build)(&Ctx {
            k: &self.k,
            c: &self.c,
            pal: &self.pal,
            lod,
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
        for cells in [break_cells(&set), breach_cells(&set, Lod(0))] {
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
        let cells = break_cells(&set);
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
        let cells = break_cells(&set);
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

/// Every state of every structure fits the budget of buildings.
#[test]
fn the_broken_states_fit_the_budget() {
    let f = fixture();
    for set in f.all() {
        for state in [State::Finished, State::Damaged, State::Heavy] {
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

const UNCHANGED: [(&str, u64); 22] = [
    ("meridian_construction_center", 0xefa934fdbb0bfe6e),
    ("meridian_vehicle_factory", 0xde10d8626bcb0649),
    ("meridian_barracks", 0x81b42858512720d1),
    ("meridian_refinery", 0x1654fe7b78b8fad0),
    ("meridian_power_plant", 0xb0118c7ffef60260),
    ("meridian_radar", 0xe8ce6c553201075a),
    ("meridian_ore_silo", 0x4364a4ce09c88ac5),
    // WP11.14v8: the power plant and barracks recipes changed on purpose (windows, lamps, yard detail); no other
    // entry moved.
    // WP11.14v1: new with the Veyran power plant; the seven above did not move.
    ("veyran_power_plant", 0x396f5fd8d4dac550),
    // WP11.14v2: new with the Veyran barracks; the eight above did not move.
    ("veyran_barracks", 0x1c9fc01f798e7ff1),
    // WP11.14v3: new with the Veyran refinery; the nine above did not move.
    ("veyran_refinery", 0xbdb2864997c7bf25),
    // WP11.14v5: new with the Veyran construction center; the ten above did not move.
    ("veyran_construction_center", 0x6f39fcb6c7a559e8),
    // WP11.14v4: new with the Veyran vehicle factory; the eleven above did not move.
    ("veyran_vehicle_factory", 0x20eeffe3f9e3bb96),
    // WP11.14v6: new with the Veyran radar; the twelve above did not move.
    ("veyran_radar", 0x9a19f6faf05a86be),
    // WP11.14v7: new with the Veyran ore silo; the thirteen above did not move.
    ("veyran_ore_silo", 0xe358e2a900cd127f),
    // WP11.14s1: new with the two shipyards; the fourteen above did not move.
    ("meridian_shipyard", 0xed1f26f0fe6c8ff2),
    ("veyran_shipyard", 0x674987de85e92820),
    // WP11.14b1: new with the Veyran bunker; the sixteen above did not move.
    ("veyran_fortified_bunker", 0x82581597bb0d1791),
    // WP11.14t1: new with the two towers and the decoy; the seventeen above did not move.
    ("meridian_defence_tower", 0xaefff20169bae5f5),
    ("veyran_defence_tower", 0x55e33e2fad52a139),
    ("meridian_decoy_emplacement", 0xaefff20169bae5f5),
    // WP11.14t2: the two advanced defences; the twenty above did not move.
    ("meridian_advanced_defences", 0xae2ba0070288cf99),
    ("veyran_advanced_defences", 0xe00433ff96a9ddec),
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

/// The connected pieces of `m`: triangles that share a corner.
fn pieces(m: &Mesh) -> Vec<Mesh> {
    let mut id: std::collections::BTreeMap<[i32; 3], usize> = std::collections::BTreeMap::new();
    let mut root: Vec<usize> = (0..m.tris.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for (i, t) in m.tris.iter().enumerate() {
        for v in t.v {
            let j = *id.entry(v).or_insert(i);
            let (a, b) = (find(&mut root, i), find(&mut root, j));
            root[a] = b;
        }
    }
    let mut out: std::collections::BTreeMap<usize, Mesh> = std::collections::BTreeMap::new();
    for (i, t) in m.tris.iter().enumerate() {
        out.entry(find(&mut root, i)).or_default().tris.push(*t);
    }
    out.into_values().collect()
}

/// The corner blown out of the damaged state slices nothing that stands on a roof or before a wall: the dish, the radome
/// and the flag poles are there whole, or gone where the roof under their foot is.
#[test]
fn no_fixture_is_sliced_by_the_breach() {
    let f = fixture();
    let mut kept = Vec::new();
    for set in f.all() {
        for lod in 0..2 {
            let b = f.built_at(&set, 1, Lod(lod));
            let (body, _) = level(&set, State::Damaged, Lod(lod));
            for (foot, part) in &b.fixtures {
                let all = &b.body.tris[part.clone()];
                assert!(all.len() >= 8, "{}: {part:?}", set.s.stem());
                let there = |t: &&Tri| body.tris.iter().any(|u| u.v == t.v && u.mat == t.mat);
                let n = all.iter().filter(there).count();
                assert!(
                    n == 0 || n == all.len(),
                    "{} LOD{lod}: {n} of {} at {foot:?}",
                    set.s.stem(),
                    all.len()
                );
                // Nor does a sliced copy stand in the whole one.
                let part_of = |t: &&Tri| all.iter().any(|u| u.v == t.v && u.mat == t.mat);
                assert!(body.tris.iter().filter(part_of).count() <= all.len());
                if n > 0 && lod == 0 {
                    kept.push((set.s.stem(), all.len()));
                }
            }
        }
    }
    println!("{kept:?}");
    let radar = kept.iter().filter(|k| k.0 == "meridian_radar");
    assert_eq!(radar.count(), 3, "the dish, the radome, the flag: {kept:?}");
    assert!(kept.iter().any(|k| k.1 > 100), "no whole dish: {kept:?}");
}

/// A torn silo ends in one closed ragged rim: nothing loose stands over it, its teeth are uneven in width and height and
/// one side is torn deeper than the other.
#[test]
fn a_torn_silo_has_one_uneven_rim() {
    let f = fixture();
    let (c, s) = (&f.c, &f.c.yard.silo);
    let m = |n: &str| f.pal.mat(n);
    let mats = (
        m("st_concrete"),
        m("st_olive_dark"),
        m("arch_steel"),
        m("arch_dark"),
    );
    let torn = [
        ("refinery", c.refinery.silo_mm, c.refinery.torn_permille),
        ("ore_silo", c.ore_silo.silo_mm, c.ore_silo.torn_permille),
        (
            "power_plant",
            (
                c.power_plant.tank_mm.0,
                c.power_plant.tank_mm.1,
                c.power_plant.tank_mm.2,
                0,
            ),
            c.power_plant.torn_tank.1,
        ),
    ];
    for (name, size, keep) in torn {
        for lod in 0..2 {
            let form = SiloForm::Torn(keep);
            let body = silo(s, Lod(lod), size, form, false, &[], mats);
            let (r, h, legs, _) = size;
            let top = legs + h * keep / 1000;
            let wall = |p: &[i32; 3]| {
                p[1] > legs && f64::from(p[0]).hypot(f64::from(p[2])) > f64::from(r) * 0.85
            };
            let foot = body
                .tris
                .iter()
                .flat_map(|t| t.v)
                .filter(wall)
                .map(|p| p[1]);
            let foot = foot
                .filter(|&y| y > torn_floor(s, h, legs, keep))
                .min()
                .unwrap();
            let over: Vec<Mesh> = pieces(&body)
                .into_iter()
                .filter(|p| bounds(&p.tris).1[1] > foot)
                .collect();
            assert_eq!(over.len(), 1, "{name} LOD{lod}: loose pieces on the rim");
            // Its points round the silo, from angle to angle.
            let mut rim: Vec<(i64, i32)> = over[0]
                .tris
                .iter()
                .flat_map(|t| t.v)
                .filter(|p| p[1] > foot)
                .map(|p| {
                    let a = f64::from(p[2]).atan2(f64::from(p[0])).to_degrees() * 100.0;
                    (a.round() as i64, p[1])
                })
                .collect();
            rim.sort_unstable();
            rim.dedup();
            let n = rim.len();
            let gap = |i: usize| (rim[(i + 1) % n].0 - rim[i].0).rem_euclid(36_000);
            assert!((0..n).all(|i| gap(i) < 5000), "{name} LOD{lod}: open rim");
            let tips: Vec<(i64, i32)> = (0..n)
                .filter(|&i| rim[i].1 > rim[(i + n - 1) % n].1 && rim[i].1 > rim[(i + 1) % n].1)
                .map(|i| rim[i])
                .collect();
            let gaps: Vec<i64> = (0..tips.len())
                .map(|i| (tips[(i + 1) % tips.len()].0 - tips[i].0).rem_euclid(36_000))
                .collect();
            let far = |v: &[i64]| (*v.iter().min().unwrap(), *v.iter().max().unwrap());
            // A ladder up the front ends at the lip, not in the air over it.
            let climbed = silo(s, Lod(lod), size, form, true, &[], mats);
            let lip = rim.iter().min_by_key(|p| (p.0 - 9000).abs()).unwrap().1;
            let ladder = climbed.tris[body.tris.len()..].iter().flat_map(|t| t.v);
            assert!(
                ladder.map(|p| p[1]).max().is_none_or(|y| y <= lip + 5),
                "{name}: the ladder stands over the lip at {lip}"
            );
            println!("{name} LOD{lod}: tips {tips:?} gaps {gaps:?} top {top}");
            assert!(
                tips.len() >= if lod == 0 { 7 } else { 3 },
                "{name}: {tips:?}"
            );
            let (least, most) = far(&gaps);
            assert!(most * 2 >= least * 3, "{name} LOD{lod}: regular {gaps:?}");
            if lod == 0 {
                // Not only where the deep side swallows a tooth: the middle half of the gaps differs by a quarter.
                let mut v = gaps.clone();
                v.sort_unstable();
                let (a, b) = (v[v.len() / 4], v[v.len() * 3 / 4]);
                assert!(b * 4 >= a * 5, "{name}: regular {gaps:?}");
            }
            let ys: Vec<i32> = rim.iter().map(|p| p.1).collect();
            let (low, high) = (*ys.iter().min().unwrap(), *ys.iter().max().unwrap());
            assert!(
                high >= top && high <= top + s.tooth_mm,
                "{name}: {high}, {top}"
            );
            // The torn side (`dip_at`) lies deeper than the opposite one, by more than half the tear.
            let side = |at: i32| {
                let mid = i64::from(at) * 36_000 / 64;
                let v: Vec<i32> = rim
                    .iter()
                    .filter(|p| (p.0 - mid + 18_000).rem_euclid(36_000).abs_diff(18_000) < 4000)
                    .map(|p| p.1)
                    .collect();
                v.iter().sum::<i32>() / v.len() as i32
            };
            let deep = side(s.rim.dip_at + 32) - side(s.rim.dip_at);
            assert!(
                deep > 600 && low < top - 400,
                "{name} LOD{lod}: {deep}, {low}"
            );
        }
    }
}

/// Broken walls of masonry and of planks end in teeth: corners of the wall's own material stand over the break, on the
/// walls only.
#[test]
fn broken_walls_have_teeth() {
    let f = fixture();
    let [barracks, center] = f.both();
    let planks: &[&str] = &["arch_planks", "arch_planks_old"];
    let stone: &[&str] = &[
        "arch_brick",
        "arch_plaster",
        "arch_plaster_dark",
        "arch_stone",
    ];
    for (set, mats, least) in [(barracks, planks, 150), (center, stone, 90)] {
        let mats: Vec<Mat> = mats.iter().map(|n| f.pal.mat(n)).collect();
        let b = f.built(&set, 0);
        let vols = b.volumes;
        let thick = b.frames.iter().map(|f| f.wall).max().unwrap() + 20;
        let cells = break_cells(&set);
        let (body, _) = level(&set, State::Heavy, Lod(0));
        let mut spots = std::collections::BTreeSet::new();
        for t in body.tris.iter().filter(|t| mats.contains(&t.mat)) {
            for p in t.v {
                let Some(h) = break_height(&cells, &vols, p) else {
                    continue;
                };
                // Over the break and inside the walls' own ground (the kept roof and its trim lie elsewhere).
                let on_wall = vols.iter().any(|(lo, hi)| {
                    let within = [0, 2].iter().all(|&k| p[k] >= lo[k] && p[k] <= hi[k]);
                    let deep = [0, 2]
                        .iter()
                        .all(|&k| p[k] > lo[k] + thick && p[k] < hi[k] - thick);
                    within && !deep
                });
                if on_wall && p[1] > h + least && p[1] < h + 700 {
                    spots.insert(p);
                }
            }
        }
        println!("{}: {} corners", set.s.stem(), spots.len());
        assert!(spots.len() >= 16, "{}: {}", set.s.stem(), spots.len());
    }
}

/// The rusty roof sheets of the broken barracks lean and hang at both huts, each a bent sheet seen from both sides; no
/// other building has any.
#[test]
fn roof_sheets_lie_only_round_the_barracks() {
    let f = fixture();
    let sheet = f.pal.mat("arch_corrugated");
    for set in f.all() {
        for lod in 0..3 {
            let (body, _) = level(&set, State::Heavy, Lod(lod));
            let own = f.built_at(&set, 2, Lod(lod)).body;
            let had = |t: &&Tri| own.tris.iter().any(|u| u.v == t.v);
            // Steep or leaning sheets that are not the recipe's own and are drawn from both sides.
            let mine: Vec<&Tri> = body
                .tris
                .iter()
                .filter(|t| t.mat == sheet && !had(t))
                .collect();
            let both = |t: &&&Tri| {
                let mut v = t.v;
                v.sort_unstable();
                let other = |u: &&Tri| {
                    let mut w = u.v;
                    w.sort_unstable();
                    v == w
                };
                mine.iter().filter(|u| other(u)).count() == 2
            };
            let loose: Vec<&&Tri> = mine.iter().filter(both).collect();
            if set.s.stem() != "meridian_barracks" {
                assert!(
                    loose.is_empty(),
                    "{} LOD{lod}: {}",
                    set.s.stem(),
                    loose.len()
                );
                continue;
            }
            // Eight triangles a sheet, as many on either hut.
            let w = f.c.states.wreckage.sheets;
            let n = [w.0, w.1, w.2][usize::from(lod)] as usize;
            let left = loose.iter().filter(|t| centroid(t)[0] < 0).count();
            println!("LOD{lod}: {left} and {}", loose.len() - left);
            assert!(
                left >= 4 * n && loose.len() - left >= 4 * n,
                "LOD{lod}: {left} of {}",
                loose.len()
            );
        }
    }
}

/// The barracks are timber: broken, they leave planks and beams in earth, no brick, concrete or brick dust; a brick
/// house leaves its dust.
#[test]
fn a_timber_building_leaves_no_brick() {
    let f = fixture();
    let of = |m: &Mesh, n: &str| m.tris.iter().filter(|t| t.mat == f.pal.mat(n)).count();
    let masonry = ["ruin_brick", "ruin_concrete", "ruin_rubble", "arch_brick"];
    let [barracks, center] = f.both();
    for lod in 0..3 {
        let (body, _) = level(&barracks, State::Heavy, Lod(lod));
        let own = f.built_at(&barracks, 2, Lod(lod)).body;
        for n in masonry {
            assert!(of(&body, n) <= of(&own, n), "LOD{lod}: {n}");
        }
        let (body, _) = level(&center, State::Heavy, Lod(lod));
        assert!(of(&body, "ruin_rubble") > 0, "LOD{lod}: no dust");
    }
    // Its heap is `wreckage.timber` with its beams, not `wreckage.heavy`: only the first changes it.
    let count = |change: &dyn Fn(&mut Config)| {
        let mut c = f.c.clone();
        change(&mut c);
        let set = Setup { c: &c, ..barracks };
        level(&set, State::Heavy, Lod(0)).0.tris.len()
    };
    let shipped = count(&|_| {});
    assert_eq!(
        count(&|c| c.states.wreckage.heavy.lumps = (0, 0, 0)),
        shipped
    );
    let beams = shipped - count(&|c| c.states.wreckage.timber.timber = (0, 0, 0));
    assert!(beams >= 200, "{beams} triangles of beams");
}

/// The first hit of a ray from `p` along `k` (0 x, 1 y, 2 z) towards `s`, in millimetres.
fn hit(m: &Mesh, p: [i32; 3], k: usize, s: i32) -> Option<i32> {
    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
    let turned: Vec<Tri> = m
        .tris
        .iter()
        .map(|t| Tri {
            v: t.v.map(|q| [q[a], -s * q[k], q[b]]),
            ..*t
        })
        .filter(|t| t.v.iter().any(|q| q[1] < -s * p[k]))
        .collect();
    // The nearest hit is the highest surface under the turned point.
    turned
        .iter()
        .filter_map(|t| surface_at(std::slice::from_ref(t), p[a], p[b]))
        .filter(|&y| y <= -s * p[k])
        .max()
        .map(|y| -s * p[k] - y)
}

/// The smoke and the fire of every damaged state come out of something: not inside a wall, not under rubble or a roof,
/// not in the open air; and they stand at the same place at every level.
#[test]
fn smoke_and_fire_stand_on_the_wreck() {
    let f = fixture();
    let mut bad = Vec::new();
    for set in f.all() {
        for state in [State::Damaged, State::Heavy] {
            let (body, anchors) = level(&set, state, Lod(0));
            for lod in 1..3 {
                assert_eq!(level(&set, state, Lod(lod)).1, anchors, "{}", set.s.stem());
            }
            for (name, p) in &anchors {
                if !name.starts_with("fx_smoke") && !name.starts_with("fx_fire") {
                    continue;
                }
                let up = hit(&body, *p, 1, 1);
                let down = hit(&body, *p, 1, -1);
                let side = [(0, 1), (0, -1), (2, 1), (2, -1)].map(|(k, s)| hit(&body, *p, k, s));
                let near = |d: Option<i32>, r: i32| d.is_some_and(|d| d <= r);
                // On a face (0) is not inside a wall, nor is a gap open to the sky.
                let wall = |d: Option<i32>| d.is_some_and(|d| d > 5 && d <= 450);
                let walled = up.is_some()
                    && (wall(side[0]) && wall(side[1]) || wall(side[2]) && wall(side[3]));
                let floats = !near(down, 700) && !side.iter().any(|&d| near(d, 300));
                println!(
                    "{} {state:?} {name} {p:?} up {up:?} down {down:?} side {side:?}",
                    set.s.stem()
                );
                if walled || near(up, 1500) || floats {
                    bad.push(format!(
                        "{} {state:?} {name} {p:?}: walled {walled}, up {up:?}, floats {floats}",
                        set.s.stem()
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
