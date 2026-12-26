//! WP12.9-3: the event `Detected`. The sighting with its literal tick, one count per episode, the
//! pause with its bound, hits and kills of units (splash too, structures not), who is refused, and
//! a save in the middle of an episode and of a pause.

use super::*;
use crate::orders::Order;
use crate::save::outcome_tests::{self as ot, BARN, RIFLEMAN};
use crate::save::tests::settled;
use crate::terrain::NO_CELL;
use crate::vision::VisionRules;
use crate::weapons::{Loadout, WeaponTable};

const P2: PlayerId = PlayerId(2);
/// The intruder and the watcher.
const IN: PlayerId = P0;
const BY: PlayerId = P1;

fn detected(seen_for: u32, pause: u32) -> Event {
    Event::Detected {
        player: IN,
        by: BY,
        seen_for,
        pause,
    }
}

/// Each time it happens, variable 0 goes up by one.
fn counting(event: Event) -> TriggerRules {
    rules(
        &[0],
        vec![trig(Lifetime::Persistent, &[event], &[], &[add(0, 1)])],
    )
}

/// Three players with a headquarters each in the far corners (nothing there sees anything), units
/// that see three cells. Not yet given triggers.
fn bare_world(weapons: WeaponTable) -> World {
    let factions = [(P0, 1), (P1, 1), (P2, 1)];
    World::new(WorldConfig::new(7).with_map_size(40, 40))
        .unwrap()
        .with_units(ot::units())
        .unwrap()
        .with_weapons(weapons)
        .unwrap()
        .with_destruction(crate::destruction::DestructionConfig::DEFAULT)
        .unwrap()
        .with_buildings(ot::buildings())
        .unwrap()
        .with_player_factions(&factions)
        .unwrap()
        .with_repair(ot::RULES)
        .unwrap()
        .with_match(crate::outcome::MatchRules::new(&[P0, P1, P2]).unwrap())
        .unwrap()
}

fn seeing(w: World) -> World {
    w.with_vision(VisionRules::new(0, vec![(RIFLEMAN, 3000)]))
        .unwrap()
}

fn spawn(w: &mut World, owner: PlayerId, x: i32, y: i32) {
    let pos = Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
    ot::send(
        w,
        0,
        Command::SpawnUnit {
            kind: RIFLEMAN,
            pos,
            owner,
        },
    );
}

struct Field {
    w: World,
    /// The watcher's rifleman at (20, 10) and the intruder's at (20, 30), out of its sight.
    guard: EntityId,
    scout: EntityId,
    /// A third player's rifleman at (35, 10).
    third: EntityId,
    barn: EntityId,
}

fn fresh(event: Event, weapons: WeaponTable) -> World {
    seeing(bare_world(weapons))
        .with_triggers(counting(event))
        .unwrap()
}

fn field_with(event: Event, weapons: WeaponTable) -> Field {
    let mut w = fresh(event, weapons);
    for (p, x) in [(P0, 1), (P1, 20), (P2, 38)] {
        ot::place(&mut w, 0, HQ, p, x, 39);
    }
    ot::place(&mut w, 0, BARN, BY, 20, 11);
    spawn(&mut w, BY, 20, 10);
    spawn(&mut w, IN, 20, 30);
    spawn(&mut w, P2, 35, 10);
    w.step();
    w.step();
    let find = |w: &World, owner: PlayerId, kind: Kind| {
        let e = &w.entities;
        let i = (0..e.len())
            .find(|&i| e.alive[i] && e.owner[i] == owner && e.kind[i] == kind)
            .unwrap();
        EntityId::new(i as u32, e.generation[i])
    };
    let guard = find(&w, BY, RIFLEMAN);
    let scout = find(&w, IN, RIFLEMAN);
    let third = find(&w, P2, RIFLEMAN);
    let barn = find(&w, BY, BARN);
    Field {
        w,
        guard,
        scout,
        third,
        barn,
    }
}

fn field(event: Event) -> Field {
    field_with(event, ot::weapons())
}

impl Field {
    fn put(&mut self, id: EntityId, x: i32, y: i32) {
        let i = self.w.live_index(id).unwrap();
        let pos = Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
        self.w.entities.pos[i] = pos;
        self.w.entities.prev_pos[i] = pos;
    }

