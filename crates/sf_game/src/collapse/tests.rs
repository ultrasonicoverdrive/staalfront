//! Above each test is the mutation it is there to catch.

use super::*;
use crate::looks::Looks;
use crate::roster::{Roster, faction_of_owner};
use crate::sim_snapshot::SimSnapshot;
use crate::wreck_looks::{EMBEDDED_WRECK_LOOKS, WreckLooks};
use sf_data::damage::Stage;
use sf_data::units::UnitDefs;
use sf_sim::{Cell, Footprint, Kind, PlayerId, Tick, WreckKind};

const LONG: u64 = 1200;

fn looks() -> &'static CollapseLooks {
    &WreckLooks::shipped().collapse
}

/// Rubble of a power plant of `owner` with its corner on (`x`, 4), `lain` ticks old.
fn rubble(owner: u8, x: u32, lain: u64) -> WreckView {
    WreckView {
        kind: WreckKind::Rubble,
        unit: Kind(UnitDefs::embedded().kind_of("power_plant").unwrap()),
        owner: PlayerId(owner),
        pos: sf_math::Vec2::from_ints(x as i32 + 1, 5),
        facing: sf_math::Facing::default(),
        size: sf_math::Fx::ZERO,
        footprint: Some(Footprint {
            width: 2,
            height: 2,
        }),
        anchor: Some(Cell::new(x, 4)),
        born: Tick(100),
        ticks_left: LONG - lain,
        lifetime: LONG,
    }
}

/// The looks of the game, with its models.
pub(crate) fn sandbox_looks() -> Looks {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let models = std::fs::read_to_string(assets.join(crate::roster::MODELS_FILE)).unwrap();
    let icons = sf_render::IconAtlas::load(&assets.join("icons"));
    let base = sf_render::Style::embedded().scaled(3.0);
    let roster = Roster::build(&UnitDefs::embedded(), &base, &icons, &assets, &models, true);
    let roster = roster.expect("the shipped roster");
    Looks::Roster {
        roster: Box::new(roster),
        crowd: crate::population::Population::new(None),
    }
}

/// Mutations: the first tick played twice; the bound of the shell dropped, or one tick off; the sink linear or not whole at the end.
#[test]
fn the_shell_is_there_until_it_is_down_and_falls_faster_and_faster() {
    let c = looks();
    let last = u64::from(c.shell_ticks);
    let still = ShellPose {
        dim: 1.0,
        ..ShellPose::default()
    };
    let mut before = 0.0;
    let mut step = 0.0;
    // The first snapshot is one of 0 ticks, and nothing has moved in it.
    let mut end = still;
    assert_eq!(c.shell(&rubble(0, 4, 0)), Some([still; 2]));
    for lain in 1..=last {
        let [a, b] = c.shell(&rubble(0, 4, lain)).expect("still coming down");
        assert_eq!(a, end, "each tick begins where the one before ended");
        end = b;
        assert!(b.fall.sink - a.fall.sink > step, "faster at {lain}");
        step = b.fall.sink - a.fall.sink;
        before = b.fall.sink;
        assert!(a.shift[0].hypot(a.shift[1]) <= c.shake_m);
        assert!(b.dim <= a.dim, "never lighter again");
    }
    assert_eq!(before, c.shell_sink_m);
    let dark = c.shell(&rubble(0, 4, last)).unwrap()[1].dim;
    assert!((dark - c.shell_dim).abs() < 1e-6);
    for lain in [last + 1, last + 2, LONG / 2, LONG] {
        assert_eq!(c.shell(&rubble(0, 4, lain)), None, "at {lain}");
    }
}

/// Mutations: no tilt; the hash without the place or without the tick; only along the facing.
#[test]
fn it_leans_a_few_degrees_any_way_by_where_and_when_it_died() {
    let c = looks();
    let lean = |x, born| {
        let mut w = rubble(0, x, u64::from(c.shell_ticks));
        w.born = Tick(born);
        let end = c.shell(&w).unwrap()[1].fall;
        (end.tilt, end.roll)
    };
    let all: Vec<_> = (0..64).map(|i| lean(4 + i, 100)).collect();
    for (tilt, roll) in &all {
        let degrees = tilt.hypot(*roll).to_degrees();
        assert!(degrees > c.tilt_degrees.0 - 0.01 && degrees < c.tilt_degrees.1 + 0.01);
    }
    for ahead in [false, true] {
        for right in [false, true] {
            let there = |(t, r): &&(f32, f32)| (*t > 0.0) == ahead && (*r > 0.0) == right;
            assert!(all.iter().filter(there).count() > 4, "{ahead} {right}");
        }
    }
    assert_ne!(lean(4, 100), lean(4, 101));
    assert_eq!(lean(4, 100), lean(4, 100));
}

