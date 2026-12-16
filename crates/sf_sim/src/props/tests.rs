//! Unit tests of the props (WP11.14b): the rules' checks, the splash, the fall, the blocking, the freed cells,
//! the checksum section and the refused save. The scenarios `props_shelling` and `props_order`
//! (`tools/sf_headless/tests/props.rs`) play them through real weapons.

use super::*;
use crate::command::Command;
use crate::ids::Kind;
use crate::movement::{ClassCosts, Cost, Ground, MovementTable};
use crate::terrain::{Terrain, TerrainDef, TerrainFlags, TerrainId};
use crate::world::{World, WorldConfig};

const FOOT: u16 = 0;
const WHEELED: u16 = 1;
const TRACKED: u16 = 2;
const AIR: u16 = 5;

const SHELL: u16 = 3;
const BULLET: u16 = 0;

const PINE: u16 = 1;
const HEDGE: u16 = 3;
const ROCK: u16 = 10;
const GRASS_TUFT: u16 = 99;
const FENCE: u16 = 4;
const SANDBAG: u16 = 5;

fn kinds() -> Vec<PropKind> {
    vec![
        PropKind {
            kind: PINE,
            hp: 120,
            footprint: (1, 1),
            blocks: PropBlocks::All,
            damage_percent: vec![(BULLET, 10), (SHELL, 150)],
            leaves: PropLeaves::Stump,
            crushable_by: Vec::new(),
            crush_speed_permille: FULL_PERMILLE,
            crush_damage: 0,
        },
        PropKind {
            kind: HEDGE,
            hp: 60,
            footprint: (1, 1),
            blocks: PropBlocks::Vehicles,
            damage_percent: vec![(BULLET, 30), (SHELL, 150)],
            leaves: PropLeaves::Broken,
            crushable_by: Vec::new(),
            crush_speed_permille: FULL_PERMILLE,
            crush_damage: 0,
        },
        PropKind {
            kind: ROCK,
            hp: 0,
            footprint: (2, 2),
            blocks: PropBlocks::All,
            damage_percent: Vec::new(),
            leaves: PropLeaves::Nothing,
            crushable_by: Vec::new(),
            crush_speed_permille: FULL_PERMILLE,
            crush_damage: 0,
        },
        PropKind {
            kind: GRASS_TUFT,
            hp: 10,
            footprint: (1, 1),
            blocks: PropBlocks::None,
            damage_percent: vec![(SHELL, 100)],
            leaves: PropLeaves::Broken,
            crushable_by: Vec::new(),
            crush_speed_permille: FULL_PERMILLE,
            crush_damage: 0,
        },
        // Crushable (WP11.14c): a fence that tanks and wheels crush and a sandbag wall that tanks crush.
        PropKind {
            kind: FENCE,
            hp: 30,
            footprint: (1, 1),
            blocks: PropBlocks::Vehicles,
            damage_percent: vec![(BULLET, 40), (SHELL, 150)],
            leaves: PropLeaves::Broken,
            crushable_by: vec![WHEELED, TRACKED],
            crush_speed_permille: 900,
            crush_damage: 15,
        },
        PropKind {
            kind: SANDBAG,
            hp: 100,
            footprint: (1, 1),
            blocks: PropBlocks::Vehicles,
            damage_percent: vec![(BULLET, 10), (SHELL, 150)],
            leaves: PropLeaves::Broken,
            crushable_by: vec![TRACKED],
            crush_speed_permille: 600,
            crush_damage: 25,
        },
    ]
}

fn at(kind: u16, x: u32, y: u32) -> PropPlacement {
    PropPlacement {
        kind,
        cell: Cell::new(x, y),
        facing: Facing::default(),
    }
}

fn rules(placed: Vec<PropPlacement>) -> PropRules {
    PropRules::new(kinds(), vec![FOOT], placed).unwrap()
}

fn mid(x: u32, y: u32) -> Vec2 {
    Vec2::new(
        Fx::from_i64(i64::from(x)) + Fx::HALF,
        Fx::from_i64(i64::from(y)) + Fx::HALF,
    )
}

fn shooter(i: u32) -> EntityId {
    EntityId::new(i, 0)
}

/// A howitzer shell (90 shell damage, splash 3/2 with full strength to 1/2) at `at`.
fn shell(at: Vec2, by: u32) -> SplashPoint {
    SplashPoint {
        at,
        damage: 90,
        damage_type: SHELL,
        radius: Fx::from_ratio(3, 2),
        inner: Fx::HALF,
        shooter: shooter(by),
        player: PlayerId(0),
    }
}

// ---- pinned numbers ---------------------------------------------------------------------------------

#[test]
fn the_hashed_numbers_are_pinned() {
    assert_eq!(PropBlocks::None as u8, 0);
    assert_eq!(PropBlocks::Vehicles as u8, 1);
    assert_eq!(PropBlocks::All as u8, 2);
    assert_eq!(PropLeaves::Nothing as u8, 0);
    assert_eq!(PropLeaves::Stump as u8, 1);
    assert_eq!(PropLeaves::Broken as u8, 2);
    assert_eq!(PropLeaves::Rubble as u8, 3);
    assert_eq!(FALL_STEPS, 16);
    assert_eq!(STANDING, 255);
    assert_eq!(NO_PROP, u32::MAX);
    assert_eq!(MAX_PROPS, 20_000);
}

#[test]
fn a_facing_rounds_to_the_nearest_of_sixteen_steps() {
    let step = |raw: u8| fall_step(Facing::new(raw));
    assert_eq!(step(0), 0);
    assert_eq!(step(7), 0);
    assert_eq!(step(8), 1, "half way rounds up");
    assert_eq!(step(16), 1);
    assert_eq!(step(64), 4);
    assert_eq!(step(128), 8);
    assert_eq!(step(247), 15);
    assert_eq!(step(248), 0, "wraps to the first step");
    assert_eq!(step(255), 0);
}

#[test]
fn the_fallback_direction_is_a_fixed_hash_of_the_index() {
    let got: Vec<u8> = (0..8).map(fallback_direction).collect();
    // The literal values: a change of the hash or its salt fails here.
    assert_eq!(got, vec![10, 5, 15, 4, 5, 3, 2, 6]);
    assert!((0..1000).all(|i| fallback_direction(i) < FALL_STEPS));
}

