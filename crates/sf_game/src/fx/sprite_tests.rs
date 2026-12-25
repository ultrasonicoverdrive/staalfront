//! The fight as sprites (WP11.11q1c), through the same `FxPlayer` the game calls (`docs/rules/effects.md`, section 12).

use std::path::Path;

use super::tests::{death, fire, frame, hit, projectile_snapshot, snapshot_at, weapon};
use super::*;
use sf_data::sprite_table::SpriteTable;
use sf_render::FlatGround;
use sf_render::sprite::{SpriteEntry, SpriteInstance, SpriteSheet};
use sf_render::style::srgb_to_linear;

fn entries() -> Vec<SpriteEntry> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    SpriteSheet::load(&assets).unwrap().entries
}

fn book_of(table: &SpriteTable) -> SpriteBook {
    SpriteBook::new(table, &entries(), &UnitDefs::embedded()).unwrap()
}

fn player_of(table: &SpriteTable) -> FxPlayer {
    let mut p = FxPlayer::embedded();
    p.set_sprites(Some(book_of(table)));
    p
}

/// The shipped table with room for everything.
fn roomy() -> SpriteTable {
    let mut t = SpriteTable::embedded();
    t.fill.max_fill_screens = 1000.0;
    t.lights.max_light_screens = 1000.0;
    t
}

fn now() -> FxFrame {
    FxFrame {
        dt: 0.0,
        ..frame(1.0, 200.0)
    }
}

/// How many sprites of `name` there are.
fn count(p: &FxPlayer, name: &str) -> usize {
    of(p, name).len()
}

fn of(p: &FxPlayer, name: &str) -> Vec<SpriteInstance> {
    let k = entries().iter().position(|e| e.name == name).unwrap() as f32;
    let (sprites, _) = p.sprites_and_lights();
    sprites.iter().copied().filter(|s| s.anim[0] == k).collect()
}

/// What `events` (of tick 0) show at once.
fn shown(events: &[FxEvent]) -> FxPlayer {
    let mut p = player_of(&roomy());
    p.push_events(events);
    p.frame(&snapshot_at(1), &FlatGround::default(), &now());
    p
}

fn on(mut e: FxEvent, body_m: f32) -> FxEvent {
    if let FxKind::Impact { body, .. } = &mut e.kind {
        *body = (body_m * 4.0) as u8;
    }
    e
}

/// Counts, light radius and light time of every row, read from the table itself.
#[test]
fn every_row_of_the_table_gives_its_sprites_and_its_light() {
    let table = roomy();
    let names = entries();
    let check = |what: &str,
                 p: &FxPlayer,
                 pieces: &[&[sf_data::sprite_table::Piece]],
                 light: &Option<sf_data::sprite_table::Light>| {
        for e in &names {
            let want: u32 = pieces
                .iter()
                .flat_map(|l| l.iter())
                // What comes later is not there yet: the_second_fireball_of_a_death_comes_later.
                .filter(|q| q.entry == e.name && q.delay_ms == 0)
                .map(|q| q.count)
                .sum();
            assert_eq!(count(p, &e.name), want as usize, "{what}: {}", e.name);
        }
        let (_, lights) = p.sprites_and_lights();
        assert_eq!(lights.len(), usize::from(light.is_some()), "{what}");
        if let Some(l) = light {
            assert_eq!(lights[0].pos_radius[3], l.radius_m, "{what}");
            let red = srgb_to_linear(l.colour.0) * l.strength;
            assert!((lights[0].light[0] - red).abs() < 1e-4, "{what}");
        }
        // The discs and puffs of the same event are not made as well.
        assert_eq!(
            (p.pool_stats().spawned, p.instances.len()),
            (0, 0),
            "{what}"
        );
    };
    for w in UnitDefs::embedded().weapons() {
        let row = table.fire_of(&w.id, &w.damage_type).unwrap();
        check(&w.id, &shown(&[fire(w.kind)]), &[&row.pieces], &row.light);
        let row = table.impact_of(&w.damage_type).unwrap();
        let man = shown(&[on(hit(w.kind, true, false), 1.6)]);
        check(&w.id, &man, &[&row.pieces], &row.light);
        let tank = shown(&[on(hit(w.kind, true, false), 6.0)]);
        check(&w.id, &tank, &[&row.pieces, &row.armour], &row.light);
    }
    let miss = shown(&[hit(weapon("cannon"), false, false)]);
    check("miss", &miss, &[&table.miss.pieces], &table.miss.light);
    for (row, size, structure) in [
        (&table.death.infantry, 1.6, false),
        (&table.death.small, 4.8, false),
        (&table.death.vehicle, 6.0, false),
        (&table.death.structure, 8.0, true),
    ] {
        let p = shown(&[death(size, structure)]);
        check("death", &p, &[&row.pieces], &row.light);
    }
}

