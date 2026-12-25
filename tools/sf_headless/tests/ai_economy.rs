//! The AI's economy manager (WP9.1b-2, `docs/rules/ai.md`, "The economy turn"): harvesters, the ore silo,
//! repair, and the rebuilding that falls out of the goal list. The scenarios `ai_economy` and `ai_rebuild`
//! with their checksums and AI digests pinned and the rules seen from outside (delivered ore, exactly one
//! silo, a lost harvester replaced, a lost refinery and barracks rebuilt, a damaged power plant repaired
//! with exactly one command), then each rule where it decides: the economy turn called on an observation
//! that is the world's own with the entities the test needs put in or changed (the way
//! `ai_base::the_search_keeps_off_the_apron_of_an_own_refinery` does), so every test runs the production
//! code (`sf_ai::economy::turn`, `Lens`, the runner's own driver).
//!
//! Player 0 is the AI (Meridian, a construction centre at (12, 68)) on the first match's map, player 1 a
//! lone static construction centre; both scenarios run on their own frozen copy of the definitions with a
//! goal list of four (power plant, refinery, barracks, vehicle factory).

mod common;

use std::collections::BTreeMap;

use common::scenario_path;
use sf_ai::economy::{self, REPAIRS_PER_TURN};
use sf_ai::{Lens, Observation, Own, OwnFactory};
use sf_headless::cli::parse_checksum;
use sf_headless::run::{Finished, RunOptions, run, run_full, run_watched};
use sf_headless::scenario::Scenario;
use sf_sim::{
    BuildingFunction, Command, Construction, EntityId, FactoryStatus, Footprint, Kind, Order,
    PlayerId, PowerTotals, Tick, World,
};

const P0: PlayerId = PlayerId(0);

const ECONOMY_EXPECTED: &str = include_str!("../../../assets/scenarios/ai_economy.expected");
const REBUILD_EXPECTED: &str = include_str!("../../../assets/scenarios/ai_rebuild.expected");
/// `Ai::digest` of player 0 at the end of each scenario.
const ECONOMY_DIGEST: u64 = 0x565f_cb1b_a89c_919e;
const REBUILD_DIGEST: u64 = 0xcd26_581c_3194_582b;

/// The kinds of the frozen definitions.
const CENTRE: Kind = Kind(0);
const PLANT: Kind = Kind(1);
const REFINERY: Kind = Kind(2);
const BARRACKS: Kind = Kind(3);
const FACTORY: Kind = Kind(4);
const TOWER: Kind = Kind(6);
const HARVESTER: Kind = Kind(11);
const LIGHT_TANK: Kind = Kind(19);
const SILO: Kind = Kind(43);
const RIFLEMAN: Kind = Kind(12);

fn load(name: &str) -> Scenario {
    Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap()
}

fn go(s: &Scenario, ticks: u64) -> Finished {
    run_full(s, &RunOptions { ticks, every: 100 }).unwrap()
}

#[test]
fn the_checksums_and_ai_digests_are_the_pinned_values() {
    for (name, expected, digest) in [
        ("ai_economy", ECONOMY_EXPECTED, ECONOMY_DIGEST),
        ("ai_rebuild", REBUILD_EXPECTED, REBUILD_DIGEST),
    ] {
        let s = load(name);
        let outcome = run(&s, &RunOptions::for_scenario(&s)).unwrap();
        assert_eq!(
            outcome.final_checksum,
            parse_checksum(expected).unwrap(),
            "{name}"
        );
        assert_eq!(outcome.ai_digests, vec![(0, digest)], "{name}");
        assert_eq!(outcome, run(&s, &RunOptions::for_scenario(&s)).unwrap());
    }
}

/// Player 0's units of `kind` in `world`.
fn units_of(world: &World, kind: Kind) -> usize {
    world
        .snapshot()
        .iter()
        .filter(|v| v.owner == P0 && v.kind == kind)
        .count()
}

/// The ticks at which each command of the AI that matches `pick` was sent.
fn sent(f: &Finished, pick: impl Fn(&Command) -> bool) -> Vec<u64> {
    f.ai_commands
        .iter()
        .filter(|(_, _, c)| pick(c))
        .map(|(t, _, _)| *t)
        .collect()
}

fn is_silo_build(c: &Command) -> bool {
    matches!(c, Command::BuildStructure { kind, .. } if *kind == SILO)
}

fn is_harvester_order(c: &Command) -> bool {
    matches!(c, Command::QueueUnit { kind, .. } if *kind == HARVESTER)
}

// ---- the scenarios -------------------------------------------------------------------------------

#[test]
fn the_delivered_ore_rises_in_every_window_of_2000_ticks() {
    let s = load("ai_economy");
    let mut delivered = vec![0u64];
    run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        if w.tick().0 % 2000 == 0 {
            delivered.push(w.ore_delivered(P0));
        }
    })
    .unwrap();
    println!("delivered ore at 0, 2000, ...: {delivered:?}");
    assert_eq!(delivered.len(), 7, "{delivered:?}");
    for (i, pair) in delivered.windows(2).enumerate() {
        assert!(pair[1] > pair[0], "window {i}: {delivered:?}");
    }
    // Measured: 310 in the first window, 690 to 1,330 in the others; none is a trickle.
    assert!(delivered.windows(2).all(|p| p[1] - p[0] >= 250));
}

#[test]
fn exactly_one_silo_is_built_after_the_store_is_full() {
    let s = load("ai_economy");
    // Per tick: whether the store holds at least 90 percent of what it can (and can hold anything).
    let mut full = Vec::new();
    let mut silos_standing = Vec::new();
    run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        let cap = w.storage_capacity(P0);
        full.push(cap > 0 && w.ore_stored(P0) * 100 >= cap * 90);
        if w.tick().0 % 100 == 0 {
            let n = w
                .snapshot()
                .iter()
                .filter(|v| v.owner == P0 && v.kind == SILO && w.stands(v.id))
                .count();
            silos_standing.push(n);
        }
    })
    .unwrap();
    let silo = sent(&go(&s, s.ticks), is_silo_build);
    assert_eq!(silo.len(), 1, "{silo:?}");
    // `full[i]` is the state after tick i + 1. The store was full at the start too (the credits the player
    // starts with), until the goal list spent them: the silo wait is counted from the full spell it ends.
    let mut full_at = silo[0] as usize;
    while full_at > 0 && full[full_at - 1] {
        full_at -= 1;
    }
    let full_at = full_at as u64 + 1;
    let before = full[..full_at as usize - 1].iter().filter(|&&f| f).count();
    println!(
        "the store is full from tick {full_at} (and was full for {before} ticks at the start); the silo is ordered at {silo:?}"
    );
    // Not before two economy turns (40 ticks apart, the first at or after the tick the store is full) and
    // the construction turn that follows (10 ticks later): at least 50 ticks, and not long after.
    assert!(
        silo[0] >= full_at + 50 && silo[0] <= full_at + 140,
        "full from {full_at}, silo at {silo:?}"
    );
    // Nothing was built while the base was still being built, although the store was full for 636 ticks
    // then, enough for two economy turns: the goal list came first (a goal was open).
    assert!(before >= 500, "{before}");
    // It stands from then on, and it is the only one: the second refinery of a base would call for a second.
    assert_eq!(*silos_standing.last().unwrap(), 1);
    assert!(silos_standing.iter().all(|&n| n <= 1), "{silos_standing:?}");
}

#[test]
fn a_harvester_lost_at_tick_t_is_replaced_and_only_once() {
    let s = load("ai_economy");
    // The scenario despawns player 0's free harvester (id 4) at tick 8001.
    let mut count = Vec::new();
    run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        count.push((w.tick().0, units_of(w, HARVESTER)));
    })
    .unwrap();
    let at = |t: u64| count.iter().find(|c| c.0 == t).unwrap().1;
    assert_eq!((at(8000), at(8002)), (2, 1));
    let f = go(&s, s.ticks);
    let orders = sent(&f, is_harvester_order);
    println!("harvester orders at {orders:?}");
    // The first with the vehicle factory (tick 1998 stands, 2000 is the next economy turn), the second at the
    // first economy turn after the loss.
    assert_eq!(orders, [2000, 8040]);
    let back = count
        .iter()
        .find(|&&(t, n)| t > 8002 && n == 2)
        .map(|c| c.0)
        .unwrap();
    println!(
        "the harvester is lost at 8001, ordered at 8040 and out of the factory at tick {back}"
    );
    assert!(back <= 8040 + REPLACEMENT_TICKS, "back at {back}");
    assert_eq!(at(s.ticks), 2);
}

/// Measured: the harvester ordered at tick 8040 is out of the factory at tick 8440 (400 ticks); 20 percent more.
const REPLACEMENT_TICKS: u64 = 480;

#[test]
fn a_lost_refinery_and_a_lost_barracks_are_rebuilt() {
    let s = load("ai_rebuild");
    let mut stood: BTreeMap<EntityId, (Kind, u64)> = BTreeMap::new();
    run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        for v in w.snapshot().iter().filter(|v| v.owner == P0) {
            if w.footprint_of(v.id).is_some() && w.stands(v.id) {
                stood.entry(v.id).or_insert((v.kind, w.tick().0));
            }
        }
    })
    .unwrap();
    let again = |kind: Kind, after: u64| {
        stood
            .values()
            .find(|&&(k, t)| k == kind && t > after)
            .map(|&(_, t)| t)
    };
    // The scenario removes the refinery at tick 3001 and the barracks at 6001.
    let refinery = again(REFINERY, 3001).unwrap();
    let barracks = again(BARRACKS, 6001).unwrap();
    println!(
        "T3: the refinery lost at 3001 stands again at {refinery}, the barracks lost at 6001 at {barracks}"
    );
    assert!(refinery <= 3001 + T3_REFINERY, "refinery at {refinery}");
    assert!(barracks <= 6001 + T3_BARRACKS, "barracks at {barracks}");
    // Each was ordered once, at the first construction turn after the loss.
    let go = go(&s, s.ticks);
    let orders: Vec<(u64, Kind)> = go
        .ai_commands
        .iter()
        .filter_map(|(t, _, c)| match c {
            Command::BuildStructure { kind, .. } if *t > 3000 && *kind != SILO => Some((*t, *kind)),
            _ => None,
        })
        .collect();
    assert_eq!(orders, [(3010, REFINERY), (6010, BARRACKS)]);
}

