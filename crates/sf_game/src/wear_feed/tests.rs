//! The ground worn by use (WP11.18c2): how far, where, by whom, and that what is not seen wears nothing.

use super::*;
use sf_data::decal_look::DecalLook;
use sf_data::terrain::TerrainLayer;
use sf_math::{Fx, Vec2};
use sf_render::terrain_look::TerrainLooks;
use sf_sim::Cell;

const CELLS: u32 = 48;

fn look() -> Wear {
    DecalLook::embedded().wear
}

/// A map of `CELLS` cells a side; `road` says which cells are road.
fn map(road: impl Fn(u32, u32) -> bool) -> Map {
    let types = TerrainTypes::embedded();
    let id = types.id_of("road").unwrap();
    let ids = (0..CELLS * CELLS)
        .map(|i| if road(i % CELLS, i / CELLS) { id } else { 0 })
        .collect();
    let side = CELLS * 4;
    Map::from_parts(
        side,
        side,
        64.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .unwrap()
    .with_terrain(TerrainLayer::new(CELLS, CELLS, ids).unwrap(), &types)
    .unwrap()
}

fn feed(map: &Map) -> WearFeed {
    let mut f = WearFeed::new(&look(), &UnitDefs::embedded());
    f.start(map, &Dressing::default());
    f
}

/// `(role, owner, cell x, cell y, footprint)`; 0 x 0 is a unit.
type Item<'a> = (&'a str, u8, i32, i32, (u8, u8));

/// A snapshot at `tick` of these units and structures.
fn snapshot(tick: u64, items: &[Item]) -> SimSnapshot {
    let views: Vec<_> = items
        .iter()
        .map(|&(r, o, x, y, _)| (r, o, x, y, 100))
        .collect();
    let (views, table) = SimSnapshot::test_views(&views);
    let mut snap = SimSnapshot::of_views(views, table);
    let plinths = items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.4.0 > 0)
        .map(|(k, i)| (k as u32, Cell::new(i.2 as u32, i.3 as u32), i.4.0, i.4.1));
    snap.set_plinths_for_test(plinths.collect());
    snap.set_tick_for_test(tick);
    snap
}

fn step(f: &mut WearFeed, snap: &SimSnapshot) {
    f.frame(snap, &mut |_, _, _| ());
}

fn worn(f: &WearFeed) -> usize {
    f.wear.iter().filter(|&&w| w > 0.0).count()
}

/// Drives one unit of `role` along a line through z = 40.5 cells, `times` times.
fn drive(role: &str, times: u32) -> WearFeed {
    let map = map(|_, _| false);
    let mut f = feed(&map);
    let mut snap = snapshot(0, &[(role, 0, 4, 40, (0, 0))]);
    let mut tick = 0;
    for _ in 0..times {
        for k in 0..=80 {
            tick += 1;
            // 0.1 cell a tick, from cell 4 to 12.
            let x = Fx::from_int(4) + Fx::from_ratio(k, 10);
            snap.views_mut_for_test()[0].pos = Vec2::new(x, Fx::from_int(40) + Fx::HALF);
            snap.set_tick_for_test(tick);
            step(&mut f, &snap);
        }
    }
    f
}

/// The wear at which the ground turns to mud.
fn mud_start() -> f32 {
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    looks.splat().unwrap().wear_mud_start
}

fn mud(f: &WearFeed, x: std::ops::Range<u32>, z: std::ops::Range<u32>) -> usize {
    z.flat_map(|z| x.clone().map(move |x| (x, z)))
        .filter(|&(x, z)| f.at(x, z) > mud_start())
        .count()
}

