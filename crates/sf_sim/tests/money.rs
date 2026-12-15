//! Money (WP7.4, `docs/rules/economy.md`, "Money"): the store is the money pool, and a structure a
//! player builds is paid for tick by tick while it goes up. Hand-made tables, through the public
//! API, so the rules are tested apart from the shipped data (the bridge and headless tests hold
//! the shipped numbers against them).
//!
//! Map 64 x 48 of grass with one ore field (cells x 24..28, y 18..22, 100 each, no regrowth). The
//! refinery stands on (6, 20) (3 x 4, dock point (9.5, 22.5)). Player 0 has its anchor on (30, 6)
//! (2 x 2, radius 12) and player 1 its anchor on (30, 40).

use sf_math::{Fx, Vec2};
use sf_sim::save::SaveError;
use sf_sim::{
    BuildingFunction, BuildingStats, BuildingTable, Cell, Command, ConfigError, EntityId,
    Footprint, HarvestRules, HarvestStage, Kind, MAX_CREDITS_PER_ORE, MAX_INCOME_PERMILLE,
    MAX_STARTING_CREDITS, MoneyRules, OreRules, PlayerId, Side, Terrain, TerrainDef, TerrainFlags,
    TerrainId, UnitStats, UnitTable, World, WorldConfig, per_tick, tick_cost,
};

const GRASS: u8 = 0;
const ORE: u8 = 4;
const REFINERY: Kind = Kind(2);
const HARVESTER: Kind = Kind(11);
const ANCHOR: Kind = Kind(20); // 2 x 2, radius 12, not built
const PLANT: Kind = Kind(21); // 2 x 2, 40 ticks, 100 credits
const TOWER: Kind = Kind(22); // 1 x 1, 30 ticks, 250 credits
const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const PRICE: MoneyRules = MoneyRules { credits_per_ore: 1 };

const RULES: HarvestRules = HarvestRules {
    capacity: 100,
    mine_amount: 5,
    mine_period: 4,
    unload_amount: 20,
    unload_period: 3,
    search_radius: 40,
    retry_period: 20,
    call_range: 6,
    grant_timeout: 200,
    call_timeout: 10,
    max_tries: 3,
    park_distance: 4,
    park_spread: 5,
    park_near_tenths: 20,
    mine_start_tenths: 10,
    mine_reach_tenths: 15,
    mine_lose_tenths: 25,
    dock_reach_tenths: 20,
    travel_cost: 16,
    queue_cost: 100,
    switch_margin: 100,
    recheck_period: 20,
    queue_gap: 3,
    queue_start: 1,
    queue_step: 2,
    queue_rows: 8,
};

const ORE_RULES: OreRules = OreRules {
    start: 100,
    max: 120,
    regrow_amount: 0,
    regrow_period: 10,
};

fn unit(kind: Kind, w: u8, h: u8) -> UnitStats {
    UnitStats {
        kind,
        hp: 500,
        movement_class: None,
        speed_per_tick: Fx::ZERO,
        turn_per_tick: 0,
        size: Fx::ZERO,
        footprint: Some(Footprint {
            width: w,
            height: h,
        }),
        weapon_range: Fx::ZERO,
        turret_per_tick: 0,
    }
}

fn units() -> UnitTable {
    UnitTable::new(vec![
        unit(REFINERY, 3, 4),
        UnitStats {
            kind: HARVESTER,
            hp: 800,
            movement_class: Some(1),
            speed_per_tick: per_tick(Fx::from_ratio(12, 10)),
            turn_per_tick: 6,
            size: Fx::from_ratio(3, 2),
            footprint: None,
            weapon_range: Fx::ZERO,
            turret_per_tick: 0,
        },
        unit(ANCHOR, 2, 2),
        unit(PLANT, 2, 2),
        unit(TOWER, 1, 1),
    ])
    .unwrap()
}

fn entry(
    kind: Kind,
    (w, h): (u8, u8),
    function: BuildingFunction,
    ticks: u32,
    cost: Option<u32>,
    radius: u16,
) -> BuildingStats {
    BuildingStats {
        kind,
        footprint: Footprint {
            width: w,
            height: h,
        },
        function,
        exit_side: (function == BuildingFunction::HarvesterDock).then_some(Side::PosX),
        build_ticks: ticks,
        cost,
        power: 0,
        factions: 3,
        requires: vec![],
        build_radius: radius,
    }
}

fn buildings() -> BuildingTable {
    BuildingTable::new(vec![
        entry(
            REFINERY,
            (3, 4),
            BuildingFunction::HarvesterDock,
            800,
            Some(1200),
            0,
        ),
        entry(ANCHOR, (2, 2), BuildingFunction::Anchor, 0, None, 12),
        entry(
            PLANT,
            (2, 2),
            BuildingFunction::PowerPlant,
            40,
            Some(100),
            0,
        ),
        entry(TOWER, (1, 1), BuildingFunction::Defence, 30, Some(250), 0),
    ])
    .unwrap()
}

