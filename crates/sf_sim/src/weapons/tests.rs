use super::*;
use crate::ids::PlayerId;
use crate::units::UnitStats;
use crate::world::{World, WorldConfig};
use sf_math::Vec2;

const GUNNER: Kind = Kind(1);
const GUN: u16 = 3;

fn stats() -> WeaponStats {
    WeaponStats {
        kind: GUN,
        range: Fx::from_int(4),
        min_range: Fx::ZERO,
        reload_ticks: 20,
        burst: 3,
        burst_delay_ticks: 4,
        damage: 5,
        damage_type: 0,
        projectile: ProjectileKind::Instant,
        projectile_speed_per_tick: Fx::ZERO,
        flight_height: Fx::ZERO,
        guide_turn_per_tick: 0,
        splash_radius: Fx::ZERO,
        splash_inner: Fx::ZERO,
        friendly_fire: true,
        mount: Mount::Hull,
        fire_arc: 8,
    }
}

fn world() -> World {
    let unit = UnitStats {
        kind: GUNNER,
        hp: 50,
        movement_class: Some(0),
        speed_per_tick: Fx::from_ratio(1, 10),
        turn_per_tick: 16,
        size: Fx::ONE,
        footprint: None,
        weapon_range: Fx::from_int(4),
        turret_per_tick: 0,
    };
    let table = WeaponTable::new(
        vec![stats()],
        vec![Loadout {
            unit: GUNNER,
            weapons: vec![GUN],
        }],
    )
    .unwrap();
    World::new(WorldConfig::new(1).with_map_size(32, 32))
        .unwrap()
        .with_units(UnitTable::new(vec![unit]).unwrap())
        .unwrap()
        .with_weapons(table)
        .unwrap()
}

fn spawn(w: &mut World) -> usize {
    let tick = w.tick();
    w.schedule(
        tick,
        PlayerId(0),
        crate::Command::SpawnUnit {
            kind: GUNNER,
            pos: Vec2::from_ints(5, 5),
            owner: PlayerId(0),
        },
    )
    .unwrap();
    w.step();
    w.slot_count() - 1
}

#[test]
fn the_tail_is_what_is_left_of_the_reload_after_the_burst() {
    let w = stats();
    // Three shots, two gaps of four: shot one at tick 0, shot three at tick 8, the next burst at tick 20
    assert_eq!(w.tail_ticks(), 12);
    assert_eq!(2 * w.burst_delay_ticks + w.tail_ticks(), w.reload_ticks);
    let single = WeaponStats {
        burst: 1,
        burst_delay_ticks: 0,
        ..stats()
    };
    assert_eq!(single.tail_ticks(), single.reload_ticks);
}

#[test]
fn rest_is_ready_with_no_burst() {
    assert!(at_rest(&REST));
    let mut s = REST;
    s[2].wait = 1;
    assert!(!at_rest(&s));
    let mut s = REST;
    s[0].burst_left = 1;
    assert!(!at_rest(&s));
    assert_eq!(SlotState::default(), REST[0]);
}

#[test]
fn every_part_of_the_state_is_in_the_checksum_and_putting_it_back_puts_the_checksum_back() {
    let mut w = world();
    let i = spawn(&mut w);
    let rest = w.checksum();
    // At rest the section holds the table and nobody: the checksum differs from the world that
    // has no table, from the first tick.
    let mut unarmed = World::new(WorldConfig::new(1).with_map_size(32, 32))
        .unwrap()
        .with_units(w.unit_table().clone())
        .unwrap();
    spawn(&mut unarmed);
    assert_ne!(rest, unarmed.checksum());
    // Each field of each slot moves it, and putting it back puts the checksum back.
    let mut seen = vec![rest];
    for (slot, wait, burst_left) in [
        (0, 1, 0),
        (0, 2, 0),
        (0, 0, 1),
        (0, 0, 2),
        (1, 1, 0),
        (3, 0, 1),
    ] {
        w.entities.weapon[i][slot].wait = wait;
        w.entities.weapon[i][slot].burst_left = burst_left;
        let c = w.checksum();
        assert!(
            !seen.contains(&c),
            "slot {slot} wait {wait} burst {burst_left}"
        );
        seen.push(c);
        w.entities.weapon[i] = REST;
        assert_eq!(w.checksum(), rest);
    }
    // The table is in it too.
    w.entities.weapon[i][0].wait = 1;
    let with_table = w.checksum();
    let mut other = stats();
    other.damage += 1;
    let table = WeaponTable::new(
        vec![other],
        vec![Loadout {
            unit: GUNNER,
            weapons: vec![GUN],
        }],
    )
    .unwrap();
    w.arsenal = Arsenal::new(table, &w.units).unwrap();
    assert_ne!(w.checksum(), with_table);
}

