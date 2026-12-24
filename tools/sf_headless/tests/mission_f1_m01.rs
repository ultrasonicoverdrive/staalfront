//! Campaign mission F1-M01, version 0 (WP12.8-1, `docs/rules/mission_f1_m01.md`).
//!
//! Three parts. The map: the committed files are what `gen_campaign_maps` draws, its layout is pinned, and the
//! routes the mission needs exist on foot and for vehicles, props included. The mission file on the shipped data:
//! texts word for word, who stands where, and every trigger played (state-driven, no tick pinned, so a balance
//! edit cannot fail them). The pinned game `f1_m01_win` on frozen definitions: its tick, its checksum, and the
//! same checksum through saves.

mod common;
#[path = "common/shipped.rs"]
mod shipped;

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;

use common::saves::{
    CONSTRUCTING, DECIDED, FOG, MATCH_BEGUN, PRODUCING, expected, run_through_saves_until,
};
use common::{TempDir, scenario_path};
use sf_data::map::Map;
use sf_data::mission::{Goal, MissionDef};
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
    assert_eq!(maps::MAPS, ["f1_m01"]);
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
/// Where the patrol of the next version enters, and the north road one wide vehicle from the edge.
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
    let mut camp = vec!["rifleman"; 6];
    camp.push("light_tank");
    assert_eq!(roles(enemy), camp);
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
    assert_eq!(document.len(), 8);
    let wanted: Vec<String> = document
        .iter()
        // The patrol of MSG_05 and MSG_06 is not in version 0.
        .filter(|(id, _, _)| id != "MSG_05" && id != "MSG_06")
        .map(|(_, speaker, text)| format!("{speaker}: {text}"))
        .collect();
    let (objectives, said): (Vec<String>, Vec<String>) = sf_bridge::mission_messages(&mission())
        .into_iter()
        .partition(|m| m.starts_with("Objective: "));
    // In the order of the file, which is the order of the document but for MSG_03 (its trigger stands before).
    assert_eq!(said, wanted);
    assert_eq!(
        objectives,
        [
            "Objective: Establish a base: build a power plant and a barracks.",
            "Objective: Secure the road junction.",
        ]
    );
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
        self.said
            .iter()
            .filter(|(_, t)| t.starts_with(start))
            .count()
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

/// A bound far above what the base takes (about 500 ticks) and what the whole mission takes.
const BASE_BOUND: u64 = 3_000;
const WIN_BOUND: u64 = 20_000;

/// Triggers that remove the seven of the camp a tick or two after the start.
const CAMP_FALLS: &str = r#"        (
            name: "test_camp_falls",
            lifetime: Once,
            events: [Time(ticks: 20)],
            actions: [
                Destroy(object: "camp_1"), Destroy(object: "camp_2"), Destroy(object: "camp_3"),
                Destroy(object: "camp_4"), Destroy(object: "camp_5"), Destroy(object: "camp_6"),
                Destroy(object: "camp_7"),
            ],
        ),"#;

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
    assert!(said[1].starts_with("CAPTAIN ELIAN: Then we move"));
    assert!(said[2].starts_with("Objective: Establish a base"));
    // Fifteen cells from the nearest soldier: the reveal, not sight.
    assert!(p.knows((8, 36)), "the ore is revealed");
    assert!(!p.knows((32, 32)), "the junction is not");
}

#[test]
fn a_player_who_builds_and_attacks_wins() {
    let mut p = Play::shipped();
    let mut builder = p.base();
    let rifleman = p.kind("rifleman");
    let mut set_up = BTreeSet::new();
    let mut cmds = Vec::new();
    let mut attacks = 0;
    while p.verdict().is_none() && p.g.world.tick().0 < WIN_BOUND {
        cmds.clear();
        builder.think(&p.g.world, &p.g.defs, &mut cmds);
        for (id, f) in factories(&p.g.world, &p.g.defs, P0) {
            if f == BuildingFunction::InfantryFactory && set_up.insert(id) {
                cmds.push(Command::QueueUnit {
                    factory: id,
                    kind: rifleman,
                });
                cmds.push(Command::SetRepeat {
                    factory: id,
                    on: true,
                });
            }
        }
        // Twenty at home go for the camp unit that stands first; the idle ones of an attack go on to the next.
        if p.g.world.tick().0.is_multiple_of(20) {
            let idle: Vec<EntityId> = owned(&p.g.world, P0, rifleman)
                .into_iter()
                .filter(|&id| p.g.world.order_of(id) == Some(Order::Idle))
                .collect();
            let target =
                p.g.world
                    .snapshot()
                    .iter()
                    .find(|v| v.owner == P1)
                    .map(|v| v.pos);
            if let Some(target) = target
                && idle.len() >= if attacks == 0 { 20 } else { 1 }
            {
                attacks += 1;
                cmds.push(Command::Order {
                    ids: idle,
                    order: Order::AttackMove(target),
                    queued: false,
                });
            }
        }
        p.step(&cmds);
    }
    println!(
        "f1_m01: {:?}, {attacks} attacks, said {:?}",
        p.g.world.match_result(),
        p.said
    );
    assert!(builder.stuck.is_empty(), "{:?}", builder.stuck);
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
    assert_eq!(p.heard(BASE_UP), 1);
    assert_eq!(p.heard(CLEAR), 1);
    assert_eq!(p.heard(POWER_FIRST), 0, "the plant stood before 3:00");
    assert_eq!(p.heard(OVERRUN), 0);
    assert_eq!(p.variable("camp_dead"), 7);
    assert_eq!(p.variable("evidence_m01_schedule"), 1);
}

