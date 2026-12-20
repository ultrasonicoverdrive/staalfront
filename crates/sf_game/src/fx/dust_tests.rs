//! The dust behind moving vehicles (WP11.11p), through the same `FxPlayer::dust_trails` and `frame_with` the game
//! calls. `docs/rules/dust.md` lists the rules and the test that pins each.

use super::tests::{damaged_views, frame};
use super::*;
use sf_data::terrain::TerrainTypes;
use sf_math::{Facing, Fx, Vec2};
use sf_render::FlatGround;

const FULL: u32 = 400;

fn id_of(name: &str) -> u8 {
    TerrainTypes::embedded().id_of(name).unwrap()
}

fn on(name: &str) -> impl Fn(f32, f32) -> Option<u8> {
    let id = id_of(name);
    move |_, _| Some(id)
}

/// `items` as views of owner 0, all having covered `step_milli` thousandths of a cell along x (their facing)
/// in the last tick: 0.001 cell = 4 mm, so 100 is 8 m/s at 20 ticks a second.
fn snapshot(items: &[(&str, i32, i32)], step_milli: i64) -> SimSnapshot {
    let items: Vec<_> = items.iter().map(|&(r, x, y)| (r, x, y, FULL)).collect();
    let (mut views, table) = damaged_views(&items);
    for v in &mut views {
        v.prev_pos = Vec2::new(v.pos.x - Fx::from_ratio(step_milli, 1000), v.pos.y);
    }
    SimSnapshot::of_views(views, table)
}

/// One frame on the next tick: dust first, then the frame, as the runner does.
fn step(
    p: &mut FxPlayer,
    snap: &mut SimSnapshot,
    terrain: &dyn Fn(f32, f32) -> Option<u8>,
    f: &FxFrame,
    dt: f32,
) {
    snap.set_tick_for_test(snap.tick().0 + 1);
    let f = FxFrame { dt, ..*f };
    p.dust_trails(snap, &FlatGround::default(), terrain, &f);
    p.frame_with(snap, &FlatGround::default(), &NoAnchors, &f);
}

/// `frames` frames of 0.05 s; the dust puffs made in all.
fn run(
    p: &mut FxPlayer,
    snap: &mut SimSnapshot,
    terrain: &dyn Fn(f32, f32) -> Option<u8>,
    f: &FxFrame,
    frames: u32,
) -> u64 {
    for _ in 0..frames {
        step(p, snap, terrain, f, 0.05);
    }
    p.counters().dust_puffs
}

fn with(edit: impl Fn(&mut sf_data::effects::Dust)) -> FxPlayer {
    let mut effects = Effects::embedded();
    edit(&mut effects.dust);
    FxPlayer::new(effects, &UnitDefs::embedded()).unwrap()
}

fn soft(mut p: FxPlayer) -> FxPlayer {
    let look = SmokeLook::embedded();
    let frames = look.placeholder.grid * look.placeholder.grid;
    p.set_soft_smoke(Some((look, frames)));
    p
}

fn tank() -> SimSnapshot {
    snapshot(&[("light_tank", 3, 3)], 100)
}

/// A standing vehicle makes none, and neither does one slower than `min_speed_mps` (0.8 m/s: 10 thousandths of a
/// cell a tick is 0.8 m/s, 9 is 0.72).
#[test]
fn a_standing_vehicle_makes_no_dust() {
    let f = frame(1.0, 200.0);
    for step_milli in [0, 5, 9] {
        let mut p = FxPlayer::embedded();
        let mut snap = snapshot(&[("light_tank", 3, 3)], step_milli);
        assert_eq!(
            run(&mut p, &mut snap, &on("road"), &f, 40),
            0,
            "step {step_milli}"
        );
    }
    let mut p = FxPlayer::embedded();
    let mut snap = snapshot(&[("light_tank", 3, 3)], 11);
    assert!(
        run(&mut p, &mut snap, &on("road"), &f, 200) > 0,
        "0.88 m/s is moving"
    );
}

