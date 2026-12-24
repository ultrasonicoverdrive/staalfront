//! The ground worn by use (WP11.18c2): how far, where, by whom, and that what is not seen wears nothing.

use super::*;
use sf_data::decal_look::DecalLook;
use sf_data::terrain::TerrainLayer;
use sf_math::{Fx, Vec2};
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
    f.start(map);
    f
}

/// A snapshot at `tick` of units and structures `(role, owner, cell x, cell y, footprint)`; 0 x 0 is a unit.
fn snapshot(tick: u64, items: &[(&str, u8, i32, i32, (u8, u8))]) -> SimSnapshot {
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
    f.frame(snap, &mut |_, _, _, _, _| ());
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

/// All use stays trodden soil: the cap lies under the wear at which the ground turns to mud.
#[test]
fn use_never_makes_mud() {
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let start = looks.splat().unwrap().wear_mud_start;
    let w = look();
    assert!(w.cap < start, "{} of {start}", w.cap);
    assert!(w.skirt.wear <= w.cap && w.path.wear <= w.cap);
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
        min: [x, 0.0],
        max: [x, 0.0],
    };
    let net = |xs: &[f32]| join(xs.iter().map(|&x| site(x)).collect(), &mut Vec::new(), 48.0);
    let long = |p: &([f32; 2], [f32; 2])| apart(p.0, p.1);
    let three = net(&[0.0, 80.0, 40.0]);
    assert_eq!(three.iter().map(long).collect::<Vec<_>>(), [40.0, 40.0]);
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
    let map = map(|x, _| x == 28);
    let mut f = feed(&map);
    // Walls from 80 to 92 m; the road lies to the right at 112 m.
    step(&mut f, &snapshot(1, &[("barracks", 0, 20, 20, (3, 3))]));
    let s = look().skirt;
    assert!(f.at(86, 86) >= s.wear - 1e-4, "under the structure");
    let reach = |z: u32, right: bool| {
        (0..30)
            .take_while(|&d| f.at(if right { 92 + d } else { 79 - d }, z) > 0.02)
            .count()
    };
    let left: Vec<usize> = (81..91).map(|z| reach(z, false)).collect();
    let (lo, hi) = (left.iter().min().unwrap(), left.iter().max().unwrap());
    assert!(*lo >= 2 && *hi <= 6 && hi > lo, "{left:?}");
    assert!(reach(86, true) >= hi + 2, "{} of {hi}", reach(86, true));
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
        f.frame(&snap, &mut |x, z, w, h, wear| {
            assert_eq!(wear.len() as u32, w * h);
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
    f.frame(&snap, &mut |_, _, _, _, _| panic!("nothing changed"));
    f.resend();
    let mut again = 0;
    f.frame(&snap, &mut |_, _, _, _, _| again += 1);
    assert!(again > 0);
    // A new game starts on fresh ground.
    f.start(&map);
    assert_eq!(worn(&f), 0);
}