// ---- the rules' checks ------------------------------------------------------------------------------

#[test]
fn bad_rules_are_refused() {
    let with = |f: fn(&mut Vec<PropKind>)| {
        let mut k = kinds();
        f(&mut k);
        PropRules::new(k, vec![], vec![]).unwrap_err()
    };
    assert_eq!(with(|k| k[1].kind = PINE), PropsError::DuplicateKind(PINE));
    assert_eq!(
        with(|k| k[0].footprint = (0, 1)),
        PropsError::Footprint(PINE)
    );
    assert_eq!(
        with(|k| k[0].footprint = (1, 9)),
        PropsError::Footprint(PINE)
    );
    assert_eq!(
        with(|k| k[0].damage_percent[0].1 = 1001),
        PropsError::Percent(PINE)
    );
    assert_eq!(
        with(|k| k[0].damage_percent.push((SHELL, 5))),
        PropsError::Percent(PINE)
    );
    assert_eq!(
        with(|k| k[0].leaves = PropLeaves::Nothing),
        PropsError::Durability(PINE)
    );
    assert_eq!(
        with(|k| k[2].leaves = PropLeaves::Rubble),
        PropsError::Durability(ROCK)
    );
    assert_eq!(
        with(|k| k[2].damage_percent.push((SHELL, 5))),
        PropsError::Durability(ROCK)
    );
    assert_eq!(
        PropRules::new(kinds(), vec![], vec![at(PINE, 0, 0), at(7, 1, 1)]).unwrap_err(),
        PropsError::UnknownKind(1)
    );
    assert_eq!(
        PropRules::new(kinds(), vec![], vec![at(PINE, 0, 0); MAX_PROPS + 1]).unwrap_err(),
        PropsError::TooMany
    );
    assert!(PropRules::new(kinds(), vec![], vec![at(PINE, 0, 0); MAX_PROPS]).is_ok());
}

#[test]
fn a_prop_off_the_map_or_on_another_is_refused() {
    let new = |p: Vec<PropPlacement>| Props::new(rules(p), 10, 8);
    assert_eq!(
        new(vec![at(ROCK, 9, 0)]).unwrap_err(),
        PropsError::OffMap(0)
    );
    assert_eq!(
        new(vec![at(PINE, 0, 0), at(ROCK, 0, 7)]).unwrap_err(),
        PropsError::OffMap(1)
    );
    assert!(
        new(vec![at(ROCK, 8, 6)]).is_ok(),
        "the last cells of the map"
    );
    assert_eq!(
        new(vec![at(ROCK, 2, 2), at(PINE, 3, 3)]).unwrap_err(),
        PropsError::Overlap(1)
    );
}

// ---- splash -----------------------------------------------------------------------------------------

#[test]
fn a_shell_on_a_pine_takes_its_percentage_with_the_falloff() {
    let mut p = Props::new(rules(vec![at(PINE, 10, 10)]), 32, 32).unwrap();
    // Inside the footprint: full strength, 150 percent of 90 is 135
    p.splash(Tick(3), &[shell(mid(10, 10), 1)]);
    assert_eq!(p.hp[0], 0, "135 is more than its 120");
    assert_eq!(p.report().hurt, vec![(0, 135)]);
    assert_eq!(p.report().tick, Tick(3));

    // One cell east of the footprint's edge: falloff (3/2 - 1) / (3/2 - 1/2) = 1/2: 135/2 rounds to 68
    let mut p = Props::new(rules(vec![at(PINE, 10, 10)]), 32, 32).unwrap();
    p.splash(
        Tick(0),
        &[shell(
            Vec2::from_ints(12, 10) + Vec2::new(Fx::ZERO, Fx::HALF),
            1,
        )],
    );
    assert_eq!(p.report().hurt, vec![(0, 68)]);
    assert_eq!(p.hp[0], 52);
    // Exactly at the radius: nothing.
    let mut p = Props::new(rules(vec![at(PINE, 10, 10)]), 32, 32).unwrap();
    p.splash(
        Tick(0),
        &[shell(
            Vec2::new(Fx::from_ratio(25, 2), Fx::from_ratio(21, 2)),
            1,
        )],
    );
    assert!(p.report().hurt.is_empty());
    assert_eq!(p.hp[0], 120);
}

#[test]
fn the_damage_type_picks_the_percentage_and_an_unlisted_type_does_nothing() {
    let mut p = Props::new(rules(vec![at(PINE, 4, 4)]), 16, 16).unwrap();
    let mut s = shell(mid(4, 4), 1);
    s.damage_type = BULLET;
    p.splash(Tick(0), &[s]);
    assert_eq!(p.report().hurt, vec![(0, 9)], "10 percent of 90");
    s.damage_type = 6;
    p.splash(Tick(1), &[s]);
    assert!(p.report().hurt.is_empty());
}

#[test]
fn an_indestructible_prop_is_never_hurt_and_never_falls() {
    let mut p = Props::new(rules(vec![at(ROCK, 4, 4)]), 16, 16).unwrap();
    for t in 0..5 {
        p.splash(Tick(t), &[shell(mid(4, 4), 1), shell(mid(5, 5), 2)]);
        assert!(p.report().hurt.is_empty());
        assert!(p.reap(Tick(t), |_| None).is_empty());
    }
    assert_eq!(p.view(0).fell, None);
    assert!(p.touched.is_empty());
}

#[test]
fn every_splash_of_a_tick_is_summed_and_taken_off_once() {
    let mut p = Props::new(rules(vec![at(PINE, 4, 4), at(HEDGE, 6, 4)]), 16, 16).unwrap();
    // Two shells in the middle of the pine; the hedge is a cell off the pine's east edge, 3/2 from the
    // pine's middle.
    p.splash(Tick(0), &[shell(mid(4, 4), 1), shell(mid(4, 4), 2)]);
    assert_eq!(p.report().hurt, vec![(0, 270)]);
    assert_eq!(p.hp[0], 0);
    assert_eq!(p.hp[1], 60, "the hedge's edge is exactly at the radius");
}

// ---- the fall ---------------------------------------------------------------------------------------