/// T3, measured: the refinery lost at tick 3001 stands again at 3545 (544 ticks: ordered at 3010, unfunded, and
/// built in 535) and the barracks lost at 6001 at 6278 (277 ticks); 20 percent more.
const T3_REFINERY: u64 = 660;
const T3_BARRACKS: u64 = 340;

#[test]
fn a_damaged_power_plant_is_repaired_to_full_with_exactly_one_command() {
    let s = load("ai_rebuild");
    let plant = EntityId::new(2, 0);
    let (mut lowest, mut full_again) = (u32::MAX, None);
    let f = run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        let Some(hp) = w.snapshot().iter().find(|v| v.id == plant).map(|v| v.hp) else {
            return;
        };
        lowest = lowest.min(hp);
        if lowest < 420 && hp == 600 && full_again.is_none() {
            full_again = Some(w.tick().0);
        }
    })
    .unwrap();
    // 70 percent of 600 is 420: the shipped threshold is reached from above.
    assert!(lowest < 420, "lowest {lowest}");
    println!("the plant falls to {lowest} hit points and is full again at tick {full_again:?}");
    assert!(full_again.is_some());
    let go = go(&s, s.ticks);
    let repairs: Vec<(u64, Command)> = go
        .ai_commands
        .iter()
        .filter(|(_, _, c)| matches!(c, Command::Repair { .. }))
        .map(|(t, _, c)| (*t, c.clone()))
        .collect();
    assert_eq!(
        repairs,
        [(
            8200,
            Command::Repair {
                structure: plant,
                on: true
            }
        )]
    );
    assert_eq!(f.outcome.commands_ignored, 0);
}

#[test]
fn the_new_scenarios_send_only_what_a_player_may_send() {
    for name in ["ai_economy", "ai_rebuild"] {
        let s = load(name);
        let f = go(&s, s.ticks);
        assert!(!f.ai_commands.is_empty(), "{name}");
        for (tick, player, c) in &f.ai_commands {
            assert_eq!(*player, 0);
            assert!(
                matches!(
                    c,
                    Command::BuildStructure { .. }
                        | Command::QueueUnit { .. }
                        | Command::Repair { .. }
                        | Command::Sell { .. }
                ),
                "{name}: tick {tick}: {c:?}"
            );
        }
        // Nothing the AI sends is refused.
        assert_eq!(f.outcome.commands_ignored, 0, "{name}");
    }
}

#[test]
fn without_repair_rules_the_ai_asks_again_only_after_the_backoff() {
    // The same scenario in a world that has no repair rules: the simulation ignores `Repair` silently. The
    // plant stays damaged and the AI may ask again, but only once per `blocked_ticks`.
    let mut s = load("ai_rebuild");
    s.repair = None;
    let f = go(&s, s.ticks);
    let blocked = u64::from(f.ais[0].state().profile.economy.blocked_ticks);
    let repairs = sent(&f, |c| matches!(c, Command::Repair { .. }));
    println!("repair orders in a world without repair rules: {repairs:?}");
    assert!(repairs.len() >= 5, "{repairs:?}");
    for pair in repairs.windows(2) {
        assert!(pair[1] - pair[0] >= blocked, "{repairs:?}");
    }
    // Every one was ignored by the simulation.
    assert_eq!(f.outcome.commands_ignored, repairs.len() as u64);
}

// ---- the rules, each where it decides ------------------------------------------------------------

/// The world of `ai_economy` after one tick and the AI's state: the lens of every rule test below.
fn rig() -> (World, sf_ai::AiState) {
    let s = load("ai_economy");
    let f = go(&s, 1);
    (*f.world, f.ais[0].state().clone())
}

fn footprint(world: &World, kind: Kind) -> Option<Footprint> {
    world.building_table().get(kind).map(|b| b.footprint)
}

