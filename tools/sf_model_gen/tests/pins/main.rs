//! Test program `pins` of sf_model_gen (WP0.12): the sf_model_gen tests that pin what the generator writes (tier `long`, flag `pin`).
//! One executable instead of one per file, so the crate builds, links and starts fewer programs.
//!
//! Every file in this directory is one module; its tests are named `<file stem>::<test>`.
//! To add a test file: put it in this directory and add one line `mod <file stem>;` below (sorted),
//! plus its row `sf_model_gen pins::<file stem> <tier> <flags> <why>` (tab separated) in
//! `scripts/test-tiers.tsv`. A file without a `mod` line is never compiled, and
//! `python -I scripts/pick_tests.py --check` (CI lint) fails on it.
//! A file that asserts on wall-clock time (`.elapsed()`), changes process-wide state (a `static`,
//! an environment variable, the current directory) or has another tier gets its own `[[test]]`
//! target in the crate's `Cargo.toml` instead (docs/conventions.md section 10).
//!
//! `fixtures` holds what several modules share: the generated model set, built once per run.

mod bridge_kit;
mod decor;
mod design_sheets;
mod far_levels;
mod fixtures;
mod generator;
mod models;
mod outcrop_kit;
mod props_v6;
mod ruin;
mod shade;
mod structures_center;
mod structures_l3;
mod structures_l4;
mod structures_l5;
mod vehicles;
mod wreck;
