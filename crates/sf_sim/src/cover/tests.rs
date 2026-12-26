//! WP12.9-7: who hides, and what hiding does. A watcher (player 1) stands at (20, 10) with a rifle of reach
//! 6 and a sight of 3; the scout (player 0) is put two cells south of it, in the cover zone, or elsewhere.

use super::*;
use crate::command::Command;
use crate::ids::{PlayerId, Tick};
use crate::save::outcome_tests::{self as ot, BARN, HQ, RIFLEMAN};
use crate::save::tests::settled;
use crate::targeting::TargetingConfig;
use crate::triggers::{Action, Event, Lifetime, Trigger, TriggerRules};
use crate::vision::VisionRules;
use crate::weapons::{Loadout, ProjectileKind, WeaponTable};
use crate::world::WorldConfig;
use sf_math::{Fx, Vec2};

const SCOUT: PlayerId = PlayerId(0);
const GUARD: PlayerId = PlayerId(1);
/// Columns 18 to 22 of the rows 12 to 16
const ZONE: Zone = Zone {
    min: crate::Cell::new(18, 12),
    max: crate::Cell::new(22, 16),
};

fn cover() -> CoverRules {
    CoverRules {
        zones: vec![ZONE],
        kinds: vec![RIFLEMAN],
    }
}

fn counting() -> TriggerRules {
    let trigger = Trigger {
        lifetime: Lifetime::Persistent,
        events: vec![Event::Detected {
            player: SCOUT,
            by: GUARD,
            seen_for: 40,
            pause: 400,
        }],
        conditions: Vec::new(),
        actions: vec![Action::AddVariable {
            variable: 0,
            amount: 1,
        }],
    };
    TriggerRules::new(Vec::new(), Vec::new(), vec![0], vec![trigger]).unwrap()
}

fn fresh(cover: Option<CoverRules>, weapons: WeaponTable) -> World {
    let w = World::new(WorldConfig::new(7).with_map_size(40, 40))
        .unwrap()
        .with_units(ot::units())
        .unwrap()
        .with_weapons(weapons)
        .unwrap()
        .with_targeting(TargetingConfig::DEFAULT)
        .unwrap()
        .with_destruction(crate::destruction::DestructionConfig::DEFAULT)
        .unwrap()
        .with_buildings(ot::buildings())
        .unwrap()
        .with_player_factions(&[(SCOUT, 1), (GUARD, 1)])
        .unwrap()
        .with_repair(ot::RULES)
        .unwrap()
        .with_match(crate::outcome::MatchRules::new(&[SCOUT, GUARD]).unwrap())
        .unwrap()
        .with_vision(VisionRules::new(0, vec![(RIFLEMAN, 3000)]))
        .unwrap();
    let w = match cover {
        Some(c) => w.with_cover(c).unwrap(),
        None => w,
    };
    w.with_triggers(counting()).unwrap()
}

fn at(x: i32, y: i32) -> Vec2 {
    Vec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF)
}

struct Field {
    w: World,
    scout: EntityId,
    guard: EntityId,
}

/// The guard at (20, 10), the scout at (`x`, `y`), a headquarters each in the far corners.
fn field_with(cover: Option<CoverRules>, weapons: WeaponTable, x: i32, y: i32) -> Field {
    let mut w = fresh(cover, weapons);
    for (p, hx) in [(SCOUT, 1), (GUARD, 38)] {
        ot::place(&mut w, 0, HQ, p, hx, 39);
    }
    for (owner, pos) in [(GUARD, at(20, 10)), (SCOUT, at(x, y))] {
        let kind = RIFLEMAN;
        ot::send(&mut w, 0, Command::SpawnUnit { kind, pos, owner });
    }
    w.step();
    let find = |w: &World, owner: PlayerId| {
        let e = &w.entities;
        let i = (0..e.len())
            .find(|&i| e.alive[i] && e.owner[i] == owner && e.kind[i] == RIFLEMAN)
            .unwrap();
        EntityId::new(i as u32, e.generation[i])
    };
    let (scout, guard) = (find(&w, SCOUT), find(&w, GUARD));
    Field { w, scout, guard }
}