#[test]
fn reach_is_measured_to_the_edge_and_both_ends_are_inclusive() {
    let w = WeaponStats {
        min_range: Fx::from_int(2),
        ..stats()
    };
    let edge = Fx::HALF;
    let at = |d: Fx| d.square();
    // A range of 4 reaches a middle 4 and a half away (the edge is 4 away) and not a hair farther.
    assert!(in_reach(&w, at(Fx::from_ratio(9, 2)), edge, Fx::ZERO));
    assert!(!in_reach(
        &w,
        at(Fx::from_ratio(9, 2) + Fx::EPSILON),
        edge,
        Fx::ZERO
    ));
    // A minimum of 2 does not reach a middle 2 and a half away or nearer, but exactly 2 and a half is out
    // of the minimum, since the edge is then 2 away.
    assert!(in_reach(&w, at(Fx::from_ratio(5, 2)), edge, Fx::ZERO));
    assert!(!in_reach(
        &w,
        at(Fx::from_ratio(5, 2) - Fx::EPSILON),
        edge,
        Fx::ZERO
    ));
    assert!(!in_reach(&w, at(Fx::ZERO), edge, Fx::ZERO));
    // No minimum: right on top of the target is in reach (it counts as aimed).
    assert!(in_reach(&stats(), at(Fx::ZERO), edge, Fx::ZERO));
    // The contact rule (WP11.12p round 4): a range of half a cell against a target whose edge is
    // 4/5 out reaches a middle 13/10 away; with the bodies touching at 27/20 a middle that far off
    // is in reach too and a hair farther is not. The minimum range is not touched by it.
    let short = WeaponStats {
        range: Fx::HALF,
        ..stats()
    };
    let (edge, contact) = (Fx::from_ratio(4, 5), Fx::from_ratio(27, 20));
    assert!(!in_reach(
        &short,
        at(Fx::from_ratio(27, 20)),
        edge,
        Fx::ZERO
    ));
    assert!(in_reach(&short, at(Fx::from_ratio(27, 20)), edge, contact));
    assert!(!in_reach(
        &short,
        at(Fx::from_ratio(27, 20) + Fx::EPSILON),
        edge,
        contact
    ));
    assert_eq!(reach_to(Fx::HALF, edge, contact), contact);
    assert_eq!(
        reach_to(Fx::from_int(4), edge, contact),
        Fx::from_int(4) + edge
    );
    assert!(!in_reach(&w, at(Fx::ZERO), Fx::HALF, Fx::from_int(3)));
}

#[test]
fn a_weapon_scores_zero_against_an_armor_that_takes_nothing_and_the_best_weapon_chooses() {
    let mut w = world();
    let i = spawn(&mut w);
    let def = w.entities.def[i];
    // Without an armor table every hit is a hundred percent.
    assert_eq!(w.arsenal.percent(&stats(), def), 100);
    let pick = w
        .arsenal
        .best_against(def, def, Fx::from_int(4), Fx::HALF, Fx::ZERO, true)
        .expect("in reach");
    assert_eq!(pick.reach, Fx::from_int(4));
    assert_eq!(pick.score, weapon_score(&stats(), 100));
    // Too far for the weapon: nothing, unless the distance does not matter.
    let far = Fx::from_int(100);
    assert!(
        w.arsenal
            .best_against(def, def, far, Fx::HALF, Fx::ZERO, true)
            .is_none()
    );
    assert!(
        w.arsenal
            .best_against(def, def, far, Fx::HALF, Fx::ZERO, false)
            .is_some()
    );
    assert!(w.arsenal.is_armed(def));
}