/// Two muzzles 1 m to each side of a barrel that points up along +Z.
struct Twin;
const BARREL: [f32; 3] = [0.0, 0.6, 0.8];

impl Anchors for Twin {
    fn anchor(&self, _: u32, _: &str, n: usize, _: f32) -> Option<[f32; 3]> {
        Some([if n.is_multiple_of(2) { 11.0 } else { 13.0 }, 2.0, 12.0])
    }

    fn anchor_pose(&self, slot: u32, prefix: &str, n: usize, alpha: f32) -> Option<AnchorPose> {
        self.anchor(slot, prefix, n, alpha)
            .map(|p| (p, Some(BARREL)))
    }
}

#[test]
fn a_twin_gun_alternates_and_its_flash_lies_along_the_barrel() {
    let ground = FlatGround::default();
    let shot = |tick| FxEvent {
        tick,
        shooter: 4,
        ..fire(weapon("twin_cannon"))
    };
    let mut xs = Vec::new();
    let mut p = player_of(&roomy());
    for t in 0..4 {
        p.push_events(&[shot(t)]);
        // Each flash is over before the next.
        p.frame_with(
            &snapshot_at(t as u32 + 1),
            &ground,
            &Twin,
            &FxFrame { dt: 0.1, ..now() },
        );
        let flash = of(&p, "muzzle_cannon");
        assert_eq!(flash.len(), 1);
        assert_eq!(flash[0].axis_mode[..3], BARREL);
        assert_eq!(flash[0].pos_scale[1], 2.0);
        xs.push(flash[0].pos_scale[0]);
    }
    assert_eq!(xs, [11.0, 13.0, 11.0, 13.0]);
    // Without an anchor: level, along the facing (64 of 256 steps = +Z).
    let p = shown(&[FxEvent {
        facing: 64,
        ..fire(weapon("cannon"))
    }]);
    let a = of(&p, "muzzle_cannon")[0].axis_mode;
    assert!(
        a[0].abs() < 1e-5 && a[1] == 0.0 && (a[2] - 1.0).abs() < 1e-5,
        "{a:?}"
    );
}