/// Use is trodden soil: the cap lies under the wear at which the ground turns to mud. Only where use is heaviest it goes on to
/// mud, in patches: against the walls, on the way of the harvesters and at the dock.
#[test]
fn only_the_heaviest_use_makes_mud() {
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let w = look();
    assert!(w.cap < mud_start() && mud_start() < w.mud.cap);
    assert_eq!(w.mud.cap, looks.splat().unwrap().wear_mud_full);
    assert!(w.skirt.wear <= w.cap && w.path.wear <= w.cap);
    // A hundred tanks make none, twenty loads of ore some and not a band.
    assert_eq!(mud(&drive("light_tank", 40), 0..192, 0..192), 0);
    let lane = drive("harvester", 20);
    let (some, all) = (mud(&lane, 20..44, 161..163), 48);
    assert!((all / 8..all * 7 / 8).contains(&some), "{some} of {all}");
    assert!(lane.wear.iter().all(|&v| v <= w.mud.cap));
    // Round a structure: some against the walls, none past them.
    let map = map(|_, _| false);
    let mut f = feed(&map);
    step(&mut f, &snapshot(1, &[("barracks", 0, 20, 20, (3, 3))]));
    let near = mud(&f, 78..94, 78..94) - mud(&f, 80..92, 80..92);
    assert!((6..=96).contains(&near), "{near} of 112");
    assert_eq!(mud(&f, 0..192, 0..192), mud(&f, 78..94, 78..94), "far off");
}

/// Wherever and however much use there is, on no 6 x 6 m does a vehicle stand wholly on the mud it makes, also not at the dock.
/// Every place of the largest map there can be is tried as if it were trodden to the end.
#[test]
fn no_vehicle_stands_wholly_on_mud_from_use() {
    const SIDE: usize = 1024;
    let w = look();
    let start = mud_start();
    // Sums over all texels above and to the left.
    let mut sums = vec![0u32; (SIDE + 1) * (SIDE + 1)];
    for z in 0..SIDE {
        let mut row = 0;
        for x in 0..SIDE {
            row += u32::from(WearFeed::heaviest(&w, [x as f32 + 0.5, z as f32 + 0.5]) > start);
            sums[(z + 1) * (SIDE + 1) + x + 1] = sums[z * (SIDE + 1) + x + 1] + row;
        }
    }
    let at = |x: usize, z: usize| sums[z * (SIDE + 1) + x];
    let mut most = 0;
    for z in 0..=SIDE - 6 {
        for x in 0..=SIDE - 6 {
            most = most.max(at(x + 6, z + 6) + at(x, z) - at(x + 6, z) - at(x, z + 6));
        }
    }
    let share = f64::from(at(SIDE, SIDE)) / (SIDE * SIDE) as f64;
    println!("mud on {share:.3} of the heaviest use, on at most {most} of 36 m2 under a vehicle");
    assert!(most <= 32, "{most} of 36 m2");
    assert!((0.25..0.55).contains(&share), "{share}");
}

/// The first frame of a fresh feed wears the ground round every structure that stands, and nothing of what traffic did
/// before. The load itself: `runner::scene_look_tests::a_loaded_game_has_the_ground_of_its_own_structures_only`.
#[test]
fn the_first_frame_wears_the_ground_of_the_structures_and_no_traffic() {
    let map = map(|_, _| false);
    let base = [
        ("refinery", 0, 6, 6, (3, 3)),
        ("barracks", 0, 16, 6, (3, 3)),
        ("harvester", 0, 30, 30, (0, 0)),
    ];
    let mut before = feed(&map);
    step(&mut before, &snapshot(1, &base));
    let still = before.wear.clone();
    for k in 0..60 {
        let mut snap = snapshot(2 + k, &base);
        let x = Fx::from_int(30) + Fx::from_ratio(k as i64, 5);
        snap.views_mut_for_test()[2].pos = Vec2::new(x, Fx::from_int(30));
        step(&mut before, &snap);
    }
    assert!(before.wear != still, "the harvester left no way");
    let mut after = feed(&map);
    step(&mut after, &snapshot(62, &base));
    assert!(worn(&after) > 0 && after.wear == still);
}

