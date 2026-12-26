//! The cold ruin of a structure (WP11.14l-5, `docs/rules/structures_v6.md`, "The cold ruin"), on the Meridian
//! construction center.

use std::collections::BTreeSet;

use sf_model_gen::kit::{Lod, Mat, P, Tri};
use sf_model_gen::v6::kit::arch_config::ArchConfig;
use sf_model_gen::v6::structures::geom::{bounds, centroid};
use sf_model_gen::v6::structures::remains::{Litter, Remains, paint_ruin, pieces, wall_lines};
use sf_model_gen::v6::structures::ruin::surface_at;
use sf_model_gen::v6::structures::states::{Setup, State, derive, level};
use sf_model_gen::v6::structures::{
    Config, Palette, Structure, barracks::BARRACKS, config::STRUCTURES_RON,
    construction_center::CONSTRUCTION_CENTER, ore_silo::ORE_SILO, power_plant::POWER_PLANT,
    radar::RADAR, refinery::REFINERY, vehicle_factory::VEHICLE_FACTORY,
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

/// The other structures with a yard of their own.
const MORE: [Structure; 6] = [
    BARRACKS,
    VEHICLE_FACTORY,
    POWER_PLANT,
    ORE_SILO,
    RADAR,
    REFINERY,
];

impl Fixture {
    fn of<'a>(&'a self, s: &'a Structure) -> Setup<'a> {
        Setup {
            k: &self.k,
            c: &self.c,
            pal: &self.pal,
            s,
        }
    }

    fn center(&self) -> Setup<'_> {
        Setup {
            k: &self.k,
            c: &self.c,
            pal: &self.pal,
            s: &CONSTRUCTION_CENTER,
        }
    }
}

/// The highest and the lowest share of the roof level a stump may have (8 per cent; the tall fragment 85).
const LIMITS: (i32, i32) = (80, 860);

/// The tops of the stumps in the model itself: the upward faces of the walls' materials over the wall lines.
fn wall_tops(set: &Setup, body: &[Tri]) -> Vec<Tri> {
    let walls = wall_lines(set);
    let mats: BTreeSet<Mat> = walls
        .iter()
        .map(|w| w.mat)
        .chain([set.pal.mat("arch_brick")])
        .collect();
    let on = |p: P| {
        walls.iter().any(|w| {
            let deep = (w.at - p[w.k ^ 2]) * w.sign;
            (0..=400).contains(&deep) && (w.lo..=w.hi).contains(&p[w.k])
        })
    };
    body.iter()
        .filter(|t| mats.contains(&t.mat) && t.normal()[1] > 0 && t.v.iter().all(|&p| on(p)))
        .copied()
        .collect()
}

#[test]
fn the_stumps_are_jagged_and_never_level() {
    let f = fixture();
    let set = f.center();
    let roof = set.roof_level();
    let (body, _) = level(&set, State::Ruin, Lod(0));
    let tops = wall_tops(&set, &body.tris);
    assert!(tops.len() >= 60, "{} faces of wall top", tops.len());
    for t in &tops {
        let y = t.v.map(|p| p[1]);
        assert!(
            y.iter().max() > y.iter().min(),
            "a level top at {:?}",
            centroid(t)
        );
    }
    let ys: Vec<i32> = tops.iter().flat_map(|t| t.v.map(|p| p[1])).collect();
    let (lo, hi) = (*ys.iter().min().unwrap(), *ys.iter().max().unwrap());
    assert!(
        lo >= roof * LIMITS.0 / 1000 / 2 && hi <= roof * LIMITS.1 / 1000,
        "{lo}..{hi} of {roof}"
    );
    // Jagged: along the front of the house the neighbours differ, by half a metre and more in places.
    let front: Vec<_> = pieces(&set, Lod(0))
        .into_iter()
        .filter(|p| p.line.vol == 0 && p.line.k == 0 && p.line.sign > 0)
        .collect();
    let steps = front.windows(2).map(|w| (w[0].h.1 - w[1].h.0).abs());
    assert!(steps.clone().filter(|&s| s > 100).count() >= 4);
    assert!(steps.max().unwrap() > 500);
}