/// Twice the speed, twice the rate, up to the full speed (8 m/s) and no further (on the ore field's bare ground,
/// amount 1).
#[test]
fn dust_grows_with_speed_up_to_the_full_speed() {
    let f = frame(1.0, 200.0);
    let count = |step_milli: i64| {
        let mut p = FxPlayer::embedded();
        let mut snap = snapshot(&[("light_tank", 3, 3)], step_milli);
        run(&mut p, &mut snap, &on("ore"), &f, 600) as f64
    };
    let (two, four, eight, sixteen) = (count(25), count(50), count(100), count(200));
    // 600 frames of 0.05 s = 30 s; two sources, 14 a second at full: 840 at 8 m/s.
    assert!((eight - 840.0).abs() < 90.0, "full speed: {eight}");
    assert!((four / two - 2.0).abs() < 0.3, "{two} -> {four}");
    assert!((eight / four - 2.0).abs() < 0.3, "{four} -> {eight}");
    assert!((sixteen / eight - 1.0).abs() < 0.12, "{eight} -> {sixteen}");
}

/// The ground decides the amount: none on water and on bare rock, the loose earth of the ore field the most, less
/// on the road (packed earth), little on grass, none on a bridge deck; the amounts of the shipped table.
#[test]
fn the_ground_decides_the_amount() {
    let f = frame(1.0, 200.0);
    let count = |ground: &str| {
        let mut p = FxPlayer::embedded();
        let mut snap = tank();
        run(&mut p, &mut snap, &on(ground), &f, 600) as f64
    };
    assert_eq!(count("water"), 0.0, "none on water");
    assert_eq!(count("rock"), 0.0, "none on bare rock");
    let ore = count("ore");
    assert!((ore - 840.0).abs() < 90.0, "{ore}");
    let road = count("road");
    assert!((road / ore - 0.7).abs() < 0.08, "road {road} ore {ore}");
    let grass = count("grass");
    assert!((grass / ore - 0.35).abs() < 0.07, "grass {grass} ore {ore}");
    assert!(
        grass < road && road < ore,
        "less on the road, little on grass"
    );
    let bridge = count("bridge");
    assert_eq!(bridge, 0.0, "a bridge deck gives none");
    // No terrain under the unit (outside the map): none.
    let mut p = FxPlayer::embedded();
    let mut snap = tank();
    assert_eq!(run(&mut p, &mut snap, &|_, _| None, &f, 100), 0);
}

/// The colour is the terrain's, taken part of the way to the pale: the shipped numbers, and the disc that reaches
/// the renderer carries them, times the light a level ground gets (the effects pipeline does not light).
#[test]
fn the_colour_is_the_grounds_paled_and_lit_like_the_ground() {
    let p = FxPlayer::embedded();
    let tables = &p.tables.dust;
    let want = [
        ("grass", Some((156, 150, 109)), 0.35, 1.6, 1.4),
        ("road", Some((212, 195, 163)), 0.7, 3.6, 2.2),
        ("water", Some((48, 92, 90)), 0.0, 1.0, 0.5),
        ("rock", None, 0.0, 1.0, 0.5),
        ("ore", None, 1.0, 2.8, 2.0),
        ("bridge", None, 0.0, 1.0, 0.5),
    ];
    for (name, colour, amount, life, size) in want {
        let (def, a) = tables.ground(id_of(name)).unwrap();
        assert_eq!((a, def.life_s, def.size_m), (amount, life, size), "{name}");
        if let Some(colour) = colour {
            assert_eq!(def.colour, colour, "{name}");
        }
        // The colour is the look's, taken `lighten` towards the pale.
        let ground = sf_render::terrain_look::TerrainLooks::embedded()
            .look_for(name)
            .color;
        let lighten = Effects::embedded().dust.by_terrain[name].lighten;
        let pale = Effects::embedded().dust.pale;
        for (i, (g, d, q)) in [
            (ground[0], def.colour.0, pale.0),
            (ground[1], def.colour.1, pale.1),
            (ground[2], def.colour.2, pale.2),
        ]
        .into_iter()
        .enumerate()
        {
            let want = f32::from(g) + (f32::from(q) - f32::from(g)) * lighten;
            assert!((f32::from(d) - want).abs() <= 0.51, "{name} channel {i}");
        }
        assert!(!def.glow);
        assert_eq!(def.alpha, 0.60);
    }
    // The disc the renderer gets: premultiplied, the ground's dust colour in linear light times the light.
    let f = frame(1.0, 200.0);
    let rgb = |ground: &str, light: [f32; 3]| {
        let layer =
            sf_data::terrain::TerrainLayer::new(64, 64, vec![id_of(ground); 64 * 64]).unwrap();
        let mut p = FxPlayer::embedded();
        let mut snap = tank();
        for _ in 0..30 {
            snap.set_tick_for_test(snap.tick().0 + 1);
            let f = FxFrame { dt: 0.05, ..f };
            p.dust_of_frame(
                &DustInput {
                    on: true,
                    crowd: false,
                    terrain: Some(&layer),
                    light,
                },
                &snap,
                &FlatGround::default(),
                &f,
            );
            p.frame_with(&snap, &FlatGround::default(), &NoAnchors, &f);
        }
        let d = p.ground_dust().last().expect("a disc").color;
        assert!(d[3] > 0.0);
        [d[0] / d[3], d[1] / d[3], d[2] / d[3]]
    };
    let lin = |c: (u8, u8, u8)| [c.0, c.1, c.2].map(sf_render::style::srgb_to_linear);
    let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4);
    let (road, grass) = (lin((212, 195, 163)), lin((156, 150, 109)));
    assert!(close(rgb("road", [1.0; 3]), road));
    assert!(close(rgb("grass", [1.0; 3]), grass));
    let dusk = [0.5, 0.4, 0.3];
    assert!(close(
        rgb("road", dusk),
        [road[0] * 0.5, road[1] * 0.4, road[2] * 0.3]
    ));
}