/// Another player's sight, or an earlier tick (both in the viewer of a replay), starts with fresh ground, so the ground tells
/// nothing the player looked through does not know. The cleaned ground goes up to the renderer too.
#[test]
fn another_sight_or_an_earlier_tick_starts_anew() {
    let map = map(|_, _| false);
    let mine = [("barracks", 0, 4, 4, (3, 3))];
    let theirs = [("barracks", 1, 34, 34, (3, 3))];
    let sight = |tick, items: &[_], player| {
        let mut snap = snapshot(tick, items);
        snap.set_watching_for_test(Some(PlayerId(player)));
        snap
    };
    for (tick, player) in [(5, 1), (4, 0)] {
        let mut f = feed(&map);
        let mut picture = vec![0u8; (CELLS * CELLS * 16) as usize];
        f.rut([50.0, 50.0], [60.0, 50.0], 0.5);
        let side = CELLS * 4;
        let mut frame = |f: &mut WearFeed, snap: &SimSnapshot| {
            for _ in 0..40 {
                f.frame(snap, &mut |[x, z, w, _], wear, _| {
                    for (row, line) in wear.chunks_exact(w as usize).enumerate() {
                        let at = ((z + row as u32) * side + x) as usize;
                        picture[at..at + w as usize].copy_from_slice(line);
                    }
                });
            }
            [22, 142].map(|m| picture[(m * side + m) as usize])
        };
        let first = frame(&mut f, &sight(5, &mine, 0));
        assert!(first[0] > 0 && first[1] == 0, "{first:?}");
        // The same tick, held, seen by the other; or the same player at an earlier tick.
        assert!(
            !f.starts_anew(&sight(6, &mine, 0)) && f.starts_anew(&sight(tick, &theirs, player))
        );
        let then = frame(&mut f, &sight(tick, &theirs, player));
        assert!(then[0] == 0 && then[1] > 0, "{tick} {player}: {then:?}");
        assert!(
            f.ruts.iter().all(|t| *t == Track::NONE),
            "ruts of the other"
        );
    }
}

/// Ten passes of a tank tread the ground bare and a hundred no further; one is only a trace. A wheeled truck wears less, a
/// soldier hardly, and what hovers nothing.
#[test]
fn ten_passes_of_a_tank_wear_the_ground_to_the_cap() {
    let cap = look().cap;
    // The middle of the line, z = 162 m.
    let at = |f: &WearFeed| (28..36).map(|x| f.at(x, 161)).fold(f32::MAX, f32::min);
    let one = at(&drive("light_tank", 1));
    assert!((0.02..0.12).contains(&one), "{one}");
    let ten = at(&drive("light_tank", 10));
    assert!((ten - cap).abs() < 1e-4, "{ten}");
    let many = drive("light_tank", 40);
    assert!(many.wear.iter().all(|&w| w <= cap));
    let truck = at(&drive("repair_truck", 1));
    let soldier = at(&drive("rifleman", 1));
    assert!(
        one > truck && truck > soldier && soldier > 0.0,
        "{one} {truck} {soldier}"
    );
    assert_eq!(worn(&drive("amphibious_transport", 4)), 0);
}

/// WP11.18c4: a harvester that drives the same way presses ruts along it, deeper with every pass and most with the first ones; a
/// tank hardly, a soldier and what hovers none. A few passes across them do not wipe them out, many do.
#[test]
fn ruts_lie_where_vehicles_drove() {
    // The line runs along z = 162 m; look halfway, at x = 30 m.
    let at = |f: &WearFeed, z: u32| f.ruts[(z * f.width + 30) as usize];
    let passes = [1, 2, 6].map(|n| drive("harvester", n));
    let deep = passes.each_ref().map(|f| at(f, 162).deep);
    assert!((0.10..0.20).contains(&deep[0]), "{deep:?}");
    assert!(deep[1] > deep[0] && deep[2] >= 0.5, "{deep:?}");
    assert!(
        deep[1] - deep[0] < deep[0],
        "the first counts most: {deep:?}"
    );
    for z in 158..166 {
        let t = at(&passes[2], z);
        let off = (z as f32 + 0.5 - 162.0).abs();
        if off <= RUT_M {
            assert!((t.off - off).abs() <= 0.1, "{z}: {t:?}");
        } else {
            assert_eq!(t, Track::NONE, "{z}");
        }
    }
    assert!(at(&drive("light_tank", 6), 162).deep < 0.6 * deep[2]);
    for none in ["rifleman", "amphibious_transport"] {
        assert!(drive(none, 4).ruts.iter().all(|t| *t == Track::NONE));
    }
    // Across: along x = 30.5 m, over the ruts of the six passes.
    let look = look().rut;
    let cross = |times: u32| {
        let mut f = drive("harvester", 6);
        for _ in 0..times {
            f.rut([30.5, 150.0], [30.5, 174.0], look.harvester);
        }
        at(&f, 163)
    };
    let (kept, lost) = (cross(2), cross(40));
    assert!(
        (kept.off - 1.5).abs() <= 0.1 && kept.deep >= 0.3,
        "{kept:?}"
    );
    assert!(lost.off <= 0.1 && lost.deep >= 0.5, "{lost:?}");
}

