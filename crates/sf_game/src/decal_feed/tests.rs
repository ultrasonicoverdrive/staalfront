//! The game's use of the ground decals (WP11.11e): which event leaves what, which structure gets a pad,
//! which vehicle leaves a track, and that what is not seen leaves nothing.

use super::*;
use sf_data::decal_look::DecalLook;
use sf_math::{Fx, Vec2};
use sf_render::FlatGround;
use sf_render::decal::DecalKind;
use sf_sim::{Cell, ImpactCause};

fn look() -> DecalLook {
    DecalLook::embedded()
}

fn feed() -> DecalFeed {
    let l = look();
    DecalFeed::new(&l, &DecalAtlas::placeholder(&l.placeholder))
}

fn ev(kind: FxKind, size: f32, pos: [f32; 2]) -> FxEvent {
    FxEvent {
        tick: 1,
        kind,
        weapon: 0,
        player: 0,
        pos,
        facing: 0,
        size,
        shooter: crate::fx_events::NO_SHOOTER,
    }
}

fn death(size: f32, structure: bool) -> FxEvent {
    ev(
        FxKind::Death {
            wreck: true,
            structure,
        },
        size,
        [40.0, 40.0],
    )
}

fn impact(splash_m: f32) -> FxEvent {
    ev(
        FxKind::Impact {
            cause: ImpactCause::Arrived,
            hit: true,
            splash: true,
            body: 0,
        },
        splash_m,
        [40.0, 40.0],
    )
}

fn fire() -> FxEvent {
    ev(FxKind::Fire { slot: 0 }, 3.0, [40.0, 40.0])
}

#[test]
fn an_event_leaves_what_the_file_says() {
    let l = look();
    let m = |e: &FxEvent| marks_of(&l, e);
    let near = |a: Option<(bool, f32)>, want: Option<(bool, f32)>| match (a, want) {
        (Some((c, x)), Some((d, y))) => c == d && (x - y).abs() < 1e-4,
        (a, b) => a == b,
    };
    let is = |got: [Option<(bool, f32)>; 2], want: [Option<(bool, f32)>; 2]| {
        assert!(
            near(got[0], want[0]) && near(got[1], want[1]),
            "{got:?} vs {want:?}"
        );
    };
    // A tank (4 m) dies and leaves a wreck: a scorch mark of 4 x 1.7 = 6.8 m, no crater.
    is(m(&death(4.0, false)), [Some((false, 6.8)), None]);
    // Infantry (0.8 m) dies: nothing.
    is(m(&death(0.8, false)), [None, None]);
    // A structure falls: a crater of 6 m and a scorch mark of its size, capped at 7 m.
    is(
        m(&death(12.0, true)),
        [Some((true, 6.0)), Some((false, 7.0))],
    );
    // A splash of 6 m (artillery): a crater of 5.4 m; a splash of 1 m or none: nothing.
    is(m(&impact(6.0)), [Some((true, 5.4)), None]);
    is(m(&impact(1.0)), [None, None]);
    is(m(&impact(0.0)), [None, None]);
    // A shot leaves nothing.
    is(m(&fire()), [None, None]);
}

/// A world with vision rules and one scout of the local player on cell `scout`.
fn vision_snapshot(scout: (i32, i32)) -> SimSnapshot {
    use sf_data::units::UnitDefs;
    use sf_sim::{Command, World, WorldConfig};
    let defs = UnitDefs::embedded();
    let world = World::new(WorldConfig::new(1).with_map_size(64, 64))
        .unwrap()
        .with_units(sf_bridge::unit_table(&defs).unwrap())
        .unwrap();
    let mut world = crate::playfield::with_vision(world, &defs);
    world
        .schedule(
            world.tick(),
            PlayerId(0),
            Command::SpawnUnit {
                kind: sf_sim::Kind(defs.kind_of("scout").unwrap()),
                pos: Vec2::new(
                    Fx::from_int(scout.0) + Fx::HALF,
                    Fx::from_int(scout.1) + Fx::HALF,
                ),
                owner: PlayerId(0),
            },
        )
        .unwrap();
    world.step();
    world.step();
    SimSnapshot::capture(&world)
}