    /// The scout in the guard's sight, or far from it.
    fn show(&mut self, seen: bool) {
        let scout = self.scout;
        self.put(scout, 20, if seen { 8 } else { 30 });
    }

    fn count(&self) -> i32 {
        self.w.trigger_variables()[0]
    }

    fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.w.step();
        }
    }

    /// Steps until the count changes; the tick of that step. Fails after `limit` steps.
    fn next_count(&mut self, limit: u64) -> u64 {
        let before = self.count();
        for _ in 0..limit {
            let tick = self.w.tick().0;
            self.w.step();
            if self.count() != before {
                return tick;
            }
        }
        panic!("no count within {limit} ticks");
    }

    fn order(&mut self, player: PlayerId, id: EntityId, order: Order) {
        let tick = self.w.tick();
        let ids = vec![id];
        let command = Command::Order {
            ids,
            order,
            queued: false,
        };
        self.w.schedule(tick, player, command).unwrap();
    }

    /// `shooter` of `player` shoots at `target` until the first hit on anything has landed.
    fn shoot_once(&mut self, player: PlayerId, shooter: EntityId, target: EntityId) {
        self.order(player, shooter, Order::Attack(target));
        for _ in 0..40 {
            if self.w.step().shots > 0 {
                let tick = self.w.tick();
                let stop = Command::Stop { ids: vec![shooter] };
                self.w.schedule(tick, player, stop).unwrap();
                return;
            }
        }
        panic!("no shot");
    }
}

/// Mutations: `seen == seen_for` to `seen + 1 == seen_for`, or the run not reset.
#[test]
fn a_sighting_counts_in_its_fortieth_tick_and_once() {
    let mut f = field(detected(40, 400));
    f.run(3);
    assert_eq!(f.count(), 0);
    let start = f.w.tick().0;
    f.show(true);
    assert_eq!(f.next_count(100), start + 39);
    // Still in sight far beyond the pause: the same episode.
    f.run(1000);
    assert_eq!(f.count(), 1);
}

/// Mutation: `seen` not set to zero when the sight is lost.
#[test]
fn a_broken_sighting_does_not_count() {
    let mut f = field(detected(40, 400));
    for _ in 0..3 {
        f.show(true);
        f.run(39);
        f.show(false);
        f.run(1);
    }
    assert_eq!(f.count(), 0);
}

/// The mission's numbers: two sightings 5 s apart give 1, a third after the pause makes it two; a sighting
/// that completes inside the pause is dropped, also when it goes on past the pause.
/// Mutations: `<` to `<=` in the pause; the pause not looked at; a dropped sighting remembered.
#[test]
fn a_pause_drops_what_comes_in_it() {
    let mut f = field(detected(40, 400));
    f.show(true);
    let first = f.next_count(100);
    f.show(false);
    f.run(100);
    f.show(true);
    f.run(400);
    assert_eq!(f.count(), 1, "seen in the pause, and still seen after it");
    f.show(false);
    f.run(1);
    f.show(true);
    let second = f.w.tick().0 + 39;
    assert_eq!(f.next_count(100), second);
    assert_eq!(f.count(), 2);
    assert!(second - first >= 400);

    // The bound: a sighting that completes 399 ticks after the last count is dropped, one that
    // completes 400 ticks after counts.
    for (gap, expected) in [(399, 1), (400, 2)] {
        let mut f = field(detected(40, 400));
        f.show(true);
        let first = f.next_count(100);
        f.show(false);
        let start = first + gap - 39;
        f.run(start - f.w.tick().0);
        f.show(true);
        f.run(40);
        assert_eq!(f.count(), expected, "gap {gap}");
    }
}

/// Mutations: no hits recorded; the hit not passed to the event; the pause not applied to hits.
#[test]
fn a_hit_unit_counts_without_a_sighting_and_shares_the_pause() {
    let mut f = field(detected(40, 400));
    let (scout, guard) = (f.scout, f.guard);
    // Five cells off: in the rifle's reach, out of the guard's sight of three.
    f.put(scout, 20, 5);
    f.run(50);
    assert_eq!(f.count(), 0);
    f.shoot_once(IN, scout, guard);
    assert_eq!(f.count(), 1);
    // A second hit and a whole sighting inside the pause add nothing.
    f.run(20);
    f.shoot_once(IN, scout, guard);
    f.show(true);
    f.run(100);
    assert_eq!(f.count(), 1);
}