fn fall(placed: PropPlacement, shots: &[(u32, Vec2, u32)], places: &[(u32, Vec2)]) -> PropFall {
    let mut p = Props::new(rules(vec![placed]), 32, 32).unwrap();
    let splashes: Vec<SplashPoint> = shots
        .iter()
        .map(|&(by, at, damage)| SplashPoint {
            damage,
            ..shell(at, by)
        })
        .collect();
    p.splash(Tick(9), &splashes);
    let falls = p.reap(Tick(9), |id| {
        places
            .iter()
            .find(|(s, _)| *s == id.index())
            .map(|&(_, at)| at)
    });
    assert_eq!(falls.len(), 1, "{falls:?}");
    assert_eq!(p.view(0).fell, Some(falls[0].direction));
    assert_eq!(p.view(0).fell_at, Some(Tick(9)));
    assert_eq!(p.report().fell, falls);
    falls[0]
}

#[test]
fn a_prop_falls_away_from_its_killer_in_sixteen_steps() {
    let pine = at(PINE, 10, 10);
    let hit = mid(10, 10);
    // Killer to the west: it falls toward +x (step 0)
    let f = fall(pine, &[(1, hit, 90)], &[(1, mid(4, 10))]);
    assert_eq!((f.direction, f.killer), (0, Some(shooter(1))));
    // Killer to the north (smaller y): it falls toward +y, a quarter turn (step 4)
    assert_eq!(fall(pine, &[(1, hit, 90)], &[(1, mid(10, 3))]).direction, 4);
    // Killer to the east: step 8; to the south-west: toward the north-east, an eighth turn back (step 14)
    assert_eq!(
        fall(pine, &[(1, hit, 90)], &[(1, mid(16, 10))]).direction,
        8
    );
    assert_eq!(
        fall(pine, &[(1, hit, 90)], &[(1, mid(5, 15))]).direction,
        14
    );
    assert_eq!(f.leaves, PropLeaves::Stump);
}

#[test]
fn the_killer_is_chosen_as_kill_credit_chooses_it() {
    let pine = at(PINE, 10, 10);
    let hit = mid(10, 10);
    // Most damage wins, wherever it stands.
    let f = fall(
        pine,
        &[(1, hit, 40), (2, hit, 50)],
        &[(1, mid(10, 3)), (2, mid(4, 10))],
    );
    assert_eq!((f.killer, f.direction), (Some(shooter(2)), 0));
    // A tie: the one farther north wins, as in kill credit.
    let f = fall(
        pine,
        &[(1, hit, 50), (2, hit, 50)],
        &[(1, mid(4, 10)), (2, mid(10, 3))],
    );
    assert_eq!((f.killer, f.direction), (Some(shooter(2)), 4));
    // The same rows: the one farther west wins.
    let f = fall(
        pine,
        &[(1, hit, 50), (2, hit, 50)],
        &[(1, mid(16, 10)), (2, mid(4, 10))],
    );
    assert_eq!((f.killer, f.direction), (Some(shooter(2)), 0));
    // The shooter with the most damage is gone: no killer to fall away from, the hash decides.
    let f = fall(pine, &[(1, hit, 60), (2, hit, 40)], &[(2, mid(4, 10))]);
    assert_eq!(f.killer, None, "the top shooter is gone");
    assert_eq!(f.direction, fallback_direction(0));
}

#[test]
fn a_killer_on_the_middle_or_no_killer_falls_by_the_hash() {
    let pine = at(PINE, 10, 10);
    let hit = mid(10, 10);
    let f = fall(pine, &[(1, hit, 90)], &[(1, hit)]);
    assert_eq!(f.direction, fallback_direction(0));
    assert_eq!(f.killer, Some(shooter(1)));
    let f = fall(pine, &[(1, hit, 90)], &[]);
    assert_eq!((f.direction, f.killer), (fallback_direction(0), None));
}

#[test]
fn a_fallen_prop_is_not_hurt_again() {
    let mut p = Props::new(rules(vec![at(PINE, 4, 4)]), 16, 16).unwrap();
    p.splash(Tick(0), &[shell(mid(4, 4), 1)]);
    assert_eq!(p.reap(Tick(0), |_| None).len(), 1);
    p.splash(Tick(1), &[shell(mid(4, 4), 1)]);
    assert!(p.report().hurt.is_empty());
    assert!(p.reap(Tick(1), |_| None).is_empty());
    assert_eq!(p.view(0).fell_at, Some(Tick(0)));
    assert_eq!(p.blocks_of(0), PropBlocks::None);
}

// ---- in a world -------------------------------------------------------------------------------------

const GRASS: TerrainId = TerrainId(0);
const WATER: TerrainId = TerrainId(2);

fn movement() -> MovementTable {
    let class = |class: u16, water: Cost| ClassCosts {
        class,
        costs: vec![(GRASS, Cost::Speed(1000)), (WATER, water)],
    };
    MovementTable::new(vec![
        class(FOOT, Cost::Impassable),
        class(WHEELED, Cost::Impassable),
        class(TRACKED, Cost::Impassable),
        class(AIR, Cost::Speed(1000)),
    ])
    .unwrap()
}

fn terrain() -> Terrain {
    let defs = [
        TerrainDef {
            id: GRASS,
            flags: TerrainFlags::OPEN,
        },
        TerrainDef {
            id: WATER,
            flags: TerrainFlags {
                buildable: false,
                harvestable: false,
                ground: false,
            },
        },
    ];
    Terrain::from_layer(32, 32, &[0; 32 * 32], &defs).unwrap()
}

fn bare() -> World {
    World::with_terrain(WorldConfig::new(7).with_map_size(32, 32), terrain())
        .unwrap()
        .with_movement(movement())
        .unwrap()
}

/// A hedge row across row 5 from x 0 to 30 (x 31 is open), a pine at (5, 10), a rock at (10, 10), a
/// tuft of grass at (20, 10).
fn placed() -> Vec<PropPlacement> {
    let mut v: Vec<PropPlacement> = (0..31).map(|x| at(HEDGE, x, 5)).collect();
    v.push(at(PINE, 5, 10));
    v.push(at(ROCK, 10, 10));
    v.push(at(GRASS_TUFT, 20, 10));
    v
}

fn world() -> World {
    bare().with_props(rules(placed())).unwrap()
}

fn ground_cost(w: &World, class: u16, x: u32, y: u32) -> Cost {
    Ground {
        terrain: &w.terrain,
        movement: &w.movement,
        occupancy: Some(&w.occupancy),
    }
    .cost(class, Cell::new(x, y))
}

