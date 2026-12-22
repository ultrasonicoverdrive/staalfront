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

/// A mobile unit kind of these tests; the fields that differ between them are the arguments.
fn unit_stats(kind: Kind, size: Fx, weapon_range: Fx) -> UnitStats {
    UnitStats {
        kind,
        hp: 50,
        movement_class: Some(0),
        speed_per_tick: Fx::from_ratio(1, 10),
        turn_per_tick: 16,
        size,
        footprint: None,
        weapon_range,
        turret_per_tick: 0,
    }
}

fn world() -> World {
    let unit = unit_stats(GUNNER, Fx::ONE, Fx::from_int(4));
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
            unit_stats(GUNNER, Fx::ONE, Fx::HALF),
            unit_stats(wide, Fx::ONE, Fx::ZERO),
        ])
        .unwrap()
        .with_bodies(&[(wide, body)])
        .unwrap()
    };
    // In half cells: scan 1 + widest 1 = 2 in all; contact with a body of side 2 is 1 + 1: covered (the gunner too).
    assert_eq!(scan_shortfalls(short(), &units(Fx::ONE)), Ok(vec![]));
    // A body of side 4: contact 1 + 2 = 3 > 2, the gunner would never pick it on its own.
    assert_eq!(
        scan_shortfalls(short(), &units(Fx::from_int(2))),
        Ok(vec![(GUNNER, wide)])
    );
}

// ---- stepping back from a point inside the minimum range (WP5.7, `docs/rules/props.md`) ----------------------

const FOOT: u16 = 0;
const OTHER_GUN: u16 = 4;
const FENCE: u16 = 1;

/// The gun of these tests: minimum range 2, range 4, so a step back heads for 2 1/2 from the point.
fn mortar() -> WeaponStats {
    WeaponStats {
        min_range: Fx::from_int(2),
        ..stats()
    }
}

/// `x` and `y` in quarter cells.
fn quarters(x: i64, y: i64) -> Vec2 {
    Vec2::new(Fx::from_ratio(x, 4), Fx::from_ratio(y, 4))
}

/// A 32x32 world with one kind of unit that carries `weapons` (the first of range 4) and may not enter the
/// cells for which `water` is true, and a fence in the cells `fences`.
fn mortar_world(
    weapons: Vec<WeaponStats>,
    water: impl Fn(u32, u32) -> bool,
    fences: &[(u32, u32)],
) -> World {
    use crate::movement::{ClassCosts, Cost, MovementTable};
    use crate::props::{PropBlocks, PropKind, PropLeaves, PropPlacement, PropRules};
    use crate::terrain::{Cell, Terrain, TerrainDef, TerrainFlags, TerrainId};
    let (grass, sea) = (TerrainId(0), TerrainId(1));
    let layer: Vec<u8> = (0..32 * 32)
        .map(|c| u8::from(water(c % 32, c / 32)))
        .collect();
    let defs = [grass, sea].map(|id| TerrainDef {
        id,
        flags: TerrainFlags::OPEN,
    });
    let movement = MovementTable::new(vec![ClassCosts {
        class: FOOT,
        costs: vec![(grass, Cost::OPEN), (sea, Cost::Impassable)],
    }])
    .unwrap();
    let unit = unit_stats(GUNNER, Fx::ONE, Fx::from_int(4));
    let loadout = Loadout {
        unit: GUNNER,
        weapons: weapons.iter().map(|w| w.kind).collect(),
    };
    let w = World::with_terrain(
        WorldConfig::new(1).with_map_size(32, 32),
        Terrain::from_layer(32, 32, &layer, &defs).unwrap(),
    )
    .unwrap()
    .with_movement(movement)
    .unwrap()
    .with_units(UnitTable::new(vec![unit]).unwrap())
    .unwrap()
    .with_weapons(WeaponTable::new(weapons, vec![loadout]).unwrap())
    .unwrap();
    if fences.is_empty() {
        return w;
    }
    let kind = PropKind {
        kind: FENCE,
        hp: 1000,
        footprint: (1, 1),
        blocks: PropBlocks::All,
        damage_percent: vec![(0, 100)],
        leaves: PropLeaves::Stump,
        crushable_by: Vec::new(),
        crush_speed_permille: 1000,
        crush_damage: 0,
    };
    let placed = fences
        .iter()
        .map(|&(x, y)| PropPlacement {
            kind: FENCE,
            cell: Cell::new(x, y),
            facing: sf_math::Facing::default(),
        })
        .collect();
    w.with_props(PropRules::new(vec![kind], vec![FOOT], placed).unwrap())
        .unwrap()
}

