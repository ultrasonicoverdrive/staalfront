//! The dust behind moving vehicles (WP11.11p), through the same `FxPlayer::dust_trails` and `frame_with` the game
//! calls. `docs/rules/dust.md` lists the rules and the test that pins each.

use super::tests::{damaged_views, frame};
use super::*;
use sf_data::terrain::TerrainTypes;
use sf_math::{Facing, Fx, Vec2};
use sf_render::FlatGround;
use sf_render::glam::{Mat4, Vec3, Vec4};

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

/// Twice the speed, twice the rate, up to the full speed (8 m/s) and no further.
#[test]
fn dust_grows_with_speed_up_to_the_full_speed() {
    let f = frame(1.0, 200.0);
    let count = |step_milli: i64| {
        let mut p = FxPlayer::embedded();
        let mut snap = snapshot(&[("light_tank", 3, 3)], step_milli);
        run(&mut p, &mut snap, &on("road"), &f, 600) as f64
    };
    let (two, four, eight, sixteen) = (count(25), count(50), count(100), count(200));
    // 600 frames of 0.05 s = 30 s; two sources, 7 a second at full: 420 at 8 m/s.
    assert!((eight - 420.0).abs() < 60.0, "full speed: {eight}");
    assert!((four / two - 2.0).abs() < 0.3, "{two} -> {four}");
    assert!((eight / four - 2.0).abs() < 0.3, "{four} -> {eight}");
    assert!((sixteen / eight - 1.0).abs() < 0.12, "{eight} -> {sixteen}");
}

/// The ground decides the amount: none on water, the road (packed earth) the most, grass little; the amounts of
/// the shipped table.
#[test]
fn the_ground_decides_the_amount() {
    let f = frame(1.0, 200.0);
    let count = |ground: &str| {
        let mut p = FxPlayer::embedded();
        let mut snap = tank();
        run(&mut p, &mut snap, &on(ground), &f, 600) as f64
    };
    assert_eq!(count("water"), 0.0, "none on water");
    let road = count("road");
    assert!((road - 420.0).abs() < 60.0, "{road}");
    let grass = count("grass");
    assert!(
        (grass / road - 0.35).abs() < 0.07,
        "grass {grass} road {road}"
    );
    assert!(count("bridge") < grass, "a bridge is a thin haze");
    // No terrain under the unit (outside the map): none.
    let mut p = FxPlayer::embedded();
    let mut snap = tank();
    assert_eq!(run(&mut p, &mut snap, &|_, _| None, &f, 100), 0);
}

/// The colour is the terrain's, taken part of the way to the pale: the shipped numbers, and the puff that reaches
/// the pass carries them.
#[test]
fn the_colour_is_the_grounds_paled() {
    let p = FxPlayer::embedded();
    let tables = &p.tables.dust;
    let want = [
        ("grass", (136, 132, 87), 0.35, 1.0, 0.5),
        ("road", (193, 166, 121), 1.0, 1.6, 0.65),
        ("water", (48, 92, 90), 0.0, 1.0, 0.5),
        ("rock", (0, 0, 0), 0.5, 1.2, 0.55),
        ("ore", (0, 0, 0), 0.7, 1.4, 0.6),
        ("bridge", (0, 0, 0), 0.25, 0.9, 0.45),
    ];
    for (name, colour, amount, life, size) in want {
        let (def, a) = tables.ground(id_of(name)).unwrap();
        assert_eq!((a, def.life_s, def.size_m), (amount, life, size), "{name}");
        if colour != (0, 0, 0) {
            assert_eq!(def.colour, colour, "{name}");
        }
        // The colour is the look's, taken `lighten` towards the pale: never further from the ground than that.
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
        assert_eq!(def.glow, false);
        assert_eq!(def.alpha, 0.14);
    }
    // The puff the pass gets: grass dust and road dust differ and each is its ground's colour in linear light.
    let f = frame(1.0, 200.0);
    let tint = |ground: &str| {
        let mut p = soft(FxPlayer::embedded());
        let mut snap = tank();
        run(&mut p, &mut snap, &on(ground), &f, 30);
        let t = p.puffs().last().expect("a puff").tint;
        [t[0], t[1], t[2]]
    };
    let lin = |c: (u8, u8, u8)| [c.0, c.1, c.2].map(sf_render::style::srgb_to_linear);
    assert_eq!(tint("road"), lin((193, 166, 121)));
    assert_eq!(tint("grass"), lin((136, 132, 87)));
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
    // 14 a second, two sources, 10 s: 280.
    let n = turned(3);
    assert!((200..=360).contains(&n), "{n}");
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
        let xs: Vec<f32> = p.pool.positions().map(|q| q[0]).collect();
        assert!(!xs.is_empty());
        xs.iter().sum::<f32>() / xs.len() as f32
    };
    // The tank is at cell 3.5: 14 m. The sources are half its length (0.8 of a light tank, 1.2 cells = 4.8 m) behind: 10.16 m.
    let still = mean_x(0.0, (0.0, 0.0));
    assert!((still - 10.16).abs() < 0.3, "{still}");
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
    assert_eq!(
        off.pool.positions().collect::<Vec<_>>(),
        never.pool.positions().collect::<Vec<_>>()
    );
    assert_eq!(off.pool_stats(), never.pool_stats());
}