#[test]
fn the_corners_stand_higher_than_the_middles() {
    let f = fixture();
    let set = f.center();
    let roof = set.roof_level();
    for lod in 0..2 {
        let all = pieces(&set, Lod(lod));
        for l in wall_lines(&set).into_iter().filter(|l| l.vol == 0) {
            let mine: Vec<_> = all.iter().filter(|p| p.line == l).collect();
            let (first, last) = (mine[0], mine[mine.len() - 1]);
            assert_eq!((first.a.0, last.a.1), (l.lo, l.hi), "{l:?}");
            for h in [first.h.0, last.h.1] {
                assert!(h >= roof * 350 / 1000, "LOD{lod} {l:?}: a corner of {h}");
            }
            let third = (l.hi - l.lo) / 3;
            let mid: Vec<i32> = mine
                .iter()
                .filter(|p| p.a.0 > l.lo + third && p.a.1 < l.hi - third)
                .map(|p| (p.h.0 + p.h.1) / 2)
                .collect();
            let mean = mid.iter().sum::<i32>() / (mid.len() as i32).max(1);
            assert!(
                mean + 300 < first.h.0.min(last.h.1),
                "LOD{lod} {l:?}: the middle {mean}, the corners {} and {}",
                first.h.0,
                last.h.1
            );
        }
    }
}

/// The outline: one corner stands tall, one half as much, and between the corners the walls lie low.
#[test]
fn one_corner_stands_tall_and_the_rest_is_low() {
    let f = fixture();
    let set = f.center();
    let roof = set.roof_level();
    for lod in 0..3 {
        let top = |x: i32, z: i32| {
            let on = |p: &&sf_model_gen::v6::structures::remains::Piece| {
                p.line.vol == 0 && p.line.k == 0 && p.line.at == z
            };
            let all = pieces(&set, Lod(lod));
            let p = all.iter().filter(on).find(|p| p.a.0 == x || p.a.1 == x);
            p.map(|p| if p.a.0 == x { p.h.0 } else { p.h.1 }).unwrap() * 1000 / roof
        };
        assert!(top(-7400, -7500) >= 840, "LOD{lod}");
        assert!((620..=650).contains(&top(1800, -7500)), "LOD{lod}");
        assert!(
            top(-7400, -2100) <= 480 && top(1800, -2100) <= 480,
            "LOD{lod}"
        );
    }
}

/// The stumps stand on the lines of the finished walls: its outer faces, the annex without the wall it leans on.
#[test]
fn the_stumps_stand_where_the_walls_stood() {
    let f = fixture();
    let set = f.center();
    let volumes = set.finished().volumes;
    let lines = wall_lines(&set);
    assert_eq!(
        [0, 1].map(|v| lines.iter().filter(|l| l.vol == v).count()),
        [4, 3]
    );
    for l in &lines {
        let (lo, hi) = volumes[l.vol];
        let edge = if l.sign > 0 { hi } else { lo }[l.k ^ 2];
        assert_eq!(l.at, edge, "{l:?}");
    }
    // The door is a gap, a ground-floor window a notch down to its sill (900).
    let c = &f.c.construction_center;
    let (door, x) = (c.house.door_x_mm, c.house.at_mm.0);
    let all = pieces(&set, Lod(0));
    let front = |at: i32| {
        all.iter().find(|p| {
            p.line.vol == 0 && p.line.k == 0 && p.line.sign > 0 && (p.a.0..p.a.1).contains(&at)
        })
    };
    assert!(front(door).is_none());
    let sill = f.k.d("window.sill");
    for (wx, floor, _) in &c.detail.front_windows {
        if *floor == 0 {
            let p = front(x + wx).expect("a sill");
            assert!(p.h.0.max(p.h.1) <= sill + 60, "{p:?}");
        }
    }
}

#[test]
fn a_ruin_has_no_player_colour() {
    let f = fixture();
    let set = f.center();
    let team = f.pal.team();
    let m = derive(&set, State::Ruin);
    assert_eq!(m.stem, "meridian_construction_center_ruin");
    for (lod, nodes) in m.lods.iter().enumerate() {
        let n = nodes.world_tris().iter().filter(|t| t.mat == team).count();
        assert_eq!(n, 0, "LOD{lod}");
    }
    let mut small = f.c.clone();
    small.remains.side = 256;
    let set = Setup { c: &small, ..set };
    let (_, p) = paint_ruin(&set);
    assert_eq!(
        p.png_name,
        "meridian_construction_center_ruin_basecolor.png"
    );
    let mut r = png::Decoder::new(std::io::Cursor::new(&p.png))
        .read_info()
        .unwrap();
    let mut px = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut px).unwrap();
    // A team texel is one with alpha 0; an image without an alpha channel has none.
    if info.color_type == png::ColorType::Rgba {
        assert!(px[..info.buffer_size()].chunks(4).all(|c| c[3] == 255));
    } else {
        assert_eq!(info.color_type, png::ColorType::Rgb);
    }
}