/// Mutations: the hit read from the slot after the dead have gone; only survivors recorded.
#[test]
fn a_killed_unit_counts() {
    let mut f = field(detected(40, 400));
    let (scout, guard) = (f.scout, f.guard);
    f.put(scout, 20, 5);
    let i = f.w.live_index(guard).unwrap();
    f.w.entities.hp[i] = 20;
    f.shoot_once(IN, scout, guard);
    assert!(f.w.live_index(guard).is_none(), "the guard died");
    assert_eq!(f.count(), 1);
}

/// Mutations: structures not left out; the attacker or the victim's owner not looked at.
#[test]
fn a_damaged_structure_and_other_players_do_not_count() {
    let mut f = field(detected(40, 400));
    let (scout, guard, third, barn) = (f.scout, f.guard, f.third, f.barn);
    f.put(scout, 20, 15);
    f.shoot_once(IN, scout, barn);
    assert_eq!(f.count(), 0, "a structure of the watcher");
    // A third player hits the guard.
    f.put(third, 20, 5);
    f.shoot_once(P2, third, guard);
    let i = f.w.live_index(guard).unwrap();
    assert!(f.w.entities.hp[i] < 50);
    assert_eq!(f.count(), 0, "hit by someone else");
    // The intruder hits someone else.
    f.put(third, 20, 20);
    f.shoot_once(IN, scout, third);
    assert_eq!(f.count(), 0, "someone else was hit");
    // And a third player in sight is no sighting.
    f.put(third, 20, 9);
    f.run(100);
    assert_eq!(f.count(), 0);
}

/// Mutations: splash damage not recorded; a hit without damage counted.
#[test]
fn a_splash_counts_and_a_hit_without_damage_does_not() {
    let weapons = |damage| {
        let mut rifle = ot::weapons().weapons()[0];
        rifle.damage = damage;
        rifle.splash_radius = Fx::from_int(3);
        WeaponTable::new(
            vec![rifle],
            vec![Loadout {
                unit: RIFLEMAN,
                weapons: vec![1],
            }],
        )
        .unwrap()
    };
    for (damage, expected) in [(20, 1), (0, 0)] {
        let mut f = field_with(detected(40, 400), weapons(damage));
        let (scout, barn) = (f.scout, f.barn);
        f.put(scout, 20, 15);
        // Aimed at the barn next to the guard.
        f.shoot_once(IN, scout, barn);
        assert_eq!(f.count(), expected, "splash, damage {damage}");
        // And at the guard itself, after the pause.
        f.run(400);
        let guard = f.guard;
        f.shoot_once(IN, scout, guard);
        assert_eq!(f.count(), 2 * expected, "direct, damage {damage}");
    }
}

/// Mutations: the check of the vision rules, of the neutrals (both orders) or of a bound left out.
#[test]
fn who_cannot_detect_is_refused() {
    let new = |e| bare(vec![0], vec![trig(Lifetime::Once, &[e], &[], &[])]).map(|_| ());
    let bad = Err(TriggerError::Detected { trigger: 0 });
    assert_eq!(MAX_DETECT_TICKS, 1_000_000);
    assert_eq!(new(detected(1, 0)), Ok(()));
    assert_eq!(new(detected(1_000_000, 1_000_000)), Ok(()));
    assert_eq!(new(detected(0, 0)), bad);
    assert_eq!(new(detected(1_000_001, 0)), bad);
    assert_eq!(new(detected(1, 1_000_001)), bad);
    let own = Event::Detected {
        player: BY,
        by: BY,
        seen_for: 1,
        pause: 0,
    };
    assert_eq!(new(own), bad);

    let r = || counting(detected(40, 400));
    let blind = bare_world(ot::weapons()).with_triggers(r());
    assert_eq!(blind.err(), Some(ConfigError::TriggerDetectedNoVision));
    for p in [IN, BY] {
        let refused = Some(ConfigError::TriggerDetectedNeutral(p));
        let w = seeing(bare_world(ot::weapons()));
        let w = w.with_neutrals(&[p]).unwrap().with_triggers(r());
        assert_eq!(w.err(), refused);
        let w = seeing(bare_world(ot::weapons()));
        let w = w.with_triggers(r()).unwrap().with_neutrals(&[p]);
        assert_eq!(w.err(), refused);
    }
    let w = seeing(bare_world(ot::weapons()))
        .with_neutrals(&[P2])
        .unwrap();
    assert!(w.with_triggers(r()).is_ok());
}