/// A structure of player 0 for the observation: complete and undamaged unless changed.
fn structure(world: &World, id: u32, kind: Kind) -> Own {
    Own {
        id: EntityId::new(id, 0),
        kind,
        cell: sf_sim::Cell::new(20 + id, 60),
        footprint: footprint(world, kind),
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

fn damaged(mut o: Own, hp: u32) -> Own {
    o.hp = hp;
    o
}

fn going_up(mut o: Own) -> Own {
    o.standing = false;
    o.building = Some(Construction {
        left: 500,
        total: 1000,
    });
    o
}

fn queued(mut o: Own, items: &[Kind]) -> Own {
    o.factory = Some(OwnFactory {
        queue: items.iter().map(|&k| (k, false)).collect(),
        front_paid: 0,
        status: FactoryStatus::Building,
        rally: None,
    });
    o
}

fn unit(id: u32, kind: Kind) -> Own {
    Own {
        id: EntityId::new(id, 0),
        kind,
        cell: sf_sim::Cell::new(30, 70),
        footprint: None,
        hp: 800,
        order: Order::Idle,
        standing: true,
        max_hp: 800,
        building: None,
        repairing: false,
        factory: None,
        selling: false,
        armed: false,
        mobile: true,
    }
}

/// The world's own observation at tick `tick` with `own` as the player's entities and `credits`.
fn observation(world: &World, tick: u64, credits: u64, own: Vec<Own>) -> Observation {
    let mut obs = Observation::build(world, P0, &BTreeMap::new());
    obs.tick = Tick(tick);
    obs.credits = credits;
    obs.power = Some(PowerTotals {
        made: 200,
        used: 100,
    });
    obs.own = own;
    obs
}

/// One economy turn: the commands it sends.
fn turn(world: &World, state: &mut sf_ai::AiState, obs: &Observation) -> Vec<Command> {
    let mut lens = Lens::new(world, P0);
    let mut out = Vec::new();
    economy::turn(state, obs, &mut lens, &mut out);
    out
}

/// A base with two refineries (four harvesters wanted), a vehicle factory (id 5) and `units` harvesters.
fn base_with(world: &World, units: u32) -> Vec<Own> {
    let mut own = vec![
        structure(world, 0, CENTRE),
        structure(world, 1, PLANT),
        structure(world, 2, REFINERY),
        structure(world, 3, REFINERY),
        structure(world, 5, FACTORY),
    ];
    own.extend((0..units).map(|i| unit(10 + i, HARVESTER)));
    own
}

#[test]
fn a_harvester_is_ordered_when_fewer_than_wanted_and_never_two_at_once() {
    let (world, mut state) = rig();
    assert_eq!(state.profile.economy.harvesters_per_refinery, 2);
    // Two refineries want four, there are two: one order, on the factory.
    let obs = observation(&world, 2000, 0, base_with(&world, 2));
    let order = Command::QueueUnit {
        factory: EntityId::new(5, 0),
        kind: HARVESTER,
    };
    assert_eq!(turn(&world, &mut state, &obs), [order]);
    assert_eq!(state.harvester_sent, Some((HARVESTER, Tick(2000))));
    // It is in the queue now: three of four, but one is on its way, so nothing more is ordered.
    let mut own = base_with(&world, 2);
    own[4] = queued(own[4].clone(), &[HARVESTER]);
    let obs = observation(&world, 2040, 0, own);
    assert_eq!(turn(&world, &mut state, &obs), []);
    assert_eq!(state.harvester_sent, None);
    assert!(state.blocked_until.is_empty());
    // Four of four: nothing.
    let obs = observation(&world, 2080, 0, base_with(&world, 4));
    assert_eq!(turn(&world, &mut state, &obs), []);
    // One harvester and one queued, two more wanted (four of four needs two): still one in flight at most.
    let mut own = base_with(&world, 1);
    own[4] = queued(own[4].clone(), &[HARVESTER]);
    let obs = observation(&world, 2120, 0, own);
    assert_eq!(turn(&world, &mut state, &obs), []);
}

#[test]
fn a_harvester_order_the_simulation_refused_is_not_repeated_before_the_backoff() {
    let (world, mut state) = rig();
    let blocked = u64::from(state.profile.economy.blocked_ticks);
    let obs = observation(&world, 2000, 0, base_with(&world, 2));
    assert_eq!(turn(&world, &mut state, &obs).len(), 1);
    // The next turn finds no harvester in any queue: the order was refused.
    let obs = observation(&world, 2040, 0, base_with(&world, 2));
    assert_eq!(turn(&world, &mut state, &obs), []);
    assert_eq!(
        state.blocked_until.get(&HARVESTER),
        Some(&Tick(2040 + blocked))
    );
    // Silent until the block ends, then it tries again.
    let obs = observation(&world, 2080, 0, base_with(&world, 2));
    assert_eq!(turn(&world, &mut state, &obs), []);
    let obs = observation(&world, 2040 + blocked, 0, base_with(&world, 2));
    assert_eq!(turn(&world, &mut state, &obs).len(), 1);
}

#[test]
fn a_harvester_goes_on_the_factory_with_the_shortest_queue_the_lowest_id_among_equals() {
    let (world, mut state) = rig();
    let mut own = base_with(&world, 2);
    // Factory 5 has a tank queued, factory 4 is empty and has the lower id; 6 is empty too.
    own[4] = queued(own[4].clone(), &[LIGHT_TANK]);
    own.push(structure(&world, 4, FACTORY));
    own.push(structure(&world, 6, FACTORY));
    own.sort_by_key(|o| o.id);
    let obs = observation(&world, 2000, 0, own.clone());
    assert_eq!(
        turn(&world, &mut state, &obs),
        [Command::QueueUnit {
            factory: EntityId::new(4, 0),
            kind: HARVESTER
        }]
    );
    // Factory 4 has two items, 5 has one, 6 none: 6, the shortest queue, although 4 and 5 have lower ids.
    let (_, mut state) = rig();
    let busy = own
        .into_iter()
        .map(|o| match o.id.index() {
            4 => queued(o, &[LIGHT_TANK, LIGHT_TANK]),
            _ => o,
        })
        .collect();
    let obs = observation(&world, 2000, 0, busy);
    assert_eq!(
        turn(&world, &mut state, &obs),
        [Command::QueueUnit {
            factory: EntityId::new(6, 0),
            kind: HARVESTER
        }]
    );
}

#[test]
fn no_harvester_without_a_refinery_a_factory_or_while_an_emergency_build_waits_for_money() {
    let (world, mut state) = rig();
    // No refinery standing: nothing wanted.
    let own = vec![structure(&world, 0, CENTRE), structure(&world, 5, FACTORY)];
    assert_eq!(
        turn(&world, &mut state, &observation(&world, 2000, 0, own)),
        []
    );
    // A refinery but no vehicle factory: nowhere to order it.
    let own = vec![structure(&world, 0, CENTRE), structure(&world, 2, REFINERY)];
    assert_eq!(
        turn(&world, &mut state, &observation(&world, 2040, 0, own)),
        []
    );
    // A power plant going up while less is made than used, and nothing to pay it with: the money is its.
    let mut own = base_with(&world, 2);
    own.push(going_up(structure(&world, 7, PLANT)));
    let mut obs = observation(&world, 2080, 0, own.clone());
    obs.power = Some(PowerTotals { made: 0, used: 50 });
    assert!(economy::emergency_stalled(&obs, &Lens::new(&world, P0)));
    assert_eq!(turn(&world, &mut state, &obs), []);
    // The same with credits: free money, so the order goes.
    let mut obs = observation(&world, 2120, 5000, own.clone());
    obs.power = Some(PowerTotals { made: 0, used: 50 });
    assert!(!economy::emergency_stalled(&obs, &Lens::new(&world, P0)));
    assert_eq!(turn(&world, &mut state, &obs).len(), 1);
    // A power plant going up with power to spare is no emergency, even with no credits.
    let mut state = rig().1;
    let obs = observation(&world, 2160, 0, own);
    assert!(!economy::emergency_stalled(&obs, &Lens::new(&world, P0)));
    assert_eq!(turn(&world, &mut state, &obs).len(), 1);
}

/// A state whose goal list is `[(plant, 1), (refinery, 1)]`, so that a base of those two closes it.
fn short_list(state: &mut sf_ai::AiState) {
    state.profile.build_order = vec![(PLANT, 1), (REFINERY, 1)];
}

fn full_store(obs: &mut Observation) {
    obs.storage_capacity = 2000;
    obs.ore_stored = 1800;
}

#[test]
fn the_silo_is_wanted_after_two_full_turns_with_no_goal_open() {
    let (world, mut state) = rig();
    short_list(&mut state);
    let own = vec![
        structure(&world, 0, CENTRE),
        structure(&world, 1, PLANT),
        structure(&world, 2, REFINERY),
    ];
    let mut obs = observation(&world, 2000, 0, own.clone());
    full_store(&mut obs);
    turn(&world, &mut state, &obs);
    assert_eq!((state.full_turns, state.emergency), (1, None));
    turn(&world, &mut state, &obs);
    assert_eq!((state.full_turns, state.emergency), (2, Some(SILO)));
    // A store one ore short of 90 percent is not full: the count starts again, the wish goes.
    obs.ore_stored = 1799;
    turn(&world, &mut state, &obs);
    assert_eq!((state.full_turns, state.emergency), (0, None));
    // A goal that is open (a barracks missing) keeps the silo back.
    let mut state = rig().1;
    state.profile.build_order = vec![(PLANT, 1), (REFINERY, 1), (BARRACKS, 1)];
    full_store(&mut obs);
    for _ in 0..4 {
        turn(&world, &mut state, &obs);
    }
    assert_eq!((state.full_turns, state.emergency), (4, None));
    // No storage at all (a world without storage rules): never full.
    let mut state = rig().1;
    short_list(&mut state);
    obs.storage_capacity = 0;
    for _ in 0..3 {
        turn(&world, &mut state, &obs);
    }
    assert_eq!((state.full_turns, state.emergency), (0, None));
}

#[test]
fn at_most_one_silo_per_refinery_and_one_going_up_counts() {
    let (world, mut state) = rig();
    short_list(&mut state);
    let one_refinery = vec![
        structure(&world, 0, CENTRE),
        structure(&world, 1, PLANT),
        structure(&world, 2, REFINERY),
        structure(&world, 4, SILO),
    ];
    let mut obs = observation(&world, 2000, 0, one_refinery);
    full_store(&mut obs);
    for _ in 0..3 {
        turn(&world, &mut state, &obs);
    }
    assert_eq!((state.full_turns, state.emergency), (3, None));
    // A silo that is still going up counts as well.
    let mut state = rig().1;
    short_list(&mut state);
    let mut own = obs.own.clone();
    own[3] = going_up(own[3].clone());
    let mut going = observation(&world, 2000, 0, own);
    full_store(&mut going);
    for _ in 0..3 {
        turn(&world, &mut state, &going);
    }
    assert_eq!(state.emergency, None);
    // Two refineries and one silo: a second one is wanted.
    let mut state = rig().1;
    short_list(&mut state);
    let mut own = obs.own.clone();
    own.push(structure(&world, 3, REFINERY));
    own.sort_by_key(|o| o.id);
    let mut two = observation(&world, 2000, 0, own);
    full_store(&mut two);
    for _ in 0..2 {
        turn(&world, &mut state, &two);
    }
    assert_eq!(state.emergency, Some(SILO));
}

/// A base for the repair rules: the centre, a power plant, a barracks, a refinery and a tower, all at full.
fn repair_base(world: &World) -> Vec<Own> {
    vec![
        structure(world, 0, CENTRE),
        structure(world, 1, PLANT),
        structure(world, 2, BARRACKS),
        structure(world, 3, REFINERY),
        structure(world, 4, TOWER),
    ]
}

fn repairs(out: &[Command]) -> Vec<u32> {
    out.iter()
        .filter_map(|c| match c {
            Command::Repair {
                structure,
                on: true,
            } => Some(structure.index()),
            _ => None,
        })
        .collect()
}

#[test]
fn repair_goes_by_rank_two_at_a_time_and_only_below_the_threshold() {
    let (world, mut state) = rig();
    assert_eq!(state.profile.economy.repair_below_percent, 70);
    assert_eq!(REPAIRS_PER_TURN, 2);
    // Exactly 70 percent is not below it; 699 of 1000 is.
    let mut own = repair_base(&world);
    own[1] = damaged(own[1].clone(), 700);
    own[2] = damaged(own[2].clone(), 699);
    let out = turn(&world, &mut state, &observation(&world, 100, 500, own));
    assert_eq!(repairs(&out), [2]);
    // The anchor first, then a power plant or a factory, then the dock, then the rest; two a turn.
    let (_, mut state) = rig();
    let mut own = repair_base(&world);
    own = own.into_iter().map(|o| damaged(o, 100)).collect();
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 100, 500, own.clone()),
    );
    assert_eq!(repairs(&out), [0, 1]);
    // Next turn: those two are in the backoff; plant-class 2 (the barracks) and the dock follow.
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 140, 500, own.clone()),
    );
    assert_eq!(repairs(&out), [2, 3]);
    let out = turn(&world, &mut state, &observation(&world, 180, 500, own));
    assert_eq!(repairs(&out), [4]);
    // A power plant before the dock although the dock has the lower id, and the dock before the tower
    // that has a lower id still.
    let (_, mut state) = rig();
    let own = vec![
        structure(&world, 0, CENTRE),
        damaged(structure(&world, 1, TOWER), 100),
        damaged(structure(&world, 2, REFINERY), 100),
        damaged(structure(&world, 3, PLANT), 100),
    ];
    let out = turn(&world, &mut state, &observation(&world, 100, 500, own));
    assert_eq!(repairs(&out), [3, 2]);
    // The dock before the rest, whatever the ids: tower 1, dock 2.
    let (_, mut state) = rig();
    let own = vec![
        structure(&world, 0, CENTRE),
        damaged(structure(&world, 1, TOWER), 100),
        damaged(structure(&world, 2, REFINERY), 100),
        damaged(structure(&world, 3, TOWER), 100),
    ];
    let out = turn(&world, &mut state, &observation(&world, 100, 500, own));
    assert_eq!(repairs(&out), [2, 1]);
}

#[test]
fn a_repair_is_not_repeated_while_it_runs_and_not_before_the_backoff_when_it_never_shows() {
    let (world, mut state) = rig();
    let blocked = u64::from(state.profile.economy.blocked_ticks);
    let mut own = repair_base(&world);
    own[1] = damaged(own[1].clone(), 100);
    let first = turn(
        &world,
        &mut state,
        &observation(&world, 100, 500, own.clone()),
    );
    assert_eq!(repairs(&first), [1]);
    assert_eq!(
        state.repair_backoff.get(&EntityId::new(1, 0)),
        Some(&Tick(100 + blocked))
    );
    // Not repairing, still damaged (the command was ignored): silent until the backoff ends.
    for t in [140, 180, 100 + blocked - 1] {
        let out = turn(
            &world,
            &mut state,
            &observation(&world, t, 500, own.clone()),
        );
        assert_eq!(repairs(&out), [], "tick {t}");
    }
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 100 + blocked, 500, own.clone()),
    );
    assert_eq!(repairs(&out), [1]);
    // Seen repairing: the entry goes, and nothing is sent while it runs.
    let (_, mut state) = rig();
    turn(
        &world,
        &mut state,
        &observation(&world, 100, 500, own.clone()),
    );
    own[1].repairing = true;
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 140, 500, own.clone()),
    );
    assert_eq!(repairs(&out), []);
    assert!(state.repair_backoff.is_empty());
    // Hurt again after it was repaired (the flag is clear): asked at once, no backoff left to wait for.
    own[1].repairing = false;
    let out = turn(&world, &mut state, &observation(&world, 180, 500, own));
    assert_eq!(repairs(&out), [1]);
    // A structure under construction is not repaired (the simulation refuses it).
    let (_, mut state) = rig();
    let own = vec![
        structure(&world, 0, CENTRE),
        going_up(damaged(structure(&world, 1, PLANT), 100)),
    ];
    let out = turn(&world, &mut state, &observation(&world, 100, 500, own));
    assert_eq!(repairs(&out), []);
}

#[test]
fn while_an_emergency_build_waits_for_money_only_the_anchor_is_repaired() {
    let (world, mut state) = rig();
    // No refinery stands and one is going up, with no credits to pay it: the money is the refinery's.
    let own = vec![
        damaged(structure(&world, 0, CENTRE), 100),
        damaged(structure(&world, 1, PLANT), 100),
        going_up(structure(&world, 2, REFINERY)),
    ];
    let obs = observation(&world, 100, 0, own.clone());
    assert!(economy::emergency_stalled(&obs, &Lens::new(&world, P0)));
    assert_eq!(repairs(&turn(&world, &mut state, &obs)), [0]);
    // With credits (free money) the plant follows.
    let (_, mut state) = rig();
    let obs = observation(&world, 100, 5000, own);
    assert_eq!(repairs(&turn(&world, &mut state, &obs)), [0, 1]);
}

