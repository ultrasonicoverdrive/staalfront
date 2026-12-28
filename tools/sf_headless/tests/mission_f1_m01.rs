//! Campaign mission F1-M01, version 1 (WP12.8-1 and WP12.8-5, `docs/rules/mission_f1_m01.md`).
//!
//! Three parts. The map: the committed files are what `gen_campaign_maps` draws, its layout is pinned, and the
//! routes the mission needs exist on foot and for vehicles, props included. The mission file on the shipped data:
//! texts word for word, who stands where, and every trigger played (state-driven, no tick pinned, so a balance
//! edit cannot fail them), by a player who follows a [`Plan`]. The pinned games `f1_m01_win` and `f1_m01_idle` on
//! frozen definitions: their ticks, their checksums, and the same checksums through saves.

mod common;
#[path = "common/shipped.rs"]
mod shipped;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use common::saves::{
    CONSTRUCTING, DECIDED, ENGAGED, FOG, MATCH_BEGUN, PRODUCING, expected, run_through_saves_until,
};
use common::{TempDir, scenario_path};
use sf_data::map::Map;
use sf_data::mission::{Action, Condition, Event, Goal, MissionDef, Team, TeamOrder};
use sf_data::movement::MovementCosts;
use sf_data::props::{Blocks, PropDefs, PropsFile};
use sf_data::units::BuildingFunction;
use sf_headless::scenario::Scenario;
use sf_math::{Fx, Vec2};
use sf_sim::triggers::TriggerNote;
use sf_sim::{
    Cell, Command, EntityId, Kind, MatchResult, Order, PlayerId, Tick, Verdict, Visibility, World,
};
use shipped::{
    Builder, Game, assets, factories, game, owned, read_match, structures_with, tech_walk,
};

#[allow(dead_code)]
#[path = "../examples/gen_campaign_maps/main.rs"]
mod maps;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SIDE: i32 = 64;
const ORE: u8 = 4;

type At = (i32, i32);

fn mission_path() -> PathBuf {
    assets().join("missions/f1_m01.ron")
}

fn mission() -> MissionDef {
    read_match(&mission_path())
}

fn map() -> Map {
    Map::load(&assets().join("maps/f1_m01")).unwrap()
}

fn props() -> PropsFile {
    let text = std::fs::read_to_string(assets().join("maps/f1_m01/props.ron")).unwrap();
    PropsFile::from_ron(&text).unwrap()
}

fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

// --- The map ------------------------------------------------------------------------------------------------

#[test]
fn the_committed_map_and_props_are_what_the_generator_draws() {
    let run =
        "re-run: cargo run -p sf_headless --example gen_campaign_maps -- f1_m01 assets/maps/f1_m01";
    assert_eq!(maps::MAPS, ["f1_m01", "f1_m02"]);
    let (drawn, text) = maps::draw("f1_m01");
    assert!(map() == drawn, "the map files differ; {run}");
    let committed = std::fs::read_to_string(assets().join("maps/f1_m01/props.ron")).unwrap();
    assert!(committed == text, "props.ron differs; {run}");
}

#[test]
fn the_layout_is_pinned() {
    let map = map();
    assert_eq!(map.size_in_cells(), (64, 64));
    let ids = map.terrain().unwrap().ids().to_vec();
    let mut counts = [0; 6];
    for &id in &ids {
        counts[usize::from(id)] += 1;
    }
    // Grass, road, water, rock, ore, bridge.
    assert_eq!(counts, [3563, 205, 0, 303, 25, 0]);
    assert_eq!(fnv(ids), 0xd1b2_61bf_06de_5c9d);
    let heights = map.heights().iter().flat_map(|h| h.to_le_bytes());
    assert_eq!(fnv(heights), 0x568c_cca8_cb80_19d0);

    let props = props().props;
    let count = |def: &str| props.iter().filter(|p| p.def == def).count();
    assert_eq!(props.len(), 326);
    assert_eq!(count("house_large"), 2, "the two barns");
    assert_eq!(count("house_small"), 1, "the radio hut");
    assert_eq!(count("sandbag_wall"), 0, "MSG_04: no entrenchments");
    assert_eq!(count("tank_trap"), 4);
    let trees = count("sapling") + count("pine") + count("broadleaf");
    assert_eq!(trees, 127);
}

#[test]
fn the_ore_is_the_3000_credits_of_the_document() {
    let map = map();
    let ids = map.terrain().unwrap().ids();
    let def = mission();
    let ridge = def.zones.iter().find(|z| z.name == "ore_ridge").unwrap();
    let mut cells = 0;
    for (i, _) in ids.iter().enumerate().filter(|(_, id)| **id == ORE) {
        let (x, y) = (i as u32 % 64, i as u32 / 64);
        assert!(
            (ridge.min.0..=ridge.max.0).contains(&x) && (ridge.min.1..=ridge.max.1).contains(&y),
            "ore on ({x}, {y}) lies outside its zone"
        );
        cells += 1;
    }
    // 120 ore a cell at the start, one credit an ore.
    assert_eq!(cells * 120, 3000);
}

/// The ground with its props, for walking.
struct Ground {
    ids: Vec<u8>,
    /// Cells nothing enters, and cells no vehicle enters, for the props.
    all: BTreeSet<At>,
    vehicles: BTreeSet<At>,
}

impl Ground {
    fn load() -> Ground {
        let defs = PropDefs::embedded();
        let (mut all, mut vehicles) = (BTreeSet::new(), BTreeSet::new());
        for p in props().props {
            let def = defs.get(&p.def).unwrap();
            for y in 0..i32::from(def.footprint.1) {
                for x in 0..i32::from(def.footprint.0) {
                    let cell = (p.cell.0 as i32 + x, p.cell.1 as i32 + y);
                    match def.blocks {
                        Blocks::None => {}
                        Blocks::Vehicles => assert!(vehicles.insert(cell)),
                        Blocks::All => assert!(all.insert(cell)),
                    }
                }
            }
        }
        let ids = map().terrain().unwrap().ids().to_vec();
        Ground { ids, all, vehicles }
    }

    /// What `class` can enter, with the cells of `shut` taken out. No crushing: a tracked vehicle that would
    /// have to drive through a hedge counts as stopped.
    fn open(&self, class: &str, shut: &[(At, At)]) -> BTreeSet<At> {
        let table = MovementCosts::embedded();
        let costs = table.class_by_name(class).unwrap();
        (0..SIDE)
            .flat_map(|y| (0..SIDE).map(move |x| (x, y)))
            .filter(|c| {
                let id = self.ids[(c.1 * SIDE + c.0) as usize];
                costs.cost_on(id).is_some_and(|cost| cost.is_passable())
                    && !self.all.contains(c)
                    && (class == "foot" || !self.vehicles.contains(c))
                    && !shut
                        .iter()
                        .any(|(a, b)| (a.0..=b.0).contains(&c.0) && (a.1..=b.1).contains(&c.1))
            })
            .collect()
    }
}

/// The cells round which the whole 3 x 3 block is open: where the middle of a wide vehicle can be.
fn wide(open: &BTreeSet<At>) -> BTreeSet<At> {
    open.iter()
        .copied()
        .filter(|&(x, y)| (-1..=1).all(|b| (-1..=1).all(|a| open.contains(&(x + a, y + b)))))
        .collect()
}