/// The scout in the zone, two cells from the guard.
fn hidden_field() -> Field {
    field_with(Some(cover()), ot::weapons(), 20, 12)
}

impl Field {
    fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.w.step();
        }
    }

    fn hp(&self, id: EntityId) -> u32 {
        self.w.live_index(id).map_or(0, |i| self.w.entities.hp[i])
    }

    fn count(&self) -> i32 {
        self.w.trigger_variables()[0]
    }

    fn order(&mut self, player: PlayerId, id: EntityId, order: Order) {
        let tick = self.w.tick();
        let command = Command::Order {
            ids: vec![id],
            order,
            queued: false,
        };
        self.w.schedule(tick, player, command).unwrap();
    }

    fn order_of(&self, id: EntityId) -> Order {
        self.w.entities.order[self.w.live_index(id).unwrap()]
    }

    /// Puts the unit somewhere else, standing.
    fn put(&mut self, id: EntityId, x: i32, y: i32) {
        let i = self.w.live_index(id).unwrap();
        self.w.entities.pos[i] = at(x, y);
        self.w.entities.prev_pos[i] = at(x, y);
    }
}

/// Mutations: the hidden not left out of `sights_unit`, or not passed to the scan; the scan of a hidden unit
/// not stopped (it would shoot the guard, who is in its reach).
#[test]
fn a_scout_standing_in_cover_is_not_seen_not_shot_and_holds_its_fire() {
    let mut f = hidden_field();
    f.run(200);
    assert!(f.w.is_hidden(f.scout));
    assert!(!f.w.is_hidden(f.guard), "outside the zone");
    assert_eq!((f.hp(f.scout), f.hp(f.guard), f.count()), (50, 50, 0));
    assert_eq!(f.order_of(f.guard), Order::Idle);
    assert_eq!(f.order_of(f.scout), Order::Idle);
    // The same without cover: they fight, and the guard notices (by the hit, at once).
    let mut f = field_with(None, ot::weapons(), 20, 12);
    f.run(200);
    assert!(f.hp(f.scout) < 50 || f.hp(f.guard) < 50);
    assert_eq!(f.count(), 1);
}

/// Mutations: `Order::Move` among the orders that hide; the comparison of the two positions left out.
#[test]
fn an_order_to_move_or_a_step_shows_it_at_once() {
    let mut f = hidden_field();
    f.run(5);
    f.order(SCOUT, f.scout, Order::Move(at(21, 12)));
    f.w.step();
    assert!(!f.w.is_hidden(f.scout), "in the tick of the order");
    // It arrives, stands, and is gone again. The arrival step is a move.
    f.run(100);
    assert_eq!(f.order_of(f.scout), Order::Idle);
    assert!(f.w.is_hidden(f.scout));
    // Pushed, with no order: seen in that tick.
    let i = f.w.live_index(f.scout).unwrap();
    f.w.entities.prev_pos[i] = at(20, 13);
    assert!(!f.w.is_hidden(f.scout));
}