#[test]
fn what_the_player_does_not_see_leaves_no_mark() {
    let enemy = |e: FxEvent| FxEvent {
        player: 1,
        pos: [14.0, 14.0],
        ..e
    };
    let events = [enemy(death(4.0, false)), enemy(impact(6.0))];
    // The scout sees cell (3, 3): both leave a mark.
    let mut seen = feed();
    frame(&mut seen, &vision_snapshot((3, 4)), &events, 0.0);
    assert_eq!(seen.book().stats().marks, 2);
    // The scout is far away: nothing.
    let mut hidden = feed();
    frame(&mut hidden, &vision_snapshot((50, 50)), &events, 0.0);
    assert_eq!(hidden.book().stats().marks, 0);
    // The local player's own event on the same cell is drawn.
    let mut own = feed();
    let mine: Vec<FxEvent> = events.iter().map(|e| FxEvent { player: 0, ..*e }).collect();
    frame(&mut own, &vision_snapshot((50, 50)), &mine, 0.0);
    assert_eq!(own.book().stats().marks, 2);
}

fn snapshot(items: &[(&str, i32, i32)]) -> SimSnapshot {
    let items: Vec<_> = items.iter().map(|&(r, x, y)| (r, 0, x, y, 100)).collect();
    let (views, table) = SimSnapshot::test_views(&items);
    SimSnapshot::of_views(views, table)
}

fn frame(
    f: &mut DecalFeed,
    snap: &SimSnapshot,
    events: &[FxEvent],
    now: f64,
) -> Vec<sf_render::decal::DecalInstance> {
    f.frame(
        snap,
        &FlatGround::default(),
        events,
        1.0,
        now,
        &|_| true,
        None,
    )
    .to_vec()
}

#[test]
fn events_make_marks_in_the_book_and_only_when_seen() {
    let mut f = feed();
    let snap = snapshot(&[]);
    let out = frame(
        &mut f,
        &snap,
        &[death(4.0, false), impact(6.0), fire()],
        0.0,
    );
    assert_eq!(out.len(), 2, "a scorch mark and a crater");
    let kinds: Vec<DecalKind> = f.book().marks().iter().map(|m| m.kind).collect();
    assert_eq!(kinds, [DecalKind::Scorch, DecalKind::Crater]);
    // A second frame with no events: the marks stay.
    assert_eq!(frame(&mut f, &snap, &[], 1.0).len(), 2);
    // The same event again makes another one.
    frame(&mut f, &snap, &[death(4.0, false)], 2.0);
    assert_eq!(f.book().stats().marks, 3);
}

#[test]
fn a_structure_with_a_big_footprint_gets_a_pad_and_a_small_one_does_not() {
    let l = look();
    assert_eq!(l.apron.min_cells, 6);
    let mut f = feed();
    let mut snap = snapshot(&[
        ("barracks", 5, 5),
        ("barracks", 20, 5),
        ("rifleman", 30, 30),
    ]);
    // A 3 x 3 structure at cell (4, 4), a 2 x 2 at (20, 5) and a unit.
    snap.set_plinths_for_test(vec![
        (0, Cell::new(4, 4), 3, 3),
        (1, Cell::new(20, 5), 2, 2),
    ]);
    let out = frame(&mut f, &snap, &[], 0.0);
    assert_eq!(out.len(), 1, "only the 3 x 3 (9 cells) reaches 6 cells");
    // The pad is the footprint grown by the margin: centred at (4 + 1.5) cells = 22 m, half 6 + 1.2 m.
    let i = out[0];
    assert_eq!((i.centre[0], i.centre[2]), (22.0, 22.0));
    assert_eq!((i.shape[0], i.shape[1]), (7.2, 7.2));
    // The structure goes: its pad goes.
    snap.set_plinths_for_test(vec![(1, Cell::new(20, 5), 2, 2)]);
    assert!(frame(&mut f, &snap, &[], 1.0).is_empty());
}

fn moving(x0: f32, x1: f32) -> SimSnapshot {
    let mut snap = snapshot(&[("harvester", 0, 0)]);
    let v = &mut snap.views_mut_for_test()[0];
    let cells = |m: f32| Fx::from_ratio((m * 1000.0) as i64, 4000);
    v.prev_pos = Vec2::new(cells(x0), Fx::from_ratio(8, 1));
    v.pos = Vec2::new(cells(x1), Fx::from_ratio(8, 1));
    snap
}

