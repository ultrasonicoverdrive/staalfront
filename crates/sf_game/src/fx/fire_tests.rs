//! Standing fires as sprites (WP11.11q1c-2), through the same `FxPlayer` the game calls (`docs/rules/effects.md`,
//! section 12). Above each test is the mutation it is there to catch.

use super::sprite_tests::{count, entries, now, of, play, player_of, roomy};
use super::tests::{damaged_views, death, projectile_snapshot};
use super::*;
use sf_data::sprite_table::SpriteTable;
use sf_render::FlatGround;
use sf_render::sprite::SpriteInstance;
use sf_sim::{Cell, Footprint, PlayerId, Tick, WreckKind, WreckView};

const LONG: u64 = 600;

/// A tank's wreck of 6 m that has lain for `lain` of its [`LONG`] ticks, on cell (`x`, `y`), facing +X.
fn wreck(x: i32, y: i32, lain: u64) -> WreckView {
    WreckView {
        kind: WreckKind::Vehicle,
        unit: sf_sim::Kind(0),
        owner: PlayerId(1),
        pos: sf_math::Vec2::from_ints(x, y),
        facing: sf_math::Facing::PLUS_X,
        size: sf_math::Fx::from_int(3) / sf_math::Fx::from_int(2),
        footprint: None,
        anchor: None,
        born: Tick(1000),
        ticks_left: LONG - lain,
        lifetime: LONG,
    }
}

/// The world `lain` ticks after tick 1000 with these wrecks.
fn lying(wrecks: Vec<WreckView>, lain: u64) -> SimSnapshot {
    let (views, table) = damaged_views(&[]);
    let mut snap = SimSnapshot::of_views(views, table);
    snap.set_tick_for_test(1000 + lain);
    snap.set_wrecks_for_test(wrecks);
    snap
}

fn frame_of(p: &mut FxPlayer, snap: &SimSnapshot, anchors: &dyn Anchors, f: &FxFrame) {
    p.frame_with(snap, &FlatGround::default(), anchors, f);
}

/// Runs `ticks` ticks of `per` frames each over a picture that does not change but for its tick.
fn run(p: &mut FxPlayer, snap: &mut SimSnapshot, anchors: &dyn Anchors, ticks: u64, per: u32) {
    let first = snap.tick().0;
    for t in 1..=ticks {
        snap.set_tick_for_test(first + t);
        for k in 1..=per {
            let alpha = k as f32 / per as f32;
            frame_of(p, snap, anchors, &FxFrame { alpha, ..now() });
        }
    }
}

fn level(s: &SpriteInstance, to: [f32; 2]) -> f32 {
    (s.pos_scale[0] - to[0]).hypot(s.pos_scale[2] - to[1])
}

/// A model with a place for fire and one for smoke, alive and as a wreck; the wreck has a second fire, on its
/// turret, which comes first in the file.
struct Places;
const FIRE: [f32; 3] = [20.0, 3.0, 20.0];
const SECOND: [f32; 3] = [26.0, 4.0, 20.0];
const SMOKE: [f32; 3] = [20.0, 5.0, 26.0];

impl Anchors for Places {
    fn anchor(&self, _: u32, prefix: &str, _: usize, _: f32) -> Option<[f32; 3]> {
        Some(if prefix == "fx_fire" { FIRE } else { SMOKE })
    }

    fn wreck_anchor(&self, _: usize, prefix: &str, n: usize) -> Option<[f32; 3]> {
        Some(match (prefix, n) {
            ("fx_fire_engine", _) | ("fx_fire", 1) => FIRE,
            ("fx_fire_turret", _) | ("fx_fire", _) => SECOND,
            _ => SMOKE,
        })
    }
}

/// No fire is drawn nearer than its place, so that the place can be read.
fn table() -> SpriteTable {
    let mut t = roomy();
    let f = &mut t.flames;
    for f in [
        &mut f.damage_vehicle,
        &mut f.damage_structure,
        &mut f.wreck,
        &mut f.rubble,
    ] {
        f.nearer_m = 0.0;
    }
    t
}