/// Which orders hide. Mutations: a variant added to or taken from the list in `unseen`.
#[test]
fn only_a_unit_with_no_order_to_move_or_fire_hides() {
    let f = hidden_field();
    let i = f.w.live_index(f.scout).unwrap();
    let mut e = f.w.entities;
    let c = cover();
    let p = e.pos[i];
    use crate::orders::GuardTarget;
    for (order, hides) in [
        (Order::Idle, true),
        (Order::HoldPosition, true),
        (Order::Guard(GuardTarget::Point(p)), true),
        (Order::Guard(GuardTarget::Entity(f.guard)), true),
        (Order::Move(p), false),
        (Order::AttackMove(p), false),
        (Order::Attack(f.guard), false),
        (Order::Pursue(f.guard), false),
        (Order::AttackGround(p), false),
        (Order::Scatter, false),
    ] {
        e.order[i] = order;
        assert_eq!(c.unseen(&e, i), hides, "{order:?}");
    }
    // Only a kind with the flag.
    e.order[i] = Order::Idle;
    let none = CoverRules {
        kinds: vec![BARN],
        ..cover()
    };
    assert!(!none.unseen(&e, i));
    // The corners of the zone are part of it; a cell past them is not.
    for (x, y, hides) in [
        (18, 12, true),
        (22, 16, true),
        (17, 12, false),
        (23, 16, false),
        (18, 11, false),
        (22, 17, false),
    ] {
        e.pos[i] = at(x, y);
        e.prev_pos[i] = at(x, y);
        assert_eq!(c.unseen(&e, i), hides, "({x}, {y})");
    }
}

/// Mutation: the hidden not left out of the check of an engagement, or of the weapon stage.
#[test]
fn a_shooter_loses_a_target_that_hides() {
    // Seen outside the zone; the guard engages it.
    let mut f = field_with(Some(cover()), ot::weapons(), 20, 11);
    f.run(3);
    assert!(matches!(f.order_of(f.guard), Order::Pursue(_)));
    let hp = f.hp(f.scout);
    assert!(hp < 50);
    // Now it stands in cover (its own engagement ends with the move there).
    f.order(SCOUT, f.scout, Order::HoldPosition);
    f.put(f.scout, 20, 12);
    f.run(100);
    assert!(f.w.is_hidden(f.scout));
    assert_eq!(f.hp(f.scout), hp, "not one shot more");
    assert_eq!(f.order_of(f.guard), Order::Idle);
}

/// Mutations: the refusal in `accepts_order` left out (the command counts as executed); the orders not ended
/// (`end_orders_on_hidden`), so the unit walks to it.
#[test]
fn an_order_on_a_hidden_unit_is_no_way_round() {
    use crate::orders::GuardTarget;
    for order in [Order::Attack as fn(EntityId) -> Order, |id| {
        Order::Guard(GuardTarget::Entity(id))
    }] {
        let mut f = hidden_field();
        f.order(GUARD, f.guard, order(f.scout));
        let report = f.w.step();
        assert_eq!((report.commands_executed, report.commands_ignored), (0, 1));
        f.run(100);
        assert_eq!(f.hp(f.scout), 50);
        assert_eq!(f.order_of(f.guard), Order::Idle);
    }
    // Given while it was seen (far off, out of reach, so the guard is on its way): it ends when the scout hides.
    let mut f = field_with(Some(cover()), ot::weapons(), 20, 30);
    f.order(GUARD, f.guard, Order::Attack(f.scout));
    f.run(3);
    assert_eq!(f.order_of(f.guard), Order::Attack(f.scout));
    f.put(f.scout, 20, 16);
    f.w.step();
    assert_eq!(f.order_of(f.guard), Order::Idle);
    // Its own side may still follow it.
    let mut f = hidden_field();
    let pos = at(5, 5);
    let (kind, owner) = (RIFLEMAN, SCOUT);
    let tick = f.w.tick().0;
    ot::send(&mut f.w, tick, Command::SpawnUnit { kind, pos, owner });
    f.w.step();
    let friend = {
        let e = &f.w.entities;
        let i = (0..e.len())
            .find(|&i| e.alive[i] && e.pos[i] == pos)
            .unwrap();
        EntityId::new(i as u32, e.generation[i])
    };
    f.order(SCOUT, friend, Order::Guard(GuardTarget::Entity(f.scout)));
    assert_eq!(f.w.step().commands_executed, 1);
    f.run(3);
    assert!(matches!(f.order_of(friend), Order::Guard(_)));
}