/// `max_sources` holds: more vehicles than it, and the rest are skipped and counted.
#[test]
fn max_sources_holds() {
    let f = frame(1.0, 200.0);
    let mut p = with(|d| d.max_sources = 5);
    let items: Vec<_> = (0..20)
        .map(|i| ("light_tank", 1 + i % 5, 1 + i / 5))
        .collect();
    let mut snap = snapshot(&items, 100);
    run(&mut p, &mut snap, &on("road"), &f, 10);
    let c = p.counters();
    assert_eq!(c.dust_sources, 5);
    assert_eq!(c.dust_sources_capped, 10 * 15);
}

/// Over the cap, the vehicles nearest the middle of the screen keep the dust, the same ones every frame; not the
/// first in entity order (WP11.11p fix round). The camera of `frame` looks at cell (3, 3).
#[test]
fn the_cap_keeps_the_vehicles_nearest_the_middle_and_the_same_ones_every_frame() {
    let f = frame(1.0, 200.0);
    let mut p = with(|d| d.max_sources = 3);
    // Entities 0 to 2 at the sides of the view, 3 to 5 round its middle.
    let items = [
        ("light_tank", -1, 2),
        ("light_tank", 8, 2),
        ("light_tank", 8, 5),
        ("light_tank", 3, 3),
        ("light_tank", 3, 4),
        ("light_tank", 4, 3),
    ];
    let mut snap = snapshot(&items, 100);
    for frame_no in 0..5 {
        step(&mut p, &mut snap, &on("road"), &f, 0.05);
        assert_eq!(p.dust_kept(), vec![3, 4, 5], "frame {frame_no}");
        assert_eq!(p.counters().dust_sources, 3);
    }
    assert_eq!(p.counters().dust_sources_capped, 5 * 3);
    // Under the cap every one makes dust, in entity order.
    let mut p = with(|d| d.max_sources = 6);
    step(&mut p, &mut snap, &on("road"), &f, 0.05);
    assert_eq!(p.dust_kept(), vec![0, 1, 2, 3, 4, 5]);
}