#[test]
fn a_streak_flies_from_its_muzzle_to_its_own_hit_which_waits_for_it() {
    let gun = weapon("tower_gun");
    let shot = |x: f32| FxEvent {
        pos: [x, 6.0],
        ..fire(gun)
    };
    let struck = |x: f32| FxEvent {
        pos: [x, 18.0],
        ..on(hit(gun, true, false), 1.6)
    };
    let mut p = player_of(&roomy());
    p.push_events(&[shot(4.0), struck(8.0), shot(20.0), struck(16.0)]);
    let ground = FlatGround::default();
    p.frame(&snapshot_at(1), &ground, &now());
    let start = of(&p, "spark");
    assert_eq!(start.len(), 2);
    assert_eq!(count(&p, "dust"), 0, "the hits wait");
    p.frame(&snapshot_at(1), &ground, &FxFrame { dt: 0.05, ..now() });
    // Of 60 ms, 50 are gone: five sixths of the way to the hit of its own shot.
    let flown = of(&p, "spark");
    for (from, to) in [(4.0, 8.0), (20.0, 16.0)] {
        let muzzle = from + 6.0 * 0.5;
        let near = flown.iter().any(|s| {
            let z = s.pos_scale[2];
            (z - (6.0 + 12.0 * 5.0 / 6.0)).abs() < 0.1
                && (s.pos_scale[0] - (muzzle + (to - muzzle) * 5.0 / 6.0)).abs() < 1.0
        });
        assert!(near, "{from} to {to}: {flown:?}");
    }
    p.frame(&snapshot_at(1), &ground, &FxFrame { dt: 0.02, ..now() });
    assert_eq!((count(&p, "spark"), count(&p, "dust")), (0, 2));
    // A shell has no streak, and a shot whose hit is not known has none.
    let p = shown(&[fire(gun), fire(gun), hit(weapon("cannon"), true, false)]);
    assert_eq!(count(&p, "spark"), 0);
    let p = shown(&[fire(weapon("cannon")), hit(weapon("cannon"), true, false)]);
    assert_eq!(count(&p, "spark"), 0);
}

#[test]
fn earth_and_dust_have_the_colour_of_the_ground_under_them() {
    let types = sf_data::terrain::TerrainTypes::embedded();
    let looks = sf_render::terrain_look::TerrainLooks::embedded();
    let ground = FlatGround::default();
    let mut seen = Vec::new();
    for name in ["grass", "ore"] {
        let id = types.iter().find(|t| t.name == name).unwrap().id;
        let mut p = player_of(&roomy());
        p.push_events(&[hit(weapon("howitzer"), true, true)]);
        let scene = FxScene {
            // Only the ground of the hit has it.
            terrain_at: &|x, z| (x == 12.0 && z == 12.0).then_some(id),
            light: [0.5, 0.5, 0.5],
        };
        // Until the cloud is up.
        for dt in [0.0, 0.1, 0.1] {
            p.frame_on(
                &snapshot_at(1),
                &ground,
                &NoAnchors,
                &scene,
                &FxFrame { dt, ..now() },
            );
        }
        let earth = of(&p, "earth")[0].colour;
        let c = looks.look_for(name).color.map(srgb_to_linear);
        // 35 % of the way from the earth as it is drawn (0.15, 0.11, 0.07) to the ground, in a light of a half.
        for (k, drawn) in [0.15, 0.11, 0.07].into_iter().enumerate() {
            let want = 0.5 * (0.65 + 0.35 * c[k] / drawn);
            assert!((earth[k] - want * earth[3]).abs() < 1e-5, "{name}");
        }
        // Fire is no ground, and no light falls on it.
        let f = of(&p, "fireball")[0].colour;
        assert_eq!(f[0], f[3]);
        seen.push(earth);
    }
    assert_ne!(seen[0], seen[1]);
}

