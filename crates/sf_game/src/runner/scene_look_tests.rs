//! The look of a scene at the level of the runner (join J2): a new scene brings its own light (sweep of
//! WP11.11b/c), and the game reads the shipped decal atlas and smoke flipbook of `assets/fx/` (#216), not the
//! placeholders.

use super::Runner;
use super::save_tests::{human_script, play_script, runner, save_now, scratch};

#[test]
fn a_replaced_scene_hands_its_light_grade_and_sun_shadow_to_the_renderer() {
    let mut r = runner("--sandbox");
    let renderer = sf_render::Renderer::headless(64, 64, &sf_render::GpuOptions::software())
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    r.renderer = Some(renderer);
    assert_ne!(
        r.light.name(),
        "overcast",
        "the sandbox must start in another light"
    );
    let line = "--sandbox --light overcast";
    let fresh = runner(line);
    let (want_light, want_shadow) = (fresh.light.lighting(), fresh.light.sun_shadow());
    let (want_grade, want_params) = (fresh.grade.name().to_owned(), *fresh.grade.params());
    let options = r.options.clone();
    r.replace_scene(fresh, options);
    assert_eq!(r.light.name(), "overcast");
    assert_eq!(r.grade.name(), want_grade);
    assert_eq!(r.grade.name(), r.light.grade_name());
    let renderer = r.renderer.as_ref().expect("renderer");
    assert_eq!(*renderer.lighting(), want_light);
    assert_eq!(*renderer.grade(), want_params);
    assert_eq!(renderer.sun_shadow(), Some(&want_shadow));
}

/// The game finds the shipped files of the effect generator (#216) and uses them: no fallback reason for
/// the decals or the smoke, and the flipbook is the one `assets/fx/fx_manifest.ron` names for
/// `smoke_puff` (1024 x 1024, 8 x 8 frames, 64 of them), not the placeholder.
#[test]
fn the_game_reads_the_shipped_decal_atlas_and_smoke_flipbook() {
    let r = runner("--sandbox");
    assert_eq!(r.decal_note, None, "decal atlas fell back");
    assert_eq!(r.smoke_note, None, "smoke flipbook fell back");
    let (_, book) = r.smoke.as_ref().expect("soft smoke is on");
    assert_eq!(
        (book.width, book.height, book.cols, book.rows, book.frames),
        (1024, 1024, 8, 8, 64)
    );
}

/// This frame's wear of the ground, as `Runner::wear_ground` does without a renderer to take it.
fn wear_a_frame(r: &mut Runner) {
    r.wear.frame(&r.snap, &mut |_, _, _, _, _| ());
}

/// How many square metres of the map are worn.
fn worn(r: &Runner) -> usize {
    let (w, h) = (r.map.width(), r.map.height());
    (0..w * h).filter(|i| r.wear.at(i % w, i / w) > 0.0).count()
}

/// A save holds no worn ground (WP11.18c2, WP11.18c6). A game loaded over a running one starts on fresh ground; its first
/// frame wears it round every structure in sight. The way of the harvesters is gone, and since the base now stands there
/// at once, and was built one by one, its paths may run otherwise.
#[test]
fn a_loaded_game_has_the_ground_of_its_own_structures_only() {
    let dir = scratch("wear");
    let file = dir.join("wear.sfsave");
    let script = human_script();
    let mut r = runner("--match m1_ai");
    for tick in (10..=1_600).step_by(10) {
        play_script(&mut r, &script, tick);
        wear_a_frame(&mut r);
    }
    let before = worn(&r);
    save_now(&mut r, &file).expect("the save is written");
    let fresh = runner(&format!("--load {}", file.display()));
    let options = r.options.clone();
    r.replace_scene(fresh, options);
    assert_eq!(worn(&r), 0, "the ground of the game before is still there");
    wear_a_frame(&mut r);
    let after = worn(&r);
    println!("worn before {before} m2, after the load {after} m2");
    assert!(after > 0 && after < before);
    let seen = r.snap.plinths().iter();
    let seen: Vec<_> = seen.filter(|p| r.snap.view_shown(p.0 as usize)).collect();
    assert!(seen.len() >= 3, "a base of {}", seen.len());
    for (_, at, w, _) in seen {
        // A metre north of its wall, in the middle.
        let (x, z) = (at.x * 4 + u32::from(*w) * 2, at.y * 4 - 1);
        assert!(r.wear.at(x, z) > 0.2, "{at:?}: {}", r.wear.at(x, z));
    }
}