fn terrain() -> Terrain {
    let ids: Vec<u8> = (0..48u32)
        .flat_map(|y| (0..64u32).map(move |x| (x, y)))
        .map(|(x, y)| {
            if (24..28).contains(&x) && (18..22).contains(&y) {
                ORE
            } else {
                GRASS
            }
        })
        .collect();
    let defs = vec![
        TerrainDef {
            id: TerrainId(GRASS),
            flags: TerrainFlags::OPEN,
        },
        TerrainDef {
            id: TerrainId(ORE),
            flags: TerrainFlags {
                buildable: false,
                harvestable: true,
                ground: true,
            },
        },
    ];
    Terrain::from_layer(64, 48, &ids, &defs).unwrap()
}

/// Harvest rules, storage `cap` per refinery, the given starting credits: no money rules yet.
fn stored(cap: u32) -> World {
    stored_with(cap, ORE_RULES)
}

fn stored_with(cap: u32, ore: OreRules) -> World {
    World::with_terrain(WorldConfig::new(7).with_map_size(64, 48), terrain())
        .unwrap()
        .with_units(units())
        .unwrap()
        .with_buildings(buildings())
        .unwrap()
        .with_player_factions(&[(P0, 1), (P1, 2)])
        .unwrap()
        .with_ore(ore)
        .unwrap()
        .with_harvest(RULES, &[HARVESTER])
        .unwrap()
        .with_storage(&[(REFINERY, cap)])
        .unwrap()
}

/// A world with money: `start` credits for player 0 and none for player 1, each unit of ore worth
/// `price`, room for `cap` in a refinery, the two anchors placed.
fn world_with(start: u64, price: u32, cap: u32) -> World {
    let mut w = stored(cap)
        .with_money(
            MoneyRules {
                credits_per_ore: price,
            },
            &[(P0, start)],
        )
        .unwrap();
    place(&mut w, P0, ANCHOR, (30, 6));
    place(&mut w, P1, ANCHOR, (30, 40));
    w.step();
    w
}

fn world(start: u64) -> World {
    world_with(start, 1, 2000)
}

fn place(w: &mut World, owner: PlayerId, kind: Kind, cell: (u32, u32)) {
    let tick = w.tick();
    w.schedule(
        tick,
        owner,
        Command::PlaceStructure {
            kind,
            cell: Cell::new(cell.0, cell.1),
            owner,
        },
    )
    .unwrap();
}

fn build(w: &mut World, player: PlayerId, kind: Kind, cell: (u32, u32)) -> EntityId {
    let tick = w.tick();
    w.schedule(
        tick,
        player,
        Command::BuildStructure {
            kind,
            cell: Cell::new(cell.0, cell.1),
        },
    )
    .unwrap();
    w.step();
    w.occupant_at(Cell::new(cell.0, cell.1))
        .expect("the structure was placed")
}

fn spawn_harvester(w: &mut World, pos: (i32, i32)) {
    spawn_harvester_of(w, P0, pos);
}

fn spawn_harvester_of(w: &mut World, owner: PlayerId, pos: (i32, i32)) {
    let tick = w.tick();
    w.schedule(
        tick,
        owner,
        Command::SpawnUnit {
            kind: HARVESTER,
            pos: Vec2::new(
                Fx::from_int(pos.0) + Fx::HALF,
                Fx::from_int(pos.1) + Fx::HALF,
            ),
            owner,
        },
    )
    .unwrap();
}

fn run(w: &mut World, ticks: u64) {
    for _ in 0..ticks {
        w.step();
    }
}

fn run_until(w: &mut World, limit: u64, mut stop: impl FnMut(&World) -> bool) -> u64 {
    for n in 0..limit {
        if stop(w) {
            return n;
        }
        w.step();
    }
    panic!("not reached within {limit} ticks");
}

fn left(w: &World, id: EntityId) -> u32 {
    w.construction_of(id).map_or(0, |c| c.left)
}

// ---- the arithmetic -------------------------------------------------------------------------