// ---- the sweep's gaps: each condition of the economy turn where it decides -----------------------------

#[test]
fn an_emergency_is_stalled_only_with_no_free_credit_and_the_first_dock_or_a_short_power_plant_going_up()
 {
    let (world, _) = rig();
    let lens = Lens::new(&world, P0);
    let short = Some(PowerTotals { made: 0, used: 50 });
    // The first dock going up, nothing free: stalled. One credit free: not.
    let own = vec![
        structure(&world, 0, CENTRE),
        going_up(structure(&world, 2, REFINERY)),
    ];
    let mut obs = observation(&world, 100, 0, own);
    assert!(economy::emergency_stalled(&obs, &lens));
    // Free credits are the credits less what the going-up refinery still costs: exactly that is not free.
    let owed = sf_ai::budget::committed(&obs, &lens);
    assert!(owed > 0);
    obs.credits = owed;
    assert!(economy::emergency_stalled(&obs, &lens));
    obs.credits = owed + 1;
    assert!(!economy::emergency_stalled(&obs, &lens));
    // A second dock going up while one stands is no emergency (a mutation counting every dock fails here).
    let mut own = vec![
        structure(&world, 0, CENTRE),
        structure(&world, 2, REFINERY),
        going_up(structure(&world, 3, REFINERY)),
    ];
    let obs = observation(&world, 100, 0, own.clone());
    assert!(!economy::emergency_stalled(&obs, &lens));
    // A plant going up is an emergency only while less is made than used: equal is not short.
    own.pop();
    own.push(going_up(structure(&world, 3, PLANT)));
    let mut obs = observation(&world, 100, 0, own.clone());
    obs.power = short;
    assert!(economy::emergency_stalled(&obs, &lens));
    obs.power = Some(PowerTotals {
        made: 100,
        used: 100,
    });
    assert!(!economy::emergency_stalled(&obs, &lens));
    obs.power = Some(PowerTotals {
        made: 99,
        used: 100,
    });
    assert!(economy::emergency_stalled(&obs, &lens));
    // Anything else going up (a barracks) is none.
    own.pop();
    own.push(going_up(structure(&world, 3, BARRACKS)));
    let mut obs = observation(&world, 100, 0, own);
    obs.power = short;
    assert!(!economy::emergency_stalled(&obs, &lens));
}

#[test]
fn a_refinery_that_is_still_going_up_wants_no_harvester() {
    let (world, mut state) = rig();
    let own = vec![
        structure(&world, 0, CENTRE),
        going_up(structure(&world, 2, REFINERY)),
        structure(&world, 5, FACTORY),
    ];
    assert_eq!(
        turn(&world, &mut state, &observation(&world, 2000, 5000, own)),
        []
    );
}

#[test]
fn the_silo_is_picked_by_storage_function_price_and_faction() {
    let both = 3u8;
    let none = BuildingFunction::None;
    let dock = BuildingFunction::HarvesterDock;
    let table = |bit: Option<u8>| {
        economy::pick_silo(
            [
                (Kind(2), 2000, dock, Some(1400), both), // stores, but a dock
                (Kind(40), 0, none, Some(100), both),    // stores nothing
                (Kind(41), 900, none, None, both),       // cannot be bought
                (Kind(42), 900, none, Some(200), 2),     // the other faction's only
                (Kind(43), 1500, none, Some(250), both),
                (Kind(44), 1500, none, Some(250), both),
            ]
            .into_iter(),
            bit,
        )
    };
    assert_eq!(table(Some(1)), Some(Kind(43)));
    // The other faction takes the first of the table that fits it.
    assert_eq!(table(Some(2)), Some(Kind(42)));
    // No faction in the game: any, still not the dock, the free or the unbuyable one.
    assert_eq!(table(None), Some(Kind(42)));
    assert_eq!(economy::pick_silo(std::iter::empty(), Some(1)), None);
    // The shipped table: the ore silo, kind 43, for either faction.
    let (world, _) = rig();
    for player in [0, 1] {
        let lens = Lens::new(&world, PlayerId(player));
        let silo = economy::pick_silo(
            lens.buildings().map(|b| {
                (
                    b.kind,
                    lens.storage_of(b.kind),
                    b.function,
                    b.cost,
                    b.factions,
                )
            }),
            lens.faction_bit(),
        );
        assert_eq!(silo, Some(SILO), "player {player}");
    }
}

#[test]
fn a_unit_of_the_other_faction_has_no_factory_for_the_lens() {
    // Kind 16 (sniper) is Meridian's, 17 (medic) Veyran's; player 0 is Meridian, player 1 Veyran.
    let (world, _) = rig();
    let (meridian, veyran) = (Lens::new(&world, P0), Lens::new(&world, PlayerId(1)));
    assert_eq!(
        meridian.unit_factory(Kind(16)),
        Some(BuildingFunction::InfantryFactory)
    );
    assert_eq!(meridian.unit_factory(Kind(17)), None);
    assert_eq!(veyran.unit_factory(Kind(16)), None);
    assert_eq!(
        veyran.unit_factory(Kind(17)),
        Some(BuildingFunction::InfantryFactory)
    );
    // A kind no factory makes (a structure).
    assert_eq!(meridian.unit_factory(PLANT), None);
}

#[test]
fn no_harvester_is_ordered_on_a_map_without_ore_ground() {
    let noore = load("ai_noore");
    let f = go(&noore, 6000);
    assert!(!Lens::new(&f.world, P0).has_ore_ground());
    // The vehicle factory stands (tick 1998) and a harvester is wanted, but none is ordered.
    assert!(
        f.world
            .snapshot()
            .iter()
            .any(|v| v.owner == P0 && v.kind == FACTORY && f.world.stands(v.id))
    );
    assert_eq!(sent(&f, is_harvester_order), Vec::<u64>::new());
    // Control: the map of `ai_economy` has ore ground, and there the order is sent.
    let (world, _) = rig();
    assert!(Lens::new(&world, P0).has_ore_ground());
    let f = go(&load("ai_economy"), 2100);
    assert_eq!(sent(&f, is_harvester_order), [2000]);
}

/// One construction turn: the commands it sends.
fn build_turn(world: &World, state: &mut sf_ai::AiState, obs: &Observation) -> Vec<Command> {
    let mut lens = Lens::new(world, P0);
    let mut out = Vec::new();
    sf_ai::base::turn(state, obs, &mut lens, &mut out);
    out
}

