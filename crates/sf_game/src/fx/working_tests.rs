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