#[test]
fn the_ticks_of_a_build_add_up_to_exactly_the_price() {
    for (cost, total) in [
        (100, 40),
        (250, 30),
        (1, 1),
        (1, 50),
        (7, 3),
        (1200, 800),
        (999_999, 997),
        (u32::MAX, 5000),
        (0, 10),
    ] {
        let sum: u64 = (0..total).map(|k| tick_cost(cost, total, k)).sum();
        assert_eq!(sum, u64::from(cost), "{cost} over {total}");
        // No tick costs more than the price spread evenly, rounded up.
        let most = u64::from(cost).div_ceil(u64::from(total));
        assert!(
            (0..total).all(|k| tick_cost(cost, total, k) <= most),
            "{cost} over {total}"
        );
    }
    // The remainder falls on the later ticks: 7 over 3 is 2, 2, 3 with the floor of the running
    // total (0, 2, 4, 7).
    assert_eq!(
        (0..3).map(|k| tick_cost(7, 3, k)).collect::<Vec<_>>(),
        [2, 2, 3]
    );
    assert_eq!(tick_cost(7, 0, 0), 0);
}

// ---- configuration --------------------------------------------------------------------------

#[test]
fn money_is_given_once_after_the_storage_rules_and_before_the_start() {
    let start = [(P0, 500)];
    // Without storage rules (the store is the pool).
    let no_storage = World::with_terrain(WorldConfig::new(7).with_map_size(64, 48), terrain())
        .unwrap()
        .with_units(units())
        .unwrap()
        .with_buildings(buildings())
        .unwrap()
        .with_harvest(RULES, &[HARVESTER])
        .unwrap();
    assert_eq!(
        no_storage.with_money(PRICE, &start).unwrap_err(),
        ConfigError::Money
    );
    // Twice.
    let once = stored(100).with_money(PRICE, &start).unwrap();
    assert!(once.has_money());
    assert_eq!(
        once.with_money(PRICE, &start).unwrap_err(),
        ConfigError::Money
    );
    // After the start.
    let mut started = stored(100);
    started.step();
    assert_eq!(
        started.with_money(PRICE, &start).unwrap_err(),
        ConfigError::Money
    );
    // A price of zero or above the maximum, too many starting credits, a player twice.
    let bad_price = |p| MoneyRules { credits_per_ore: p };
    assert_eq!(
        stored(100).with_money(bad_price(0), &start).unwrap_err(),
        ConfigError::Money
    );
    assert_eq!(
        stored(100)
            .with_money(bad_price(MAX_CREDITS_PER_ORE + 1), &start)
            .unwrap_err(),
        ConfigError::Money
    );
    assert!(
        stored(100)
            .with_money(bad_price(MAX_CREDITS_PER_ORE), &start)
            .is_ok()
    );
    assert_eq!(
        stored(100)
            .with_money(PRICE, &[(P0, MAX_STARTING_CREDITS + 1)])
            .unwrap_err(),
        ConfigError::Money
    );
    assert!(
        stored(100)
            .with_money(PRICE, &[(P0, MAX_STARTING_CREDITS)])
            .is_ok()
    );
    assert_eq!(
        stored(100)
            .with_money(PRICE, &[(P0, 5), (P0, 6)])
            .unwrap_err(),
        ConfigError::Money
    );
    // Not given: no money.
    assert!(!stored(100).has_money());
    assert_eq!(stored(100).money_rules(), None);
}

#[test]
fn each_player_starts_with_its_own_credits() {
    let w = stored(100)
        .with_money(PRICE, &[(P1, 70), (P0, 500)])
        .unwrap();
    assert_eq!((w.credits(P0), w.credits(P1)), (500, 70));
    assert_eq!(w.credits(PlayerId(2)), 0);
    assert_eq!(w.money_rules(), Some(PRICE));
    // The store is the pool: it is the stored ore too, and nothing has been spent.
    assert_eq!(w.ore_stored(P0), 500);
    assert_eq!((w.credits_spent(P0), w.credits_spent(P1)), (0, 0));
}

// ---- paying while building ------------------------------------------------------------------

#[test]
fn a_structure_drains_its_price_over_its_build_time() {
    let mut w = world(1000);
    let plant = build(&mut w, P0, PLANT, (34, 6));
    // Placed in this tick's commands: nothing is paid yet; the first payment is the next tick.
    assert_eq!((w.credits(P0), left(&w, plant)), (1000, 40));
    let mut seen = vec![];
    for _ in 0..40 {
        w.step();
        seen.push(w.credits(P0));
    }
    // 100 credits over 40 ticks: 2, 3, 2, 3, ... (the floor of 2.5 per tick, running).
    let expected: Vec<u64> = (1..=40u64).map(|k| 1000 - 100 * k / 40).collect();
    assert_eq!(seen, expected);
    assert!(w.stands(plant));
    assert_eq!(w.credits(P0), 900);
    assert_eq!(w.credits_spent(P0), 100);
    // Completed: nothing more is paid.
    run(&mut w, 30);
    assert_eq!(w.credits(P0), 900);
    assert!(w.stalled().is_empty());
}