fn beside((x, y): At) -> [At; 4] {
    [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
}

/// Every cell of `open` that a walk in four directions from `from` reaches.
fn reached(open: &BTreeSet<At>, from: At) -> BTreeSet<At> {
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();
    if open.contains(&from) {
        seen.insert(from);
        queue.push_back(from);
    }
    while let Some(c) = queue.pop_front() {
        for n in beside(c) {
            if open.contains(&n) && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    seen
}

/// In front of the start, on the road.
const GATE: At = (16, 54);
const JUNCTION: At = (32, 32);
/// Where the patrol comes onto the map, and the north road one wide vehicle from the edge.
const EAST_ENTRY: At = (62, 32);
const NORTH_ROAD: At = (34, 2);

#[test]
fn the_routes_of_the_mission_are_open_on_foot_on_wheels_and_on_tracks() {
    let g = Ground::load();
    let ore: Vec<At> = (0..SIDE * SIDE)
        .filter(|&i| g.ids[i as usize] == ORE)
        .map(|i| (i % SIDE, i / SIDE))
        .collect();
    assert_eq!(ore.len(), 25);
    for class in ["foot", "wheeled", "tracked"] {
        let open = g.open(class, &[]);
        let to = reached(&open, GATE);
        for goal in [JUNCTION, EAST_ENTRY, NORTH_ROAD] {
            assert!(to.contains(&goal), "{class}: no way to {goal:?}");
        }
        for cell in &ore {
            assert!(to.contains(cell), "{class}: no way to the ore on {cell:?}");
        }
        // No cell of open ground is shut in by rock and props.
        let lost: Vec<&At> = open.difference(&to).collect();
        assert!(lost.is_empty(), "{class}: cut off: {lost:?}");
        // Also for a vehicle three cells wide.
        if class != "foot" {
            let to = reached(&wide(&open), GATE);
            for goal in [JUNCTION, EAST_ENTRY, NORTH_ROAD] {
                assert!(to.contains(&goal), "{class}, wide: no way to {goal:?}");
            }
        }
    }
}

/// The middle cell of a zone of the mission, as the simulation takes it (rounded to the north-west).
fn zone_middle(def: &MissionDef, name: &str) -> At {
    let z = def.zones.iter().find(|z| z.name == name).unwrap();
    (
        (z.min.0 + (z.max.0 - z.min.0) / 2) as i32,
        (z.min.1 + (z.max.1 - z.min.1) / 2) as i32,
    )
}

/// The simulation does not check that a way leads out of the cells a team comes on (`triggers.md`, *Where the
/// members come*). The largest group finds its cells within two of the middle of the zone; from every one of them
/// that can be entered a way leads to the junction and to the base, on foot and on tracks, crushing nothing.
#[test]
fn a_way_leads_out_of_every_cell_a_patrol_can_come_on() {
    let (g, def) = (Ground::load(), mission());
    let (mx, my) = zone_middle(&def, "east_entry");
    assert_eq!((mx, my), (61, 32));
    for class in ["foot", "tracked"] {
        let open = g.open(class, &[]);
        let to = reached(&open, GATE);
        assert!(to.contains(&zone_middle(&def, "junction")), "{class}");
        let cells: Vec<At> = (-2..=2)
            .flat_map(|y| (-2..=2).map(move |x| (mx + x, my + y)))
            .filter(|c| open.contains(c))
            .collect();
        for team in &def.teams {
            let size: u32 = team.members.iter().map(|m| m.1).sum();
            assert!(
                cells.len() as u32 >= size,
                "{class}: room for {}",
                team.name
            );
        }
        for cell in cells {
            assert!(to.contains(&cell), "{class}: no way out of {cell:?}");
        }
    }
}

/// The places a team goes round for ever: the attack-moves of its order list from the step its `Loop` goes back to.
fn round_of(def: &MissionDef, team: &Team) -> Vec<At> {
    let Some(TeamOrder::Loop { to }) = team.orders.last() else {
        panic!("{} ends in a loop", team.name);
    };
    team.orders[*to as usize..]
        .iter()
        .filter_map(|o| match o {
            TeamOrder::AttackMove { zone } => Some(zone_middle(def, zone)),
            _ => None,
        })
        .collect()
}

/// The patrol and the later groups go round seven places in the base, read here from their orders. Wherever a barracks can stand (within the eight cells round the
/// construction centre, on free ground), one of the seven is within rifle range of it, so a barracks in a corner does not
/// keep the mission from being lost.
#[test]
fn the_round_through_the_base_reaches_every_place_for_a_barracks() {
    let (g, def) = (Ground::load(), mission());
    let zones: Vec<At> = (1..=7)
        .map(|i| zone_middle(&def, &format!("sweep_{i}")))
        .collect();
    let rounds: Vec<Vec<At>> = def.teams.iter().map(|t| round_of(&def, t)).collect();
    assert_eq!(rounds, vec![zones; 5], "each team, every place");
    // No structure stands on a prop, a hedge that infantry walks through among them.
    let open = g.open("tracked", &[]);
    for at in rounds.iter().flatten() {
        assert!(open.contains(at), "{at:?} can be walked on");
    }
    // The centre: cells (6, 54) to (9, 57). The gap between it and a new structure is at most 8 cells.
    let centre = |x: i32, y: i32| (6..=9).contains(&x) && (54..=57).contains(&y);
    let mut places = 0;
    for y in 43..=61 {
        for x in 0..=18 {
            // 2 x 3 cells.
            let mut body = (0..3).flat_map(|b| (0..2).map(move |a| (x + a, y + b)));
            if !body.all(|c| open.contains(&c) && !centre(c.0, c.1)) {
                continue;
            }
            places += 1;
            // In half cells, from the middle of the cell to the edge of the structure; rifle range is 4 cells.
            for (round, team) in rounds.iter().zip(&def.teams) {
                let near = round.iter().any(|&(sx, sy)| {
                    let (px, py) = (2 * sx + 1, 2 * sy + 1);
                    let dx = (2 * x - px).max(px - 2 * (x + 2)).max(0);
                    let dy = (2 * y - py).max(py - 2 * (y + 3)).max(0);
                    dx * dx + dy * dy <= 64
                });
                assert!(near, "{}: a barracks on ({x}, {y})", team.name);
            }
        }
    }
    assert!(places > 150, "{places}");
}

#[test]
fn the_camp_has_two_gaps_for_vehicles_and_a_gate_for_infantry() {
    let g = Ground::load();
    let [south_west, east] = maps::GAPS;
    for class in ["wheeled", "tracked"] {
        // Each gap alone lets a wide vehicle in; with both shut nothing drives in without crushing.
        for shut in [south_west, east] {
            let to = reached(&wide(&g.open(class, &[shut])), GATE);
            assert!(to.contains(&JUNCTION), "{class}: {shut:?} shut");
        }
        let to = reached(&g.open(class, &maps::GAPS), GATE);
        assert!(!to.contains(&JUNCTION), "{class}: a third way in");
    }
    // The fence gate over the north road.
    let to = reached(&g.open("foot", &maps::GAPS), GATE);
    assert!(to.contains(&JUNCTION), "infantry passes the fence gate");
}

/// A hedge, a wall or a building stands within the four cells of rifle range of the south-west gap, outside the
/// camp and off the road: somewhere to form up that a vehicle cannot drive over by accident.
#[test]
fn there_is_something_to_form_up_behind_near_the_south_west_gap() {
    let near = props()
        .props
        .iter()
        .filter(|p| ["hedge", "stone_wall", "house_large"].contains(&p.def.as_str()))
        .filter(|p| {
            // From the mouth of the gap, (26, 38), only what lies south of it (the player's side).
            let (dx, dy) = (p.cell.0 as i32 - 26, p.cell.1 as i32 - 38);
            dy > 0 && dx * dx + dy * dy <= 16
        })
        .count();
    assert!(near >= 3, "{near} pieces");
}

#[test]
fn the_base_and_the_camp_are_level_and_the_yard_is_free() {
    let map = map();
    let highest = |(x0, y0): At, (x1, y1): At| {
        (y0 * 4..=(y1 + 1) * 4)
            .flat_map(|z| (x0 * 4..=(x1 + 1) * 4).map(move |x| (i64::from(x), i64::from(z))))
            .map(|(x, z)| map.raw_height(x, z))
            .max()
            .unwrap()
    };
    assert_eq!(highest((0, 46), (17, 63)), 0, "the start");
    assert_eq!(highest((25, 25), (38, 38)), 0, "the junction");
    // Gentle everywhere: at most 4 m high, and no more than 0.4 m up or down from one metre to the next.
    let metres = |raw: u16| f64::from(raw) / 65535.0 * f64::from(map.height_scale());
    let mut steepest = 0.0f64;
    for z in 0..256 {
        for x in 0..256 {
            let here = metres(map.raw_height(x, z));
            assert!(here <= 4.0, "{here} m at ({x}, {z})");
            for next in [map.raw_height(x + 1, z), map.raw_height(x, z + 1)] {
                steepest = steepest.max((metres(next) - here).abs());
            }
        }
    }
    assert!(steepest <= 0.4, "{steepest} m in a metre");
    for p in props().props {
        let (x, y) = p.cell;
        assert!(
            !((3..=15).contains(&x) && (46..=60).contains(&y)),
            "{} on ({x}, {y}) stands in the yard",
            p.def
        );
    }
}

// --- The mission file ---------------------------------------------------------------------------------------

/// The camp: riflemen and light tanks; and the same of the patrol and of the later groups.
const CAMP_RIFLES: usize = 14;
const CAMP_TANKS: usize = 2;
const CAMP: usize = CAMP_RIFLES + CAMP_TANKS;
const PATROL: (u32, u32) = (4, 1);
const RAID: (u32, u32) = (5, 1);

/// The rows of the document's teams and starting objects have the numbers above.
#[test]
fn the_document_has_the_camp_and_the_groups_of_the_mission() {
    let path = assets().join("../content/missions/F1-M01.md");
    let text = std::fs::read_to_string(path).unwrap();
    for row in [
        format!("| Enemy 1 | rifleman | {CAMP_RIFLES} | Z_JUNCTION |"),
        format!("| Enemy 1 | light_tank | {CAMP_TANKS} | Z_JUNCTION |"),
        format!("| T_CAMP_GUARD | Enemy 1 | rifleman × {CAMP_RIFLES}; light_tank × {CAMP_TANKS} |"),
        format!(
            "| T_EAST_PATROL | Enemy 1 | rifleman × {}; light_tank × {} | TR_05 |",
            PATROL.0, PATROL.1
        ),
        format!(
            "| T_RAID | Enemy 1 | rifleman × {}; light_tank × {} | TR_10 |",
            RAID.0, RAID.1
        ),
    ] {
        assert!(text.contains(&row), "{row}");
    }
}

#[test]
fn the_numbers_of_the_mission_are_those_of_the_document() {
    let def = mission();
    assert_eq!(def.map, "f1_m01");
    assert_eq!(def.light.as_deref(), Some("low_dusk"));
    assert_eq!(def.props.as_deref(), Some("props.ron"));
    let zones: Vec<_> = def
        .zones
        .iter()
        .map(|z| (z.name.as_str(), z.min, z.max))
        .collect();
    assert_eq!(
        zones,
        [
            ("start", (0, 48), (15, 63)),
            ("ore_ridge", (4, 33), (13, 40)),
            ("junction", (25, 25), (38, 38)),
            ("east_road", (40, 29), (63, 34)),
            ("farm_walls", (16, 36), (24, 44)),
            ("east_entry", (60, 31), (62, 33)),
            ("sweep_1", (18, 48), (18, 48)),
            ("sweep_2", (13, 54), (13, 54)),
            ("sweep_3", (10, 48), (10, 48)),
            ("sweep_4", (3, 48), (3, 48)),
            ("sweep_5", (3, 57), (3, 57)),
            ("sweep_6", (8, 61), (8, 61)),
            ("sweep_7", (15, 60), (15, 60)),
        ]
    );
    let [player, enemy] = &def.players[..] else {
        panic!("two players");
    };
    assert_eq!((player.credits, enemy.credits), (3000, 800));
    let roles = |p: &sf_data::mission::MissionPlayer| -> Vec<String> {
        p.objects.iter().map(|o| o.role.clone()).collect()
    };
    assert_eq!(player.objects[0].role, "construction_center");
    assert_eq!(player.objects[0].cell, (6, 54));
    assert_eq!(roles(player)[1..], ["rifleman"; 5]);
    let mut camp = vec!["rifleman"; CAMP_RIFLES];
    camp.extend(["light_tank"; CAMP_TANKS]);
    assert_eq!(roles(enemy), camp);
    // Everybody of the camp has the name his fall is counted by, and stands on ground without a prop.
    let open = Ground::load().open("tracked", &[]);
    for (i, o) in enemy.objects.iter().enumerate() {
        assert_eq!(o.name.as_deref(), Some(&*format!("camp_{}", i + 1)));
        assert!(open.contains(&(o.cell.0 as i32, o.cell.1 as i32)));
    }
    let teams: Vec<_> = def
        .teams
        .iter()
        .map(|t| (t.name.as_str(), t.owner, t.members.clone()))
        .collect();
    let group = |rifles, tanks| {
        vec![
            ("rifleman".to_string(), rifles),
            ("light_tank".to_string(), tanks),
        ]
    };
    assert_eq!(
        teams,
        [
            ("patrol", 1, group(PATROL.0, PATROL.1)),
            ("raid", 1, group(RAID.0, RAID.1)),
            // The teams of the other levels (WP12.8-9).
            ("patrol_easy", 1, vec![("rifleman".to_string(), 4)]),
            ("patrol_hard", 1, group(6, 1)),
            ("followup", 1, vec![("rifleman".to_string(), 4)]),
        ]
    );
    // The camp stands in the junction, the player's start in its own zone.
    for (p, (min, max)) in [(player, ((0, 48), (15, 63))), (enemy, ((25, 25), (38, 38)))] {
        for o in &p.objects {
            assert!(
                (min.0..=max.0).contains(&o.cell.0) && (min.1..=max.1).contains(&o.cell.1),
                "{} on {:?}",
                o.role,
                o.cell
            );
        }
    }
    assert_eq!(
        player.goals.defeat,
        [Goal::NoStandingRoles {
            roles: vec!["barracks".into(), "construction_center".into()]
        }]
    );
    assert!(player.goals.victory.is_empty());
    assert!(enemy.goals.defeat.is_empty());
    assert_eq!(enemy.goals.victory, [Goal::LastInMatch]);
}

/// Everybody of the camp is counted, and by one trigger only: the win cannot come with one of them alive.
#[test]
fn each_of_the_camp_is_counted_once() {
    let mut counted: Vec<String> = mission()
        .triggers
        .into_iter()
        .filter(|t| {
            let add = |a: &Action| matches!(a, Action::AddVariable { variable, amount: 1 } if variable == "camp_dead");
            t.actions.iter().any(add)
        })
        .map(|t| match &t.events[..] {
            [Event::Destroyed { object }] => object.clone(),
            other => panic!("{}: {other:?}", t.name),
        })
        .collect();
    counted.sort();
    let mut camp: Vec<String> = (1..=CAMP).map(|i| format!("camp_{i}")).collect();
    camp.sort();
    assert_eq!(counted, camp);
}

/// The rows of the message table of the document: id, speaker, text.
fn document_messages() -> Vec<(String, String, String)> {
    let path = assets().join("../content/missions/F1-M01.md");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("| MSG_"))
        .map(|l| {
            let mut cells = l.trim_matches('|').splitn(3, '|').map(str::trim);
            let mut next = || cells.next().unwrap().to_string();
            let (id, speaker, text) = (next(), next(), next());
            (id, speaker, text.trim_matches('"').to_string())
        })
        .collect()
}

#[test]
fn the_messages_are_the_documents_word_for_word() {
    let document = document_messages();
    assert_eq!(document.len(), 11);
    let wanted: Vec<String> = document
        .iter()
        .map(|(_, speaker, text)| format!("{speaker}: {text}"))
        .collect();
    let (objectives, said): (Vec<String>, Vec<String>) = sf_bridge::mission_messages(&mission())
        .into_iter()
        .partition(|m| m.starts_with("Objective: "));
    // In the order of the file, which is the order of the document but for MSG_03 (its trigger stands before).
    assert_eq!(said, wanted);
    // Objective A, objective B, then the reminders: A again, what is still to come, and the camp.
    let table = std::fs::read_to_string(assets().join("../content/missions/F1-M01.md")).unwrap();
    let objective = |id: &str| {
        let row = table.lines().find(|l| l.starts_with(&format!("| {id} | ")));
        let text = row.unwrap().split('|').nth(2).unwrap().trim();
        format!("Objective: {text}")
    };
    let (a, b) = (objective("A"), objective("B"));
    let hold = objective("B, reminder (TR_13)");
    let camp = objective("B, reminder (TR_14)");
    assert_eq!(objectives, [a.clone(), b.clone(), a.clone(), hold, camp]);
    assert!(objectives[2].starts_with(BASE_AGAIN) && objectives[3].starts_with(HOLD));
    assert!(objectives[4].starts_with(CAMP_AGAIN));
    // The list on the screen has the same two texts.
    let list = mission().objectives;
    let listed: Vec<String> = list
        .iter()
        .map(|o| format!("Objective: {}", o.text))
        .collect();
    assert_eq!(listed, [a, b]);
}

// --- Played on the shipped data -----------------------------------------------------------------------------

/// A mission being played, with every message it showed.
struct Play {
    g: Game,
    texts: Vec<String>,
    said: Vec<(u64, String)>,
}

impl Play {
    fn new(g: Game) -> Play {
        let texts = sf_bridge::mission_messages(&g.def);
        let mut play = Play {
            g,
            texts,
            said: Vec::new(),
        };
        // `game` gives the world after its first tick.
        play.listen();
        play
    }

    fn shipped() -> Play {
        Play::new(game(&mission_path(), true))
    }

    /// The shipped mission with `extra` triggers in front of its own.
    fn with_triggers(extra: &str) -> Play {
        let text = std::fs::read_to_string(mission_path()).unwrap();
        assert_eq!(text.matches("    triggers: [\n").count(), 1);
        let text = text.replace("    triggers: [\n", &format!("    triggers: [\n{extra}\n"));
        Play::from_text(&text)
    }

    fn from_text(text: &str) -> Play {
        let dir = TempDir::new("f1_m01");
        let path = dir.join("mission.ron");
        std::fs::write(&path, text).unwrap();
        Play::new(game(&path, true))
    }

    fn listen(&mut self) {
        for note in self.g.world.trigger_notes() {
            if let TriggerNote::Message { tick, text } = *note {
                self.said
                    .push((tick.0, self.texts[usize::from(text)].clone()));
            }
        }
    }

    fn step(&mut self, commands: &[Command]) {
        self.g.step(Some((P0, commands)));
        self.listen();
    }

    fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.step(&[]);
        }
    }

    /// How often a message that starts like this was shown.
    fn heard(&self, start: &str) -> usize {
        self.when(start).len()
    }

    /// The ticks a message that starts like this was shown in.
    fn when(&self, start: &str) -> Vec<u64> {
        self.said
            .iter()
            .filter(|(_, t)| t.starts_with(start))
            .map(|&(tick, _)| tick)
            .collect()
    }

    /// How often a trigger of the mission fired.
    fn fired(&self, name: &str) -> u32 {
        let at = self.g.def.triggers.iter().position(|t| t.name == name);
        self.g.world.trigger_fired(at.unwrap()).unwrap()
    }

    /// Lets the base be built, and nothing else, up to `tick`.
    fn build_base_until(&mut self, tick: u64) {
        let mut builder = self.base();
        let mut cmds = Vec::new();
        while self.g.world.tick().0 < tick {
            cmds.clear();
            builder.think(&self.g.world, &self.g.defs, &mut cmds);
            self.step(&cmds);
        }
    }

    fn variable(&self, name: &str) -> i32 {
        let at = self
            .g
            .def
            .variables
            .iter()
            .position(|v| v.name == name)
            .unwrap();
        self.g.world.trigger_variables()[at]
    }

    /// Whether the player knows the cell: seen or revealed (`docs/rules/triggers.md`: a reveal is "explored").
    fn knows(&self, (x, y): (u32, u32)) -> bool {
        self.g.world.visibility(P0, Cell::new(x, y)) != Visibility::Shroud
    }

    fn verdict(&self) -> Option<Verdict> {
        self.g.world.match_result().map(|r| r.verdict)
    }

    fn base(&self) -> Builder {
        let faction = self.g.faction(P0);
        let wanted = structures_with(&self.g.defs, faction, &[BuildingFunction::InfantryFactory]);
        Builder::new(P0, faction, tech_walk(&self.g.defs, faction, &wanted))
    }

    fn kind(&self, role: &str) -> Kind {
        Kind(self.g.defs.kind_of(role).unwrap())
    }
}