#[test]
fn a_new_entity_in_a_used_slot_starts_ready() {
    let mut w = world();
    let i = spawn(&mut w);
    w.entities.weapon[i][0].wait = 7;
    w.entities.weapon[i][0].burst_left = 2;
    let id = EntityId::new(i as u32, w.entities.generation[i]);
    let tick = w.tick();
    w.schedule(tick, PlayerId(0), crate::Command::Despawn { id })
        .unwrap();
    w.step();
    assert!(at_rest(&w.entities.weapon[i]));
    spawn(&mut w);
    assert!(at_rest(&w.entities.weapon[i]));
}

/// A table with armor whose every hashed field can be changed on its own (fix round 0 of
/// WP13.1c-1): two weapons, one loadout, a two-by-one armor grid.
fn digest_table(
    change_weapon: impl FnOnce(&mut WeaponStats),
    change_loadout: impl FnOnce(&mut Loadout),
    percent: u16,
) -> WeaponTable {
    // The changed weapon is not in the loadout, so a new `kind` needs no other change.
    let w = stats();
    let mut other = stats();
    other.kind = 9;
    other.projectile = ProjectileKind::Straight;
    other.projectile_speed_per_tick = Fx::ONE;
    other.splash_radius = Fx::from_int(2);
    change_weapon(&mut other);
    let mut l = Loadout {
        unit: GUNNER,
        weapons: vec![GUN],
    };
    change_loadout(&mut l);
    let armor = ArmorTable::new(
        vec![0, 1],
        vec![1],
        vec![(0, 1, percent), (1, 1, 50)],
        vec![(GUNNER, 1)],
    )
    .unwrap();
    WeaponTable::new(vec![w, other], vec![l])
        .unwrap()
        .with_armor(armor)
        .unwrap()
}

#[test]
fn every_weapon_loadout_and_armor_field_is_in_the_rules_digest() {
    let base = digest_table(|_| {}, |_| {}, 100);
    // The rules digest of a save is the stored digest; the armor table's own work-out must agree.
    assert_eq!(base.rules_digest(), base.digest());
    let armor = base.armor().unwrap();
    assert_eq!(armor.rules_digest(), armor.digest());
    type Change = fn(&mut WeaponStats);
    let weapon: [(&str, Change); 17] = [
        ("kind", |w| w.kind = 10),
        ("range", |w| w.range = Fx::from_int(5)),
        ("min_range", |w| w.min_range = Fx::ONE),
        ("reload_ticks", |w| w.reload_ticks = 21),
        ("burst", |w| w.burst = 2),
        ("burst_delay_ticks", |w| w.burst_delay_ticks = 5),
        ("damage", |w| w.damage = 6),
        ("damage_type", |w| w.damage_type = 1),
        ("projectile", |w| w.projectile = ProjectileKind::Arc),
        ("projectile_speed_per_tick", |w| {
            w.projectile_speed_per_tick = Fx::from_int(2)
        }),
        ("flight_height", |w| w.flight_height = Fx::ONE),
        ("guide_turn_per_tick", |w| w.guide_turn_per_tick = 1),
        ("splash_radius", |w| w.splash_radius = Fx::from_int(3)),
        ("splash_inner", |w| w.splash_inner = Fx::ONE),
        ("friendly_fire", |w| w.friendly_fire = false),
        ("mount", |w| w.mount = Mount::Turret),
        ("fire_arc", |w| w.fire_arc = 7),
    ];
    for (name, change) in weapon {
        let t = digest_table(change, |_| {}, 100);
        assert_ne!(t.rules_digest(), base.rules_digest(), "weapon {name}");
    }
    let t = digest_table(|_| {}, |l| l.unit = Kind(2), 100);
    assert_ne!(t.rules_digest(), base.rules_digest(), "loadout unit");
    let t = digest_table(|_| {}, |l| l.weapons = vec![9], 100);
    assert_ne!(t.rules_digest(), base.rules_digest(), "loadout weapons");
    let t = digest_table(|_| {}, |_| {}, 90);
    assert_ne!(t.rules_digest(), base.rules_digest(), "armor percent");
    let a = t.armor().unwrap();
    assert_eq!(a.rules_digest(), a.digest());
}