/// A unit that jumps (it was carried, or came out of the fog) leaves no line between.
#[test]
fn a_jump_leaves_no_line() {
    let map = map(|_, _| false);
    let mut f = feed(&map);
    step(&mut f, &snapshot(1, &[("light_tank", 0, 4, 10, (0, 0))]));
    step(&mut f, &snapshot(2, &[("light_tank", 0, 24, 10, (0, 0))]));
    assert_eq!(worn(&f), 0);
}

/// Three structures in a row are joined by two paths, the short way; one that lies too far off by none.
#[test]
fn the_paths_are_the_shortest_net() {
    let map = map(|_, _| false);
    let mut f = feed(&map);
    // Middles at (22, 22), (62, 22), (102, 22) and, over 48 m from all, (182, 182).
    let base = [
        ("barracks", 0, 4, 4, (3, 3)),
        ("barracks", 0, 24, 4, (3, 3)),
        ("barracks", 0, 14, 4, (3, 3)),
        ("barracks", 0, 44, 44, (3, 3)),
    ];
    step(&mut f, &snapshot(1, &base));
    let path = look().path;
    let crossed = |f: &WearFeed, x: u32| (10..34).any(|z| f.at(x, z) >= path.wear * 0.7);
    assert!(crossed(&f, 42) && crossed(&f, 82), "two paths");
    // Halfway to the far one nothing is trodden.
    assert_eq!((90..110).map(|k| f.at(k + 40, k)).fold(0.0, f32::max), 0.0);
    let site = |x: f32| Site {
        id: EntityId::new(x as u32, 0),
        owner: PlayerId(0),
        refinery: false,
        door: None,
        dock: None,
        min: [x, 0.0],
        max: [x, 0.0],
    };
    let net = |xs: &[f32]| join(xs.iter().map(|&x| site(x)).collect(), &mut Vec::new(), 48.0);
    let long = |p: &([f32; 2], [f32; 2])| apart(p.0, p.1);
    let three = net(&[0.0, 80.0, 40.0]);
    assert_eq!(three.iter().map(long).collect::<Vec<_>>(), [40.0, 40.0]);
    // The short way also where the long one is allowed.
    let near = net(&[0.0, 40.0, 20.0]);
    assert_eq!(near.iter().map(long).collect::<Vec<_>>(), [20.0, 20.0]);
    assert!(net(&[0.0, 48.5]).is_empty());
    // A structure of another player gets no path to it.
    let mut two = feed(&map);
    let foes = [
        ("barracks", 0, 4, 4, (3, 3)),
        ("barracks", 1, 14, 4, (3, 3)),
    ];
    step(&mut two, &snapshot(1, &foes));
    assert!(!crossed(&two, 42));
}

/// Round a structure the ground is trodden with a ragged rim, farthest towards the road.
#[test]
fn a_skirt_is_ragged_and_reaches_for_the_road() {
    let map = map(|x, _| x == 26);
    let mut f = feed(&map);
    // Walls from 80 to 92 m; the road lies to the right at 104 m.
    step(&mut f, &snapshot(1, &[("barracks", 0, 20, 20, (3, 3))]));
    let s = look().skirt;
    assert!(f.at(86, 86) >= s.wear - 1e-4, "under the structure");
    let reach = |z: u32, right: bool| {
        (0..30)
            .take_while(|&d| f.at(if right { 92 + d } else { 79 - d }, z) > 0.02)
            .count()
    };
    let row = |right: bool| -> Vec<usize> { (81..91).map(|z| reach(z, right)).collect() };
    let (left, right) = (row(false), row(true));
    let (lo, hi) = (right.iter().min().unwrap(), right.iter().max().unwrap());
    assert!(*lo >= 3 && *hi <= 13 && hi > lo, "{right:?}");
    // The back of it is hardly trodden.
    let back = left.iter().max().unwrap();
    assert!(*back <= 3 && hi >= &(back + 4), "{left:?}, {right:?}");
}