fn kinds_built(out: &[Command]) -> Vec<Kind> {
    out.iter()
        .filter_map(|c| match c {
            Command::BuildStructure { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect()
}

#[test]
fn the_construction_turn_builds_the_silo_the_economy_asked_for_before_the_goal_list() {
    // The real base of `ai_economy` at tick 2100 (its four goals stand, so the simulation's own placement
    // rule accepts a silo), the AI's state with the latches cleared and 5,000 credits.
    let f = go(&load("ai_economy"), 2100);
    let world = &*f.world;
    let mut state = f.ais[0].state().clone();
    state.pending_build = None;
    state.blocked_until.clear();
    let mut obs = Observation::build(world, P0, &state.known_structures);
    obs.credits = 5000;
    let now = obs.tick;
    let closed = |s: &mut sf_ai::AiState| s.profile.build_order = vec![(PLANT, 1), (REFINERY, 1)];
    let open = |s: &mut sf_ai::AiState| {
        s.profile.build_order = vec![(PLANT, 1), (REFINERY, 1), (TOWER, 1)]
    };
    // The wish and a closed list: the silo. No wish: nothing to build.
    let mut s = state.clone();
    closed(&mut s);
    s.emergency = Some(SILO);
    assert_eq!(kinds_built(&build_turn(world, &mut s, &obs)), [SILO]);
    let mut s = state.clone();
    closed(&mut s);
    assert_eq!(build_turn(world, &mut s, &obs), []);
    // The wish with a goal open (a tower): the silo still comes first; without the wish the tower does.
    let mut s = state.clone();
    open(&mut s);
    s.emergency = Some(SILO);
    assert_eq!(kinds_built(&build_turn(world, &mut s, &obs)), [SILO]);
    let mut s = state.clone();
    open(&mut s);
    assert_eq!(kinds_built(&build_turn(world, &mut s, &obs)), [TOWER]);
    // A blocked silo is not tried (the open goal goes on instead), and it is tried again when the block ends.
    let mut s = state.clone();
    open(&mut s);
    s.emergency = Some(SILO);
    s.blocked_until.insert(SILO, Tick(now.0 + 1));
    assert_eq!(kinds_built(&build_turn(world, &mut s, &obs)), [TOWER]);
    let mut s = state.clone();
    open(&mut s);
    s.emergency = Some(SILO);
    s.blocked_until.insert(SILO, now);
    assert_eq!(kinds_built(&build_turn(world, &mut s, &obs)), [SILO]);
    // Its prerequisite does not stand (the observation shows no refinery): not built.
    let mut s = state.clone();
    s.profile.build_order = vec![(PLANT, 1)];
    s.emergency = Some(SILO);
    let mut no_refinery = obs.clone();
    no_refinery.own.retain(|o| o.kind != REFINERY);
    assert_eq!(build_turn(world, &mut s, &no_refinery), []);
}

#[test]
fn the_harvester_rule_adds_ore_the_scenario_would_not_deliver_without_it() {
    // The same scenario with `harvesters_per_refinery` 1: the free harvester is all that is wanted, so none is
    // bought until the one removed at tick 8001 has to be replaced (at 8040).
    let s = load("ai_economy");
    let with = go(&s, s.ticks).world.ore_delivered(P0);
    let mut one = s.clone();
    let mut profile = one.ais[0].state().profile.clone();
    profile.economy.harvesters_per_refinery = 1;
    one.ais[0] = sf_ai::Ai::new(
        P0,
        profile,
        0xA1_0001,
        one.ais[0].state().start_sites.clone(),
    );
    let f = go(&one, one.ticks);
    // Only the replacement of the one removed at tick 8001 (one is wanted, none is left): nothing bought before.
    assert_eq!(sent(&f, is_harvester_order), [8040]);
    let without = f.world.ore_delivered(P0);
    println!("ore delivered in 12,000 ticks: with the harvester rule {with}, without it {without}");
    assert!(with >= without + 1500, "{with} against {without}");
    assert!(with >= 5000);
}

// ---- the rescue: selling structures out of a money deadlock, once per match --------------------------

/// The world of `ai_rebuild` (it has repair and sale rules) after one tick, and the AI's state.
fn rig_rebuild() -> (World, sf_ai::AiState) {
    let f = go(&load("ai_rebuild"), 1);
    (*f.world, f.ais[0].state().clone())
}

const RADAR: Kind = Kind(5);

/// A deadlocked base: the centre (id 0), a power plant (1), a barracks (2), a vehicle factory (3), a radar (4)
/// and a refinery going up (5) with nothing to pay it with and no harvester.
fn deadlock(world: &World) -> Vec<Own> {
    vec![
        structure(world, 0, CENTRE),
        structure(world, 1, PLANT),
        structure(world, 2, BARRACKS),
        structure(world, 3, FACTORY),
        structure(world, 4, RADAR),
        going_up(structure(world, 5, REFINERY)),
    ]
}

fn sells(out: &[Command]) -> Vec<u32> {
    out.iter()
        .filter_map(|c| match c {
            Command::Sell { structure } => Some(structure.index()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_sale_refunds_are_the_simulations_at_the_current_hit_points() {
    let (world, _) = rig_rebuild();
    let lens = Lens::new(&world, P0);
    // The shipped prices at 500 thousandths: the vehicle factory 750, the radar 450, the barracks 200.
    assert_eq!(lens.sale_refund(FACTORY, 1000, 1000), Some(750));
    assert_eq!(lens.sale_refund(RADAR, 700, 700), Some(450));
    assert_eq!(lens.sale_refund(BARRACKS, 700, 700), Some(200));
    // The current hit points count: a factory at a tenth of its hit points pays a tenth.
    assert_eq!(lens.sale_refund(FACTORY, 100, 1000), Some(75));
    // A world without sale rules (`ai_economy`) answers nothing.
    let (plain, _) = rig();
    assert_eq!(Lens::new(&plain, P0).sale_refund(FACTORY, 1000, 1000), None);
}

#[test]
fn the_cheapest_sufficient_sale_wins_and_a_sum_is_taken_only_when_none_suffices() {
    let id = |i| EntityId::new(i, 0);
    let list = vec![(750, 3, id(3)), (450, 4, id(4)), (200, 2, id(2))];
    // One suffices: the smallest refund that covers it.
    assert_eq!(economy::pick_sales(list.clone(), 150), [id(2)]);
    assert_eq!(economy::pick_sales(list.clone(), 200), [id(2)]);
    assert_eq!(economy::pick_sales(list.clone(), 201), [id(4)]);
    assert_eq!(economy::pick_sales(list.clone(), 451), [id(3)]);
    assert_eq!(economy::pick_sales(list.clone(), 750), [id(3)]);
    // None suffices alone: the smallest first until the sum covers it.
    assert_eq!(
        economy::pick_sales(list.clone(), 751),
        [id(2), id(4), id(3)]
    );
    assert_eq!(economy::pick_sales(list.clone(), 650), [id(3)]);
    assert_eq!(
        economy::pick_sales(list.clone(), 1400),
        [id(2), id(4), id(3)]
    );
    // All together fall short: nothing.
    assert_eq!(economy::pick_sales(list.clone(), 1401), []);
    assert_eq!(economy::pick_sales(Vec::new(), 1), []);
    // Ties: the later goal entry first, then the lower id.
    let tie = vec![(450, 3, id(8)), (450, 5, id(9)), (450, 5, id(7))];
    assert_eq!(economy::pick_sales(tie, 400), [id(7)]);
}

#[test]
fn nothing_is_sold_on_the_first_stalled_turn_and_the_sales_go_out_together_on_the_second() {
    let (world, mut state) = rig_rebuild();
    let obs = observation(&world, 5000, 0, deadlock(&world));
    assert_eq!(sells(&turn(&world, &mut state, &obs)), []);
    assert_eq!(state.stalled_turns, 1);
    let obs = observation(&world, 5040, 0, deadlock(&world));
    // The refinery owes half of its price, 600: more than the radar or the barracks pay, less than the factory:
    // the one smallest sufficient sale. (The numbers: owed 600 of 1200, refunds 750, 450, 200.)
    let out = turn(&world, &mut state, &obs);
    let owed = sf_ai::budget::committed(&obs, &Lens::new(&world, P0));
    println!("owed {owed}, sells {:?}", sells(&out));
    assert_eq!(state.stalled_turns, 2);
    assert_eq!(sells(&out), [3]);
    assert_eq!(state.sales, [(EntityId::new(3, 0), Tick(5040))]);
    assert!(!state.rescue_used);
}

#[test]
fn two_stalled_turns_in_a_row_are_needed_a_turn_that_is_not_stalled_starts_the_count_again() {
    // WP9.1c-1, from the review of WP9.1b-2: "in a row" was pinned only by the digest of `ai_deadlock`.
    let (world, mut state) = rig_rebuild();
    // Stalled, not stalled (free credits: the build can be paid), stalled: the count is one again, nothing is
    // sold at the third turn; the next stalled turn is the second in a row and sells.
    let stalled = |t| observation(&world, t, 0, deadlock(&world));
    let paid = |t| observation(&world, t, 10_000, deadlock(&world));
    assert_eq!(sells(&turn(&world, &mut state, &stalled(5000))), []);
    assert_eq!(state.stalled_turns, 1);
    assert_eq!(sells(&turn(&world, &mut state, &paid(5040))), []);
    assert_eq!(state.stalled_turns, 0);
    assert_eq!(sells(&turn(&world, &mut state, &stalled(5080))), []);
    assert_eq!(state.stalled_turns, 1);
    assert_eq!(sells(&turn(&world, &mut state, &stalled(5120))), [3]);
    assert_eq!(state.stalled_turns, 2);
}

#[test]
fn the_anchor_is_never_sold_even_when_the_definitions_give_it_a_price() {
    // WP9.1c-1, from the review of WP9.1b-2: the shipped construction centre has no price, so `sale_refund`
    // says nothing about it and the exclusion was not reached. Here the building table gives it one (4,000, a
    // refund of 2,000, more than the whole debt of the refinery): were it eligible, it would be the one
    // smallest sufficient sale. It is not sold; the three that are, are.
    let mut s = load("ai_rebuild");
    let table = s.building_table.take().unwrap();
    let mut stats: Vec<sf_sim::BuildingStats> = table.iter().cloned().collect();
    for b in &mut stats {
        if b.kind == CENTRE {
            b.cost = Some(4000);
            b.build_ticks = 100;
        }
    }
    s.building_table = Some(sf_sim::BuildingTable::new(stats).unwrap());
    let f = go(&s, 1);
    let (world, mut state) = (*f.world, f.ais[0].state().clone());
    let lens = Lens::new(&world, P0);
    assert_eq!(lens.sale_refund(CENTRE, 1000, 1000), Some(2000));
    let mut own = deadlock(&world);
    own[5].building = Some(Construction {
        left: 990,
        total: 1000,
    });
    let mut sold = Vec::new();
    for t in [5000, 5040] {
        sold = sells(&turn(
            &world,
            &mut state,
            &observation(&world, t, 0, own.clone()),
        ));
    }
    // The barracks, the radar and the factory, as without a price on the centre; never the centre (id 0).
    assert_eq!(sold, [2, 4, 3]);
}

#[test]
fn when_no_one_structure_pays_enough_the_smallest_are_added_until_the_sum_does() {
    let (world, mut state) = rig_rebuild();
    // The refinery has barely started: it still owes nearly its whole price, 1,188 of 1,200.
    let mut own = deadlock(&world);
    own[5].building = Some(Construction {
        left: 990,
        total: 1000,
    });
    for t in [5000, 5040] {
        let out = turn(&world, &mut state, &observation(&world, t, 0, own.clone()));
        if t == 5040 {
            assert_eq!(sells(&out), [2, 4, 3]);
        } else {
            assert_eq!(sells(&out), []);
        }
    }
}

#[test]
fn nothing_is_sold_when_all_the_eligible_structures_together_fall_short() {
    let (world, mut state) = rig_rebuild();
    // No factory and no radar: only the barracks (200) can be sold, and the refinery owes far more.
    let own = vec![
        structure(&world, 0, CENTRE),
        structure(&world, 1, PLANT),
        structure(&world, 2, BARRACKS),
        going_up(structure(&world, 5, REFINERY)),
    ];
    for t in [5000, 5040, 5080, 5120] {
        let out = turn(&world, &mut state, &observation(&world, t, 0, own.clone()));
        assert_eq!(sells(&out), [], "tick {t}");
    }
    assert!(!state.rescue_used);
    assert!(state.stalled_turns >= 4);
}

#[test]
fn the_anchor_a_dock_a_power_plant_and_the_stalled_structure_are_never_sold() {
    // By function, for every function there is: only the anchor, the dock and the plants are kept.
    for (function, sold) in [
        (BuildingFunction::None, true),
        (BuildingFunction::Anchor, false),
        (BuildingFunction::PowerPlant, false),
        (BuildingFunction::HarvesterDock, false),
        (BuildingFunction::InfantryFactory, true),
        (BuildingFunction::VehicleFactory, true),
        (BuildingFunction::VesselFactory, true),
        (BuildingFunction::Radar, true),
        (BuildingFunction::Defence, true),
        (BuildingFunction::Decoy, true),
    ] {
        assert_eq!(economy::sellable(function), sold, "{function:?}");
    }
    // In a deadlock where every single sale falls short, the smallest are added: the barracks, the radar and
    // the factory, and never the two power plants (150 each, which would come first) or the centre.
    let (world, mut state) = rig_rebuild();
    let mut own = deadlock(&world);
    own[5].building = Some(Construction {
        left: 990,
        total: 1000,
    });
    own.push(structure(&world, 6, PLANT));
    own.sort_by_key(|o| o.id);
    let mut sold = Vec::new();
    for t in [5000, 5040] {
        sold = sells(&turn(
            &world,
            &mut state,
            &observation(&world, t, 0, own.clone()),
        ));
    }
    assert_eq!(sold, [2, 4, 3]);
    // A refinery that stands (a dock) is not sold either, although its 600 would cover a small debt that the
    // barracks cannot: a plant going up for lack of power, no harvester left, so no income comes.
    let (_, mut state) = rig_rebuild();
    let mut own = vec![
        structure(&world, 0, CENTRE),
        structure(&world, 2, BARRACKS),
        structure(&world, 7, REFINERY),
        going_up(structure(&world, 5, PLANT)),
    ];
    own[3].building = Some(Construction {
        left: 990,
        total: 1000,
    });
    own.sort_by_key(|o| o.id);
    for t in [5000, 5040, 5080] {
        let mut obs = observation(&world, t, 0, own.clone());
        obs.power = Some(PowerTotals { made: 0, used: 50 });
        assert_eq!(sells(&turn(&world, &mut state, &obs)), [], "tick {t}");
    }
    assert!(!state.rescue_used);
}

#[test]
fn a_standing_dock_with_a_harvester_means_income_and_no_sale() {
    let (world, mut state) = rig_rebuild();
    // A power plant going up while power is short, nothing free: stalled. But a refinery stands and a
    // harvester mines: income can arrive, so nothing is sold, however long it lasts.
    let mut own = vec![
        structure(&world, 0, CENTRE),
        structure(&world, 2, BARRACKS),
        structure(&world, 3, FACTORY),
        structure(&world, 4, RADAR),
        structure(&world, 6, REFINERY),
        going_up(structure(&world, 5, PLANT)),
        unit(10, HARVESTER),
    ];
    own.sort_by_key(|o| o.id);
    for t in [5000, 5040, 5080, 5120] {
        let mut obs = observation(&world, t, 0, own.clone());
        obs.power = Some(PowerTotals { made: 0, used: 50 });
        assert_eq!(sells(&turn(&world, &mut state, &obs)), [], "tick {t}");
    }
    assert!(state.stalled_turns >= 4);
    // Without the harvester there is none coming: the rescue goes.
    let mut state = rig_rebuild().1;
    own.retain(|o| o.footprint.is_some());
    let mut last = Vec::new();
    for t in [5000, 5040] {
        let mut obs = observation(&world, t, 0, own.clone());
        obs.power = Some(PowerTotals { made: 0, used: 50 });
        last = sells(&turn(&world, &mut state, &obs));
    }
    assert!(!last.is_empty());
}

#[test]
fn a_refused_sale_does_not_spend_the_rescue_and_a_started_one_does() {
    let (world, mut state) = rig_rebuild();
    let blocked = u64::from(state.profile.economy.blocked_ticks);
    let own = deadlock(&world);
    turn(
        &world,
        &mut state,
        &observation(&world, 5000, 0, own.clone()),
    );
    assert_eq!(
        sells(&turn(
            &world,
            &mut state,
            &observation(&world, 5040, 0, own.clone())
        )),
        [3]
    );
    // The next turn: the factory is neither selling nor gone, so the simulation refused: not spent, and
    // quiet until `blocked_ticks` have passed.
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 5080, 0, own.clone()),
    );
    assert_eq!(sells(&out), []);
    assert!(!state.rescue_used);
    assert_eq!(state.rescue_after, Tick(5080 + blocked));
    assert!(state.sales.is_empty());
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 5080 + blocked - 40, 0, own.clone()),
    );
    assert_eq!(sells(&out), []);
    // After it, it tries again, and this time the factory shows `selling`: spent.
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 5080 + blocked, 0, own.clone()),
    );
    assert_eq!(sells(&out), [3]);
    let mut selling = own.clone();
    selling[3].selling = true;
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 5080 + blocked + 40, 0, selling),
    );
    assert_eq!(sells(&out), []);
    assert!(state.rescue_used);
    assert!(state.sales.is_empty());
    // Spent: a later deadlock sells nothing, however long.
    for k in 2..8 {
        let t = 5080 + blocked + 40 * k;
        assert_eq!(
            sells(&turn(
                &world,
                &mut state,
                &observation(&world, t, 0, own.clone())
            )),
            []
        );
    }
    // A structure that is gone counts as started too.
    let mut state = rig_rebuild().1;
    turn(
        &world,
        &mut state,
        &observation(&world, 5000, 0, own.clone()),
    );
    turn(
        &world,
        &mut state,
        &observation(&world, 5040, 0, own.clone()),
    );
    let mut gone = own;
    gone.remove(3);
    turn(&world, &mut state, &observation(&world, 5080, 0, gone));
    assert!(state.rescue_used);
}

