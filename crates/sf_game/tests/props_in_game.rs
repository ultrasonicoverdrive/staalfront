//! WP11.14e: the game loads the props of a match that names a props file, the snapshot carries them, the picture
//! draws them, and a save of such a match restores onto the fresh match. Built with the production functions the
//! game uses (`playfield::make_world`, `matchplay::configure`, `matchplay::prop_rules`, `matchplay::with_props`,
//! `matchplay::schedule`, `SimSnapshot::capture`, `runner::prop_motions`), as `runner::match_fresh` does.

use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::sim_snapshot::SimSnapshot;
use sf_game::{bench_scene, matchplay, playfield};
use sf_sim::World;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The world of the named match before its first tick, with its props as the game gives them.
fn fresh(name: &str) -> (World, sf_data::mission::MissionDef, UnitDefs) {
    let assets = assets();
    let def = matchplay::load(&matchplay::file_path(Some(Path::new(name)), &assets)).unwrap();
    let map = Map::load(&matchplay::map_dir(&def, &assets)).unwrap();
    let cells = map.size_in_cells();
    let defs = UnitDefs::load(&assets.join("config"), &assets).unwrap();
    let world = playfield::make_world(bench_scene::world_config(cells), &map).unwrap();
    let world = matchplay::configure(world, &def, &defs).unwrap();
    let props = matchplay::prop_rules(&def, &defs, &assets, cells).unwrap();
    let world = matchplay::with_props(world, props).unwrap();
    (world, def, defs)
}

fn started(name: &str) -> World {
    let (mut world, def, defs) = fresh(name);
    matchplay::schedule(&mut world, &def, &defs).unwrap();
    world.step();
    world
}

#[test]
fn the_props_match_loads_its_props_and_the_others_have_none() {
    let w = started("m1_props");
    // props_example.ron holds 14 props.
    assert_eq!(w.prop_count(), 14);
    let pine = w.prop(0).unwrap();
    assert_eq!(
        (pine.kind, pine.cell, pine.fell),
        (1, sf_sim::Cell::new(10, 10), None)
    );
    let house = w.prop(10).unwrap();
    assert_eq!(
        (house.kind, house.footprint, house.facing),
        (8, (3, 2), sf_math::Facing::new(128))
    );
    // The blocking marks are in: a pine keeps every ground class out.
    assert!(w.prop_blocks(0, sf_sim::Cell::new(7, 64)));
    for name in ["m1", "m1_ai"] {
        let (w, def, defs) = fresh(name);
        assert_eq!(w.prop_count(), 0, "{name}");
        assert!(
            matchplay::prop_rules(&def, &defs, &assets(), (96, 96))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn a_missing_props_file_stops_the_match_with_its_name() {
    let (_, mut def, defs) = fresh("m1");
    def.props = Some("no_such_props.ron".to_owned());
    let e = matchplay::prop_rules(&def, &defs, &assets(), (96, 96)).unwrap_err();
    assert!(e.contains("no_such_props.ron"), "{e}");
}

#[test]
fn the_snapshot_carries_the_props_and_the_picture_draws_the_explored_ones() {
    let w = started("m1_props");
    let snap = SimSnapshot::capture(&w);
    assert_eq!(snap.props().len(), 26);
    assert_eq!(snap.props()[0], w.prop(0).unwrap());
    // The match has vision rules; every prop of props_m1.ron is in the sight of the construction centre, so all are
    // explored after the first tick and drawn. A prop out on the map would not be (`prop_shown` tested in the lib).
    assert!(snap.props().iter().all(|p| snap.prop_shown(p)));
    let roster = sf_game::roster::Roster::build(
        &UnitDefs::embedded(),
        &sf_render::Style::embedded(),
        &sf_render::IconAtlas::load(&assets().join("icons")),
        &assets(),
        &std::fs::read_to_string(assets().join(sf_game::roster::MODELS_FILE)).unwrap(),
        false,
    )
    .unwrap();
    let looks = sf_game::looks::Looks::Roster {
        roster: Box::new(roster),
        crowd: sf_game::population::Population::new(None),
    };
    let drawn: Vec<_> = sf_game::runner::prop_motions(&looks, &snap, 1000).collect();
    assert_eq!(drawn.len(), 26);
    assert_eq!(drawn[25].id.index(), 1025);
    // Numbered from `first` by the prop's index; a fallen kind with no `down` look aside, every shown prop has a look.
    for m in &drawn {
        let i = m.id.index() - 1000;
        assert!(snap.prop_shown(&snap.props()[i as usize]));
    }
}

#[test]
fn a_save_of_a_props_match_restores_onto_the_fresh_match() {
    let mut w = started("m1_props");
    for _ in 0..20 {
        w.step();
    }
    let bytes = w.save().expect("a world with props saves (format 8)");
    let (fresh, _, _) = fresh("m1_props");
    let back = World::restore(fresh, &bytes).expect("restores onto the fresh match");
    assert_eq!(back.prop_count(), 26);
    assert_eq!(back.checksum(), w.checksum());
}