/// A vehicle whose two sources are both on ground without dust (a bridge deck) takes no place under the cap: with
/// room for one source, the tank on the bridge nearest the middle leaves it to the one on the road.
#[test]
fn a_vehicle_on_a_bridge_does_not_use_a_source() {
    let f = frame(1.0, 200.0);
    let (bridge, road) = (id_of("bridge"), id_of("road"));
    let terrain = move |x: f32, _z: f32| Some(if x < 20.0 { bridge } else { road });
    let mut p = with(|d| d.max_sources = 1);
    let mut snap = snapshot(&[("light_tank", 3, 3), ("light_tank", 7, 3)], 100);
    let puffs = run(&mut p, &mut snap, &terrain, &f, 40);
    assert!(puffs > 0, "the tank on the road makes dust");
    assert_eq!(p.dust_kept(), vec![1]);
    assert_eq!(p.counters().dust_sources, 1);
    assert_eq!(p.counters().dust_sources_capped, 0);
}

/// Strategic zoom: none. Middle zoom: half.
#[test]
fn the_zoom_bands_scale_the_dust() {
    let count = |model_weight: f32, reference_px: f32| {
        let f = frame(model_weight, reference_px);
        let mut p = FxPlayer::embedded();
        let mut snap = tank();
        run(&mut p, &mut snap, &on("road"), &f, 600) as f64
    };
    let close = count(1.0, 200.0);
    assert_eq!(count(0.0, 20.0), 0.0, "strategic");
    let middle = count(0.5, 200.0);
    assert!(
        (middle / close - 0.5).abs() < 0.1,
        "close {close} middle {middle}"
    );
    let small = count(1.0, 40.0);
    assert!(
        (small / close - 0.5).abs() < 0.1,
        "a small picture is the middle band"
    );
}

/// A vehicle the local player does not see makes none; the one the scout sees does (the same world as the exhaust's
/// fog test).
#[test]
fn only_vehicles_the_player_sees_throw_dust() {
    use sf_sim::{Command, PlayerId, World, WorldConfig};
    let defs = UnitDefs::embedded();
    let world_with = |scout: (i32, i32)| {
        let world = World::new(WorldConfig::new(1).with_map_size(64, 64))
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        let mut world = crate::playfield::with_vision(world, &defs);
        let mid = |c: i32| Fx::from_int(c) + Fx::HALF;
        for (role, owner, (x, y)) in [("scout", 0, scout), ("light_tank", 1, (3, 3))] {
            world
                .schedule(
                    world.tick(),
                    PlayerId(0),
                    Command::SpawnUnit {
                        kind: sf_sim::Kind(defs.kind_of(role).unwrap()),
                        pos: Vec2::new(mid(x), mid(y)),
                        owner: PlayerId(owner),
                    },
                )
                .unwrap();
        }
        world.step();
        world.step();
        let mut snap = SimSnapshot::capture(&world);
        for v in snap.views_mut_for_test() {
            if v.owner.0 == 1 {
                v.prev_pos = Vec2::new(v.pos.x - Fx::from_ratio(100, 1000), v.pos.y);
            }
        }
        snap
    };
    let f = frame(1.0, 200.0);
    let mut seen = world_with((3, 4));
    let tank = seen.views().iter().position(|v| v.owner.0 == 1).unwrap();
    assert!(seen.view_shown(tank), "the scout sees the tank");
    let mut p = FxPlayer::embedded();
    assert!(run(&mut p, &mut seen, &on("road"), &f, 40) > 0);
    let mut hidden = world_with((50, 50));
    let tank = hidden.views().iter().position(|v| v.owner.0 == 1).unwrap();
    assert!(!hidden.view_shown(tank), "the tank is in the fog");
    let mut p = FxPlayer::embedded();
    assert_eq!(run(&mut p, &mut hidden, &on("road"), &f, 40), 0);
    assert_eq!(p.counters().dust_sources, 0);
}

/// A vehicle off the screen makes none.
#[test]
fn a_vehicle_off_the_screen_makes_no_dust() {
    let f = frame(1.0, 200.0);
    let mut p = FxPlayer::embedded();
    let mut snap = snapshot(&[("light_tank", 60, 60)], 100);
    assert_eq!(run(&mut p, &mut snap, &on("road"), &f, 40), 0);
}