#[test]
fn a_moving_vehicle_leaves_a_track_and_the_view_interpolates() {
    let mut f = feed();
    // First frame: at 10 m. A frame later the tick moved it 2.4 m: halfway through, alpha 0.5, it is at
    // 10 + 1.2 = 11.2 m: one piece. At alpha 1 it is at 12.4 m: one more.
    let first = moving(10.0, 10.0);
    f.frame(
        &first,
        &FlatGround::default(),
        &[],
        1.0,
        0.0,
        &|_| true,
        None,
    );
    assert_eq!(f.book().stats().segments, 0);
    let snap = moving(10.0, 12.4);
    f.frame(
        &snap,
        &FlatGround::default(),
        &[],
        0.5,
        0.1,
        &|_| true,
        None,
    );
    assert_eq!(f.book().stats().segments, 1);
    f.frame(
        &snap,
        &FlatGround::default(),
        &[],
        1.0,
        0.2,
        &|_| true,
        None,
    );
    assert_eq!(f.book().stats().segments, 2);
    let xs: Vec<f32> = f.book().tracks().iter().map(|s| s.pos[0]).collect();
    assert!(
        (xs[0] - 10.6).abs() < 0.01 && (xs[1] - 11.8).abs() < 0.01,
        "{xs:?}"
    );
}

#[test]
fn only_vehicles_leave_tracks_and_a_vehicle_that_is_not_seen_leaves_none() {
    let mut f = feed();
    let a = moving(10.0, 10.0);
    let b = moving(10.0, 14.0);
    // Not a vehicle (infantry, a vessel, an object with no hit points): the test says no.
    f.frame(&a, &FlatGround::default(), &[], 1.0, 0.0, &|_| false, None);
    f.frame(&b, &FlatGround::default(), &[], 1.0, 0.1, &|_| false, None);
    assert_eq!(f.book().stats().segments, 0);
    // A structure never does, whatever the test says.
    let mut s = moving(10.0, 10.0);
    s.set_plinths_for_test(vec![(0, Cell::new(2, 2), 2, 2)]);
    let mut t = moving(10.0, 14.0);
    t.set_plinths_for_test(vec![(0, Cell::new(2, 2), 2, 2)]);
    f.frame(&s, &FlatGround::default(), &[], 1.0, 0.2, &|_| true, None);
    f.frame(&t, &FlatGround::default(), &[], 1.0, 0.3, &|_| true, None);
    assert_eq!(f.book().stats().segments, 0);
}

#[test]
fn off_gives_nothing() {
    let l = DecalLook::parse(&sf_data::decal_look::EMBEDDED_DECAL_LOOK.replacen(
        "enabled: true",
        "enabled: false",
        1,
    ))
    .unwrap();
    let mut f = DecalFeed::new(&l, &DecalAtlas::placeholder(&l.placeholder));
    let snap = snapshot(&[]);
    assert!(frame(&mut f, &snap, &[death(4.0, false), impact(6.0)], 0.0).is_empty());
    assert_eq!(f.book().stats().marks, 0);
}

/// WP11.11j2: the tufts give way to the structures the player sees and to no others.
#[test]
fn an_unseen_structure_hides_no_tufts() {
    use sf_sim::{Command, Kind, World, WorldConfig};
    let defs = sf_data::units::UnitDefs::embedded();
    let world = World::new(WorldConfig::new(1).with_map_size(64, 64))
        .unwrap()
        .with_units(sf_bridge::unit_table(&defs).unwrap())
        .unwrap();
    let mut world = crate::playfield::with_vision(world, &defs);
    for (owner, cell) in [(0, Cell::new(10, 12)), (1, Cell::new(50, 50))] {
        let command = Command::PlaceStructure {
            kind: Kind(defs.kind_of("barracks").unwrap()),
            cell,
            owner: PlayerId(owner),
        };
        world
            .schedule(world.tick(), PlayerId(owner), command)
            .unwrap();
    }
    world.step();
    world.step();
    let snap = SimSnapshot::capture(&world);
    assert_eq!(snap.plinths().len(), 2);
    let &(own, _, w, h) = &snap.plinths()[0];
    assert!(snap.view_shown(own as usize), "the player's own is seen");
    let grow = look().apron.margin_m;
    let want = TuftBlocker {
        min: [40.0 - grow, 48.0 - grow],
        max: [
            40.0 + f32::from(w) * 4.0 + grow,
            48.0 + f32::from(h) * 4.0 + grow,
        ],
        round: false,
    };
    assert_eq!(feed().tuft_blockers(&snap), [want]);
    // WP11.20c: and none in a crater with relief.
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let (atlas, why) = DecalAtlas::load(&look(), &assets);
    assert_eq!(why, None);
    let mut f = DecalFeed::new(&look(), &atlas);
    let flat = FlatGround { y: 0.0 };
    f.book_mut().add_crater([90.0, 70.0], 5.4, 0.0, &flat);
    f.book_mut().build(0.0, None);
    let got = f.tuft_blockers(&snap);
    assert_eq!((got.len(), got[0], got[1].round), (2, want, true));
    assert!((got[1].min[0] + got[1].max[0] - 180.0).abs() < 1e-3);
}

