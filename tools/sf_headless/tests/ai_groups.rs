//! WP9.2a, the army in groups (`docs/rules/ai.md`, "Groups"): the home guard, staging, reinforcement, partial
//! defence, the chunking of a march command and the timing jitter, one test per rule on an observation the test
//! builds (the profile of `ai_vs_passive` with the numbers of WP9.2a switched on one by one), the invariant that a
//! unit is in at most one group over a long run, and a real game where the army is out and the guard answers a
//! raid (`ai_raid_guard`).

mod common;

use std::collections::BTreeMap;

use common::scenario_path;
use sf_ai::army;
use sf_ai::state::{GROUPS_MAX, GroupStage};
use sf_ai::{Ai, AiState, Lens, Observation, Own, OwnFactory, Seen};
use sf_headless::run::{Finished, RunOptions, run_full, run_observed};
use sf_headless::scenario::Scenario;
use sf_math::{Fx, Vec2};
use sf_sim::{Cell, Command, EntityId, FactoryStatus, Kind, Order, PlayerId, Tick, World};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const CENTRE: Kind = Kind(0);
const PLANT: Kind = Kind(1);
const BARRACKS: Kind = Kind(3);
const HARVESTER: Kind = Kind(11);
const RIFLEMAN: Kind = Kind(12);

fn load(name: &str) -> Scenario {
    Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap()
}

fn go(s: &Scenario, ticks: u64) -> Finished {
    run_full(s, &RunOptions { ticks, every: 100 }).unwrap()
}

fn middle(c: Cell) -> Vec2 {
    let half = Fx::from_ratio(1, 2);
    Vec2::new(
        Fx::from_i64(i64::from(c.x)) + half,
        Fx::from_i64(i64::from(c.y)) + half,
    )
}

fn gather() -> Cell {
    Cell::new(24, 64)
}

/// The world of `ai_vs_passive` after one tick and the AI's state, with the gather cell set and no scout, and
/// every number of WP9.2a at 0 (the frozen profile): a test switches on the one it tests.
fn army_state() -> (World, AiState) {
    let f = go(&load("ai_vs_passive"), 1);
    let mut s = f.ais[0].state().clone();
    s.gather = Some(gather());
    s.profile.scout = None;
    let a = &s.profile.army;
    assert!(
        !a.groups_on(),
        "the frozen profile has the numbers of WP9.2a off"
    );
    ((*f.world), s)
}

fn structure_at(world: &World, id: u32, kind: Kind, x: u32, y: u32) -> Own {
    Own {
        id: EntityId::new(id, 0),
        kind,
        cell: Cell::new(x, y),
        footprint: world.building_table().get(kind).map(|b| b.footprint),
        hp: 1000,
        order: Order::Idle,
        standing: true,
        max_hp: 1000,
        building: None,
        repairing: false,
        factory: None,
        selling: false,
        armed: false,
        mobile: false,
    }
}

fn soldier(id: u32, x: u32, y: u32) -> Own {
    Own {
        id: EntityId::new(id, 0),
        kind: RIFLEMAN,
        cell: Cell::new(x, y),
        footprint: None,
        hp: 100,
        order: Order::Idle,
        standing: true,
        max_hp: 100,
        building: None,
        repairing: false,
        factory: None,
        selling: false,
        armed: true,
        mobile: true,
    }
}

/// A base whose barracks rallies to the gather cell: centre 0, plants 1 and 5, refinery 2, barracks 3, two
/// harvesters 10 and 11.
fn base(world: &World) -> Vec<Own> {
    let mut barracks = structure_at(world, 3, BARRACKS, 12, 60);
    barracks.factory = Some(OwnFactory {
        queue: Vec::new(),
        front_paid: 0,
        status: FactoryStatus::Building,
        rally: Some(gather()),
    });
    let harvester = |id, x| {
        let mut o = soldier(id, x, 80);
        o.kind = HARVESTER;
        o.armed = false;
        o
    };
    vec![
        structure_at(world, 0, CENTRE, 12, 68),
        structure_at(world, 1, PLANT, 18, 60),
        structure_at(world, 2, Kind(2), 18, 74),
        barracks,
        structure_at(world, 5, PLANT, 8, 60),
        harvester(10, 15),
        harvester(11, 16),
    ]
}

fn observation(world: &World, tick: u64, own: Vec<Own>) -> Observation {
    let mut obs = Observation::build(world, P0, &BTreeMap::new());
    obs.tick = Tick(tick);
    obs.credits = 0;
    obs.own = own;
    obs.own.sort_by_key(|o| o.id);
    obs
}

fn army_turn(world: &World, state: &mut AiState, obs: &Observation) -> Vec<Command> {
    let mut lens = Lens::new(world, P0);
    let mut out = Vec::new();
    army::turn(state, obs, &mut lens, &mut out);
    out
}

fn watch(world: &World, state: &mut AiState, obs: &Observation) {
    army::watch(state, obs, &Lens::new(world, P0));
}

/// `n` riflemen idle at the gather cell, ids from 20.
fn gathered_soldiers(n: u32) -> Vec<Own> {
    (0..n)
        .map(|i| soldier(20 + i, 24 + i % 6, 64 + i / 6))
        .collect()
}

fn rifleman_cost(world: &World) -> u64 {
    u64::from(Lens::new(world, P0).unit_cost(RIFLEMAN).unwrap())
}

/// The `AttackMove` commands: ids (indexes) and the point.
fn attack_moves(out: &[Command]) -> Vec<(Vec<u32>, Vec2)> {
    out.iter()
        .filter_map(|c| match c {
            Command::Order {
                ids,
                order: Order::AttackMove(p),
                ..
            } => Some((ids.iter().map(|i| i.index()).collect(), *p)),
            _ => None,
        })
        .collect()
}

fn ids(list: &[EntityId]) -> Vec<u32> {
    list.iter().map(|i| i.index()).collect()
}

/// An armed rifleman of player 1 that the AI sees at `(x, y)`.
fn seen_raider(id: u32, x: u32, y: u32, armed: bool) -> Seen {
    Seen {
        id: EntityId::new(id, 0),
        kind: RIFLEMAN,
        owner: P1,
        cell: Cell::new(x, y),
        footprint: None,
        hp: 100,
        armed,
    }
}

/// A state with `n` riflemen gathered (and the base), at tick 3000, with an attack value that the strike meets
/// exactly and the numbers `change` sets; returns the world, the state after the launch turn, the commands of it
/// and the own units.
fn launched(
    n: u32,
    attack_value_units: u64,
    change: impl FnOnce(&mut sf_data::ai_profile::ArmyRules),
) -> (World, AiState, Vec<Command>, Vec<Own>) {
    let (world, mut s) = army_state();
    let c = rifleman_cost(&world);
    s.profile.army.attack_value = (attack_value_units * c) as u32;
    change(&mut s.profile.army);
    let mut own = base(&world);
    own.extend(gathered_soldiers(n));
    let out = army_turn(&world, &mut s, &observation(&world, 3000, own.clone()));
    (world, s, out, own)
}

// ---- G1: the home guard --------------------------------------------------------------------------------------

#[test]
fn the_guard_holds_back_the_highest_ids_until_a_quarter_of_the_value_and_not_one_unit_less() {
    // Eight riflemen, ids 20 to 27: 250 permille of 8 c is 2 c, so the two highest ids (26, 27) stay home and the
    // strike is the other six.
    let (_, s, out, _) = launched(8, 6, |a| a.home_guard_permille = 250);
    assert_eq!(s.attacks_launched, 1);
    let g = &s.groups[0];
    assert_eq!(ids(&g.members), [20, 21, 22, 23, 24, 25]);
    assert_eq!(attack_moves(&out)[0].0, [20, 21, 22, 23, 24, 25]);
    // One permille more than two units' worth of eight: three are held (2 c * 1000 < 251 * 8 c = 2,008 c), so
    // the strike is five and a trigger of six units does not fire.
    let (_, s, out, _) = launched(8, 6, |a| a.home_guard_permille = 251);
    assert_eq!(s.attacks_launched, 0, "five units are worth less than six");
    assert!(s.groups.is_empty() && out.is_empty(), "{out:?}");
    let (_, s, _, _) = launched(8, 5, |a| a.home_guard_permille = 251);
    assert_eq!(ids(&s.groups[0].members), [20, 21, 22, 23, 24]);
    // The launch value is the strike's, not the gathered units'.
    let (world, s, _, _) = launched(8, 6, |a| a.home_guard_permille = 250);
    assert_eq!(s.groups[0].launch_value, 6 * rifleman_cost(&world));
}

#[test]
fn without_a_guard_the_whole_wave_goes_and_the_trigger_counts_the_whole_wave() {
    let (_, s, out, _) = launched(8, 8, |_| {});
    assert_eq!(ids(&s.groups[0].members), [20, 21, 22, 23, 24, 25, 26, 27]);
    assert_eq!(attack_moves(&out)[0].0.len(), 8);
    // The guard makes the same value trigger fail: eight units gathered, a strike of six.
    let (_, s, _, _) = launched(8, 8, |a| a.home_guard_permille = 250);
    assert_eq!(s.attacks_launched, 0);
}

#[test]
fn the_strike_after_the_guard_must_still_have_min_units() {
    // `max_wait` after the last attack with `min_units` 4: five gathered, a guard of 400 permille holds two
    // back, the strike of three is under `min_units`: no launch. With a guard of 200 permille one is held: four go.
    let run = |guard: u16| {
        let (world, mut s) = army_state();
        s.profile.army.attack_value = 1_000_000;
        s.profile.army.max_wait = 100;
        s.profile.army.home_guard_permille = guard;
        let mut own = base(&world);
        own.extend(gathered_soldiers(5));
        army_turn(&world, &mut s, &observation(&world, 3000, own));
        s
    };
    assert_eq!(run(400).attacks_launched, 0);
    let s = run(200);
    assert_eq!(s.attacks_launched, 1);
    assert_eq!(s.groups[0].members.len(), 4);
}

// ---- G2: staging ---------------------------------------------------------------------------------------------

#[test]
fn the_staging_cell_is_on_the_line_to_the_target_short_of_it_and_on_open_ground() {
    let (world, mut s) = army_state();
    let lens = Lens::new(&world, P0);
    let target = Cell::new(72, 17);
    // Off: no cell.
    assert_eq!(army::staging_cell(&s, &lens, gather(), target), None);
    s.profile.army.stage_distance = 14;
    let cell = army::staging_cell(&s, &lens, gather(), target).unwrap();
    // The line runs 48 cells east and 47 north (the larger axis is x): 14 short is the point 34 cells east and
    // 33 north; the cell is that point or ground within three cells of it.
    let (px, py) = (24 + 48 * 34 / 48, 64 - 47 * 34 / 48);
    assert!(
        cell.x.abs_diff(px) <= 3 && cell.y.abs_diff(py) <= 3,
        "{cell:?} vs ({px}, {py})"
    );
    assert!(lens.ground(cell));
    // A target no further than the distance: no staging.
    assert_eq!(
        army::staging_cell(&s, &lens, gather(), Cell::new(24 + 14, 64)),
        None
    );
    assert!(army::staging_cell(&s, &lens, gather(), Cell::new(24 + 15, 64)).is_some());
    // The distance is the profile's: 20 puts the cell further back.
    s.profile.army.stage_distance = 20;
    let back = army::staging_cell(&s, &lens, gather(), target).unwrap();
    assert!(back.x < cell.x && back.y > cell.y, "{back:?} {cell:?}");
}

/// The launch of `n` riflemen with staging on (distance 14).
fn staged(n: u32) -> (World, AiState, Vec<Own>, Cell) {
    let (world, s, _, own) = launched(n, 1, |a| {
        a.stage_distance = 14;
        a.stage_permille = 700;
        a.stage_patience = 600;
    });
    let stage = s.groups[0].staging.expect("a staging cell");
    (world, s, own, stage)
}

#[test]
fn a_strike_with_staging_first_goes_to_the_staging_cell_and_not_to_the_target() {
    let (world, mut s, _, own) = launched(6, 1, |a| a.stage_distance = 14);
    let g = s.groups[0].clone();
    let stage = g.staging.unwrap();
    assert_eq!(g.stage, GroupStage::Staging);
    // The first command was the launch turn's: re-run it on a fresh state to read it.
    let (world2, mut s2) = army_state();
    s2.profile.army.attack_value = rifleman_cost(&world2) as u32;
    s2.profile.army.stage_distance = 14;
    let mut own2 = base(&world2);
    own2.extend(gathered_soldiers(6));
    let out = army_turn(&world2, &mut s2, &observation(&world2, 3000, own2));
    let moves = attack_moves(&out);
    assert_eq!(moves.len(), 1, "{out:?}");
    assert_eq!(moves[0].1, middle(stage));
    assert_ne!(moves[0].1, middle(g.goal));
    // Marching on the way (not idle), nothing more is ordered and the stage stays.
    let walking: Vec<Own> = own
        .iter()
        .cloned()
        .map(|mut o| {
            if o.armed {
                o.order = Order::AttackMove(middle(stage));
                o.cell = Cell::new(40, 50);
            }
            o
        })
        .collect();
    let out = army_turn(&world, &mut s, &observation(&world, 3040, walking));
    assert!(out.is_empty(), "{out:?}");
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
}

/// `own` with the first `idle` of the strike's members idle at the stage cell and the others on their way.
fn at_stage(own: &[Own], members: &[EntityId], stage: Cell, idle: usize) -> Vec<Own> {
    own.iter()
        .cloned()
        .map(|mut o| {
            if let Some(i) = members.iter().position(|&m| m == o.id) {
                if i < idle {
                    o.cell = Cell::new(stage.x + (i as u32 % 3), stage.y + (i as u32 / 3));
                    o.order = Order::Idle;
                } else {
                    o.cell = Cell::new(40, 50);
                    o.order = Order::AttackMove(middle(stage));
                }
            }
            o
        })
        .collect()
}

#[test]
fn the_strike_leaves_the_staging_cell_at_seven_tenths_idle_and_not_one_member_less() {
    let (world, s0, own, stage) = staged(10);
    let members = s0.groups[0].members.clone();
    assert_eq!(members.len(), 10);
    // Six of ten idle (600 permille): it waits. Seven (700): it advances, and the idle ones are sent on.
    let mut s = s0.clone();
    let out = army_turn(
        &world,
        &mut s,
        &observation(&world, 3200, at_stage(&own, &members, stage, 6)),
    );
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    assert!(attack_moves(&out).iter().all(|m| m.1 == middle(stage)));
    let mut s = s0.clone();
    let out = army_turn(
        &world,
        &mut s,
        &observation(&world, 3200, at_stage(&own, &members, stage, 7)),
    );
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    assert_eq!(s.groups[0].since, Tick(3200));
    let goal = middle(s.groups[0].goal);
    let moves = attack_moves(&out);
    assert_eq!(moves.len(), 1, "{out:?}");
    assert_eq!(moves[0].1, goal);
    assert_eq!(moves[0].0.len(), 7);
}