/// Dust is refused above `pool_percent` (40 %) of the shared pool, long before the smoke's 75 %: the dust is the
/// first thing that goes under load, and the pool keeps its room.
#[test]
fn dust_goes_first_when_the_pool_fills() {
    let f = frame(1.0, 200.0);
    let cap = FxPlayer::embedded().limits().max_particles as usize;
    let fill = |p: &mut FxPlayer, n: usize| {
        p.bench_fill_smoke([20.0, 2.0, 20.0], 10.0, n);
    };
    let mut p = FxPlayer::embedded();
    fill(&mut p, cap * 39 / 100);
    let mut snap = tank();
    assert!(
        run(&mut p, &mut snap, &on("road"), &f, 40) > 0,
        "under the share"
    );
    assert_eq!(p.counters().dust_refused, 0);
    let mut p = FxPlayer::embedded();
    fill(&mut p, cap * 41 / 100);
    let mut snap = tank();
    assert_eq!(
        run(&mut p, &mut snap, &on("road"), &f, 40),
        0,
        "over the share"
    );
    assert!(p.counters().dust_refused > 0);
    assert!(
        p.pool_stats().alive as usize <= cap * 41 / 100 + 1,
        "dust added nothing to a pool past its share"
    );
    assert!(41 < p.limits().smoke_refuse_percent);
}

/// A tracked vehicle that turns on the spot throws a burst; a slight turn does not.
#[test]
fn a_pivot_turn_throws_dust() {
    let f = frame(1.0, 200.0);
    let turned = |steps: u8| {
        let mut p = FxPlayer::embedded();
        let (mut views, table) = damaged_views(&[("light_tank", 3, 3, FULL)]);
        views[0].prev_facing = Facing::new(0);
        views[0].facing = Facing::new(steps);
        let mut snap = SimSnapshot::of_views(views, table);
        run(&mut p, &mut snap, &on("road"), &f, 200)
    };
    assert_eq!(turned(2), 0, "below min_steps_per_tick (3)");
    // 14 a second, two sources, 10 s, on the road (amount 0.7): 196.
    let n = turned(3);
    assert!((140..=250).contains(&n), "{n}");
}

/// The movement class decides: tracked 1, wheeled 0.9, hover 0.4; infantry, vessels and structures none.
#[test]
fn only_vehicles_of_a_dust_class_throw_dust() {
    let f = frame(1.0, 200.0);
    let count = |role: &str| {
        let mut p = FxPlayer::embedded();
        let mut snap = snapshot(&[(role, 3, 3)], 100);
        run(&mut p, &mut snap, &on("road"), &f, 600) as f64
    };
    let tracked = count("light_tank");
    let wheeled = count("repair_truck");
    assert!((wheeled / tracked - 0.9).abs() < 0.1, "{tracked} {wheeled}");
    assert!(count("amphibious_transport") < tracked * 0.6, "hover");
    for role in ["rifleman", "gunboat", "refinery"] {
        assert_eq!(count(role), 0.0, "{role}");
    }
}

/// The puffs start behind the vehicle (it drives along +x), and the kick pushes them further back.
#[test]
fn the_dust_starts_behind_and_is_kicked_back() {
    let f = frame(1.0, 200.0);
    let mean_x = |kick: f32, wind: (f32, f32)| {
        let mut p = with(|d| {
            d.kick_mps = kick;
            d.wind_mps = wind;
        });
        let mut snap = tank();
        run(&mut p, &mut snap, &on("road"), &f, 40);
        let xs: Vec<f32> = p.pool.ground_positions().map(|q| q[0]).collect();
        assert!(!xs.is_empty());
        xs.iter().sum::<f32>() / xs.len() as f32
    };
    // The tank is at cell 3.5: 14 m. The sources are `rear_share` 0.45 of its length (1.2 cells = 4.8 m) behind:
    // 11.84 m.
    let still = mean_x(0.0, (0.0, 0.0));
    assert!((still - 11.84).abs() < 0.3, "{still}");
    assert!(
        mean_x(0.7, (0.0, 0.0)) < still - 0.2,
        "the kick pushes back"
    );
    assert!(
        mean_x(0.0, (0.35, 0.0)) > still + 0.1,
        "the wind drifts them"
    );
}

