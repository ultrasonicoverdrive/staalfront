//! The look of a scene at the level of the runner (join J2): a new scene brings its own light (sweep of
//! WP11.11b/c), and the game reads the shipped decal atlas and smoke flipbook of `assets/fx/` (#216), not the
//! placeholders.

use super::save_tests::runner;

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