/// WP0.109 (final review B2): `scan_shortfalls` finds a shooter whose scan (range + widest radius) is shorter
/// than the contact distance of its body and the target's, and finds none once the scan covers it.
#[test]
fn scan_shortfalls_reports_a_body_wider_than_the_scan() {
    let unit = |kind: Kind, size: Fx, weapon_range: Fx| UnitStats {
        kind,
        hp: 50,
        movement_class: Some(0),
        speed_per_tick: Fx::from_ratio(1, 10),
        turn_per_tick: 16,
        size,
        footprint: None,
        weapon_range,
        turret_per_tick: 0,
    };
    let wide = Kind(2);
    let short = || {
        let mut w = stats();
        w.range = Fx::HALF;
        WeaponTable::new(
            vec![w],
            vec![Loadout {
                unit: GUNNER,
                weapons: vec![GUN],
            }],
        )
        .unwrap()
    };
    let units = |body: Fx| {
        UnitTable::new(vec![
            unit(GUNNER, Fx::ONE, Fx::HALF),
            unit(wide, Fx::ONE, Fx::ZERO),
        ])
        .unwrap()
        .with_bodies(&[(wide, body)])
        .unwrap()
    };
    // Scan 0.5 + widest 0.5 = 1.0. Contact with a body of 1.0 is 0.5 + 0.5: covered (and the gunner itself too).
    assert_eq!(scan_shortfalls(short(), &units(Fx::ONE)), Ok(vec![]));
    // A body of 2.0: contact 0.5 + 1.0 = 1.5 > 1.0, the gunner would never pick it on its own.
    assert_eq!(
        scan_shortfalls(short(), &units(Fx::from_int(2))),
        Ok(vec![(GUNNER, wide)])
    );
}

/// WP0.109 (final review B5): force fire at a point inside the weapon's minimum range. `docs/rules/props.md`
/// says the unit "goes until the point is within the first weapon's reach ... and fires every weapon that
/// reaches"; it does not say what happens inside the minimum range. Today's behaviour, pinned here and written
/// down as an open gap in `props.md`: the order counts as arrived (reach is `range + edge`), no weapon can fire
/// (`min_range`), so the unit stands with the order for ever and fires nothing.
#[test]
fn force_fire_inside_the_minimum_range_stands_and_never_fires_today() {
    let unit = UnitStats {
        kind: GUNNER,
        hp: 50,
        movement_class: Some(0),
        speed_per_tick: Fx::from_ratio(1, 10),
        turn_per_tick: 16,
        size: Fx::ONE,
        footprint: None,
        weapon_range: Fx::from_int(4),
        turret_per_tick: 0,
    };
    let mut gun = stats();
    gun.min_range = Fx::from_int(2);
    let table = WeaponTable::new(
        vec![gun],
        vec![Loadout {
            unit: GUNNER,
            weapons: vec![GUN],
        }],
    )
    .unwrap();
    let mut w = World::new(WorldConfig::new(1).with_map_size(32, 32))
        .unwrap()
        .with_units(UnitTable::new(vec![unit]).unwrap())
        .unwrap()
        .with_weapons(table)
        .unwrap();
    let i = spawn(&mut w);
    let id = w.snapshot().iter().next().unwrap().id;
    let start = w.entities.pos[i];
    let point = Vec2::from_ints(6, 5);
    let tick = w.tick();
    w.schedule(
        tick,
        PlayerId(0),
        crate::Command::Order {
            ids: vec![id],
            order: Order::AttackGround(point),
            queued: false,
        },
    )
    .unwrap();
    let mut shots = 0;
    for _ in 0..200 {
        shots += w.step().shots;
    }
    assert_eq!(shots, 0, "nothing fires inside the minimum range");
    assert_eq!(w.entities.pos[i], start, "the unit does not walk out");
    assert_eq!(w.entities.order[i], Order::AttackGround(point));
    // Control: the same order at a point between the minimum range and the range fires.
    let far = Vec2::from_ints(8, 5);
    let tick = w.tick();
    w.schedule(
        tick,
        PlayerId(0),
        crate::Command::Order {
            ids: vec![id],
            order: Order::AttackGround(far),
            queued: false,
        },
    )
    .unwrap();
    let mut shots = 0;
    for _ in 0..200 {
        shots += w.step().shots;
    }
    assert!(shots > 0, "a point beyond the minimum range is fired at");
}
