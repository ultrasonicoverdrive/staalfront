//! WP11.14d: the four props scenarios of CI (`props_shelling`, `props_order`, `props_crush`,
//! `props_crush_order`) run through save and restore (`docs/rules/save.md`, `docs/rules/props.md`).
//!
//! Every [`EVERY`] ticks the world is saved and restored onto a fresh world built from the same scenario, and the
//! run goes on with the restored one (the runner is `common/saves.rs`). The final checksum is the committed
//! `<name>.expected` pin and every resave is byte for byte the save. Each scenario names the states it claims to
//! carry across (a prop that took damage and stands, a prop that fell); the run saves besides at ticks where a
//! claim holds and asserts it there, in the world and the restored one.
//!
//! The every-tick runs (a save after every tick) are here for every build over the first 100 ticks of each
//! scenario, and in full as an ignored test for release (`docs/rules/save.md` gives the time).

mod common;

use common::saves::*;

/// The scenarios, with the states each carries across its saves. The crush scenarios never hold a prop hurt and
/// standing: their kinds lose all their hit points to the first crusher (measured: first damage and first fall are
/// both in tick 48, and no tick has a hurt prop that stands); the unit tests of `props/tests.rs` save a half crushed
/// one.
const SCENARIOS: [(&str, &[Claim]); 5] = [
    ("props_shelling", &[PROP_HURT, PROP_FELL, PROJECTILES]),
    ("props_order", &[PROP_HURT, PROP_FELL, PROJECTILES]),
    ("props_crush", &[PROP_FELL]),
    ("props_crush_order", &[PROP_FELL]),
    ("props_force_fire", &[PROP_HURT, PROP_FELL, PROJECTILES]),
];

fn claims_of(name: &str) -> &'static [Claim] {
    SCENARIOS.iter().find(|s| s.0 == name).unwrap().1
}

macro_rules! scenario_tests {
    ($($through:ident, $window:ident => $name:literal),* $(,)?) => {$(
        #[test]
        fn $through() {
            check($name, EVERY, claims_of($name));
        }

        /// The short every-tick case for every build: the first `WINDOW` ticks saved after every tick, then on
        /// to the pin.
        #[test]
        fn $window() {
            let claims = claims_of($name);
            let last = run_through_saves_until($name, 1, WINDOW, claims)
                .unwrap_or_else(|e| panic!("{}: {e}", $name));
            assert_eq!(last, expected($name), "{}", $name);
        }
    )*};
}

/// The ticks of the every-tick window: the first falls of every scenario come before it.
const WINDOW: u64 = 100;

scenario_tests! {
    props_shelling_continues_through_saves, props_shelling_restores_after_every_tick_at_first => "props_shelling",
    props_order_continues_through_saves, props_order_restores_after_every_tick_at_first => "props_order",
    props_crush_continues_through_saves, props_crush_restores_after_every_tick_at_first => "props_crush",
    props_crush_order_continues_through_saves, props_crush_order_restores_after_every_tick_at_first => "props_crush_order",
    props_force_fire_continues_through_saves, props_force_fire_restores_after_every_tick_at_first => "props_force_fire",
}

/// A save after every tick of every props scenario, to the end and its pin: every save restores, every resave is
/// the save. Slow in a debug build; run in release.
#[test]
#[ignore = "every tick of five scenarios: run in release"]
fn every_props_scenario_restores_after_every_tick() {
    for (name, claims) in SCENARIOS {
        let last = run_through_saves(name, 1, claims).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(last, expected(name), "{name}");
    }
}