#[test]
fn blocking_follows_the_kind_and_the_class() {
    let w = world();
    assert_eq!(w.prop_count(), placed().len());
    let blocked = |class, x, y| w.prop_blocks(class, Cell::new(x, y));
    // A pine (All): every ground class; aircraft fly over.
    assert!(blocked(FOOT, 5, 10) && blocked(TRACKED, 5, 10) && !blocked(AIR, 5, 10));
    // A hedge (Vehicles): infantry walk through, tracks do not.
    assert!(!blocked(FOOT, 3, 5) && blocked(TRACKED, 3, 5));
    // A rock blocks every cell of its 2x2 footprint, and nothing next to it.
    for (x, y) in [(10, 10), (11, 10), (10, 11), (11, 11)] {
        assert!(blocked(FOOT, x, y), "({x}, {y})");
    }
    assert!(!blocked(TRACKED, 12, 10) && !blocked(TRACKED, 10, 12));
    // A tuft of grass (None) blocks nothing.
    assert!(!blocked(TRACKED, 20, 10));
    // The movement reads it through `Ground::cost`.
    assert_eq!(ground_cost(&w, TRACKED, 3, 5), Cost::Impassable);
    assert_eq!(ground_cost(&w, FOOT, 3, 5), Cost::Speed(1000));
    assert_eq!(ground_cost(&w, FOOT, 5, 10), Cost::Impassable);
    assert_eq!(ground_cost(&w, AIR, 5, 10), Cost::Speed(1000));
    // Without props nothing blocks.
    let b = bare();
    assert!(!b.prop_blocks(TRACKED, Cell::new(3, 5)));
    assert_eq!(ground_cost(&b, TRACKED, 3, 5), Cost::Speed(1000));
}

#[test]
fn routes_go_round_what_blocks_their_class() {
    let w = world();
    let (from, to) = (mid(2, 2), mid(2, 8));
    let walk = w.plan_route(FOOT, from, to).unwrap();
    assert!(!walk.unreachable);
    assert!(
        walk.waypoints.iter().all(|p| p.x < Fx::from_int(4)),
        "infantry walk straight through the hedge row: {:?}",
        walk.waypoints
    );
    let drive = w.plan_route(TRACKED, from, to).unwrap();
    assert!(!drive.unreachable);
    assert!(
        drive.waypoints.iter().any(|p| p.x >= Fx::from_int(30)),
        "a tank goes round by the gap at x 31: {:?}",
        drive.waypoints
    );
    // Without the props the tank drives straight.
    let straight = bare().plan_route(TRACKED, from, to).unwrap();
    assert!(straight.waypoints.iter().all(|p| p.x < Fx::from_int(4)));
}

#[test]
fn nothing_is_built_on_a_blocking_prop() {
    let place = |w: &mut World, x, y| {
        w.schedule(
            w.tick(),
            PlayerId(0),
            Command::Place {
                kind: Kind(1),
                cell: Cell::new(x, y),
                owner: PlayerId(0),
            },
        )
        .unwrap();
        w.step();
        w.is_occupied(Cell::new(x, y))
    };
    let mut w = world();
    assert!(!place(&mut w, 5, 10), "a pine");
    assert!(!place(&mut w, 3, 5), "a hedge (it blocks vehicles)");
    assert!(!place(&mut w, 11, 11), "the far cell of a rock");
    assert!(place(&mut w, 20, 10), "a tuft of grass blocks nothing");
    assert!(place(&mut w, 6, 10), "next to the pine");
    let mut b = bare();
    assert!(place(&mut b, 5, 10), "the same cell without props");
}

#[test]
fn a_fallen_prop_frees_its_cells_and_moves_the_epoch() {
    let mut w = world();
    let before = w.path_stats().sectors_rebuilt;
    let pine = (placed().len() - 3) as u32;
    let props = w.props.as_deref_mut().unwrap();
    props.splash(Tick(0), &[shell(mid(5, 10), 1), shell(mid(3, 5), 1)]);
    w.reap_props(Tick(0));
    let report = w.prop_report().unwrap();
    let fell: Vec<u32> = report.fell.iter().map(|f| f.index).collect();
    assert!(fell.contains(&pine), "{fell:?}");
    assert!(fell.contains(&3), "the hedge at (3, 5): {fell:?}");
    assert!(!w.prop_blocks(FOOT, Cell::new(5, 10)));
    assert!(!w.prop_blocks(TRACKED, Cell::new(3, 5)));
    assert_eq!(ground_cost(&w, TRACKED, 5, 10), Cost::Speed(1000));
    assert!(
        w.path_stats().sectors_rebuilt > before,
        "the planner refreshed the cells"
    );
    assert_eq!(w.prop(pine).unwrap().leaves, PropLeaves::Stump);
    assert!(w.prop(placed().len() as u32).is_none());
    // A structure can stand on what the pine left.
    w.schedule(
        w.tick(),
        PlayerId(0),
        Command::Place {
            kind: Kind(1),
            cell: Cell::new(5, 10),
            owner: PlayerId(0),
        },
    )
    .unwrap();
    w.step();
    assert!(w.is_occupied(Cell::new(5, 10)));
}

#[test]
fn props_are_given_once_before_the_start() {
    let w = world();
    assert_eq!(
        w.with_props(rules(vec![])).unwrap_err(),
        crate::world::ConfigError::Props(PropsError::AfterStart)
    );
    let mut w = bare();
    w.step();
    assert_eq!(
        w.with_props(rules(vec![])).unwrap_err(),
        crate::world::ConfigError::Props(PropsError::AfterStart)
    );
    assert_eq!(
        bare().with_props(rules(vec![at(ROCK, 31, 0)])).unwrap_err(),
        crate::world::ConfigError::Props(PropsError::OffMap(0))
    );
}

