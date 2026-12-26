//! Test program `fast` of sf_model_gen (WP0.12): the quick sf_model_gen tests (tier `fast`).
//! One executable instead of one per file, so the crate builds, links and starts fewer programs.
//!
//! Every file in this directory is one module; its tests are named `<file stem>::<test>`.
//! To add a test file: put it in this directory and add one line `mod <file stem>;` below (sorted),
//! plus its row `sf_model_gen fast::<file stem> <tier> <flags> <why>` (tab separated) in
//! `scripts/test-tiers.tsv`. A file without a `mod` line is never compiled, and
//! `python -I scripts/pick_tests.py --check` (CI lint) fails on it.
//! A file that asserts on wall-clock time (`.elapsed()`), changes process-wide state (a `static`,
//! an environment variable, the current directory) or has another tier gets its own `[[test]]`
//! target in the crate's `Cargo.toml` instead (docs/conventions.md section 10).

mod arch_kit;
mod bridge_kit;
mod harvester_load;
mod infantry;
mod infantry_crew;
mod infantry_rig;
mod outcrop_kit;
mod paint;
mod paint_detail;
mod ruin;
mod structures_cloth;
mod structures_remains;
mod structures_v6;
mod structures_wreckage;
mod tracked;
mod vehicle_kit;
mod wheeled;
mod wreck;