/// WP11.18c4: no even ring. Over many structures without a road the sides differ widely, a corner is less trodden than the
/// middle of a side, and the same place gives the same ground again.
#[test]
fn a_skirt_is_wide_in_front_and_thin_at_the_back() {
    let map = map(|_, _| false);
    let s = look().skirt;
    let (mut ratio, mut corner, mut side) = (Vec::new(), 0.0, 0.0);
    for i in 0..36i32 {
        let base = [("barracks", 0, 3 + i % 6 * 7, 3 + i / 6 * 7, (3, 3))];
        let mut f = feed(&map);
        step(&mut f, &snapshot(1, &base));
        let mut again = feed(&map);
        step(&mut again, &snapshot(1, &base));
        assert!(f.wear == again.wear);
        // The mean width of the skirt beside each wall, in metres.
        let lo = [base[0].2, base[0].3].map(|c| c as u32 * 4);
        let sum = |x: std::ops::Range<u32>, z: std::ops::Range<u32>| {
            z.flat_map(|z| x.clone().map(move |x| (x, z)))
                .filter(|&(x, z)| f.at(x, z) > 0.02)
                .count() as f32
        };
        let ([x, z], out) = (lo, 9);
        let widths = [
            sum(x - out..x, z..z + 12),
            sum(x + 12..x + 12 + out, z..z + 12),
            sum(x..x + 12, z - out..z),
            sum(x..x + 12, z + 12..z + 12 + out),
        ]
        .map(|n| n / 12.0);
        let most = widths.into_iter().fold(0.0, f32::max);
        let least = widths.into_iter().fold(f32::MAX, f32::min);
        assert!((1.5..=8.5).contains(&most), "{widths:?}");
        ratio.push(most / least.max(0.25));
        // The corners: the trodden part of the quarter discs of the look's reach round them.
        let r = s.reach_m as u32;
        corner += sum(x - r..x, z - r..z) + sum(x + 12..x + 12 + r, z + 12..z + 12 + r);
        side += sum(x - r..x, z + 4..z + 4 + r) + sum(x + 12..x + 12 + r, z + 4..z + 4 + r);
    }
    ratio.sort_by(f32::total_cmp);
    assert!(ratio[18] >= 2.5, "the sides are alike: {ratio:?}");
    assert!(corner <= 0.5 * side, "corners {corner}, sides {side}");
}

/// Fog: a structure and a tank of the enemy that the player does not see wear nothing, the player's own do.
#[test]
fn what_is_not_seen_wears_nothing() {
    use sf_sim::{Command, Kind, World, WorldConfig};
    let defs = UnitDefs::embedded();
    let world = World::new(WorldConfig::new(1).with_map_size(CELLS, CELLS))
        .unwrap()
        .with_units(sf_bridge::unit_table(&defs).unwrap())
        .unwrap();
    let mut world = crate::playfield::with_vision(world, &defs);
    for (owner, cell) in [(0, Cell::new(4, 4)), (1, Cell::new(40, 40))] {
        let kind = Kind(defs.kind_of("barracks").unwrap());
        let owner = PlayerId(owner);
        let command = Command::PlaceStructure { kind, cell, owner };
        world.schedule(world.tick(), owner, command).unwrap();
    }
    world.step();
    world.step();
    let map = map(|_, _| false);
    let mut f = feed(&map);
    let mut snap = SimSnapshot::capture(&world);
    assert_eq!(snap.plinths().len(), 2);
    step(&mut f, &snap);
    let half = CELLS * 2;
    let far = |f: &WearFeed| {
        (half..CELLS * 4)
            .flat_map(|z| (half..CELLS * 4).map(move |x| (x, z)))
            .filter(|&(x, z)| f.at(x, z) > 0.0)
            .count()
    };
    assert!(worn(&f) > 0, "the player's own");
    assert_eq!(far(&f), 0, "the enemy's gives nothing away");
    // Every unit of the enemy that moves there is as silent: the hidden view drives as a tank.
    let hidden = snap.plinths()[1].0 as usize;
    assert!(!snap.view_shown(hidden));
    let own = snap.plinths()[0];
    snap.set_plinths_for_test(vec![own]);
    let tick = snap.tick().0;
    for k in 1..20 {
        let v = &mut snap.views_mut_for_test()[hidden];
        v.kind = Kind(defs.kind_of("light_tank").unwrap());
        v.pos = Vec2::new(Fx::from_int(30) + Fx::from_ratio(k, 5), Fx::from_int(35));
        snap.set_tick_for_test(tick + k as u64);
        step(&mut f, &snap);
    }
    assert_eq!(far(&f), 0, "nor its tracks");
}