/// Mutations: the rule in place of the anchor; `spread_m` round an anchor; the first flame beside it; the flames at the smoke's anchor; `back` to the front; the second fire of a
/// wreck at the first.
#[test]
fn flames_stand_at_the_anchors_and_without_them_on_the_hull() {
    let t = table();
    let f = &t.flames;
    let (views, units) = damaged_views(&[("heavy_tank", 6, 6, 10)]);
    let at = vec2_cells_to_metres(views[0].pos);
    let mut hurt = SimSnapshot::of_views(views, units);
    let mut p = player_of(&t);
    run(&mut p, &mut hurt, &Places, 20, 2);
    let flames = of(&p, "flame");
    let n = flames.len() as u32;
    assert!((f.damage_vehicle.flames_min..=f.damage_vehicle.flames_max).contains(&n));
    stand_on(&flames, FIRE, f.damage_vehicle.anchor_spread_m);
    let smoke = of(&p, "wisp");
    assert!(!smoke.is_empty());
    for s in &smoke {
        assert!(level(s, [SMOKE[0], SMOKE[2]]) < 5.0 && s.pos_scale[1] >= SMOKE[1]);
    }
    // Without anchors: behind the middle (it faces +X or whichever way the view says), at the height of the table.
    let v = hurt.views()[0];
    let long = cells_to_metres(hurt.stats_for(&v).unwrap().size);
    let ahead = facing_of(f32::from(v.facing.raw()));
    let mut p = player_of(&t);
    run(&mut p, &mut hurt, &NoAnchors, 1, 1);
    let flames = of(&p, "flame");
    let reach = 2.0 * f.damage_vehicle.spread_m;
    assert!(!flames.is_empty());
    let (x, z) = flames.iter().fold((0.0, 0.0), |a, s| {
        let n = flames.len() as f32;
        (a.0 + s.pos_scale[0] / n, a.1 + s.pos_scale[2] / n)
    });
    let behind = -((x - at[0]) * ahead.x + (z - at[1]) * ahead.z);
    assert!(
        (behind - f.damage_vehicle.back * long).abs() < reach * 0.7,
        "{behind}"
    );
    for s in &flames {
        assert!((s.pos_scale[1] - f.damage_vehicle.height * long).abs() < 1e-3);
    }
    // A wreck burns at both of its places.
    let mut p = player_of(&t);
    frame_of(&mut p, &lying(vec![wreck(6, 6, 20)], 20), &Places, &now());
    let flames = of(&p, "flame");
    for place in [FIRE, SECOND] {
        let here = flames.iter().filter(|s| s.pos_scale[1] == place[1]);
        let here: Vec<_> = here.copied().collect();
        stand_on(&here, place, f.wreck.anchor_spread_m);
    }
    // The one on the hull is the main one: its light is there. Mutation: the order of the file.
    let light = p.sprites_and_lights().1[0].pos_radius;
    assert_eq!([light[0], light[1] - 1.0, light[2]], FIRE);
    // A structure has several at its one place, close together however large it is.
    let (views, units) = damaged_views(&[("construction_center", 6, 6, 100)]);
    let mut hurt = SimSnapshot::of_views(views, units);
    let mut one = t.clone();
    one.flames.damage_structure.spread_m = 9.0;
    let mut p = player_of(&one);
    run(&mut p, &mut hurt, &OneFire, 1, 1);
    let flames = of(&p, "flame");
    assert!(flames.len() >= f.damage_structure.flames_min as usize);
    stand_on(&flames, FIRE, f.damage_structure.anchor_spread_m);
}

/// One of `flames` stands on `place`, no other does, and all of them are within `near` metres at its height.
fn stand_on(flames: &[SpriteInstance], place: [f32; 3], near: f32) {
    let away = |s: &SpriteInstance| level(s, [place[0], place[2]]);
    let on = flames.iter().filter(|s| away(s) < 1e-3).count();
    assert_eq!(on, 1, "{flames:?}");
    for s in flames {
        assert!(away(s) <= near + 1e-3 && s.pos_scale[1] == place[1]);
    }
}

/// A model with one place for fire and none for smoke.
struct OneFire;