#[test]
fn it_is_the_owner_who_pays() {
    let mut w = world(1000);
    // Player 1 has no credits at all: its structure waits, player 0's is not touched.
    let theirs = build(&mut w, P1, PLANT, (34, 40));
    let ours = build(&mut w, P0, PLANT, (34, 6));
    run(&mut w, 60);
    assert_eq!(left(&w, theirs), 40);
    assert!(w.is_stalled(theirs));
    assert!(w.stands(ours));
    assert_eq!((w.credits(P0), w.credits(P1)), (900, 0));
    assert_eq!((w.credits_spent(P0), w.credits_spent(P1)), (100, 0));
}

#[test]
fn construction_pauses_without_money_and_goes_on_when_money_arrives() {
    // 30 credits for a plant of 100: it runs while it can pay (the running total reaches 30 after
    // 12 ticks: 100 * 12 / 40 = 30) and then waits.
    let mut w = world(30);
    let plant = build(&mut w, P0, PLANT, (34, 6));
    run(&mut w, 12);
    assert_eq!((left(&w, plant), w.credits(P0)), (28, 0));
    assert!(w.stalled().is_empty());
    // Out of money: nothing moves, not the progress, not the credits, however long it waits.
    for _ in 0..100 {
        w.step();
        assert_eq!(left(&w, plant), 28);
        assert!(w.is_stalled(plant));
        assert_eq!(w.stalled(), [plant]);
    }
    assert_eq!(w.credits(P0), 0);
    assert!(!w.stands(plant));
    // Ore arrives: a refinery, a harvester and the first unload put credits in the store, and the
    // plant goes on from where it stopped.
    place(&mut w, P0, REFINERY, (6, 20));
    spawn_harvester(&mut w, (14, 22));
    let waited = run_until(&mut w, 3000, |w| left(w, plant) < 28);
    assert!(waited > 0);
    assert!(w.credits_spent(P0) > 30);
    run_until(&mut w, 3000, |w| w.stands(plant));
    // The whole price was paid, once: 100 spent, and the rest of the ore is still in the store.
    assert_eq!(w.credits_spent(P0), 100);
    assert_eq!(w.credits(P0), w.ore_delivered(P0) - 70);
}

#[test]
fn a_tick_that_cannot_be_paid_in_full_is_not_paid_in_part() {
    // Price 7 over 3 ticks is 2, 2, 3. With 6 credits the third tick (3) cannot be paid: 4 are
    // spent, 2 stay, and the structure waits one tick short of complete.
    let mut w = world(6);
    // A tower is 250 over 30 ticks; use the plant with the price in mind instead: 100 over 40
    // is 2 or 3 per tick. With 6 credits: 2 + 3 + 2 = 7 > 6, so after 2 ticks (5 spent) the third
    // tick (2) fits (7)? No: 6 - 5 = 1 < 2.
    let plant = build(&mut w, P0, PLANT, (34, 6));
    run(&mut w, 10);
    assert_eq!(w.credits_spent(P0), 5);
    assert_eq!(w.credits(P0), 1);
    assert_eq!(left(&w, plant), 38);
    assert!(w.is_stalled(plant));
}

#[test]
fn with_too_little_money_for_two_the_lower_slot_is_paid_first() {
    // A tower is 250 over 30 ticks: the running total after 1, 2, 3 ticks is 8, 16, 25, so the
    // ticks cost 8, 8, 9. With 25 credits: in the first tick both pay 8 (9 left), in the second
    // the lower slot pays 8 (1 left) and the higher cannot, and from then on neither can.
    let mut w = world(25);
    let first = build(&mut w, P0, TOWER, (34, 6));
    let second = build(&mut w, P0, TOWER, (36, 6));
    assert!(first.index() < second.index());
    run(&mut w, 20);
    assert_eq!((left(&w, first), left(&w, second)), (28, 29));
    assert_eq!((w.credits(P0), w.credits_spent(P0)), (1, 24));
    assert_eq!(w.stalled(), [first, second]);
}

#[test]
fn mission_objects_cost_nothing() {
    let mut w = world(10);
    place(&mut w, P0, TOWER, (34, 6));
    run(&mut w, 3);
    let tower = w.occupant_at(Cell::new(34, 6)).unwrap();
    assert!(w.stands(tower));
    assert_eq!((w.credits(P0), w.credits_spent(P0)), (10, 0));
}

#[test]
fn what_was_paid_for_a_structure_destroyed_half_built_is_not_refunded() {
    let mut w = world(1000);
    let plant = build(&mut w, P0, PLANT, (34, 6));
    run(&mut w, 20);
    assert_eq!(w.credits(P0), 950);
    // The removal runs in the commands of the next step, after that step's payment: 21 ticks paid.
    let tick = w.tick();
    w.schedule(tick, P0, Command::Despawn { id: plant })
        .unwrap();
    run(&mut w, 40);
    assert!(w.construction_of(plant).is_none());
    assert_eq!((w.credits(P0), w.credits_spent(P0)), (948, 52));
    assert!(w.stalled().is_empty());
}

