//! WP11.14b: what props cost a tick. 5,000 props of the shipped kinds and 200 units that fight (riflemen,
//! siege guns and light tanks, choosing their own targets) on a 96x96 map, against the same world without
//! props, stepped alternately. Prints the mean and the 99th percentile of the tick time of both worlds.
//! The timing is relative (the container and CI are shared machines); the assertions are on the work.

use std::time::{Duration, Instant};

use sf_bridge::{movement_table, prop_rules, terrain_defs, unit_table, weapon_table};
use sf_data::movement::MovementCosts;
use sf_data::props::{PlacedProp, PropDefs, PropsFile};
use sf_data::terrain::TerrainTypes;
use sf_data::units::UnitDefs;
use sf_math::{Fx, Vec2};
use sf_sim::{Command, Kind, PlayerId, Terrain, Tick, World, WorldConfig};

const MAP: u32 = 96;
const PROPS: usize = 5000;
const RIFLEMAN: Kind = Kind(12);
const LIGHT_TANK: Kind = Kind(19);
const SIEGE: Kind = Kind(21);

/// The cells of the units: eight rows of 25 (every other column), four per side, with props between them.
fn unit_cells() -> Vec<(u32, u32, PlayerId, Kind)> {
    let mut v = Vec::new();
    for x in (23..73).step_by(2) {
        for y in 38..42 {
            let kind = if y == 38 && x % 3 == 0 {
                SIEGE
            } else {
                RIFLEMAN
            };
            v.push((x, y, PlayerId(0), kind));
        }
        for y in 46..50 {
            let kind = if y == 46 && x % 3 == 0 {
                LIGHT_TANK
            } else {
                RIFLEMAN
            };
            v.push((x, y, PlayerId(1), kind));
        }
    }
    v
}

/// 5,000 props of the shipped kinds on about two thirds of the cells, none on a unit's cell and none in the
/// four rows between the two sides (so they meet).
fn props_file() -> PropsFile {
    let kinds = [
        "pine",
        "broadleaf",
        "sapling",
        "hedge",
        "fence",
        "sandbag_wall",
        "stone_wall",
        "rock_small",
    ];
    let units = unit_cells();
    let mut props = Vec::new();
    for y in 0..MAP {
        for x in 0..MAP {
            if props.len() == PROPS {
                break;
            }
            let lane = (42..46).contains(&y);
            if lane || units.iter().any(|u| (u.0, u.1) == (x, y)) || (x * 7 + y * 3) % 9 >= 6 {
                continue;
            }
            props.push(PlacedProp {
                def: kinds[((x + y) % 8) as usize].to_string(),
                cell: (x, y),
                facing: 0,
            });
        }
    }
    assert_eq!(props.len(), PROPS);
    PropsFile {
        ditches: Vec::new(),
        scrub: Vec::new(),
        props,
        ploughed: Vec::new(),
        ruins: Vec::new(),
    }
}

fn build(with_props: bool) -> World {
    let defs = UnitDefs::embedded();
    let types = TerrainTypes::embedded();
    let costs = MovementCosts::from_defs(&defs, &types).unwrap();
    let layer = vec![0_u8; (MAP * MAP) as usize];
    let terrain = Terrain::from_layer(MAP, MAP, &layer, &terrain_defs(&types, &costs)).unwrap();
    let mut w = World::with_terrain(
        WorldConfig::new(0x0001_114B).with_map_size(MAP, MAP),
        terrain,
    )
    .unwrap()
    .with_units(unit_table(&defs).unwrap())
    .unwrap()
    .with_movement(movement_table(&costs).unwrap())
    .unwrap()
    .with_weapons(weapon_table(&defs).unwrap())
    .unwrap()
    .with_targeting(sf_sim::TargetingConfig::DEFAULT)
    .unwrap()
    .with_destruction(sf_sim::DestructionConfig::DEFAULT)
    .unwrap();
    if with_props {
        let rules = prop_rules(&PropDefs::embedded(), &props_file(), &defs, (MAP, MAP)).unwrap();
        w = w.with_props(rules).unwrap();
    }
    for (x, y, owner, kind) in unit_cells() {
        let pos = Vec2::new(
            Fx::from_int(x as i32) + Fx::HALF,
            Fx::from_int(y as i32) + Fx::HALF,
        );
        w.schedule(Tick(0), owner, Command::SpawnUnit { kind, pos, owner })
            .unwrap();
    }
    w
}

fn p99(mut v: Vec<Duration>) -> Duration {
    v.sort_unstable();
    v[(v.len() * 99 / 100).min(v.len() - 1)]
}

#[test]
fn five_thousand_props_and_two_hundred_fighting_units() {
    let ticks = if cfg!(debug_assertions) { 40 } else { 3000 };
    let mut plain = build(false);
    let mut props = build(true);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut hurt = 0_usize;
    let mut fell = 0_usize;
    for t in 0..ticks {
        let order = if t % 2 == 0 {
            [false, true]
        } else {
            [true, false]
        };
        for with in order {
            let w = if with { &mut props } else { &mut plain };
            let started = Instant::now();
            w.step();
            let spent = started.elapsed();
            if with {
                b.push(spent);
            } else {
                a.push(spent);
            }
        }
        let r = props.prop_report().unwrap();
        hurt += r.hurt.len();
        fell += r.fell.len();
    }
    let mean = |v: &[Duration]| v.iter().sum::<Duration>() / v.len() as u32;
    println!(
        "props_perf: {PROPS} props, {} units, {ticks} ticks: without props mean {:?} p99 {:?}; with props mean {:?} p99 {:?}; {hurt} prop hits, {fell} props fell, {} and {} units left",
        unit_cells().len(),
        mean(&a),
        p99(a.clone()),
        mean(&b),
        p99(b.clone()),
        plain.len(),
        props.len(),
    );
    assert_eq!(props.prop_count(), PROPS);
    assert!(unit_cells().len() == 200);
    if !cfg!(debug_assertions) {
        // The fight really happened, and the splash really reached the props.
        assert!(props.len() < 200 && plain.len() < 200, "nobody died");
        assert!(hurt > 0 && fell > 0, "{hurt} hits, {fell} falls");
    }
}