impl Anchors for OneFire {
    fn anchor(&self, _: u32, prefix: &str, n: usize, _: f32) -> Option<[f32; 3]> {
        (prefix == "fx_fire" && n == 0).then_some(FIRE)
    }
}

/// Mutations: the flames of a merely damaged one; none for a heavily damaged one.
#[test]
fn a_damaged_one_smokes_and_a_heavily_damaged_one_burns() {
    let full = damaged_views(&[("power_plant", 6, 6, 600)]);
    for (hp, smokes, burns) in [(600, false, false), (300, true, false), (100, true, true)] {
        let (mut views, units) = full.clone();
        views[0].hp = hp;
        let mut snap = SimSnapshot::of_views(views, units);
        let mut p = player_of(&roomy());
        run(&mut p, &mut snap, &NoAnchors, 60, 1);
        let shown = (count(&p, "wisp") > 0, count(&p, "flame") > 0);
        assert_eq!(shown, (smokes, burns), "{hp}");
        assert_eq!(!p.sprites_and_lights().1.is_empty(), burns, "{hp}: light");
    }
}

/// Mutations: the row of the start for the whole life; `ticks_left` in place of the ticks it has lain; the smoke that
/// goes on to the end.
#[test]
fn a_wreck_burns_fiercely_then_low_then_smokes_and_is_cold_at_the_end() {
    let at = |lain: u64| {
        let mut p = player_of(&roomy());
        // Many of them, so that no single number decides.
        let wrecks = (0..12).map(|i| wreck(3 + 2 * i, 6, lain)).collect();
        frame_of(&mut p, &lying(wrecks, lain), &NoAnchors, &now());
        let size = |name| -> f32 { of(&p, name).iter().map(|s| s.pos_scale[3]).sum() };
        let cover: f32 = of(&p, "wisp").iter().map(|s| s.colour[3]).sum();
        (size("flame"), cover, p.sprites_and_lights().1.len())
    };
    let [fierce, low, wisp, cold] = [90, 300, 420, 590].map(at);
    assert!(fierce.0 > 2.0 * low.0 && low.0 > 0.0, "{fierce:?} {low:?}");
    assert!(
        fierce.1 > low.1 && low.1 > 2.0 * wisp.1 && wisp.1 > 0.0,
        "{low:?} {wisp:?}"
    );
    assert_eq!((wisp.0, wisp.2), (0.0, 0), "no flame and no light any more");
    assert_eq!(cold, (0.0, 0.0, 0));
    // It has no smoke older than itself.
    let young = at(2);
    assert!(young.0 > 0.0 && young.1 < 0.3 * fierce.1, "{young:?}");
}

/// Mutations: the anchors of a cold wreck are asked for; cold as soon as nothing new is let go, with the last smoke still
/// in the air.
#[test]
fn a_cold_wreck_asks_for_no_anchor_and_only_when_its_last_smoke_is_gone() {
    #[derive(Default)]
    struct Asked(std::cell::Cell<u32>);
    impl Anchors for Asked {
        fn anchor(&self, _: u32, _: &str, _: usize, _: f32) -> Option<[f32; 3]> {
            None
        }
        fn wreck_anchor(&self, _: usize, _: &str, _: usize) -> Option<[f32; 3]> {
            self.0.set(self.0.get() + 1);
            None
        }
    }
    let t = roomy();
    let row = t.flames.wreck.life.last().unwrap().at;
    let over = (row * LONG as f32).ceil() as u64;
    let smoke = t.flames.wreck.emitters.iter().map(|e| e.time_ms).max();
    let gone = over + u64::from(smoke.unwrap() * sf_math::TICKS_PER_SECOND / 1000) + 1;
    assert!(gone < LONG);
    let at = |lain: u64| {
        let asked = Asked::default();
        let mut p = player_of(&t);
        let wrecks = (0..48).map(|i| wreck(2 + 2 * (i % 12), 2 + i / 12, lain));
        frame_of(&mut p, &lying(wrecks.collect(), lain), &asked, &now());
        (asked.0.get(), p.sprites_and_lights().0.len())
    };
    let last = at(over + 1);
    assert!(last.0 > 0 && last.1 > 0, "{last:?}");
    assert_eq!(at(gone + 1), (0, 0));
}

