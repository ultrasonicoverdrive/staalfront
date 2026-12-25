//! Test program `gpu` of sf_game (WP0.12): the sf_game tests that render (tier `gpu`) and are not timed.
//! One executable instead of one per file, so the crate builds, links and starts fewer programs.
//!
//! Every file in this directory is one module; its tests are named `<file stem>::<test>`.
//! To add a test file: put it in this directory and add one line `mod <file stem>;` below (sorted),
//! plus its row `sf_game gpu::<file stem> <tier> <flags> <why>` (tab separated) in
//! `scripts/test-tiers.tsv`. A file without a `mod` line is never compiled, and
//! `python -I scripts/pick_tests.py --check` (CI lint) fails on it.
//! A file that asserts on wall-clock time (`.elapsed()`), changes process-wide state (a `static`,
//! an environment variable, the current directory) or has another tier gets its own `[[test]]`
//! target in the crate's `Cargo.toml` instead (docs/conventions.md section 10).

mod ai_screenshot;
mod anim_screenshot;
mod barrel_pitch_screenshot;
mod bridge_pictures;
mod build_screenshot;
mod cursor_screenshot;
mod damage_screenshot;
mod defences_screenshot;
mod destruction_screenshot;
mod faction_models_screenshot;
mod force_fire_screenshot;
mod gizmo_pictures;
mod ground_places;
mod harvest_screenshot;
mod harvester_load_pictures;
mod hud_draw_calls;
mod hud_pictures;
mod infantry_clips;
mod look_reload;
mod map_m2_screenshot;
mod map_props_screenshot;
mod match_screenshot;
mod menu_screenshot;
mod money_screenshot;
mod ore_screenshot;
mod placement_screenshot;
mod power_screenshot;
mod production_screenshot;
mod props_screenshot;
mod repair_screenshot;
mod rifleman_screenshot;
mod selection_screenshot;
mod shadow_screenshot;
mod sidebar_screenshot;
mod silo_screenshot;
mod storage_screenshot;
mod wear_in_a_base;
mod wreck_pose_pictures;

/// The colour in the middle of a bar's fill (its paint runs from light to dark, `hud_material.ron`): the
/// mean of the two inner stops.
fn fill_colour(look: &sf_ui::BoxLook) -> (u8, u8, u8, u8) {
    let (a, b) = (look.paint[1].1, look.paint[2].1);
    let mean = |a: u8, b: u8| a / 2 + b / 2;
    (mean(a.0, b.0), mean(a.1, b.1), mean(a.2, b.2), 255)
}

/// How many pixels of `r` have a colour of the fill `look`, from its light top to its dark foot (within
/// 30 levels over the three channels).
fn fill_px(img: &sf_render::image::Rgba8, r: sf_ui::Rect, look: &sf_ui::BoxLook) -> usize {
    let shades: Vec<[i32; 3]> = look
        .paint
        .windows(2)
        .flat_map(|p| {
            let (a, b) = (p[0].1.to_array(), p[1].1.to_array());
            (0..=4).map(move |k| {
                [0, 1, 2].map(|c| (i32::from(a[c]) * (4 - k) + i32::from(b[c]) * k) / 4)
            })
        })
        .collect();
    (r.y as u32..(r.bottom() as u32).min(img.height))
        .flat_map(|y| (r.x as u32..(r.right() as u32).min(img.width)).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = img.pixel(x, y);
            let off =
                |s: &[i32; 3]| -> i32 { (0..3).map(|c| (i32::from(p[c]) - s[c]).abs()).sum() };
            shades.iter().any(|s| off(s) <= 30)
        })
        .count()
}