/// An order to fire is the scout's own choice: it is seen while the order lasts.
#[test]
fn a_hidden_unit_that_is_ordered_to_fire_is_seen() {
    let mut f = hidden_field();
    f.order(SCOUT, f.scout, Order::Attack(f.guard));
    f.run(15);
    assert!(!f.w.is_hidden(f.scout));
    assert!(f.hp(f.guard) < 50);
    assert!(f.hp(f.scout) < 50, "and shot at");
}

fn splash() -> WeaponTable {
    let mut rifle = ot::weapons().weapons()[0];
    rifle.splash_radius = Fx::from_int(2);
    let loadout = Loadout {
        unit: RIFLEMAN,
        weapons: vec![1],
    };
    WeaponTable::new(vec![rifle], vec![loadout]).unwrap()
}

/// Splash still hurts it; being hit does not show it, and it does not fire back. Mutation: the hidden victim
/// not left out of the return fire.
#[test]
fn splash_hurts_it_and_it_does_not_answer() {
    let mut f = field_with(Some(cover()), splash(), 20, 12);
    f.order(GUARD, f.guard, Order::AttackGround(at(20, 13)));
    f.run(3);
    assert!(f.hp(f.scout) < 50);
    assert_eq!(f.order_of(f.scout), Order::Idle);
    assert!(f.w.is_hidden(f.scout));
    assert_eq!(f.hp(f.guard), 50);
}

/// A shot that is still in the air when its shooter hides starts no return fire against him. Mutation: the
/// hidden attacker not left out of the return fire (the guard would take the scout as its target).
#[test]
fn a_shooter_that_has_hidden_is_not_answered() {
    let mut rifle = ot::weapons().weapons()[0];
    rifle.projectile = ProjectileKind::Arc;
    rifle.projectile_speed_per_tick = Fx::from_ratio(2, 10);
    rifle.flight_height = Fx::from_int(1);
    rifle.splash_radius = Fx::ONE;
    let loadout = Loadout {
        unit: RIFLEMAN,
        weapons: vec![1],
    };
    let weapons = WeaponTable::new(vec![rifle], vec![loadout]).unwrap();
    let mut f = field_with(Some(cover()), weapons, 20, 14);
    f.order(SCOUT, f.scout, Order::Attack(f.guard));
    let launched = (0..20).any(|_| f.w.step().launched > 0);
    assert!(launched);
    let tick = f.w.tick();
    let stop = Command::Stop { ids: vec![f.scout] };
    f.w.schedule(tick, SCOUT, stop).unwrap();
    for _ in 0..40 {
        f.w.step();
        assert_eq!(f.order_of(f.guard), Order::Idle, "tick {:?}", f.w.tick());
    }
    assert!(f.hp(f.guard) < 50, "the shot landed");
}

/// Cover nobody stands in changes nothing, step for step.
#[test]
fn outside_the_zones_the_world_goes_as_without_cover() {
    let mut with = field_with(Some(cover()), ot::weapons(), 20, 11);
    let mut without = field_with(None, ot::weapons(), 20, 11);
    for _ in 0..200 {
        assert_eq!(with.w.step().checksum, without.w.step().checksum);
    }
    assert_eq!(with.count(), 1);
}

/// A save holds nothing of cover: the position of the tick before and the order are in it already. The rules are
/// in its digest, so a world with other cover refuses it. Mutation: the rules left out of the digest.
#[test]
fn a_save_while_hidden_goes_on_the_same() {
    let mut f = hidden_field();
    f.run(20);
    let w = settled(std::mem::replace(&mut f.w, fresh(None, ot::weapons())));
    assert!(w.is_hidden(f.scout));
    let bytes = w.save().unwrap();
    let back = World::restore(fresh(Some(cover()), ot::weapons()), &bytes).unwrap();
    assert_eq!(back.save().unwrap(), bytes);
    assert!(back.is_hidden(f.scout));
    let (mut a, mut b) = (w, back);
    for _ in 0..100 {
        assert_eq!(a.step().checksum, b.step().checksum);
    }
    assert!(a.is_hidden(f.scout));
    let other = CoverRules {
        zones: vec![Zone {
            max: crate::Cell::new(22, 17),
            ..ZONE
        }],
        ..cover()
    };
    for wrong in [None, Some(other)] {
        assert!(World::restore(fresh(wrong, ot::weapons()), &bytes).is_err());
    }
}

