//! WP11.20w-1, the bench "a fight beside a wood" (`assets/bench/m2_wood.ron` and `m2_wood_fight.ron`, `sf_game
//! --match .. --waves ..`): the match starts, the waves appear beside the pine woods, on free ground, and fight.

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::{matchplay, playfield, skirmish};
use sf_sim::{World, WorldConfig};

const SITE: (i32, i32) = (76, 21);

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The world as `runner::match_scene` leaves it: the match started, one tick run, then the waves scheduled.
fn started() -> (World, u32, usize) {
    let assets = assets();
    let def = matchplay::load(&assets.join("bench/m2_wood.ron")).unwrap();
    let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
    let cells = map.size_in_cells();
    assert_eq!(cells, (112, 112));
    let defs = UnitDefs::embedded();
    matchplay::check(&def, &defs, cells, sf_sim::PlayerId(0)).unwrap();
    assert!(
        matchplay::ais(&def, &defs, &assets).unwrap().is_empty(),
        "a computer player would take the wave units over"
    );
    let world = playfield::make_world(
        WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
        &map,
    )
    .unwrap();
    let world = matchplay::configure(world, &def, &defs).unwrap();
    let mut world = matchplay::with_props(world, &def, &defs, &assets).unwrap();
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    assert_eq!(world.step().commands_ignored, 0);
    let before = world.len();
    let waves = skirmish::from_file(&assets.join("bench/m2_wood_fight.ron"), &defs).unwrap();
    assert_eq!(
        (
            waves.sites[0].at.0 * 112 / 256,
            waves.sites[0].at.1 * 112 / 256
        ),
        SITE
    );
    let scheduled = skirmish::schedule_waves(&mut world, &waves, &defs, cells);
    assert_eq!(u64::from(scheduled), waves.units());
    (world, scheduled, before)
}

#[test]
fn the_waves_fight_beside_the_pine_woods() {
    let (mut world, scheduled, before) = started();
    // 37 waves of 8 units a side.
    assert_eq!(scheduled, 37 * 16);
    // The first wave comes with the next tick, every unit of it.
    let report = world.step();
    assert_eq!(report.commands_ignored, 0);
    assert_eq!(world.len(), before + 16);
    // It stands in the open: no prop on a cell the fight begins on, and a wood within 10 cells.
    let props: Vec<_> = (0..world.prop_count() as u32)
        .filter_map(|i| world.prop(i))
        .map(|p| (p.kind, p.cell.x as i32 - SITE.0, p.cell.y as i32 - SITE.1))
        .collect();
    assert!(
        !props
            .iter()
            .any(|&(_, x, y)| (-4..=3).contains(&x) && (-3..=3).contains(&y))
    );
    let pine = sf_data::props::PropDefs::embedded()
        .get("pine")
        .unwrap()
        .kind;
    let near = props
        .iter()
        .filter(|&&(kind, x, y)| kind == pine && x.abs() <= 10 && (-10..0).contains(&y))
        .count();
    assert!(near >= 20, "{near} pines north of the site");
    // And it is a fight for as long as a measurement lasts: every five seconds has shots, and units die.
    let mut deaths = 0;
    for window in 0..6 {
        let mut shots = 0;
        for _ in 0..100 {
            assert_eq!(
                world.step().commands_ignored,
                0,
                "a wave that found no room"
            );
            shots += world.shots().len();
            deaths += world.deaths().len();
        }
        println!("window {window}: {shots} shots, {deaths} deaths so far");
        assert!(shots > 0, "window {window}");
    }
    assert!(deaths > 0);
}

#[test]
fn a_waves_file_that_is_wrong_is_refused_with_its_path() {
    let defs = UnitDefs::embedded();
    let missing = skirmish::from_file(Path::new("no/such/file.ron"), &defs).unwrap_err();
    assert!(
        missing.contains("--waves") && missing.contains("file.ron"),
        "{missing}"
    );
    // A match file is no waves file.
    let other = skirmish::from_file(&assets().join("bench/m2_wood.ron"), &defs);
    assert!(other.unwrap_err().contains("m2_wood.ron"));
}