/// A crowd of hits and shots under a budget that shrinks.
#[test]
fn over_the_budget_wisps_go_first_the_oldest_first_and_flashes_never() {
    let order = SpriteTable::embedded().fill.drop_order;
    let events: Vec<_> = (0..12)
        .flat_map(|i| {
            let at = |e: FxEvent| FxEvent {
                pos: [6.0 + i as f32, 12.0],
                ..e
            };
            [
                at(fire(weapon("cannon"))),
                at(hit(weapon("howitzer"), true, true)),
                at(death(6.0, false)),
            ]
        })
        .collect();
    let run = |screens: f32| {
        let mut t = roomy();
        t.fill.max_fill_screens = screens;
        let mut p = player_of(&t);
        p.push_events(&events);
        p.frame(&snapshot_at(1), &FlatGround::default(), &now());
        p
    };
    let all = run(1000.0);
    assert_eq!(all.counters().sprites_dropped, 0);
    let (mut partly, mut last) = (0, usize::MAX);
    for screens in (0..60).map(|k| 40.0 * 0.88_f32.powi(k)) {
        let p = run(screens);
        assert_eq!(count(&p, "muzzle_cannon"), 12, "{screens}");
        // Nothing of an entry is gone while there is still one of an entry before it.
        let left: Vec<_> = order
            .iter()
            .map(|n| (count(&p, n), count(&all, n)))
            .collect();
        for k in 1..left.len() {
            if left[k].0 < left[k].1 {
                assert!(left[..k].iter().all(|l| l.0 == 0), "{screens}: {left:?}");
            }
        }
        let wisps = left[0];
        if wisps.0 > 0 && wisps.0 < wisps.1 {
            partly += 1;
            // The oldest are the ones that went: what is left are the last of the full list.
            let xs =
                |p: &FxPlayer| -> Vec<_> { of(p, "wisp").iter().map(|s| s.pos_scale).collect() };
            assert_eq!(xs(&p)[..], xs(&all)[wisps.1 - wisps.0..]);
        }
        let n = p.sprites_and_lights().0.len();
        assert!(n <= last, "{screens}");
        last = n;
    }
    assert!(partly > 0, "no budget cut into the wisps");
    // What went does not come back when there is room again.
    let mut p = run(2.0);
    let n = p.sprites_and_lights().0.len();
    let far = FxFrame {
        focal_px: 1.0,
        ..now()
    };
    p.frame(&snapshot_at(1), &FlatGround::default(), &far);
    assert!(p.sprites_and_lights().0.len() <= n);
}

/// The lights of a frame stay in their budget and the newest of two equal ones counts first.
#[test]
fn the_lights_stay_within_their_budget() {
    // How many of thirty lights are left, and where the first is.
    let left = |screens: f32, most: u32| {
        let mut t = roomy();
        (t.lights.max_light_screens, t.lights.max_lights) = (screens, most);
        let mut p = player_of(&t);
        let events: Vec<_> = (0..30)
            .map(|i| FxEvent {
                pos: [i as f32, 12.0],
                ..death(6.0, false)
            })
            .collect();
        p.push_events(&events);
        p.frame(&snapshot_at(1), &FlatGround::default(), &now());
        let lights = p.sprites_and_lights().1;
        (lights.len(), lights[0].pos_radius[0])
    };
    assert_eq!(left(1000.0, 64), (30, 29.0), "the newest first");
    let (some, first) = left(0.05, 64);
    assert!((1..30).contains(&some) && first == 29.0, "{some}");
    assert_eq!(left(1000.0, 8), (8, 29.0), "at most so many");
}

#[test]
fn nothing_the_player_does_not_see_is_handed_over() {
    let enemy = |e: FxEvent| FxEvent { player: 1, ..e };
    let gun = weapon("tower_gun");
    let run = |snap: &SimSnapshot, events: &[FxEvent]| {
        let mut p = player_of(&roomy());
        p.push_events(events);
        p.frame(snap, &FlatGround::default(), &now());
        let (s, l) = p.sprites_and_lights();
        (s.len(), l.len())
    };
    // The events are on cell (3, 3); the scout sees eight cells.
    let (near, far) = (
        super::tests::vision_snapshot((4, 4)),
        super::tests::vision_snapshot((50, 50)),
    );
    let events = [
        enemy(fire(weapon("cannon"))),
        enemy(hit(weapon("cannon"), true, true)),
        enemy(death(6.0, false)),
    ];
    assert_eq!(run(&far, &events), (0, 0));
    let (s, l) = run(&near, &events);
    assert!(s > 0 && l == 3);
    // A shot in sight at a target out of sight, and the other way round: no streak tells where it goes or comes from.
    let away = |e: FxEvent| FxEvent {
        pos: [160.0, 160.0],
        ..enemy(e)
    };
    let shot = enemy(fire(gun));
    let struck = enemy(on(hit(gun, true, false), 1.6));
    assert_eq!(run(&near, &[shot, struck]).0, 2, "the flash and its streak");
    assert_eq!(run(&near, &[shot, away(hit(gun, true, false))]).0, 1);
    // Three pieces of the hit, which waits for no streak.
    assert_eq!(run(&near, &[away(fire(gun)), struck]).0, 3);
}