/// Mutations: no question to the fog for a wreck, and none for a damaged one.
#[test]
fn what_burns_out_of_sight_is_not_shown() {
    let wrecks = |scout: (i32, i32)| {
        let mut snap = super::tests::vision_snapshot(scout);
        snap.set_wrecks_for_test(vec![wreck(6, 6, 20)]);
        let mut p = player_of(&roomy());
        frame_of(&mut p, &snap, &NoAnchors, &now());
        let (s, l) = p.sprites_and_lights();
        (s.len(), l.len())
    };
    assert_eq!(wrecks((50, 50)), (0, 0));
    let near = wrecks((6, 6));
    assert!(near.0 > 0 && near.1 == 1, "{near:?}");
    // Of somebody else, heavily damaged: the scout stands beside it or far away.
    let hurt = |scout| {
        let mut snap = super::tests::vision_snapshot(scout);
        let (views, units) = SimSnapshot::test_views(&[("heavy_tank", 1, 6, 6, 10)]);
        snap.set_views_for_test(views, units);
        let mut p = player_of(&roomy());
        run(&mut p, &mut snap, &NoAnchors, 20, 1);
        p.sprites_and_lights().0.len()
    };
    assert_eq!(hurt((50, 50)), 0);
    assert!(hurt((6, 6)) > 0);
}

fn screens(p: &FxPlayer, f: &FxFrame) -> f32 {
    let e = entries();
    let (sprites, _) = p.sprites_and_lights();
    let px = |s: &SpriteInstance| s.fill_px(&e[s.anim[0] as usize], f.view_proj, (1920, 1080));
    sprites.iter().map(px).sum::<f32>() / (1920.0 * 1080.0)
}

/// `n` wrecks round (200, 200) m.
fn many(n: i32) -> Vec<WreckView> {
    (0..n)
        .map(|i| wreck(46 + i % 9, 47 + i / 9, 60 + i as u64))
        .collect()
}

/// Mutations: the fires in the budget of the events; no share at all; the first flame that goes like the others.
#[test]
fn fifty_fires_stay_in_their_share_and_take_nothing_from_a_death() {
    let t = SpriteTable::embedded();
    let f = play(0.25, 200.0, 200.0);
    let share = t.flames.share * t.fill.max_fill_screens;
    let run = |wrecks: Vec<WreckView>, blast: bool| {
        let mut p = player_of(&t);
        if blast {
            p.push_events(&[FxEvent {
                tick: 1059,
                pos: [200.0, 200.0],
                ..death(6.0, false)
            }]);
        }
        let mut snap = lying(wrecks, 60);
        for k in 0..20 {
            snap.set_tick_for_test(1060 + k);
            frame_of(&mut p, &snap, &NoAnchors, &FxFrame { dt: 0.05, ..f });
        }
        p
    };
    let fires = run(many(50), false);
    let covered = screens(&fires, &f);
    assert!(
        covered > 0.6 * share && covered <= 1.02 * share,
        "{covered}"
    );
    // Each still burns: one flame at least.
    assert!(count(&fires, "flame") >= 45, "{}", count(&fires, "flame"));
    let few = run(many(1), false);
    let each = |p: &FxPlayer, n: usize| p.sprites_and_lights().0.len() as f32 / n as f32;
    assert!(each(&fires, 50) < 0.8 * each(&few, 1));
    // The blast is whole beside them.
    let (alone, both) = (run(Vec::new(), true), run(many(50), true));
    assert_eq!(both.counters().sprites_dropped, 0);
    assert_eq!(count(&both, "fireball"), count(&alone, "fireball"));
    assert_eq!(count(&both, "earth"), count(&alone, "earth"));
    assert!(screens(&both, &f) <= t.fill.max_fill_screens);
    // Of the lights as many as the table allows, and the flash of the blast comes before them.
    let lights = fires.sprites_and_lights().1.len();
    assert!(lights > 0 && lights <= t.lights.max_flame_lights as usize);
}