const BASE_UP: &str = "MIRA: Base is up.";
const POWER_FIRST: &str = "CAPTAIN ELIAN: Power first";
const CLEAR: &str = "MIRA: Junction clear.";
const OVERRUN: &str = "OPERATIONS: Garrison overrun.";

const PATROL_SEEN: &str = "MIRA: Captain, a second patrol";
const LET_THEM_COME: &str = "CAPTAIN ELIAN: Let them come to us.";
const MARCHES_ON: &str = "MIRA: The patrol is leaving the junction.";
const ANOTHER: &str = "MIRA: Another group on the eastern road.";
const ONE_MORE: &str = "MIRA: The junction is ours for now,";
/// The two reminders: objective A again, and what the player still waits for.
const BASE_AGAIN: &str = "Objective: Establish a base:";
const HOLD: &str = "Objective: Hold until both groups";
/// The third: both groups have fallen and the camp has not.
const CAMP_AGAIN: &str = "Objective: Secure the road junction. Both groups";
/// A reminder of the base every 3:30, one of the wait every 2:00.
const BASE_REMINDER: u64 = 4_200;
const HOLD_REMINDER: u64 = 2_400;

/// A bound far above what the base takes (about 500 ticks) and one above what the whole mission takes (25 minutes).
const BASE_BOUND: u64 = 3_000;
const BOUND: u64 = 30_000;
/// The patrol comes: 5:00.
const PATROL_COMES: u64 = 6_000;
/// The first later group: 10:00, and then one every five minutes.
const RAID_COMES: u64 = 12_000;
const RAID_AGAIN: u64 = 6_000;

