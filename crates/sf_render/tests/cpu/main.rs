//! Test program `cpu` of sf_render (WP0.12): the sf_render tests without a GPU (tier `fast`) that are not timed.
//! One executable instead of one per file, so the crate builds, links and starts fewer programs.
//!
//! Every file in this directory is one module; its tests are named `<file stem>::<test>`.
//! To add a test file: put it in this directory and add one line `mod <file stem>;` below (sorted),
//! plus its row `sf_render cpu::<file stem> <tier> <flags> <why>` (tab separated) in
//! `scripts/test-tiers.tsv`. A file without a `mod` line is never compiled, and
//! `python -I scripts/pick_tests.py --check` (CI lint) fails on it.
//! A file that asserts on wall-clock time (`.elapsed()`), changes process-wide state (a `static`,
//! an environment variable, the current directory) or has another tier gets its own `[[test]]`
//! target in the crate's `Cargo.toml` instead (docs/conventions.md section 10).

mod detail_asset;
mod foliage_levels;
mod glb_color0;
mod makehuman_load;
mod ore_look;
mod rifleman_clips;
mod road_rock_look;
mod set_v3_load;
mod set_v4_load;
mod unit_clips;
mod vehicle_spike_load;