/// The open field: one mortar, no water, no props.
fn open_field() -> World {
    mortar_world(vec![mortar()], |_, _| false, &[])
}

/// Spawns a gunner of `owner` at `pos` and returns its slot.
fn put(w: &mut World, owner: u8, pos: Vec2) -> usize {
    let spawn = crate::Command::SpawnUnit {
        kind: GUNNER,
        pos,
        owner: PlayerId(owner),
    };
    w.schedule(w.tick(), PlayerId(owner), spawn).unwrap();
    w.step();
    assert_eq!(w.entities.pos[w.slot_count() - 1], pos);
    w.slot_count() - 1
}

fn id_of(w: &World, i: usize) -> crate::EntityId {
    crate::EntityId::new(i as u32, w.entities.generation[i])
}

fn give(w: &mut World, i: usize, order: Order, queued: bool) {
    let command = crate::Command::Order {
        ids: vec![id_of(w, i)],
        order,
        queued,
    };
    let owner = w.entities.owner[i];
    w.schedule(w.tick(), owner, command).unwrap();
}

/// Steps `n` ticks and counts the shots.
fn shots_in(w: &mut World, n: u32) -> u32 {
    (0..n).map(|_| w.step().shots).sum()
}

fn distance(w: &World, i: usize, to: Vec2) -> Fx {
    (w.entities.pos[i] - to).length()
}

/// The end of a step back that worked: it fired, stands outside the minimum range and has its order still.
fn assert_stepped_back(w: &World, i: usize, point: Vec2, shots: u32) {
    let d = distance(w, i, point);
    assert!(shots > 0, "it fires (at {:?})", w.entities.pos[i]);
    assert!(
        d >= Fx::from_int(2) && d <= Fx::from_ratio(21, 8),
        "distance {d:?}"
    );
    assert_eq!(w.entities.order[i], Order::AttackGround(point));
    assert_eq!(w.gave_up_at(id_of(w, i)), None);
}

#[test]
fn force_fire_inside_the_minimum_range_steps_back_and_fires() {
    let mut w = open_field();
    let i = put(&mut w, 0, quarters(40, 42));
    let point = quarters(44, 42);
    give(&mut w, i, Order::AttackGround(point), false);
    let shots = shots_in(&mut w, 100);
    assert_stepped_back(&w, i, point, shots);
    // Straight away from the point: it was west of it and is west of it, on the same line.
    let pos = w.entities.pos[i];
    assert!(pos.x < quarters(40, 0).x, "west of where it stood: {pos:?}");
    assert!(
        (pos.y - point.y).abs() <= Fx::from_ratio(1, 4),
        "same line: {pos:?}"
    );
    // And there it stays: no drift to the spot it headed for, no walk back.
    assert!(shots_in(&mut w, 100) > 0);
    assert_eq!(w.entities.pos[i], pos);
}

#[test]
fn at_exactly_the_minimum_range_the_unit_fires_from_where_it_stands() {
    let mut w = open_field();
    let start = quarters(40, 42);
    let i = put(&mut w, 0, start);
    let point = quarters(48, 42);
    give(&mut w, i, Order::AttackGround(point), false);
    assert!(shots_in(&mut w, 60) > 0);
    assert_eq!(w.entities.pos[i], start);
}