/// The bytes of the event in the rules hash, and of its state in section `t`.
#[test]
fn the_bytes_of_detected_are_pinned() {
    let digest = |e| {
        let w = seeing(bare_world(ot::weapons()))
            .with_triggers(counting(e))
            .unwrap();
        w.triggers.as_ref().unwrap().digest
    };
    assert_eq!(digest(detected(40, 400)), 5_082_202_964_531_027_269);
    let mut f = field(detected(40, 400));
    f.show(true);
    f.run(60);
    assert_eq!(f.w.checksum(), 7_353_145_438_735_767_474);
}

/// Mutations: `seen` or `last` not saved, not restored or not hashed.
#[test]
fn a_save_in_an_episode_and_in_a_pause_goes_on_the_same() {
    let reload = |f: &mut Field| {
        let w = std::mem::replace(&mut f.w, fresh(detected(40, 400), ot::weapons()));
        let w = settled(w);
        let bytes = w.save().unwrap();
        let back = World::restore(fresh(detected(40, 400), ot::weapons()), &bytes).unwrap();
        assert_eq!(back.save().unwrap(), bytes);
        assert_eq!(back.triggers, w.triggers);
        assert_eq!(back.checksum(), w.checksum());
        f.w = back;
    };
    let mut f = field(detected(40, 400));
    f.show(true);
    let start = f.w.tick().0;
    f.run(20);
    let covered = f.w.save_coverage();
    assert!(covered.contains(&"detect.seen"), "{covered:?}");
    reload(&mut f);
    // The episode goes on: the count comes in its fortieth tick.
    assert_eq!(f.next_count(100), start + 39);
    f.run(10);
    let covered = f.w.save_coverage();
    assert!(covered.contains(&"detect.last"), "{covered:?}");
    reload(&mut f);
    f.show(false);
    f.run(1);
    f.show(true);
    f.run(100);
    assert_eq!(f.count(), 1, "the pause goes on after the load");
    reload(&mut f);
    f.run(400);
    assert_eq!(f.count(), 1, "the episode is used up after the load");
}

/// Mutations: a bound of the restore check moved or left out.
#[test]
fn a_detection_state_that_cannot_be_is_refused() {
    let broken = |edit: fn(&mut DetectState, Tick)| {
        let mut f = field(detected(40, 400));
        f.run(50);
        let now = f.w.tick();
        edit(&mut f.w.triggers.as_mut().unwrap().detect[0], now);
        let bytes = f.w.save().unwrap();
        World::restore(fresh(detected(40, 400), ot::weapons()), &bytes).map(|_| ())
    };
    let refused = Err(SaveError::Corrupt(
        "a detection state that does not fit its event",
    ));
    assert_eq!(broken(|d, _| d.seen = 41), Ok(()));
    assert_eq!(broken(|d, _| d.seen = 42), refused);
    assert_eq!(broken(|d, now| d.last = Some(Tick(now.0 - 1))), Ok(()));
    assert_eq!(broken(|d, now| d.last = Some(now)), refused);
}