#[test]
fn a_world_without_money_rules_builds_for_free_and_never_stalls() {
    let mut w = stored(2000);
    place(&mut w, P0, ANCHOR, (30, 6));
    w.step();
    let plant = build(&mut w, P0, PLANT, (34, 6));
    run(&mut w, 40);
    assert!(w.stands(plant));
    assert_eq!((w.credits(P0), w.credits_spent(P0)), (0, 0));
    assert!(w.stalled().is_empty());
    assert!(!w.has_money());
}

// ---- the store is the pool ------------------------------------------------------------------

#[test]
fn a_unit_of_ore_is_worth_its_price_and_the_store_counts_credits() {
    // 3 credits a unit, room for 300 credits: 100 units fit and the bite is cut to the whole
    // units that fit. After the first load of 100 units the store holds 300.
    let mut w = world_with(0, 3, 400);
    place(&mut w, P0, REFINERY, (6, 20));
    spawn_harvester(&mut w, (14, 22));
    run_until(&mut w, 3000, |w| w.ore_delivered(P0) > 0);
    run_until(&mut w, 3000, |w| w.ore_delivered(P0) >= 100);
    assert_eq!(w.credits(P0), 3 * w.ore_delivered(P0));
    // 400 of room is 133 whole units (399 credits), never 400.
    run(&mut w, 3000);
    assert_eq!(w.storage_capacity(P0), 400);
    assert_eq!(w.ore_delivered(P0), 133);
    assert_eq!(w.credits(P0), 399);
}

#[test]
fn spending_makes_room_and_a_waiting_harvester_unloads() {
    // A store of 100, full of starting credits: the harvester comes back loaded and waits in the
    // bay. A structure that costs money opens room as it is built, and the load goes in.
    let mut w = world_with(100, 1, 100);
    place(&mut w, P0, REFINERY, (6, 20));
    spawn_harvester(&mut w, (14, 22));
    run_until(&mut w, 3000, |w| {
        w.harvester_of(EntityId::new(3, 0))
            .is_some_and(|h| h.stage == HarvestStage::Unloading && h.load == RULES.capacity)
    });
    run(&mut w, 200);
    assert_eq!((w.credits(P0), w.ore_delivered(P0)), (100, 0));
    // Now spend.
    let tower = build(&mut w, P0, TOWER, (34, 6));
    // The first ore goes in while the tower is still going up: spending made the room.
    run_until(&mut w, 200, |w| w.ore_delivered(P0) > 0);
    assert!(left(&w, tower) > 0, "the room came from the first payments");
    assert!(w.credits_spent(P0) > 0);
    // The tower is paid in full (it waits when the room has not been refilled yet), and the books
    // balance: 100 at the start, plus the ore delivered, minus the 250 spent.
    run_until(&mut w, 3000, |w| w.stands(tower));
    assert_eq!(w.credits_spent(P0), 250);
    assert_eq!(w.credits(P0), 100 + w.ore_delivered(P0) - 250);
}

#[test]
fn starting_credits_above_the_capacity_stay_and_fill_nothing_more() {
    // 500 starting credits against a capacity of 100: the store holds more than its capacity, the
    // harvester waits with its load, and nothing is clamped.
    let mut w = world_with(500, 1, 100);
    place(&mut w, P0, REFINERY, (6, 20));
    spawn_harvester(&mut w, (14, 22));
    run(&mut w, 1500);
    assert_eq!((w.credits(P0), w.storage_capacity(P0)), (500, 100));
    assert_eq!(w.ore_delivered(P0), 0);
}

// ---- determinism ----------------------------------------------------------------------------

#[test]
fn the_same_run_gives_the_same_checksums_and_credits_change_them() {
    let run_one = |start: u64| {
        let mut w = world(start);
        build(&mut w, P0, PLANT, (34, 6));
        run(&mut w, 50);
        (w.checksum(), w.credits(P0))
    };
    assert_eq!(run_one(1000), run_one(1000));
    assert_ne!(run_one(1000).0, run_one(1001).0);
}

// ---- the income bonus (WP9.4b-1) ------------------------------------------------------------

/// The world before it starts: money (`price` a unit, 0 starting credits), then the bonus when
/// given.
fn unstarted_bonus(price: u32, bonus: Option<&[(PlayerId, u32)]>) -> World {
    let w = stored(2000)
        .with_money(
            MoneyRules {
                credits_per_ore: price,
            },
            &[],
        )
        .unwrap();
    match bonus {
        Some(b) => w.with_income_bonus(b).unwrap(),
        None => w,
    }
}