#[test]
fn the_dead_members_leave_the_staging_denominator() {
    let (world, s0, own, stage) = staged(10);
    let members = s0.groups[0].members.clone();
    // Four of the ten are dead: five idle of six living is 833 permille, enough; five idle of ten was not.
    let living: Vec<Own> = at_stage(&own, &members, stage, 6)
        .into_iter()
        .filter(|o| !members[6..].contains(&o.id))
        .collect();
    let mut s = s0.clone();
    army_turn(&world, &mut s, &observation(&world, 3200, living.clone()));
    assert_eq!(s.groups[0].members.len(), 6);
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    // Control: the same five idle with all ten living wait.
    let mut s = s0.clone();
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3200, at_stage(&own, &members, stage, 5)),
    );
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
}

#[test]
fn the_strike_leaves_the_staging_cell_after_the_patience_whatever_its_members_do() {
    let (world, s0, own, stage) = staged(10);
    let members = s0.groups[0].members.clone();
    let none_there = at_stage(&own, &members, stage, 0);
    // 599 ticks after the launch (3,000): waiting; at 600: gone on.
    let mut s = s0.clone();
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3599, none_there.clone()),
    );
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    let mut s = s0.clone();
    army_turn(&world, &mut s, &observation(&world, 3600, none_there));
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
}

// ---- G3: reinforcement -----------------------------------------------------------------------------------------

/// A strike of six staging (value 6 c, a guard of 0) and `more` riflemen gathered at home, ids from 40;
/// reinforcement from `reinforce` units' worth. Returns the world, the state after the launch turn and the own
/// units of the next turn (the strike's members still at the gather cell, on their way).
fn with_a_strike(reinforce: u64) -> (World, AiState, Vec<Own>) {
    let (world, mut s, _, own) = launched(6, 1, |a| a.stage_distance = 14);
    s.profile.army.reinforce_value = (reinforce * rifleman_cost(&world)) as u32;
    let members = s.groups[0].members.clone();
    let stage = s.groups[0].staging.unwrap();
    let mut own = own;
    for o in own.iter_mut().filter(|o| members.contains(&o.id)) {
        o.cell = Cell::new(40, 50);
        o.order = Order::AttackMove(middle(stage));
    }
    (world, s, own)
}

fn more_at_home(own: &[Own], n: u32) -> Vec<Own> {
    let mut v = own.to_vec();
    v.extend((0..n).map(|i| soldier(40 + i, 24 + i % 6, 66 + i / 6)));
    v
}

#[test]
fn units_at_home_worth_the_reinforce_value_follow_the_strike_as_a_second_group_not_one_unit_less() {
    let (world, s0, own) = with_a_strike(3);
    // Two at home: worth less than three: nothing.
    let mut s = s0.clone();
    let out = army_turn(
        &world,
        &mut s,
        &observation(&world, 3040, more_at_home(&own, 2)),
    );
    assert_eq!(s.groups.len(), 1, "{:?}", s.groups);
    assert!(attack_moves(&out).is_empty(), "{out:?}");
    // Three: a second group with the three, merging into the strike, going to the staging cell.
    let mut s = s0.clone();
    let out = army_turn(
        &world,
        &mut s,
        &observation(&world, 3040, more_at_home(&own, 3)),
    );
    assert_eq!(s.groups.len(), 2);
    let r = &s.groups[1];
    assert_eq!(ids(&r.members), [40, 41, 42]);
    assert_eq!(r.merge_into, Some(s.groups[0].id));
    assert_eq!(r.goal, s.groups[0].staging.unwrap());
    assert_eq!(r.launch_value, 3 * rifleman_cost(&world));
    let moves = attack_moves(&out);
    assert_eq!(moves.len(), 1, "{out:?}");
    assert_eq!(
        (moves[0].0.clone(), moves[0].1),
        (vec![40, 41, 42], middle(r.goal))
    );
    // The reinforcement is no attack: the counters stand.
    assert_eq!(s.attacks_launched, 1);
    assert_eq!(s.last_attack_tick, Tick(3000));
}

#[test]
fn at_most_one_reinforcement_is_out_and_a_third_group_is_never_made() {
    let (world, s0, own) = with_a_strike(3);
    let mut s = s0.clone();
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3040, more_at_home(&own, 3)),
    );
    assert_eq!(s.groups.len(), 2);
    // Ten more arrive at home while the reinforcement is on its way (walking, not at the strike yet).
    let mut now = more_at_home(&own, 3);
    for o in now.iter_mut().filter(|o| (40..43).contains(&o.id.index())) {
        o.cell = Cell::new(30, 60);
        o.order = Order::AttackMove(middle(s.groups[1].goal));
    }
    now.extend((0..10).map(|i| soldier(50 + i, 24 + i % 6, 67 + i / 6)));
    army_turn(&world, &mut s, &observation(&world, 3080, now));
    assert_eq!(s.groups.len(), 2, "no third group: {:?}", s.groups);
    const { assert!(GROUPS_MAX >= 2) };
}

#[test]
fn the_reinforcement_merges_into_the_strike_within_arrive_radius_of_its_staging_cell() {
    let (world, s0, own) = with_a_strike(3);
    let mut s = s0.clone();
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3040, more_at_home(&own, 3)),
    );
    assert_eq!(s.groups.len(), 2);
    let stage = s.groups[0].staging.unwrap();
    let place = |near: bool| {
        let mut now = more_at_home(&own, 3);
        for o in now.iter_mut().filter(|o| (40..43).contains(&o.id.index())) {
            o.order = Order::Idle;
            // `arrive_radius` is 6: the middle cell 6 cells from the staging cell is in, 7 is out.
            o.cell = Cell::new(stage.x + if near { 6 } else { 7 }, stage.y);
        }
        now
    };
    // 7 cells away: still two groups.
    let mut far = s.clone();
    army_turn(&world, &mut far, &observation(&world, 3120, place(false)));
    assert_eq!(far.groups.len(), 2, "{:?}", far.groups);
    // 6 cells away: merged, the strike has the nine, one group is left, and the launch value adds up.
    army_turn(&world, &mut s, &observation(&world, 3120, place(true)));
    assert_eq!(s.groups.len(), 1, "{:?}", s.groups);
    assert_eq!(s.groups[0].members.len(), 9);
    assert_eq!(s.groups[0].launch_value, 9 * rifleman_cost(&world));
    assert_eq!(ids(&s.groups[0].members)[6..], [40, 41, 42]);
}

#[test]
fn a_merge_never_lists_a_unit_twice_even_if_the_two_groups_overlap() {
    // The rules never put a unit in two groups, but the merge does not rely on it: a reinforcement that (by a
    // state made by hand) shares a member with the strike merges into a strike that lists every unit once.
    let (world, mut s, own) = with_a_strike(3);
    let stage = s.groups[0].staging.unwrap();
    let shared = s.groups[0].members[0];
    let strike = s.groups[0].id;
    let mut members = vec![shared];
    members.extend((40..43).map(|i| EntityId::new(i, 0)));
    s.add_group(
        members,
        stage,
        GroupStage::Advancing,
        Tick(3000),
        0,
        None,
        Some(strike),
    );
    let mut now = more_at_home(&own, 3);
    for o in now.iter_mut().filter(|o| (40..43).contains(&o.id.index())) {
        o.order = Order::Idle;
        o.cell = stage;
    }
    army_turn(&world, &mut s, &observation(&world, 3040, now));
    assert_eq!(s.groups.len(), 1, "{:?}", s.groups);
    check_groups(&s, 3040);
    assert_eq!(s.groups[0].members.len(), 9);
}

#[test]
fn a_strike_that_has_advanced_is_met_at_its_middle_cell() {
    let (world, s0, own) = with_a_strike(3);
    let mut s = s0.clone();
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3040, more_at_home(&own, 3)),
    );
    // The strike left its cell and stands, idle, around (50, 40); the reinforcement walks to that middle cell.
    s.groups[0].stage = GroupStage::Advancing;
    let members = s.groups[0].members.clone();
    let mut now = more_at_home(&own, 3);
    for (i, o) in now.iter_mut().enumerate() {
        if members.contains(&o.id) {
            o.cell = Cell::new(50, 40);
            o.order = Order::AttackMove(middle(Cell::new(70, 20)));
        } else if (40..43).contains(&o.id.index()) {
            o.cell = Cell::new(50 + (i as u32 % 3), 44);
            o.order = Order::Idle;
        }
    }
    army_turn(&world, &mut s, &observation(&world, 3200, now));
    assert_eq!(s.groups.len(), 1, "merged at the strike's middle cell");
    assert_eq!(s.groups[0].members.len(), 9);
}

#[test]
fn no_reinforcement_while_the_strike_is_engaged_or_called_back_and_none_with_the_number_off() {
    let (world, s0, own) = with_a_strike(3);
    let now = more_at_home(&own, 6);
    // Engaged (a member within arrive_radius of the target): no second group.
    let mut s = s0.clone();
    s.groups[0].stage = GroupStage::Engaged;
    let goal = s.groups[0].goal;
    let mut engaged = now.clone();
    let first = s.groups[0].members[0];
    engaged.iter_mut().find(|o| o.id == first).unwrap().cell = goal;
    army_turn(&world, &mut s, &observation(&world, 3040, engaged));
    assert_eq!(s.groups.len(), 1);
    // Called back by a hit on the construction centre: the group is `Returning`, and nothing launches.
    let mut s = s0.clone();
    watch(&world, &mut s, &observation(&world, 3030, now.clone()));
    let mut hit = now.clone();
    hit[0].hp = 10;
    watch(&world, &mut s, &observation(&world, 3040, hit.clone()));
    assert_eq!(s.groups[0].stage, GroupStage::Returning);
    army_turn(&world, &mut s, &observation(&world, 3080, hit));
    assert_eq!(s.groups.len(), 1);
    assert_eq!(s.groups[0].stage, GroupStage::Returning);
    // The number 0: never.
    let mut s = s0.clone();
    s.profile.army.reinforce_value = 0;
    army_turn(&world, &mut s, &observation(&world, 3040, now));
    assert_eq!(s.groups.len(), 1);
}

#[test]
fn the_guard_is_not_part_of_a_reinforcement_either() {
    // Eight at home, a guard of 250 permille: the highest two stay, six go; reinforcement from six.
    let (world, mut s, _, own) = launched(6, 1, |a| a.stage_distance = 14);
    s.profile.army.reinforce_value = (6 * rifleman_cost(&world)) as u32;
    s.profile.army.home_guard_permille = 250;
    let members = s.groups[0].members.clone();
    let mut now = own;
    for o in now.iter_mut().filter(|o| members.contains(&o.id)) {
        o.cell = Cell::new(40, 50);
        o.order = Order::AttackMove(middle(s.groups[0].staging.unwrap()));
    }
    now.extend((0..8).map(|i| soldier(40 + i, 24 + i % 6, 66 + i / 6)));
    army_turn(&world, &mut s, &observation(&world, 3040, now));
    assert_eq!(s.groups.len(), 2);
    assert_eq!(ids(&s.groups[1].members), [40, 41, 42, 43, 44, 45]);
}

// ---- G4: partial defence ----------------------------------------------------------------------------------------

/// Ten riflemen at home at distances from the plant (18, 60) that rise with the id, one plant hit and the seen
/// raiders `visible`; returns the commands of the army turn after the hit.
fn defence(
    ratio: u32,
    visible: Vec<Seen>,
    change: impl FnOnce(&mut AiState),
) -> (AiState, Vec<Command>) {
    let (world, mut s) = army_state();
    s.profile.army.defend_ratio_permille = ratio;
    s.profile.army.attack_value = 1_000_000;
    change(&mut s);
    let mut own = base(&world);
    // Id 29 is the nearest to the threat, id 20 the farthest (x from 47 down to 29, y 62: all more than
    // `arrive_radius` from the cells the tests use).
    own.extend((0..10).map(|i| soldier(20 + i, 47 - 2 * i, 62)));
    watch(&world, &mut s, &observation(&world, 100, own.clone()));
    let mut hit = own.clone();
    hit[1].hp = 900;
    let mut o = observation(&world, 110, hit.clone());
    o.visible = visible.clone();
    watch(&world, &mut s, &o);
    assert!(s.threat.is_some());
    let mut o = observation(&world, 120, hit);
    o.visible = visible;
    let out = army_turn(&world, &mut s, &o);
    (s, out)
}

#[test]
fn the_defence_sends_units_worth_one_and_a_half_times_the_armed_enemies_seen_nearest_first() {
    // Two armed raiders seen near the plant: threat 2 c, ratio 1500: 3 c, the three nearest to the threat cell.
    let raiders = vec![seen_raider(40, 22, 61, true), seen_raider(41, 23, 61, true)];
    let (s, out) = defence(1500, raiders.clone(), |_| {});
    let cell = s.threat.unwrap().0;
    let moves = attack_moves(&out);
    assert_eq!(moves.len(), 1, "{out:?}");
    assert_eq!(moves[0].1, middle(cell));
    assert_eq!(moves[0].0.len(), 3, "{moves:?}");
    // The threat cell is the nearest raider's cell (22, 61), and the riflemen nearest to it are the highest ids
    // here (x 29, 31, 33): the order is the distance, not the id.
    assert_eq!(cell, Cell::new(22, 61));
    assert_eq!(moves[0].0, [27, 28, 29]);
    // Ratio 3000 (two times as much): six units.
    let (_, out) = defence(3000, raiders.clone(), |_| {});
    assert_eq!(attack_moves(&out)[0].0.len(), 6);
    // Ratio 0 is today's rule: all ten.
    let (_, out) = defence(0, raiders.clone(), |_| {});
    assert_eq!(attack_moves(&out)[0].0.len(), 10);
    // One permille above one raider's worth times the ratio: 1 c * 1500 / 1000 = 1.5 c: two units.
    let (_, out) = defence(1500, vec![seen_raider(40, 22, 61, true)], |_| {});
    assert_eq!(attack_moves(&out)[0].0.len(), 2);
}