/// Mutations: the rubble there from the start; it does not come up; one that is old does not lie on the ground.
#[test]
fn the_rubble_is_hidden_before_its_moment_and_then_comes_up() {
    let c = looks();
    let from = u64::from(c.rubble_from_ticks);
    for lain in 0..=from {
        assert_eq!(c.rubble(&rubble(0, 4, lain)), None, "at {lain}");
    }
    let mut before = c.rubble_sink_m;
    for lain in from + 1..=u64::from(c.rubble_lies_after()) {
        let [a, b] = c.rubble(&rubble(0, 4, lain)).expect("it is there");
        assert_eq!(a, before);
        assert!(b < a);
        before = b;
    }
    assert_eq!(before, 0.0);
    // Never neither of the two.
    assert!(c.shell(&rubble(0, 4, from + 1)).is_some());
}

/// Mutation: any part of the collapse asked of something that has lain long (a loaded game, out of the fog).
#[test]
fn old_rubble_simply_lies_there() {
    let c = looks();
    for lain in [
        u64::from(c.shell_ticks) + 1,
        200,
        LONG - u64::from(c.end_ticks) - 1,
    ] {
        let w = rubble(0, 4, lain);
        assert_eq!(c.shell(&w), None);
        assert_eq!(c.rubble(&w), Some([0.0; 2]), "at {lain}");
    }
}

/// Mutations: the end sink worked out from the age in place of `ticks_left`; its bound; none at all.
#[test]
fn at_the_end_of_its_time_the_rubble_sinks_away() {
    let c = looks();
    let end = u64::from(c.end_ticks);
    for lifetime in [600, LONG] {
        let at = |left: u64| {
            let mut w = rubble(0, 4, 0);
            (w.lifetime, w.ticks_left) = (lifetime, left);
            c.rubble(&w).unwrap()
        };
        assert_eq!(at(end), [0.0; 2]);
        let mut before = 0.0;
        for left in (0..end).rev() {
            let [a, b] = at(left);
            assert_eq!(a, before);
            assert!(b > a, "at {left} of {lifetime}");
            before = b;
        }
        assert_eq!(before, c.rubble_sink_m);
    }
}

/// Mutation: a vehicle's wreck treated as rubble.
#[test]
fn the_wreck_of_a_vehicle_neither_falls_nor_sinks() {
    for left in [LONG - 1, 300, 0] {
        let mut w = rubble(0, 4, 0);
        (w.kind, w.footprint, w.anchor) = (WreckKind::Vehicle, None, None);
        w.ticks_left = left;
        assert_eq!(looks().shell(&w), None);
        assert_eq!(looks().rubble(&w), Some([0.0; 2]));
    }
}

/// Mutations: the wreck colour or the other faction's model; the intact model; the shell can be picked; the shell in the
/// slot of a wreck or of another shell; living structures drawn otherwise.
#[test]
fn the_shell_carries_the_owners_look_and_has_a_slot_of_its_own() {
    let looks = sandbox_looks();
    let roster = looks.roster().unwrap();
    let mut shapes = Vec::new();
    for owner in [0, 1] {
        let w = rubble(owner, 4, 3);
        let m = looks.shell_motion(&w, 7).expect("coming down");
        let want = roster.shape_damaged(w.unit, faction_of_owner(owner), Stage::Heavy);
        assert_eq!(Some(m.shape), want);
        assert_eq!(m.player, owner);
        assert!(m.is_inert() && m.is_structure());
        shapes.push(m.shape);
    }
    assert_ne!(shapes[0], shapes[1], "a model per faction");

    let (views, table) = SimSnapshot::test_views(&[("power_plant", 0, 20, 20, 10)]);
    let mut snap = SimSnapshot::of_views(views, table);
    let alive: Vec<_> = crate::runner::motions_of(&looks, &snap).collect();
    snap.set_wrecks_for_test(vec![rubble(0, 4, 10), rubble(1, 8, 10), rubble(1, 12, 300)]);
    let all: Vec<_> = crate::runner::motions_of(&looks, &snap).collect();
    assert_eq!(all[..1], alive[..], "what lives is drawn as before");
    // Three times rubble, then the two that come down.
    assert_eq!(all.len(), 1 + 3 + 2);
    let slots: std::collections::BTreeSet<_> = all.iter().map(|m| m.id.index()).collect();
    assert_eq!(slots.len(), all.len());
}