#[test]
fn the_checksum_has_a_section_only_with_props_and_it_follows_the_damage() {
    let mut a = bare();
    let mut b = bare();
    assert_eq!(a.checksum(), b.checksum());
    let mut c = world();
    assert_ne!(a.checksum(), c.checksum(), "section p");
    let mut d = world();
    assert_eq!(c.checksum(), d.checksum());
    for w in [&mut a, &mut b, &mut c, &mut d] {
        w.step();
    }
    assert_eq!(c.checksum(), d.checksum());
    // Damage moves it; the same damage gives the same value.
    d.props
        .as_deref_mut()
        .unwrap()
        .splash(Tick(1), &[shell(mid(20, 10), 1)]);
    assert_ne!(c.checksum(), d.checksum());
    c.props
        .as_deref_mut()
        .unwrap()
        .splash(Tick(1), &[shell(mid(20, 10), 1)]);
    assert_eq!(c.checksum(), d.checksum());
    // A different placement order is a different digest.
    let mut reversed = placed();
    reversed.reverse();
    let e = bare().with_props(rules(reversed)).unwrap();
    assert_ne!(e.checksum(), world().checksum());
}

#[test]
fn a_world_without_props_still_saves_with_an_empty_section() {
    let bytes = bare().save().unwrap();
    assert_eq!(&bytes[bytes.len() - 5..], &[b'p', 0, 0, 0, 0]);
    assert!(World::restore(bare(), &bytes).is_ok());
}

// ---- crushing (WP11.14c) ----------------------------------------------------------------------------

fn crusher(by: u32, class: u16, x: u32, y: u32, facing: u8) -> Crusher {
    Crusher {
        shooter: shooter(by),
        player: PlayerId(0),
        class,
        cell: Cell::new(x, y),
        facing: Facing::new(facing),
    }
}

#[test]
fn the_crush_numbers_are_pinned() {
    assert_eq!(FULL_PERMILLE, 1000);
    // The shipped digest of rules nothing crushes is the one of WP11.14b: the crush section is absent.
    let plain: Vec<PropKind> = kinds()
        .into_iter()
        .filter(|k| k.crushable_by.is_empty())
        .collect();
    assert_eq!(
        PropRules::new(plain, vec![FOOT], placed())
            .unwrap()
            .digest(),
        0x11ea_9bcd_e2b9_1ab3_u64,
    );
}

#[test]
fn bad_crush_rules_are_refused() {
    let with = |f: fn(&mut Vec<PropKind>)| {
        let mut k = kinds();
        f(&mut k);
        PropRules::new(k, vec![], vec![]).unwrap_err()
    };
    let (fence, pine, rock, tuft) = (4, 0, 2, 3);
    assert_eq!(
        with(|k| k[4].crushable_by = vec![TRACKED, TRACKED]),
        PropsError::Crush(FENCE)
    );
    assert_eq!(
        with(|k| k[4].crush_speed_permille = 0),
        PropsError::Crush(FENCE)
    );
    assert_eq!(
        with(|k| k[4].crush_speed_permille = 1001),
        PropsError::Crush(FENCE)
    );
    assert_eq!(
        with(|k| k[4].crush_damage = 0),
        PropsError::Crush(FENCE),
        "crushable and no damage"
    );
    assert_eq!(
        with(|k| k[0].crush_damage = 5),
        PropsError::Crush(PINE),
        "damage without a class"
    );
    assert_eq!(
        with(|k| k[0].crush_speed_permille = 500),
        PropsError::Crush(PINE),
        "speed without a class"
    );
    assert_eq!(
        with(|k| {
            k[2].crushable_by = vec![TRACKED];
            k[2].crush_damage = 5;
        }),
        PropsError::Crush(ROCK),
        "an indestructible prop is not crushed"
    );
    assert_eq!(
        with(|k| {
            k[3].crushable_by = vec![TRACKED];
            k[3].crush_damage = 5;
        }),
        PropsError::Crush(GRASS_TUFT),
        "a prop that blocks nothing is not crushed"
    );
    let _ = (fence, pine, rock, tuft);
}

/// A sandbag row across row 5 (x 0..30), a fence at (3, 8), a pine at (5, 10).
fn crush_placed() -> Vec<PropPlacement> {
    let mut v: Vec<PropPlacement> = (0..31).map(|x| at(SANDBAG, x, 5)).collect();
    v.push(at(FENCE, 3, 8));
    v.push(at(PINE, 5, 10));
    v
}

fn crush_world() -> World {
    bare().with_props(rules(crush_placed())).unwrap()
}

#[test]
fn a_crushable_prop_is_passable_to_its_classes_at_their_speed() {
    let w = crush_world();
    let blocked = |class, x, y| w.prop_blocks(class, Cell::new(x, y));
    // The sandbag wall: tracks drive over it, wheels and infantry-less classes by the table do not.
    assert!(!blocked(TRACKED, 3, 5));
    assert!(blocked(WHEELED, 3, 5));
    assert_eq!(ground_cost(&w, TRACKED, 3, 5), Cost::Speed(600));
    assert_eq!(ground_cost(&w, WHEELED, 3, 5), Cost::Impassable);
    assert_eq!(
        ground_cost(&w, FOOT, 3, 5),
        Cost::Speed(1000),
        "infantry walk through"
    );
    // The fence: both vehicle classes, at 900 thousandths.
    assert_eq!(ground_cost(&w, TRACKED, 3, 8), Cost::Speed(900));
    assert_eq!(ground_cost(&w, WHEELED, 3, 8), Cost::Speed(900));
    // A pine is crushed by nobody.
    assert_eq!(ground_cost(&w, TRACKED, 5, 10), Cost::Impassable);
    // A unit may still not be made on a prop its class crushes.
    assert!(w.prop_keeps_out(TRACKED, Cell::new(3, 5)));
    assert!(!w.prop_keeps_out(FOOT, Cell::new(3, 5)));
    // The speed of a crusher standing on it, as the movement asks for it.
    let ground = Ground {
        terrain: &w.terrain,
        movement: &w.movement,
        occupancy: Some(&w.occupancy),
    };
    assert_eq!(ground.permille_at(TRACKED, mid(3, 5)), 600);
    assert_eq!(ground.permille_at(TRACKED, mid(3, 6)), 1000);
}

#[test]
fn routes_of_a_crushing_class_go_straight_and_the_others_round() {
    let w = crush_world();
    let (from, to) = (mid(2, 2), mid(2, 8));
    let drive = w.plan_route(TRACKED, from, to).unwrap();
    assert!(!drive.unreachable);
    assert!(
        drive.waypoints.iter().all(|p| p.x < Fx::from_int(5)),
        "a tank drives over the sandbags: {:?}",
        drive.waypoints
    );
    let wheels = w.plan_route(WHEELED, from, to).unwrap();
    assert!(
        wheels.waypoints.iter().any(|p| p.x >= Fx::from_int(30)),
        "a wheeled vehicle goes round by the gap: {:?}",
        wheels.waypoints
    );
}