/// Triggers that remove the camp a tick or two after the start (at most 16 actions fit in one).
fn camp_falls() -> String {
    camp_falls_at(20)
}

fn camp_falls_at(tick: u64) -> String {
    let names: Vec<String> = (1..=CAMP)
        .map(|i| format!("Destroy(object: \"camp_{i}\")"))
        .collect();
    names
        .chunks(16)
        .enumerate()
        .map(|(k, part)| {
            format!(
                "(name: \"test_camp_falls_{k}\", lifetime: Once, events: [Time(ticks: {tick})], actions: [{}]),\n",
                part.join(", ")
            )
        })
        .collect()
}

const BASE_FALLS: &str = r#"        (
            name: "test_base_falls",
            lifetime: Once,
            events: [Time(ticks: 20)],
            actions: [Destroy(object: "base_centre")],
        ),"#;

#[test]
fn the_start_shows_two_messages_the_objective_the_base_and_the_ore() {
    let mut p = Play::shipped();
    p.run(20);
    let said: Vec<&str> = p.said.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said[0].starts_with("MIRA: Scouts report"));
    assert!(said[1].starts_with("CAPTAIN ELIAN: Then we build"));
    assert!(said[2].starts_with("Objective: Establish a base"));
    // Fifteen cells from the nearest soldier: the reveal, not sight.
    assert!(p.knows((8, 36)), "the ore is revealed");
    assert!(!p.knows((32, 32)), "the junction is not");
}

/// How a scripted player plays: by what stands and who lives, never by a tick.
#[derive(Clone, Copy, Debug)]
struct Plan {
    /// Builds a refinery after the barracks, and trains nobody before it is paid.
    refinery: bool,
    /// Riflemen it trains up to (the five of the start among them).
    most: usize,
    /// Idle riflemen together before the first attack on the camp, and before every later one. 0: never attacks.
    first: usize,
    again: usize,
    /// Attacks the camp only when the patrol is beaten.
    patrol_first: bool,
    /// Sends everybody who is idle at an enemy near the base.
    defend: bool,
}

/// An ordinary player: an economy, a good squad, the base held against the patrol, then the camp in as many attacks
/// as it takes.
const ORDINARY: Plan = Plan {
    refinery: true,
    most: 40,
    first: 20,
    again: 10,
    patrol_first: true,
    defend: true,
};

/// Everybody goes to the camp alone, the moment he can; no refinery, nobody at home.
const CARELESS: Plan = Plan {
    refinery: false,
    most: usize::MAX,
    first: 1,
    again: 1,
    patrol_first: false,
    defend: false,
};

/// What a played plan was like.
#[derive(Default)]
struct Course {
    commands: Vec<(u64, Command)>,
    attacks: usize,
    /// When the last of the camp, of the patrol and of the first later group fell.
    camp_down: Option<u64>,
    patrol_down: Option<u64>,
    raid_down: Option<u64>,
    /// Every minute: credits, riflemen, enemies, camp units that fell.
    minutes: String,
    /// Structures for which there was no place.
    stuck: usize,
}

fn cell_of(at: Vec2) -> (i64, i64) {
    (at.x.floor_int(), at.y.floor_int())
}

fn far2(a: (i64, i64), b: (i64, i64)) -> i64 {
    (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2)
}

/// Orders look round this often.
const LOOK: u64 = 100;

/// Plays the mission by `plan` until it is decided or `bound`.
fn play(p: &mut Play, plan: Plan, bound: u64) -> Course {
    let faction = p.g.faction(P0);
    let (rifleman, barracks, refinery) =
        (p.kind("rifleman"), p.kind("barracks"), p.kind("refinery"));
    let mut wanted = vec![barracks];
    if plan.refinery {
        wanted.push(refinery);
    }
    let mut builder = Builder::new(P0, faction, tech_walk(&p.g.defs, faction, &wanted));
    let mut training: BTreeMap<EntityId, bool> = BTreeMap::new();
    let mut course = Course::default();
    let mut cmds = Vec::new();
    while p.verdict().is_none() && p.g.world.tick().0 < bound {
        let now = p.g.world.tick().0;
        cmds.clear();
        builder.think(&p.g.world, &p.g.defs, &mut cmds);
        let paid = !plan.refinery || builder.ordered.iter().any(|o| o.1 == refinery);
        let rifles = owned(&p.g.world, P0, rifleman);
        let train = paid && rifles.len() < plan.most;
        for (id, _) in factories(&p.g.world, &p.g.defs, P0) {
            let on = training.entry(id).or_insert(false);
            if *on != train {
                *on = train;
                if train {
                    cmds.push(Command::QueueUnit {
                        factory: id,
                        kind: rifleman,
                    });
                }
                cmds.push(Command::SetRepeat {
                    factory: id,
                    on: train,
                });
            }
        }
        if now.is_multiple_of(LOOK) {
            let snapshot = p.g.world.snapshot();
            let idle: Vec<EntityId> = rifles
                .into_iter()
                .filter(|&id| p.g.world.order_of(id) == Some(Order::Idle))
                .collect();
            let enemies: Vec<(i64, i64)> = snapshot
                .iter()
                .filter(|v| v.owner == P1)
                .map(|v| cell_of(v.pos))
                .collect();
            let home = (8, 56);
            let near = enemies
                .iter()
                .copied()
                .min_by_key(|&e| far2(e, home))
                .filter(|&e| plan.defend && far2(e, home) <= 16 * 16);
            let need = match course.attacks {
                0 => plan.first,
                _ => plan.again,
            };
            let ready = need > 0
                && idle.len() >= need
                && (!plan.patrol_first || p.variable("patrol_down") == 1);
            let from = idle.first().and_then(|&id| snapshot.get(id));
            let target = match (near, from) {
                (Some(e), Some(_)) => Some(e),
                (None, Some(v)) if ready && !enemies.is_empty() => {
                    course.attacks += 1;
                    let from = cell_of(v.pos);
                    enemies.into_iter().min_by_key(|&e| far2(e, from))
                }
                _ => None,
            };
            if let Some((x, y)) = target {
                let half = Fx::from_ratio(1, 2);
                cmds.push(Command::Order {
                    ids: idle,
                    order: Order::AttackMove(Vec2::new(
                        Fx::from_i64(x) + half,
                        Fx::from_i64(y) + half,
                    )),
                    queued: false,
                });
            }
        }
        course
            .commands
            .extend(cmds.iter().map(|c| (now, c.clone())));
        p.step(&cmds);
        if course.camp_down.is_none() && p.variable("camp_dead") as usize >= CAMP {
            course.camp_down = Some(now);
        }
        if course.patrol_down.is_none() && p.variable("patrol_down") == 1 {
            course.patrol_down = Some(now);
        }
        if course.raid_down.is_none() && p.variable("raid_down") == 1 {
            course.raid_down = Some(now);
        }
        if now.is_multiple_of(1200) {
            let enemies =
                p.g.world
                    .snapshot()
                    .iter()
                    .filter(|v| v.owner == P1)
                    .count();
            let line = format!(
                " {}'{}c{}r{}e{}k",
                now / 1200,
                p.g.world.credits(P0),
                owned(&p.g.world, P0, rifleman).len(),
                enemies,
                p.variable("camp_dead")
            );
            course.minutes.push_str(&line);
        }
    }
    course.stuck = builder.stuck.len();
    course
}

/// What came in on top of the starting credits.
fn earned(p: &Play) -> u64 {
    (p.g.world.credits(P0) + p.g.world.credits_spent(P0)).saturating_sub(3_000)
}

fn report(name: &str, p: &Play, c: &Course) -> String {
    let tick = p.g.world.tick().0;
    format!(
        "{name}: {:?} at {tick} ({}:{:02}), lost {} killed {}, {} attacks, camp down {:?}, patrol down {:?}, raid down {:?}, earned {}\n   {}",
        p.verdict(),
        tick / 1200,
        tick % 1200 / 20,
        p.g.world.tally_of(P0).losses,
        p.g.world.tally_of(P1).losses,
        c.attacks,
        c.camp_down,
        c.patrol_down,
        c.raid_down,
        earned(p),
        c.minutes
    )
}