/// Anchors, a refinery and one harvester of player 0 on the world, one step taken.
fn start_mining(mut w: World) -> World {
    place(&mut w, P0, ANCHOR, (30, 6));
    place(&mut w, P1, ANCHOR, (30, 40));
    place(&mut w, P0, REFINERY, (6, 20));
    spawn_harvester(&mut w, (14, 22));
    w.step();
    w
}

/// The closed form the rule is written as: `d * price * permille / 1000` credits on top of the
/// `d * price` the ore is worth. Written out here on purpose, not taken from the game.
fn closed_form(d: u64, price: u64, permille: u64) -> u64 {
    d * price + d * price * permille / 1000
}

#[test]
fn the_income_bonus_is_given_once_after_money_and_before_the_start() {
    let bonus = [(P0, 500)];
    // Without money rules (storage only).
    assert_eq!(
        stored(100).with_income_bonus(&bonus).unwrap_err(),
        ConfigError::IncomeBonus
    );
    // Twice.
    let once = unstarted_bonus(1, Some(&bonus));
    assert_eq!(once.income_bonus(P0), 500);
    assert_eq!(once.income_bonus(P1), 0);
    assert_eq!(
        once.with_income_bonus(&bonus).unwrap_err(),
        ConfigError::IncomeBonus
    );
    // After the start.
    let mut started = unstarted_bonus(1, None);
    started.step();
    assert_eq!(
        started.with_income_bonus(&bonus).unwrap_err(),
        ConfigError::IncomeBonus
    );
    // With a queued command and no step taken (tick 0, no entity yet).
    let mut queued = unstarted_bonus(1, None);
    place(&mut queued, P0, ANCHOR, (30, 6));
    assert_eq!(
        queued.with_income_bonus(&bonus).unwrap_err(),
        ConfigError::IncomeBonus
    );
    // A player twice, an unknown player (no faction), a permille of 0 and one above the limit.
    for bad in [
        vec![(P0, 100), (P0, 200)],
        vec![(PlayerId(5), 100)],
        vec![(P0, 0)],
        vec![(P0, MAX_INCOME_PERMILLE + 1)],
    ] {
        assert_eq!(
            unstarted_bonus(1, None)
                .with_income_bonus(&bad)
                .unwrap_err(),
            ConfigError::IncomeBonus,
            "{bad:?}"
        );
    }
    // The limits themselves and the order of the list are fine; the list is kept ascending.
    assert_eq!(MAX_INCOME_PERMILLE, 1000);
    let both = unstarted_bonus(1, Some(&[(P1, 1000), (P0, 1)]));
    assert_eq!((both.income_bonus(P0), both.income_bonus(P1)), (1, 1000));
    assert_eq!(
        both.rules_digest(),
        unstarted_bonus(1, Some(&[(P0, 1), (P1, 1000)])).rules_digest()
    );
    // An empty list is nothing: it hashes as no call and leaves room for a real one.
    let empty = unstarted_bonus(1, Some(&[]));
    assert_eq!(
        empty.rules_digest(),
        unstarted_bonus(1, None).rules_digest()
    );
    assert!(empty.with_income_bonus(&bonus).is_ok());
}

/// Credits follow the closed form on every tick of a long run (no drift), at a price and permille
/// that leave a remainder at nearly every unload; the ore counter stays in units of ore, and a
/// player without a bonus is paid the plain price.
#[test]
fn the_bonus_follows_the_closed_form_on_every_tick_without_drift() {
    for (price, permille) in [(3u32, 333u32), (1, 1), (2, 1000), (7, 999)] {
        let mut w = start_mining(unstarted_bonus(price, Some(&[(P0, permille)])));
        let mut seen_remainder = false;
        let mut last = 0;
        for _ in 0..4000 {
            w.step();
            let d = w.ore_delivered(P0);
            assert_eq!(
                w.credits(P0),
                closed_form(d, u64::from(price), u64::from(permille)),
                "price {price}, permille {permille}, delivered {d}"
            );
            seen_remainder |= d != last && !(d * u64::from(price * permille)).is_multiple_of(1000);
            last = d;
        }
        assert!(last >= 100, "enough ore went through: {last}");
        assert!(seen_remainder || permille == 1000);
        assert_eq!(w.credits(P1), 0);
    }
    // The same run without the bonus pays the plain price, and with the bonus on player 1 only,
    // player 0 is paid the plain price as well.
    for bonus in [None, Some(&[(P1, 500)][..])] {
        let mut w = start_mining(unstarted_bonus(3, bonus));
        run(&mut w, 1500);
        assert!(w.ore_delivered(P0) > 0);
        assert_eq!(w.credits(P0), 3 * w.ore_delivered(P0));
    }
}

