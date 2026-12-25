//! The rock outcrops in the running game (WP11.20d-2, `docs/rules/ground_dress.md`).

use std::time::Duration;

use sf_sim::Tick;

use super::save_tests::{runner, step_to};
use super::*;
use crate::ground_dress::DRESS_GENERATION;

/// The match on m2 with the pieces and without them: the same checksum after forty ticks, and a click or a frame drawn round
/// all of the map never finds a piece.
#[test]
fn the_outcrops_change_no_checksum_and_are_never_picked() {
    let sum = |line: &str| {
        let r = runner(line);
        let target = Tick(r.sim.latest().tick().0 + 40);
        r.sim.advance(40);
        let snap = r.sim.wait_for_tick(target, Duration::from_secs(120));
        let sum = snap.expect("ticks run").checksum().expect("a checksum");
        (r, sum)
    };
    let (mut with, a) = sum("--match m2_ai --ai easy --gpu-times --reveal --dress on");
    let (without, b) = sum("--match m2_ai --ai easy --gpu-times --reveal --dress off");
    assert_eq!(a, b);
    assert!(without.dress.motions().is_empty());
    let n = with.dress.motions().len();
    assert!(n > 100, "{n} pieces");

    // In the middle of the screen a piece, and nothing else for a click to find.
    let put = with.dress.puts()[0];
    with.camera.set_viewport(1280, 720);
    with.camera.set_zoom(0.3);
    let at = DVec2::new(f64::from(put.x) / 1000.0, f64::from(put.z) / 1000.0);
    with.camera.set_focus(at);
    let vp = with.camera.view_proj();
    let map = with.map.clone();
    let frustum = Frustum::from_view_proj(vp);
    with.instancer
        .build(&frustum, 0.0, |x, z| map.height_at(x, z));
    let mut found = Vec::new();
    with.instancer.pick_rect(
        &RectQuery {
            rect: ScreenRect {
                x0: 0.0,
                y0: 0.0,
                x1: 1280.0,
                y1: 720.0,
            },
            view_proj: vp,
            viewport: [1280.0, 720.0],
        },
        &mut found,
    );
    for y in 0..18 {
        for x in 0..32 {
            let cursor = [x as f32 * 40.0 + 20.0, y as f32 * 40.0 + 20.0];
            let query = PickQuery::new(cursor, vp, [1280.0, 720.0]);
            found.extend(with.instancer.pick(&query).map(|p| p.id));
        }
    }
    assert!(found.iter().all(|id| id.generation() != DRESS_GENERATION));
}

/// Every motion of the scene is with the instancer: units, props, outcrops and the parts of the bridges.
fn all_drawn(r: &Runner) -> [usize; 2] {
    let others = scene_motions_with(&r.looks, &r.snap, &r.ghosts, Some(&r.props)).count();
    let kits = r.dress.motions().len() + r.bridges.motions().len();
    [r.instancer.len(), others + kits]
}

fn m2() -> Runner {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/m2");
    let r = runner(&format!("--sandbox --map {}", dir.display()));
    let parts = r.bridges.motions().len();
    assert!(r.dress.motions().len() > 100 && parts > 0, "{parts} parts");
    let [drawn, all] = all_drawn(&r);
    assert_eq!(drawn, all);
    r
}

/// The outcrops and the bridges of one map are both drawn, from the start and after every tick.
#[test]
fn the_outcrops_and_the_bridges_stand_together() {
    let mut r = m2();
    let parts = r.bridges.motions().len();
    // What the runner does when the fog has moved on.
    r.bridges.forget();
    step_to(&mut r, 3);
    assert_eq!(r.bridges.motions().len(), parts);
    let [drawn, all] = all_drawn(&r);
    assert_eq!(drawn, all);
}

/// The water of a held game goes back up: the outcrops stay, without a tick.
#[test]
fn the_outcrops_stay_when_the_low_water_is_taken_back() {
    let mut r = m2();
    let stones = r.dress.motions().len();
    r.terrain_water = None;
    r.fit_ground();
    assert!(!r.bridges.stands());
    let [drawn, all] = all_drawn(&r);
    assert_eq!((drawn, r.dress.motions().len()), (all, stones));
}

/// The same after a reload of the unit style without the models of the bridges: `restyle` has just emptied the list.
#[test]
fn the_outcrops_stay_after_a_reload_without_the_bridge_kit() {
    let mut r = m2();
    let stones = r.dress.motions().len();
    r.restyle(
        placeholder_style(Style::embedded()),
        std::path::Path::new("nowhere"),
    );
    assert!(!r.bridges.stands());
    let [drawn, all] = all_drawn(&r);
    assert_eq!((drawn, r.dress.motions().len()), (all, stones));
}
