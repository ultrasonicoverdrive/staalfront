//! Barrel pitch, recoil and exhaust at the level of the runner (WP11.8b): the default game wires them, in the
//! functions the frame calls. Built as `sf_game LINE` builds the runner, stepped by hand.

use super::save_tests::{runner, step_to};
use super::*;
use sf_data::units::UnitDefs;
use sf_data::vehicle_look::VehicleLook;

/// The first live entity of the role `role` in the picture, as a view.
fn view_of(r: &Runner, role: &str) -> sf_sim::EntityView {
    let kind = UnitDefs::embedded().kind_of(role).expect("a role");
    *r.snap
        .views()
        .iter()
        .find(|v| v.has_stats && v.kind.0 == kind)
        .unwrap_or_else(|| panic!("the sandbox has a {role}"))
}

/// A `Fire` event of `v`'s weapon from `v`, old enough to be shown.
fn shot_of(r: &Runner, v: &sf_sim::EntityView, weapon: &str) -> crate::fx_events::FxEvent {
    let [x, z] = sf_math::render_bridge::vec2_to_f32(v.pos);
    let m = |c: f32| c * sf_math::render_bridge::METRES_PER_CELL;
    crate::fx_events::FxEvent {
        tick: r.snap.tick().0 - 1,
        kind: crate::fx_events::FxKind::Fire { slot: 0 },
        weapon: UnitDefs::embedded().weapon(weapon).unwrap().kind,
        player: v.owner.0,
        pos: [m(x), m(z)],
        facing: 0,
        size: 4.0,
        shooter: v.id.index(),
    }
}

fn muzzle(r: &Runner, v: &sf_sim::EntityView) -> sf_render::glam::Vec3 {
    sf_render::glam::Vec3::from(
        r.instancer
            .anchor_world(v.id.index(), "muzzle", 0, 1.0, |_, _| 0.0)
            .expect("the model has a muzzle anchor"),
    )
}

/// The default game draws the siege artillery with its barrel raised (the number of `vehicle_look.ron`) and every
/// other role level, through the motions the instancer holds.
#[test]
fn the_default_game_raises_the_howitzer_and_nothing_else() {
    let mut r = runner("--sandbox");
    step_to(&mut r, 3);
    let want = VehicleLook::embedded().pitch_rad("howitzer");
    assert!(want > 0.4, "28 degrees is {want} rad");
    let mut raised = 0;
    for (i, v) in r.snap.views().iter().enumerate() {
        let got = view_motion(&r.looks, &r.snap, i).barrel_pitch();
        let role = r.looks.name_of(v);
        if role == "siege_artillery" {
            assert_eq!(got, want, "{role}");
            raised += 1;
        } else {
            assert_eq!(got, 0.0, "{role}");
        }
    }
    assert!(raised > 0, "the sandbox has siege artillery");
}

/// The raised howitzer, as the shipped model draws it: the muzzle anchor of a real siege artillery (both factions' set v6
/// models) is higher with the pitch of the look than level, by about the barrel's length times the sine of 28 degrees,
/// and not moved sideways.
#[test]
fn the_shipped_siege_artillery_has_its_muzzle_raised() {
    let mut r = runner("--sandbox");
    step_to(&mut r, 3);
    let mut checked = 0;
    let views: Vec<_> = r.snap.views().to_vec();
    for (i, v) in views.iter().enumerate() {
        if r.looks.name_of(v) != "siege_artillery" {
            continue;
        }
        let raised = view_motion(&r.looks, &r.snap, i);
        assert_eq!(raised.barrel_pitch(), 28.0_f32.to_radians());
        let at = |r: &mut Runner, m: sf_render::Motion| {
            r.instancer.update_tick([m]);
            sf_render::glam::Vec3::from(
                r.instancer
                    .anchor_world(v.id.index(), "muzzle", 0, 1.0, |_, _| 0.0)
                    .expect("the model has a muzzle anchor"),
            )
        };
        let level = at(&mut r, raised.with_barrel_pitch(0.0));
        let up = at(&mut r, raised);
        let rise = up.y - level.y;
        assert!(
            (rise - EXPECTED_RISE_M).abs() < 0.15,
            "{}: the muzzle rose {rise} m",
            r.looks.name_of(v)
        );
        // The rise is about the barrel's pivot: the muzzle comes in towards the unit as it goes up.
        let [ux, uz] = sf_math::render_bridge::vec2_to_f32(v.pos)
            .map(|c| c * sf_math::render_bridge::METRES_PER_CELL);
        let reach = |p: sf_render::glam::Vec3| (p.x - ux).hypot(p.z - uz);
        assert!(
            reach(up) < reach(level),
            "{} against {}",
            reach(up),
            reach(level)
        );
        checked += 1;
    }
    assert!(checked > 0, "the sandbox has siege artillery");
}

/// How far the muzzle of the shipped siege artillery rises when its barrel goes up 28 degrees, metres (measured).
/// Set v6 (WP11.12j2) puts the muzzle anchor 4000 mm from the barrel's pivot (`units.<stem>.muzzle_x` in
/// `assets/design/model_paint_vehicle.ron`, both factions), and 4.0 m x sin 28 degrees = 1.878 m, the measured rise.
/// The set v5 models had about 5.5 m pivot to muzzle (2.6 m). The design sheets' barrel share of 0.65 of the body
/// length (`barrel_permille: Some(650)`, held to +-5 %) measures the whole barrel subtree (about 4.48 m, mantlet
/// included), not the 4.0 m from the pivot to the muzzle anchor that sets the rise.
const EXPECTED_RISE_M: f32 = 1.88;

