//! WP11.14e (kept from #229, adapted to the design of WP11.14i): the match `m1_props`, one of every kind of prop round the
//! human's construction centre, loads through the production `matchplay::with_props` and a save of it restores onto the
//! fresh match. The game's loading and drawing of props are WP11.14i (`props_view.rs`).

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::mission::MissionDef;
use sf_data::units::UnitDefs;
use sf_game::{matchplay, playfield};
use sf_sim::{Cell, World, WorldConfig};

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The world of the named match before its first tick, as the game makes it (`runner::match_fresh`).
fn fresh(name: &str) -> (World, MissionDef, UnitDefs) {
    let assets = assets();
    let def = matchplay::load(&matchplay::file_path(Some(Path::new(name)), &assets)).unwrap();
    let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
    let cells = map.size_in_cells();
    let defs = UnitDefs::embedded();
    let world = playfield::make_world(
        WorldConfig::new(def.seed).with_map_size(cells.0, cells.1),
        &map,
    )
    .unwrap();
    let world = matchplay::configure(world, &def, &defs).unwrap();
    let world = matchplay::with_props(world, &def, &defs, &assets).unwrap();
    (world, def, defs)
}

fn started(name: &str) -> World {
    let (mut world, def, defs) = fresh(name);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    world
}

#[test]
fn the_matches_a_player_starts_load_their_props_and_the_duels_have_none() {
    let w = started("m1_props");
    // props_m1.ron holds 26 props: one of every kind round the construction centre.
    assert_eq!(w.prop_count(), 26);
    let pine = w.prop(0).unwrap();
    assert_eq!(
        (pine.kind, pine.cell, pine.fell),
        (1, Cell::new(7, 64), None)
    );
    let house = w.prop(20).unwrap();
    assert_eq!(
        (house.kind, house.footprint, house.facing),
        (8, (3, 2), sf_math::Facing::new(128))
    );
    // The blocking marks are in: a pine keeps every ground class out.
    assert!(w.prop_blocks(0, Cell::new(7, 64)));
    // WP11.14g: the maps have props in every match a player starts, and none in the duels, whose results are pinned.
    for (name, count) in [("m1", 705), ("m1_ai", 705), ("m2_ai", 1012)] {
        let (w, def, _) = fresh(name);
        assert_eq!(w.prop_count(), count, "{name}");
        assert_eq!(def.props.as_deref(), Some("props.ron"), "{name}");
    }
    for name in ["m1_duel", "m2_duel"] {
        let (w, def, _) = fresh(name);
        assert_eq!((w.prop_count(), def.props), (0, None), "{name}");
    }
}

#[test]
fn a_save_of_a_props_match_restores_onto_the_fresh_match() {
    let mut w = started("m1_props");
    for _ in 0..20 {
        w.step();
    }
    let bytes = w.save().expect("a world with props saves (format 8 on)");
    let (fresh, _, _) = fresh("m1_props");
    let back = World::restore(fresh, &bytes).expect("restores onto the fresh match");
    assert_eq!(back.prop_count(), 26);
    assert_eq!(back.checksum(), w.checksum());
}