/// WP11.20c: on the ground of a map a shell in the water makes no crater: no mark, no tuft less, and the crater on the bank
/// beside it is not deepened. The flat craters of before fall where they fell.
#[test]
fn a_shell_in_the_water_leaves_nothing_in_the_book() {
    use sf_data::terrain::{TerrainLayer, TerrainTypes};
    let types = TerrainTypes::embedded();
    let id = |n: &str| types.id_of(n).unwrap();
    // 16 x 16 cells, water from x = 32 m.
    let ids = (0..256).map(|i| id(if i % 16 < 8 { "grass" } else { "water" }));
    let layer = TerrainLayer::new(16, 16, ids.collect()).unwrap();
    let heights = vec![0; 65 * 65];
    let map =
        sf_data::map::Map::from_parts(64, 64, 0.0, vec!["grass".into()], heights, vec![0; 4096]);
    let map = map.unwrap().with_terrain(layer, &types).unwrap();
    let ground = sf_render::TerrainGround::new(&map);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let snap = snapshot(&[]);
    let shell = |x: f32| FxEvent {
        pos: [x, 34.0],
        ..impact(6.0)
    };
    let mut l = look();
    for (relief, in_water) in [(true, 0), (false, 1)] {
        l.relief.enabled = relief;
        let (atlas, why) = DecalAtlas::load(&l, &assets);
        assert_eq!(why, None);
        let mut f = DecalFeed::new(&l, &atlas);
        let mut fire = |x: f32, now: f64| {
            f.frame(&snap, &ground, &[shell(x)], 1.0, now, &|_| false, None);
            let sizes: Vec<f32> = f.book().marks().iter().map(|m| m.size).collect();
            (sizes, f.tuft_blockers(&snap).len())
        };
        let (marks, bare) = fire(32.3, 0.0);
        assert_eq!((marks.len(), bare), (in_water, 0), "relief {relief}");
        if relief {
            let bank = fire(31.7, 1.0);
            assert_eq!((bank.0.len(), bank.1), (1, 1));
            assert_eq!(fire(32.3, 2.0), bank);
        }
    }
}

/// Mutation: a vehicle's scorch with the common factor (3.9 m), or a mark that ends before the wreck does.
#[test]
fn a_vehicle_wreck_has_a_wider_scorch_that_outlasts_it() {
    let l = look();
    let wide = marks_of(&l, &death(3.0, false));
    let (crater, size) = wide[0].expect("a mark");
    assert!(!crater);
    assert!((size - 5.1).abs() < 1e-5, "{size}");
    // A death that left no wreck keeps the common factor.
    let none = ev(
        FxKind::Death {
            wreck: false,
            structure: false,
        },
        3.0,
        [1.0, 1.0],
    );
    assert!((marks_of(&l, &none)[0].unwrap().1 - 3.9).abs() < 1e-5);
    let wreck_s = sf_data::sim_settings::SimSettings::embedded().wreck_ticks as f32
        / sf_math::TICKS_PER_SECOND as f32;
    assert_eq!(wreck_s, 30.0);
    // The mark is still at full strength when the wreck goes.
    assert!(l.scorch.lifetime_s - l.scorch.fade_s >= wreck_s);
    assert_eq!(l.scorch.lifetime_s, 90.0);
}