#[test]
fn a_structure_being_sold_is_not_counted_as_standing_by_the_construction_turn() {
    // The base of `ai_economy` at tick 2100 with its goal list closed: nothing to build. With the barracks
    // shown as being sold the goal "a barracks" is open again (and, as it needs a standing power plant, it
    // is built).
    let f = go(&load("ai_economy"), 2100);
    let world = &*f.world;
    let mut state = f.ais[0].state().clone();
    state.pending_build = None;
    state.blocked_until.clear();
    let mut obs = Observation::build(world, P0, &state.known_structures);
    obs.credits = 5000;
    assert_eq!(build_turn(world, &mut state.clone(), &obs), []);
    for o in obs.own.iter_mut().filter(|o| o.kind == BARRACKS) {
        o.selling = true;
    }
    assert_eq!(
        kinds_built(&build_turn(world, &mut state, &obs)),
        [BARRACKS]
    );
}

// ---- the scenario `ai_deadlock` --------------------------------------------------------------------

const DEADLOCK_EXPECTED: &str = include_str!("../../../assets/scenarios/ai_deadlock.expected");
/// `Ai::digest` of player 0 at the end of `ai_deadlock`.
const DEADLOCK_DIGEST: u64 = 0x9755_48de_e8c8_18a0;

#[test]
fn the_deadlock_scenario_is_pinned() {
    let s = load("ai_deadlock");
    let outcome = run(&s, &RunOptions::for_scenario(&s)).unwrap();
    assert_eq!(
        outcome.final_checksum,
        parse_checksum(DEADLOCK_EXPECTED).unwrap()
    );
    assert_eq!(outcome.ai_digests, vec![(0, DEADLOCK_DIGEST)]);
    assert_eq!(outcome, run(&s, &RunOptions::for_scenario(&s)).unwrap());
}

/// T for the deadlock, measured: the refinery lost at tick 3601 is ordered at 3610, the sales go out at the economy
/// turn of tick 3680 and it stands again at tick 4314 (T = 713); 20 percent more.
const T_DEADLOCK: u64 = 860;

