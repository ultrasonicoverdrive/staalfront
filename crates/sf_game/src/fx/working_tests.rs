//! Working buildings (WP11.12v), through the same `FxPlayer::frame_with` the game calls.

use super::sprite_tests::{count, now, of, player_of, roomy};
use super::tests::{damaged_views, fire, snapshot_at, weapon};
use super::*;
use sf_data::sprite_table::SpriteTable;
use sf_render::FlatGround;
use sf_sim::Construction;

/// Two chimneys, one steam vent, one door and two flood lamps on every slot.
struct Points(f32);

impl Anchors for Points {
    fn anchor(&self, _: u32, prefix: &str, n: usize, _: f32) -> Option<[f32; 3]> {
        let (many, x) = match prefix {
            "fx_chimney" => (2, 10.0),
            "fx_steam" => (1, 11.0),
            "light_door" => (1, 12.0),
            "light_flood" => (2, 13.0),
            _ => return None,
        };
        // As the instancer's lookup, it goes round.
        let y = if prefix == "fx_steam" { self.0 } else { 3.0 };
        Some([x, y, 12.0 + (n % many) as f32])
    }
}

const TALL: Points = Points(6.0);

/// One view of `role` with `hp`, after `edit`.
fn world(role: &str, hp: u32) -> SimSnapshot {
    let (views, table) = damaged_views(&[(role, 3, 3, hp)]);
    let mut snap = SimSnapshot::of_views(views, table);
    snap.set_tick_for_test(200);
    snap
}

/// Sprites of smoke and embers (the lamp glows), and lamp lights.
fn given(t: &SpriteTable, snap: &SimSnapshot) -> [usize; 3] {
    let mut p = player_of(t);
    p.frame_with(snap, &FlatGround::default(), &TALL, &now());
    [
        count(&p, "wisp"),
        count(&p, "dot"),
        p.sprites_and_lights().1.len(),
    ]
}

#[test]
fn a_finished_living_building_in_sight_smokes_and_lights_and_nothing_else_does() {
    let t = roomy();
    let [wisps, glows, lights] = given(&t, &world("power_plant", 500));
    // Chimneys 6 a second each for 3.6 s, the vent 6 a second for 3.2 s: about 62.
    assert!((50..=75).contains(&wisps), "{wisps}");
    // Three lamps: one door and the two floods, each once.
    assert_eq!([glows, lights], [3, 3]);

    let mut building = world("power_plant", 500);
    let id = building.views()[0].id;
    building.set_construction_for_test(id, Construction { left: 5, total: 10 }, false);
    assert_eq!(given(&t, &building), [0, 0, 0], "under construction");
    let mut hidden = world("power_plant", 500);
    hidden.set_seen_for_test(vec![false]);
    assert_eq!(given(&t, &hidden), [0, 0, 0], "not seen");
    // What is left at zero hit points burns (its fire has a light of its own): no smoke of work, no lamp glow.
    assert_eq!(given(&t, &world("power_plant", 0))[..2], [0, 0], "dead");
    assert_eq!(
        given(&t, &world("light_tank", 400)),
        [0, 0, 0],
        "no building"
    );
}

/// A lamp takes only what flashes leave of the light slots, and has a count of its own.
#[test]
fn lamps_keep_to_their_budget_and_push_no_flash_out() {
    let mut t = roomy();
    t.working.max_lamps = 2;
    assert_eq!(given(&t, &world("power_plant", 500))[1..], [2, 2]);
    t.working.max_lamps = 24;
    t.lights.max_lights = 2;
    t.lights.max_flame_lights = 2;
    let mut p = player_of(&t);
    p.push_events(&[fire(weapon("cannon"))]);
    p.frame_with(&snapshot_at(1), &FlatGround::default(), &TALL, &now());
    let flash = p.sprites_and_lights().1.to_vec();
    assert_eq!(flash.len(), 1, "the shot alone");
    let mut snap = world("power_plant", 500);
    snap.set_tick_for_test(1);
    let mut p = player_of(&t);
    p.push_events(&[fire(weapon("cannon"))]);
    p.frame_with(&snap, &FlatGround::default(), &TALL, &now());
    let lights = p.sprites_and_lights().1;
    assert_eq!(lights.len(), 2);
    assert_eq!(lights[0].pos_radius, flash[0].pos_radius, "the flash stays");
}