/// The aim point is half a cell beyond the minimum range, or half of the band when the band is narrow.
#[test]
fn the_spot_is_a_margin_beyond_the_minimum_range() {
    let mut narrow = mortar();
    narrow.min_range = Fx::from_ratio(7, 2);
    for (gun, want) in [
        (mortar(), Fx::from_ratio(5, 2)),
        (narrow, Fx::from_ratio(15, 4)),
    ] {
        let mut w = mortar_world(vec![gun], |_, _| false, &[]);
        let i = put(&mut w, 0, quarters(60, 42));
        let point = quarters(64, 42);
        let m = w.motion().of_entity(w.entities.def[i], &w.units);
        let r = crate::orders::step_back_radius(&w.entities, i, point, Fx::ZERO, &m, &w.arsenal);
        assert_eq!(r, Some(want));
        // A unit that cannot move has nowhere to step back to.
        let m = crate::behavior::Motion {
            step: Fx::ZERO,
            ..m
        };
        let r = crate::orders::step_back_radius(&w.entities, i, point, Fx::ZERO, &m, &w.arsenal);
        assert_eq!(r, None);
    }
}

#[test]
fn a_second_weapon_that_reaches_means_no_step_back() {
    let other = WeaponStats {
        kind: OTHER_GUN,
        ..stats()
    };
    let mut w = mortar_world(vec![mortar(), other], |_, _| false, &[]);
    let start = quarters(40, 42);
    let i = put(&mut w, 0, start);
    give(&mut w, i, Order::AttackGround(quarters(44, 42)), false);
    assert!(shots_in(&mut w, 60) > 0, "the second weapon fires");
    assert_eq!(w.entities.pos[i], start);
}

#[test]
fn a_second_weapon_out_of_range_still_steps_back() {
    let other = WeaponStats {
        kind: OTHER_GUN,
        range: Fx::ONE,
        ..stats()
    };
    let mut w = mortar_world(vec![mortar(), other], |_, _| false, &[]);
    let i = put(&mut w, 0, quarters(40, 42));
    let point = quarters(46, 42);
    give(&mut w, i, Order::AttackGround(point), false);
    let shots = shots_in(&mut w, 100);
    assert_stepped_back(&w, i, point, shots);
}

#[test]
fn a_unit_on_the_point_steps_along_its_facing() {
    let mut w = open_field();
    let point = quarters(42, 42);
    let i = put(&mut w, 0, point);
    w.entities.facing[i] = sf_math::Facing::new(64);
    give(&mut w, i, Order::AttackGround(point), false);
    let shots = shots_in(&mut w, 100);
    assert_stepped_back(&w, i, point, shots);
    assert!(w.entities.pos[i].y > quarters(0, 48).y, "along +y");
}

/// Water from column 11 to the west: straight back and 45 degrees to either side are shut, so the unit goes
/// along the shore, first to the side of the positive turn (toward smaller y for a unit west of its point).
#[test]
fn a_blocked_ray_takes_the_next_direction() {
    let mut w = mortar_world(vec![mortar()], |x, _| x <= 11, &[]);
    let i = put(&mut w, 0, quarters(50, 42));
    let point = quarters(54, 42);
    give(&mut w, i, Order::AttackGround(point), false);
    let shots = shots_in(&mut w, 150);
    assert_stepped_back(&w, i, point, shots);
    assert!(w.entities.pos[i].y < quarters(0, 38).y);
}

/// Six shut cells (cut down from a random map) round which the first free direction changes as the unit goes.
fn obstacle_field() -> World {
    let shut = [(14, 14), (14, 16), (17, 16), (15, 17), (16, 18), (19, 18)];
    let mut gun = mortar();
    gun.min_range = Fx::from_int(3);
    mortar_world(vec![gun], |x, y| shut.contains(&(x, y)), &[])
}

/// Without keeping to the spot it chose the unit goes to and fro for ever. The way straight back opens and shuts
/// here; the cell it goes to is the same from the first tick to the last.
#[test]
fn a_unit_among_obstacles_keeps_to_the_spot_it_chose() {
    let mut w = obstacle_field();
    let i = put(&mut w, 0, quarters(66, 66));
    let point = quarters(72, 61);
    give(&mut w, i, Order::AttackGround(point), false);
    w.step();
    let want = w.entities.route[i].want;
    let mut straight = Vec::new();
    for _ in 0..150 {
        let ray = (w.entities.pos[i] - point).with_length(Fx::from_ratio(7, 2));
        straight.push(w.passable(FOOT, w.cell_at(point + ray).unwrap()));
        if w.step().shots > 0 {
            break;
        }
        assert_eq!(w.entities.route[i].want, want);
    }
    assert!(distance(&w, i, point) >= Fx::from_int(3), "it got there");
    straight.dedup();
    assert!(straight.len() >= 3, "opens and shuts: {straight:?}");
}