/// The same input gives the same picture twice.
#[test]
fn the_dust_is_the_same_every_time() {
    let f = frame(1.0, 200.0);
    let once = || {
        let mut p = soft(FxPlayer::embedded());
        let mut snap = snapshot(&[("light_tank", 3, 3), ("repair_truck", 3, 5)], 100);
        run(&mut p, &mut snap, &on("road"), &f, 100);
        p.puffs().to_vec()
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

// ---------------------------------------------------------------------------------------------------------------
// Readability: the dust over a vehicle's body.

/// The dust opacity over a body disc, mean and peak, seen from `view`: a puff covers a sample when the sample lies
/// inside its disc across the line of sight and the puff is not behind it (an upper bound: soft edges and the
/// flipbook's density are not discounted, and a puff just behind the body surface counts).
fn veil_over(puffs: &[SmokeInstance], view: &Mat4, centre: [f32; 2], radius_m: f32) -> (f32, f32) {
    // The shader's own numbers: a puff's alpha falls to 0 over `fade_m` in front of the surface behind it, measured
    // from the puff's front, which stands `thickness` of its radius in front of its middle (`smoke.wgsl`).
    let soft = SmokeLook::embedded().soft;
    let to_view = |p: Vec3| {
        let v = *view * Vec4::new(p.x, p.y, p.z, 1.0);
        Vec3::new(v.x, v.y, -v.z)
    };
    let mut samples = Vec::new();
    for ring in 0..4 {
        let r = radius_m * (ring as f32 + 0.5) / 4.0;
        let n = 6 + 6 * ring;
        for k in 0..n {
            let a = std::f32::consts::TAU * (k as f32 + 0.5 * ring as f32) / n as f32;
            for h in [0.3, 0.9, 1.5] {
                samples.push(Vec3::new(
                    centre[0] + r * a.cos(),
                    h,
                    centre[1] + r * a.sin(),
                ));
            }
        }
    }
    let (mut sum, mut peak) = (0.0, 0.0_f32);
    for s in &samples {
        let sv = to_view(*s);
        let mut clear = 1.0_f32;
        for p in puffs {
            let pv = to_view(Vec3::new(
                p.position_size[0],
                p.position_size[1],
                p.position_size[2],
            ));
            let radius = p.position_size[3] * 0.5;
            let lateral = (pv.x - sv.x).hypot(pv.y - sv.y);
            if lateral >= radius {
                continue;
            }
            // In front of the sample or not at all, and faded by the gap to it.
            let front = pv.z - soft.thickness * radius;
            let fade = ((sv.z - front) / soft.fade_m).clamp(0.0, 1.0);
            // The soft edge of the card: the density falls from the middle out (an upper bound: a flat top
            // inside 70 % of the radius).
            let edge = (1.0 - lateral / radius) / 0.3;
            clear *= 1.0 - p.tint[3].min(1.0) * fade * edge.clamp(0.0, 1.0);
        }
        let opacity = 1.0 - clear;
        sum += opacity;
        peak = peak.max(opacity);
    }
    (sum / samples.len() as f32, peak)
}

/// A camera at `pitch_deg` looking at `target`, `distance` metres away.
fn camera(pitch_deg: f32, target: [f32; 3], distance: f32) -> (Mat4, FxFrame) {
    let pitch = pitch_deg.to_radians();
    let eye = Vec3::new(target[0], target[1], target[2])
        + Vec3::new(0.0, pitch.sin(), pitch.cos()) * distance;
    let view = sf_render::glam::camera::rh::view::look_at_mat4(eye, Vec3::from(target), Vec3::Y);
    let proj = sf_render::glam::camera::rh::proj::directx::perspective(0.8, 16.0 / 9.0, 0.1, 500.0);
    let f = FxFrame {
        view_proj: proj * view,
        ..frame(1.0, 200.0)
    };
    (view, f)
}

/// The worst case this test measures: nine light tanks in a block, three abreast and three deep, each one body
/// length (the collision body, 2.2 cells = 8.8 m) from the next so that the ones behind drive through the dust of
/// the ones ahead, all at full speed on the dustiest ground (the road), seen from 45, 60 and 80 degrees. The
/// opacity is read over the body disc (2/3 of the model length across, three heights) of the middle tank and of
/// the one behind it, every frame of the last two seconds of a 6 second run. The mean over the body stays under
/// `dust.body_veil_max`, which `terrain_readability.rs` proves the three limits hold with.
#[test]
fn a_vehicle_in_its_own_and_its_neighbours_dust_keeps_the_body_veil_budget() {
    let budget = Effects::embedded().dust.body_veil_max;
    let mut worst = (0.0_f32, 0.0_f32);
    for pitch in [45.0, 60.0, 80.0] {
        let mut p = soft(FxPlayer::embedded());
        let mut items = Vec::new();
        for row in 0..3 {
            for col in 0..3 {
                items.push(("light_tank", 4 + col, 4 + row));
            }
        }
        let mut snap = snapshot(&items, 100);
        // One collision body (2.2 cells) between the middles, abreast and in line.
        for (n, v) in snap.views_mut_for_test().iter_mut().enumerate() {
            let (col, row) = ((n % 3) as i64, (n / 3) as i64);
            v.pos = Vec2::new(
                Fx::from_ratio(4500 + 2200 * col, 1000),
                Fx::from_ratio(4500 + 2200 * row, 1000),
            );
            v.prev_pos = v.pos;
        }
        let len_m = 1.2 * 4.0;
        for frame_no in 0..120 {
            // The block drives on: 0.1 cell a tick (8 m/s), one tick a frame, the camera with it.
            for v in snap.views_mut_for_test() {
                v.prev_pos = v.pos;
                v.pos = Vec2::new(v.pos.x + Fx::from_ratio(100, 1000), v.pos.y);
            }
            let middle = vec2_cells_to_metres(snap.views()[4].pos);
            let (view, f) = camera(pitch, [middle[0], 0.0, middle[1]], 40.0);
            step(&mut p, &mut snap, &on("road"), &f, 0.05);
            if frame_no < 80 {
                continue;
            }
            for v in snap.views().iter() {
                let c = vec2_cells_to_metres(v.pos);
                let (mean, peak) = veil_over(p.puffs(), &view, c, len_m / 3.0);
                worst = (worst.0.max(mean), worst.1.max(peak));
            }
        }
    }
    println!(
        "dust over a body: mean {:.4}, peak {:.3} (budget {budget})",
        worst.0, worst.1
    );
    assert!(
        worst.0 <= budget,
        "mean {} over the budget {budget}",
        worst.0
    );
    assert!(worst.0 > 0.0, "the measurement sees the dust");
}

/// A placeholder of the crowd scene (no stats) throws dust only under the benchmark switch.
#[test]
fn the_crowd_throws_dust_only_for_the_benchmark() {
    let f = frame(1.0, 200.0);
    let count = |crowd: bool| {
        let mut p = FxPlayer::embedded();
        p.set_dust_crowd(crowd);
        let (mut views, table) = damaged_views(&[("light_tank", 3, 3, FULL)]);
        views[0].has_stats = false;
        views[0].prev_pos = Vec2::new(views[0].pos.x - Fx::from_ratio(75, 1000), views[0].pos.y);
        let mut snap = SimSnapshot::of_views(views, table);
        run(&mut p, &mut snap, &on("road"), &f, 100)
    };
    assert_eq!(count(false), 0);
    assert!(count(true) > 0);
}

/// Dust is smoke class in both draws: never the glow class marker (blend alpha 0, the bloom's emissive target takes
/// only that), and with the soft smoke on it goes to the smoke pass (`puffs`), not to the effects pass at all, so it
/// writes nothing into the haze mask (which only the unit pipelines write; effects have an empty write mask).
#[test]
fn dust_is_smoke_class_so_it_never_glows_and_never_writes_the_haze_mask() {
    let f = frame(1.0, 200.0);
    let (_, def_alpha) = {
        let p = FxPlayer::embedded();
        let (d, _) = p.tables.dust.ground(id_of("road")).unwrap();
        (d.glow, d.alpha)
    };
    assert!(def_alpha > 0.0);
    assert!(!FxPlayer::embedded().tables.dust.ground(id_of("road")).unwrap().0.glow);
    // Flat discs: every dust instance has blend alpha above 0.
    let mut p = FxPlayer::embedded();
    let mut snap = tank();
    run(&mut p, &mut snap, &on("road"), &f, 30);
    assert!(p.pool.len() > 0);
    assert!(p.instances.iter().all(|i| i.color[3] > 0.0), "no glow-class instance");
    // Soft smoke: the puffs carry the dust, the effects pass gets none of it.
    let mut p = soft(FxPlayer::embedded());
    let mut snap = tank();
    run(&mut p, &mut snap, &on("road"), &f, 30);
    assert!(!p.puffs().is_empty());
    assert!(p.puffs().iter().all(|q| q.tint[3] > 0.0));
    assert!(p.instances.is_empty(), "dust is not drawn by the effects pass");
}