#[test]
fn a_projectile_is_one_spark_along_its_way_in_place_of_the_dots() {
    let fired =
        |moved| projectile_snapshot("light_tank", "light_tank", ProjectileKind::Straight, moved);
    // In the tick it leaves the barrel it has no direction, and is not drawn.
    let snap = fired(false);
    let f = super::tests::frame_over(&snap, ProjectileKind::Straight);
    let mut p = player_of(&roomy());
    p.frame(&snap, &FlatGround::default(), &f);
    assert_eq!((count(&p, "spark"), p.counters().tracer_dots), (0, 0));
    let snap = fired(true);
    let f = super::tests::frame_over(&snap, ProjectileKind::Straight);
    let flying: Vec<_> = snap
        .projectiles()
        .iter()
        .filter(|q| q.kind != ProjectileKind::Instant)
        .collect();
    let mut p = player_of(&roomy());
    p.frame(&snap, &FlatGround::default(), &f);
    assert_eq!(p.counters().tracer_dots, 0);
    let sparks = of(&p, "spark");
    assert!(!sparks.is_empty() && sparks.len() <= flying.len());
    // The one the camera looks at.
    let q = flying
        .iter()
        .find(|q| q.kind == ProjectileKind::Straight)
        .unwrap();
    let (a, b) = (
        vec2_cells_to_metres(q.prev_pos),
        vec2_cells_to_metres(q.pos),
    );
    let way = Vec3::new(b[0] - a[0], 0.0, b[1] - a[1]).normalize();
    assert!(sparks.iter().any(|s| {
        let axis = Vec3::from_slice(&s.axis_mode[..3]);
        axis.dot(way) > 0.95
    }));
}
use sf_render::glam::Vec3;

/// The same events through a player that never had sprites and one that had them taken away: the same instances.
#[test]
fn off_is_the_picture_of_before() {
    let events = [
        fire(weapon("cannon")),
        hit(weapon("howitzer"), true, true),
        death(6.0, false),
    ];
    let run = |mut p: FxPlayer| {
        p.push_events(&events);
        let mut all = Vec::new();
        for _ in 0..10 {
            let f = FxFrame { dt: 0.03, ..now() };
            all.extend(
                p.frame(&snapshot_at(1), &FlatGround::default(), &f)
                    .to_vec(),
            );
        }
        assert!(p.sprites_and_lights().0.is_empty() && p.sprites_and_lights().1.is_empty());
        (all, p.pool_stats())
    };
    let mut off = player_of(&roomy());
    off.set_sprites(None);
    let (a, b) = (run(FxPlayer::embedded()), run(off));
    assert!(!a.0.is_empty());
    assert_eq!(a, b);
    // The numbers of the pool of main c06dc987 for these events.
    let list = |names: &[&str]| -> u64 {
        let e = Effects::embedded();
        names.iter().map(|n| u64::from(e.effects[*n].count)).sum()
    };
    let made = list(&[
        "flash_cannon",
        "smoke_muzzle",
        "blast_shell",
        "smoke_blast",
        "explosion_medium",
        "smoke_death",
    ]);
    assert_eq!(a.1.spawned, made);
}