/// Mutation: the first flame of a fire has no room of its own, and the fires at the end of the list have none.
#[test]
fn every_fire_has_its_first_flame_however_many_there_are() {
    // Far more pieces than there is room for, a metre apart.
    let wrecks: Vec<_> = (0..500)
        .map(|i| {
            let quarter = |n: i32| sf_math::Fx::from_int(n) / sf_math::Fx::from_int(4);
            let mut w = wreck(0, 0, 60);
            w.pos = sf_math::Vec2::new(quarter(188 + i % 25), quarter(190 + i / 25));
            w
        })
        .collect();
    let feet: Vec<_> = wrecks.iter().map(|w| vec2_cells_to_metres(w.pos)).collect();
    // Each flame on the middle of its wreck, so that it can be told whose it is.
    struct Middle(Vec<[f32; 2]>);
    impl Anchors for Middle {
        fn anchor(&self, _: u32, _: &str, _: usize, _: f32) -> Option<[f32; 3]> {
            None
        }
        fn wreck_anchor(&self, i: usize, prefix: &str, n: usize) -> Option<[f32; 3]> {
            (prefix == "fx_fire" && n == 0).then(|| [self.0[i][0], 1.0, self.0[i][1]])
        }
    }
    let mut p = player_of(&table());
    let snap = lying(wrecks, 60);
    frame_of(
        &mut p,
        &snap,
        &Middle(feet.clone()),
        &play(0.3, 200.0, 200.0),
    );
    let flames = of(&p, "flame");
    let without = feet
        .iter()
        .filter(|at| !flames.iter().any(|s| level(s, **at) < 1e-2));
    assert_eq!(without.count(), 0);
}

/// Mutation: `share` for the lights as well.
#[test]
fn the_lights_of_fires_leave_room_for_that_of_a_shot() {
    let mut t = SpriteTable::embedded();
    let f = play(0.15, 200.0, 200.0);
    let area = |lights: &[sf_render::sprite::FxLight]| {
        let px = lights.iter().map(|l| l.fill_px(f.view_proj, (1920, 1080)));
        px.sum::<f32>() / (1920.0 * 1080.0)
    };
    let shot = FxEvent {
        tick: 1059,
        pos: [200.0, 200.0],
        ..super::tests::fire(super::tests::weapon("cannon"))
    };
    let run = |t: &SpriteTable, wrecks: Vec<WreckView>, shot: Option<FxEvent>| {
        let mut p = player_of(t);
        p.push_events(shot.as_slice());
        frame_of(&mut p, &lying(wrecks, 60), &NoAnchors, &f);
        p.sprites_and_lights().1.to_vec()
    };
    // Fires with large lights, and a budget of which the flash of the shot takes half.
    t.flames.wreck.light.as_mut().unwrap().radius_m = 30.0;
    let flash = run(&t, Vec::new(), Some(shot));
    assert_eq!(flash.len(), 1);
    t.lights.max_light_screens = 2.0 * area(&flash);
    let fires = run(&t, many(50), None);
    let theirs = t.flames.light_share * t.lights.max_light_screens;
    let covered = area(&fires);
    assert!(
        covered > 0.7 * theirs && covered <= 1.01 * theirs,
        "{covered} of {theirs}"
    );
    let both = run(&t, many(50), Some(shot));
    assert_eq!(both.len(), fires.len() + 1);
    assert_eq!(both[0].pos_radius, flash[0].pos_radius);
    assert!(area(&both) <= 1.01 * t.lights.max_light_screens);
}