/// The spot is in cell (14, 15), but the line through the middle of that cell meets the same distance in the shut
/// cell next to it: the unit stays with a spot in the cell its route leads to.
#[test]
fn the_held_spot_stays_in_the_cell_the_route_leads_to() {
    let mut gun = mortar();
    gun.min_range = Fx::from_int(3);
    let mut w = mortar_world(vec![gun], |x, y| (x, y) == (15, 15), &[]);
    let i = put(&mut w, 0, quarters(54, 59));
    let point = quarters(49, 55);
    give(&mut w, i, Order::AttackGround(point), false);
    assert!(shots_in(&mut w, 100) > 0, "at {:?}", w.entities.pos[i]);
    assert!(distance(&w, i, point) >= Fx::from_int(3));
}

/// The straight spot lies across a strip of water: the unit cannot get there, and the order ends as given up.
#[test]
fn a_spot_cut_off_by_water_ends_the_order_and_the_queue_goes_on() {
    let mut gun = mortar();
    gun.min_range = Fx::from_int(3);
    let mut w = mortar_world(vec![gun], |x, _| x == 11, &[]);
    let i = put(&mut w, 0, quarters(50, 42));
    let next = quarters(58, 50);
    give(&mut w, i, Order::AttackGround(quarters(54, 42)), false);
    give(&mut w, i, Order::Move(next), true);
    assert_eq!(shots_in(&mut w, 100), 0);
    assert!(w.gave_up_at(id_of(&w, i)).is_some());
    assert_eq!(w.entities.order[i], Order::Idle);
    assert!(distance(&w, i, next) <= crate::orders::ARRIVE_TOLERANCE);
}

/// A unit that is shoved too close while it still holds the route it came by, which leads to the point: it is not
/// followed. With the point in a shut cell that route is marked unreachable, which is not the answer for the spot.
#[test]
fn a_route_to_the_point_is_not_used_for_the_step_back() {
    for shut in [false, true] {
        let mut w = mortar_world(vec![mortar()], |x, y| shut && (x, y) == (13, 10), &[]);
        let i = put(&mut w, 0, quarters(30, 42));
        let point = quarters(54, 42);
        give(&mut w, i, Order::AttackGround(point), false);
        assert!(shots_in(&mut w, 60) > 0, "in reach");
        assert_eq!(w.entities.route[i].unreachable, shut);
        w.entities.pos[i] = quarters(50, 42);
        shots_in(&mut w, 60);
        let shots = shots_in(&mut w, 40);
        assert_stepped_back(&w, i, point, shots);
    }
}

/// The same with a minimum range of one cell: the middle of the point's cell is exactly one cell short of the
/// distance the unit steps back to, and a spot in that cell is too close to fire from.
#[test]
fn at_minimum_range_one_the_cell_of_the_point_is_not_the_spot() {
    let mut gun = mortar();
    gun.min_range = Fx::ONE;
    let mut w = mortar_world(vec![gun], |_, _| false, &[]);
    let i = put(&mut w, 0, quarters(20, 42));
    let point = quarters(40, 42);
    give(&mut w, i, Order::AttackGround(point), false);
    assert!(shots_in(&mut w, 60) > 0, "in reach");
    assert_eq!(w.entities.route[i].want, 10 * 32 + 10);
    w.entities.pos[i] = quarters(38, 42);
    shots_in(&mut w, 60);
    assert!(shots_in(&mut w, 40) > 0, "at {:?}", w.entities.pos[i]);
    assert!(distance(&w, i, point) >= Fx::ONE);
}