#[test]
fn the_same_events_give_the_same_picture_at_any_frame_rate() {
    let events = [
        fire(weapon("cannon")),
        hit(weapon("howitzer"), true, true),
        death(6.0, false),
    ];
    let run = |steps: u32, before: u32| {
        let mut p = player_of(&roomy());
        // Another history of frames before the events.
        for _ in 0..before {
            p.frame(&snapshot_at(0), &FlatGround::default(), &now());
        }
        p.push_events(&events);
        p.frame(&snapshot_at(1), &FlatGround::default(), &now());
        for _ in 0..steps {
            let f = FxFrame {
                dt: 0.24 / steps as f32,
                ..now()
            };
            p.frame(&snapshot_at(1), &FlatGround::default(), &f);
        }
        p.sprites_and_lights().0.to_vec()
    };
    let (a, b) = (run(4, 0), run(24, 7));
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        for k in 0..4 {
            assert!((a.pos_scale[k] - b.pos_scale[k]).abs() < 1e-3);
            assert!((a.anim[k] - b.anim[k]).abs() < 1e-3);
        }
    }
    // Two hits in one tick are not copies of each other.
    let p = shown(&[hit(weapon("howitzer"), true, true); 2]);
    let chunks = of(&p, "chunk");
    assert_ne!(chunks[0].pos_scale, chunks[8].pos_scale);
}

#[test]
fn embers_of_a_death_arc_and_fall_and_nothing_sinks_into_the_ground() {
    let mut p = player_of(&roomy());
    p.push_events(&[death(6.0, false)]);
    let ground = FlatGround::default();
    let mut tops = Vec::new();
    for step in 0..20 {
        let dt = if step == 0 { 0.0 } else { 0.05 };
        p.frame(&snapshot_at(1), &ground, &FxFrame { dt, ..now() });
        let ys: Vec<f32> = of(&p, "ember").iter().map(|s| s.pos_scale[1]).collect();
        assert!(ys.iter().all(|y| *y >= 0.0), "{ys:?}");
        tops.push(ys.into_iter().fold(0.0, f32::max));
    }
    let top = (0..20)
        .max_by(|a, b| tops[*a].total_cmp(&tops[*b]))
        .unwrap();
    assert!((8..=13).contains(&top), "highest in the middle: {tops:?}");
    assert!(tops[19] < tops[0] + 0.4, "down again: {tops:?}");
    assert!(tops[top] > tops[0] + 1.0, "it did climb: {tops:?}");
    // The clods of a shell are down before their time is over, and stay on the ground.
    let mut p = player_of(&roomy());
    p.push_events(&[hit(weapon("howitzer"), true, true)]);
    p.frame(&snapshot_at(1), &ground, &now());
    for _ in 0..19 {
        p.frame(&snapshot_at(1), &ground, &FxFrame { dt: 0.05, ..now() });
    }
    let ys: Vec<f32> = of(&p, "chunk").iter().map(|s| s.pos_scale[1]).collect();
    assert!(!ys.is_empty() && ys.iter().all(|y| *y >= 0.0), "{ys:?}");
    assert!(ys.iter().any(|y| *y < 0.06), "one lies: {ys:?}");
}

/// A piece with a `delay_ms` begins that much later than its event, and lives as long as the others.
#[test]
fn the_second_fireball_of_a_death_comes_later() {
    let table = roomy();
    let late = table
        .death
        .vehicle
        .pieces
        .iter()
        .find(|q| q.entry == "fireball" && q.delay_ms > 0);
    let late = late.unwrap();
    let mut p = player_of(&table);
    p.push_events(&[death(6.0, false)]);
    let ground = FlatGround::default();
    // In small steps: a frame moves on by a tenth of a second at most.
    let mut on = |ms: u32| {
        for dt in [0.0].into_iter().chain((0..ms / 5).map(|_| 0.005)) {
            p.frame(&snapshot_at(1), &ground, &FxFrame { dt, ..now() });
        }
        count(&p, "fireball")
    };
    assert_eq!(on(0), 1);
    assert_eq!(on(late.delay_ms - 10), 1);
    assert_eq!(on(20), 2);
    // The first is over; the later one still burns.
    let first = table.death.vehicle.pieces[0].time_ms;
    let end = late.delay_ms + late.time_ms;
    assert!(end > first + 40);
    assert_eq!(on(first + 20 - (late.delay_ms + 10)), 1);
    assert_eq!(on(end - first), 0);
}

