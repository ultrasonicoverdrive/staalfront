//! The economy, building, production, power and (WP13.1c-3a) repair, sale and match-outcome
//! scenarios of CI run through save and restore (WP13.1c-2, `docs/rules/save.md`).
//!
//! Every [`EVERY`] ticks the world is saved and restored onto a fresh world built from the same
//! scenario, and the run goes on with the restored one (the runner is `common/saves.rs`). The final
//! checksum is the committed `<name>.expected` pin and every resave is byte for byte the save. Each
//! scenario names the states it claims to carry across; the run saves besides at ticks where a
//! claim holds and asserts it there, in the world and the restored one.
//!
//! `every_tick_<name>` (one per scenario, `#[ignore]`, release) saves, restores and resaves after
//! every tick of each (a save the game writes must always restore). `the_coverage_record_is_pinned` keeps
//! which saved fields some scenario saves non-default; the others have a round trip of their own in
//! `crates/sf_sim/src/save/economy_tests.rs`.

mod common;

use std::collections::BTreeSet;
use std::sync::OnceLock;

use common::saves::*;
use common::scenario_path;
use sf_headless::scenario::Scenario;

const HARVEST: &[Claim] = &[
    ORE_CHANGED,
    HARVESTING,
    RETURNING,
    UNLOADING,
    CARRYING,
    DOCK_QUEUE,
    DOCK_INBOX,
    BAY_RESERVED,
    DELIVERED,
    ROUTES,
];

/// The scenarios that save since WP13.1c-2 (and `repair_sell` since WP13.1c-3a), with the states
/// each carries across its saves.
const SCENARIOS: [(&str, &[Claim]); 12] = [
    ("placement", &[CONSTRUCTING, ECONOMY_REPORTS]),
    ("construction", &[CONSTRUCTING, ECONOMY_REPORTS]),
    ("ore_256", &[ORE_CHANGED]),
    ("harvest", HARVEST),
    ("storage", HARVEST),
    ("money", HARVEST),
    (
        "production",
        &[
            FACTORY,
            PRODUCING,
            RALLY,
            SPENT,
            STORED,
            RETURNING,
            UNLOADING,
            ECONOMY_REPORTS,
        ],
    ),
    (
        "production_repeat",
        &[FACTORY, PRODUCING, RALLY, REPEATING, SPENT, DOCK_INBOX],
    ),
    (
        "power",
        &[
            POWER,
            POWER_LOW,
            UNPOWERED,
            CONSTRUCTING,
            PRODUCING,
            SPENT,
            STORED,
            WRECKS,
            PROJECTILES,
        ],
    ),
    (
        "defences",
        &[POWER, POWER_LOW, UNPOWERED, RELOADING, PROJECTILES, WRECKS],
    ),
    (
        "silo",
        &[
            CONSTRUCTING,
            STORED,
            UNLOADING,
            DOCK_QUEUE,
            DELIVERED,
            SELLING,
        ],
    ),
    (
        "repair_sell",
        &[
            REPAIRING,
            SELLING,
            MATCH_BEGUN,
            DEFEAT,
            DECIDED,
            SPENT,
            STORED,
            POWER,
            ECONOMY_REPORTS,
        ],
    ),
];

fn claims_of(name: &str) -> &'static [Claim] {
    SCENARIOS.iter().find(|s| s.0 == name).unwrap().1
}

/// What one run of a scenario through saves gives: the final checksum and the saved fields held
/// non-default at the saves every [`EVERY`] ticks.
struct Run {
    last: u64,
    covered: BTreeSet<&'static str>,
}

/// Each scenario runs once per test process (WP0.114f): `<name>_continues_through_saves` asserts the
/// claims and the pin on it, and `the_coverage_record_is_pinned` unions the coverage of all twelve.
/// Before, the coverage test ran every scenario a second time in series. The coverage is recorded
/// only at the saves every [`EVERY`] ticks, never at a claim save, so it is the same as a run
/// without claims. A run that fails panics inside the `OnceLock` and is not stored: the next test
/// that needs it runs and fails again, so a failure is never hidden.
fn run_of(name: &str) -> &'static Run {
    static RUNS: [OnceLock<Run>; SCENARIOS.len()] = [const { OnceLock::new() }; SCENARIOS.len()];
    let i = SCENARIOS.iter().position(|s| s.0 == name).unwrap();
    RUNS[i].get_or_init(|| {
        let mut claims = claims_of(name).to_vec();
        if name == "money" {
            claims.extend([STORED, SPENT, CONSTRUCTING]);
        }
        let mut covered = BTreeSet::new();
        let last = run_through_saves_covered(name, EVERY, u64::MAX, &claims, &mut covered)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        Run { last, covered }
    })
}

