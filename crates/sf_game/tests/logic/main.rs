//! Test program `logic` of sf_game (WP0.12): the sf_game tests without a GPU (tier `fast`) that are not timed.
//! One executable instead of one per file, so the crate builds, links and starts fewer programs.
//!
//! Every file in this directory is one module; its tests are named `<file stem>::<test>`.
//! To add a test file: put it in this directory and add one line `mod <file stem>;` below (sorted),
//! plus its row `sf_game logic::<file stem> <tier> <flags> <why>` (tab separated) in
//! `scripts/test-tiers.tsv`. A file without a `mod` line is never compiled, and
//! `python -I scripts/pick_tests.py --check` (CI lint) fails on it.
//! A file that asserts on wall-clock time (`.elapsed()`), changes process-wide state (a `static`,
//! an environment variable, the current directory) or has another tier gets its own `[[test]]`
//! target in the crate's `Cargo.toml` instead (docs/conventions.md section 10).

mod ai_in_game;
mod anim_trial_look;
mod bench_scene;
mod construction_snapshot;
mod demolition_charge;
mod force_fire;
mod formation_base;
mod map_props_view;
mod money_snapshot;
mod palette_cvd;
mod placement_ghost;
mod props_in_game;
mod record_replay;
mod storage_snapshot;
mod trigger_match;
mod vehicle_body_sizes;
mod vehicle_trial_look;
mod wood_bench;