/// The hull does not cut the fire and the smoke of a death off: they are drawn nearer to the eye than where they are, at
/// the same place on the screen. What comes out of the ground stays on it.
#[test]
fn the_fire_of_a_death_is_drawn_in_front_of_the_hull() {
    let p = shown(&[death(6.0, false)]);
    let vp = now().view_proj;
    let forward = vp.row(3).truncate().normalize();
    let fire = Vec3::from_slice(&of(&p, "fireball")[0].pos_scale[..3]);
    let place = Effects::embedded().placement;
    let middle = Vec3::new(12.0, place.hit_height_m + place.death_lift_m, 12.0);
    assert!((fire - (middle - forward * 3.5)).length() < 1e-3, "{fire}");
    // The black smoke stands on the ground: cards of 6.6 to 7.8 m have their middle four fifths of a half over it.
    let mut later = p;
    for _ in 0..3 {
        let f = FxFrame { dt: 0.1, ..now() };
        later.frame(&snapshot_at(1), &FlatGround::default(), &f);
    }
    let smoke = of(&later, "wisp");
    assert!(!smoke.is_empty());
    for s in &smoke {
        let y = s.pos_scale[1] + forward.y * 3.5;
        assert!((2.6..3.7).contains(&y), "{y}");
    }
    let earth = of(&later, "earth")[0].pos_scale;
    assert_eq!((earth[0], earth[2]), (12.0, 12.0));
}

/// The zoom of play counts as "middle", where a shot shows half its pieces; a blast shows all of them there.
#[test]
fn a_blast_is_whole_at_the_zoom_of_play() {
    let table = roomy();
    let at = |e: FxEvent| {
        let mut p = player_of(&table);
        p.push_events(&[e]);
        let f = FxFrame {
            dt: 0.0,
            ..frame(1.0, 32.0)
        };
        p.frame(&snapshot_at(1), &FlatGround::default(), &f);
        p
    };
    let chunks = |ps: &[sf_data::sprite_table::Piece]| {
        ps.iter().find(|q| q.entry == "chunk").unwrap().count as usize
    };
    let blast = at(death(6.0, false));
    assert_eq!(count(&blast, "chunk"), chunks(&table.death.vehicle.pieces));
    let shell = at(hit(weapon("howitzer"), true, true));
    let whole = chunks(&table.impact_of("shell").unwrap().pieces);
    assert_eq!(count(&shell, "chunk"), whole.div_ceil(2));
}

/// A tracer is a line: as long as the table says once it has flown so far, not behind its muzzle, and no thicker for it.
#[test]
fn a_tracer_is_a_long_thin_line_that_never_reaches_behind_its_muzzle() {
    let gun = weapon("tower_gun");
    let far = FxEvent {
        pos: [12.0, 26.0],
        ..on(hit(gun, true, false), 1.6)
    };
    let mut p = player_of(&roomy());
    p.push_events(&[fire(gun), far]);
    let ground = FlatGround::default();
    p.frame(&snapshot_at(1), &ground, &now());
    let start = of(&p, "spark")[0].pos_scale;
    let spark = entries().into_iter().find(|e| e.name == "spark").unwrap();
    let length = |s: &SpriteInstance| {
        spark.world_m[0] * s.pos_scale[3] * Vec3::from_slice(&s.axis_mode[..3]).length()
    };
    let own = spark.world_m[0] * start[3];
    assert!(
        (length(&of(&p, "spark")[0]) - own).abs() < 1e-3,
        "at the muzzle"
    );
    let mut longest: f32 = 0.0;
    for _ in 0..25 {
        p.frame(&snapshot_at(1), &ground, &FxFrame { dt: 0.002, ..now() });
        let s = of(&p, "spark")[0];
        let flown = Vec3::from_slice(&s.pos_scale[..3]).distance(Vec3::from_slice(&start[..3]));
        assert!(
            length(&s) <= flown.max(spark.world_m[0] * s.pos_scale[3]) + 1e-3,
            "{} of {flown}",
            length(&s)
        );
        // As many pixels thick as before: it comes nearer to the eye, so in metres it is no thicker.
        assert!(s.pos_scale[3] <= start[3] + 1e-3);
        longest = longest.max(length(&s));
    }
    assert!((longest - 3.5).abs() < 1e-3, "{longest}");
}