/// The ordinary player wins, by the triggers of the mission in the order of the document, with a refinery that was
/// placed and brought in ore on this map.
#[test]
fn an_ordinary_player_wins_after_the_camp_and_both_groups() {
    let mut p = Play::shipped();
    let c = play(&mut p, ORDINARY, BOUND);
    println!("{}\n{:?}", report("ordinary", &p, &c), p.said);
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
    for (text, times) in [
        (BASE_UP, 1),
        (PATROL_SEEN, 1),
        (LET_THEM_COME, 1),
        (CLEAR, 1),
        (POWER_FIRST, 0),
        (OVERRUN, 0),
    ] {
        assert_eq!(p.heard(text), times, "{text}");
    }
    assert_eq!(p.variable("camp_dead"), CAMP as i32);
    assert_eq!((p.variable("patrol_down"), p.variable("raid_down")), (1, 1));
    assert!(p.g.world.tick().0 > RAID_COMES);
    assert_eq!(p.variable("evidence_m01_schedule"), 1);
    assert_eq!(c.stuck, 0, "everything found its place");
    // Three loads of the harvester at least, 200 each.
    assert!(earned(&p) >= 600, "{}", earned(&p));
}

/// Point 5 of the document's test scenario, and the other order of the win: the camp falls at the start and the base
/// stands, but nobody wins before the patrol and the group of 10:00 came and fell; then the win is there at once. In
/// between the player hears that one more group is to come.
#[test]
fn the_camp_and_the_base_do_not_win_before_both_groups_have_fallen() {
    let mut p = Play::with_triggers(&camp_falls());
    p.run(400);
    assert_eq!(p.variable("camp_dead"), CAMP as i32);
    assert_eq!(p.verdict(), None, "no base yet");
    p.build_base_until(PATROL_COMES + 300);
    assert_eq!(p.variable("base_built"), 1);
    assert_eq!(patrol(&p).len(), (PATROL.0 + PATROL.1) as usize);
    assert_eq!((p.verdict(), p.heard(CLEAR)), (None, 0));
    assert_eq!(p.heard(ONE_MORE), 0);
    falls(&mut p, 0);
    p.run(RAID_COMES - p.g.world.tick().0);
    assert_eq!((p.variable("patrol_down"), p.verdict()), (1, None));
    assert_eq!((p.heard(ONE_MORE), p.heard(ANOTHER)), (1, 0));
    p.run(20);
    assert_eq!((p.verdict(), p.heard(ANOTHER)), (None, 1));
    falls(&mut p, 1);
    p.step(&[]);
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
    assert_eq!((p.heard(BASE_UP), p.heard(CLEAR)), (1, 1));
}

/// The other order: the group of 10:00 is called at 5:05 and falls while the patrol is still on the road. Camp, base
/// and that group are done, and it is no win before the patrol has fallen too.
#[test]
fn the_patrol_must_fall_too_when_the_later_group_fell_first() {
    let early = format!(
        "{}(name: \"test_raid\", lifetime: Once, events: [Time(ticks: {})], \
         actions: [ForceTrigger(trigger: \"raid_comes\")]),\n",
        camp_falls(),
        PATROL_COMES + 100
    );
    let mut p = Play::with_triggers(&early);
    p.build_base_until(PATROL_COMES + 110);
    falls(&mut p, 1);
    p.run(20);
    assert_eq!(patrol(&p).len(), (PATROL.0 + PATROL.1) as usize);
    assert_eq!(p.variable("camp_dead"), CAMP as i32);
    let done = ["base_built", "raid_down", "patrol_down"].map(|name| p.variable(name));
    assert_eq!(done, [1, 1, 0]);
    assert_eq!((p.verdict(), p.heard(CLEAR)), (None, 0));
    falls(&mut p, 0);
    p.step(&[]);
    assert_eq!((p.verdict(), p.heard(CLEAR)), (Some(Verdict::Won(P0)), 1));
}

/// A group is announced when it comes, not when it is due: called again while it lives, `raid_comes` fires and nothing
/// comes and nothing is said; called after it fell, the next one comes with its message.
#[test]
fn a_group_that_does_not_come_is_not_announced() {
    let calls: String = [1_000, 1_400, 1_800]
        .iter()
        .map(|tick| {
            format!(
                "(name: \"test_raid_{tick}\", lifetime: Once, events: [Time(ticks: {tick})], \
                 actions: [ForceTrigger(trigger: \"raid_comes\")]),\n"
            )
        })
        .collect();
    let mut p = Play::with_triggers(&calls);
    let step_to = |p: &mut Play, tick: u64| p.run(tick - p.g.world.tick().0);
    step_to(&mut p, 1_100);
    let first = group(&p, 1);
    assert_eq!(first.len(), (RAID.0 + RAID.1) as usize);
    assert_eq!((p.fired("raid_comes"), p.heard(ANOTHER)), (1, 1));
    step_to(&mut p, 1_500);
    assert_eq!(group(&p, 1), first, "the same group");
    assert_eq!((p.fired("raid_comes"), p.heard(ANOTHER)), (2, 1));
    falls(&mut p, 1);
    step_to(&mut p, 1_900);
    assert_eq!(group(&p, 1).len(), first.len());
    assert_eq!((p.fired("raid_comes"), p.heard(ANOTHER)), (3, 2));
}

/// The camp taken before 5:00: the player hears at once what he waits for, and again every two minutes until the
/// group of 10:00 has fallen. The win keeps its own last word.
#[test]
fn a_player_who_took_the_camp_early_hears_what_he_waits_for() {
    const TAKEN: u64 = 3_000;
    let mut p = Play::with_triggers(&camp_falls_at(TAKEN));
    p.build_base_until(PATROL_COMES + 300);
    assert_eq!((p.variable("base_built"), p.heard(BASE_AGAIN)), (1, 1));
    // The camp dies in the pass of `TAKEN`, is counted and spoken of in the next.
    let first = TAKEN + 1;
    assert_eq!(p.when(HOLD), [first, first + HOLD_REMINDER]);
    falls(&mut p, 0);
    p.run(RAID_COMES + 1_000 - p.g.world.tick().0);
    let all: Vec<u64> = (0..5).map(|k| first + k * HOLD_REMINDER).collect();
    assert_eq!((p.heard(ONE_MORE), p.when(HOLD)), (1, all));
    falls(&mut p, 1);
    p.step(&[]);
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
    assert!(p.said.last().unwrap().1.starts_with(CLEAR), "{:?}", p.said);
    assert_eq!(p.heard(HOLD), 5);
}

/// The camp falls last, after the patrol and before 10:00: MSG_11 and the reminder come together, and between
/// them and the group of 10:00 the player is never left for more than two minutes without a word.
#[test]
fn a_player_who_beat_camp_and_patrol_is_not_left_in_silence() {
    const TAKEN: u64 = 7_000;
    let mut p = Play::with_triggers(&camp_falls_at(TAKEN));
    p.build_base_until(PATROL_COMES + 300);
    falls(&mut p, 0);
    p.run(TAKEN - p.g.world.tick().0);
    assert_eq!(
        (p.heard(ONE_MORE), p.heard(HOLD)),
        (0, 0),
        "the camp stands"
    );
    p.run(RAID_COMES + 10 - p.g.world.tick().0);
    let first = TAKEN + 1;
    assert_eq!(p.when(ONE_MORE), [first]);
    let all: Vec<u64> = (0..3).map(|k| first + k * HOLD_REMINDER).collect();
    assert_eq!(p.when(HOLD), all);
    let after: Vec<u64> = p.said.iter().map(|s| s.0).filter(|&t| t >= first).collect();
    assert!(
        after.windows(2).all(|w| w[1] - w[0] <= HOLD_REMINDER),
        "{after:?}"
    );
    assert_eq!(p.when(ANOTHER).len(), 1);
}

/// The camp falls last of all: the mission is won in that tick, and no reminder of the wait comes after MSG_07 to
/// take its place on the result screen.
#[test]
fn the_last_word_of_a_win_by_the_camp_is_the_missions_own() {
    const TAKEN: u64 = RAID_COMES + 200;
    let mut p = Play::with_triggers(&camp_falls_at(TAKEN));
    p.build_base_until(PATROL_COMES + 300);
    falls(&mut p, 0);
    p.run(RAID_COMES + 10 - p.g.world.tick().0);
    falls(&mut p, 1);
    p.run(TAKEN + 10 - p.g.world.tick().0);
    assert_eq!((p.verdict(), p.heard(HOLD)), (Some(Verdict::Won(P0)), 0));
    assert!(p.said.last().unwrap().1.starts_with(CLEAR), "{:?}", p.said);
}

/// WP12.8-8: both groups have fallen, the base stands and the camp lives: every two minutes the player hears that
/// the camp is what is left, until it falls; the last word of the win is the mission's own.
#[test]
fn a_player_who_beat_both_groups_hears_that_the_camp_is_left() {
    const TAKEN: u64 = RAID_COMES + 3 * HOLD_REMINDER + 100;
    let mut p = Play::with_triggers(&camp_falls_at(TAKEN));
    p.build_base_until(PATROL_COMES + 300);
    falls(&mut p, 0);
    p.run(RAID_COMES + 10 - p.g.world.tick().0);
    assert_eq!(p.heard(CAMP_AGAIN), 0, "a group is still on its way");
    falls(&mut p, 1);
    p.run(TAKEN + 10 - p.g.world.tick().0);
    let said = p.when(CAMP_AGAIN);
    assert!((3..=4).contains(&said.len()), "{said:?}");
    let steady = said
        .windows(2)
        .skip(1)
        .all(|w| w[1] - w[0] == HOLD_REMINDER);
    assert!(steady, "{said:?}");
    assert_eq!((p.verdict(), p.heard(HOLD)), (Some(Verdict::Won(P0)), 0));
    assert!(p.said.last().unwrap().1.starts_with(CLEAR), "{:?}", p.said);
}