/// Nothing over the ground is still as the recipe built it, whole or heavily damaged, and in the yard nothing stands as
/// high as it did.
#[test]
fn nothing_in_the_yard_is_intact() {
    let f = fixture();
    let set = f.center();
    let (x, z, apron) = f.c.construction_center.apron_mm;
    let key = |t: &Tri| {
        let mut v = t.v;
        v.sort_unstable();
        v
    };
    for lod in 0..3 {
        let (body, anchors) = level(&set, State::Ruin, Lod(lod));
        let mut old = BTreeSet::new();
        for state in [State::Finished, State::Damaged, State::Heavy] {
            let (b, _) = level(&set, state, Lod(lod));
            old.extend(b.tris.iter().map(key));
        }
        // The ash floor lies in the walls where the floor of rubble of the heavy state does: no object.
        let ash = f.pal.mat("ruin_ash");
        let over = |t: &Tri| t.mat != ash && t.v.iter().any(|p| p[1] > apron);
        let same = body
            .tris
            .iter()
            .filter(|t| over(t) && old.contains(&key(t)));
        assert_eq!(same.count(), 0, "LOD{lod}");
        let yard: Vec<Tri> = body
            .tris
            .iter()
            .filter(|t| t.v.iter().all(|p| p[2] > z.0 + 1100 && p[0].abs() <= x.1))
            .copied()
            .collect();
        let top = bounds(&yard).1[1];
        assert!((300..=1500).contains(&top), "LOD{lod}: {top} mm high");
        assert!(anchors.iter().all(|a| !a.0.starts_with("light_")));
    }
}

#[test]
fn a_ruin_fits_its_budget_and_footprint_at_every_level() {
    let f = fixture();
    let set = f.center();
    let (hx, hz) = set.half();
    let m = derive(&set, State::Ruin);
    for (lod, (n, cap)) in m.triangles().iter().zip([4000, 1600, 400]).enumerate() {
        assert!(*n <= cap, "LOD{lod}: {n} > {cap}");
        let (lo, hi) = bounds(&m.lods[lod].world_tris());
        // Exactly the footprint (the corner marks): the game fits it at the scale of the other states.
        assert_eq!((lo[0], hi[0], lo[2], hi[2]), (-hx, hx, -hz, hz));
        assert_eq!(lo[1], 0);
    }
}

#[test]
fn the_smoke_stands_on_the_rubble() {
    let f = fixture();
    let set = f.center();
    let (body, anchors) = level(&set, State::Ruin, Lod(0));
    let names: Vec<&str> = anchors.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(
        names,
        ["fx_fire_0", "fx_smoke_0", "fx_fire_1", "fx_smoke_1"]
    );
    // A charred beam may lie over it, but not carry it.
    let bed: Vec<Mat> = ["ruin_ash", "ruin_rubble", "ruin_concrete", "ruin_brick"]
        .map(|n| f.pal.mat(n))
        .to_vec();
    let bed: Vec<Tri> = body
        .tris
        .iter()
        .filter(|t| bed.contains(&t.mat))
        .copied()
        .collect();
    for (n, p) in &anchors {
        let y = surface_at(&bed, p[0], p[2]).expect("rubble under it");
        assert!(
            (0..=250).contains(&(y - p[1])),
            "{n} at {p:?}, the rubble at {y}"
        );
    }
    for lod in 1..3 {
        assert_eq!(level(&set, State::Ruin, Lod(lod)).1, anchors, "LOD{lod}");
    }
}

/// The slab of the ruin is the building's own.
#[test]
fn the_slab_is_the_recipes() {
    let c = Config::shipped();
    let yard = &c.remains.yards[0];
    assert_eq!(yard.id, "construction_center");
    assert_eq!(yard.slab, Some(c.construction_center.apron_mm));
}

#[test]
fn bad_numbers_of_the_ruins_are_refused_by_name() {
    let field = |edit: fn(&mut Remains), name: &str| {
        let mut r = Config::shipped().remains;
        edit(&mut r);
        let e = sf_model_gen::v6::structures::remains::check(&r, |id| {
            (id == "construction_center").then_some((8000, 8000))
        });
        assert!(e.iter().any(|m| m.contains(name)), "{name}: {e:?}");
    };
    field(|r| r.side = 100, "side");
    field(|r| r.walls.limits_permille.1 = 950, "limits_permille.1");
    field(
        |r| r.walls.corner_permille.0 = 200,
        "the corners stand higher",
    );
    field(|r| r.fires.clear(), "fires");
    field(|r| r.yards[0].id = "castle".into(), "no such record");
    field(
        |r| {
            r.yards[0].litter.push((
                0,
                Litter::Ash {
                    at: (9000, 0),
                    radius: 100,
                    height: 100,
                },
            ));
        },
        "litter",
    );
    // The file itself goes through the same check.
    let from = "corner_permille: (360, 480)";
    assert!(STRUCTURES_RON.contains(from));
    let e = Config::parse(&STRUCTURES_RON.replacen(from, "corner_permille: (200, 550)", 1));
    assert!(e.unwrap_err().contains("the corners stand higher"));
}