/// The run of `name` through saves every [`EVERY`] ticks ends in the committed pin.
fn check_run(name: &str) {
    assert_eq!(
        run_of(name).last,
        expected(name),
        "{name}: final checksum through saves"
    );
}

#[test]
fn placement_continues_through_saves() {
    check_run("placement");
}

#[test]
fn construction_continues_through_saves() {
    check_run("construction");
}

#[test]
fn ore_256_continues_through_saves() {
    check_run("ore_256");
}

#[test]
fn harvest_continues_through_saves() {
    check_run("harvest");
}

#[test]
fn storage_continues_through_saves() {
    check_run("storage");
}

#[test]
fn money_continues_through_saves() {
    check_run("money");
}

#[test]
fn production_continues_through_saves() {
    check_run("production");
}

#[test]
fn production_repeat_continues_through_saves() {
    check_run("production_repeat");
}

#[test]
fn power_continues_through_saves() {
    check_run("power");
}

#[test]
fn defences_continues_through_saves() {
    check_run("defences");
}

/// `silo` sells a structure (ticks 4401 to 4460): since WP13.1c-3a every save restores, the sale
/// too, and the run goes on to the pin.
#[test]
fn silo_continues_through_saves() {
    check_run("silo");
}

/// `repair_sell` repairs, waits for money, sells and ends in a won match (WP13.1c-3a).
#[test]
fn repair_sell_continues_through_saves() {
    check_run("repair_sell");
}

/// A save after every tick of `name` to the end and its pin: every save restores and every resave
/// is the save. One test per scenario so the harness runs them side by side; slow (tens of ms a
/// save), so `#[ignore]`d: `cargo test --release -p sf_headless --test save_economy -- --ignored
/// every_tick` (`docs/rules/save.md` gives the time). No tick is refused (WP13.1c-3a: the sale of
/// `silo` saves too).
fn every_tick(name: &str) {
    let start = std::time::Instant::now();
    let last = run_through_saves_covered(name, 1, u64::MAX, claims_of(name), &mut BTreeSet::new())
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(last, expected(name), "{name}");
    eprintln!("{name}: every tick in {:?}", start.elapsed());
}

macro_rules! every_tick_tests {
    ($($test:ident => $name:literal),* $(,)?) => {$(
        #[test]
        #[ignore = "a save after every tick: run in release"]
        fn $test() {
            every_tick($name);
        }
    )*};
}

every_tick_tests! {
    every_tick_placement => "placement",
    every_tick_construction => "construction",
    every_tick_ore_256 => "ore_256",
    every_tick_harvest => "harvest",
    every_tick_storage => "storage",
    every_tick_money => "money",
    every_tick_production => "production",
    every_tick_production_repeat => "production_repeat",
    every_tick_power => "power",
    every_tick_defences => "defences",
    every_tick_silo => "silo",
    every_tick_repair_sell => "repair_sell",
}

/// The short every-tick case of WP13.1c-3a for every build: `repair_sell` from tick 380 to 540
/// saved after every tick (at 400 the opponent's repair and sale of player 0's plant are refused,
/// the repair of the plant starts at 410, the sale of the barracks at 480: at `sell_ticks` right
/// after its order, at 1 in tick 539, removed in 540), then on to the pin.
#[test]
fn the_repairs_and_sales_of_repair_sell_restore_after_every_tick() {
    let last = run_through_saves_window("repair_sell", 380, 540, &[REPAIRING, SELLING])
        .unwrap_or_else(|e| panic!("repair_sell: {e}"));
    assert_eq!(last, expected("repair_sell"));
}