#[test]
fn among_units_at_the_same_distance_the_lowest_id_goes_first() {
    // One raider worth one unit, ratio 1000: one unit. Ids 20 and 21 stand 7 cells east of the threat cell, one
    // row north and one south of it (the same squared distance); id 22 is farther. The lowest id goes.
    let (world, mut s) = army_state();
    s.profile.army.defend_ratio_permille = 1000;
    s.profile.army.attack_value = 1_000_000;
    let mut own = base(&world);
    own.push(soldier(21, 29, 60));
    own.push(soldier(20, 29, 62));
    own.push(soldier(22, 40, 62));
    watch(&world, &mut s, &observation(&world, 100, own.clone()));
    let mut hit = own.clone();
    hit[1].hp = 900;
    let raider = vec![seen_raider(40, 22, 61, true)];
    let mut o = observation(&world, 110, hit.clone());
    o.visible = raider.clone();
    watch(&world, &mut s, &o);
    assert_eq!(s.threat.unwrap().0, Cell::new(22, 61));
    let mut o = observation(&world, 120, hit);
    o.visible = raider;
    let out = army_turn(&world, &mut s, &o);
    assert_eq!(attack_moves(&out)[0].0, [20]);
}

#[test]
fn nothing_seen_sends_all_of_home_and_unarmed_or_far_enemies_do_not_count() {
    // No enemy in sight: the whole home goes.
    let (_, out) = defence(1500, vec![], |_| {});
    assert_eq!(attack_moves(&out)[0].0.len(), 10);
    // An unarmed one, and an armed one 20 cells off (gather_radius is 8): nothing counts, all go.
    let (_, out) = defence(
        1500,
        vec![
            seen_raider(40, 22, 61, false),
            seen_raider(41, 50, 61, true),
        ],
        |_| {},
    );
    assert_eq!(attack_moves(&out)[0].0.len(), 10);
}

#[test]
fn the_threat_value_reads_only_what_is_visible() {
    let (world, s) = army_state();
    let lens = Lens::new(&world, P0);
    let c = rifleman_cost(&world);
    let mut obs = observation(&world, 100, base(&world));
    let at = Cell::new(22, 61);
    assert_eq!(army::threat_value(&s, &obs, &lens, at), 0);
    obs.visible = vec![
        seen_raider(40, 22, 61, true),
        seen_raider(41, 30, 61, true),
        seen_raider(42, 31, 61, true),
    ];
    // Within 8 cells of (22, 61): the first two (30 is 8 away), not the third (9).
    assert_eq!(army::threat_value(&s, &obs, &lens, at), 2 * c);
}

#[test]
fn units_already_idle_at_the_threat_count_for_the_amount_but_are_not_ordered_again() {
    // The three nearest are already at the threat cell: they count as sent and nothing else goes.
    let raiders = vec![seen_raider(40, 22, 61, true), seen_raider(41, 23, 61, true)];
    let (world, mut s) = army_state();
    s.profile.army.defend_ratio_permille = 1500;
    s.profile.army.attack_value = 1_000_000;
    let mut own = base(&world);
    own.extend((0..10).map(|i| soldier(20 + i, 47 - 2 * i, 62)));
    watch(&world, &mut s, &observation(&world, 100, own.clone()));
    let mut hit = own.clone();
    hit[1].hp = 900;
    let mut o = observation(&world, 110, hit.clone());
    o.visible = raiders.clone();
    watch(&world, &mut s, &o);
    let cell = s.threat.unwrap().0;
    for u in hit.iter_mut().filter(|u| (21..24).contains(&u.id.index())) {
        u.cell = cell;
    }
    let mut o = observation(&world, 120, hit);
    o.visible = raiders;
    let out = army_turn(&world, &mut s, &o);
    assert!(attack_moves(&out).is_empty(), "{out:?}");
}