/// At the zoom of play a flash and a hit are large enough to see.
#[test]
fn small_things_are_drawn_no_smaller_than_the_table_says() {
    // Pixels of the longer side of the first `name` that `e` shows at `focal_px`.
    let side = |e: FxEvent, name: &str, focal_px: f32| {
        let mut p = player_of(&roomy());
        p.push_events(&[e]);
        let f = FxFrame { focal_px, ..now() };
        p.frame(&snapshot_at(1), &FlatGround::default(), &f);
        let s = of(&p, name)[0];
        let entry = entries().into_iter().find(|e| e.name == name).unwrap();
        let w = (f.view_proj * Vec3::from_slice(&s.pos_scale[..3]).extend(1.0)).w;
        entry.world_m[0].max(entry.world_m[1]) * s.pos_scale[3] * focal_px / w
    };
    let table = roomy();
    for (e, name) in [
        (fire(weapon("rifle")), "muzzle_rifle"),
        (fire(weapon("cannon")), "muzzle_cannon"),
        (hit(weapon("cannon"), true, false), "earth"),
    ] {
        let min = table.limits_of(name).unwrap().min_px;
        assert!((side(e, name, 200.0) - min).abs() < 0.01 * min, "{name}");
    }
}

/// After the first frames nothing grows: the lists were made once.
#[test]
fn a_long_fight_takes_no_more_memory() {
    // No fill budget, so that only the cap holds the list.
    let mut p = player_of(&roomy());
    let ground = FlatGround::default();
    let sizes = |p: &FxPlayer| p.sprites.as_ref().unwrap().rooms();
    let before = sizes(&p);
    for t in 0..120u32 {
        let events: Vec<_> = (0..40)
            .map(|i| FxEvent {
                tick: u64::from(t),
                pos: [i as f32 * 0.6, 12.0],
                ..[
                    fire(weapon("cannon")),
                    hit(weapon("howitzer"), true, true),
                    death(6.0, false),
                ][i % 3]
            })
            .collect();
        p.push_events(&events);
        p.frame(&snapshot_at(t + 1), &ground, &FxFrame { dt: 0.05, ..now() });
    }
    assert!(p.counters().sprites > 0 && p.counters().sprites_dropped > 0);
    assert_eq!(sizes(&p), before);
}

/// A fight watched with the sprites on and one with them off: the same world, tick by tick.
#[test]
fn the_simulation_does_not_know_of_the_sprites() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/destruction.ron");
    let scenario = sf_headless::scenario::Scenario::load(&path).unwrap();
    let run = |mut p: FxPlayer| {
        let mut world = scenario.build_world().unwrap();
        let (mut sums, mut most) = (Vec::new(), 0);
        for _ in 0..400 {
            world.step();
            let mut events = Vec::new();
            crate::fx_events::record(&world, &mut events);
            p.push_events(&events);
            let snap = SimSnapshot::capture(&world);
            p.frame(&snap, &FlatGround::default(), &now());
            most = most.max(p.counters().sprites);
            sums.push(world.checksum());
        }
        (sums, most, p.counters().shown)
    };
    let on = run(player_of(&roomy()));
    let off = run(FxPlayer::embedded());
    assert!(on.2 > 20, "a fight: {}", on.2);
    assert_eq!(off.1, 0);
    assert_eq!((on.0, on.2), (off.0, off.2));
}