/// `enabled: false` makes none and leaves the pool's generator alone: the effects frames are the ones without a
/// call.
#[test]
fn a_disabled_dust_changes_nothing() {
    let f = frame(1.0, 200.0);
    let mut off = with(|d| d.enabled = false);
    let mut never = FxPlayer::embedded();
    let (mut a, mut b) = (tank(), tank());
    for _ in 0..40 {
        step(&mut off, &mut a, &on("road"), &f, 0.05);
        b.set_tick_for_test(b.tick().0 + 1);
        never.frame_with(
            &b,
            &FlatGround::default(),
            &NoAnchors,
            &FxFrame { dt: 0.05, ..f },
        );
    }
    assert_eq!(off.counters().dust_puffs, 0);
    assert_eq!(off.pool.ground_len(), 0);
    assert!(off.ground_dust().is_empty());
    assert_eq!(
        off.pool.positions().collect::<Vec<_>>(),
        never.pool.positions().collect::<Vec<_>>()
    );
    assert_eq!(off.pool_stats(), never.pool_stats());
}

/// `--dust off` through the call the runner makes: no puff, and the pool (positions, counters, and so its
/// generator) is the one of a player the dust was never called on, frame for frame; `--dust on` through the same
/// call makes dust. The layer is a real one: road under the tank.
#[test]
fn dust_switched_off_is_the_frame_without_dust() {
    let f = frame(1.0, 200.0);
    let layer = sf_data::terrain::TerrainLayer::new(64, 64, vec![id_of("road"); 64 * 64]).unwrap();
    let input = |on: bool| DustInput {
        on,
        crowd: false,
        terrain: Some(&layer),
        light: [1.0; 3],
    };
    let mut off = FxPlayer::embedded();
    let mut never = FxPlayer::embedded();
    let mut with = FxPlayer::embedded();
    let (mut a, mut b, mut c) = (tank(), tank(), tank());
    for _ in 0..40 {
        let f = FxFrame { dt: 0.05, ..f };
        for (p, snap, switch) in [
            (&mut off, &mut a, Some(false)),
            (&mut never, &mut b, None),
            (&mut with, &mut c, Some(true)),
        ] {
            snap.set_tick_for_test(snap.tick().0 + 1);
            if let Some(on) = switch {
                p.dust_of_frame(&input(on), snap, &FlatGround::default(), &f);
            }
            p.frame_with(snap, &FlatGround::default(), &NoAnchors, &f);
        }
        assert_eq!(
            off.pool.positions().collect::<Vec<_>>(),
            never.pool.positions().collect::<Vec<_>>()
        );
        assert_eq!(off.instances, never.instances);
        assert!(off.ground_dust().is_empty(), "nothing for the ground draw");
    }
    assert_eq!(off.counters().dust_puffs, 0);
    assert_eq!(off.counters().dust_discs, 0);
    assert_eq!(off.pool_stats(), never.pool_stats());
    // The generator was not drawn from: the next chance is the same on both.
    assert_eq!(off.pool.chance(0.5), never.pool.chance(0.5));
    assert!(with.counters().dust_puffs > 0, "on makes dust");
    assert!(
        !with.ground_dust().is_empty(),
        "and hands it to the ground draw"
    );
    assert_eq!(
        with.counters().dust_discs as usize,
        with.ground_dust().len()
    );
}

/// The ground under a point: metres to the 4 m gameplay cell of the map's layer; none outside it or without one.
#[test]
fn the_ground_under_a_source_is_the_cell_of_the_maps_layer() {
    let (grass, road, water) = (id_of("grass"), id_of("road"), id_of("water"));
    // 3 x 2 cells: grass road water / water grass road.
    let layer =
        sf_data::terrain::TerrainLayer::new(3, 2, vec![grass, road, water, water, grass, road])
            .unwrap();
    let at = |x: f32, z: f32| terrain_under(Some(&layer), x, z);
    assert_eq!(at(0.1, 0.1), Some(grass));
    assert_eq!(at(3.9, 3.9), Some(grass));
    assert_eq!(at(4.0, 0.0), Some(road));
    assert_eq!(at(11.9, 3.0), Some(water));
    assert_eq!(at(0.0, 4.0), Some(water));
    assert_eq!(at(9.0, 7.9), Some(road));
    assert_eq!(at(12.0, 1.0), None);
    assert_eq!(at(1.0, 8.0), None);
    assert_eq!(at(-0.1, 1.0), None);
    assert_eq!(at(1.0, -0.1), None);
    assert_eq!(terrain_under(None, 1.0, 1.0), None);
    // Through the game's call: a tank on a map of water makes none, on a map of road it does.
    let f = frame(1.0, 200.0);
    let count = |id: u8| {
        let layer = sf_data::terrain::TerrainLayer::new(64, 64, vec![id; 64 * 64]).unwrap();
        let mut p = FxPlayer::embedded();
        let mut snap = tank();
        for _ in 0..100 {
            snap.set_tick_for_test(snap.tick().0 + 1);
            p.dust_of_frame(
                &DustInput {
                    on: true,
                    crowd: false,
                    terrain: Some(&layer),
                    light: [1.0; 3],
                },
                &snap,
                &FlatGround::default(),
                &FxFrame { dt: 0.05, ..f },
            );
        }
        p.counters().dust_puffs
    };
    assert_eq!(count(water), 0);
    assert!(count(road) > 0);
}