/// Mutations: a piece over the line that is dropped at once in place of shrinking.
#[test]
fn a_camera_that_pulls_out_makes_no_fire_jump() {
    let t = SpriteTable::embedded();
    let snap = lying(many(50), 60);
    let mut last: Option<Vec<SpriteInstance>> = None;
    for k in 0..60 {
        let mut p = player_of(&t);
        let zoom = 0.15 + 0.001 * f64::from(k);
        let f = play(zoom, 200.0, 200.0);
        frame_of(&mut p, &snap, &NoAnchors, &f);
        let all = p.sprites_and_lights().0.to_vec();
        for name in ["flame", "wisp"] {
            let Some(last) = &last else { continue };
            let kind = entry(name);
            let of_kind = all.iter().filter(|s| s.anim[0] == kind);
            let largest = of_kind.map(|s| s.pos_scale[3]).fold(0.0, f32::max);
            assert!(largest > 0.0, "{zoom}: no {name}");
            // What is new or gone was as good as nothing.
            let gone = |a: &[SpriteInstance], b: &[SpriteInstance]| {
                a.iter()
                    .filter(|s| s.anim[0] == kind)
                    // Not what comes in over the edge of the screen; looked for in all of the other frame.
                    .filter(|s| near_the_screen(Vec3::from_slice(&s.pos_scale[..3]), -0.12, &f))
                    .filter(|s| {
                        let same = |q: &&SpriteInstance| q.anim[0] == kind;
                        !b.iter().filter(same).any(|q| level(q, at_of(s)) < 0.2)
                    })
                    .map(|s| s.pos_scale[3])
                    .fold(0.0, f32::max)
            };
            let jump = gone(last, &all).max(gone(&all, last));
            assert!(
                jump < 0.35 * largest,
                "{name} at {zoom}: {jump} of {largest}"
            );
        }
        last = Some(all);
    }
}

fn entry(name: &str) -> f32 {
    entries().iter().position(|e| e.name == name).unwrap() as f32
}

fn at_of(s: &SpriteInstance) -> [f32; 2] {
    [s.pos_scale[0], s.pos_scale[2]]
}

/// Mutations: the pool's generator or the time of the frames in place of the tick; one phase for all flames.
#[test]
fn the_same_tick_shows_the_same_fire_whatever_the_frames_were() {
    let scene = |per: u32| {
        let (views, units) = damaged_views(&[("heavy_tank", 6, 6, 10)]);
        let mut snap = SimSnapshot::of_views(views, units);
        snap.set_tick_for_test(1000);
        snap.set_wrecks_for_test(vec![wreck(4, 5, 60), wreck(7, 5, 60)]);
        let mut p = player_of(&roomy());
        frame_of(
            &mut p,
            &snap,
            &NoAnchors,
            &FxFrame {
                alpha: 1.0,
                ..now()
            },
        );
        run(&mut p, &mut snap, &NoAnchors, 40, per);
        p.sprites_and_lights().0.to_vec()
    };
    // The order of the list follows the frames (the pass sorts by depth); the pieces do not.
    let sorted = |per: u32| {
        let mut list = scene(per);
        let key = |s: &SpriteInstance| {
            [s.anim[0], s.pos_scale[0], s.pos_scale[1], s.pos_scale[2]]
                .map(|v| (v * 100.0).round() as i64)
        };
        list.sort_by_key(key);
        list
    };
    let (a, b) = (sorted(1), sorted(7));
    assert!(a.len() > 20);
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        for k in 0..4 {
            assert!(
                (a.pos_scale[k] - b.pos_scale[k]).abs() < 1e-3,
                "{:?} {:?}, {:?} {:?}",
                a.pos_scale,
                a.anim,
                b.pos_scale,
                b.anim
            );
            assert!((a.anim[k] - b.anim[k]).abs() < 1e-3);
        }
    }
    // No two flames are at the same picture or of the same size.
    let flames: Vec<_> = a.iter().filter(|s| s.anim[0] == entry("flame")).collect();
    for (i, a) in flames.iter().enumerate() {
        for b in &flames[..i] {
            assert!(a.anim[1] != b.anim[1] && a.pos_scale[3] != b.pos_scale[3]);
        }
    }
}