/// Props with the sandbag at (4, 4), the fence at (6, 4) and a pine at (8, 4).
fn crush_props() -> Props {
    Props::new(
        rules(vec![at(SANDBAG, 4, 4), at(FENCE, 6, 4), at(PINE, 8, 4)]),
        16,
        16,
    )
    .unwrap()
}

#[test]
fn a_crusher_takes_the_kinds_damage_off_every_tick_and_the_prop_falls_the_way_it_faces() {
    let mut p = crush_props();
    // A tank facing south-east-ish (raw 40 is step 3) on the fence (hp 30, 15 a tick): two ticks.
    let tank = crusher(7, TRACKED, 6, 4, 40);
    p.settle(Tick(1), &[], &[tank]);
    assert_eq!(p.hp[1], 15);
    assert_eq!(p.report().hurt, vec![(1, 15)]);
    assert!(p.reap(Tick(1), |_| None).is_empty());
    p.settle(Tick(2), &[], &[tank]);
    assert_eq!(p.hp[1], 0);
    let falls = p.reap(Tick(2), |id| (id == shooter(7)).then(|| mid(6, 4)));
    assert_eq!(falls.len(), 1);
    assert_eq!(
        (falls[0].index, falls[0].direction, falls[0].killer),
        (1, 3, Some(shooter(7)))
    );
    assert_eq!(p.view(1).fell, Some(3));
    assert_eq!(p.view(1).fell_at, Some(Tick(2)));
    // A fallen prop is not crushed again.
    p.settle(Tick(3), &[], &[tank]);
    assert_eq!(p.hp[1], 0);
    assert!(p.report().hurt.is_empty());
    // The state is in the checksum section.
    assert_eq!(p.touched, vec![1]);
}

#[test]
fn only_the_listed_classes_crush_and_only_what_they_stand_on() {
    let mut p = crush_props();
    p.settle(
        Tick(1),
        &[],
        &[
            crusher(1, FOOT, 6, 4, 0),    // infantry: not in the list
            crusher(2, WHEELED, 4, 4, 0), // wheels on the sandbag: not in its list
            crusher(3, TRACKED, 8, 4, 0), // tracks on a pine: not crushable
            crusher(4, TRACKED, 5, 4, 0), // tracks on bare ground
        ],
    );
    assert!(p.report().hurt.is_empty());
    assert!(p.hp[0] == 100 && p.hp[1] == 30 && p.hp[2] == 120);
    // Wheels on the fence, tracks on the sandbag: both hurt, by their kinds' damage.
    p.settle(
        Tick(2),
        &[],
        &[crusher(2, WHEELED, 6, 4, 0), crusher(3, TRACKED, 4, 4, 0)],
    );
    assert_eq!(p.report().hurt, vec![(0, 25), (1, 15)]);
}

#[test]
fn crushing_and_splash_add_up_and_the_crusher_that_stands_on_it_gets_the_credit() {
    // A shell (150 percent of 90 = 135 on the sandbag) is more than the 100 it has: the shooter 1 stands to
    // the west, the tank 2 on it faces east. Both did damage; the shell did the most.
    let mut p = crush_props();
    p.settle(
        Tick(1),
        &[shell(mid(4, 4), 1)],
        &[crusher(2, TRACKED, 4, 4, 128)],
    );
    assert_eq!(p.hp[0], 0);
    let falls = p.reap(Tick(1), |id| match id.index() {
        1 => Some(mid(0, 4)),
        2 => Some(mid(4, 4)),
        _ => None,
    });
    assert_eq!(falls[0].killer, Some(shooter(1)));
    assert_eq!(
        falls[0].direction, 0,
        "away from the gun, not the tank's facing"
    );
}

#[test]
fn the_order_of_the_crushers_changes_nothing() {
    let all = [
        crusher(3, TRACKED, 4, 4, 0),
        crusher(5, TRACKED, 4, 4, 64),
        crusher(4, TRACKED, 4, 4, 128),
        crusher(9, WHEELED, 6, 4, 192),
        crusher(2, TRACKED, 6, 4, 32),
    ];
    let run = |order: &[usize]| {
        let mut p = crush_props();
        let list: Vec<Crusher> = order.iter().map(|&i| all[i]).collect();
        for t in 1..=3 {
            p.settle(Tick(t), &[], &list);
            p.reap(Tick(t), |id| Some(mid(id.index(), 4)));
        }
        let mut h = Fnv1a64::new();
        p.write_hash(&mut h);
        (h.finish(), p.view(0), p.view(1))
    };
    let base = run(&[0, 1, 2, 3, 4]);
    for order in [[4, 3, 2, 1, 0], [2, 0, 4, 1, 3], [1, 3, 0, 4, 2]] {
        assert_eq!(run(&order), base, "{order:?}");
    }
    // Three tanks took 75 off the sandbag in the first tick and it fell in the second (hp 100 -> 25 -> 0).
    assert_eq!(base.1.fell_at, Some(Tick(2)));
    assert!(base.1.fell.is_some());
}

#[test]
fn a_crushed_prop_frees_its_cell_for_everyone_and_the_speed_goes_back() {
    let mut w = crush_world();
    let before = w.path_stats().sectors_rebuilt;
    for t in 1..=4 {
        let props = w.props.as_deref_mut().unwrap();
        props.settle(Tick(t), &[], &[crusher(1, TRACKED, 3, 5, 64)]);
        w.reap_props(Tick(t));
    }
    let view = w.prop(3).unwrap();
    assert_eq!(view.fell, Some(4), "facing 64 is step 4");
    assert_eq!(view.fell_at, Some(Tick(4)));
    // Sandbag: 100 hp, 25 a tick: four ticks.
    assert!(
        !w.prop_blocks(WHEELED, Cell::new(3, 5)),
        "freed for wheels too"
    );
    assert_eq!(ground_cost(&w, TRACKED, 3, 5), Cost::Speed(1000));
    assert_eq!(ground_cost(&w, WHEELED, 3, 5), Cost::Speed(1000));
    assert!(w.path_stats().sectors_rebuilt > before, "the epoch moved");
    // The next cell of the row still blocks wheels and slows tracks.
    assert!(w.prop_blocks(WHEELED, Cell::new(4, 5)));
    assert_eq!(ground_cost(&w, TRACKED, 4, 5), Cost::Speed(600));
}