/// A save in the middle of an unload, at a tick where the bonus of the whole units delivered has
/// a remainder, restores onto a fresh world with the same bonus: the same checksum on every
/// tick after, and the same bytes at the end.
#[test]
fn a_save_in_the_middle_of_an_unload_restores_to_the_same_run() {
    let build = |bonus: Option<&[(PlayerId, u32)]>| unstarted_bonus(3, bonus);
    let bonus = [(P0, 333)];
    let mut w = start_mining(build(Some(&bonus)));
    // Part way through the second unload: something delivered, the harvester still unloading.
    // (A load is 100 units and a bite 20, so a delivered count that is not a multiple of 100 is
    // part way through an unload.)
    run_until(&mut w, 3000, |w| {
        let d = w.ore_delivered(P0);
        d >= 140 && !d.is_multiple_of(100)
    });
    assert_ne!(w.ore_delivered(P0) * 3 * 333 % 1000, 0);
    let bytes = w.save().unwrap();
    let mut back = World::restore(build(Some(&bonus)), &bytes).unwrap();
    assert_eq!(back.checksum(), w.checksum());
    assert_eq!(back.credits(P0), w.credits(P0));
    for _ in 0..800 {
        w.step();
        back.step();
        assert_eq!(back.checksum(), w.checksum(), "tick {}", w.tick().0);
    }
    assert_eq!(back.save().unwrap(), w.save().unwrap());
    assert!(w.ore_delivered(P0) > 140);
    // The bonus is a rule: a world without it, or with another permille, refuses the save.
    assert_eq!(
        World::restore(build(None), &bytes).unwrap_err(),
        SaveError::Rules
    );
    for other in [[(P0, 334)], [(P0, 1)]] {
        assert_eq!(
            World::restore(build(Some(&other)), &bytes).unwrap_err(),
            SaveError::Rules
        );
    }
    assert_eq!(
        World::restore(build(Some(&[(P1, 333)])), &bytes).unwrap_err(),
        SaveError::Rules
    );
    // And a save of a world without the bonus does not restore onto one with it.
    let plain = start_mining(build(None)).save().unwrap();
    assert_eq!(
        World::restore(build(Some(&bonus)), &plain).unwrap_err(),
        SaveError::Rules
    );
}

/// A world built without the call hashes as before WP9.4b-1: the literals are the digest of the
/// unstarted world and the checksum after a run in which player 0 delivers ore (the value on main
/// before this WP). The bonus, when on, moves both, and another permille moves them again.
#[test]
fn a_world_without_the_bonus_hashes_as_before() {
    let plain = unstarted_bonus(3, None);
    assert_eq!(plain.rules_digest(), DIGEST_WITHOUT);
    let mut w = start_mining(plain);
    run(&mut w, 600);
    assert!(w.ore_delivered(P0) > 0);
    assert_eq!(w.checksum(), CHECKSUM_WITHOUT);
    let mut sums = Vec::new();
    for permille in [1u32, 333] {
        let on = unstarted_bonus(3, Some(&[(P0, permille)]));
        assert_ne!(on.rules_digest(), DIGEST_WITHOUT);
        let mut w = start_mining(on);
        let before = w.checksum();
        run(&mut w, 600);
        assert_ne!(w.checksum(), CHECKSUM_WITHOUT);
        sums.push((before, w.checksum()));
    }
    assert_ne!(sums[0], sums[1]);
    // At the start (nothing delivered) the bonus is already in the checksum: it is a rule.
    let off_start = start_mining(unstarted_bonus(3, None)).checksum();
    assert_ne!(sums[0].0, off_start);
}

/// Measured on main 71d7dc5, before this WP existed.
const DIGEST_WITHOUT: u64 = 0x6665_31e9_dc2f_c00d;
const CHECKSUM_WITHOUT: u64 = 0xfce3_2972_a66e_37a6;

/// A world with two harvesting players: player 1 has its own refinery on the same field.
fn start_two(w: World) -> World {
    let mut w = w;
    place(&mut w, P0, ANCHOR, (30, 6));
    place(&mut w, P1, ANCHOR, (30, 40));
    place(&mut w, P0, REFINERY, (6, 20));
    place(&mut w, P1, REFINERY, (6, 26));
    spawn_harvester_of(&mut w, P0, (14, 22));
    spawn_harvester_of(&mut w, P1, (14, 24));
    w.step();
    w
}

