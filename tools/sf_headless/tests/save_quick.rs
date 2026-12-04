//! WP13.3a: saving must not change the simulation. The in-game quick save and autosave ask the sim thread for
//! `World::save` and `Ai::save` between two ticks (`SimHandle::request_save`); both take `&self`. This runs
//! `ai_*` scenarios of CI with a save of the world and of every AI at the save point of every 3rd tick (more
//! often than any autosave) and checks that the run ends on the committed pin, with the AI digests and the AIs'
//! commands of the run that never saves. (`m1` and `m1_ai` through the real runner and its autosave:
//! `crates/sf_game/src/runner/quick_save_tests.rs`.)

mod common;

use common::saves::expected;
use common::scenario_path;
use sf_headless::run::{RunOptions, SavePoint, run_full, run_saving};
use sf_headless::scenario::Scenario;

/// The saves are made every this many ticks, a prime.
const EVERY: u64 = 3;

fn check(name: &str) {
    let scenario = Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap();
    let options = RunOptions::for_scenario(&scenario);
    let plain = run_full(&scenario, &options).unwrap();
    let (mut saves, mut bytes, mut with_ai) = (0u64, 0usize, 0u64);
    let saving = run_saving(
        &scenario,
        &options,
        |p: SavePoint<'_>| {
            if !p.world.tick().0.is_multiple_of(EVERY) {
                return;
            }
            bytes += p.world.save().expect("the world saves").len();
            for ai in p.ais.iter() {
                bytes += ai.save().expect("the AI saves").len();
                with_ai += 1;
            }
            saves += 1;
        },
        |_, _| {},
    )
    .unwrap();
    assert!(saves >= options.ticks / EVERY - 1, "{name}: {saves} saves");
    assert!(with_ai >= 1, "{name}: no AI was saved");
    eprintln!("{name}: {saves} saves, {with_ai} AI saves, {bytes} bytes");
    assert_eq!(
        saving.outcome.final_checksum, plain.outcome.final_checksum,
        "{name}: saving changed the checksum"
    );
    assert_eq!(
        saving.outcome.final_checksum,
        expected(name),
        "{name}: the pin"
    );
    assert_eq!(
        saving.outcome.ai_digests, plain.outcome.ai_digests,
        "{name}"
    );
    assert_eq!(saving.ai_commands, plain.ai_commands, "{name}");
}

#[test]
fn saving_every_third_tick_leaves_ai_raid_on_its_pin() {
    check("ai_raid");
}

#[test]
fn saving_every_third_tick_leaves_ai_economy_on_its_pin() {
    check("ai_economy");
}