/// A frame carries at most what the look says and only squares that changed, and in the end the picture holds what is worn.
#[test]
fn a_frame_uploads_little_and_only_what_changed() {
    let map = map(|_, _| false);
    let mut f = feed(&map);
    let side = CELLS * 4;
    let mut picture = vec![0u8; (side * side) as usize];
    let base: Vec<_> = (0..4)
        .flat_map(|i| (0..4).map(move |k| ("barracks", 0, 2 + i * 11, 2 + k * 11, (3, 3))))
        .collect();
    let snap = snapshot(1, &base);
    let mut frames = 0;
    loop {
        let mut sent = 0;
        f.frame(&snap, &mut |[x, z, w, h], wear, ruts| {
            assert_eq!([wear.len() as u32, ruts.len() as u32], [w * h, 2 * w * h]);
            sent += w * h * TEXEL_BYTES;
            for (row, line) in wear.chunks_exact(w as usize).enumerate() {
                let at = ((z + row as u32) * side + x) as usize;
                picture[at..at + w as usize].copy_from_slice(line);
            }
        });
        assert!(sent <= look().upload_kib * 1024, "{sent}");
        if sent == 0 {
            break;
        }
        frames += 1;
        assert!(frames < 100, "it never ends");
    }
    assert!(frames > 1, "the base is more than a frame carries");
    let want: Vec<u8> = f.wear.iter().map(|&w| byte(w)).collect();
    assert!(picture == want);
    // Nothing moved: nothing goes up. A new wear map in the renderer: all of it again.
    f.frame(&snap, &mut |_, _, _| panic!("nothing changed"));
    f.resend();
    let mut again = 0;
    f.frame(&snap, &mut |_, _, _| again += 1);
    assert!(again > 0);
    // A new game starts on fresh ground.
    f.start(&map, &Dressing::default());
    assert_eq!(worn(&f), 0);
}

/// WP11.14g: a ploughed plot lies there from the start, in furrows along the way it says, inside its cells, without mud; it is
/// still there when the viewer of a replay goes back in time.
#[test]
fn a_ploughed_plot_has_furrows_from_the_start_and_keeps_them() {
    let plot = |along_x| Ploughed {
        cell: (10, 20),
        size: (8, 6),
        along_x,
    };
    let map = map(|_, _| false);
    for along_x in [true, false] {
        let mut f = WearFeed::new(&look(), &UnitDefs::embedded());
        f.start(
            &map,
            &Dressing {
                ploughed: vec![plot(along_x)],
                ..Dressing::default()
            },
        );
        assert_eq!(f.dressing().ploughed, [plot(along_x)]);
        let outside = |f: &WearFeed| {
            (0..192u32)
                .flat_map(|z| (0..192u32).map(move |x| (x, z)))
                .filter(|&(x, z)| !(40..72).contains(&x) || !(80..104).contains(&z))
                .filter(|&(x, z)| f.at(x, z) > 0.0)
                .count()
        };
        assert_eq!((outside(&f), mud(&f, 0..192, 0..192)), (0, 0));
        // Along a furrow the wear changes little from one metre to the next, across it much.
        let step = |dx: u32, dz: u32| -> f32 {
            (84..98)
                .flat_map(|z| (44..66).map(move |x| (x, z)))
                .map(|(x, z)| (f.at(x, z) - f.at(x + dx, z + dz)).abs())
                .sum()
        };
        let (x, z) = (step(1, 0), step(0, 1));
        let (along, across) = if along_x { (x, z) } else { (z, x) };
        assert!(across > 3.0 * along, "{across} across, {along} along");
        // Dry: where the shader would put a puddle the wear is too low for one (and somewhere it would).
        let puddles = TerrainLooks::embedded().splat().unwrap().puddles;
        let spots: Vec<_> = (80..104u32)
            .flat_map(|z| (40..72u32).map(move |x| (x, z)))
            .filter(|&(x, z)| puddle_near([x as f32 + 0.5, z as f32 + 0.5], &puddles, 0.0))
            .collect();
        assert!(spots.len() > 10, "{}", spots.len());
        assert!(spots.iter().all(|&(x, z)| f.at(x, z) <= puddles.wear_from));
        let before = f.wear.clone();
        step_to_and_back(&mut f);
        assert_eq!(f.wear, before);
    }
}