#[test]
fn the_camp_alone_does_not_win_and_the_base_after_it_does() {
    let mut p = Play::with_triggers(CAMP_FALLS);
    p.run(400);
    assert_eq!(p.variable("camp_dead"), 7);
    assert_eq!(p.verdict(), None, "no base yet");
    assert_eq!(p.heard(CLEAR), 0);
    let mut builder = p.base();
    let mut cmds = Vec::new();
    while p.verdict().is_none() && p.g.world.tick().0 < BASE_BOUND {
        cmds.clear();
        builder.think(&p.g.world, &p.g.defs, &mut cmds);
        p.step(&cmds);
        if p.verdict().is_none() {
            assert_eq!(p.variable("base_built"), 0);
        }
    }
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
    assert_eq!((p.heard(BASE_UP), p.heard(CLEAR)), (1, 1));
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
    assert_eq!(p.heard("Objective: Secure the road junction."), 1);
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
    let reminders: Vec<u64> = p
        .said
        .iter()
        .filter(|(_, t)| t.starts_with(POWER_FIRST))
        .map(|&(tick, _)| tick)
        .collect();
    assert_eq!(reminders, [3_600]);
    assert_eq!(p.verdict(), None);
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

/// Ten more tanks of the enemy beside the construction centre shoot it down. (Not the action `Destroy`: that acts
/// after the triggers of its tick, and once the mission is decided no trigger speaks any more.)
#[test]
fn without_centre_and_barracks_the_mission_is_lost_with_its_message() {
    let text = std::fs::read_to_string(mission_path()).unwrap();
    let last = "(role: \"light_tank\", cell: (32, 33), name: Some(\"camp_7\")),\n";
    assert_eq!(text.matches(last).count(), 1);
    let raid: String = (4..14)
        .map(|x| format!("(role: \"light_tank\", cell: ({x}, 51)),\n"))
        .collect();
    let mut p = Play::from_text(&text.replace(last, &format!("{last}{raid}")));
    let centre = owned(&p.g.world, P0, p.kind("construction_center"))[0];
    let tanks = owned(&p.g.world, P1, p.kind("light_tank"));
    assert_eq!(tanks.len(), 11);
    p.g.step(Some((
        P1,
        &[Command::Order {
            ids: tanks[1..].to_vec(),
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

/// The tick `f1_m01_win` is won in. PHASE 2 fills this in.
const WON: u64 = 2929;
/// The player's units lost in the scripted win.
const LOST: usize = 4;

fn pinned_scenario() -> Scenario {
    Scenario::load(&scenario_path("f1_m01_win.ron")).unwrap()
}

#[test]
fn the_pinned_game_plays_the_shipped_mission() {
    // Only the definitions are frozen; when the mission or its props change, copy them and pin the game again.
    for (frozen, shipped) in [
        ("mission.ron", mission_path()),
        ("props.ron", assets().join("maps/f1_m01/props.ron")),
    ] {
        let frozen = std::fs::read_to_string(scenario_path(&format!("f1_m01_win_defs/{frozen}")));
        let shipped_text = std::fs::read_to_string(&shipped).unwrap();
        assert!(frozen.unwrap() == shipped_text, "{}", shipped.display());
    }
}

fn camp_left(w: &World) -> usize {
    w.snapshot().iter().filter(|v| v.owner == P1).count()
}

#[test]
fn the_script_wins_in_the_pinned_tick() {
    let s = pinned_scenario();
    let mut w = s.build_world().unwrap();
    let mut arrivals = s.arrivals();
    let mut last = w.checksum();
    let mut seen: std::collections::BTreeSet<EntityId> = std::collections::BTreeSet::new();
    let mut lost = 0;
    for _ in 0..s.ticks {
        arrivals.schedule_due(&mut w).unwrap();
        last = w.step().checksum;
        // A player's entity that was in the snapshot and is not any more is a loss.
        let now: std::collections::BTreeSet<EntityId> = w
            .snapshot()
            .iter()
            .filter(|v| v.owner == P0)
            .map(|v| v.id)
            .collect();
        lost += seen.difference(&now).count();
        seen = now;
    }
    println!(
        "f1_m01_win: {:?}, checksum {last:#018x}, losses of the player {lost}",
        w.match_result()
    );
    assert_eq!(lost, LOST, "the script's losses");
    assert_eq!(camp_left(&w), 0);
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
fn a_save_in_the_middle_ends_in_the_same_checksum() {
    let last = run_through_saves_until(
        "f1_m01_win",
        97,
        u64::MAX,
        &[MATCH_BEGUN, CONSTRUCTING, PRODUCING, FOG, DECIDED],
    )
    .unwrap();
    assert_eq!(last, expected("f1_m01_win"));
}

/// Twelve minutes of doing nothing: no verdict, one reminder to build, and nothing else is said.
#[test]
fn doing_nothing_for_twelve_minutes_leaves_the_mission_open() {
    let mut p = Play::shipped();
    p.run(12 * 60 * 20);
    println!("idle 12 min: verdict {:?}, said {:?}", p.verdict(), p.said);
    assert_eq!(p.verdict(), None);
    assert_eq!(p.heard(OVERRUN), 0);
}