#[test]
fn a_money_deadlock_is_rescued_once_by_selling_what_covers_the_refinery() {
    let s = load("ai_deadlock");
    let mut stood: BTreeMap<EntityId, (Kind, u64)> = BTreeMap::new();
    let mut delivered = BTreeMap::new();
    let f = run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        for v in w.snapshot().iter().filter(|v| v.owner == P0) {
            if w.footprint_of(v.id).is_some() && w.stands(v.id) {
                stood.entry(v.id).or_insert((v.kind, w.tick().0));
            }
        }
        delivered.insert(w.tick().0, w.ore_delivered(P0));
    })
    .unwrap();
    let f_cmds = go(&s, s.ticks);
    // The credits are at (about) zero when the refinery and the harvesters go.
    let credits_at = |t: u64| {
        let mut c = 0;
        run_watched(
            &s,
            &RunOptions {
                ticks: t,
                every: 100,
            },
            |w| c = w.credits(P0),
        )
        .unwrap();
        c
    };
    assert!(credits_at(3601) <= 10);
    // All the sales go out in one economy turn: the barracks, the radar and the vehicle factory.
    let sales: Vec<(u64, EntityId)> = f_cmds
        .ai_commands
        .iter()
        .filter_map(|(t, _, c)| match c {
            Command::Sell { structure } => Some((*t, *structure)),
            _ => None,
        })
        .collect();
    println!("the sales: {sales:?}");
    assert_eq!(
        sales,
        [
            (3680, EntityId::new(5, 0)),
            (3680, EntityId::new(8, 0)),
            (3680, EntityId::new(7, 0)),
        ]
    );
    // The refinery stands again after T; ore is delivered afterwards.
    let again = stood
        .values()
        .find(|&&(k, t)| k == REFINERY && t > 3601)
        .map(|&(_, t)| t)
        .unwrap();
    println!(
        "the refinery lost at 3601 is ordered at 3610, the sales are sent at 3680, it stands again at {again} (T = {})",
        again - 3601
    );
    assert!(again <= 3601 + T_DEADLOCK, "again at {again}");
    assert!(
        delivered[&8600] > delivered[&again],
        "{:?}",
        (delivered[&8600], delivered[&again])
    );
    // The second deadlock (the loss at 8601) sells nothing and the refinery is not rebuilt: it was ordered
    // again at 8610, paid what the credits held and stands still.
    let late = f_cmds
        .ai_commands
        .iter()
        .filter(|(t, ..)| *t > 8601)
        .map(|(t, _, c)| {
            (
                *t,
                matches!(c, Command::BuildStructure { kind, .. } if *kind == REFINERY),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(late, [(8610, true)]);
    assert!(!stood.values().any(|&(k, t)| k == REFINERY && t > 8601));
    let state = f.ais[0].state();
    assert!(state.rescue_used);
    assert!(state.sales.is_empty());
    assert_eq!(f.outcome.commands_ignored, 0);
}

// ---- WP9.7b: the wider rescue (`economy.rescue_wide`) ----------------------------------------------

const RESCUE_QUEUE_EXPECTED: &str =
    include_str!("../../../assets/scenarios/ai_rescue_queue.expected");
const RESCUE_HARVESTER_EXPECTED: &str =
    include_str!("../../../assets/scenarios/ai_rescue_harvester.expected");
/// `Ai::digest` of player 0 at the end of both `ai_rescue_*` scenarios (their army is off, so the two ends hash
/// alike).
const RESCUE_DIGEST: u64 = 0x967c_c5f3_5f37_4b88;

/// The state of `rig_rebuild` with the wider rescue on.
fn rig_wide() -> (World, sf_ai::AiState) {
    let (world, mut state) = rig_rebuild();
    state.profile.economy.rescue_wide = true;
    (world, state)
}

/// `o` with a queue of `(kind, free)` items, `paid` into the front one.
fn holding(mut o: Own, items: &[(Kind, bool)], paid: u64) -> Own {
    o.factory = Some(OwnFactory {
        queue: items.to_vec(),
        front_paid: paid,
        status: FactoryStatus::WaitingForMoney,
        rally: None,
    });
    o
}

fn cancel_of(factory: u32, index: u8) -> Command {
    Command::CancelUnit {
        factory: EntityId::new(factory, 0),
        index,
    }
}

fn sell_of(id: u32) -> Command {
    Command::Sell {
        structure: EntityId::new(id, 0),
    }
}

/// The commands of two economy turns on the same entities and credits (the first turn only counts).
fn two_turns(world: &World, state: &mut sf_ai::AiState, credits: u64, own: &[Own]) -> Vec<Command> {
    let first = turn(
        world,
        state,
        &observation(world, 5000, credits, own.to_vec()),
    );
    assert!(
        !first
            .iter()
            .any(|c| matches!(c, Command::CancelUnit { .. } | Command::Sell { .. })),
        "{first:?}"
    );
    turn(
        world,
        state,
        &observation(world, 5040, credits, own.to_vec()),
    )
}

/// The measured deadlock of case A: no radar, a new refinery (id 5) that owes its whole price, a barracks
/// (id 2, refund 200) and a factory (id 3, refund 750) with `queue` and `paid` into its front item.
fn stalled_with_queue(world: &World, queue: &[(Kind, bool)], paid: u64) -> Vec<Own> {
    let mut refinery = going_up(structure(world, 5, REFINERY));
    refinery.building = Some(Construction {
        left: 1000,
        total: 1000,
    });
    vec![
        structure(world, 0, CENTRE),
        structure(world, 1, PLANT),
        structure(world, 2, BARRACKS),
        holding(structure(world, 3, FACTORY), queue, paid),
        refinery,
    ]
}

#[test]
fn money_back_alone_cancels_the_queue_and_sells_nothing() {
    let (world, state) = rig_wide();
    let queue = [(HARVESTER, false), (LIGHT_TANK, false)];
    // The refinery owes 1,200. 100 credits and 1,100 paid: exactly enough.
    let mut s = state.clone();
    let out = two_turns(
        &world,
        &mut s,
        100,
        &stalled_with_queue(&world, &queue, 1100),
    );
    assert_eq!(out, [cancel_of(3, 1), cancel_of(3, 0)]);
    assert!(s.sales.is_empty() && !s.rescue_used);
    // One credit short: the same cancellations and one sale of the smallest refund that covers it.
    let mut s = state.clone();
    let out = two_turns(
        &world,
        &mut s,
        99,
        &stalled_with_queue(&world, &queue, 1100),
    );
    assert_eq!(out, [cancel_of(3, 1), cancel_of(3, 0), sell_of(2)]);
    assert_eq!(s.sales, [(EntityId::new(2, 0), Tick(5040))]);
    // The rescue spent: money back still works, a sale does not, and then nothing is cancelled either.
    let mut s = state.clone();
    s.rescue_used = true;
    let out = two_turns(
        &world,
        &mut s,
        100,
        &stalled_with_queue(&world, &queue, 1100),
    );
    assert_eq!(out, [cancel_of(3, 1), cancel_of(3, 0)]);
    let mut s = state.clone();
    s.rescue_used = true;
    let out = two_turns(
        &world,
        &mut s,
        99,
        &stalled_with_queue(&world, &queue, 1100),
    );
    assert_eq!(out, []);
    // Refused sales wait: money back alone does not.
    let mut s = state.clone();
    s.rescue_after = Tick(9000);
    let out = two_turns(
        &world,
        &mut s,
        99,
        &stalled_with_queue(&world, &queue, 1100),
    );
    assert_eq!(out, []);
    s.stalled_turns = 0;
    let out = two_turns(
        &world,
        &mut s,
        100,
        &stalled_with_queue(&world, &queue, 1100),
    );
    assert_eq!(out, [cancel_of(3, 1), cancel_of(3, 0)]);
}

#[test]
fn the_money_in_the_queue_makes_the_sales_cover_the_refinery_or_nothing_is_touched() {
    let (world, state) = rig_wide();
    // Barracks and factory pay 950: with 150 paid and 100 credits it is exactly 1,200; the cancellations go
    // first, the sales after them.
    let mut s = state.clone();
    let own = stalled_with_queue(&world, &[(HARVESTER, false)], 150);
    assert_eq!(
        two_turns(&world, &mut s, 100, &own),
        [cancel_of(3, 0), sell_of(2), sell_of(3)]
    );
    // One short: nothing is sold and nothing cancelled.
    let mut s = state.clone();
    assert_eq!(two_turns(&world, &mut s, 99, &own), []);
    assert!(s.sales.is_empty() && !s.rescue_used);
    // Off: the money in the queue does not count and nothing is cancelled, as before (950 < 1,200 sells nothing,
    // 1,200 paid or not).
    let mut s = state.clone();
    s.profile.economy.rescue_wide = false;
    let own = stalled_with_queue(&world, &[(HARVESTER, false)], 1100);
    assert_eq!(two_turns(&world, &mut s, 100, &own), []);
}

#[test]
fn only_ordered_units_of_every_factory_are_cancelled_from_the_back() {
    let (world, mut state) = rig_wide();
    let mut own = stalled_with_queue(
        &world,
        &[(HARVESTER, true), (LIGHT_TANK, false), (HARVESTER, false)],
        0,
    );
    own[2] = holding(structure(&world, 2, BARRACKS), &[(RIFLEMAN, false)], 1200);
    let out = two_turns(&world, &mut state, 0, &own);
    assert_eq!(out, [cancel_of(3, 2), cancel_of(3, 1), cancel_of(2, 0)]);
    // A power plant that stalls is not this case: the queue stays.
    let (world, state) = rig_wide();
    let mut own = vec![
        structure(&world, 0, CENTRE),
        holding(structure(&world, 3, FACTORY), &[(HARVESTER, false)], 1100),
        structure(&world, 4, RADAR),
        going_up(structure(&world, 5, PLANT)),
    ];
    own[3].building = Some(Construction {
        left: 1000,
        total: 1000,
    });
    let mut s = state.clone();
    for t in [5000, 5040] {
        let mut obs = observation(&world, t, 0, own.clone());
        obs.power = Some(PowerTotals { made: 0, used: 50 });
        let out = turn(&world, &mut s, &obs);
        assert!(!out.iter().any(|c| matches!(c, Command::CancelUnit { .. })));
    }
}

#[test]
fn a_cancelled_order_is_not_read_as_refused_and_a_cancelled_scout_is_not_counted() {
    let (world, mut state) = rig_wide();
    // The frozen profile has no scout; the shipped one's kind (15).
    let scout = Kind(15);
    state.profile.scout = Some(scout);
    state.units_sent = vec![(EntityId::new(3, 0), scout, Tick(4990), 0, 0)];
    state.scouts_sent = 1;
    let own = stalled_with_queue(&world, &[(scout, false)], 1200);
    assert_eq!(two_turns(&world, &mut state, 0, &own), [cancel_of(3, 0)]);
    assert!(state.units_sent.is_empty());
    assert_eq!(state.scouts_sent, 0);
}

#[test]
fn after_the_money_back_nothing_is_queued_or_cancelled_again() {
    let (world, mut state) = rig_wide();
    let own = stalled_with_queue(&world, &[(HARVESTER, false)], 1200);
    assert_eq!(two_turns(&world, &mut state, 0, &own), [cancel_of(3, 0)]);
    // The next turns: the refund is in the credits and promised to the refinery; the queue is empty.
    let own = stalled_with_queue(&world, &[], 0);
    for t in [5080, 5120, 5160] {
        let obs = observation(&world, t, 1200, own.clone());
        assert_eq!(turn(&world, &mut state, &obs), []);
        let mut out = Vec::new();
        sf_ai::production::turn(&mut state, &obs, &mut Lens::new(&world, P0), &mut out);
        assert!(
            !out.iter().any(|c| matches!(c, Command::QueueUnit { .. })),
            "{out:?}"
        );
    }
}

/// The measured deadlock of case B: a complete refinery (id 6), a factory (id 3) with `queue` and `paid`, a
/// barracks (id 2) and a radar (id 4), no harvester.
fn starved(world: &World, queue: &[(Kind, bool)], paid: u64) -> Vec<Own> {
    vec![
        structure(world, 0, CENTRE),
        structure(world, 1, PLANT),
        structure(world, 2, BARRACKS),
        holding(structure(world, 3, FACTORY), queue, paid),
        structure(world, 4, RADAR),
        structure(world, 6, REFINERY),
    ]
}

#[test]
fn a_harvester_that_cannot_be_paid_is_a_stall_of_its_own_on_the_second_turn() {
    let (world, state) = rig_wide();
    let own = starved(&world, &[(HARVESTER, false)], 500);
    // 1,100 less 500 paid: 600 credits pay it, 599 do not.
    let mut s = state.clone();
    two_turns(&world, &mut s, 600, &own);
    assert_eq!(s.stalled_turns, 0);
    let mut s = state.clone();
    let out = two_turns(&world, &mut s, 599, &own);
    assert_eq!(s.stalled_turns, 2);
    // One short: the barracks (200) covers it; the factory (750) holds the harvester and is never chosen.
    assert_eq!(out, [sell_of(2)]);
    // Off: no stall, no command.
    let mut s = state.clone();
    s.profile.economy.rescue_wide = false;
    assert_eq!(two_turns(&world, &mut s, 599, &own), []);
    assert_eq!(s.stalled_turns, 0);
    // A harvester on the map, a free one on its way, or no refinery: no stall.
    let mut with_unit = own.clone();
    with_unit.push(unit(10, HARVESTER));
    let mut free_coming = own.clone();
    free_coming[5] = holding(free_coming[5].clone(), &[(HARVESTER, true)], 0);
    let mut no_dock = own.clone();
    no_dock.pop();
    for own in [with_unit, free_coming, no_dock] {
        let mut s = state.clone();
        assert_eq!(two_turns(&world, &mut s, 0, &own), []);
        assert_eq!(s.stalled_turns, 0);
    }
}

#[test]
fn the_other_queued_units_give_their_money_to_the_harvester() {
    let (world, state) = rig_wide();
    // A tank with 500 paid in front of the harvester: 600 credits are exactly enough, so only the tank goes.
    let own = starved(&world, &[(LIGHT_TANK, false), (HARVESTER, false)], 500);
    let mut s = state.clone();
    assert_eq!(two_turns(&world, &mut s, 600, &own), [cancel_of(3, 0)]);
    assert!(s.sales.is_empty() && !s.rescue_used);
    // One short: the tank goes and the barracks is sold.
    let mut s = state.clone();
    assert_eq!(
        two_turns(&world, &mut s, 599, &own),
        [cancel_of(3, 0), sell_of(2)]
    );
}

#[test]
fn the_factory_that_holds_the_harvester_is_never_sold_and_both_others_are() {
    let (world, state) = rig_wide();
    // Barracks 200 and radar 450 are 650; with 450 paid the rest is 650: both, not the factory.
    let own = starved(&world, &[(HARVESTER, false)], 450);
    let mut s = state.clone();
    assert_eq!(two_turns(&world, &mut s, 0, &own), [sell_of(2), sell_of(4)]);
}

#[test]
fn what_the_harvester_needs_to_be_made_is_not_sold() {
    // The shipped harvester needs nothing; a production table that makes it need the radar keeps the radar:
    // 200 (barracks) does not cover 650, so the refinery route is taken instead.
    let mut sc = load("ai_rebuild");
    let table = sc.production_table.take().unwrap();
    let mut builds: Vec<sf_sim::UnitBuild> = table.iter().cloned().collect();
    for b in &mut builds {
        if b.kind == HARVESTER {
            b.requires = vec![RADAR];
        }
    }
    sc.production_table =
        Some(sf_sim::ProductionTable::new(builds, vec![(REFINERY, HARVESTER)]).unwrap());
    let f = go(&sc, 1);
    let (world, mut state) = (*f.world, f.ais[0].state().clone());
    state.profile.economy.rescue_wide = true;
    let own = starved(&world, &[(HARVESTER, false)], 450);
    let out = two_turns(&world, &mut state, 0, &own);
    assert!(!out.contains(&sell_of(4)), "{out:?}");
    assert!(out.contains(&sell_of(6)), "{out:?}");
}

/// Case B where the other sales fall short: a refinery (id 6, refund 600) and a factory with the harvester and
/// nothing else.
fn exchange_base(world: &World, paid: u64) -> Vec<Own> {
    let mut own = starved(world, &[(HARVESTER, false)], paid);
    own.retain(|o| o.kind != BARRACKS && o.kind != RADAR);
    own
}

#[test]
fn when_the_sales_fall_short_the_refinery_is_sold_for_a_new_one() {
    let (world, state) = rig_wide();
    // A new refinery costs 1,200: 600 refund plus 600 paid is exactly enough; the harvester is cancelled first.
    let mut s = state.clone();
    assert_eq!(
        two_turns(&world, &mut s, 0, &exchange_base(&world, 600)),
        [cancel_of(3, 0), sell_of(6)]
    );
    assert_eq!(s.sales, [(EntityId::new(6, 0), Tick(5040))]);
    // One short and nothing else to sell but the factory: it covers the rest (the new refinery brings the
    // harvester).
    let mut s = state.clone();
    assert_eq!(
        two_turns(&world, &mut s, 0, &exchange_base(&world, 599)),
        [cancel_of(3, 0), sell_of(6), sell_of(3)]
    );
    // One short and nothing else to sell: nothing is touched.
    let mut no_refund = exchange_base(&world, 599);
    no_refund[2].hp = 0;
    let mut s = state.clone();
    assert_eq!(two_turns(&world, &mut s, 0, &no_refund), []);
    assert!(!s.rescue_used);
    // The rescue spent: no sale, and the harvester stays queued.
    let mut s = state.clone();
    s.rescue_used = true;
    assert_eq!(
        two_turns(&world, &mut s, 0, &exchange_base(&world, 600)),
        []
    );
}

#[test]
fn the_refinery_is_not_sold_when_the_new_one_could_not_follow() {
    let (world, state) = rig_wide();
    let base = exchange_base(&world, 600);
    let mut two_docks = base.clone();
    two_docks.push(structure(&world, 7, REFINERY));
    let mut going = base.clone();
    let mut barracks = going_up(structure(&world, 8, BARRACKS));
    barracks.building = Some(Construction {
        left: 1,
        total: 1000,
    });
    going.push(barracks);
    let mut no_anchor = base.clone();
    no_anchor.remove(0);
    let mut no_plant = base.clone();
    no_plant.remove(1);
    for (name, own) in [
        ("two docks", two_docks),
        ("something going up", going),
        ("no anchor", no_anchor),
        ("no power plant", no_plant),
    ] {
        let mut s = state.clone();
        let out = two_turns(&world, &mut s, 1, &own);
        assert!(!out.contains(&sell_of(6)), "{name}: {out:?}");
    }
    let mut s = state.clone();
    s.profile.build_order.retain(|&(k, _)| k != REFINERY);
    assert_eq!(two_turns(&world, &mut s, 0, &base), []);
}

#[test]
fn a_wanted_harvester_that_is_not_queued_yet_counts_but_nothing_is_done_to_it() {
    let (world, mut state) = rig_wide();
    let own = starved(&world, &[], 0);
    let out = turn(
        &world,
        &mut state,
        &observation(&world, 5000, 0, own.clone()),
    );
    assert_eq!(state.stalled_turns, 1);
    assert!(matches!(out[..], [Command::QueueUnit { kind, .. }] if kind == HARVESTER));
    // Seen queued on the next turn: the second stalled turn, and the rescue acts.
    let own = starved(&world, &[(HARVESTER, false)], 0);
    let out = turn(&world, &mut state, &observation(&world, 5040, 0, own));
    assert_eq!(state.stalled_turns, 2);
    assert!(
        out.iter().any(|c| matches!(c, Command::Sell { .. })),
        "{out:?}"
    );
}

#[test]
fn a_refinery_going_up_that_can_be_paid_brings_the_harvester() {
    let (world, state) = rig_wide();
    let mut own = starved(&world, &[(HARVESTER, false)], 500);
    own.push(going_up(structure(&world, 7, REFINERY)));
    // It owes 600. Paid for: no stall. One short: stalled, and the sales cover the harvester and that debt.
    let mut s = state.clone();
    assert_eq!(two_turns(&world, &mut s, 600, &own), []);
    assert_eq!(s.stalled_turns, 0);
    let mut s = state.clone();
    // Harvester 600 and refinery 600 less 599 credits: 601, barracks 200 plus radar 450.
    assert_eq!(
        two_turns(&world, &mut s, 599, &own),
        [sell_of(2), sell_of(4)]
    );
}

#[test]
fn a_refinery_being_sold_is_replaced_at_once_only_with_the_wider_rescue() {
    let f = go(&load("ai_economy"), 2100);
    let world = &*f.world;
    let mut state = f.ais[0].state().clone();
    state.pending_build = None;
    state.blocked_until.clear();
    let mut obs = Observation::build(world, P0, &state.known_structures);
    obs.credits = 0;
    for o in obs.own.iter_mut().filter(|o| o.kind == REFINERY) {
        o.selling = true;
    }
    assert_eq!(build_turn(world, &mut state.clone(), &obs), []);
    state.profile.economy.rescue_wide = true;
    assert_eq!(
        kinds_built(&build_turn(world, &mut state, &obs)),
        [REFINERY]
    );
}

/// The commands the AI sends from tick `from` on that cancel or sell, with their ticks.
fn rescue_commands(f: &Finished, from: u64) -> Vec<(u64, Command)> {
    f.ai_commands
        .iter()
        .filter(|(t, _, c)| {
            *t >= from && matches!(c, Command::CancelUnit { .. } | Command::Sell { .. })
        })
        .map(|(t, _, c)| (*t, c.clone()))
        .collect()
}

/// Both scenarios of the wider rescue: pinned, the rescue's exact commands, ore delivered again, and with the
/// switch off the deadlock stays.
fn rescue_scenario(name: &str, expected: &str, commands: &[(u64, Command)]) {
    let s = load(name);
    let mut delivered = BTreeMap::new();
    let outcome = run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        delivered.insert(w.tick().0, w.ore_delivered(P0));
    })
    .unwrap();
    assert_eq!(
        outcome.outcome.final_checksum,
        parse_checksum(expected).unwrap()
    );
    assert_eq!(outcome.outcome.ai_digests, vec![(0, RESCUE_DIGEST)]);
    assert_eq!(outcome.outcome.commands_ignored, 0);
    assert_eq!(rescue_commands(&outcome, 7650), commands);
    assert!(outcome.ais[0].state().rescue_used);
    assert!(
        delivered[&12000] >= delivered[&7700] + 600,
        "{:?}",
        (delivered[&7700], delivered[&12000])
    );

    // The same script with the switch off: nothing is cancelled and no more ore arrives.
    let mut s = load(name);
    let old = s.ais[0].state().clone();
    let mut profile = old.profile.clone();
    profile.economy.rescue_wide = false;
    s.ais[0] = sf_ai::Ai::new(old.player, profile, s.ai[0].seed, old.start_sites);
    let mut delivered = BTreeMap::new();
    let off = run_watched(&s, &RunOptions::for_scenario(&s), |w| {
        delivered.insert(w.tick().0, w.ore_delivered(P0));
    })
    .unwrap();
    assert!(
        !rescue_commands(&off, 7650)
            .iter()
            .any(|(_, c)| matches!(c, Command::CancelUnit { .. }))
    );
    assert_eq!(delivered[&12000], delivered[&7700], "{name}");
}

#[test]
fn the_queue_money_scenario_ends_with_ore_delivered_again() {
    rescue_scenario(
        "ai_rescue_queue",
        RESCUE_QUEUE_EXPECTED,
        &[
            (7760, cancel_of(7, 2)),
            (7760, cancel_of(7, 1)),
            (7760, cancel_of(7, 0)),
            (7760, sell_of(7)),
        ],
    );
}

#[test]
fn the_lost_harvester_scenario_sells_the_refinery_for_a_new_one_and_mines_again() {
    rescue_scenario(
        "ai_rescue_harvester",
        RESCUE_HARVESTER_EXPECTED,
        &[
            (7720, cancel_of(7, 3)),
            (7720, cancel_of(7, 2)),
            (7720, cancel_of(7, 1)),
            (7720, cancel_of(7, 0)),
            (7720, sell_of(3)),
        ],
    );
}