/// Mutations: the old puffs as well as the sprites; the sprites' path with the sprites off.
#[test]
fn off_has_the_old_puffs_and_on_has_none_of_them() {
    let scene = |mut p: FxPlayer| {
        let (views, units) = damaged_views(&[("heavy_tank", 6, 6, 10)]);
        let mut snap = SimSnapshot::of_views(views, units);
        snap.set_wrecks_for_test(vec![wreck(10, 6, 60)]);
        let mut all = Vec::new();
        for _ in 0..40 {
            let f = FxFrame { dt: 0.05, ..now() };
            all.extend_from_slice(p.frame(&snap, &FlatGround::default(), &f));
        }
        (all, p.pool_stats().spawned, p.sprites_and_lights().0.len())
    };
    let mut off = player_of(&roomy());
    off.set_sprites(None);
    let (a, b) = (scene(FxPlayer::embedded()), scene(off));
    assert!(a.1 > 0 && a.2 == 0);
    assert!(a == b);
    let on = scene(player_of(&roomy()));
    assert!((on.0.len(), on.1) == (0, 0) && on.2 > 0);
}

/// Mutations: the round puffs of effects.ron as well; the pieces all at the rocket.
#[test]
fn a_guided_rocket_leaves_wisps_behind_it() {
    let mut snap =
        projectile_snapshot("rocket_trooper", "light_tank", ProjectileKind::Guided, true);
    let f = super::tests::frame_over(&snap, ProjectileKind::Guided);
    let mut p = player_of(&roomy());
    let first = snap.tick().0;
    for t in 0..10 {
        snap.set_tick_for_test(first + t);
        frame_of(&mut p, &snap, &NoAnchors, &FxFrame { alpha: 1.0, ..f });
    }
    let wisps = of(&p, "wisp");
    let want = 0.45 * SpriteTable::embedded().flames.trail.per_s;
    assert!(
        (wisps.len() as f32 - want).abs() <= 1.0,
        "{} of {want}",
        wisps.len()
    );
    assert_eq!(p.pool_stats().spawned, 0);
}

/// Mutation: the footprint of rubble is not asked.
#[test]
fn rubble_burns_low_on_the_ground_and_as_wide_as_it_is() {
    let mut w = wreck(8, 8, 60);
    w.kind = WreckKind::Rubble;
    w.size = sf_math::Fx::ZERO;
    w.footprint = Some(Footprint {
        width: 3,
        height: 3,
    });
    w.anchor = Some(Cell::new(7, 7));
    let t = table();
    let mut p = player_of(&t);
    frame_of(&mut p, &lying(vec![w], 60), &NoAnchors, &now());
    let flames = of(&p, "flame");
    assert!(!flames.is_empty());
    for s in &flames {
        assert!((s.pos_scale[1] - t.flames.rubble.height * 12.0).abs() < 1e-3);
    }
}

/// Mutations: `anchor_spread_m` alone, the longer side in place of the shorter, a limit on the large heap too.
#[test]
fn the_flames_of_a_small_heap_stay_off_its_rim() {
    let mut t = table();
    // Many of them, so that some stand far out.
    (t.flames.rubble.flames_min, t.flames.rubble.flames_max) = (8, 8);
    let spread = t.flames.rubble.anchor_spread_m;
    let farthest = |width: u8, height: u8| {
        let wrecks = (0..20).map(|i| {
            let mut w = wreck(3 + i, 5, 60);
            w.kind = WreckKind::Rubble;
            w.size = sf_math::Fx::ZERO;
            w.footprint = Some(Footprint { width, height });
            w.anchor = Some(Cell::new(3 + i as u32, 5));
            w
        });
        let mut p = player_of(&t);
        frame_of(&mut p, &lying(wrecks.collect(), 60), &Places, &now());
        // Each flame from the anchor it belongs to, told by the height.
        let away = |s: &SpriteInstance| {
            let at = [FIRE, SECOND].into_iter().find(|a| a[1] == s.pos_scale[1]);
            let at = at.expect("at the height of an anchor");
            level(s, [at[0], at[2]])
        };
        of(&p, "flame").iter().map(away).fold(0.0, f32::max)
    };
    // A quarter of 4 m, of the shorter side; from 2 x 2 on it is the number of the table.
    for (w, h, most) in [(1, 1, 1.0), (1, 3, 1.0), (2, 2, spread), (4, 5, spread)] {
        let far = farthest(w, h);
        assert!(far <= most + 1e-3 && far > 0.8 * most, "{w} x {h}: {far}");
    }
}