/// An enemy stands halfway in a corridor of one cell, between the unit and its spot, and the corridor is shut behind
/// the unit: the search for a way round the enemy fails, and that does not end the order. The stuck rule does, after its new routes.
#[test]
fn bodies_in_the_way_do_not_end_the_step_back_at_once() {
    let mut gun = mortar();
    gun.min_range = Fx::from_int(3);
    let mut w = mortar_world(vec![gun], |x, y| y != 10 || x > 15, &[]);
    let i = put(&mut w, 0, quarters(60, 42));
    put(&mut w, 1, quarters(54, 42));
    let order = Order::AttackGround(quarters(64, 42));
    give(&mut w, i, order, false);
    let id = id_of(&w, i);
    let mut failed_at = None;
    while w.gave_up_at(id).is_none() && w.tick().0 < 1500 {
        assert_eq!(w.step().shots, 0);
        if failed_at.is_none() && w.path_stats().detours_failed > 0 {
            failed_at = Some(w.tick());
            assert!(!w.entities.route[i].unreachable);
        }
    }
    let failed_at = failed_at.expect("a detour failed").0;
    let ended = w.gave_up_at(id).expect("given up in the end").0;
    // More than one new route, each of them a cooldown after the last.
    let cooldown = u64::from(crate::ReplanConfig::DEFAULT.cooldown);
    assert!(ended >= failed_at + cooldown, "{failed_at} {ended}");
    assert_eq!(w.entities.order[i], Order::Idle);
}

/// An enemy stands on the spot at the end of a corridor. The stuck unit's new route goes round the bodies near it,
/// and leaves the cell it is going to open: that of the spot, not that of the point it walks away from.
#[test]
fn the_overlay_of_a_stuck_step_back_leaves_its_spot_open() {
    let mut w = mortar_world(vec![mortar()], |_, y| y != 10, &[]);
    let i = put(&mut w, 0, quarters(50, 42));
    put(&mut w, 1, quarters(45, 42));
    give(&mut w, i, Order::AttackGround(quarters(55, 42)), false);
    shots_in(&mut w, 60);
    let want = w.entities.route[i].want;
    assert_eq!(want, 10 * 32 + 11);
    // One tick before it asks for another route.
    let config = crate::CollisionConfig::DEFAULT;
    w.entities.crowd[i].attempts = config.stuck_attempts;
    w.entities.crowd[i].quiet = config.stuck_ticks - 1;
    w.entities.crowd[i].cool = 0;
    w.step();
    let overlay = &w.entities.route[i].overlay;
    assert!(!overlay.is_empty(), "it asked");
    assert!(!overlay.contains(want), "{:?}", overlay.cells());
}

/// A unit of the table that moves has a class; for one without, the map edge counts all the same.
#[test]
fn a_spot_off_the_map_is_none_for_a_unit_without_a_class() {
    let mut w = open_field();
    let i = put(&mut w, 0, quarters(3, 3));
    let m = crate::behavior::Motion {
        class: None,
        ..w.motion().of_entity(w.entities.def[i], &w.units)
    };
    let r = Fx::from_ratio(5, 2);
    let spot =
        crate::orders::step_back_spot(&w.entities, i, quarters(4, 4), r, &m, &w.ground()).unwrap();
    assert!(w.cell_at(spot).is_some(), "{spot:?}");
}

/// In the corner of the map only the spots 135 degrees off are on it.
#[test]
fn at_the_map_corner_the_step_back_stays_inside_the_map() {
    let mut w = open_field();
    let i = put(&mut w, 0, quarters(3, 3));
    let point = quarters(4, 4);
    give(&mut w, i, Order::AttackGround(point), false);
    let shots = shots_in(&mut w, 150);
    assert_stepped_back(&w, i, point, shots);
}