fn step_to_and_back(f: &mut WearFeed) {
    step(f, &snapshot(10, &[("rifleman", 0, 4, 4, (0, 0))]));
    step(f, &snapshot(5, &[("rifleman", 0, 4, 4, (0, 0))]));
}

/// WP12.9-8: a ditch is mud with a strip of water inside its cells from the start, its road cells are grass to the picture,
/// and only a ditch wears as high as the shader reads as water.
#[test]
fn a_ditch_has_mud_and_water_and_its_road_is_grass_to_the_picture() {
    let map = map(|_, y| y == 20 || y == 21 || y == 30);
    let ditch = Patch {
        cell: (0, 20),
        size: (CELLS, 2),
    };
    let mut f = WearFeed::new(&look(), &UnitDefs::embedded());
    f.start(
        &map,
        &Dressing {
            ditches: vec![ditch],
            ..Dressing::default()
        },
    );
    let side = CELLS * 4;
    let count = |over: f32, z: std::ops::Range<u32>| {
        z.flat_map(|z| (0..side).map(move |x| (x, z)))
            .filter(|&(x, z)| f.at(x, z) > over)
            .count()
    };
    let shader = include_str!("../../../../assets/shaders/terrain.wgsl");
    let from: f32 = shader
        .split("const STANDING_FROM: f32 = ")
        .nth(1)
        .and_then(|s| s.split(';').next())
        .and_then(|s| s.parse().ok())
        .expect("the shader says from where it is water");
    let w = look();
    assert!(w.cap < from && w.mud.cap < from && w.ditch.mud < from && from < STANDING_WATER);
    // The damp darkening of the floor starts over everything else and is whole at the ditch's mud.
    let damp = |name: &str| -> f32 {
        let tail = shader
            .split(&format!("const {name}: f32 = "))
            .nth(1)
            .unwrap();
        tail.split(';').next().unwrap().parse().unwrap()
    };
    assert!(w.litter.high < damp("DAMP_FROM") && w.mud.cap < damp("DAMP_FROM"));
    assert!(damp("DAMP_FULL") <= w.ditch.mud);
    assert!(count(from, 80..88) > 200, "water");
    assert!(count(mud_start(), 80..88) > 800, "mud");
    assert_eq!(count(0.0, 0..79) + count(0.0, 89..side), 0);
    let types = TerrainTypes::embedded();
    let road = types.id_of("road").unwrap();
    let cell = |m: &Map, x, y| m.terrain().unwrap().get(x, y);
    let picture = picture_map(&map, &[ditch], true);
    assert_eq!(cell(&picture, 5, 20), types.id_of("grass"));
    assert_eq!(cell(&picture, 5, 30), Some(road), "a road elsewhere stays");
    assert_eq!(cell(&map, 5, 20), Some(road), "the game's map stays");
    assert_eq!(cell(&picture_map(&map, &[ditch], false), 5, 20), Some(road));
}

/// WP12.9-8: under a scrub patch lies spotted dark litter from the start, up to `litter.high`, and none away from it.
#[test]
fn a_scrub_patch_has_litter_under_it() {
    let map = map(|_, _| false);
    let mut f = WearFeed::new(&look(), &UnitDefs::embedded());
    f.start(
        &map,
        &Dressing {
            scrub: vec![Patch {
                cell: (20, 20),
                size: (4, 3),
            }],
            ..Dressing::default()
        },
    );
    let l = look().litter;
    let patch: Vec<f32> = (80..92)
        .flat_map(|z| (80..96).map(move |x| (x, z)))
        .map(|(x, z)| f.at(x, z))
        .collect();
    assert!(patch.iter().all(|&v| v <= l.high));
    assert!(patch.iter().filter(|&&v| v >= l.low).count() > patch.len() / 2);
    let away = (0..64).flat_map(|z| (0..192).map(move |x| (x, z)));
    assert!(away.into_iter().all(|(x, z)| f.at(x, z) == 0.0));
}