/// A shot the effects show makes the shooter's muzzle anchor slide back along the bore by the weapon's distance at
/// the peak of the curve, and come home by its end; a rifle shot moves nothing. Through `fx.frame_with` and the two
/// runner methods the frame calls.
#[test]
fn a_shown_shot_slides_the_drawn_muzzle_back_and_it_returns() {
    let mut r = runner("--sandbox");
    step_to(&mut r, 3);
    let tank = view_of(&r, "heavy_tank");
    let rest = muzzle(&r, &tank);
    let look = VehicleLook::embedded();
    let rec = look.recoil("twin_cannon").unwrap();
    // Nothing fired yet: nothing is back.
    r.apply_recoils(5.0);
    assert!((muzzle(&r, &tank) - rest).length() < 1e-5);
    // A rifle shot of the tank (no recoil in the file) starts nothing.
    let rifle = shot_of(&r, &tank, "rifle");
    r.fx.push_events(&[rifle]);
    r.build_effects(1.0, 0.016);
    assert_eq!(r.fx.shown().len(), 1, "the shot was shown");
    r.note_recoils(5.0);
    assert_eq!(r.recoils.active(), 0);
    // The tank's own weapon does.
    let cannon = shot_of(&r, &tank, "twin_cannon");
    r.fx.push_events(&[cannon]);
    r.build_effects(1.0, 0.016);
    r.note_recoils(5.0);
    assert_eq!(r.recoils.active(), 1);
    r.apply_recoils(5.0 + f64::from(rec.back_s));
    let back = (muzzle(&r, &tank) - rest).length();
    assert!(
        (back - rec.distance_m).abs() < 0.01,
        "the muzzle is {back} m back, want {}",
        rec.distance_m
    );
    // Half way home it is half back; at the end it is where it was and the barrel is dropped.
    r.apply_recoils(5.0 + f64::from(rec.back_s + 0.5 * rec.return_s));
    let half = (muzzle(&r, &tank) - rest).length();
    assert!((half - 0.5 * rec.distance_m).abs() < 0.01, "half {half}");
    r.apply_recoils(5.0 + f64::from(rec.duration_s()) + 0.01);
    assert!((muzzle(&r, &tank) - rest).length() < 1e-5);
    assert_eq!(r.recoils.active(), 0);
    // Other tanks did not move: only the shooter's slot was listed.
    let other = r
        .snap
        .views()
        .iter()
        .find(|v| v.id != tank.id && v.has_stats && v.turret.is_some())
        .copied();
    if let Some(o) = other {
        let rest_o = muzzle(&r, &o);
        r.recoils
            .on_fire(&[shot_of(&r, &tank, "twin_cannon")], u32::MAX, 9.0);
        r.apply_recoils(9.0 + f64::from(rec.back_s));
        assert!((muzzle(&r, &o) - rest_o).length() < 1e-5);
    }
}

/// Building the units of a frame tells the instancer how full every harvester's bin is, and nothing about any other unit: empty at the
/// start of the sandbox, and the share of the capacity once one has mined.
#[test]
fn the_default_game_fills_the_bins_of_its_harvesters() {
    let mut r = runner("--sandbox --harvest");
    step_to(&mut r, 3);
    let miner = view_of(&r, "harvester");
    r.build_units(0.0, 0.0, None);
    assert_eq!(r.instancer.load_share(miner.id.index()), Some(0.0));
    let tank = view_of(&r, "heavy_tank");
    assert_eq!(r.instancer.load_share(tank.id.index()), None);
    // The scene's first harvester has no orders; `--harvest` adds those that mine.
    let mut tick = 3;
    let (slot, load, capacity) = loop {
        tick += 200;
        assert!(tick < 6000, "no harvester of the sandbox ever mined");
        step_to(&mut r, tick);
        let loaded = r.snap.views().iter().find_map(|v| {
            let (load, capacity) = r.snap.cargo_of(v.id)?;
            (load > 0).then_some((v.id.index(), load, capacity))
        });
        if let Some(found) = loaded {
            break found;
        }
    };
    r.build_units(0.0, 0.0, None);
    assert_eq!(
        r.instancer.load_share(slot),
        Some(f32::from(load) / f32::from(capacity))
    );
}

/// A restart replaces the scene: the new game has no barrel sliding.
#[test]
fn a_new_scene_has_no_barrel_sliding() {
    let mut r = runner("--sandbox");
    step_to(&mut r, 3);
    let tank = view_of(&r, "heavy_tank");
    let cannon = shot_of(&r, &tank, "twin_cannon");
    r.recoils.on_fire(&[cannon], u32::MAX, 1.0);
    assert_eq!(r.recoils.active(), 1);
    let fresh = runner("--sandbox");
    let options = r.options.clone();
    r.replace_scene(fresh, options);
    assert_eq!(r.recoils.active(), 0);
}

/// Exhaust in the default game: set v5 has no `fx_exhaust` anchor on any role, so nothing is drawn however
/// the units move; the vehicle trial's tank (WP11.8-0) has none either until the model gets one.
#[test]
fn the_default_game_has_no_exhaust_anchor_on_any_vehicle() {
    let mut r = runner("--sandbox");
    step_to(&mut r, 3);
    let prefix = sf_data::effects::Effects::embedded().exhaust.anchor;
    let mut with_muzzle = 0;
    for v in r.snap.views() {
        let found = r
            .instancer
            .anchor_world(v.id.index(), &prefix, 0, 1.0, |_, _| 0.0);
        assert!(found.is_none(), "{}", r.looks.name_of(v));
        if r.instancer.has_anchor(v.id.index(), "muzzle") {
            with_muzzle += 1;
        }
    }
    // The control: the models did load (without them no unit has any anchor and the loop above proves nothing).
    assert!(
        with_muzzle > 0,
        "no vehicle has a muzzle anchor: the models did not load"
    );
}