/// WP12.8-8: the camp falls in the very step in which the reminder of the camp is due: the win has the last word, never
/// the reminder. `junction_clear` is what keeps it away. The due ticks are measured first, in a game where the camp
/// lives.
#[test]
fn a_camp_that_falls_in_the_step_of_its_reminder_leaves_the_last_word_to_the_win() {
    // Both groups fall, the base stands, the camp falls at `taken` (never, for the measuring game).
    let play = |taken: u64, until: u64| {
        let mut p = Play::with_triggers(&camp_falls_at(taken));
        p.build_base_until(PATROL_COMES + 300);
        falls(&mut p, 0);
        p.run(RAID_COMES + 10 - p.g.world.tick().0);
        falls(&mut p, 1);
        p.run(until - p.g.world.tick().0);
        p
    };
    let due = play(900_000, RAID_COMES + 3 * HOLD_REMINDER).when(CAMP_AGAIN);
    assert_eq!(due.len(), 3, "{due:?}");
    let reminder = due[2];
    for taken in [reminder - 1, reminder, reminder + 1] {
        let p = play(taken, reminder + 10);
        assert_eq!(p.verdict(), Some(Verdict::Won(P0)), "{taken}");
        let last = p.said.last().unwrap();
        assert!(last.1.starts_with(CLEAR), "{taken}: {last:?}");
    }
}

/// WP12.8-8: the states of the two objectives through a won game: A from the opening, done when the base stands and B
/// with it, B done in the step of the win.
#[test]
fn the_objectives_follow_the_mission() {
    let mut p = Play::with_triggers(&camp_falls_at(RAID_COMES + 200));
    let state = |p: &Play| ["objective_a", "objective_b"].map(|v| p.variable(v));
    p.run(1);
    assert_eq!(state(&p), [1, 0]);
    let mut builder = p.base();
    while p.variable("base_built") == 0 {
        assert_eq!(state(&p), [1, 0]);
        let mut cmds = Vec::new();
        builder.think(&p.g.world, &p.g.defs, &mut cmds);
        p.step(&cmds);
    }
    assert_eq!(state(&p), [2, 1], "in the step of `base_ready`");
    p.run(PATROL_COMES + 300 - p.g.world.tick().0);
    falls(&mut p, 0);
    p.run(RAID_COMES + 10 - p.g.world.tick().0);
    falls(&mut p, 1);
    while p.verdict().is_none() {
        assert_eq!(state(&p), [2, 1]);
        p.step(&[]);
    }
    assert_eq!((state(&p), p.verdict()), ([2, 2], Some(Verdict::Won(P0))));
}

/// Camp and both groups beaten without a base: no win, and objective A comes back every three and a half minutes to
/// say why. The reminder of the wait stays away: it would not be true. With the base built the mission is won.
#[test]
fn a_player_without_a_base_hears_what_is_missing() {
    let mut p = Play::with_triggers(&camp_falls());
    p.run(PATROL_COMES + 10 - p.g.world.tick().0);
    falls(&mut p, 0);
    p.run(RAID_COMES + 10 - p.g.world.tick().0);
    falls(&mut p, 1);
    p.run(3 * BASE_REMINDER + 10 - p.g.world.tick().0);
    let done = ["base_built", "raid_down", "patrol_down"].map(|name| p.variable(name));
    assert_eq!((done, p.verdict()), ([0, 1, 1], None));
    let reminders = p.when(BASE_AGAIN);
    // The first of them is the opening.
    assert_eq!(reminders[1..], [1, 2, 3].map(|k| k * BASE_REMINDER));
    assert_eq!(p.heard(HOLD), 0);
    p.build_base_until(3 * BASE_REMINDER + BASE_BOUND);
    assert_eq!(
        (p.verdict(), p.heard(BASE_AGAIN)),
        (Some(Verdict::Won(P0)), 4)
    );
}

/// Takes the whole living group away.
fn falls(p: &mut Play, team: usize) {
    let all: Vec<Command> = group(p, team)
        .into_iter()
        .map(|id| Command::Despawn { id })
        .collect();
    let (rifles, tanks) = [PATROL, RAID][team];
    assert_eq!(all.len() as u32, rifles + tanks);
    p.step(&all);
}

/// The living members of a team of the mission file (0 the patrol, 1 the later groups).
fn group(p: &Play, team: usize) -> Vec<EntityId> {
    p.g.world.trigger_team(team).unwrap().members.to_vec()
}

fn patrol(p: &Play) -> Vec<EntityId> {
    group(p, 0)
}

/// Points 1 and 4 of the document's test scenario: at 5:00 four riflemen and a tank come at the east edge, both messages are
/// said once, the road is shown, and they are at the junction within a minute. They stand there for 90 seconds, say
/// so when they leave, and go for the base.
#[test]
fn the_patrol_comes_at_five_minutes_holds_the_junction_and_marches_on() {
    let mut p = Play::shipped();
    p.run(PATROL_COMES - p.g.world.tick().0);
    assert!(patrol(&p).is_empty());
    assert!(!p.knows((50, 31)), "the east road is hidden");
    p.step(&[]);
    let kinds = |p: &Play, role: &str| {
        let kind = p.kind(role);
        let is = |id: &EntityId| p.g.world.snapshot().get(*id).unwrap().kind == kind;
        patrol(p).iter().filter(|id| is(id)).count() as u32
    };
    assert_eq!((kinds(&p, "rifleman"), kinds(&p, "light_tank")), PATROL);
    for id in patrol(&p) {
        let at = cell_of(p.g.world.snapshot().get(id).unwrap().pos);
        assert!(
            (59..=63).contains(&at.0) && (30..=34).contains(&at.1),
            "{at:?}"
        );
    }
    p.run(20);
    assert!(p.knows((50, 31)), "the east road is revealed");
    // Everybody inside the zone of the junction within 60 seconds.
    let inside = |p: &Play| {
        patrol(p).iter().all(|&id| {
            let at = cell_of(p.g.world.snapshot().get(id).unwrap().pos);
            (25..=38).contains(&at.0) && (25..=38).contains(&at.1)
        })
    };
    while !inside(&p) && p.g.world.tick().0 < PATROL_COMES + 1_200 {
        p.step(&[]);
    }
    println!("the patrol is at the junction at {}", p.g.world.tick().0);
    assert!(inside(&p), "within 60 seconds");
    // 60 seconds later they are still there; the message comes when the 90 are over.
    p.run(1_200);
    assert!(inside(&p));
    assert_eq!(p.heard(MARCHES_ON), 0);
    p.run(1_300);
    assert_eq!(p.heard(MARCHES_ON), 1);
    assert!(!inside(&p), "on the way to the base");
    assert_eq!((p.heard(PATROL_SEEN), p.heard(LET_THEM_COME)), (1, 1));
}

/// A player who does nothing loses, on the shipped definitions, and to the patrol alone: before the group of 10:00
/// can have reached the base.
#[test]
fn doing_nothing_loses_to_the_patrol() {
    let mut p = Play::shipped();
    let mut hurt = None;
    let centre = owned(&p.g.world, P0, p.kind("construction_center"))[0];
    while p.verdict().is_none() && p.g.world.tick().0 < BOUND {
        p.step(&[]);
        if hurt.is_none() && p.g.world.hp_of(centre) != Some(1500) {
            hurt = Some(p.g.world.tick().0);
        }
    }
    let tick = p.g.world.tick().0;
    println!(
        "idle: {:?} at {tick}, the centre first hit at {hurt:?}, the patrol has {} left; {:?}",
        p.verdict(),
        patrol(&p).len(),
        p.said
    );
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
    assert!(tick < RAID_COMES + 600, "{tick}");
    assert_eq!(p.heard(OVERRUN), 1);
}

/// A player who built a base and beat the patrol, and has nothing left but his structures (no money, no soldiers, no
/// refinery), is not stuck: the later groups come from 10:00 on and end it. The first one is taken away to see the second.
#[test]
fn a_player_with_nothing_left_after_the_patrol_is_not_stuck() {
    let text = std::fs::read_to_string(mission_path()).unwrap();
    // Three structures and no credits; no five riflemen.
    let centre = "(role: \"construction_center\", cell: (6, 54), name: Some(\"base_centre\")),\n";
    assert_eq!(text.matches(centre).count(), 1);
    assert_eq!(text.matches("credits: 3000,").count(), 1);
    let base = "(role: \"power_plant\", cell: (13, 45)), (role: \"barracks\", cell: (3, 46)),\n";
    let text = text
        .replace(centre, &format!("{centre}{base}"))
        .replace("credits: 3000,", "credits: 0,");
    let mut p = Play::from_text(&text);
    let all: Vec<Command> = owned(&p.g.world, P0, p.kind("rifleman"))
        .into_iter()
        .map(|id| Command::Despawn { id })
        .collect();
    assert_eq!(all.len(), 5);
    p.step(&all);
    p.run(PATROL_COMES + 10 - p.g.world.tick().0);
    falls(&mut p, 0);
    p.run(RAID_COMES - p.g.world.tick().0);
    assert_eq!((p.variable("patrol_down"), p.verdict()), (1, None));
    assert!(group(&p, 1).is_empty());
    // The message comes in the tick after the group.
    p.step(&[]);
    let whole = (RAID.0 + RAID.1) as usize;
    assert_eq!((group(&p, 1).len(), p.heard(ANOTHER)), (whole, 0));
    p.step(&[]);
    assert_eq!(p.heard(ANOTHER), 1);
    falls(&mut p, 1);
    p.run(RAID_COMES + RAID_AGAIN - p.g.world.tick().0);
    assert!(group(&p, 1).is_empty());
    p.step(&[]);
    assert_eq!((group(&p, 1).len(), p.heard(ANOTHER)), (whole, 1));
    p.step(&[]);
    assert_eq!(p.heard(ANOTHER), 2);
    while p.verdict().is_none() && p.g.world.tick().0 < BOUND {
        p.step(&[]);
    }
    println!("stuck: {:?} at {}", p.verdict(), p.g.world.tick().0);
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
}

