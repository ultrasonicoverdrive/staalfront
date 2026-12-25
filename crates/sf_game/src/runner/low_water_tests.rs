//! Low water at the level of the runner (WP11.19c): the ground the game works against, the bed the renderer is given and the kit on the bridges come
//! together or not at all, through a new scene, tiles that do not load and a reload of the unit style.

use super::save_tests::{runner, step_to};
use super::*;

/// The middle of the southern bridge of `m2`, and open water beside it, metres.
const DECK: (f64, f64) = (224.0, 330.0);
const RIVER: (f64, f64) = (224.0, 300.0);

fn heights(r: &Runner) -> [f64; 2] {
    [RIVER, DECK].map(|(x, z)| r.ground.height(x, z))
}

/// Parts of a bridge among what the instancer was given last.
fn parts_drawn(r: &Runner) -> usize {
    let others = scene_motions_with(&r.looks, &r.snap, &r.ghosts, Some(&r.props)).count();
    r.instancer.len() - others - r.dress.motions().len()
}

fn drop_handed(r: &Runner) -> Option<f32> {
    r.terrain_water.as_ref().map(|w| w.bed.drop_m)
}

/// Everything of the low water is there.
fn lies_low(r: &Runner) {
    assert_eq!(heights(r).map(|h| (h * 1e3).round()), [-600.0, 0.0]);
    assert!(r.bed.is_some() && r.ground.is_lowered() && r.bridges.stands());
}

/// Nothing of it is.
fn lies_level(r: &Runner) {
    assert_eq!(heights(r), [0.0, 0.0]);
    assert!(r.bed.is_none() && !r.ground.is_lowered() && !r.bridges.stands());
    assert_eq!((r.bridges.motions().len(), parts_drawn(r)), (0, 0));
}

/// The sandbox on `m2`: no fog, so every part of both bridges is drawn.
fn m2(more: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/m2");
    format!("--sandbox --map {} {more}", dir.display())
}

#[test]
fn the_runner_has_the_low_water_or_nothing_of_it() {
    let mut r = runner(&m2(""));
    lies_low(&r);
    r.attach_scene();
    lies_low(&r);
    assert_eq!(drop_handed(&r), Some(0.6));
    for more in ["--water off", "--splat off", "--terrain-photo"] {
        let mut r = runner(&m2(more));
        lies_level(&r);
        r.attach_scene();
        lies_level(&r);
        assert_eq!(drop_handed(&r), None, "{more}");
    }
}

/// The scene is made before its tiles are read. When they do not load there is no moving water, and what was made for it goes, at once.
#[test]
fn without_the_tiles_the_low_water_is_taken_back() {
    let mut r = runner(&m2(""));
    step_to(&mut r, 2);
    assert_eq!(parts_drawn(&r), r.bridges.placed().len());
    r.terrain_water = None;
    r.fit_ground();
    lies_level(&r);
    // And it stays so.
    step_to(&mut r, 4);
    lies_level(&r);
    // The camera has the new ground as well.
    assert_eq!(r.camera.ground().height(RIVER.0, RIVER.1), 0.0);
}

/// A kit that does not load leaves the bed out ([`crate::bridge_view::lay_water`]); then the renderer is handed level water too.
#[test]
fn the_renderer_is_handed_the_water_as_the_scene_has_it() {
    let mut r = runner(&m2(""));
    r.bed = None;
    r.decide_terrain_photo();
    assert_eq!(drop_handed(&r), Some(0.0));
}

/// A new scene brings its own bed.
#[test]
fn a_new_scene_brings_its_own_water() {
    let mut r = runner(&m2(""));
    for (more, low) in [("--water off", false), ("", true)] {
        let fresh = runner(&m2(more));
        let options = fresh.options.clone();
        r.replace_scene(fresh, options);
        r.attach_scene();
        if low { lies_low(&r) } else { lies_level(&r) }
    }
}

/// `units.ron` read again: the parts of the bridges stand after the models of the units as before.
#[test]
fn the_kit_stays_after_a_reload_of_the_unit_style() {
    let mut r = runner(&m2(""));
    step_to(&mut r, 2);
    let shapes = |r: &Runner| {
        r.bridges
            .motions()
            .iter()
            .map(|m| m.shape)
            .collect::<Vec<_>>()
    };
    let (before, count) = (shapes(&r), r.instancer.style().shape_count());
    assert!(!before.is_empty());
    let assets = sf_engine::AssetRoot::resolve();
    r.restyle(placeholder_style(Style::embedded()), assets.root());
    assert_eq!(r.instancer.style().shape_count(), count);
    assert_eq!(shapes(&r), before);
    step_to(&mut r, 4);
    assert_eq!(parts_drawn(&r), before.len());
    lies_low(&r);
}

/// The same when the models of the kit are gone by then: no low water stays behind under a bridge without its sides.
#[test]
fn a_reload_without_the_kit_takes_the_low_water_back() {
    let mut r = runner(&m2(""));
    step_to(&mut r, 2);
    lies_low(&r);
    r.restyle(
        placeholder_style(Style::embedded()),
        std::path::Path::new("nowhere"),
    );
    lies_level(&r);
    // The renderer is given the ground anew, with level water.
    assert_eq!(drop_handed(&r), Some(0.0));
    step_to(&mut r, 4);
    lies_level(&r);
}

/// The way of every normal start, on the thread of the ground: without a bed (a kit that did not load) the water it is made with is level.
#[test]
fn the_ground_of_the_start_is_made_with_the_water_as_the_scene_has_it() {
    let r = runner(&m2(""));
    let assets = sf_engine::AssetRoot::resolve();
    for (bed, drop) in [(None, 0.0), (r.bed.clone(), 0.6)] {
        let low = bed.is_some();
        let mut sources = sf_render::GroundSources::default();
        fill_ground(&mut sources, &r.options, assets.root(), bed);
        let water = sources.water.expect("the moving water");
        assert_eq!((water.bed.drop_m, sources.bed.is_some()), (drop, low));
    }
}