/// The credits of both players follow their own permille (a bonus read from the wrong list
/// entry fails here) and the hashes of a world with the bonus on are pinned: the digest and the
/// checksum with one player and with two, so a dropped tag, length or player byte moves a literal.
#[test]
fn the_hashes_with_the_bonus_on_are_pinned() {
    let one = unstarted_bonus(3, Some(&[(P0, 333)]));
    let two = unstarted_bonus(3, Some(&[(P0, 333), (P1, 999)]));
    assert_eq!(one.rules_digest(), DIGEST_ONE);
    assert_eq!(two.rules_digest(), DIGEST_TWO);
    let mut a = start_two(one);
    let mut b = start_two(two);
    run(&mut a, 700);
    run(&mut b, 700);
    for w in [&a, &b] {
        assert!(w.ore_delivered(P0) > 0 && w.ore_delivered(P1) > 0);
    }
    let paid = |w: &World, p: PlayerId, m: u64| closed_form(w.ore_delivered(p), 3, m);
    assert_eq!(a.credits(P0), paid(&a, P0, 333));
    assert_eq!(a.credits(P1), paid(&a, P1, 0));
    assert_eq!(b.credits(P0), paid(&b, P0, 333));
    assert_eq!(b.credits(P1), paid(&b, P1, 999));
    assert_eq!(a.checksum(), CHECKSUM_ONE);
    assert_eq!(b.checksum(), CHECKSUM_TWO);
}

/// Only an unload earns the bonus: starting credits, and what construction spends, are as without.
#[test]
fn starting_money_and_construction_payments_ignore_the_bonus() {
    let make = |bonus: Option<&[(PlayerId, u32)]>| {
        let w = stored(2000)
            .with_money(PRICE, &[(P0, 500), (P1, 70)])
            .unwrap();
        let mut w = match bonus {
            Some(b) => w.with_income_bonus(b).unwrap(),
            None => w,
        };
        place(&mut w, P0, ANCHOR, (30, 6));
        place(&mut w, P1, ANCHOR, (30, 40));
        w.step();
        w
    };
    let mut on = make(Some(&[(P0, 1000), (P1, 1000)]));
    let mut off = make(None);
    assert_eq!((on.credits(P0), on.credits(P1)), (500, 70));
    let (t_on, t_off) = (
        build(&mut on, P0, TOWER, (34, 6)),
        build(&mut off, P0, TOWER, (34, 6)),
    );
    run(&mut on, 60);
    run(&mut off, 60);
    assert!(on.stands(t_on) && off.stands(t_off));
    for w in [&on, &off] {
        assert_eq!((w.credits(P0), w.credits_spent(P0)), (250, 250));
        assert_eq!(w.credits(P1), 70);
    }
}

/// Many unloads (three harvesters on a regrowing field, a huge store): the credits equal the
/// closed form after every tick, and the number of unloads is counted.
#[test]
fn the_closed_form_holds_over_hundreds_of_unloads() {
    let regrow = OreRules {
        start: 100,
        max: 120,
        regrow_amount: 5,
        regrow_period: 10,
    };
    let w = stored_with(1_000_000, regrow)
        .with_money(MoneyRules { credits_per_ore: 3 }, &[])
        .unwrap()
        .with_income_bonus(&[(P0, 333)])
        .unwrap();
    let mut w = start_mining(w);
    spawn_harvester(&mut w, (15, 22));
    spawn_harvester(&mut w, (16, 22));
    w.step();
    let (mut unloads, mut last) = (0u32, 0u64);
    for _ in 0..20_000 {
        w.step();
        let d = w.ore_delivered(P0);
        unloads += u32::from(d != last);
        last = d;
        assert_eq!(w.credits(P0), closed_form(d, 3, 333), "delivered {d}");
    }
    assert!(unloads >= 300, "unloads: {unloads}");
}

/// A full store: the room is counted before the bite, so the last bite can overshoot the capacity
/// of 2000, but by at most the bonus of one bite (20 units at price 7, 999 per mille: 139.86 credits, so a bite adds
/// 139 or 140; the bound is the ceiling).
#[test]
fn a_full_store_overshoots_by_at_most_one_bite_of_bonus() {
    let mut w = start_mining(unstarted_bonus(7, Some(&[(P0, 999)])));
    let bite_bonus = (u64::from(RULES.unload_amount) * 7 * 999).div_ceil(1000);
    let mut highest = 0;
    for _ in 0..6000 {
        w.step();
        highest = highest.max(w.credits(P0));
        assert!(w.credits(P0) <= 2000 + bite_bonus, "{}", w.credits(P0));
    }
    assert!(
        highest > 2000,
        "the store filled up and overshot: {highest}"
    );
}

const DIGEST_ONE: u64 = 0xfa51_ece3_3d61_83f7;
const DIGEST_TWO: u64 = 0x9d66_ebbc_578e_372b;
const CHECKSUM_ONE: u64 = 0xb63a_9437_1f17_1806;
const CHECKSUM_TWO: u64 = 0x068f_82aa_bf5b_8a4a;
