//! Test program `gpu` of sf_render (WP0.12): the sf_render tests that render (tier `gpu`) and are not timed.
//! One executable instead of one per file, so the crate builds, links and starts fewer programs.
//!
//! Every file in this directory is one module; its tests are named `<file stem>::<test>`.
//! To add a test file: put it in this directory and add one line `mod <file stem>;` below (sorted),
//! plus its row `sf_render gpu::<file stem> <tier> <flags> <why>` (tab separated) in
//! `scripts/test-tiers.tsv`. A file without a `mod` line is never compiled, and
//! `python -I scripts/pick_tests.py --check` (CI lint) fails on it.
//! A file that asserts on wall-clock time (`.elapsed()`), changes process-wide state (a `static`,
//! an environment variable, the current directory) or has another tier gets its own `[[test]]`
//! target in the crate's `Cargo.toml` instead (docs/conventions.md section 10).

mod ao_gpu;
mod bloom_gpu;
mod bridge_kit_pictures;
mod bridge_look_pictures;
mod camera_screenshot;
mod concept_views;
mod crater_pictures;
mod debug_overlay;
mod decal_gpu;
mod deck_gpu;
mod dust_cloud;
mod dust_cost;
mod foliage_cost;
mod foliage_gpu;
mod gear_gpu;
mod gizmo_gpu;
mod glb_screenshot;
mod glb_texture;
mod grade_gpu;
mod ground_cost;
mod ground_in_use_gpu;
mod ground_start_gpu;
mod haze_gpu;
mod icon_atlas_screenshot;
mod instancing_screenshot;
mod light_gpu;
mod msaa_gpu;
mod ore_ground_gpu;
mod outcrop_kit_pictures;
mod painted_tank_pictures;
mod road_rock_gpu;
mod rubble_pictures;
mod screenshot;
mod set_v5_load;
mod smoke_gpu;
mod sprite_gpu;
mod sprite_pictures;
mod structure_state_pictures;
mod structure_upload;
mod sun_shadow_gpu;
mod surface_gpu;
mod terrain_fields_gpu;
mod terrain_lod_screenshot;
mod terrain_photo;
mod terrain_screenshot;
mod terrain_splat_gpu;
mod terrain_types_screenshot;
mod tufts_cost;
mod tufts_gpu;
mod water_gpu;
mod water_pictures;
mod wreck_model_pictures;