/// The short every-tick case for every build: the first 200 ticks of `harvest` and of
/// `production_repeat`, then on to the pin, with the claims each reaches by tick 200 (ore taken,
/// harvesters driving to ore or mining on a route; a factory with a rally point repeating a unit
/// half built, money spent). The trips back, the docks and the inbox come later: the every-97 runs
/// and `every_tick_<name>` assert those.
#[test]
fn the_first_ticks_of_harvest_and_production_restore_after_every_tick() {
    let early: [(&str, &[Claim]); 2] = [
        ("harvest", &[ORE_CHANGED, HARVESTING, ROUTES]),
        (
            "production_repeat",
            &[FACTORY, PRODUCING, RALLY, REPEATING, SPENT],
        ),
    ];
    for (name, claims) in early {
        let last =
            run_through_saves_until(name, 1, 200, claims).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(last, expected(name), "{name}");
    }
}

/// Lesson 3 of WP13.1c-2: the saved fields some CI scenario holds non-default at a save tick (every
/// 97 ticks). The fields not in this list never are; each has a targeted round trip in
/// `economy_tests.rs` (`fields_no_scenario_reaches_round_trip`). A change in either direction fails.
#[test]
fn the_coverage_record_is_pinned() {
    let mut covered = BTreeSet::new();
    for (name, _) in SCENARIOS {
        covered.extend(run_of(name).covered.iter().copied());
    }
    let want: BTreeSet<&str> = [
        "build_left",
        "capacity",
        "delivered",
        "dock",
        "dock.bay.free",
        "dock.bay.reserved",
        "dock.bay.unloading",
        "dock.inbox.arrived",
        "dock.queue",
        "factory",
        "factory.done",
        "factory.items",
        "factory.rally",
        "factory.repeat",
        "factory.status.building",
        "factory.status.idle",
        "factory.status.waiting_for_exit",
        "factory.status.waiting_for_money",
        "harvester.bound",
        "harvester.cell",
        "harvester.dock",
        "harvester.load",
        "harvester.own",
        "harvester.phase.driving",
        "harvester.phase.granted",
        "harvester.phase.mine",
        "harvester.phase.no_dock",
        "harvester.phase.queued",
        "harvester.phase.to_ore",
        "harvester.phase.unload",
        "harvester.spot",
        "harvester.unbound",
        "harvester.wait",
        "ore.amount",
        "ore.version",
        "outcome.begun",
        "outcome.defeats",
        "outcome.result.won",
        "power.made",
        "power.used",
        "repairing",
        "sell_left",
        "spent",
        "stored",
    ]
    .into_iter()
    .collect();
    assert_eq!(covered, want);
}

/// The CI scenarios with an AI (`save_ai.rs`). Their world saves like any other since WP13.1c-3b;
/// the AI's own state is saved separately by `sf_ai` (WP13.1d, `save_ai.rs`), and saving world and
/// AI together, so that a game with an AI goes on from a save, is the host's (WP13.1e). The class
/// test below steps their world without the AI (the AI would only add commands).
const WITH_AI: [&str; 17] = [
    "ai_fog",
    "ai_base",
    "ai_noore",
    "ai_boxed",
    "ai_economy",
    "ai_rebuild",
    "ai_deadlock",
    "ai_rescue_queue",
    "ai_rescue_harvester",
    "ai_scout",
    "ai_vs_passive",
    "ai_raid",
    "ai_raid_guard",
    "ai_bounce",
    "ai_harvest_raid",
    "ai_vs_passive_easy",
    "ai_vs_passive_hard",
];

/// The scenario list of the CI headless job (`.github/workflows/ci.yml`, the `--expect` run).
fn ci_scenarios() -> Vec<String> {
    let ci = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml"),
    )
    .unwrap();
    let line = ci
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("for name in ") && l.ends_with("; do"))
        .expect("the scenario loop of the headless job");
    let list = &line["for name in ".len()..line.len() - "; do".len()];
    list.split_whitespace().map(str::to_owned).collect()
}