/// The rows of the page's table between the ordinary player and the idle one: who wins (the times are measured, not
/// pinned).
#[test]
fn a_careless_player_loses() {
    let mut p = Play::shipped();
    let c = play(&mut p, CARELESS, BOUND);
    println!("{}", report("careless", &p, &c));
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
}

#[test]
fn the_ordinary_plan_without_a_refinery_wins() {
    let mut p = Play::shipped();
    let plan = Plan {
        refinery: false,
        ..ORDINARY
    };
    let c = play(&mut p, plan, BOUND);
    println!("{}", report("no refinery", &p, &c));
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
}

/// Since the camp fights together (`alert_allies`) twenty rushed riflemen cost more than the economy gives back.
#[test]
fn twenty_early_with_a_refinery_now_lose() {
    let mut p = Play::shipped();
    let plan = Plan {
        patrol_first: false,
        ..ORDINARY
    };
    let c = play(&mut p, plan, BOUND);
    println!("{}", report("twenty early, refinery", &p, &c));
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
    assert!(c.raid_down.is_none() && p.g.world.tick().0 > RAID_COMES);
}

/// The whole starting money in riflemen and all of them at the camp at once: the camp falls early, the patrol too.
/// Such a player may win, but not before the group of 10:00 came and fell; without that group both of these had won
/// before 6:00.
#[test]
fn one_early_group_does_not_win_before_the_group_of_ten_minutes_has_fallen() {
    for size in [20, 27] {
        let mut p = Play::shipped();
        let plan = Plan {
            refinery: false,
            most: size,
            first: size,
            again: 1,
            patrol_first: false,
            defend: false,
        };
        let c = play(&mut p, plan, BOUND);
        println!("{}", report(&format!("early {size}"), &p, &c));
        assert!(c.camp_down.is_some_and(|t| t < PATROL_COMES), "{size}");
        assert!(c.patrol_down.is_some_and(|t| t < RAID_COMES), "{size}");
        // `play` stops at the verdict, so nobody had won before this tick.
        assert!(p.g.world.tick().0 > RAID_COMES, "{size}");
        assert_eq!(p.verdict(), Some(Verdict::Won(P0)), "{size}");
        assert_eq!((p.variable("raid_down"), p.fired("raid_comes")), (1, 1));
    }
}

#[test]
fn the_base_alone_shows_the_junction_and_does_not_win() {
    let mut p = Play::shipped();
    let mut builder = p.base();
    let mut cmds = Vec::new();
    let mut plant_alone = false;
    while p.variable("base_built") == 0 && p.g.world.tick().0 < BASE_BOUND {
        cmds.clear();
        builder.think(&p.g.world, &p.g.defs, &mut cmds);
        assert_eq!(p.heard(BASE_UP), 0);
        assert!(!p.knows((32, 32)));
        plant_alone |= p.variable("has_power") == 1 && p.variable("has_barracks") == 0;
        p.step(&cmds);
    }
    assert!(plant_alone, "a plant without a barracks is not a base");
    assert_eq!(p.variable("base_built"), 1);
    p.run(20);
    assert_eq!(p.heard(BASE_UP), 1);
    assert_eq!(
        p.heard("Objective: Secure the road junction and hold it"),
        1
    );
    assert!(p.knows((32, 32)), "the junction is revealed");
    // On to well after 3:00: MSG_03 stays away, and nobody wins with the camp alive.
    let left = 3_700 - p.g.world.tick().0;
    p.run(left);
    assert_eq!(p.heard(POWER_FIRST), 0);
    assert_eq!(p.verdict(), None);
}

#[test]
fn building_nothing_for_three_minutes_gets_one_reminder() {
    let mut p = Play::shipped();
    p.run(3_800);
    assert_eq!(p.when(POWER_FIRST), [3_600]);
    assert_eq!(p.verdict(), None);
}

/// Point 2 of the document's test scenario, the other half: a plant ordered at 2:35 stands before 3:00, no reminder.
#[test]
fn a_plant_just_before_three_minutes_keeps_the_reminder_away() {
    let mut p = Play::shipped();
    let mut builder = p.base();
    let left = 3_100 - p.g.world.tick().0;
    p.run(left);
    let mut cmds = Vec::new();
    while p.g.world.tick().0 < 3_700 {
        cmds.clear();
        builder.think(&p.g.world, &p.g.defs, &mut cmds);
        p.step(&cmds);
    }
    assert_eq!(p.variable("has_power"), 1);
    assert_eq!(p.heard(POWER_FIRST), 0);
}

#[test]
fn walking_into_the_junction_early_shows_it_without_a_word() {
    let mut p = Play::shipped();
    let rifles = owned(&p.g.world, P0, p.kind("rifleman"));
    // One soldier to the south-west corner of the zone, in the mouth of the gap.
    let half = Fx::from_ratio(1, 2);
    let to = Vec2::new(Fx::from_i64(25) + half, Fx::from_i64(37) + half);
    p.step(&[Command::Order {
        ids: rifles[..1].to_vec(),
        order: Order::Move(to),
        queued: false,
    }]);
    let mut seen = false;
    while !seen && p.g.world.tick().0 < BASE_BOUND {
        p.step(&[]);
        // The far corner of the zone: out of a rifleman's sight from the near one.
        seen = p.knows((38, 25));
    }
    assert!(seen, "the junction is revealed");
    assert_eq!(p.variable("base_built"), 0);
    assert_eq!(p.said.len(), 3, "{:?}", p.said);
}

/// Of the enemy's tanks those that stand in the south, by the player's base.
fn raiders(p: &Play, tanks: &[EntityId]) -> Vec<EntityId> {
    let south = |id: &EntityId| {
        let v = p.g.world.snapshot().get(*id).unwrap();
        v.pos.y.floor_int() > 45
    };
    tanks.iter().copied().filter(south).collect()
}

/// Ten more tanks of the enemy beside the construction centre shoot it down. (Not the action `Destroy`: that acts
/// after the triggers of its tick, and once the mission is decided no trigger speaks any more.)
#[test]
fn without_centre_and_barracks_the_mission_is_lost_with_its_message() {
    let text = std::fs::read_to_string(mission_path()).unwrap();
    let last = "(role: \"light_tank\", cell: (32, 33), name: Some(\"camp_15\")),\n";
    assert_eq!(text.matches(last).count(), 1);
    let raid: String = (4..14)
        .map(|x| format!("(role: \"light_tank\", cell: ({x}, 51)),\n"))
        .collect();
    let mut p = Play::from_text(&text.replace(last, &format!("{last}{raid}")));
    let centre = owned(&p.g.world, P0, p.kind("construction_center"))[0];
    let tanks = owned(&p.g.world, P1, p.kind("light_tank"));
    assert_eq!(tanks.len(), 10 + CAMP_TANKS);
    let raid = raiders(&p, &tanks);
    p.g.step(Some((
        P1,
        &[Command::Order {
            ids: raid,
            order: Order::Attack(centre),
            queued: false,
        }],
    )));
    while p.verdict().is_none() && p.g.world.tick().0 < BASE_BOUND {
        // The word comes in the tick the centre is gone; the verdict follows in the next one.
        assert!(p.heard(OVERRUN) == 0 || !p.g.world.is_alive(centre));
        p.step(&[]);
    }
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
    assert!(!p.g.world.is_alive(centre));
    assert_eq!(p.heard(OVERRUN), 1);
}

#[test]
fn a_standing_barracks_keeps_the_mission_going() {
    // The same fall of the centre, with a barracks among the starting objects.
    let text = std::fs::read_to_string(mission_path()).unwrap();
    let centre = "(role: \"construction_center\", cell: (6, 54), name: Some(\"base_centre\")),\n";
    assert_eq!(text.matches(centre).count(), 1);
    let text = text
        .replace(
            centre,
            &format!("{centre}(role: \"barracks\", cell: (13, 49)),\n"),
        )
        .replace(
            "    triggers: [\n",
            &format!("    triggers: [\n{BASE_FALLS}\n"),
        );
    let mut p = Play::from_text(&text);
    p.run(200);
    let centre = p.kind("construction_center");
    assert!(owned(&p.g.world, P0, centre).is_empty(), "the centre fell");
    assert_eq!(p.verdict(), None);
}

// --- The pinned game ----------------------------------------------------------------------------------------

/// The tick `f1_m01_win` is won in, and the player's losses on the way.
/// A soldier of the camp that is shot calls the men beside him (`alert_allies`, `docs/rules/targeting.md`):
/// they turn on the attacker although he is beyond their own reach. The far side of the camp stays.
#[test]
fn an_attack_on_one_camp_soldier_brings_his_neighbours() {
    let mut p = Play::shipped();
    assert_eq!(p.g.def.players[1].alert_allies, 5);
    assert_eq!(p.g.world.ally_alerts(), &[(P1, 5)]);
    let at = |p: &Play, owner: PlayerId, (x, y): At| {
        let middle = Vec2::new(cell_middle(x), cell_middle(y));
        p.g.world
            .snapshot()
            .iter()
            .find(|v| v.owner == owner && v.pos == middle)
            .map(|v| v.id)
            .unwrap_or_else(|| panic!("nobody on ({x}, {y})"))
    };
    // camp_7 is the man nearest the player, camp_1 and camp_8 stand beside him, camp_6 across the camp.
    let target = at(&p, P1, (27, 35));
    let beside = [at(&p, P1, (28, 34)), at(&p, P1, (29, 33))];
    let across = at(&p, P1, (36, 32));
    let attacker = at(&p, P0, (12, 56));
    p.step(&[Command::Order {
        ids: vec![attacker],
        order: Order::Attack(target),
        queued: false,
    }]);
    let full = p.g.world.hp_of(target).unwrap();
    while p.g.world.hp_of(target).is_some_and(|hp| hp == full) {
        p.step(&[]);
        assert!(p.g.world.tick().0 < 2000, "the attacker never fired");
    }
    for id in beside {
        let e = p.g.world.engagement_of(id);
        assert_eq!(
            e.map(|e| e.target),
            Some(attacker),
            "a neighbour stands still"
        );
    }
    assert_eq!(p.g.world.engagement_of(across), None);
}