/// A lamp whose light finds no slot has no glow either.
#[test]
fn a_lamp_without_a_light_slot_has_no_glow() {
    for max in 2..=4 {
        let mut t = roomy();
        t.lights.max_lights = max;
        t.lights.max_flame_lights = 2;
        let given = |snap: &SimSnapshot| {
            let mut p = player_of(&t);
            p.push_events(&[fire(weapon("cannon"))]);
            p.frame_with(snap, &FlatGround::default(), &TALL, &now());
            (p.sprites_and_lights().1.len(), count(&p, "dot"))
        };
        let mut snap = world("power_plant", 500);
        snap.set_tick_for_test(1);
        let (shot, shot_dots) = given(&snapshot_at(1));
        assert_eq!(shot, 1, "the shot alone");
        let (lights, dots) = given(&snap);
        assert_eq!(lights, max as usize);
        assert_eq!(dots - shot_dots, lights - shot, "{max} slots");
    }
}

/// The glow is drawn nearer to the eye than its lamp and fades softly, so walls and eaves do not slice it.
#[test]
fn a_glow_stands_clear_of_the_wall_at_its_lamp() {
    let glows = |pull: f32| {
        let mut t = roomy();
        t.working.glow_pull_m = pull;
        t.working.glow_fade_m = 0.7;
        let mut p = player_of(&t);
        p.frame_with(
            &world("power_plant", 500),
            &FlatGround::default(),
            &TALL,
            &now(),
        );
        of(&p, "dot")
    };
    let (on, pulled) = (glows(0.0), glows(0.9));
    assert_eq!([on.len(), pulled.len()], [3, 3]);
    for (a, b) in on.iter().zip(&pulled) {
        assert_eq!(b.anim[3], 0.7);
        let at = |s: &sf_render::sprite::SpriteInstance| {
            Vec3::new(s.pos_scale[0], s.pos_scale[1], s.pos_scale[2])
        };
        let moved = at(a).distance(at(b));
        assert!((moved - 0.9).abs() < 1e-3, "{moved}");
    }
}

/// A glow is as much faded as the light of its lamp.
#[test]
fn a_glow_fades_with_its_lamp() {
    // Two floods, the second `step` metres farther from the middle of the screen than the first.
    let given = |step: f32, max: u32| {
        let mut t = roomy();
        t.working.max_lamps = max;
        let mut p = player_of(&t);
        let anchors = Pair(step);
        p.frame_with(&plants(2, 500), &FlatGround::default(), &anchors, &now());
        let lights = p.sprites_and_lights().1;
        let light = lights.iter().map(|l| l.light[0]).fold(0.0f32, f32::max);
        let dots = of(&p, "dot");
        let dot = dots.iter().map(|s| s.colour[0]).fold(0.0f32, f32::max);
        (light, dot)
    };
    let mut part_way = 0;
    for step in [0.1, 0.25, 0.5, 1.0, 1.5, 2.0, 3.0] {
        let (full_light, full_dot) = given(step, 24);
        let (light, dot) = given(step, 1);
        let (light, dot) = (light / full_light, dot / full_dot);
        assert!((light - dot).abs() < 0.01, "{step}: {light} {dot}");
        part_way += u32::from((0.05..0.95).contains(&light));
    }
    assert!(part_way > 0, "no step shows a lamp part way out");
}

/// One flood lamp on each of two slots, the second the given way farther along x.
struct Pair(f32);

impl Anchors for Pair {
    fn anchor(&self, slot: u32, prefix: &str, _: usize, _: f32) -> Option<[f32; 3]> {
        (prefix == "light_flood").then_some([12.0 + self.0 * slot as f32, 0.0, 12.0])
    }
}

/// A steam anchor near the ground is a vent and gives a thin wisp, not the plume of a tower.
#[test]
fn a_low_steam_anchor_gives_less_than_a_tall_one() {
    let t = roomy();
    let wisps = |steam_y: f32| {
        let mut p = player_of(&t);
        let snap = world("power_plant", 500);
        p.frame_with(&snap, &FlatGround::default(), &Points(steam_y), &now());
        count(&p, "wisp")
    };
    // The vent: 3 a second for 1.5 s in place of 6 a second for 3.2 s.
    let (low, tall) = (wisps(2.5), wisps(6.0));
    assert!((10..=20).contains(&(tall - low)), "{low} {tall}");
    // The height is above the ground, and `tall_from_m` itself is tall.
    assert_eq!(wisps(t.working.tall_from_m), tall);
}