/// The same input gives the same picture twice.
#[test]
fn the_dust_is_the_same_every_time() {
    let f = frame(1.0, 200.0);
    let once = || {
        let mut p = soft(FxPlayer::embedded());
        let mut snap = snapshot(&[("light_tank", 3, 3), ("repair_truck", 3, 5)], 100);
        run(&mut p, &mut snap, &on("road"), &f, 100);
        assert!(!p.ground_dust().is_empty());
        p.ground_dust().to_vec()
    };
    assert_eq!(once(), once());
}

/// Dust is presentation: it reads the snapshot and writes none of it, so a world stepped with the dust called
/// every tick ends on the checksum of the same world stepped without.
#[test]
fn the_checksum_of_a_world_is_the_same_with_dust_on_and_off() {
    use sf_sim::{Command, PlayerId, World, WorldConfig};
    let defs = UnitDefs::embedded();
    let make = || {
        let mut world = World::new(WorldConfig::new(7).with_map_size(32, 32))
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        let mid = |c: i32| Fx::from_int(c) + Fx::HALF;
        for (i, role) in ["light_tank", "repair_truck", "heavy_tank"]
            .into_iter()
            .enumerate()
        {
            let at = Vec2::new(mid(4 + 2 * i as i32), mid(4));
            world
                .schedule(
                    world.tick(),
                    PlayerId(0),
                    Command::SpawnUnit {
                        kind: sf_sim::Kind(defs.kind_of(role).unwrap()),
                        pos: at,
                        owner: PlayerId(0),
                    },
                )
                .unwrap();
        }
        world
    };
    let run_world = |with_dust: bool| {
        let mut world = make();
        let mut p = FxPlayer::embedded();
        let f = frame(1.0, 200.0);
        let mut moved = 0;
        for tick in 0..120 {
            if tick == 3 {
                let ids: Vec<_> = SimSnapshot::capture(&world)
                    .views()
                    .iter()
                    .map(|v| v.id)
                    .collect();
                for id in ids {
                    let _ = world.schedule(
                        world.tick(),
                        PlayerId(0),
                        Command::MoveTo {
                            ids: vec![id],
                            target: Vec2::new(Fx::from_int(20), Fx::from_int(20)),
                        },
                    );
                }
            }
            world.step();
            let snap = SimSnapshot::capture(&world);
            if with_dust {
                p.dust_trails(&snap, &FlatGround::default(), &on("road"), &f);
                moved += p.counters().dust_sources;
            }
        }
        (world.checksum_history().last().copied(), moved)
    };
    let (off, _) = run_world(false);
    let (on_, moved) = run_world(true);
    assert!(moved > 0, "the units moved and threw dust");
    assert_eq!(on_, off);
}