fn cell_middle(c: i32) -> Fx {
    Fx::from_raw(Fx::from_int(c).raw() + Fx::from_int(1).raw() / 2)
}

const WON: u64 = 12_934;
const LOST: u32 = 18;
/// The tick `f1_m01_idle` is lost in.
const IDLE_LOST: u64 = 11_774;

fn pinned_scenario(name: &str) -> Scenario {
    Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap()
}

#[test]
fn the_pinned_games_play_the_shipped_mission() {
    // Only the definitions are frozen; when the mission or its props change, copy them and pin the games again.
    for (frozen, shipped) in [
        ("mission.ron", mission_path()),
        ("props.ron", assets().join("maps/f1_m01/props.ron")),
    ] {
        let frozen = std::fs::read_to_string(scenario_path(&format!("f1_m01_win_defs/{frozen}")));
        let shipped_text = std::fs::read_to_string(&shipped).unwrap();
        assert!(frozen.unwrap() == shipped_text, "{}", shipped.display());
    }
    // Both games are one world but for the commands.
    let world = |name: &str| {
        let s = pinned_scenario(name).build_fresh_world().unwrap();
        s.rules_digest()
    };
    assert_eq!(world("f1_m01_win"), world("f1_m01_idle"));
}

/// The pinned game `name` to its end: the world, the last checksum.
fn run_pinned(name: &str) -> (World, u64) {
    run_scenario(name, &pinned_scenario(name))
}

fn run_scenario(name: &str, s: &Scenario) -> (World, u64) {
    let mut w = s.build_world().unwrap();
    let mut arrivals = s.arrivals();
    let mut last = w.checksum();
    for _ in 0..s.ticks {
        arrivals.schedule_due(&mut w).unwrap();
        last = w.step().checksum;
    }
    println!(
        "{name}: {:?}, checksum {last:#018x}, losses {} and {}",
        w.match_result(),
        w.tally_of(P0).losses,
        w.tally_of(P1).losses
    );
    (w, last)
}

#[test]
fn the_script_wins_in_the_pinned_tick() {
    let (w, last) = run_pinned("f1_m01_win");
    assert_eq!(w.tally_of(P0).losses, LOST, "the script's losses");
    assert_eq!(w.snapshot().iter().filter(|v| v.owner == P1).count(), 0);
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(WON),
            verdict: Verdict::Won(P0),
        })
    );
    assert_eq!(last, expected("f1_m01_win"));
}

#[test]
fn doing_nothing_loses_in_the_pinned_tick() {
    let (w, last) = run_pinned("f1_m01_idle");
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(IDLE_LOST),
            verdict: Verdict::Won(P1),
        })
    );
    assert_eq!(last, expected("f1_m01_idle"));
}

/// Saved and restored every 97 ticks to the pinned end: the patrol on its way, on guard at the junction, in the
/// base and beaten are among them.
#[test]
fn a_save_in_the_middle_ends_in_the_same_checksum() {
    for (name, claims) in [
        (
            "f1_m01_win",
            &[MATCH_BEGUN, CONSTRUCTING, PRODUCING, FOG, ENGAGED, DECIDED][..],
        ),
        ("f1_m01_idle", &[MATCH_BEGUN, FOG, ENGAGED, DECIDED][..]),
    ] {
        let last = run_through_saves_until(name, 97, u64::MAX, claims).unwrap();
        assert_eq!(last, expected(name), "{name}");
    }
}

/// A command as a line of a scenario file.
fn line(tick: u64, command: &Command) -> String {
    let id = |e: EntityId| format!("({}, {})", e.index(), e.generation());
    let text = match command {
        Command::BuildStructure { kind, cell } => {
            format!(
                "BuildStructure(kind: {}, cell: ({}, {}))",
                kind.0, cell.x, cell.y
            )
        }
        Command::QueueUnit { factory, kind } => {
            format!("QueueUnit(factory: {}, kind: {})", id(*factory), kind.0)
        }
        Command::SetRepeat { factory, on } => {
            format!("SetRepeat(factory: {}, on: {on})", id(*factory))
        }
        Command::Order {
            ids,
            order: Order::AttackMove(to),
            queued: false,
        } => {
            let ids: Vec<String> = ids.iter().map(|&e| format!("Id{}", id(e))).collect();
            let (x, y) = cell_of(*to);
            format!(
                "OrderAttackMove(ids: [{}], target: ({x}, {y}))",
                ids.join(", ")
            )
        }
        other => panic!("no line for {other:?}"),
    };
    format!("        (tick: {tick}, player: 0, command: {text}),")
}

/// Plays [`ORDINARY`] on the world of `f1_m01_win` and prints its commands for that file, with the end the file then
/// comes to and its checksum.
#[test]
#[ignore = "prints; run it when the mission changes and the games are pinned again"]
fn print_the_commands_of_the_pinned_game() {
    let mut world = Box::new(pinned_scenario("f1_m01_idle").build_world().unwrap());
    // The start commands run in tick 0; the player gives his first in tick 1.
    world.step();
    let mut p = Play::new(Game {
        world,
        def: mission(),
        defs: shipped::defs(),
        ais: Vec::new(),
    });
    let c = play(&mut p, ORDINARY, BOUND);
    println!("{}", report("pinned", &p, &c));
    let lines: Vec<String> = c.commands.iter().map(|(t, cmd)| line(*t, cmd)).collect();
    println!("{}", lines.join("\n"));
    let path = scenario_path("f1_m01_win.ron");
    let text = std::fs::read_to_string(&path).unwrap();
    let head = text.split("    commands: [").next().unwrap();
    let text = format!("{head}    commands: [\n{}\n    ],\n)\n", lines.join("\n"));
    run_scenario("with these", &Scenario::load_text(&path, &text).unwrap());
}

// --- Difficulty (WP12.8-9) -----------------------------------------------------------------------------------

fn at_level(level: sf_bridge::Difficulty) -> Play {
    Play::new(shipped::game_at(&mission_path(), true, level))
}

/// On Easy and Hard (Normal is the test above) the ordinary player still wins, and doing nothing still loses.
#[test]
fn every_level_can_be_won_and_is_lost_by_doing_nothing() {
    for level in [sf_bridge::Difficulty::Easy, sf_bridge::Difficulty::Hard] {
        let mut p = at_level(level);
        let c = play(&mut p, ORDINARY, BOUND);
        println!("{}", report(&format!("{level:?}"), &p, &c));
        assert_eq!(p.verdict(), Some(Verdict::Won(P0)), "{level:?}");
        let mut idle = at_level(level);
        while idle.verdict().is_none() && idle.g.world.tick().0 < BOUND {
            idle.step(&[]);
        }
        println!("{level:?} idle at {}", idle.g.world.tick().0);
        assert_eq!(idle.verdict(), Some(Verdict::Won(P1)), "{level:?}");
    }
}

/// The patrol of each level: when it comes and who is in it, and the credits.
#[test]
fn the_level_sets_the_patrol_and_the_credits() {
    use sf_bridge::Difficulty::{Easy, Hard, Normal};
    for (level, ticks, riflemen, tanks) in [(Easy, 7_800, 4, 0), (Hard, 4_800, 6, 1)] {
        let mut p = at_level(level);
        let count = |p: &Play, role: &str| owned(&p.g.world, P1, p.kind(role)).len();
        let (r0, t0) = (count(&p, "rifleman"), count(&p, "light_tank"));
        p.run(ticks - p.g.world.tick().0);
        assert_eq!(count(&p, "rifleman"), r0, "{level:?}");
        p.run(2);
        assert_eq!(
            (count(&p, "rifleman") - r0, count(&p, "light_tank") - t0),
            (riflemen, tanks),
            "{level:?}"
        );
    }
    let def = shipped::read_match(&mission_path());
    // The numbers and names a world, a save and a record get for each level.
    assert_eq!([Easy, Normal, Hard].map(|l| l.value()), [0, 1, 2]);
    assert_eq!(
        [Easy, Normal, Hard].map(|l| l.tag()),
        [Some("difficulty_easy"), None, Some("difficulty_hard")]
    );
    // Hard only: one group more at 8:00.
    let followup = def
        .triggers
        .iter()
        .find(|t| t.name == "followup_comes")
        .unwrap();
    assert_eq!(followup.events, [Event::Time { ticks: 9600 }]);
    assert_eq!(
        followup.conditions,
        [Condition::VariableIs {
            variable: "difficulty".to_string(),
            value: 2
        }]
    );
    assert_eq!(
        followup.actions,
        [Action::SpawnTeam {
            team: "followup".to_string(),
            zone: "east_entry".to_string()
        }]
    );
    let credits = |level| sf_bridge::with_difficulty(&def, level).players[0].credits;
    assert_eq!(
        (credits(Easy), credits(Normal), credits(Hard)),
        (3500, 3000, 3000)
    );
}