/// Mutation: no turret angle, so that the gun turns to the demo's aim (the middle of the map).
#[test]
fn the_gun_of_a_defence_building_stays_ahead_as_it_goes_down() {
    let looks = sandbox_looks();
    for unit in ["defence_tower", "advanced_defences", "decoy_emplacement"] {
        for owner in [0, 1] {
            let mut w = rubble(owner, 4, 3);
            w.unit = Kind(UnitDefs::embedded().kind_of(unit).unwrap());
            w.facing = sf_math::Facing::new(40);
            let Some(m) = looks.shell_motion(&w, 7) else {
                panic!("{unit} of {owner} has no shell");
            };
            assert_eq!(m.turret_yaw(0.5), Some(0.0), "{unit} of {owner}");
            assert!(m.dim() < 1.0);
            assert!(m.dark_windows(), "{unit} of {owner}");
        }
    }
}

/// Mutation: a number that is not checked, or refused without its name.
#[test]
fn bad_numbers_are_refused_by_name() {
    let swap = |from: &str, to: &str| {
        let text = EMBEDDED_WRECK_LOOKS.replacen(from, to, 1);
        assert_ne!(text, EMBEDDED_WRECK_LOOKS, "{from}");
        WreckLooks::from_ron(&text).expect_err(to)
    };
    for (from, to, name) in [
        ("shell_ticks: 30", "shell_ticks: 0", "shell_ticks"),
        ("shell_ticks: 30", "shell_ticks: 5", "rubble_from_ticks"),
        ("shell_sink_m: 9.0", "shell_sink_m: -1.0", "shell_sink_m"),
        ("tilt_degrees: (3.0", "tilt_degrees: (8.0", "tilt_degrees"),
        ("shell_dim: 0.4", "shell_dim: 0.0", "shell_dim"),
        ("shake_m: 0.12", "shake_m: NaN", "shake_m"),
        ("shake_ticks: 14", "shake_ticks: 201", "shake_ticks"),
        (
            "fire_from_ticks: 46",
            "fire_from_ticks: 21",
            "fire_from_ticks",
        ),
        (
            "fire_grow_ticks: 20",
            "fire_grow_ticks: 0",
            "fire_grow_ticks",
        ),
        (
            "rubble_rise_ticks: 14",
            "rubble_rise_ticks: 0",
            "rubble_rise_ticks",
        ),
        ("rubble_sink_m: 2.2", "rubble_sink_m: 0.0", "rubble_sink_m"),
        ("end_ticks: 40", "end_ticks: 0", "end_ticks"),
        ("dust_max_px: 900.0", "dust_max_px: 4000.0", "dust_max_px"),
        (
            "dust_fill_screens: 1.3",
            "dust_fill_screens: 1.5",
            "dust_fill_screens",
        ),
        ("every_m: 3.4", "every_m: 0.0", "dust[0] (wisp): every_m"),
        ("grow: 1.6", "grow: inf", "dust[0] (wisp): grow"),
    ] {
        let e = swap(from, to);
        assert!(e.contains("collapse.") && e.contains(name), "{to}: {e}");
    }
}

/// Mutation: the dim left out of `wreck_motion`, or applied to rubble too.
#[test]
fn a_vehicle_wreck_is_dim_by_its_stage_and_rubble_is_not() {
    use crate::wreck_looks::{WreckStage, stage_of};
    let looks = sandbox_looks();
    let dims = &WreckLooks::shipped().stages.dim;
    let mut seen = Vec::new();
    for age in [0, 100, 300, 500] {
        let mut w = rubble(0, 4, age);
        w.kind = WreckKind::Vehicle;
        w.footprint = None;
        w.anchor = None;
        w.size = sf_math::Fx::from_int(1);
        w.unit = Kind(UnitDefs::embedded().kind_of("heavy_tank").unwrap());
        w.lifetime = 600;
        w.ticks_left = 600 - age;
        let m = looks.wreck_motion(&w, 5).expect("a wreck");
        let want = match stage_of(&w) {
            WreckStage::Blast => dims.blast,
            WreckStage::FierceFire => dims.fierce,
            WreckStage::Smoulder => dims.smoulder,
            WreckStage::Cold => dims.cold,
        };
        assert_eq!(m.dim(), want, "age {age}");
        seen.push(m.dim());
    }
    assert_eq!(seen, [0.55, 0.62, 0.80, 1.0]);
    // Rubble keeps its light, at every age after it is up.
    for age in [30, 300, 900] {
        let m = looks.wreck_motion(&rubble(0, 4, age), 5).expect("rubble");
        assert_eq!(m.dim(), 1.0, "rubble at {age}");
    }
}