#[test]
fn the_crush_rules_are_in_the_digest_and_the_checksum() {
    let base = rules(crush_placed()).digest();
    let with = |f: fn(&mut PropKind)| {
        let mut k = kinds();
        f(k.iter_mut().find(|k| k.kind == SANDBAG).unwrap());
        PropRules::new(k, vec![FOOT], crush_placed())
            .unwrap()
            .digest()
    };
    assert_ne!(base, with(|k| k.crush_speed_permille = 500));
    assert_ne!(base, with(|k| k.crush_damage = 26));
    assert_ne!(base, with(|k| k.crushable_by = vec![TRACKED, WHEELED]));
    assert_eq!(base, with(|k| k.crush_damage = 25));
}

// ---- save and restore (WP11.14d) --------------------------------------------------------------------

/// Sandbags (0..8 at row 5), a fence, a pine, a rock and a tuft of grass: indices 0 to 7, then 8, 9, 10 and 11
fn save_placed() -> Vec<PropPlacement> {
    let mut v: Vec<PropPlacement> = (0..8).map(|x| at(SANDBAG, x, 5)).collect();
    v.push(at(FENCE, 3, 8));
    v.push(at(PINE, 5, 10));
    v.push(at(ROCK, 10, 10));
    v.push(at(GRASS_TUFT, 20, 10));
    v
}

fn save_world() -> World {
    bare().with_props(rules(save_placed())).unwrap()
}

/// Steps `w` `ticks` ticks and plays the same damage on its props after each, by the absolute tick: a tank
/// on sandbag 3 in ticks 0..4 (it falls in tick 3, facing step 4), another on sandbag 4 in ticks 4 and 5
/// (half its hit points), a shell on the pine in tick 2 (it falls), a shell on the tuft in tick 7 (it falls).
fn play(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
        let last = Tick(w.tick().0 - 1);
        let crushers = match last.0 {
            0..4 => vec![crusher(1, TRACKED, 3, 5, 64)],
            4..6 => vec![crusher(1, TRACKED, 4, 5, 128)],
            _ => vec![],
        };
        let splashes = match last.0 {
            2 => vec![shell(mid(5, 10), 2)],
            7 => vec![shell(mid(20, 10), 2)],
            _ => vec![],
        };
        w.props
            .as_deref_mut()
            .unwrap()
            .settle(last, &splashes, &crushers);
        w.reap_props(last);
    }
}

/// Everything about the props that a save must give back: the views, the cost of every class on every cell,
/// the blocking, and the checksum.
fn picture(w: &World) -> (Vec<PropView>, Vec<Cost>, Vec<bool>, u64) {
    let views = (0..w.prop_count() as u32)
        .map(|i| w.prop(i).unwrap())
        .collect();
    let mut costs = Vec::new();
    let mut blocks = Vec::new();
    for class in [FOOT, WHEELED, TRACKED, AIR] {
        for y in 0..32 {
            for x in 0..32 {
                costs.push(ground_cost(w, class, x, y));
                blocks.push(w.prop_blocks(class, Cell::new(x, y)));
            }
        }
    }
    (views, costs, blocks, w.checksum())
}

#[test]
fn the_play_does_what_the_tests_below_rely_on() {
    let mut w = save_world();
    play(&mut w, 9);
    let fell = |i| w.prop(i).unwrap();
    assert_eq!((fell(3).fell, fell(3).fell_at), (Some(4), Some(Tick(3))));
    assert_eq!(fell(9).fell_at, Some(Tick(2)), "the pine");
    assert_eq!(fell(11).fell_at, Some(Tick(7)), "the tuft");
    assert_eq!((fell(4).hp, fell(4).fell), (50, None), "hurt, standing");
    assert_eq!((fell(0).hp, fell(8).hp, fell(10).hp), (100, 30, 0));
    assert!(!w.prop_blocks(WHEELED, Cell::new(3, 5)), "freed");
    assert!(w.prop_blocks(WHEELED, Cell::new(4, 5)));
}

#[test]
fn a_saved_world_comes_back_exactly_and_goes_on_the_same() {
    for ticks in [0, 1, 3, 4, 6, 8, 9, 12] {
        let mut w = save_world();
        play(&mut w, ticks);
        let bytes = w.save().unwrap();
        let mut back = World::restore(save_world(), &bytes).unwrap();
        assert_eq!(back.save().unwrap(), bytes, "resave after {ticks} ticks");
        assert_eq!(picture(&back), picture(&w), "after {ticks} ticks");
        assert_eq!(back.save_contents(), {
            let mut c = w.save_contents();
            c.reports = back.save_contents().reports;
            c
        });
        // They go on alike: the same damage on both, the same checksum at every tick.
        for _ in 0..6 {
            play(&mut w, 1);
            play(&mut back, 1);
            assert_eq!(back.checksum(), w.checksum(), "{ticks} ticks, then on");
        }
        assert_eq!(picture(&back), picture(&w));
    }
}

#[test]
fn the_save_says_how_many_props_were_hurt_and_fell() {
    let mut w = save_world();
    assert_eq!(
        (w.save_contents().props_hurt, w.save_contents().props_fell),
        (0, 0)
    );
    play(&mut w, 9);
    // Hurt: sandbags 3 and 4, the pine, the tuft. Fallen: sandbag 3, the pine, the tuft.
    let c = w.save_contents();
    assert_eq!((c.props_hurt, c.props_fell), (4, 3));
    let back = World::restore(save_world(), &w.save().unwrap()).unwrap();
    let c = back.save_contents();
    assert_eq!((c.props_hurt, c.props_fell), (4, 3));
    assert_eq!(bare().save_contents().props_hurt, 0);
}

/// The save of `play(9)` with the body of its last section (`p`) changed by `f`.
fn with_props_body(f: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let mut w = save_world();
    play(&mut w, 9);
    edit_body(&w.save().unwrap(), f)
}