/// Budget, footprint, no player colour, a yard, a tall corner and smoke on rubble, for the three further structures.
#[test]
fn the_further_ruins_keep_the_rules() {
    let f = fixture();
    let team = f.pal.team();
    for st in &MORE {
        let set = f.of(st);
        let (hx, hz) = set.half();
        let yard = f.c.remains.yards.iter().find(|y| y.id == st.record);
        let yard = yard.expect("a yard");
        let m = derive(&set, State::Ruin);
        for (lod, (n, cap)) in m.triangles().iter().zip([4000, 1600, 400]).enumerate() {
            assert!(*n <= cap, "{} LOD{lod}: {n} > {cap}", st.record);
            let tris = m.lods[lod].world_tris();
            let (lo, hi) = bounds(&tris);
            assert_eq!((lo[0], hi[0], lo[2], hi[2]), (-hx, hx, -hz, hz));
            assert!(tris.iter().all(|t| t.mat != team), "{}", st.record);
        }
        // Every wall of the building has its stumps, a quarter of its length at least (a front with a wide door has the least).
        let all = pieces(&set, Lod(0));
        for l in wall_lines(&set) {
            let long: i32 = all
                .iter()
                .filter(|p| p.line == l)
                .map(|p| p.a.1 - p.a.0)
                .sum();
            assert!(long * 4 > l.hi - l.lo, "{}: {l:?} {long}", st.record);
        }
        // The named corners stand well over the middling ones.
        let roof = set.roof_level();
        let top = pieces(&set, Lod(0));
        let top = top.iter().flat_map(|p| [p.h.0, p.h.1]).max().unwrap();
        let most = f.c.remains.walls.corner_permille.1;
        assert!(top > roof * (most + 150) / 1000, "{}: {top}", st.record);
        assert!(yard.tall.iter().any(|t| t.2 >= 800), "{}", st.record);
        // And it is there in the model: over the roof level's half.
        let high = bounds(&m.lods[0].world_tris()).1[1];
        assert!(high * 1000 > roof * 600, "{}: {high} of {roof}", st.record);
        let anchors = level(&set, State::Ruin, Lod(0)).1;
        assert_eq!(anchors.len(), 4, "{}", st.record);
    }
}

/// A timber building burns down to brick stubs: brick stands along its walls, and no plank does.
#[test]
fn a_timber_ruin_stands_on_brick() {
    let f = fixture();
    let set = f.of(&BARRACKS);
    let (body, _) = level(&set, State::Ruin, Lod(0));
    let brick = f.pal.mat("arch_brick");
    for l in wall_lines(&set) {
        let on = |t: &&Tri| {
            t.mat == brick
                && t.v
                    .iter()
                    .all(|p| p[l.k ^ 2] == l.at && (l.lo..=l.hi).contains(&p[l.k]))
        };
        assert!(body.tris.iter().filter(on).count() > 0, "{l:?}");
    }
    let planks = f.pal.mat("arch_planks");
    let walls = wall_lines(&set);
    let boards = body.tris.iter().filter(|t| {
        t.mat == planks && walls.iter().any(|l| t.v.iter().all(|p| p[l.k ^ 2] == l.at))
    });
    assert_eq!(boards.count(), 0);
}

/// What fell lies against every wall: a slope of brick rubble from high on its foot down past it.
#[test]
fn rubble_lies_against_the_foot_of_every_wall() {
    let f = fixture();
    let set = f.center();
    let (body, _) = level(&set, State::Ruin, Lod(0));
    let dust = f.pal.mat("ruin_rubble");
    let high = f.c.remains.skirt_high_mm.0;
    for l in wall_lines(&set) {
        let against = |p: &P| p[l.k ^ 2] == l.at && (l.lo..=l.hi).contains(&p[l.k]) && p[1] >= high;
        let n = body
            .tris
            .iter()
            .filter(|t| t.mat == dust && t.v.iter().any(against))
            .count();
        assert!(n > 0, "{l:?}");
    }
}

/// Writes the painted ruin of every structure with a yard into `SF_OUT` (a look, not part of the set).
#[test]
#[ignore = "writes files: SF_OUT=<dir> cargo test -p sf_model_gen --test fast -- write_the_ruin --ignored"]
fn write_the_ruin() {
    let dir = std::path::PathBuf::from(std::env::var_os("SF_OUT").expect("set SF_OUT"));
    std::fs::create_dir_all(&dir).unwrap();
    let f = fixture();
    for st in [CONSTRUCTION_CENTER].iter().chain(&MORE) {
        let (m, p) = paint_ruin(&f.of(st));
        println!("{}: {:?}", m.stem, m.triangles());
        println!("{:?}, {} per mille used", p.density, p.used_permille);
        std::fs::write(dir.join(&p.png_name), &p.png).unwrap();
        for (name, bytes) in &p.glbs {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
}
