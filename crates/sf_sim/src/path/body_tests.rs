//! WP11.12p round 3: the arrival slots, the disc of a group and the formation lattice are spaced by the
//! collision body of a kind (`UnitTable::with_bodies`), not by its `size`. Each test runs the same group order
//! in a world without bodies and in one where the soldiers have a body of two cells.

use sf_math::{Fx, Vec2};

use crate::Command;
use crate::formation::FormationConfig;
use crate::ids::{EntityId, Kind, PlayerId};
use crate::movement::{ClassCosts, Cost, MovementTable};
use crate::orders::Order;
use crate::terrain::{Terrain, TerrainDef, TerrainFlags, TerrainId};
use crate::units::{UnitStats, UnitTable};
use crate::world::{World, WorldConfig};

const SOLDIER: Kind = Kind(1);
const MAP: u32 = 48;
const GROUP: i32 = 8;

fn world(body: bool, formation: bool) -> World {
    world_with(body.then(|| Fx::from_int(2)), formation)
}

fn world_with(body: Option<Fx>, formation: bool) -> World {
    // Open ground with one cell of rock in a corner: a class that can go everywhere gets no path graph.
    let mut layer = vec![0u8; (MAP * MAP) as usize];
    layer[(MAP - 1) as usize] = 1;
    let terrain = Terrain::from_layer(
        MAP,
        MAP,
        &layer,
        &[
            TerrainDef {
                id: TerrainId(0),
                flags: TerrainFlags::OPEN,
            },
            TerrainDef {
                id: TerrainId(1),
                flags: TerrainFlags::default(),
            },
        ],
    )
    .unwrap();
    let mut units = UnitTable::new(vec![UnitStats {
        kind: SOLDIER,
        hp: 100,
        movement_class: Some(0),
        speed_per_tick: Fx::from_ratio(1, 4),
        turn_per_tick: 255,
        size: Fx::from_ratio(4, 10),
        footprint: None,
        weapon_range: Fx::ZERO,
        turret_per_tick: 0,
    }])
    .unwrap();
    if let Some(body) = body {
        units = units.with_bodies(&[(SOLDIER, body)]).unwrap();
    }
    let costs = MovementTable::new(vec![ClassCosts {
        class: 0,
        costs: vec![
            (TerrainId(0), Cost::Speed(1000)),
            (TerrainId(1), Cost::Impassable),
        ],
    }])
    .unwrap();
    let mut w = World::with_terrain(WorldConfig::new(3).with_map_size(MAP, MAP), terrain)
        .unwrap()
        .with_units(units)
        .unwrap()
        .with_movement(costs)
        .unwrap();
    if !formation {
        w = w.with_formation(FormationConfig::OFF).unwrap();
    }
    w
}

/// Eight soldiers three cells apart, ordered as one group across the map and stepped once.
fn ordered(body: bool, formation: bool) -> (World, Vec<EntityId>) {
    let mut w = world(body, formation);
    for k in 0..GROUP {
        let pos = Vec2::new(
            Fx::from_int(4 + 3 * (k % 4)) + Fx::HALF,
            Fx::from_int(4 + 3 * (k / 4)) + Fx::HALF,
        );
        w.schedule(
            w.tick(),
            PlayerId(0),
            Command::SpawnUnit {
                kind: SOLDIER,
                pos,
                owner: PlayerId(0),
            },
        )
        .unwrap();
    }
    w.step();
    let ids: Vec<EntityId> = (0..GROUP as u32).map(|i| EntityId::new(i, 0)).collect();
    w.schedule(
        w.tick(),
        PlayerId(0),
        Command::Order {
            ids: ids.clone(),
            order: Order::Move(Vec2::new(Fx::from_int(40), Fx::from_int(40))),
            queued: false,
        },
    )
    .unwrap();
    w.step();
    (w, ids)
}

/// The least distance between two of `points`.
fn closest(points: &[Vec2]) -> Fx {
    let mut best = Fx::from_int(1000);
    for (k, a) in points.iter().enumerate() {
        for b in &points[k + 1..] {
            best = best.min((*a - *b).length());
        }
    }
    best
}

#[test]
fn the_arrival_slots_are_spaced_by_the_body() {
    let slots = |body| {
        let (w, ids) = ordered(body, false);
        ids.iter()
            .map(|id| w.arrival_slot_of(*id).expect("a member of the field"))
            .collect::<Vec<_>>()
    };
    let (thin, wide) = (closest(&slots(false)), closest(&slots(true)));
    assert!(thin < Fx::ONE, "size 4 tenths: {thin:?}");
    assert!(wide >= Fx::from_int(2), "body 2: {wide:?}");
}

#[test]
fn the_disc_of_the_group_is_the_area_of_its_bodies() {
    let disc = |body| {
        let (w, ids) = ordered(body, false);
        let i = ids[0].index() as usize;
        w.entities.crowd[i].disc
    };
    // Eight bodies of `spacing_for(2)` (2 + 1/16) fill a disc of radius above 3; of the soldier's size below 2 cells.
    let (thin, wide) = (disc(false), disc(true));
    assert!(thin < Fx::from_int(2), "{thin:?}");
    assert!(wide > Fx::from_int(3), "{wide:?}");
}

#[test]
fn the_formation_lattice_is_spaced_by_the_body() {
    let offsets = |body| {
        let (w, ids) = ordered(body, true);
        ids.iter()
            .map(|id| {
                w.formation_of(*id)
                    .expect("a member of the formation")
                    .offset
            })
            .collect::<Vec<_>>()
    };
    let (thin, wide) = (closest(&offsets(false)), closest(&offsets(true)));
    assert!(thin < Fx::ONE, "size 4 tenths: {thin:?}");
    assert!(wide >= Fx::from_int(2), "body 2: {wide:?}");
}

/// A save is refused on a world of other bodies (`rules_digest`), and a world without bodies keeps the digest of
/// before.
#[test]
fn the_rules_digest_holds_the_bodies() {
    let digest = |body| world_with(body, false).rules_digest();
    let none = digest(None);
    assert_eq!(
        none,
        digest(Some(Fx::from_ratio(4, 10))),
        "a body equal to the size is no body"
    );
    assert_ne!(none, digest(Some(Fx::from_int(2))));
    assert_ne!(digest(Some(Fx::from_int(2))), digest(Some(Fx::from_int(3))));
}