fn edit_body(bytes: &[u8], f: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let secs = crate::save::tests::sections(bytes);
    let &(tag, at, len) = secs.last().unwrap();
    assert_eq!((tag, at + len), (b'p', bytes.len()));
    let mut body = bytes[at..at + len].to_vec();
    f(&mut body);
    let mut out = bytes[..at - 5].to_vec();
    out.push(b'p');
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// The record of prop `i` in the body: hit points `0..4`, fall direction `4`, fall tick `5..13`, after the
/// count.
fn record(i: usize) -> usize {
    4 + 13 * i
}

#[test]
fn the_props_section_is_a_count_and_thirteen_bytes_a_prop() {
    let mut w = save_world();
    play(&mut w, 9);
    let bytes = w.save().unwrap();
    let &(tag, at, len) = crate::save::tests::sections(&bytes).last().unwrap();
    assert_eq!((tag, len), (b'p', 4 + 13 * 12));
    let body = &bytes[at..at + len];
    assert_eq!(&body[..4], &12u32.to_le_bytes());
    // Sandbag 3: no hit points, fell in step 4 in tick 3; sandbag 4: 50 hit points, standing.
    let r = &body[record(3)..record(4)];
    assert_eq!(
        (&r[..4], r[4], &r[5..]),
        (&0u32.to_le_bytes()[..], 4, &3u64.to_le_bytes()[..])
    );
    let r = &body[record(4)..record(5)];
    assert_eq!(
        (&r[..4], r[4], &r[5..]),
        (&50u32.to_le_bytes()[..], 255, &0u64.to_le_bytes()[..])
    );
}

#[test]
fn a_props_section_that_cannot_be_true_is_refused() {
    let corrupt = |what: &'static str| Err(crate::save::SaveError::Corrupt(what));
    let restore = |bytes: &[u8]| World::restore(save_world(), bytes).map(|_| ());
    let set_hp = |i: usize, hp: u32| {
        with_props_body(move |b| b[record(i)..record(i) + 4].copy_from_slice(&hp.to_le_bytes()))
    };
    let set_fell = |i: usize, f: u8| with_props_body(move |b| b[record(i) + 4] = f);
    let set_at = |i: usize, t: u64| {
        with_props_body(move |b| b[record(i) + 5..record(i) + 13].copy_from_slice(&t.to_le_bytes()))
    };
    assert_eq!(restore(&with_props_body(|_| {})), Ok(()));
    // Hit points above the kind's (a sandbag 100, a rock 0).
    assert_eq!(
        restore(&set_hp(0, 101)),
        corrupt("a prop with more hit points than its kind")
    );
    assert_eq!(
        restore(&set_hp(10, 1)),
        corrupt("a prop with more hit points than its kind")
    );
    // A direction outside the sixteen, on a fallen prop.
    assert_eq!(
        restore(&set_fell(3, 16)),
        corrupt("a prop fell in a direction it cannot")
    );
    assert_eq!(restore(&set_fell(3, 15)), Ok(()));
    // A fallen prop with hit points, and an indestructible one that fell.
    assert_eq!(
        restore(&set_hp(3, 1)),
        corrupt("a fallen prop that is indestructible or has hit points left")
    );
    let rock_fell = with_props_body(|b| {
        b[record(10) + 4] = 0;
        b[record(10) + 5..record(10) + 13].copy_from_slice(&1u64.to_le_bytes());
    });
    assert_eq!(
        restore(&rock_fell),
        corrupt("a fallen prop that is indestructible or has hit points left")
    );
    // Fell in the tick of the save or later (the save is at tick 9).
    assert_eq!(
        restore(&set_at(3, 9)),
        corrupt("a prop that fell at or after the save")
    );
    assert_eq!(restore(&set_at(3, 8)), Ok(()));
    // A standing prop with a fall tick, and a destructible one standing with no hit points.
    assert_eq!(
        restore(&set_at(0, 1)),
        corrupt("a standing prop with a fall tick")
    );
    assert_eq!(
        restore(&set_hp(0, 0)),
        corrupt("a standing prop with no hit points left")
    );
    // The number of props, a byte too many, no bytes at all.
    assert_eq!(
        restore(&with_props_body(
            |b| b[..4].copy_from_slice(&11u32.to_le_bytes())
        )),
        corrupt("the props of another map")
    );
    assert_eq!(
        restore(&with_props_body(
            |b| b[..4].copy_from_slice(&13u32.to_le_bytes())
        )),
        Err(crate::save::SaveError::Truncated)
    );
    assert_eq!(
        restore(&with_props_body(|b| b.push(0))),
        corrupt("a section has the wrong tag or length")
    );
    assert_eq!(
        restore(&with_props_body(|b| b.clear())),
        Err(crate::save::SaveError::Truncated)
    );
}

#[test]
fn a_world_without_props_wants_the_props_section_empty() {
    let bytes = edit_body(&bare().save().unwrap(), |b| b.push(0));
    assert_eq!(
        World::restore(bare(), &bytes).map(|_| ()),
        Err(crate::save::SaveError::Corrupt(
            "a section has the wrong tag or length"
        ))
    );
}

#[test]
fn a_save_only_restores_onto_the_same_props() {
    let mut w = save_world();
    play(&mut w, 5);
    let bytes = w.save().unwrap();
    // No props, other placements, other kinds: other rules.
    assert_eq!(
        World::restore(bare(), &bytes).map(|_| ()),
        Err(crate::save::SaveError::Rules)
    );
    let mut reversed = save_placed();
    reversed.reverse();
    let other = bare().with_props(rules(reversed)).unwrap();
    assert_eq!(
        World::restore(other, &bytes).map(|_| ()),
        Err(crate::save::SaveError::Rules)
    );
    let mut k = kinds();
    k.iter_mut()
        .find(|k| k.kind == SANDBAG)
        .unwrap()
        .crush_damage = 26;
    let other = bare()
        .with_props(PropRules::new(k, vec![FOOT], save_placed()).unwrap())
        .unwrap();
    assert_eq!(
        World::restore(other, &bytes).map(|_| ()),
        Err(crate::save::SaveError::Rules)
    );
    // And a world without props has the rules digest it had: the props add to it only when there are some.
    assert_ne!(bare().rules_digest(), save_world().rules_digest());
    assert_ne!(
        save_world().rules_digest(),
        bare().with_props(rules(vec![])).unwrap().rules_digest()
    );
    assert!(World::restore(save_world(), &bytes).is_ok());
}