/// By day the glow of a lamp is weak: it goes with the `flash` of the light preset.
#[test]
fn the_glow_of_a_lamp_follows_the_flash_of_the_preset() {
    let t = roomy();
    let glow = |flash: f32| {
        let mut p = player_of(&t);
        let scene = FxScene {
            flash,
            ..Default::default()
        };
        let snap = world("power_plant", 500);
        p.frame_on(&snap, &FlatGround::default(), &TALL, &scene, &now());
        let dots = of(&p, "dot");
        dots.iter().map(|s| s.colour[0]).fold(0.0f32, f32::max)
    };
    let (dusk, day) = (glow(1.0), glow(0.18));
    assert!(day < 0.5 * dusk, "{day} {dusk}");
}

/// Over `max_lamp_screens` the lamps' lights are drawn smaller.
#[test]
fn lamps_that_cover_too_much_are_smaller() {
    let radius = |screens: f32| {
        let mut t = roomy();
        t.working.max_lamp_screens = screens;
        let mut p = player_of(&t);
        let snap = world("power_plant", 500);
        p.frame_with(&snap, &FlatGround::default(), &TALL, &now());
        let lights = p.sprites_and_lights().1;
        assert_eq!(lights.len(), 3);
        lights
            .iter()
            .map(|l| l.pos_radius[3])
            .fold(0.0f32, f32::max)
    };
    let (wide, tight) = (radius(4.0), radius(0.05));
    assert!(tight < 0.8 * wide, "{tight} {wide}");
}