/// A placeholder of the crowd scene (no stats) throws dust only under the benchmark switch.
#[test]
fn the_crowd_throws_dust_only_for_the_benchmark() {
    let f = frame(1.0, 200.0);
    let count = |crowd: bool, has_stats: bool| {
        let mut p = FxPlayer::embedded();
        p.dust_crowd = crowd;
        let (mut views, table) = damaged_views(&[("light_tank", 3, 3, FULL)]);
        views[0].has_stats = has_stats;
        views[0].prev_pos = Vec2::new(views[0].pos.x - Fx::from_ratio(75, 1000), views[0].pos.y);
        let mut snap = SimSnapshot::of_views(views, table);
        run(&mut p, &mut snap, &on("road"), &f, 600)
    };
    assert_eq!(count(false, false), 0);
    // As much as the class of `dust.bench_crowd` (tracked, the light tank's own class) at the same speed.
    let (crowd, tank) = (count(true, false) as f64, count(false, true) as f64);
    assert!(tank > 100.0, "{tank}");
    assert!(
        (crowd / tank - 1.0).abs() < 0.1,
        "crowd {crowd} tank {tank}"
    );
}

/// Dust never carries the glow class marker (blend alpha 0: the effects pipeline adds such a colour instead of
/// blending it, and the bloom takes only that). Every disc of every ground has a blend alpha above 0, with the soft
/// smoke on and off. `sf_render gpu::bloom_gpu` draws such discs and reads the bloom's emissive target: zero.
#[test]
fn dust_never_carries_blend_alpha_0() {
    let f = frame(1.0, 200.0);
    for name in ["grass", "road", "ore"] {
        let (def, amount) = FxPlayer::embedded()
            .tables
            .dust
            .ground(id_of(name))
            .unwrap();
        assert!(!def.glow && def.alpha > 0.0 && amount > 0.0, "{name}");
        for mut p in [FxPlayer::embedded(), soft(FxPlayer::embedded())] {
            let mut snap = tank();
            run(&mut p, &mut snap, &on(name), &f, 60);
            assert!(!p.ground_dust().is_empty(), "{name}");
            assert!(
                p.ground_dust().iter().all(|i| i.color[3] > 0.0),
                "{name}: no glow-class disc"
            );
        }
    }
}

/// Dust is drawn by the ground draw only (`Renderer::set_ground_effects`: the effects pipeline, in the scene pass,
/// before the models), never by the smoke pass or by the effects draw after the models, with the soft smoke on
/// and off. So it is hazed by the composite like the ground it lies on, it cannot write the haze mask (the effects
/// pipeline has an empty write mask there), and a unit is never under it. `sf_render gpu::haze_gpu` draws the
/// shipped dust that way and reads all three.
#[test]
fn dust_is_drawn_before_the_models_and_by_no_other_pass() {
    let f = frame(1.0, 200.0);
    for mut p in [FxPlayer::embedded(), soft(FxPlayer::embedded())] {
        let mut snap = tank();
        run(&mut p, &mut snap, &on("road"), &f, 30);
        assert!(p.pool.ground_len() > 0);
        assert_eq!(p.pool.len(), p.pool.ground_len(), "only dust is alive");
        assert_eq!(p.ground_dust().len(), p.pool.ground_len());
        assert!(p.puffs().is_empty(), "no dust in the smoke pass");
        assert!(
            p.instances.is_empty(),
            "no dust in the effects draw after the models"
        );
    }
}

#[test]
fn the_games_dust_carries_the_shipped_curve() {
    let mut p = FxPlayer::embedded();
    let f = frame(1.0, 200.0);
    let mut snap = tank();
    let road = on("road");
    // Spawn dust on road and age it to 30% of its road life (3.6 s * 0.3 = 1.08 s).
    run(&mut p, &mut snap, &road, &f, 10);
    let still = SimSnapshot::blank();
    let dt = 3.6 * 0.3;
    let f_age = FxFrame {
        dt: 0.0,
        ..frame(1.0, 200.0)
    };
    p.pool.update(dt);
    p.frame(&still, &FlatGround { y: 0.0 }, &f_age);
    let alpha = p
        .ground_dust()
        .iter()
        .map(|i| i.color[3])
        .fold(0.0_f32, f32::max);
    // With plateau A, t = 0.314..=0.439 is still inside the 0.08..=0.6 plateau, so alpha is 0.60 * 1.0 = 0.60.
    assert!(
        (alpha - 0.60).abs() < 1e-5,
        "expected dust alpha on plateau (0.60), got {alpha}"
    );
}