#[test]
fn only_a_hit_on_the_construction_centre_recalls_a_group_and_the_defence_stays_with_home() {
    // The plant is hit while a strike is out: the strike stays out, only home defends.
    let (world, mut s, _, own) = launched(6, 1, |a| {
        a.defend_ratio_permille = 1500;
    });
    assert_eq!(s.groups.len(), 1);
    let mut now = own.clone();
    now.extend((0..3).map(|i| soldier(40 + i, 24 + i, 66)));
    watch(&world, &mut s, &observation(&world, 3010, now.clone()));
    let mut hit = now.clone();
    hit[1].hp = 900;
    let mut o = observation(&world, 3020, hit.clone());
    o.visible = vec![seen_raider(60, 20, 62, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    let out = army_turn(&world, &mut s, &o);
    let moves = attack_moves(&out);
    let sent: Vec<u32> = moves.iter().flat_map(|m| m.0.clone()).collect();
    assert!(sent.iter().all(|i| (40..43).contains(i)), "{moves:?}");
    // The centre (slot 0) hit: the group is called back.
    let mut centre = now;
    centre[0].hp = 10;
    watch(&world, &mut s, &observation(&world, 3030, centre));
    assert_eq!(s.groups[0].stage, GroupStage::Returning);
}

// ---- chunking --------------------------------------------------------------------------------------------------

#[test]
fn a_march_command_carries_at_most_gather_group_ids() {
    // 45 gathered units and an attack at 1 unit: the 45 go in commands of at most 19 (the shipped gather_group),
    // 19 + 19 + 7, one turn. Chunking is a WP9.2a rule, so a number of WP9.2a is on (partial defence, which
    // changes nothing here); with them all off the list goes as one command (below).
    let (_, s, out, _) = launched(45, 1, |a| {
        assert_eq!(a.gather_group, 19);
        a.defend_ratio_permille = 1500;
    });
    assert_eq!(s.groups[0].members.len(), 45);
    let moves = attack_moves(&out);
    let sizes: Vec<usize> = moves.iter().map(|m| m.0.len()).collect();
    assert_eq!(sizes, [19, 19, 7], "{out:?}");
    // Every id once, ascending across the commands.
    let all: Vec<u32> = moves.iter().flat_map(|m| m.0.clone()).collect();
    assert_eq!(all, (20..65).collect::<Vec<_>>());
    // The size is the profile's: 10 gives 10, 10, 10, 10 and the budget (4 commands) leaves 5 for the next turn.
    let (world, mut s, out, own) = launched(45, 1, |a| {
        a.gather_group = 10;
        a.defend_ratio_permille = 1500;
    });
    let sizes: Vec<usize> = attack_moves(&out).iter().map(|m| m.0.len()).collect();
    assert_eq!(sizes, [10, 10, 10, 10]);
    // The 5 not sent are still idle at the gather cell: the next turn orders them.
    let out = army_turn(&world, &mut s, &observation(&world, 3040, own));
    let sizes: Vec<usize> = attack_moves(&out).iter().map(|m| m.0.len()).collect();
    assert_eq!(sizes, [5], "{out:?}");
}

// ---- the timing jitter -----------------------------------------------------------------------------------------

fn seeded(base: &AiState, seed: u64, spread: u16) -> AiState {
    let mut profile = base.profile.clone();
    profile.army.timing_jitter_permille = spread;
    Ai::new(P0, profile, seed, base.start_sites.clone())
        .state()
        .clone()
}

#[test]
fn the_jitter_is_drawn_from_the_ais_own_stream_within_the_range_and_the_same_seed_gives_the_same_draw()
 {
    let (_, base) = army_state();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..200u64 {
        let mut a = seeded(&base, seed, 100);
        let mut b = seeded(&base, seed, 100);
        army::draw_jitter(&mut a);
        army::draw_jitter(&mut b);
        let j = a.jitter.expect("drawn");
        assert!((-100..=100).contains(&j), "seed {seed}: {j}");
        assert_eq!(a.jitter, b.jitter, "seed {seed}");
        assert_eq!(a.digest(), b.digest());
        seen.insert(j);
    }
    // Both ends are reached over 200 seeds, and the draws are not one number.
    assert!(seen.len() > 50, "{} distinct draws", seen.len());
    assert!(seen.iter().any(|&j| j < -80) && seen.iter().any(|&j| j > 80));
    // Another stream (another player) draws another sequence: the player is in the stream.
    let mut p0 = seeded(&base, 7, 100);
    let mut p1 = seeded(&base, 7, 100);
    p1.player = PlayerId(1);
    p1.rng = sf_math::Rng::with_stream(7, sf_ai::state::AI_STREAM + 1);
    let draws = |s: &mut AiState| {
        (0..8)
            .map(|_| {
                s.jitter = None;
                army::draw_jitter(s);
                s.jitter.unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_ne!(draws(&mut p0), draws(&mut p1));
}

#[test]
fn the_jitter_is_drawn_once_per_launch_and_the_number_zero_never_touches_the_stream() {
    let (_, base) = army_state();
    let mut s = seeded(&base, 3, 100);
    let before = s.rng.clone();
    army::draw_jitter(&mut s);
    let first = s.jitter;
    let after = s.rng.clone();
    assert_ne!(before, after);
    // Drawn: asking again changes neither the value nor the stream.
    army::draw_jitter(&mut s);
    assert_eq!((s.jitter, s.rng.clone()), (first, after));
    // Off: no draw, the stream is untouched.
    let mut z = seeded(&base, 3, 0);
    let rng = z.rng.clone();
    army::draw_jitter(&mut z);
    assert_eq!((z.jitter, z.rng.clone()), (None, rng));
}

#[test]
fn the_draw_scales_attack_value_and_max_wait_of_that_launch_and_is_cleared_by_it() {
    let (world, mut s) = army_state();
    let c = rifleman_cost(&world);
    s.profile.army.attack_value = (10 * c) as u32;
    let mut own = base(&world);
    own.extend(gathered_soldiers(9));
    // Nine units gathered, a trigger of ten: no launch with no jitter; with a draw of -100 (a tenth less: nine c),
    // the launch goes, and with +100 it does not.
    s.profile.army.timing_jitter_permille = 100;
    for (draw, launches) in [(-100, true), (-99, false), (100, false), (0, false)] {
        let mut t = s.clone();
        t.jitter = Some(draw);
        // The draw is made already: the turn keeps it.
        army_turn(&world, &mut t, &observation(&world, 3000, own.clone()));
        assert_eq!(t.attacks_launched, u32::from(launches), "draw {draw}");
        if launches {
            // The launch cleared the draw for the next one.
            assert_eq!(t.jitter, None);
        }
    }
    // No draw yet: the turn draws one (the stream moves) when it checks the trigger.
    let mut t = s.clone();
    let rng = t.rng.clone();
    army_turn(&world, &mut t, &observation(&world, 3000, own.clone()));
    assert_ne!(t.rng, rng);
    // The same state again gives the same result: deterministic.
    let mut u = s.clone();
    army_turn(&world, &mut u, &observation(&world, 3000, own));
    assert_eq!(
        (t.jitter, t.attacks_launched),
        (u.jitter, u.attacks_launched)
    );
    assert_eq!(t.digest(), u.digest());
}

#[test]
fn the_draw_scales_max_wait_too() {
    let (world, mut s) = army_state();
    s.profile.army.attack_value = 1_000_000;
    s.profile.army.max_wait = 1000;
    s.profile.army.first_attack_tick = 0;
    s.profile.army.timing_jitter_permille = 200;
    let mut own = base(&world);
    own.extend(gathered_soldiers(5));
    // Last attack at 0: max_wait 1000 scaled by 800 permille is 800: a launch at 800, not at 799.
    for (tick, launches) in [(799, false), (800, true)] {
        let mut t = s.clone();
        t.jitter = Some(-200);
        army_turn(&world, &mut t, &observation(&world, tick, own.clone()));
        assert_eq!(t.attacks_launched, u32::from(launches), "tick {tick}");
    }
    let mut t = s.clone();
    t.jitter = Some(200);
    army_turn(&world, &mut t, &observation(&world, 1199, own.clone()));
    assert_eq!(t.attacks_launched, 0);
    army_turn(&world, &mut t, &observation(&world, 1200, own));
    assert_eq!(t.attacks_launched, 1);
}

// ---- the invariant ---------------------------------------------------------------------------------------------

/// No unit is in two groups, and the groups ascend by id and are at most `GROUPS_MAX`.
fn check_groups(s: &AiState, at: u64) {
    assert!(s.groups.len() <= GROUPS_MAX, "tick {at}");
    let mut seen = std::collections::BTreeSet::new();
    let mut last = None;
    for g in &s.groups {
        assert!(last.is_none_or(|l| l < g.id), "ids ascend at tick {at}");
        last = Some(g.id);
        assert!(g.members.windows(2).all(|w| w[0] < w[1]), "members ascend");
        for m in &g.members {
            assert!(seen.insert(*m), "unit {m:?} is in two groups at tick {at}");
        }
    }
}

#[test]
fn a_unit_is_in_at_most_one_group_in_every_army_turn_of_a_long_run() {
    // The shipped numbers on the scenario of `ai_vs_passive` (the AI wins at 15,908 ticks with these numbers), observed after
    // every tick: `run_observed` calls the closure after each step; `every: 100` is only the checksum sample interval.
    let s = {
        let mut s = load("ai_vs_passive");
        let old = s.ais[0].state().clone();
        let mut profile = old.profile.clone();
        profile.army = sf_data::ai_profile::AiProfile::embedded().army;
        s.ais[0] = Ai::new(old.player, profile, 0xA1_0001, old.start_sites);
        s
    };
    let mut out_at = None;
    let mut turns = 0u32;
    run_observed(
        &s,
        &RunOptions {
            ticks: 16_000,
            every: 100,
        },
        |world: &World, ais: &[Ai]| {
            let st = ais[0].state();
            let tick = world.tick().0;
            check_groups(st, tick);
            if !st.groups.is_empty() && out_at.is_none() {
                out_at = Some(tick);
            }
            turns += 1;
        },
    )
    .unwrap();
    assert!(out_at.is_some(), "a group went out");
    assert!(turns > 1000);
}

#[test]
fn the_invariant_holds_through_launch_merge_death_and_recall_on_built_observations() {
    let (world, mut s, _, own) = launched(8, 1, |a| {
        a.stage_distance = 14;
        a.reinforce_value = 100;
        a.home_guard_permille = 250;
    });
    check_groups(&s, 3000);
    let mut now = own;
    let mut tick = 3040;
    let mut next_id = 40;
    let (mut two_out, mut merged) = (false, false);
    for round in 0..40u32 {
        // New units at home every other turn, one dies every third, everything idle half the time.
        if round % 2 == 0 {
            now.push(soldier(next_id, 24 + next_id % 6, 66));
            next_id += 1;
        }
        if round % 3 == 0
            && let Some(i) = now.iter().position(|o| o.armed && o.id.index() >= 20)
        {
            now.remove(i);
        }
        for o in now.iter_mut().filter(|o| o.armed) {
            o.order = if (round + o.id.index()) % 2 == 0 {
                Order::Idle
            } else {
                Order::AttackMove(middle(Cell::new(60, 30)))
            };
            if round % 5 == 0 {
                o.cell = Cell::new(40 + o.id.index() % 4, 50);
            }
        }
        if round == 25 {
            // The centre is hit.
            let mut hit = now.clone();
            hit[0].hp = 5;
            watch(&world, &mut s, &observation(&world, tick, now.clone()));
            watch(&world, &mut s, &observation(&world, tick + 10, hit));
        }
        let before = s.groups.clone();
        army_turn(&world, &mut s, &observation(&world, tick, now.clone()));
        check_groups(&s, tick);
        let out_now = s
            .groups
            .iter()
            .filter(|g| g.stage != GroupStage::Returning)
            .count();
        two_out |= out_now >= 2;
        // A merge: a reinforcement of the turn before is gone and its strike holds its members now.
        for r in before.iter().filter(|g| g.merge_into.is_some()) {
            let strike = s.groups.iter().find(|g| Some(g.id) == r.merge_into);
            if s.groups.iter().all(|g| g.id != r.id)
                && let Some(strike) = strike
                && !r.members.is_empty()
                && r.members
                    .iter()
                    .all(|m| strike.members.binary_search(m).is_ok())
            {
                merged = true;
            }
        }
        tick += 40;
    }
    assert!(two_out, "a second group went out");
    assert!(merged, "a reinforcement merged into the strike");
}

// ---- the real game: the army is out and the guard kills the raiders -------------------------------------------

#[test]
fn ai_raid_guard_the_army_is_out_and_the_guard_kills_the_raiders() {
    let s = load("ai_raid_guard");
    let mut out_when_raided = false;
    let f = run_observed(
        &s,
        &RunOptions {
            ticks: s.ticks,
            every: 20,
        },
        |world: &World, ais: &[Ai]| {
            let st = ais[0].state();
            let tick = world.tick().0;
            check_groups(st, tick);
            if tick == 1700 {
                out_when_raided = !st.attackers().is_empty();
            }
        },
    )
    .unwrap();
    assert!(out_when_raided, "the strike is out when the raid comes");
    let st = f.ais[0].state();
    assert_eq!(st.attacks_launched, 1);
    // The raiders (player 1's riflemen) are dead at the end; the power plant (id 1) stands.
    let snap = f.world.snapshot();
    let raiders: Vec<_> = snap
        .iter()
        .filter(|v| v.owner == P1 && v.kind == RIFLEMAN)
        .collect();
    assert!(
        raiders.is_empty(),
        "the guard killed the raiders: {raiders:?}"
    );
    assert!(
        snap.iter().any(|v| v.id == EntityId::new(1, 0)),
        "the power plant stands"
    );
    // The strike was never recalled: only a hit on the centre does that.
    assert!(st.groups.iter().all(|g| g.stage != GroupStage::Returning));
}

/// The scenario `ai_raid_guard` with the AI's army numbers changed by `change`.
fn raid_guard_with(change: impl Fn(&mut sf_data::ai_profile::ArmyRules)) -> Finished {
    let mut s = load("ai_raid_guard");
    let old = s.ais[0].state().clone();
    let mut profile = old.profile.clone();
    change(&mut profile.army);
    s.ais[0] = Ai::new(old.player, profile, 0xA1_0001, old.start_sites);
    go(&s, s.ticks)
}

/// What is left of the raid at the end of `f`: (raiders alive, whether the power plant stands).
fn raid_outcome(f: &Finished) -> (usize, bool) {
    let snap = f.world.snapshot();
    (
        snap.iter()
            .filter(|v| v.owner == P1 && v.kind == RIFLEMAN)
            .count(),
        snap.iter().any(|v| v.id == EntityId::new(1, 0)),
    )
}

#[test]
fn ai_raid_guard_without_the_guard_the_raiders_win() {
    // The control of the scenario: no guard, no partial defence (the rules of before WP9.2a): the whole army is
    // out, nobody is at home, and the raiders are alive at the end, or the power plant is gone.
    let f = raid_guard_with(|a| {
        a.home_guard_permille = 0;
        a.defend_ratio_permille = 0;
    });
    let (raiders, plant) = raid_outcome(&f);
    assert!(raiders > 0 || !plant, "raiders {raiders}, plant {plant}");
    // And with the guard the same scenario ends with no raider and the plant standing.
    let f = raid_guard_with(|_| {});
    assert_eq!(raid_outcome(&f), (0, true));
}

// ---- the fence: what the AI has not seen changes nothing ---------------------------------------------------------

/// `ai_raid_guard` without its raid, with three Veyran riflemen standing at `cells` from tick 0.
fn guard_scenario_with_riflemen_at(cells: [(u32, u32); 3]) -> Scenario {
    let mut s = load("ai_raid_guard");
    s.commands.clear();
    for cell in cells {
        s.commands.push(sf_headless::scenario::TimedCommand {
            tick: 0,
            player: 1,
            command: sf_headless::scenario::Action::SpawnUnit {
                kind: 12,
                owner: 1,
                cell,
            },
        });
    }
    s
}

#[test]
fn an_unseen_army_beside_the_route_changes_nothing_the_groups_do_until_it_is_seen() {
    // The strike of `ai_raid_guard` (guard, staging, and the march after it) passes the cells (57, 28) and
    // (58, 28), beside its staging cell. Three enemy riflemen there, against the same three in a far corner: the
    // commands and the AI digest are equal until the cell comes into view of the AI.
    let probe = Cell::new(57, 28);
    let near = guard_scenario_with_riflemen_at([(57, 28), (58, 28), (57, 29)]);
    let mut seen_at = None;
    run_observed(
        &near,
        &RunOptions {
            ticks: near.ticks,
            every: 100,
        },
        |w: &World, _| {
            if seen_at.is_none() && w.visibility(P0, probe) == sf_sim::Visibility::Visible {
                seen_at = Some(w.tick().0);
            }
        },
    )
    .unwrap();
    let until = seen_at.expect("the riflemen come into view") - 1;
    // Before they are seen the strike has gone out, staged and set off: the rules ran.
    assert!(until > 900, "seen at {until}");
    let a = go(&near, until);
    let b = go(
        &guard_scenario_with_riflemen_at([(90, 90), (91, 90), (90, 91)]),
        until,
    );
    assert_eq!(a.world.len(), b.world.len());
    assert_ne!(a.world.checksum(), b.world.checksum());
    assert!(a.ais[0].state().attacks_launched >= 1);
    assert_eq!(a.ai_commands, b.ai_commands);
    assert_eq!(a.ais[0].digest(), b.ais[0].digest());
}

#[test]
fn the_threat_value_and_the_defence_ignore_an_armed_enemy_that_is_not_visible() {
    // Three enemy riflemen 8 cells north of the power plant (18, 60), out of sight of everything the AI has: the
    // threat value there is 0 and `defenders` sends all of home, as with no enemy at all. The same three beside the
    // plant are seen, and then they count.
    let at = Cell::new(18, 60);
    let value = |cells: [(u32, u32); 3]| {
        let s = guard_scenario_with_riflemen_at(cells);
        let f = go(&s, 20);
        let obs = Observation::build(&f.world, P0, &BTreeMap::new());
        let lens = Lens::new(&f.world, P0);
        let state = f.ais[0].state().clone();
        let seen = army::threat_value(&state, &obs, &lens, at);
        let home: Vec<&Own> = obs.own.iter().filter(|o| o.armed && o.mobile).collect();
        let mut with_ratio = state.clone();
        with_ratio.profile.army.defend_ratio_permille = 1500;
        let sent = army::defenders(&with_ratio, &obs, &lens, at, &home);
        (seen, sent.len(), home.len(), obs.visible.len())
    };
    let c = {
        let (w, _) = army_state();
        rifleman_cost(&w)
    };
    let (seen, sent, home, visible) = value([(18, 52), (19, 52), (20, 52)]);
    assert_eq!((seen, visible), (0, 0), "nothing of them is visible");
    assert_eq!(sent, home, "nothing seen: all of home goes");
    let (seen, sent, home, visible) = value([(20, 62), (21, 62), (22, 62)]);
    assert_eq!(visible, 3);
    assert_eq!(seen, 3 * c);
    assert!(
        sent < home,
        "seen: only 1.5 times their value goes ({sent} of {home})"
    );
    assert_eq!(sent, 5, "4.5 units' worth rounds up to five riflemen");
}

// ---- ai_vs_passive with the shipped numbers --------------------------------------------------------------------

/// `ai_vs_passive` with the AI's army numbers those of the shipped profile.
fn vs_passive_with_the_shipped_army() -> Scenario {
    let mut s = load("ai_vs_passive");
    let old = s.ais[0].state().clone();
    let mut profile = old.profile.clone();
    profile.army = sf_data::ai_profile::AiProfile::embedded().army;
    s.ais[0] = Ai::new(old.player, profile, 0xA1_0001, old.start_sites);
    s
}

/// The tick the match names the AI the winner in `ai_vs_passive` with the numbers off (13,839, pinned in
/// `ai_army.rs`) and with the shipped numbers.
const VS_PASSIVE_WON_OFF: u64 = 13_839;
/// WP9.2a-2: 15,249, was 15,908 (the wave of six leaves at 11,550 instead of 11,150, and arrives together). Cause,
/// measured: with `gather_everyone` off 15,908 comes back (any gap); with it on, 15,249 (any gap).
const VS_PASSIVE_WON_SHIPPED: u64 = 15_249;

#[test]
fn ai_vs_passive_still_wins_with_the_shipped_numbers_and_the_tick_is_pinned() {
    let s = vs_passive_with_the_shipped_army();
    let mut won = None;
    let mut waves = Vec::new();
    let mut launched = 0;
    run_observed(
        &s,
        &RunOptions {
            ticks: s.ticks,
            every: 100,
        },
        |w: &World, ais: &[Ai]| {
            let st = ais[0].state();
            if st.attacks_launched > launched {
                launched = st.attacks_launched;
                let g = &st.groups[0];
                waves.push((w.tick().0 - 1, g.members.len(), g.launch_value));
            }
            if won.is_none()
                && let Some(r) = w.match_result()
                && r.verdict == sf_sim::Verdict::Won(P0)
            {
                won = Some(r.tick.0);
            }
        },
    )
    .unwrap();
    println!(
        "ai_vs_passive, shipped numbers: won at {won:?}, waves {waves:?} (numbers off: {VS_PASSIVE_WON_OFF})"
    );
    let won = won.expect("the AI wins");
    assert!(won < s.ticks, "{won}");
    assert_eq!(won, VS_PASSIVE_WON_SHIPPED);
}

// ---- WP9.2a-2: every unit is sent to the gather cell ---------------------------------------------------------------

/// The `Move` commands: ids (indexes) and the point.
fn moves(out: &[Command]) -> Vec<(Vec<u32>, Vec2)> {
    out.iter()
        .filter_map(|c| match c {
            Command::Order {
                ids,
                order: Order::Move(p),
                ..
            } => Some((ids.iter().map(|i| i.index()).collect(), *p)),
            _ => None,
        })
        .collect()
}

/// A base with a rifleman 7 cells from the gather cell (24, 64), where the vehicle factory lets its units out
/// (made within `gather_radius` of the cell, so the old rule counts it as arrived).
fn a_unit_beside_the_gather_cell(everyone: bool) -> (World, AiState, Vec<Own>) {
    let (world, mut s) = army_state();
    s.profile.army.gather_everyone = everyone;
    let mut own = base(&world);
    own.push(soldier(30, 20, 71));
    (world, s, own)
}

#[test]
fn with_gather_everyone_a_unit_made_within_the_radius_is_sent_to_the_gather_cell_and_without_it_is_not()
 {
    // Off (the old rule): 7 cells is within the radius of 8, so the unit counts as arrived and no order is sent.
    let (world, mut s, own) = a_unit_beside_the_gather_cell(false);
    let out = army_turn(&world, &mut s, &observation(&world, 3000, own));
    assert!(moves(&out).is_empty(), "{out:?}");
    // On: it gets one `Move` to the gather cell, and no other unit does.
    let (world, mut s, own) = a_unit_beside_the_gather_cell(true);
    let out = army_turn(&world, &mut s, &observation(&world, 3000, own.clone()));
    assert_eq!(moves(&out), [(vec![30], middle(gather()))], "{out:?}");
    // At the cell (idle, within the radius) it is not sent again, however many turns pass.
    let mut at_cell = own;
    at_cell.last_mut().unwrap().cell = gather();
    for tick in [3040, 3080, 3400, 4000] {
        let out = army_turn(&world, &mut s, &observation(&world, tick, at_cell.clone()));
        assert!(moves(&out).is_empty(), "tick {tick}: {out:?}");
    }
}

#[test]
fn with_gather_everyone_a_unit_counts_as_gathered_only_after_it_was_sent() {
    let gathered_ids = |world: &World, s: &AiState, own: Vec<Own>| -> Vec<u32> {
        let obs = observation(world, 3000, own);
        ids(&army::gathered(s, &obs, &Lens::new(world, P0), gather()))
    };
    // Off: standing within the radius is enough.
    let (world, s, own) = a_unit_beside_the_gather_cell(false);
    assert_eq!(gathered_ids(&world, &s, own), [30]);
    // On: not before it was sent (the wave must not leave with a unit that stands where the factory made it) ...
    let (world, mut s, own) = a_unit_beside_the_gather_cell(true);
    assert!(gathered_ids(&world, &s, own.clone()).is_empty());
    army_turn(&world, &mut s, &observation(&world, 3000, own.clone()));
    // ... still not while it is under way (its order is the `Move`), ...
    let mut on_its_way = own.clone();
    on_its_way.last_mut().unwrap().order = Order::Move(middle(gather()));
    assert!(gathered_ids(&world, &s, on_its_way).is_empty());
    // ... and gathered once it stands idle at the cell, however long ago it was sent.
    let mut at_cell = own;
    at_cell.last_mut().unwrap().cell = gather();
    assert_eq!(gathered_ids(&world, &s, at_cell), [30]);
}

#[test]
fn the_wave_that_launches_with_gather_everyone_waits_for_the_unit_beside_the_cell() {
    // Six riflemen at the cell and a seventh made beside it, `attack_value` set at seven: with the old rule the
    // seventh counts at once and the strike launches with all seven; with the rule on it launches only after
    // the seventh has been sent and stands at the cell, so the wave starts from one place.
    let run = |everyone: bool| {
        let (world, mut s, mut own) = a_unit_beside_the_gather_cell(everyone);
        s.profile.army.attack_value = (7 * rifleman_cost(&world)) as u32;
        own.extend(gathered_soldiers(6));
        let first = army_turn(&world, &mut s, &observation(&world, 3000, own.clone()));
        let launched_first = s.attacks_launched;
        // The seventh arrives.
        own.iter_mut()
            .find(|o| o.id == EntityId::new(30, 0))
            .unwrap()
            .cell = gather();
        army_turn(&world, &mut s, &observation(&world, 3040, own));
        (launched_first, s.attacks_launched, moves(&first).len())
    };
    assert_eq!(
        run(false),
        (1, 1, 0),
        "old rule: the first turn launches with seven"
    );
    assert_eq!(
        run(true),
        (0, 1, 1),
        "new rule: one turn later, after the Move"
    );
}

// ---- fix round 1: off means the old behaviour --------------------------------------------------------------------

#[test]
fn with_the_numbers_of_wp9_2a_off_a_long_list_goes_as_one_command() {
    // The frozen profile (every number of WP9.2a 0): 25 gathered units march in one command, as before WP9.2a,
    // although the list is longer than `gather_group` (19).
    let (_, s, out, _) = launched(25, 1, |a| {
        assert!(!a.groups_on());
        assert_eq!(a.gather_group, 19);
    });
    assert_eq!(s.attacks_launched, 1);
    let sizes: Vec<usize> = attack_moves(&out).iter().map(|m| m.0.len()).collect();
    assert_eq!(sizes, [25], "{out:?}");
}

#[test]
fn attack_value_zero_with_the_jitter_off_launches_as_before() {
    // Before WP9.2a the trigger was `value >= attack_value`: 0 is always met (a profile file cannot write 0,
    // the check asks for 1 or more; a profile made in code can). With the jitter off it still is; with the
    // jitter on the scaled value is at least 1.
    let (_, mut s) = army_state();
    s.profile.army.attack_value = 0;
    s.profile.army.max_wait = 1_000_000;
    let at = Tick(u64::from(s.profile.army.first_attack_tick));
    assert!(army::attack_due(&s, at, 0, 1));
    s.profile.army.timing_jitter_permille = 100;
    s.jitter = Some(0);
    assert!(!army::attack_due(&s, at, 0, 1));
    assert!(army::attack_due(&s, at, 1, 1));
}

// ---- fix round 1: the survivors of an attack that ended all go home --------------------------------------------

#[test]
fn every_survivor_of_an_ended_attack_is_sent_home_over_several_turns() {
    // 12 units out, commands of 2 ids, 4 commands a turn: the end of the attack can send only 8 home in its
    // turn. The other 4 stay in a Returning group and get their `Move` home at the next turn; then the group is
    // gone. Before the fix they kept their `AttackMove` on the old target, in no group.
    let (world, mut s, _, own) = launched(12, 1, |a| {
        a.defend_ratio_permille = 1500;
        a.gather_group = 2;
    });
    assert_eq!(s.groups.len(), 1);
    let goal = s.groups[0].goal;
    // Everyone is far from the target and marching; the patience runs out.
    let marching: Vec<Own> = own
        .iter()
        .map(|o| {
            let mut o = o.clone();
            if o.armed {
                o.order = Order::AttackMove(middle(goal));
                o.cell = Cell::new(40, 50);
            }
            o
        })
        .collect();
    let late = 3000 + u64::from(s.profile.army.attack_patience) + 40;
    let out = army_turn(&world, &mut s, &observation(&world, late, marching.clone()));
    let home_moves = |out: &[Command]| -> Vec<u32> {
        out.iter()
            .filter_map(|c| match c {
                Command::Order {
                    ids,
                    order: Order::Move(_),
                    ..
                } => Some(ids.iter().map(|i| i.index()).collect::<Vec<_>>()),
                _ => None,
            })
            .flatten()
            .collect()
    };
    let first = home_moves(&out);
    assert_eq!(first, (20..28).collect::<Vec<_>>(), "{out:?}");
    assert_eq!(s.groups.len(), 1);
    assert_eq!(s.groups[0].stage, GroupStage::Returning);
    assert_eq!(ids(&s.groups[0].recalled), [28, 29, 30, 31]);
    check_groups(&s, late);
    let out = army_turn(&world, &mut s, &observation(&world, late + 40, marching));
    assert_eq!(home_moves(&out), [28, 29, 30, 31], "{out:?}");
    assert!(
        s.groups.is_empty(),
        "the Returning group is gone once all are sent"
    );
}

// ---- fix round 1: a long run with a recall and a defence call, and no lost unit --------------------------------

/// What [`watch_groups`] saw over a run.
#[derive(Default)]
struct Watched {
    /// A defence call (a threat) while a group was out.
    raid_while_out: bool,
    /// A group out was called back (stage Returning with members to defend).
    recall: bool,
    /// The groups out at the last look: id to (goal, staging).
    out: BTreeMap<u32, (Cell, Option<Cell>)>,
    /// The cells of groups that ended, and when.
    ended: Vec<(Cell, u64)>,
}

/// How long after its group ended a unit may still carry its old attack order: the army turns that send the
/// survivors home (four commands a turn, a turn every 10 ticks or so), with room to spare.
const LOST_GRACE: u64 = 600;

/// Checks the groups of `st` at `tick` ([`check_groups`]) and that no army unit is lost: a live army unit of
/// the player in no group whose order is still an `AttackMove` onto the goal or staging cell of a group that
/// ended more than [`LOST_GRACE`] ticks ago.
fn watch_groups(world: &World, st: &AiState, tick: u64, w: &mut Watched) {
    check_groups(st, tick);
    let out: BTreeMap<u32, (Cell, Option<Cell>)> = st
        .groups
        .iter()
        .filter(|g| g.stage != GroupStage::Returning)
        .map(|g| (g.id, (g.goal, g.staging)))
        .collect();
    for (id, (goal, staging)) in &w.out {
        if !out.contains_key(id) {
            w.ended.push((*goal, tick));
            if let Some(c) = staging {
                w.ended.push((*c, tick));
            }
        }
    }
    // Called back at this look: a group that was out is Returning now.
    let recalled_now = st
        .groups
        .iter()
        .any(|g| g.stage == GroupStage::Returning && w.out.contains_key(&g.id));
    w.recall |= recalled_now;
    if st.threat.is_some() && (!out.is_empty() || recalled_now) {
        w.raid_while_out = true;
    }
    w.out = out;
    let obs = Observation::build(world, st.player, &BTreeMap::new());
    for o in obs.own.iter().filter(|o| o.armed && o.mobile) {
        if st
            .groups
            .iter()
            .any(|g| g.members.binary_search(&o.id).is_ok())
        {
            continue;
        }
        if let Order::AttackMove(p) = o.order {
            for (c, at) in &w.ended {
                assert!(
                    !(p == middle(*c) && tick > at + LOST_GRACE),
                    "unit {:?} of player {:?} is lost at tick {tick}: in no group, still on its way to {c:?}, whose group ended at {at}",
                    o.id,
                    st.player
                );
            }
        }
    }
}

#[test]
fn a_raid_on_the_centre_while_the_strike_is_out_recalls_it_defends_and_loses_no_unit() {
    // `ai_raid_guard` with the shipped army numbers (guard 0, staging patience 1800, jitter 0), and the two
    // raiders sent at the construction centre (slot 0) instead of the power plant, run to 8,000 ticks and
    // watched after every tick (`every: 10` is only the checksum sample interval): the raid comes while the strike is out (a defence call), the hit on the centre calls the
    // strike back (a recall), no unit is in two groups, and no unit is lost (in no group and still on its way to
    // the old target or staging cell long after its group ended).
    let mut s = load("ai_raid_guard");
    let old = s.ais[0].state().clone();
    let mut profile = old.profile.clone();
    // The numbers of WP9.2a as shipped; the trigger stays the scenario's (attack at 800 value from tick 100).
    let trigger = profile.army;
    profile.army = sf_data::ai_profile::AiProfile::embedded().army;
    profile.army.attack_value = trigger.attack_value;
    profile.army.first_attack_tick = trigger.first_attack_tick;
    profile.army.max_wait = trigger.max_wait;
    profile.army.min_units = trigger.min_units;
    s.ais[0] = Ai::new(old.player, profile, 0xA1_0001, old.start_sites);
    let mut retargeted = 0;
    for c in &mut s.commands {
        if let sf_headless::scenario::Action::OrderAttack { target, .. } = &mut c.command {
            *target = (0, 0);
            retargeted += 1;
        }
    }
    assert_eq!(retargeted, 1);
    let mut w = Watched::default();
    let f = run_observed(
        &s,
        &RunOptions {
            ticks: 8_000,
            every: 10,
        },
        |world: &World, ais: &[Ai]| {
            watch_groups(world, ais[0].state(), world.tick().0, &mut w);
        },
    )
    .unwrap();
    assert!(w.raid_while_out, "the raid came while a group was out");
    assert!(w.recall, "the hit on the centre called the strike back");
    // The raiders are dead and the centre stands.
    let snap = f.world.snapshot();
    assert!(!snap.iter().any(|v| v.owner == P1 && v.kind == RIFLEMAN));
    assert!(snap.iter().any(|v| v.id == EntityId::new(0, 0)));
}

/// The game of `m1_duel` that `a_long_duel_with_the_shipped_numbers_loses_no_unit` plays.
const LONG_DUEL_GAME: u32 = 6;
/// The game of the same test with the shipped profile since WP9.7a: with the march patience seat 0 of game 6 no longer
/// has a reinforcement out, game 7 does (and runs the full 30,000 ticks).
const LONG_DUEL_GAME_MARCH_PATIENCE: u32 = 7;

#[test]
fn a_long_duel_with_the_shipped_numbers_loses_no_unit() {
    long_duel(LONG_DUEL_GAME_MARCH_PATIENCE, false);
}

/// The same on the game of before WP9.7a, with the fixed patience (`patience_per_cell` 0).
#[test]
fn a_long_duel_with_the_fixed_patience_loses_no_unit() {
    long_duel(LONG_DUEL_GAME, true);
}

fn long_duel(game: u32, fixed_patience: bool) {
    // Plays game 7 with the shipped patience and game 6 with the fixed one (WP9.7a, see the two constants). About game 6:
    // `m1_duel` game 6 as the tournament plays it (the file's base seed 458,758, the factions of game 6, sites
    // swapped: WP9.2a-2 moved this from game 0, in which the gathered wave no longer leaves a reinforcement out
    // before tick 33,761; in game 6 seat 0 has a strike and a reinforcement out together from tick 24,801, and
    // the tick count is chosen to cover that), both seats on the shipped profile, to 30,000 ticks or the end of
    // the game if sooner. Both seats are watched every 10 ticks with `watch_groups`: no unit in two groups and no
    // unit lost. At least one group must have gone out for each seat, and one seat must have had two groups out
    // together, so the check is not vacuous. The loss path (survivors left on the old target) is caught by
    // `every_survivor_of_an_ended_attack_is_sent_home_over_several_turns`, not here: whether this game has
    // survivors to send home is not asserted. What this run does catch is a unit in two groups, e.g. a
    // reinforcement that also lists the strike's members.
    use sf_headless::tournament::{
        factions_for, load_setup, prepare_sited, seeds_for, sites_swapped,
    };
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let setup = load_setup(&assets, &assets.join("matches/m1_duel.ron")).unwrap();
    let (world_seed, ai_seed) = seeds_for(458_758, game);
    let prepared = prepare_sited(
        &setup,
        factions_for(setup.file_factions(), game),
        sites_swapped(game),
        world_seed,
        ai_seed,
    )
    .unwrap();
    let (mut world, mut ais) = (prepared.world, prepared.ais);
    for ai in &mut ais {
        let old = ai.state().clone();
        assert_eq!(old.profile.army.patience_per_cell, 45);
        if fixed_patience {
            let mut profile = old.profile.clone();
            profile.army.patience_per_cell = 0;
            *ai = sf_ai::Ai::new(old.player, profile, ai_seed, old.start_sites);
        }
    }
    let mut watched = [Watched::default(), Watched::default()];
    let mut out = [false, false];
    // The most groups each seat had out at one time (a strike and its reinforcement make two).
    let mut most = [0usize, 0];
    // Whether each seat had a real reinforcement out (a group with `merge_into` set; `most` also counts a
    // `Returning` group, review nit of WP9.2a-2).
    let mut reinforced = [false, false];
    let mut wanted = Vec::new();
    while world.tick().0 < 30_000 {
        for ai in &mut ais {
            if ai.due(world.tick()) {
                wanted.clear();
                ai.think(&world, &mut wanted);
                for command in wanted.drain(..) {
                    world.schedule(world.tick(), ai.player(), command).unwrap();
                }
            }
        }
        world.step();
        if world.tick().0 % 10 == 0 {
            for (seat, ai) in ais.iter().enumerate() {
                let st = ai.state();
                watch_groups(&world, st, world.tick().0, &mut watched[seat]);
                out[seat] |= !st.groups.is_empty();
                most[seat] = most[seat].max(st.groups.len());
                reinforced[seat] |= st.groups.iter().any(|g| g.merge_into.is_some());
            }
        }
        if world.match_result().is_some() {
            break;
        }
    }
    println!(
        "ended at tick {}, most groups at once {most:?}, attacks {:?}",
        world.tick().0,
        ais.iter()
            .map(|a| a.state().attacks_launched)
            .collect::<Vec<_>>()
    );
    assert_eq!(out, [true, true], "a group went out for each seat");
    // WP9.2a-2 (review nit of WP9.2a): a second group, a reinforcement, went out while the strike was out. Without
    // this a later change of the profile could make the game stop covering the two-groups case and the test would
    // still pass.
    assert!(
        reinforced.iter().any(|&r| r),
        "no seat had a reinforcement out: most groups at once {most:?}"
    );
    assert!(
        ais.iter().all(|a| a.state().attacks_launched > 0),
        "each seat launched"
    );
}

// ---- WP9.3a-1, R2: the bounce ledger and the escalated trigger --------------------------------------------------

/// A state with the escalation on (`permille`, cap `max`), the base attack value 2,000, a failed strike on the ledger
/// (`bounce_value`, one bounce at tick 5,000) and the last attack at tick 1,000; `max_wait` 3,000, `min_units` 4.
fn escalated(permille: u16, max: u32, bounce_value: u64) -> AiState {
    let (_, mut s) = army_state();
    let a = &mut s.profile.army;
    a.attack_value = 2000;
    a.first_attack_tick = 0;
    a.max_wait = 3000;
    a.min_units = 4;
    a.escalate_permille = permille;
    a.attack_value_max = max;
    s.bounces = 1;
    s.bounce_value = bounce_value;
    s.bounce_tick = Tick(5000);
    s.last_attack_tick = Tick(1000);
    s
}

/// The least value that launches at tick 3,999 (before the `max_wait` fallback, which needs 4,000 with the rule off and 8,000 with it on):
/// the smallest `v` in `0..=20000` for which `attack_due` says yes.
fn least_launch_value(s: &AiState) -> u64 {
    (0..=20_000)
        .find(|&v| army::attack_due(s, Tick(3999), v, 8))
        .expect("some value launches")
}

#[test]
fn the_launch_needs_the_failed_value_plus_the_escalation_and_not_one_credit_less() {
    // 3,000 failed, 250 permille: 3,750 launches, 3,749 does not.
    let s = escalated(250, 0, 3000);
    assert_eq!(least_launch_value(&s), 3750);
    assert!(army::attack_due(&s, Tick(3999), 3751, 8));
    assert_eq!(army::need_value(&s), 3750);
    // The attack value dominates a small ledger: 500 failed, 250 permille is 625, under 2,000.
    assert_eq!(least_launch_value(&escalated(250, 0, 500)), 2000);
    // At least one credit more than the failed strike, whatever the permille: 1,000 failed at 1 permille is 1,001; 100 at 1
    // permille would be 100.1, but must be 101 (the base value is lowered to 1 so that the ledger decides).
    let mut s = escalated(1, 0, 1000);
    s.profile.army.attack_value = 1;
    assert_eq!(least_launch_value(&s), 1001);
    let mut s = escalated(1, 0, 100);
    s.profile.army.attack_value = 1;
    assert_eq!(least_launch_value(&s), 101);
    // Nothing failed yet: the ledger is not read, even with a value on it.
    let mut s = escalated(250, 0, 3000);
    s.bounces = 0;
    assert_eq!(least_launch_value(&s), 2000);
    // The rule off: the ledger is not read.
    assert_eq!(least_launch_value(&escalated(0, 0, 3000)), 2000);
}

#[test]
fn the_cap_stops_the_growth_and_a_launch_at_the_cap_is_always_possible() {
    // 7,000 failed, 250 permille is 8,750; the cap 8,000 makes it 8,000 (one credit less does not launch).
    let s = escalated(250, 8000, 7000);
    assert_eq!(least_launch_value(&s), 8000);
    // A failed strike already above the cap: the need is the cap, so the AI never waits for more than it can gather.
    assert_eq!(least_launch_value(&escalated(250, 8000, 20_000)), 8000);
    // Without the cap it keeps growing.
    assert_eq!(least_launch_value(&escalated(250, 0, 7000)), 8750);
    // The cap is read only with the rule on.
    assert_eq!(least_launch_value(&escalated(0, 8000, 7000)), 2000);
}

#[test]
fn the_max_wait_fallback_counts_from_the_failed_strike_when_that_is_later() {
    // The last attack at 1,000, the failed strike ended at 5,000, `max_wait` 3,000: a value of 1 launches at 8,000, not 4,000.
    let s = escalated(250, 0, 3000);
    assert!(!army::attack_due(&s, Tick(7999), 1, 8));
    assert!(army::attack_due(&s, Tick(8000), 1, 8));
    // Still needs `min_units` (4).
    assert!(!army::attack_due(&s, Tick(8000), 1, 3));
    assert!(army::attack_due(&s, Tick(8000), 1, 4));
    // The rule off: the time counts from the last attack, as before.
    let off = escalated(0, 0, 3000);
    assert!(army::attack_due(&off, Tick(4000), 1, 8));
    assert!(!army::attack_due(&off, Tick(3999), 1, 8));
    // A failed strike before the last attack does not delay it (cannot happen in a run, but the later of the two counts).
    let mut early = escalated(250, 0, 3000);
    early.bounce_tick = Tick(500);
    assert!(army::attack_due(&early, Tick(4000), 1, 8));
    assert!(!army::attack_due(&early, Tick(3999), 1, 8));
}

/// A strike of six riflemen out (launched at 3,000 with the attack value at six), `permille` escalation; the world and the
/// own units.
fn strike_out(permille: u16) -> (World, AiState, Vec<Own>) {
    let (world, s, _, own) = launched(6, 6, |a| a.escalate_permille = permille);
    assert_eq!(s.groups.len(), 1);
    assert_eq!(s.groups[0].launch_value, 6 * rifleman_cost(&world));
    (world, s, own)
}

#[test]
fn a_strike_that_runs_out_of_patience_is_a_bounce_recorded_once() {
    let (world, mut s, own) = strike_out(250);
    let c = rifleman_cost(&world);
    let patience = u64::from(s.profile.army.attack_patience);
    // Before the patience is out nothing is recorded.
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3000 + patience - 40, own.clone()),
    );
    assert_eq!(s.bounces, 0);
    // At the turn it runs out: one bounce, with the value the strike was launched with, at that tick.
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3000 + patience, own.clone()),
    );
    assert_eq!(
        (s.bounces, s.bounce_value, s.bounce_tick),
        (1, 6 * c, Tick(3000 + patience))
    );
    // The turns after it (the survivors are on their way home) record nothing more.
    for k in 1..4 {
        army_turn(
            &world,
            &mut s,
            &observation(&world, 3000 + patience + 40 * k, own.clone()),
        );
    }
    assert_eq!((s.bounces, s.bounce_tick), (1, Tick(3000 + patience)));
}

#[test]
fn a_strike_whose_members_are_all_dead_is_a_bounce_recorded_once() {
    let (world, mut s, own) = strike_out(250);
    let c = rifleman_cost(&world);
    // Everybody of the strike is gone from the observation (the base stays).
    let base_only = base(&world);
    let _ = own;
    army_turn(
        &world,
        &mut s,
        &observation(&world, 3400, base_only.clone()),
    );
    assert_eq!(
        (s.bounces, s.bounce_value, s.bounce_tick),
        (1, 6 * c, Tick(3400))
    );
    assert!(s.groups.is_empty());
    for k in 1..4 {
        army_turn(
            &world,
            &mut s,
            &observation(&world, 3400 + 40 * k, base_only.clone()),
        );
    }
    assert_eq!((s.bounces, s.bounce_tick), (1, Tick(3400)));
}

#[test]
fn with_the_rule_off_nothing_is_recorded_and_the_ledger_is_not_read_or_hashed() {
    let (world, mut s, own) = strike_out(0);
    let patience = u64::from(s.profile.army.attack_patience);
    let before = s.digest();
    army_turn(&world, &mut s, &observation(&world, 3000 + patience, own));
    assert_eq!((s.bounces, s.bounce_value, s.bounce_tick), (0, 0, Tick(0)));
    // A ledger put on it by hand changes neither the trigger nor the digest.
    let mut t = s.clone();
    t.bounces = 3;
    t.bounce_value = 9999;
    t.bounce_tick = Tick(4242);
    assert_eq!(t.digest(), s.digest());
    assert_ne!(before, s.digest(), "the strike ended: the state moved");
    // And the trigger does not read it: a state with a ledger on it launches exactly where one without does.
    let (_, mut f, _) = strike_out(0);
    let fresh = army::attack_due(&f, Tick(9000), 2000, 8);
    f.bounces = 3;
    f.bounce_value = 1_000_000;
    assert_eq!(army::attack_due(&f, Tick(9000), 2000, 8), fresh);
}

#[test]
fn a_target_that_is_gone_ends_the_strike_without_a_bounce_and_clears_the_ledger() {
    let (world, mut s, own) = strike_out(250);
    // Two earlier failures on the ledger; then the enemy's start site is seen empty and nothing else of it is known.
    s.bounces = 2;
    s.bounce_value = 5000;
    s.bounce_tick = Tick(2500);
    s.sites_cleared = vec![P1];
    s.known_structures.clear();
    assert!(army::target(&s, &Lens::new(&world, P0), gather()).is_none());
    army_turn(&world, &mut s, &observation(&world, 3040, own));
    assert!(s.groups.is_empty() || s.groups.iter().all(|g| g.stage == GroupStage::Returning));
    assert_eq!((s.bounces, s.bounce_value, s.bounce_tick), (0, 0, Tick(0)));
    // The same when every member is dead and the target is gone too.
    let (world, mut s, _) = strike_out(250);
    s.bounces = 2;
    s.bounce_value = 5000;
    s.bounce_tick = Tick(2500);
    s.sites_cleared = vec![P1];
    s.known_structures.clear();
    army_turn(&world, &mut s, &observation(&world, 3040, base(&world)));
    assert_eq!((s.bounces, s.bounce_value, s.bounce_tick), (0, 0, Tick(0)));
}

#[test]
fn a_recall_by_a_hit_on_the_centre_is_no_bounce() {
    let (world, mut s, own) = strike_out(250);
    // The centre (slot 0) is hit: every group out is called back (stage Returning).
    watch(&world, &mut s, &observation(&world, 3010, own.clone()));
    let mut centre = own.clone();
    centre[0].hp = 10;
    watch(&world, &mut s, &observation(&world, 3020, centre.clone()));
    assert_eq!(s.groups[0].stage, GroupStage::Returning);
    // Later turns, whether the recalled members live or die, record nothing.
    army_turn(&world, &mut s, &observation(&world, 3040, centre));
    assert_eq!(s.bounces, 0);
    army_turn(&world, &mut s, &observation(&world, 3080, base(&world)));
    assert_eq!((s.bounces, s.bounce_value, s.bounce_tick), (0, 0, Tick(0)));
}

#[test]
fn the_escalated_trigger_holds_a_gathered_wave_back_that_the_old_rule_would_send() {
    // The wiring in the army turn: six riflemen are gathered (worth 6 c), the failed strike was 5 c, 500 permille makes the need
    // 7.5 c; the old rule (trigger 6 c) launches, the escalated one waits.
    let run = |permille: u16| {
        let (world, mut s) = army_state();
        let c = rifleman_cost(&world);
        s.profile.army.attack_value = (6 * c) as u32;
        s.profile.army.escalate_permille = permille;
        s.bounces = 1;
        s.bounce_value = 5 * c;
        s.bounce_tick = Tick(2900);
        let mut own = base(&world);
        own.extend(gathered_soldiers(6));
        army_turn(&world, &mut s, &observation(&world, 3000, own));
        s.attacks_launched
    };
    assert_eq!(run(0), 1);
    assert_eq!(run(500), 0);
}

// ---- WP9.3a-1: a hit on an own harvester is a threat -------------------------------------------------------------

/// A state with the harvester threat on, the base and six riflemen gathered (ids 20 to 25), the observation of tick 3,000 taken
/// (`watch`ed once, so that the hit points are known); returns the world, the state and the own units.
fn harvest_state() -> (World, AiState, Vec<Own>) {
    let (world, mut s) = army_state();
    s.profile.army.harvester_threat = true;
    s.profile.army.attack_value = 1_000_000;
    let mut own = base(&world);
    own.extend(gathered_soldiers(6));
    watch(&world, &mut s, &observation(&world, 3000, own.clone()));
    (world, s, own)
}

/// `own` with the hit points of the unit `id` set to `hp`.
fn hurt(own: &[Own], id: u32, hp: u32) -> Vec<Own> {
    let mut v = own.to_vec();
    v.iter_mut().find(|o| o.id.index() == id).unwrap().hp = hp;
    v
}

#[test]
fn a_hit_on_an_own_harvester_is_a_threat_at_the_cell_of_the_nearest_armed_enemy_seen() {
    let (world, mut s, own) = harvest_state();
    assert_eq!(s.threat, None);
    // Harvester 10 loses hit points; two raiders are seen, the nearer one to the harvester at (15, 80) wins.
    let mut o = observation(&world, 3010, hurt(&own, 10, 60));
    o.visible = vec![seen_raider(60, 30, 80, true), seen_raider(61, 19, 81, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.threat, Some((Cell::new(19, 81), Tick(3010))));
    assert_eq!(s.defend_since, Some(Tick(3010)));
    assert_eq!(s.directive.posture, sf_ai::state::Posture::Defend);
    assert_eq!(s.directive.target, Some(Cell::new(19, 81)));
}

#[test]
fn a_harvester_that_is_gone_is_a_hit_too() {
    let (world, mut s, own) = harvest_state();
    let mut gone = own.clone();
    gone.retain(|o| o.id.index() != 10);
    let mut o = observation(&world, 3010, gone);
    o.visible = vec![seen_raider(60, 17, 80, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.threat, Some((Cell::new(17, 80), Tick(3010))));
}

#[test]
fn a_hit_on_a_unit_that_is_no_harvester_is_not_a_threat() {
    let (world, mut s, own) = harvest_state();
    // A rifleman at home loses hit points, another one dies: nothing is defended.
    let mut o = observation(&world, 3010, hurt(&own, 20, 40));
    o.visible = vec![seen_raider(60, 22, 64, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.threat, None);
    let mut dead = own.clone();
    dead.retain(|o| o.id.index() != 21);
    let mut o = observation(&world, 3020, dead);
    o.visible = vec![seen_raider(60, 22, 64, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.threat, None);
    assert_eq!(s.directive.posture, sf_ai::state::Posture::Gather);
}

#[test]
fn with_the_switch_off_a_hit_on_a_harvester_is_nothing() {
    let (world, mut s) = army_state();
    s.profile.army.attack_value = 1_000_000;
    let mut own = base(&world);
    own.extend(gathered_soldiers(6));
    assert!(!s.profile.army.harvester_threat);
    watch(&world, &mut s, &observation(&world, 3000, own.clone()));
    let mut o = observation(&world, 3010, hurt(&own, 10, 60));
    o.visible = vec![seen_raider(60, 19, 81, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.threat, None);
    assert!(
        s.harv_seen.is_empty(),
        "nothing is remembered with the switch off"
    );
}

#[test]
fn a_harvester_being_shot_raises_one_threat_per_defend_ticks_and_not_one_per_think() {
    let (world, mut s, own) = harvest_state();
    let d = u64::from(s.profile.army.defend_ticks);
    let raider = vec![seen_raider(60, 19, 81, true)];
    let hit = |tick: u64, hp: u32| {
        let mut o = observation(&world, tick, hurt(&own, 10, hp));
        o.visible = raider.clone();
        o
    };
    // The first hit raises the threat.
    watch(&world, &mut s, &hit(3010, 90));
    assert_eq!(s.threat, Some((Cell::new(19, 81), Tick(3010))));
    // The harvester keeps losing hit points every think: the threat stays the one of 3,010 (no new tick, no new call).
    for k in 1..d / 10 {
        watch(&world, &mut s, &hit(3010 + 10 * k, 90 - k as u32));
        assert_eq!(s.threat, Some((Cell::new(19, 81), Tick(3010))), "think {k}");
    }
    // `defend_ticks` after the call it is over (the hit of that very think does not renew it).
    watch(&world, &mut s, &hit(3010 + d, 10));
    assert_eq!(s.threat, None);
    // The next hit raises a new one.
    watch(&world, &mut s, &hit(3020 + d, 5));
    assert_eq!(s.threat, Some((Cell::new(19, 81), Tick(3020 + d))));
}

#[test]
fn a_structure_hit_in_the_same_think_comes_first() {
    let (world, mut s, own) = harvest_state();
    // Plant (slot 1) and harvester hit in the same think: the structure's threat cell is used.
    let mut hit = hurt(&own, 10, 60);
    hit[1].hp = 900;
    let mut o = observation(&world, 3010, hit);
    o.visible = vec![seen_raider(60, 20, 62, true), seen_raider(61, 19, 81, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.threat, Some((Cell::new(20, 62), Tick(3010))));
}

#[test]
fn the_harvester_threat_calls_the_units_at_home_to_the_raider() {
    let (world, mut s, own) = harvest_state();
    s.profile.army.defend_ratio_permille = 1500;
    let mut o = observation(&world, 3010, hurt(&own, 10, 60));
    o.visible = vec![seen_raider(60, 19, 81, true)];
    watch(&world, &mut s, &o);
    let out = army_turn(&world, &mut s, &o);
    let moves = attack_moves(&out);
    assert_eq!(moves.len(), 1, "{out:?}");
    assert_eq!(moves[0].1, middle(Cell::new(19, 81)));
    // One raider worth c, ratio 1500: units worth 1.5 c, two riflemen, the two nearest to the raider.
    assert_eq!(moves[0].0.len(), 2, "{moves:?}");
    // No structure was hit: every structure is whole.
    assert!(
        own.iter()
            .filter(|o| o.footprint.is_some())
            .all(|o| o.hp == 1000)
    );
}

#[test]
fn a_hit_on_a_soldier_at_home_is_a_threat_and_calls_the_others_to_the_attacker() {
    let (world, mut s) = army_state();
    s.profile.army.unit_threat = true;
    s.profile.army.attack_value = 1_000_000;
    let mut own = base(&world);
    own.extend(gathered_soldiers(6));
    watch(&world, &mut s, &observation(&world, 3000, own.clone()));
    let mut o = observation(&world, 3010, hurt(&own, 20, 40));
    o.visible = vec![seen_raider(60, 22, 64, true)];
    watch(&world, &mut s, &o);
    assert_eq!(s.threat, Some((Cell::new(22, 64), Tick(3010))));
    let moves = attack_moves(&army_turn(&world, &mut s, &o));
    assert_eq!(moves.len(), 1, "{moves:?}");
    assert_eq!(moves[0].1, middle(Cell::new(22, 64)));
}

#[test]
fn a_soldier_that_dies_at_home_is_a_hit_and_one_far_from_home_is_not() {
    let run = |cell: (u32, u32)| {
        let (world, mut s) = army_state();
        s.profile.army.unit_threat = true;
        s.profile.army.attack_value = 1_000_000;
        let mut own = base(&world);
        own.extend(gathered_soldiers(6));
        own.iter_mut().find(|o| o.id.index() == 20).unwrap().cell = Cell::new(cell.0, cell.1);
        watch(&world, &mut s, &observation(&world, 3000, own.clone()));
        own.retain(|o| o.id.index() != 20);
        watch(&world, &mut s, &observation(&world, 3010, own));
        s.threat.is_some()
    };
    let at = gathered_soldiers(1)[0].cell;
    assert!(run((at.x, at.y)));
    assert!(!run((90, 10)));
}

#[test]
fn a_raider_that_is_not_seen_changes_nothing_until_it_is() {
    // The twin of the fence tests: two worlds that differ only by a raider of player 1 in the far corner, out of sight. The AI's
    // observations are equal; the same hit on a harvester gives the same state in both; the threat cell is beside the harvester, facing
    // the gather cell. The same hit with the raider put in sight gives its cell.
    let build = |hidden: bool| {
        let mut sc = load("ai_vs_passive");
        if hidden {
            sc.commands.push(sf_headless::scenario::TimedCommand {
                tick: 0,
                player: 1,
                command: sf_headless::scenario::Action::SpawnUnit {
                    kind: 12,
                    owner: 1,
                    cell: (90, 90),
                },
            });
        }
        let f = go(&sc, 5);
        let mut s = f.ais[0].state().clone();
        s.gather = Some(gather());
        s.profile.scout = None;
        s.profile.army.harvester_threat = true;
        (*f.world, s)
    };
    let (wa, mut sa) = build(true);
    let (wb, mut sb) = build(false);
    let mut oa = observation(&wa, 3000, {
        let mut o = base(&wa);
        o.extend(gathered_soldiers(4));
        o
    });
    let mut ob = oa.clone();
    // The real observations of the two worlds have the same entities in sight.
    let real_a = Observation::build(&wa, P0, &BTreeMap::new());
    let real_b = Observation::build(&wb, P0, &BTreeMap::new());
    assert_eq!(
        real_a.visible, real_b.visible,
        "the hidden raider is not seen"
    );
    oa.visible = real_a.visible.clone();
    ob.visible = real_b.visible.clone();
    watch(&wa, &mut sa, &oa);
    watch(&wb, &mut sb, &ob);
    let mut ha = oa.clone();
    ha.tick = Tick(3010);
    ha.own.iter_mut().find(|o| o.id.index() == 10).unwrap().hp = 50;
    let mut hb = ob.clone();
    hb.tick = Tick(3010);
    hb.own.iter_mut().find(|o| o.id.index() == 10).unwrap().hp = 50;
    watch(&wa, &mut sa, &ha);
    watch(&wb, &mut sb, &hb);
    assert!(sa.threat.is_some());
    assert_eq!(sa.threat, sb.threat);
    assert_eq!(sa.digest(), sb.digest());
    // With the raider in sight the threat cell is its cell.
    let (wc, mut sc) = build(false);
    let mut oc = ob.clone();
    watch(&wc, &mut sc, &oc);
    oc.tick = Tick(3010);
    oc.own.iter_mut().find(|o| o.id.index() == 10).unwrap().hp = 50;
    oc.visible = vec![seen_raider(60, 19, 81, true)];
    watch(&wc, &mut sc, &oc);
    assert_eq!(sc.threat.unwrap().0, Cell::new(19, 81));
    assert_ne!(sc.threat, sb.threat);
}

// ---- WP9.3e-1: the formation march and the staging search ---------------------------------------------------------

/// The orders of the `Order` commands in `out`: ids (indexes) and the order.
fn orders(out: &[Command]) -> Vec<(Vec<u32>, Order)> {
    out.iter()
        .filter_map(|c| match c {
            Command::Order { ids, order, .. } => {
                Some((ids.iter().map(|i| i.index()).collect(), *order))
            }
            _ => None,
        })
        .collect()
}

/// The launch of `n` riflemen with staging on (distance 14, patience 600) and the formation march with the break
/// radius `radius` (0: off). Returns the world, the state after the launch turn, the launch turn's commands, the own
/// units and the staging cell.
fn marching(n: u32, radius: u8) -> (World, AiState, Vec<Command>, Vec<Own>, Cell) {
    let (world, s, out, own) = launched(n, 1, |a| {
        a.stage_distance = 14;
        a.stage_patience = 600;
        a.march_break_radius = radius;
    });
    let stage = s.groups[0].staging.expect("a staging cell");
    (world, s, out, own, stage)
}

/// `own` with the first member of the strike at `near` and the other members further away, all on a `Move` to the
/// staging cell.
fn on_the_move(own: &[Own], members: &[EntityId], stage: Cell, near: Cell) -> Vec<Own> {
    own.iter()
        .cloned()
        .map(|mut o| {
            if let Some(i) = members.iter().position(|&m| m == o.id) {
                o.cell = if i == 0 {
                    near
                } else {
                    Cell::new(30, 60 + i as u32)
                };
                o.order = Order::Move(middle(stage));
            }
            o
        })
        .collect()
}

/// One army turn at `tick` on `own` with `seen` in `obs.visible`; returns the state after it and the commands.
fn turn_seeing(
    world: &World,
    s0: &AiState,
    tick: u64,
    own: Vec<Own>,
    seen: Vec<Seen>,
) -> (AiState, Vec<Command>) {
    let mut s = s0.clone();
    let mut obs = observation(world, tick, own);
    obs.visible = seen;
    let out = army_turn(world, &mut s, &obs);
    (s, out)
}

#[test]
fn the_staging_leg_is_one_move_with_the_march_on_and_an_attack_move_with_it_off() {
    let (_, s, out, _, stage) = marching(6, 8);
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    let sent = orders(&out);
    assert_eq!(sent.len(), 1, "{out:?}");
    assert_eq!(sent[0].0.len(), 6);
    assert_eq!(sent[0].1, Order::Move(middle(stage)), "{out:?}");
    let (_, _, out, _, stage) = marching(6, 0);
    let sent = orders(&out);
    assert_eq!(sent.len(), 1, "{out:?}");
    assert_eq!(sent[0].1, Order::AttackMove(middle(stage)), "{out:?}");
}

#[test]
fn the_group_breaks_to_the_attack_move_at_exactly_the_radius_and_not_one_cell_further() {
    let (world, s0, _, own, stage) = marching(6, 8);
    let members = s0.groups[0].members.clone();
    let walking = on_the_move(&own, &members, stage, Cell::new(40, 50));
    let goal = s0.groups[0].goal;
    // An enemy 8 cells from the first member (Chebyshev): the radius counts. Every member is on a `Move`, so all
    // six are given the `AttackMove` on the goal, in one command, and the stage is Advancing from now on.
    let (s, out) = turn_seeing(
        &world,
        &s0,
        3040,
        walking.clone(),
        vec![seen_raider(90, 48, 44, true)],
    );
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    assert_eq!(s.groups[0].since, Tick(3040));
    let sent = orders(&out);
    assert_eq!(sent.len(), 1, "{out:?}");
    assert_eq!(sent[0].0.len(), 6);
    assert_eq!(sent[0].1, Order::AttackMove(middle(goal)));
    // One cell further (9): nothing happens, the group stays on its `Move`.
    let (s, out) = turn_seeing(
        &world,
        &s0,
        3040,
        walking.clone(),
        vec![seen_raider(90, 49, 44, true)],
    );
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    assert!(out.is_empty(), "{out:?}");
    // Distance counts on the larger axis, not the sum: 8 east and 8 south is still 8.
    let (s, _) = turn_seeing(
        &world,
        &s0,
        3040,
        walking.clone(),
        vec![seen_raider(90, 48, 58, true)],
    );
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    // An own unit in `visible` is no enemy.
    let mut mine = seen_raider(90, 41, 50, true);
    mine.owner = P0;
    let (s, out) = turn_seeing(&world, &s0, 3040, walking, vec![mine]);
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn a_unit_still_on_the_move_is_ordered_on_once_after_the_break_and_not_again() {
    let (world, s0, _, own, stage) = marching(6, 8);
    let members = s0.groups[0].members.clone();
    let walking = on_the_move(&own, &members, stage, Cell::new(40, 50));
    let raider = vec![seen_raider(90, 44, 50, true)];
    let (s1, out) = turn_seeing(&world, &s0, 3040, walking.clone(), raider.clone());
    assert_eq!(orders(&out).len(), 1, "{out:?}");
    // The next turn the observation still shows them on the `Move` (the order has not been carried out yet): the
    // order sent at the break is later than the group's `since`, so nothing is sent again.
    let (s2, out) = turn_seeing(&world, &s1, 3080, walking.clone(), raider.clone());
    assert!(out.is_empty(), "{out:?}");
    assert_eq!(s2.groups[0].stage, GroupStage::Advancing);
    // A unit that is on an `AttackMove` is left alone as ever.
    let marching_on: Vec<Own> = walking
        .iter()
        .cloned()
        .map(|mut o| {
            if members.contains(&o.id) {
                o.order = Order::AttackMove(middle(s1.groups[0].goal));
            }
            o
        })
        .collect();
    let (_, out) = turn_seeing(&world, &s1, 3200, marching_on, raider);
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn with_the_march_off_an_enemy_beside_the_group_changes_nothing() {
    let (world, s0, _, own, stage) = marching(6, 0);
    let members = s0.groups[0].members.clone();
    let walking: Vec<Own> = on_the_move(&own, &members, stage, Cell::new(40, 50))
        .into_iter()
        .map(|mut o| {
            if members.contains(&o.id) {
                o.order = Order::AttackMove(middle(stage));
            }
            o
        })
        .collect();
    let (s, out) = turn_seeing(
        &world,
        &s0,
        3040,
        walking.clone(),
        vec![seen_raider(90, 41, 50, true)],
    );
    let (c, out_c) = turn_seeing(&world, &s0, 3040, walking, Vec::new());
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    assert!(out.is_empty());
    assert_eq!(out, out_c);
    assert_eq!(s.digest(), c.digest());
}

#[test]
fn the_group_that_leaves_the_staging_cell_on_its_own_is_ordered_on_from_its_move() {
    // No enemy in sight: the patience (600 ticks) ends the staging with some members still on the `Move`; they get
    // the `AttackMove` on the goal at that turn, once.
    let (world, s0, _, own, stage) = marching(6, 8);
    let members = s0.groups[0].members.clone();
    let walking = on_the_move(&own, &members, stage, Cell::new(40, 50));
    let (s, out) = turn_seeing(&world, &s0, 3599, walking.clone(), Vec::new());
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    assert!(out.is_empty(), "{out:?}");
    let (s, out) = turn_seeing(&world, &s0, 3600, walking, Vec::new());
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    let sent = orders(&out);
    assert_eq!(sent.len(), 1, "{out:?}");
    assert_eq!(sent[0].1, Order::AttackMove(middle(s.groups[0].goal)));
}

/// The cell the search finds for the lake case: line index 15 of 47, six cells back from the point (the lake runs on to
/// index 30 toward the target, nine cells); pinned so that a change of the search order shows.
const SEARCH_CELL_SW: (u32, u32) = (39, 50);

#[test]
fn the_staging_search_finds_open_ground_on_the_line_where_the_lake_is() {
    let (world, mut s) = army_state();
    let lens = Lens::new(&world, P0);
    // The south-west site to the north-east start, 26 cells short: the point (45, 44) lies in the central lake and so
    // do the three rings round it.
    let target = Cell::new(71, 18);
    s.profile.army.stage_distance = 26;
    assert!(!lens.ground(Cell::new(45, 44)));
    assert_eq!(army::staging_cell(&s, &lens, gather(), target), None);
    s.profile.army.stage_search = true;
    let cell = army::staging_cell(&s, &lens, gather(), target).expect("a cell on the line");
    assert!(lens.ground(cell));
    // On the line (the integer line of the rule).
    let on_line = (0..=47i64)
        .any(|i| (24 + 47 * i / 47, 64 - 46 * i / 47) == (i64::from(cell.x), i64::from(cell.y)));
    assert!(on_line, "{cell:?}");
    assert_eq!((cell.x, cell.y), SEARCH_CELL_SW, "pinned");
    // The nearest: the point is index 21 of 47 on that line and no index within five of it, either way, is ground.
    let at = |i: i64| Cell::new((24 + 47 * i / 47) as u32, (64 - 46 * i / 47) as u32);
    assert!((16..=26).all(|i| !lens.ground(at(i))));
    assert!(lens.ground(at(15)));
    // A target that is no further than the distance still gets no cell, search or not.
    assert_eq!(
        army::staging_cell(&s, &lens, gather(), Cell::new(24 + 26, 64)),
        None
    );
}

#[test]
fn the_search_changes_nothing_where_the_old_rule_finds_a_cell() {
    let (world, mut s) = army_state();
    let lens = Lens::new(&world, P0);
    s.profile.army.stage_distance = 14;
    let target = Cell::new(72, 17);
    let before = army::staging_cell(&s, &lens, gather(), target);
    s.profile.army.stage_search = true;
    assert_eq!(army::staging_cell(&s, &lens, gather(), target), before);
    // The north-east site (68, 28) to the south-west start, 26 short: the point is in the lake but ring 3 has ground.
    s.profile.army.stage_distance = 26;
    let ne = Cell::new(68, 28);
    let sw = Cell::new(16, 67);
    s.profile.army.stage_search = false;
    let old = army::staging_cell(&s, &lens, ne, sw);
    assert!(old.is_some());
    s.profile.army.stage_search = true;
    assert_eq!(army::staging_cell(&s, &lens, ne, sw), old);
}

// ---- WP9.3e-1, fix round: the fog twin on real worlds, the filter, the gate, the search order, the other members ----------

/// `on_the_move` with the member `near_i` (not necessarily the first) at `near` and the others far away.
fn walking_with(
    own: &[Own],
    members: &[EntityId],
    stage: Cell,
    near_i: usize,
    near: Cell,
) -> Vec<Own> {
    own.iter()
        .cloned()
        .map(|mut o| {
            if let Some(i) = members.iter().position(|&m| m == o.id) {
                o.cell = if i == near_i {
                    near
                } else {
                    Cell::new(30, 60 + i as u32 % 20)
                };
                o.order = Order::Move(middle(stage));
            }
            o
        })
        .collect()
}

/// `ai_vs_passive` after one tick, with a rifleman of player 1 spawned at `enemy` when given, the AI with the formation march on
/// (distance 14, patience 600, radius 8), six riflemen gathered and the launch turn done: returns the world, the state, the own
/// units of the next turn (the strike's members on a `Move` to the staging cell, the first at `near`) and the staging cell.
fn real_march_world(enemy: Option<(u32, u32)>, near: Cell) -> (World, AiState, Vec<Own>) {
    let mut sc = load("ai_vs_passive");
    if let Some(cell) = enemy {
        sc.commands.push(sf_headless::scenario::TimedCommand {
            tick: 0,
            player: 1,
            command: sf_headless::scenario::Action::SpawnUnit {
                kind: 12,
                owner: 1,
                cell,
            },
        });
    }
    let f = go(&sc, 1);
    let mut s = f.ais[0].state().clone();
    s.gather = Some(gather());
    s.profile.scout = None;
    let world = (*f.world).clone();
    let a = &mut s.profile.army;
    a.attack_value = rifleman_cost(&world) as u32;
    a.stage_distance = 14;
    a.stage_patience = 600;
    a.march_break_radius = 8;
    let mut own = base(&world);
    own.extend(gathered_soldiers(6));
    army_turn(&world, &mut s, &observation(&world, 3000, own.clone()));
    let stage = s.groups[0].staging.expect("a staging cell");
    let members = s.groups[0].members.clone();
    (world, s, walking_with(&own, &members, stage, 0, near))
}

#[test]
fn an_enemy_in_the_world_that_the_ai_does_not_see_breaks_nothing_until_it_is_seen() {
    // The fog twin on real worlds (as `a_raider_that_is_not_seen_changes_nothing_until_it_is`): three worlds that differ by a
    // rifleman of player 1. In `hidden` it stands at (90, 90), out of sight, 2 cells from the first member; in `none` there is
    // none; in `seen` it stands at (20, 62), in sight of the base, 2 cells from the first member. The real observations of
    // `hidden` and `none` have the same entities in sight, so the turn is the same: commands and digest equal, no break.
    let (wh, sh, oh) = real_march_world(Some((90, 90)), Cell::new(88, 90));
    let (wn, sn, on) = real_march_world(None, Cell::new(88, 90));
    let (ws, ss, os) = real_march_world(Some((20, 62)), Cell::new(22, 62));
    let seen_h = Observation::build(&wh, P0, &BTreeMap::new());
    let seen_n = Observation::build(&wn, P0, &BTreeMap::new());
    let seen_s = Observation::build(&ws, P0, &BTreeMap::new());
    assert_eq!(
        seen_h.visible, seen_n.visible,
        "the hidden enemy is not seen"
    );
    assert!(seen_h.visible.is_empty());
    assert_eq!(seen_s.visible.len(), 1, "{:?}", seen_s.visible);
    let turn = |w: &World, s0: &AiState, own: Vec<Own>| {
        let mut s = s0.clone();
        let out = army_turn(w, &mut s, &observation(w, 3040, own));
        (s, out)
    };
    let (th, outh) = turn(&wh, &sh, oh);
    let (tn, outn) = turn(&wn, &sn, on);
    assert!(outh.is_empty(), "{outh:?}");
    assert_eq!(outh, outn);
    assert_eq!(th.groups[0].stage, GroupStage::Staging);
    assert_eq!(th.digest(), tn.digest());
    // The same turn with the enemy in sight breaks the march.
    let (ts, outs) = turn(&ws, &ss, os);
    assert_eq!(ts.groups[0].stage, GroupStage::Advancing);
    let sent = orders(&outs);
    assert_eq!(sent.len(), 1, "{outs:?}");
    assert_eq!(sent[0].1, Order::AttackMove(middle(ts.groups[0].goal)));
}

#[test]
fn only_an_armed_unit_of_another_player_breaks_the_march() {
    // The filter of the threat rule: no structure, no unarmed unit (a harvester), whatever the owner, and no unit of the AI's own.
    let (world, s0, _, own, stage) = marching(6, 8);
    let members = s0.groups[0].members.clone();
    let walking = on_the_move(&own, &members, stage, Cell::new(40, 50));
    let breaks = |seen: Seen| {
        let (s, out) = turn_seeing(&world, &s0, 3040, walking.clone(), vec![seen]);
        let broke = s.groups[0].stage == GroupStage::Advancing;
        assert_eq!(broke, !out.is_empty(), "{out:?}");
        broke
    };
    assert!(breaks(seen_raider(90, 42, 50, true)));
    // Unarmed (a harvester, a crate-like unit): no break.
    assert!(!breaks(seen_raider(90, 42, 50, false)));
    // A structure, armed or not, with its anchor corner within the radius: no break.
    let footprint = world.building_table().get(PLANT).map(|b| b.footprint);
    assert!(footprint.is_some());
    for armed in [true, false] {
        let mut tower = seen_raider(90, 42, 50, armed);
        tower.footprint = footprint;
        assert!(!breaks(tower), "structure, armed {armed}");
    }
    // A third owner (a neutral object) that is unarmed: no break either; an armed one is not told apart from an enemy
    // (the observation has the owner and nothing else), as in the threat rule.
    let mut neutral = seen_raider(90, 42, 50, false);
    neutral.owner = PlayerId(7);
    assert!(!breaks(neutral));
}

#[test]
fn any_member_may_break_the_march_and_a_wave_over_nineteen_is_two_commands() {
    // 25 riflemen: the leg goes out as 19 + 6 `Move`s; the enemy stands beside the LAST member (index 24, in the second chunk);
    // the break orders both chunks on.
    let (world, s0, out, own, stage) = marching(25, 8);
    let sizes: Vec<(usize, bool)> = orders(&out)
        .iter()
        .map(|(ids, o)| (ids.len(), matches!(o, Order::Move(_))))
        .collect();
    assert_eq!(sizes, [(19, true), (6, true)], "{out:?}");
    let members = s0.groups[0].members.clone();
    assert_eq!(members.len(), 25);
    let walking = walking_with(&own, &members, stage, 24, Cell::new(40, 50));
    let (s, out) = turn_seeing(
        &world,
        &s0,
        3040,
        walking.clone(),
        vec![seen_raider(90, 48, 50, true)],
    );
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    let sent = orders(&out);
    let sizes: Vec<usize> = sent.iter().map(|(ids, _)| ids.len()).collect();
    assert_eq!(sizes, [19, 6], "{out:?}");
    assert!(
        sent.iter()
            .all(|(_, o)| *o == Order::AttackMove(middle(s.groups[0].goal)))
    );
    // One cell too far from every member: no break.
    let (s, out) = turn_seeing(
        &world,
        &s0,
        3040,
        walking,
        vec![seen_raider(90, 49, 50, true)],
    );
    assert_eq!(s.groups[0].stage, GroupStage::Staging);
    assert!(out.is_empty());
}

#[test]
fn a_break_with_more_units_than_the_command_budget_sends_the_rest_next_turn_and_nothing_twice() {
    // 45 units in commands of 10 (budget 4 per turn): the leg sends 40 as `Move`s and leaves 5 idle at the gather cell. The break
    // turn orders 40 on (4 commands), the 5 follow the next turn, and the 40 already ordered on are not touched again.
    let (world, s0, out, own) = launched(45, 1, |a| {
        a.stage_distance = 14;
        a.stage_patience = 600;
        a.march_break_radius = 8;
        a.gather_group = 10;
    });
    let stage = s0.groups[0].staging.expect("a staging cell");
    let leg: Vec<usize> = orders(&out).iter().map(|(ids, _)| ids.len()).collect();
    assert_eq!(leg, [10, 10, 10, 10], "{out:?}");
    let members = s0.groups[0].members.clone();
    assert_eq!(members.len(), 45);
    // The first 40 on their `Move`, the last 5 still idle at the gather cell.
    let turn_own: Vec<Own> = own
        .iter()
        .cloned()
        .map(|mut o| {
            if let Some(i) = members.iter().position(|&m| m == o.id)
                && i < 40
            {
                o.cell = Cell::new(
                    if i == 0 { 40 } else { 30 },
                    if i == 0 { 50 } else { 60 + i as u32 % 20 },
                );
                o.order = Order::Move(middle(stage));
            }
            o
        })
        .collect();
    let (s1, out1) = turn_seeing(
        &world,
        &s0,
        3040,
        turn_own.clone(),
        vec![seen_raider(90, 46, 50, true)],
    );
    assert_eq!(s1.groups[0].stage, GroupStage::Advancing);
    let first: Vec<(Vec<u32>, Order)> = orders(&out1);
    assert_eq!(first.len(), 4, "{out1:?}");
    let sent1: Vec<u32> = first.iter().flat_map(|(ids, _)| ids.clone()).collect();
    assert_eq!(sent1.len(), 40);
    let goal = Order::AttackMove(middle(s1.groups[0].goal));
    assert!(first.iter().all(|(_, o)| *o == goal));
    // Next turn: the 40 are on the `AttackMove` now; the other 5 (still where they were) are ordered once.
    let next: Vec<Own> = turn_own
        .iter()
        .cloned()
        .map(|mut o| {
            if sent1.contains(&o.id.index()) {
                o.order = goal;
            }
            o
        })
        .collect();
    let (s2, out2) = turn_seeing(&world, &s1, 3080, next.clone(), Vec::new());
    let second = orders(&out2);
    assert_eq!(second.len(), 1, "{out2:?}");
    assert_eq!(second[0].0.len(), 5);
    assert!(second[0].0.iter().all(|i| !sent1.contains(i)));
    assert_eq!(second[0].1, goal);
    // And the turn after that has nothing left to order.
    let (_, out3) = turn_seeing(&world, &s2, 3120, next, Vec::new());
    assert!(out3.iter().all(|c| !matches!(c, Command::Order { order: Order::AttackMove(_), ids, .. } if ids.len() == 5)), "{out3:?}");
}

#[test]
fn with_the_march_off_a_unit_on_a_move_in_an_advancing_group_is_left_alone() {
    // The gate in `operations`: `orderable(.., since)` gets the group's `since` only with `march_break_radius` above 0. With it 0 a
    // member on a `Move` (here the staging patience has run out and the members were ordered earlier) is not ordered: as on main.
    let (world, s0, _, own, stage) = marching(6, 0);
    let members = s0.groups[0].members.clone();
    let walking = on_the_move(&own, &members, stage, Cell::new(40, 50));
    let (s, out) = turn_seeing(&world, &s0, 3600, walking, Vec::new());
    assert_eq!(s.groups[0].stage, GroupStage::Advancing);
    assert!(out.is_empty(), "{out:?}");
}

/// Where the staging search lands in the two order cases of the line (read off the shipped map).
#[test]
fn the_search_looks_toward_the_target_first_and_may_land_on_the_gather_cell() {
    let (world, mut s) = army_state();
    let lens = Lens::new(&world, P0);
    s.profile.army.stage_search = true;
    // A tie: from (4, 20) to (80, 60), 33 short, the open cells at 8 steps toward the target (55, 46) and toward the gather cell
    // (39, 38) are both open and nothing is nearer: the one toward the target wins.
    s.profile.army.stage_distance = 33;
    let (g, t) = (Cell::new(4, 20), Cell::new(80, 60));
    s.profile.army.stage_search = false;
    assert_eq!(army::staging_cell(&s, &lens, g, t), None);
    s.profile.army.stage_search = true;
    assert_eq!(army::staging_cell(&s, &lens, g, t), Some(Cell::new(55, 46)));
    assert!(lens.ground(Cell::new(39, 38)) && lens.ground(Cell::new(55, 46)));
    // Index 0: from (36, 44) to (68, 28), 25 short, everything between is water: the gather cell itself is the cell.
    s.profile.army.stage_distance = 25;
    let (g, t) = (Cell::new(36, 44), Cell::new(68, 28));
    assert_eq!(army::staging_cell(&s, &lens, g, t), Some(g));
    s.profile.army.stage_search = false;
    assert_eq!(army::staging_cell(&s, &lens, g, t), None);
}