/// Every `Detected` event has its own state, in file order over all triggers, and a trigger that is done
/// keeps its place. Mutations: `detect_at += 1` or `detect_next += ..` dropped, or the latter moved below
/// the skip of a done trigger.
#[test]
fn each_detected_event_keeps_its_own_state() {
    let trigger_rules = || {
        rules(
            &[0, 0],
            vec![
                trig(Lifetime::Once, &[detected(10, 0)], &[], &[add(0, 1)]),
                trig(
                    Lifetime::Persistent,
                    &[detected(40, 0), detected(80, 0)],
                    &[],
                    &[add(1, 1)],
                ),
            ],
        )
    };
    let world = || {
        seeing(bare_world(ot::weapons()))
            .with_triggers(trigger_rules())
            .unwrap()
    };
    let mut f = field(detected(10, 0));
    // The same field under these rules.
    let mut w = world();
    for (p, x) in [(P0, 1), (P1, 20), (P2, 38)] {
        ot::place(&mut w, 0, HQ, p, x, 39);
    }
    spawn(&mut w, BY, 20, 10);
    spawn(&mut w, IN, 20, 30);
    w.step();
    w.step();
    let e = &w.entities;
    let scout = (0..e.len())
        .find(|&i| e.alive[i] && e.owner[i] == IN && e.kind[i] == RIFLEMAN)
        .unwrap();
    f.scout = EntityId::new(scout as u32, e.generation[scout]);
    f.w = w;
    f.show(true);
    let start = f.w.tick().0;
    let mut counts = Vec::new();
    for _ in 0..120 {
        let tick = f.w.tick().0;
        if tick == start + 20 {
            let w = std::mem::replace(&mut f.w, world());
            let bytes = settled(w).save().unwrap();
            f.w = World::restore(world(), &bytes).unwrap();
        }
        let before = f.w.trigger_variables().to_vec();
        f.w.step();
        if f.w.trigger_variables() != before {
            counts.push((tick - start, f.w.trigger_variables().to_vec()));
        }
    }
    assert_eq!(
        counts,
        [(9, vec![1, 0]), (39, vec![1, 1]), (79, vec![1, 2])]
    );
}

/// With no pause the event happens in every tick it is true, not only on an edge. Mutation:
/// `happened |= level` left out of the `Detected` arm.
#[test]
fn without_a_pause_hits_in_two_ticks_count_twice() {
    let mut f = field(detected(40, 0));
    let (first, guard) = (f.scout, f.guard);
    let pos = Vec2::new(Fx::from_int(19) + Fx::HALF, Fx::from_int(30) + Fx::HALF);
    let tick = f.w.tick();
    let command = Command::SpawnUnit {
        kind: RIFLEMAN,
        pos,
        owner: IN,
    };
    f.w.schedule(tick, P0, command).unwrap();
    f.w.step();
    f.w.step();
    let e = &f.w.entities;
    let i = (0..e.len())
        .rfind(|&i| e.alive[i] && e.owner[i] == IN && e.kind[i] == RIFLEMAN)
        .unwrap();
    let second = EntityId::new(i as u32, e.generation[i]);
    assert_ne!(first, second);
    f.put(first, 20, 5);
    f.put(second, 19, 6);
    f.order(IN, first, Order::Attack(guard));
    f.w.step();
    assert_eq!(f.count(), 1, "the first hit");
    f.order(IN, second, Order::Attack(guard));
    f.w.step();
    assert_eq!(
        f.count(),
        2,
        "the hit of the next tick, though the level did not fall"
    );
}

/// The restore bound of `seen` against the ticks that ran. Mutation: `d.seen <= now` left out.
#[test]
fn a_sighting_longer_than_the_game_is_refused() {
    let event = detected(1_000, 400);
    let broken = |extra: u64| {
        let mut f = field(event);
        f.run(5);
        let now = f.w.tick().0;
        f.w.triggers.as_mut().unwrap().detect[0].seen = u32::try_from(now + extra).unwrap();
        let bytes = f.w.save().unwrap();
        World::restore(fresh(event, ot::weapons()), &bytes).map(|_| ())
    };
    assert_eq!(broken(0), Ok(()));
    assert_eq!(
        broken(1),
        Err(SaveError::Corrupt(
            "a detection state that does not fit its event"
        ))
    );
}

/// Only units are sighted. Mutation: `e.cell[i] == NO_CELL` left out of `sights_unit`.
#[test]
fn a_structure_of_the_intruder_in_sight_does_not_count() {
    let mut f = field(detected(40, 400));
    let tick = f.w.tick().0;
    ot::place(&mut f.w, tick, BARN, IN, 21, 10);
    f.run(100);
    let e = &f.w.entities;
    let standing = (0..e.len()).any(|i| {
        e.alive[i] && e.owner[i] == IN && e.cell[i] != NO_CELL && e.pos[i].x.floor_int() == 21
    });
    assert!(standing, "the barn stands next to the guard");
    assert_eq!(f.count(), 0);
}