/// Anchors by slot: a working building's points stand where `at` says, and a slot without one has none.
struct BySlot(fn(u32) -> Option<[f32; 2]>, &'static str);

impl Anchors for BySlot {
    fn anchor(&self, slot: u32, prefix: &str, n: usize, _: f32) -> Option<[f32; 3]> {
        if !prefix.starts_with(self.1) {
            return None;
        }
        let [x, z] = (self.0)(slot)?;
        Some([x + (n % 2) as f32, 0.0, z])
    }
}

/// `plants` power plants; the first has `hp`.
fn plants(plants: usize, hp: u32) -> SimSnapshot {
    let mut items = vec![("power_plant", 3, 3, 500); plants];
    items[0].3 = hp;
    let (views, table) = damaged_views(&items);
    SimSnapshot::of_views(views, table)
}

#[test]
fn working_plants_take_nothing_from_a_burning_building() {
    // The burning one (slot 0) has no anchors of work, so all it draws is its fire.
    let others = BySlot(
        |slot| (slot > 0).then_some([8.0 + (slot % 8) as f32, 10.0 + (slot / 8) as f32]),
        "fx_",
    );
    let mut t = SpriteTable::embedded();
    t.fill.max_fill_screens = 0.25;
    let drawn = |many: usize| {
        let mut p = player_of(&t);
        let mut snap = plants(1 + many, 60);
        for tick in 150..=200 {
            snap.set_tick_for_test(tick);
            p.frame_with(&snap, &FlatGround::default(), &others, &now());
        }
        p.sprites_and_lights().0.to_vec()
    };
    let (alone, crowd) = (drawn(0), drawn(30));
    assert!(alone.len() > 5, "{}", alone.len());
    assert!(crowd.len() > alone.len(), "nothing of the plants is drawn");
    for s in &alone {
        assert!(
            crowd
                .iter()
                .any(|c| c.pos_scale == s.pos_scale && c.anim == s.anim),
            "a piece of the fire is gone or smaller: {:?}",
            s.pos_scale
        );
    }
}

#[test]
fn the_glows_are_those_of_the_lamps_that_are_lit() {
    // Slots 0 to 11 are off the screen, 12 to 15 on it, each one farther from its middle than the one before.
    let lamps = BySlot(
        |slot| Some([if slot < 12 { 300.0 } else { 0.0 }, 12.0]),
        "light_flood",
    );
    let near = BySlot(
        |slot| {
            Some(match slot {
                0..12 => [300.0, 12.0],
                _ => [12.0 + 3.0 * (15 - slot) as f32, 12.0],
            })
        },
        "light_flood",
    );
    let given = |anchors: &BySlot, max: u32| {
        let mut t = roomy();
        t.working.max_lamps = max;
        let mut p = player_of(&t);
        p.frame_with(&plants(16, 500), &FlatGround::default(), anchors, &now());
        let mut lit: Vec<i32> = (p.sprites_and_lights().1.iter())
            .map(|l| l.pos_radius[0].round() as i32)
            .collect();
        let mut glows: Vec<i32> = (of(&p, "dot").iter())
            .map(|s| s.pos_scale[0].round() as i32)
            .collect();
        lit.sort_unstable();
        glows.sort_unstable();
        (lit, glows)
    };
    // The glow is drawn a step nearer to the eye than its lamp, along the view.
    let (lit, glows) = given(&near, 2);
    assert_eq!(lit, [12, 13]);
    assert_eq!(glows.len(), 2);
    assert!(
        glows.iter().zip(&lit).all(|(g, l)| (g - l).abs() <= 1),
        "{glows:?}"
    );
    // More lamps than `max_lamps` off the screen take no glow from those on it.
    let (lit, glows) = given(&lamps, 8);
    assert_eq!([lit.len(), glows.len()], [8, 8]);
}

/// Counts what is asked of the points of work. Nothing of the sprites is drawn at strategic zoom whatever is made, so
/// the gate shows in that the buildings are not looked at.
struct Asked(std::cell::Cell<u32>);

impl Anchors for Asked {
    fn anchor(&self, slot: u32, prefix: &str, n: usize, alpha: f32) -> Option<[f32; 3]> {
        let work = ["fx_chimney", "fx_steam", "light_"];
        if work.iter().any(|w| prefix.starts_with(w)) {
            self.0.set(self.0.get() + 1);
        }
        TALL.anchor(slot, prefix, n, alpha)
    }
}

#[test]
fn nothing_works_at_strategic_zoom() {
    let asked = |model_weight: f32| {
        let mut p = player_of(&roomy());
        let anchors = Asked(Default::default());
        let f = FxFrame {
            dt: 0.0,
            ..super::tests::frame(model_weight, 200.0)
        };
        p.frame_with(
            &world("power_plant", 500),
            &FlatGround::default(),
            &anchors,
            &f,
        );
        anchors.0.get()
    };
    assert!(asked(1.0) > 0, "close: the buildings are looked at");
    assert_eq!(asked(0.0), 0, "strategic");
}

/// When a lamp goes out (its building is no longer seen, or is being built), its glow goes with it, in the same player.
#[test]
fn the_glow_goes_out_with_its_lamp() {
    let mut p = player_of(&roomy());
    let mut lit_and_glows = |snap: &SimSnapshot| {
        p.frame_with(snap, &FlatGround::default(), &TALL, &now());
        [p.sprites_and_lights().1.len(), count(&p, "dot")]
    };
    let lit = world("power_plant", 500);
    let mut hidden = world("power_plant", 500);
    hidden.set_seen_for_test(vec![false]);
    let mut building = world("power_plant", 500);
    let id = building.views()[0].id;
    building.set_construction_for_test(id, Construction { left: 5, total: 10 }, false);
    for out in [hidden, building] {
        assert_eq!(lit_and_glows(&lit), [3, 3]);
        assert_eq!(lit_and_glows(&out), [0, 0]);
    }
}

/// However little room there is for sprites, a lamp has a light and a glow or neither.
#[test]
fn a_lamp_keeps_light_and_glow_together_when_the_sprites_are_full() {
    let given = |t: &SpriteTable| {
        let mut p = player_of(t);
        p.frame_with(
            &world("power_plant", 500),
            &FlatGround::default(),
            &TALL,
            &now(),
        );
        [p.sprites_and_lights().1.len(), count(&p, "dot")]
    };
    // More smoke than the list of working pieces holds.
    let mut t = roomy();
    t.working.chimney.emitter.per_s = 4000.0;
    assert_eq!(given(&t), [3, 3], "a full list of smoke");
    // No fill left for anything: the glows are not thinned by it.
    let mut t = roomy();
    t.fill.max_fill_screens = 1e-6;
    assert_eq!(given(&t), [3, 3], "no fill");
    // Room for so many sprites only: smoke goes first, then lamps, light and glow alike.
    let mut seen = [false; 4];
    for sprites in 0..200 {
        let mut t = roomy();
        t.flames.share = (sprites as f32 + 0.5) / sf_render::sprite::SPRITE_CAPACITY as f32;
        let [lights, glows] = given(&t);
        assert_eq!(lights, glows, "{sprites} sprites");
        seen[lights] = true;
    }
    assert_eq!([seen[0], seen[3]], [true, true], "{seen:?}");
    assert!(
        seen[1] || seen[2],
        "no step cuts some of the lamps: {seen:?}"
    );
}

/// The shipped glow only adds light: it has no cover, so nothing of the roof under it is painted over.
#[test]
fn the_shipped_glow_paints_over_nothing() {
    let mut p = player_of(&roomy());
    p.frame_with(
        &world("power_plant", 500),
        &FlatGround::default(),
        &TALL,
        &now(),
    );
    let dots = of(&p, "dot");
    assert_eq!(dots.len(), 3);
    for s in dots {
        assert!(s.colour[0] > 0.0 && s.colour[3] == 0.0, "{:?}", s.colour);
    }
}