/// Every CI scenario's world saves at the first save tick (WP13.1c-3b removed the last gate,
/// vision), restores onto a fresh world of the scenario and resaves to the same bytes. The scenarios
/// with an AI ([`WITH_AI`]) are stepped without it here, which shows only that their start world
/// saves; [`ai_scenario_worlds_save_with_their_ai`] and its release test run them with their AI.
/// A new CI scenario is in it by itself.
#[test]
fn every_ci_scenario_world_saves() {
    let names = ci_scenarios();
    assert!(names.len() > 40, "{names:?}");
    assert!(WITH_AI.iter().all(|r| names.iter().any(|n| n == r)));
    let mut wrong = Vec::new();
    let mut with_ai = 0;
    for name in &names {
        let scenario = Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap();
        // Which scenarios have an AI is the list above: one more or one less fails.
        if scenario.ais.is_empty() == WITH_AI.contains(&name.as_str()) {
            wrong.push(format!("{name}: has an AI {}", !scenario.ais.is_empty()));
        }
        with_ai += usize::from(!scenario.ais.is_empty());
        let mut world = Box::new(scenario.build_world().unwrap());
        let mut arrivals = scenario.arrivals();
        for _ in 0..EVERY {
            arrivals.schedule_due(&mut world).unwrap();
            world.step();
        }
        match world.save() {
            Ok(bytes) => {
                let fresh = scenario.build_fresh_world().unwrap();
                match sf_sim::World::restore(fresh, &bytes) {
                    Ok(back) if back.save().as_ref() == Ok(&bytes) => {}
                    other => wrong.push(format!("{name}: restore {:?}", other.err())),
                }
            }
            Err(e) => wrong.push(format!("{name}: {e:?}")),
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(with_ai, WITH_AI.len());
}

/// The ticks of the every-build window of [`ai_scenario_worlds_save_with_their_ai`]: two saves.
const AI_WINDOW: u64 = 2 * EVERY;

/// Runs the AI scenario `name` with its AI, as CI does, for `ticks` ticks (the pin when `None`),
/// saves the world every [`EVERY`] ticks, restores onto a fresh world of the scenario and checks
/// that the resave is byte-equal and that the restored checksum is the original's. The run goes
/// on with the original world, not the restored one: world and AI continuing together after a
/// restore is WP13.1e. Gives the failures and the number of saves made.
fn ai_world_saves(name: &str, ticks: Option<u64>) -> (Vec<String>, u64) {
    let scenario = Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap();
    assert!(!scenario.ais.is_empty(), "{name} has no AI");
    let mut options = sf_headless::run::RunOptions::for_scenario(&scenario);
    if let Some(t) = ticks {
        options.ticks = t.min(options.ticks);
    }
    let mut wrong = Vec::new();
    let mut saves = 0u64;
    let finished = sf_headless::run::run_watched(&scenario, &options, |world| {
        let t = world.tick().0;
        if t % EVERY != 0 {
            return;
        }
        saves += 1;
        let bytes = match world.save() {
            Ok(b) => b,
            Err(e) => return wrong.push(format!("{name} tick {t}: save {e:?}")),
        };
        let fresh = scenario.build_fresh_world().unwrap();
        match sf_sim::World::restore(fresh, &bytes) {
            Ok(back) => {
                if back.save().as_ref() != Ok(&bytes) {
                    wrong.push(format!("{name} tick {t}: resave differs"));
                }
                if back.checksum() != world.checksum() {
                    wrong.push(format!("{name} tick {t}: restored checksum differs"));
                }
            }
            Err(e) => wrong.push(format!("{name} tick {t}: restore {e:?}")),
        }
    })
    .unwrap();
    if ticks.is_none() && finished.outcome.final_checksum != expected(name) {
        wrong.push(format!("{name}: final checksum is not the pin"));
    }
    (wrong, saves)
}

/// Every build: each AI scenario ([`WITH_AI`]) runs with its AI for [`AI_WINDOW`] ticks and its
/// world saves and restores at every save tick (the full run is the release test below).
#[test]
fn ai_scenario_worlds_save_with_their_ai() {
    let mut wrong = Vec::new();
    for name in WITH_AI {
        let (w, saves) = ai_world_saves(name, Some(AI_WINDOW));
        assert_eq!(saves, AI_WINDOW / EVERY, "{name}");
        wrong.extend(w);
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Release: [`ai_scenario_worlds_save_with_their_ai`] up to each scenario's pin, which the final
/// checksum must still be (the saves only read the world).
#[test]
#[ignore = "release: cargo test --release -p sf_headless --test save_economy -- --ignored ai_scenario_worlds_save_up_to_the_pin"]
fn ai_scenario_worlds_save_up_to_the_pin() {
    let mut wrong = Vec::new();
    for name in WITH_AI {
        let (w, saves) = ai_world_saves(name, None);
        assert!(saves > 0, "{name}");
        wrong.extend(w);
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