/// A world without cover hashes and saves as before: its digest is that of a world that never heard of it.
/// The cover is given before the start and once.
#[test]
fn cover_is_given_once_and_before_the_start() {
    let once = fresh(Some(cover()), ot::weapons());
    assert_eq!(once.with_cover(cover()).err(), Some(ConfigError::Cover));
    let mut started = fresh(None, ot::weapons());
    started.step();
    assert_eq!(started.tick(), Tick(1));
    assert_eq!(started.with_cover(cover()).err(), Some(ConfigError::Cover));
}

/// A target that comes to rest in cover in this very step is not fired at, though the order on it only ends in the
/// next. Mutation: the hidden not left out of the weapon stage.
#[test]
fn a_target_that_comes_to_rest_in_cover_is_not_fired_at() {
    let mut f = field_with(Some(cover()), ot::weapons(), 20, 12);
    // It has just stepped, so it is seen at the start of the step and an order on it is taken.
    let i = f.w.live_index(f.scout).unwrap();
    f.w.entities.prev_pos[i] = at(20, 13);
    f.order(GUARD, f.guard, Order::Attack(f.scout));
    let report = f.w.step();
    assert_eq!((report.commands_executed, report.shots), (1, 0));
    assert!(f.w.is_hidden(f.scout));
    f.run(20);
    assert_eq!(f.hp(f.scout), 50);
    assert_eq!(f.order_of(f.guard), Order::Idle);
}

/// An armed structure lets go of a target that hides. Mutation: the hidden not left out of `defence_check`.
#[test]
fn a_defence_lets_go_of_a_target_that_hides() {
    let range = Fx::from_int(6);
    let mut tower = ot::units_with_reach(BARN, range);
    let weapons = WeaponTable::new(
        ot::weapons().weapons().to_vec(),
        [RIFLEMAN, BARN]
            .map(|unit| Loadout {
                unit,
                weapons: vec![1],
            })
            .to_vec(),
    )
    .unwrap();
    let w = World::new(WorldConfig::new(7).with_map_size(40, 40))
        .unwrap()
        .with_units(std::mem::take(&mut tower))
        .unwrap()
        .with_weapons(weapons)
        .unwrap()
        .with_targeting(TargetingConfig::DEFAULT)
        .unwrap()
        .with_buildings(ot::buildings())
        .unwrap()
        .with_cover(cover())
        .unwrap();
    let mut w = w;
    ot::place(&mut w, 0, BARN, GUARD, 20, 9);
    let (kind, pos, owner) = (RIFLEMAN, at(20, 11), SCOUT);
    ot::send(&mut w, 0, Command::SpawnUnit { kind, pos, owner });
    for _ in 0..3 {
        w.step();
    }
    let barn = (0..w.entities.len())
        .find(|&i| w.entities.kind[i] == BARN)
        .unwrap();
    let scout = (0..w.entities.len())
        .find(|&i| w.entities.kind[i] == RIFLEMAN)
        .unwrap();
    assert!(w.entities.turret_target[barn].is_some(), "it has it");
    let order = Command::Order {
        ids: vec![EntityId::new(scout as u32, w.entities.generation[scout])],
        order: Order::HoldPosition,
        queued: false,
    };
    let tick = w.tick();
    w.schedule(tick, SCOUT, order).unwrap();
    w.entities.pos[scout] = at(20, 12);
    w.entities.prev_pos[scout] = at(20, 12);
    w.step();
    assert!(w.unseen(scout));
    assert_eq!(w.entities.turret_target[barn], None);
}
