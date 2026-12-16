//! WP11.14b: props in the simulation (`docs/rules/props.md`), through the scenarios `props_shelling` and
//! `props_order`: real siege guns shell units among props on the map m1.

mod common;

use common::scenario_path;
use sf_headless::cli::parse_checksum;
use sf_headless::run::{RunOptions, run};
use sf_headless::scenario::Scenario;
use sf_sim::props::{PropLeaves, PropView};
use sf_sim::{Cell, EntityId, World};

const SHELLING_EXPECTED: &str = include_str!("../../../assets/scenarios/props_shelling.expected");
const ORDER_EXPECTED: &str = include_str!("../../../assets/scenarios/props_order.expected");

const FOOT: u16 = 0;
const TRACKED: u16 = 2;

fn scenario(name: &str) -> Scenario {
    Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap()
}

fn world(name: &str) -> World {
    scenario(name).build_world().unwrap()
}

fn check(name: &str, expected: &str) {
    let s = scenario(name);
    let outcome = run(&s, &RunOptions::for_scenario(&s)).unwrap();
    assert_eq!(
        outcome.final_checksum,
        parse_checksum(expected).unwrap(),
        "{name}: {:#018x}",
        outcome.final_checksum
    );
}

#[test]
fn the_final_checksums_are_the_pinned_values() {
    check("props_shelling", SHELLING_EXPECTED);
    check("props_order", ORDER_EXPECTED);
}

/// The prop whose footprint starts at `(x, y)`.
fn prop_at(w: &World, x: u32, y: u32) -> PropView {
    (0..w.prop_count() as u32)
        .filter_map(|i| w.prop(i))
        .find(|p| p.cell == Cell::new(x, y))
        .unwrap_or_else(|| panic!("no prop at ({x}, {y})"))
}

fn cell_of(w: &World, slot: u32) -> Option<Cell> {
    w.get(EntityId::new(slot, 0)).and_then(|v| w.cell_at(v.pos))
}

#[test]
fn the_props_load_only_when_the_mission_names_a_props_file() {
    let w = world("props_shelling");
    assert_eq!(w.prop_count(), 17);
    assert_eq!(prop_at(&w, 72, 80).kind, 1, "a pine");
    // The same definitions and mission without the `props` field: no props, and no section `p`.
    let mut s = scenario("props_shelling");
    s.match_props = None;
    let bare = s.build_world().unwrap();
    assert_eq!(bare.prop_count(), 0);
    assert!(bare.prop_report().is_none());
    assert_ne!(bare.checksum(), w.checksum());
}

#[test]
fn shelling_fells_props_by_their_own_percentages_away_from_the_guns() {
    let mut w = world("props_shelling");
    let mut fell_at = Vec::new();
    let mut tank_cells = Vec::new();
    for _ in 0..600 {
        w.step();
        let report = w.prop_report().unwrap();
        for f in &report.fell {
            fell_at.push((
                f.index,
                report.tick.0,
                f.direction,
                f.killer.map(|k| k.index()),
            ));
        }
        // Player 0's light tank never stands on a cell a standing prop keeps tracks out of.
        if let Some(c) = cell_of(&w, 4) {
            assert!(
                !w.prop_blocks(TRACKED, c),
                "tank on {c:?} at {:?}",
                w.tick()
            );
            tank_cells.push(c);
        }
    }
    // Pines and a sapling round the first rifleman: 150 percent of a 90 shell is 135, more than a pine's
    // 120; the broadleaf (150) stands. They fall away from gun 1 to their west: step 0.
    for (x, y) in [(72, 80), (74, 80), (73, 81)] {
        let p = prop_at(&w, x, y);
        assert_eq!(p.fell, Some(0), "({x}, {y})");
        assert_eq!(p.leaves, PropLeaves::Stump);
    }
    let broadleaf = prop_at(&w, 73, 79);
    assert_eq!((broadleaf.fell, broadleaf.hp), (None, 15));
    // The rock is never hurt.
    let rock = prop_at(&w, 71, 82);
    assert_eq!((rock.fell, rock.hp), (None, 0));
    assert!(w.prop_blocks(FOOT, Cell::new(72, 83)));
    // The stone wall takes 200 percent (180 a shell) and falls on the third, as rubble.
    let wall = prop_at(&w, 73, 85);
    assert_eq!(wall.leaves, PropLeaves::Rubble);
    assert_eq!(wall.fell_at.map(|t| t.0), Some(215));
    // Every fall is credited to a gun and each prop falls once.
    let mut indices: Vec<u32> = fell_at.iter().map(|f| f.0).collect();
    indices.dedup();
    assert_eq!(indices.len(), fell_at.len());
    assert!(
        fell_at.iter().all(|f| matches!(f.3, Some(1 | 2))),
        "{fell_at:?}"
    );
    // A fallen fence lets tracks through.
    assert!(prop_at(&w, 74, 86).fell.is_some());
    assert!(!w.prop_blocks(TRACKED, Cell::new(74, 86)));
    // The rifleman walked north through the hedge row (row 90); the tank went round it.
    let rifleman = cell_of(&w, 3).unwrap();
    assert!(rifleman.y < 90, "{rifleman:?}");
    let tank = cell_of(&w, 4).unwrap();
    assert!(tank.y < 90, "{tank:?}");
    assert!(
        tank_cells.iter().any(|c| c.x < 66 || c.x > 70),
        "the tank left the columns of the hedge row"
    );
    // Player 1's tank on a hedge was refused, its rifleman on a hedge made (slot 9).
    assert_eq!(cell_of(&w, 9), Some(Cell::new(67, 90)));
    assert_eq!(w.get(EntityId::new(9, 0)).unwrap().kind.0, 12);
    assert!(w.get(EntityId::new(10, 0)).is_none());
    // The power plant on the pine at (20, 66) was refused.
    assert!(!w.is_occupied(Cell::new(20, 66)));
}

/// What a run looks like, prop by cell: the order of the props file must not change any of it.
fn trace(name: &str) -> Vec<String> {
    let mut w = world(name);
    let mut out = Vec::new();
    for _ in 0..600 {
        w.step();
        let mut props: Vec<String> = (0..w.prop_count() as u32)
            .map(|i| {
                let p = w.prop(i).unwrap();
                format!("{:?} {} {:?} {:?}", p.cell, p.hp, p.fell, p.fell_at)
            })
            .collect();
        props.sort();
        let units: Vec<String> = w
            .snapshot()
            .iter()
            .map(|v| format!("{:?} {:?} {:?} {}", v.id, v.pos, v.facing, v.hp))
            .collect();
        out.push(format!("{} | {}", props.join(";"), units.join(";")));
    }
    out
}

#[test]
fn the_order_of_the_props_file_changes_nothing_that_happens() {
    let a = trace("props_shelling");
    let b = trace("props_order");
    for (t, (x, y)) in a.iter().zip(&b).enumerate() {
        assert_eq!(x, y, "tick {t}");
    }
    // The checksums differ only through the digest of the placements.
    assert_ne!(
        parse_checksum(SHELLING_EXPECTED).unwrap(),
        parse_checksum(ORDER_EXPECTED).unwrap()
    );
}

#[test]
fn a_game_with_props_refuses_to_save() {
    let w = world("props_shelling");
    assert_eq!(
        w.save().unwrap_err().to_string(),
        sf_sim::save::SaveError::Unsupported("props").to_string()
    );
}