#[test]
fn with_no_free_spot_the_order_ends_and_is_reported() {
    let island = |x: u32, y: u32| !((10..=11).contains(&x) && (10..=11).contains(&y));
    let mut w = mortar_world(vec![mortar()], island, &[]);
    let start = quarters(42, 42);
    let i = put(&mut w, 0, start);
    let id = id_of(&w, i);
    let force = Order::AttackGround(quarters(44, 44));
    give(&mut w, i, force, false);
    let tick = w.tick();
    w.step();
    assert_eq!(w.entities.order[i], Order::Idle);
    assert_eq!(w.gave_up_at(id), Some(tick));
    assert_eq!(w.entities.pos[i], start);
    // With an order behind it: that one starts.
    let next = quarters(46, 42);
    give(&mut w, i, force, false);
    give(&mut w, i, Order::Move(next), true);
    w.step();
    assert_eq!(w.entities.order[i], Order::Move(next));
    assert!(w.gave_up_at(id).is_some());
    assert_eq!(shots_in(&mut w, 60), 0);
    assert!(distance(&w, i, next) <= crate::orders::ARRIVE_TOLERANCE);
}

/// A unit held up by friends that stand still near its destination counts a plain move as arrived; a step back
/// does not, or it would stand too close to fire. The state the crowd pass leaves is set by hand.
#[test]
fn a_crowd_near_the_spot_does_not_end_the_step_back_short() {
    let mut w = open_field();
    let i = put(&mut w, 0, quarters(50, 42));
    give(&mut w, i, Order::AttackGround(quarters(54, 42)), false);
    shots_in(&mut w, 4);
    assert!(w.entities.target[i].is_some(), "under way");
    w.entities.crowd[i].quiet = crate::CollisionConfig::DEFAULT.wait_ticks;
    w.entities.crowd[i].idle_hit = true;
    w.step();
    assert!(w.entities.target[i].is_some(), "still under way");
}

#[test]
fn force_fire_on_a_prop_inside_the_minimum_range_steps_back() {
    let mut w = mortar_world(vec![mortar()], |_, _| false, &[(12, 10)]);
    let i = put(&mut w, 0, quarters(46, 42));
    let (at, edge) = w.props.as_deref().unwrap().aim_of(0).unwrap();
    let order = Order::AttackProp { index: 0, at, edge };
    give(&mut w, i, order, false);
    assert!(shots_in(&mut w, 100) > 0);
    assert!(distance(&w, i, at) >= Fx::from_int(2) + edge);
    assert_eq!(w.entities.order[i], order);
}

/// Not in WP5.7: an attack order on a unit inside the minimum range stands and does not fire.
#[test]
fn an_attack_order_inside_the_minimum_range_still_stands() {
    let mut w = open_field();
    let start = quarters(40, 42);
    let i = put(&mut w, 0, start);
    let victim = put(&mut w, 1, quarters(45, 42));
    let order = Order::Attack(id_of(&w, victim));
    give(&mut w, i, order, false);
    assert_eq!(shots_in(&mut w, 100), 0);
    assert_eq!(w.entities.pos[i], start);
    assert_eq!(w.entities.order[i], order);
}

/// The straight way back, and a spot that is held because the straight way is shut: the held one comes from the route.
#[test]
fn a_step_back_repeats_and_goes_on_the_same_from_a_save() {
    type Case = (fn() -> World, Vec2, Vec2, u32, i32);
    let cases: [Case; 2] = [
        (open_field, quarters(40, 42), quarters(44, 42), 8, 2),
        (obstacle_field, quarters(66, 66), quarters(72, 61), 12, 3),
    ];
    for (fresh, from, point, ticks, min) in cases {
        let start = || {
            let mut w = fresh();
            let i = put(&mut w, 0, from);
            give(&mut w, i, Order::AttackGround(point), false);
            shots_in(&mut w, ticks);
            // Under way: it has moved and is still too close.
            assert_ne!(w.entities.pos[i], from);
            assert!(distance(&w, i, point) < Fx::from_int(min));
            w
        };
        let (mut a, mut b) = (start(), start());
        let mut c = World::restore(fresh(), &a.save().unwrap()).unwrap();
        for _ in 0..80 {
            a.step();
            b.step();
            c.step();
            assert_eq!(a.checksum(), b.checksum());
            assert_eq!(a.checksum(), c.checksum());
        }
    }
}
