//! Campaign mission F1-M02 (`docs/rules/mission_f1_m02.md`): the map (WP12.9-4) and the mission file (WP12.9-5),
//! played on the shipped data.
//!
//! The map. The committed files are what
//! `gen_campaign_maps` draws, the zones and points the mission file names are pinned, the ways the mission needs
//! exist on foot and for the light tank, and the drainage channel is out of the sight of every guard, worked out
//! with the simulation's own disc (`sf_sim::Mask`).
//!
//! The mission. The shipped file, or a copy with units moved, taken out or a trigger added, so that one rule can be
//! looked at alone.
//!
//! Whole games (WP12.9-6), with player orders only: the pinned win and loss (`assets/scenarios/f1_m02_*`) and what
//! fighting through costs.

mod common;
#[path = "common/shipped.rs"]
mod shipped;

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;

use common::saves::{DECIDED, ENGAGED, FOG, MATCH_BEGUN, expected, run_through_saves_until};
use common::{TempDir, scenario_path};
use sf_data::map::Map;
use sf_data::mission::{Event, MissionDef, TeamOrder};
use sf_data::movement::MovementCosts;
use sf_data::props::{Blocks, PropDefs, PropsFile};
use sf_data::units::UnitDefs;
use sf_headless::scenario::Scenario;
use sf_math::{Fx, Vec2};
use sf_sim::triggers::TriggerNote;
use sf_sim::{
    Cell, Command, EntityId, MatchResult, Order, PlayerId, Tick, Verdict, Visibility, World,
};
use shipped::{Game, assets, game, read_match};

#[allow(dead_code)]
#[path = "../examples/gen_campaign_maps/main.rs"]
mod maps;

use maps::f1_m02::{self, Area, point};

type At = (i32, i32);

const SIDE: i32 = 64;
const BOTH_GATES: [Area; 2] = f1_m02::GATES;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps/f1_m02")
}

fn map() -> Map {
    Map::load(&dir()).unwrap()
}

fn props() -> PropsFile {
    let text = std::fs::read_to_string(dir().join("props.ron")).unwrap();
    PropsFile::from_ron(&text).unwrap()
}

fn area(((x0, y0), (x1, y1)): Area) -> impl Iterator<Item = At> {
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
}

fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// The ground with its props and the mission's three structures.
struct Ground {
    ids: Vec<u8>,
    all: BTreeSet<At>,
    vehicles: BTreeSet<At>,
}

impl Ground {
    fn load() -> Ground {
        let defs = PropDefs::embedded();
        let (mut all, mut vehicles) = (BTreeSet::new(), BTreeSet::new());
        let mut taken: BTreeSet<At> = f1_m02::structure_cells().collect();
        assert_eq!(taken.len(), 12, "three structures of 2 x 2");
        all.extend(taken.iter().copied());
        for p in props().props {
            let def = defs.get(&p.def).unwrap();
            for y in 0..i32::from(def.footprint.1) {
                for x in 0..i32::from(def.footprint.0) {
                    let cell = (p.cell.0 as i32 + x, p.cell.1 as i32 + y);
                    assert!((0..SIDE).contains(&cell.0) && (0..48).contains(&cell.1));
                    assert!(taken.insert(cell), "two things on {cell:?}");
                    match def.blocks {
                        Blocks::None => {}
                        Blocks::Vehicles => _ = vehicles.insert(cell),
                        Blocks::All => _ = all.insert(cell),
                    }
                }
            }
        }
        let ids = map().terrain().unwrap().ids().to_vec();
        Ground { ids, all, vehicles }
    }

    /// What `class` can enter, with `shut` taken out. No crushing: a fence stops the tank.
    fn open(&self, class: &str, shut: &[Area]) -> BTreeSet<At> {
        let table = MovementCosts::embedded();
        let costs = table.class_by_name(class).unwrap();
        area(((0, 0), (SIDE - 1, SIDE - 1)))
            .filter(|c| {
                let id = self.ids[(c.1 * SIDE + c.0) as usize];
                costs.cost_on(id).is_some_and(|cost| cost.is_passable())
                    && !self.all.contains(c)
                    && (class == "foot" || !self.vehicles.contains(c))
                    && !shut.iter().any(|&a| f1_m02::within(*c, a))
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

#[test]
fn the_committed_map_and_props_are_what_the_generator_draws() {
    let run =
        "re-run: cargo run -p sf_headless --example gen_campaign_maps -- f1_m02 assets/maps/f1_m02";
    let (drawn, text) = maps::draw("f1_m02");
    assert!(map() == drawn, "the map files differ; {run}");
    let committed = std::fs::read_to_string(dir().join("props.ron")).unwrap();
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
    // Grass, road, water, rock, ore, bridge. Rows 48..63 are rock.
    assert_eq!(counts, [2865, 203, 0, 1024, 0, 4]);
    assert!(ids[48 * 64..].iter().all(|&id| id == 3));
    assert_eq!(fnv(ids), 0x3cef_362a_677e_e5e8);
    let heights = map.heights().iter().flat_map(|h| h.to_le_bytes());
    assert_eq!(fnv(heights), 0x73a1_70a3_ed6d_d065);

    let props = props().props;
    let count = |def: &str| props.iter().filter(|p| p.def == def).count();
    let trees = count("sapling") + count("pine") + count("broadleaf");
    let got = [
        props.len(),
        trees,
        count("fence"),
        count("hedge"),
        count("stone_wall"),
        count("sandbag_wall"),
        count("house_small"),
        count("house_large"),
        count("rock_large"),
        count("rock_small"),
    ];
    assert_eq!(got, [351, 207, 41, 36, 44, 4, 3, 1, 5, 10]);
}

/// The names and cells the mission file takes over (`docs/rules/mission_f1_m02.md`).
#[test]
fn the_zones_points_and_stands_are_pinned() {
    let zones: [(&str, Area); 10] = [
        ("z_start", ((0, 20), (7, 29))),
        ("z_service_path", ((8, 22), (37, 29))),
        ("z_scrub_west", ((14, 27), (17, 29))),
        ("z_scrub_middle", ((23, 22), (26, 24))),
        ("z_scrub_east", ((33, 27), (36, 29))),
        ("z_channel", ((0, 46), (63, 47))),
        ("z_compound", ((38, 20), (51, 31))),
        ("z_service_yard", ((49, 7), (60, 16))),
        ("z_north_road", ((42, 0), (47, 19))),
        ("z_exit", ((43, 46), (46, 47))),
    ];
    assert_eq!(f1_m02::ZONES, zones);
    let points: [(&str, At); 9] = [
        ("p_player_start", (4, 25)),
        ("p_west_gate", (38, 26)),
        ("p_north_gate", (44, 20)),
        ("p_patrol_mast", (43, 26)),
        ("p_mast", (44, 25)),
        ("p_water_tower", (58, 8)),
        ("p_workshop", (54, 12)),
        ("p_north_entry", (44, 2)),
        ("p_exit", (44, 46)),
    ];
    assert_eq!(f1_m02::POINTS, points);
    assert_eq!(
        f1_m02::STRUCTURES,
        [
            ("obj_mast", (44, 25)),
            ("obj_hidden_set", (58, 8)),
            ("fuel_depot", (58, 11))
        ]
    );
    let sizes: Vec<(&str, usize)> = f1_m02::STANDS.iter().map(|s| (s.0, s.1.len())).collect();
    assert_eq!(
        sizes,
        [
            ("player", 8),
            ("t_gate_west", 2),
            ("t_gate_north", 2),
            ("t_compound_patrol", 3),
            ("t_yard_guard", 2),
            ("obj_technicians", 3)
        ]
    );
}

#[test]
fn every_point_and_stand_is_reached_on_foot_from_the_start() {
    let g = Ground::load();
    let open = g.open("foot", &[]);
    let to = reached(&open, point("p_player_start"));
    let lost: Vec<&At> = open.difference(&to).collect();
    assert!(lost.is_empty(), "cut off: {lost:?}");
    let structures: BTreeSet<At> = f1_m02::structure_cells().collect();
    for (name, at) in f1_m02::POINTS {
        if structures.contains(&at) {
            // An engineer stands beside it.
            let (x, y) = at;
            assert!(
                to.contains(&(x - 1, y)) && to.contains(&(x, y + 2)),
                "{name}: no place beside it"
            );
        } else {
            assert!(to.contains(&at), "{name} {at:?}");
        }
    }
    for (name, cells) in f1_m02::STANDS {
        for at in cells {
            assert!(to.contains(at), "{name} {at:?}");
        }
    }
    // The fuel depot can be reached and shot at.
    assert!(to.contains(&(57, 11)));
    // With the fence as a wall the compound is still entered, through either gate alone.
    let fence: Vec<Area> = props()
        .props
        .iter()
        .filter(|p| p.def == "fence")
        .map(|p| {
            let c = (p.cell.0 as i32, p.cell.1 as i32);
            (c, c)
        })
        .collect();
    for gate in f1_m02::GATES {
        let shut: Vec<Area> = fence.iter().copied().chain([gate]).collect();
        let to = reached(&g.open("foot", &shut), point("p_player_start"));
        assert!(to.contains(&point("p_patrol_mast")), "without {gate:?}");
    }
}

#[test]
fn the_north_road_lets_the_light_tank_into_the_compound_and_the_yard() {
    let g = Ground::load();
    let inside = (44, 23);
    let yard = point("p_workshop");
    let open = wide(&g.open("tracked", &[]));
    let to = reached(&open, point("p_north_entry"));
    assert!(to.contains(&inside), "no way into the compound");
    assert!(to.contains(&yard), "no way into the yard");
    // The north gate alone lets it in, and without crushing the fence only the gates do.
    let north = reached(
        &wide(&g.open("tracked", &[BOTH_GATES[0]])),
        point("p_north_entry"),
    );
    assert!(north.contains(&inside), "not through the north gate");
    let shut = reached(
        &wide(&g.open("tracked", &BOTH_GATES)),
        point("p_north_entry"),
    );
    assert!(!shut.contains(&inside), "a way round the gates");
    // T_RESPONSE, six riflemen and a tank, comes on within two cells of its point.
    let (x, y) = point("p_north_entry");
    let free = area(((x - 2, y - 2), (x + 2, y + 2)))
        .filter(|c| g.open("tracked", &[]).contains(c))
        .count();
    assert!(free >= 7, "{free}");
}

/// Every cell some guard of the garrison can ever see: the gate guards anywhere within 3 cells of their gate with
/// a sight of 7 (wider than the 5 they keep, also after the alarm), the patrol anywhere in the compound, the yard guards within 4 cells of
/// the workshop, and the two transmitters (which see nothing). A square stands for a guard radius, which is more than the guard walks.
fn watched() -> BTreeSet<At> {
    let defs = UnitDefs::embedded();
    // The same numbers the world gets (`sf_bridge::vision_rules`).
    let roles = defs.sim_units();
    let sight = |id: &str| {
        let kind = defs.kind_of(id).unwrap();
        let role = roles.iter().find(|r| r.kind == kind).unwrap();
        sf_bridge::sight_milli(role.sight)
    };
    assert_eq!(sight("rifleman"), 5000);
    assert_eq!(sight("guarded_transmitter"), 0);
    let round = |(x, y): At, r: i32| ((x - r, y - r), (x + r, y + r));
    let mut seers: Vec<(Area, u32)> = vec![
        (round(point("p_west_gate"), 3), 7000),
        (round(point("p_north_gate"), 3), 7000),
        (f1_m02::zone("z_compound"), sight("rifleman")),
        (round(point("p_workshop"), 4), sight("rifleman")),
    ];
    for name in ["p_mast", "p_water_tower"] {
        let (x, y) = point(name);
        seers.push((((x, y), (x + 1, y + 1)), sight("guarded_transmitter")));
    }
    let mut seen = BTreeSet::new();
    for (stand, milli) in seers {
        let mask = sf_sim::Mask::new(milli);
        let r = mask.radius() as i32;
        for (x, y) in area(stand) {
            for (dx, dy) in area(((-r, -r), (r, r))) {
                if mask.contains(dx, dy) {
                    seen.insert((x + dx, y + dy));
                }
            }
        }
    }
    seen
}

#[test]
fn the_channel_is_out_of_every_sight_and_leads_to_the_exit() {
    let g = Ground::load();
    let seen = watched();
    let channel = f1_m02::zone("z_channel");
    for cell in area(channel) {
        assert!(!seen.contains(&cell), "{cell:?} is watched");
    }
    // Along the channel alone, from the west edge to the exit and on to the east edge.
    let in_channel: BTreeSet<At> = g
        .open("foot", &[])
        .into_iter()
        .filter(|&c| f1_m02::within(c, channel))
        .collect();
    assert_eq!(in_channel.len(), 128, "nothing stands in the channel");
    let along = reached(&in_channel, (0, 46));
    assert!(along.contains(&point("p_exit")) && along.contains(&(63, 47)));
    // And from the start into it without ever being in a guard's sight.
    let unwatched: BTreeSet<At> = g.open("foot", &[]).difference(&seen).copied().collect();
    let to = reached(&unwatched, point("p_player_start"));
    assert!(
        to.contains(&point("p_exit")),
        "no unwatched way to the exit"
    );
    // The exit lies in its zone, on the footbridge.
    let exit = point("p_exit");
    assert!(f1_m02::within(exit, f1_m02::zone("z_exit")));
    assert_eq!(g.ids[(exit.1 * SIDE + exit.0) as usize], 5);
}

fn cells_of(list: &[sf_data::props::Patch]) -> impl Iterator<Item = At> {
    list.iter().flat_map(|p| {
        let (x, y) = (p.cell.0 as i32, p.cell.1 as i32);
        area(((x, y), (x + p.size.0 as i32 - 1, y + p.size.1 as i32 - 1)))
    })
}

/// The patches a scout will hide in (package 7): bushes a man stands in, on the service path.
#[test]
fn the_scrub_patches_are_bushes_on_the_service_path() {
    let g = Ground::load();
    let foot = g.open("foot", &[]);
    let hedges: BTreeSet<At> = props()
        .props
        .iter()
        .filter(|p| p.def == "hedge")
        .map(|p| (p.cell.0 as i32, p.cell.1 as i32))
        .collect();
    let path = f1_m02::zone("z_service_path");
    let mut patches = BTreeSet::new();
    for (name, patch) in f1_m02::ZONES {
        if name.starts_with("z_scrub") {
            for c in area(patch) {
                assert!(foot.contains(&c) && f1_m02::within(c, path), "{name} {c:?}");
                patches.insert(c);
            }
        }
    }
    assert_eq!(patches, hedges);
    // The picture is told of the same cells (WP12.9-8): scrub in the patches, a ditch in the channel.
    let file = props();
    let told = |list: &[sf_data::props::Patch]| -> BTreeSet<At> { cells_of(list).collect() };
    assert_eq!(told(&file.scrub), patches);
    assert_eq!(
        told(&file.ditches),
        area(f1_m02::zone("z_channel")).collect()
    );
    // Acceptance test 2 of the design: in the eastern patch a scout is within sight 5 of the patrol at the gate.
    let (gx, gy) = point("p_west_gate");
    let mask = sf_sim::Mask::new(5000);
    assert!(area(f1_m02::zone("z_scrub_east")).any(|(x, y)| mask.contains(x - gx, y - gy)));
}

// --- The mission file ---------------------------------------------------------------------------------------

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const ELIAN_FORGED: &str = "CAPTAIN ELIAN: A forged message";
const SEEN: &str = "MIRA: They have seen something.";
const ALARM: &str = "OPERATIONS: Alarm raised.";
const MAST_DOWN: &str = "MIRA: Main mast is down.";
const TWIST: &str = "MIRA: The technician says";
const BOTH_SILENT: &str = "CAPTAIN ELIAN: Both sets silent.";
const TEAM_LOST: &str = "CAPTAIN ELIAN: Team lost.";
const CIVILIANS: &str = "MIRA: Civilians down.";
const FIND: &str = "Objective: Find the second transmitter.";

/// The player's eight, by the names the file gives them.
const TEAM: [&str; 8] = [
    "eng_1", "eng_2", "scout_1", "scout_2", "rifle_1", "rifle_2", "rifle_3", "rifle_4",
];
/// The garrison's riflemen that stand where they are (the patrol is a team).
const GUARDS: [&str; 6] = [
    "gate_w_1", "gate_w_2", "gate_n_1", "gate_n_2", "yard_1", "yard_2",
];

fn mission_path() -> PathBuf {
    assets().join("missions/f1_m02.ron")
}

fn mission() -> MissionDef {
    read_match(&mission_path())
}

/// The mission file, to change before it is played.
struct Edit(String);

impl Edit {
    fn shipped() -> Edit {
        Edit(
            std::fs::read_to_string(mission_path())
                .unwrap()
                .replace("\r\n", "\n"),
        )
    }

    fn replace(mut self, old: &str, new: &str) -> Edit {
        assert_eq!(self.0.matches(old).count(), 1, "{old}");
        self.0 = self.0.replace(old, new);
        self
    }

    /// The line of the object with this name.
    fn line(&self, name: &str) -> String {
        let tag = format!("name: Some(\"{name}\")");
        let line = self.0.lines().find(|l| l.contains(&tag)).unwrap();
        format!("{line}\n")
    }

    /// The object stands somewhere else at the start.
    fn put(self, name: &str, (x, y): At) -> Edit {
        let line = self.line(name);
        let (head, rest) = line.split_once("cell: (").unwrap();
        let (_, tail) = rest.split_once(')').unwrap();
        let moved = format!("{head}cell: ({x}, {y}){tail}");
        self.replace(&line, &moved)
    }

    fn without(self, names: &[&str]) -> Edit {
        names.iter().fold(self, |e, name| {
            let line = e.line(name);
            e.replace(&line, "")
        })
    }

    fn without_patrol(self) -> Edit {
        self.replace(
            "                SpawnTeam(team: \"patrol\", zone: \"patrol_start\"),\n",
            "",
        )
    }

    /// No rifleman of the garrison at all.
    fn without_guards(self) -> Edit {
        self.without(&GUARDS).without_patrol()
    }

    /// A trigger of the test, before the mission's own.
    fn at(self, tick: u64, actions: &str) -> Edit {
        let trigger = format!(
            "    triggers: [\n(name: \"test_{tick}\", lifetime: Once, events: [Time(ticks: {tick})], \
             actions: [{actions}]),\n"
        );
        self.replace("    triggers: [\n", &trigger)
    }

    fn play(self) -> Play {
        let dir = TempDir::new("f1_m02");
        let path = dir.join("mission.ron");
        std::fs::write(&path, &self.0).unwrap();
        Play::new(game(&path, true))
    }
}

fn destroy(names: &[&str]) -> String {
    let each = names.iter().map(|n| format!("Destroy(object: \"{n}\")"));
    each.collect::<Vec<_>>().join(", ")
}

/// A mission being played, with every message it showed.
struct Play {
    g: Game,
    texts: Vec<String>,
    said: Vec<(u64, String)>,
    /// Every command given, with the tick it was given in.
    given: Vec<(u64, Command)>,
}

impl Play {
    fn new(g: Game) -> Play {
        let texts = sf_bridge::mission_messages(&g.def);
        let mut play = Play {
            g,
            texts,
            said: Vec::new(),
            given: Vec::new(),
        };
        // `game` gives the world after its first tick.
        play.listen();
        play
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
        let now = self.tick();
        self.given.extend(commands.iter().map(|c| (now, c.clone())));
        self.g.step(Some((P0, commands)));
        self.listen();
    }

    fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.step(&[]);
        }
    }

    fn tick(&self) -> u64 {
        self.g.world.tick().0
    }

    fn run_to(&mut self, tick: u64) {
        self.run(
            tick.checked_sub(self.tick())
                .expect("a tick that is still to come"),
        );
    }

    /// Runs until `done` says so, at most `bound` ticks.
    fn until(&mut self, bound: u64, done: impl Fn(&Play) -> bool) {
        for _ in 0..bound {
            if done(self) {
                return;
            }
            self.step(&[]);
        }
        panic!(
            "not in {bound} ticks, at tick {}: {:?}",
            self.tick(),
            self.said
        );
    }

    fn heard(&self, start: &str) -> usize {
        self.said
            .iter()
            .filter(|(_, t)| t.starts_with(start))
            .count()
    }

    fn variable(&self, name: &str) -> i32 {
        let variables = &self.g.def.variables;
        let at = variables.iter().position(|v| v.name == name).unwrap();
        self.g.world.trigger_variables()[at]
    }

    /// The entity of a named object, alive or not: names are numbered player after player, object after object.
    fn object(&self, name: &str) -> EntityId {
        let mut names = self.g.def.players.iter().flat_map(|p| &p.objects);
        let at = names
            .by_ref()
            .filter_map(|o| o.name.as_deref())
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("no object {name}"));
        self.g.world.trigger_object(at).expect("bound")
    }

    fn hp(&self, name: &str) -> Option<u32> {
        self.g.world.snapshot().get(self.object(name)).map(|v| v.hp)
    }

    /// The cells of the units of `player` of `role`.
    fn cells(&self, player: PlayerId, role: &str) -> Vec<At> {
        let kind = self.g.defs.kind_of(role).unwrap();
        self.g
            .world
            .snapshot()
            .iter()
            .filter(|v| v.owner == player && v.kind.0 == kind)
            .map(|v| (v.pos.x.floor_int() as i32, v.pos.y.floor_int() as i32))
            .collect()
    }

    fn knows(&self, (x, y): (u32, u32)) -> bool {
        self.g.world.visibility(P0, Cell::new(x, y)) != Visibility::Shroud
    }

    fn verdict(&self) -> Option<Verdict> {
        self.g.world.match_result().map(|r: MatchResult| r.verdict)
    }

    fn order(&mut self, names: &[&str], order: Order) {
        let ids = names.iter().map(|n| self.object(n)).collect();
        self.step(&[Command::Order {
            ids,
            order,
            queued: false,
        }]);
    }

    /// Orders the named unit to a place given in tenths of a cell.
    fn walk(&mut self, name: &str, x: i64, y: i64) {
        let to = Vec2::new(Fx::from_ratio(x, 10), Fx::from_ratio(y, 10));
        self.order(&[name], Order::Move(to));
    }
}

#[test]
fn the_mission_loads_checks_and_is_what_the_design_asks_for() {
    let def = mission();
    let map = map();
    assert_eq!((def.map.as_str(), def.seed), ("f1_m02", 1202));
    def.check(&UnitDefs::embedded(), map.size_in_cells())
        .unwrap();
    assert_eq!(def.roster, ["harvester"]);
    let [player, enemy, civilians] = &def.players[..] else {
        panic!("three players");
    };
    let roles = |p: &sf_data::mission::MissionPlayer| -> Vec<String> {
        let mut roles: Vec<String> = p.objects.iter().map(|o| o.role.clone()).collect();
        roles.sort();
        roles
    };
    assert_eq!((player.credits, enemy.credits), (0, 0));
    let mut team = vec!["demolition_engineer"; 2];
    team.extend(["rifleman"; 4]);
    team.extend(["scout"; 2]);
    assert_eq!(roles(player), team);
    let mut garrison = vec!["guarded_transmitter"; 2];
    garrison.extend(["rifleman"; 6]);
    assert_eq!(roles(enemy), garrison);
    assert_eq!((civilians.id, civilians.neutral), (2, true));
    assert_eq!(roles(civilians), ["technician"; 3]);
    // Where the map says they stand.
    let stand: BTreeSet<At> = f1_m02::STANDS
        .iter()
        .flat_map(|(_, cells)| cells.iter().copied())
        .collect();
    for o in def.players.iter().flat_map(|p| &p.objects) {
        let at = (o.cell.0 as i32, o.cell.1 as i32);
        let structure = f1_m02::STRUCTURES.iter().any(|s| s.1 == at);
        assert!(structure || stand.contains(&at), "{} on {at:?}", o.role);
    }
    // The zones of the design are the map's, and every place a team is sent to is open to it.
    let ground = Ground::load();
    let open = ground.open("foot", &[]);
    for z in &def.zones {
        let area = (
            (z.min.0 as i32, z.min.1 as i32),
            (z.max.0 as i32, z.max.1 as i32),
        );
        if z.min == z.max {
            assert!(open.contains(&area.0), "{}", z.name);
        }
        let theirs = format!("z_{}", z.name);
        if f1_m02::ZONES.iter().any(|(name, _)| *name == theirs) {
            assert_eq!(area, f1_m02::zone(&theirs), "{}", z.name);
        }
    }
    let teams: Vec<_> = def
        .teams
        .iter()
        .map(|t| (t.name.as_str(), t.owner, t.members.clone()))
        .collect();
    let line = |role: &str, n| (role.to_string(), n);
    assert_eq!(
        teams,
        [
            ("patrol", 1, vec![line("rifleman", 3)]),
            (
                "response",
                1,
                vec![line("rifleman", 6), line("light_tank", 1)]
            ),
            // The teams of the other levels (WP12.8-9).
            ("patrol_easy", 1, vec![line("rifleman", 2)]),
            ("response_easy", 1, vec![line("rifleman", 4)]),
            ("patrol_hard", 1, vec![line("rifleman", 4)]),
            (
                "response_hard",
                1,
                vec![line("rifleman", 8), line("light_tank", 1)]
            ),
        ]
    );
    assert_eq!(
        def.teams[1].orders[0],
        TeamOrder::Guard { ticks: 1800 },
        "90 s"
    );
    // How long each level lets itself be seen, and how long its response musters (WP12.8-9).
    for (name, seen_for) in [
        ("sighting", 40),
        ("sighting_easy", 80),
        ("sighting_hard", 30),
    ] {
        let sighting = def.triggers.iter().find(|t| t.name == name).unwrap();
        assert_eq!(
            sighting.events,
            [Event::Detected {
                player: 0,
                by: 1,
                seen_for,
                pause: 400
            }],
            "{name}"
        );
    }
    for (name, ticks) in [("response_easy", 3600), ("response_hard", 1200)] {
        let team = def.teams.iter().find(|t| t.name == name).unwrap();
        assert_eq!(team.orders[0], TeamOrder::Guard { ticks }, "{name}");
    }
}

/// The messages of the document, speaker in front.
#[test]
fn the_messages_and_objectives_are_the_documents() {
    let path = assets().join("../content/missions/F1-M02.md");
    let table = std::fs::read_to_string(path).unwrap();
    let mut wanted: Vec<String> = table
        .lines()
        .filter(|l| l.starts_with("| MSG_"))
        .map(|l| {
            let mut cells = l.trim_matches('|').splitn(3, '|').map(str::trim);
            let (_, speaker) = (cells.next().unwrap(), cells.next().unwrap());
            format!("{speaker}: {}", cells.next().unwrap().trim_matches('"'))
        })
        .collect();
    assert_eq!(wanted.len(), 10);
    let (objectives, mut said): (Vec<String>, Vec<String>) =
        sf_bridge::mission_messages(&mission())
            .into_iter()
            .partition(|m| m.starts_with("Objective: "));
    said.sort();
    said.dedup();
    wanted.sort();
    assert_eq!(said, wanted);
    let row = |id: &str| {
        let row = table.lines().find(|l| l.starts_with(&format!("| {id} | ")));
        row.unwrap().split('|').nth(2).unwrap().trim().to_string()
    };
    let listed: Vec<String> = mission().objectives.into_iter().map(|o| o.text).collect();
    assert_eq!(
        listed,
        [
            row("A"),
            row("B"),
            "Find the second transmitter.".to_string(),
            row("C"),
            row("D")
        ]
    );
    for text in &listed {
        assert!(objectives.contains(&format!("Objective: {text}")), "{text}");
    }
}

#[test]
fn nothing_is_decided_and_nobody_is_hurt_while_the_player_waits() {
    let mut p = Edit::shipped().play();
    // Two minutes, two rounds of the patrol.
    p.run(2400);
    assert_eq!(p.verdict(), None);
    assert_eq!(p.variable("alarm_level"), 0);
    let said: Vec<&str> = p.said.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(said.len(), 4, "{said:?}");
    assert!(
        said[0].starts_with(ELIAN_FORGED) && said[1].starts_with("MIRA: Take the service path")
    );
    assert_eq!(p.cells(P0, "rifleman").len(), 4);
    assert_eq!(
        p.cells(P1, "rifleman").len(),
        9,
        "six guards and the patrol"
    );
    assert!(p.cells(P1, "light_tank").is_empty());
    assert_eq!(p.cells(P2, "technician"), [(53, 12), (54, 12), (55, 12)]);
    assert_eq!((p.hp("mast"), p.hp("hidden_set")), (Some(400), Some(400)));
    // Seen from the start: the start itself, ten cells of path and channel; not the compound, the yard or the road.
    assert!(p.knows((17, 22)) && p.knows((9, 47)));
    assert!(!p.knows((44, 25)) && !p.knows((58, 8)) && !p.knows((44, 2)));
}

/// The round of T_COMPOUND_PATROL: about 55 seconds (1100 ticks) from the west gate to the west gate.
#[test]
fn the_patrol_goes_its_round_in_about_55_seconds() {
    let mut p = Edit::shipped().play();
    let kind = p.g.defs.kind_of("rifleman").unwrap();
    // The team comes with the first evaluation. Its man: a rifleman of the garrison that is not a named guard.
    p.run(5);
    let guards = GUARDS.map(|name| p.object(name));
    let man =
        p.g.world
            .snapshot()
            .iter()
            .find(|v| v.owner == P1 && v.kind.0 == kind && !guards.contains(&v.id))
            .map(|v| v.id)
            .expect("a man of the patrol");
    let mut at_gate = Vec::new();
    let mut north = 0;
    let mut there = false;
    while p.tick() < 5000 {
        p.step(&[]);
        let pos = p.g.world.snapshot().get(man).unwrap().pos;
        let (x, y) = (pos.x.floor_int(), pos.y.floor_int());
        let gate = x <= 39 && (25..=27).contains(&y);
        if gate && !there {
            at_gate.push(p.tick());
        }
        there = gate;
        north += u32::from(y <= 21);
    }
    assert!(north > 0, "it goes to the north gate");
    let rounds: Vec<u64> = at_gate.windows(2).map(|w| w[1] - w[0]).collect();
    println!("patrol: {at_gate:?} {rounds:?}");
    assert!(rounds.len() >= 3, "{at_gate:?}");
    for r in &rounds {
        assert!((1000..=1200).contains(r), "{rounds:?}");
    }
}

/// Acceptance tests 2 and 3 of the design, with one watcher on open ground far from everything else: under two
/// seconds in sight is nothing, two sightings in twenty seconds count once, the third raises the alarm, and the
/// response team comes once.
#[test]
fn a_sighting_counts_after_two_seconds_and_at_most_once_in_twenty() {
    let watcher = "(role: \"rifleman\", cell: (20, 43), name: Some(\"watcher\")),\n\
                   (role: \"rifleman\", cell: (39, 25), name: Some(\"gate_w_1\")),\n";
    let edit = Edit::shipped().without_patrol().without(&GUARDS[1..]);
    let line = edit.line("gate_w_1");
    let mut p = edit.replace(&line, watcher).put("scout_1", (26, 43)).play();
    let ground = Ground::load().open("foot", &[]);
    assert!((20..=28).all(|x| ground.contains(&(x, 43))), "open ground");
    // Sight 5: the watcher on (20.5, 43.5) sees the cell 25 and, through the body, a scout just east of it. The
    // rifle reaches 4 and so does not shoot him.
    p.run(100);
    assert_eq!(p.variable("alarm_level"), 0);
    // In and at once out again.
    p.walk("scout_1", 260, 435);
    p.run(8);
    p.walk("scout_1", 275, 435);
    p.run(60);
    assert_eq!(p.variable("alarm_level"), 0, "shorter than two seconds");
    // In, to stay.
    p.walk("scout_1", 255, 435);
    let ordered = p.tick();
    p.until(200, |p| p.variable("alarm_level") == 1);
    let first = p.tick();
    assert!(first >= ordered + 40, "{ordered} {first}");
    assert_eq!(p.heard(SEEN), 1);
    // Five seconds later a second time.
    p.walk("scout_1", 275, 435);
    p.run_to(first + 100);
    p.walk("scout_1", 255, 435);
    p.run(150);
    assert_eq!(p.variable("alarm_level"), 1);
    // Out, and in again after the twenty seconds.
    p.walk("scout_1", 275, 435);
    p.run_to(first + 420);
    assert!(p.cells(P1, "light_tank").is_empty());
    p.walk("scout_1", 255, 435);
    p.until(200, |p| p.variable("alarm_level") == 2);
    assert_eq!((p.heard(SEEN), p.heard(ALARM)), (1, 1));
    p.step(&[]);
    // The watcher, the gate man, and the six of the response team, on the north road.
    assert_eq!(p.cells(P1, "rifleman").len(), 8);
    let tank = p.cells(P1, "light_tank");
    assert_eq!(tank.len(), 1);
    assert!((42..=47).contains(&tank[0].0) && tank[0].1 <= 4, "{tank:?}");
    assert!(p.knows((44, 2)), "the north road is revealed");
    // Seen a third time: nothing more comes.
    let second = p.tick();
    p.walk("scout_1", 275, 435);
    p.run_to(second + 420);
    p.walk("scout_1", 255, 435);
    p.until(200, |p| p.variable("alarm_level") == 3);
    assert_eq!(p.cells(P1, "rifleman").len(), 8);
    assert_eq!(p.cells(P1, "light_tank").len(), 1);
    assert_eq!(p.heard(ALARM), 1);
}

/// The line of the shipped mission that names its cover (WP12.9-7).
const COVER: &str = "    cover: [\"scrub_west\", \"scrub_middle\", \"scrub_east\"],\n";

/// A cell of the east scrub patch, three cells from the two guards of the west gate and on the patrol's way there.
const IN_SCRUB: At = (36, 28);

/// WP12.9-7: the cover of the mission is the map's three scrub patches, for the scout alone; no other mission or
/// match of the game names any.
#[test]
fn only_this_mission_has_cover_and_it_is_the_three_scrub_patches() {
    let def = mission();
    assert_eq!(def.cover, ["scrub_west", "scrub_middle", "scrub_east"]);
    let defs = UnitDefs::embedded();
    let cover = sf_bridge::mission_cover(&def, &defs).unwrap().unwrap();
    assert_eq!(cover.kinds, [sf_sim::Kind(15)], "the scout");
    let zones: Vec<Area> = cover
        .zones
        .iter()
        .map(|z| {
            (
                (z.min.x as i32, z.min.y as i32),
                (z.max.x as i32, z.max.y as i32),
            )
        })
        .collect();
    let scrub = ["z_scrub_west", "z_scrub_middle", "z_scrub_east"].map(f1_m02::zone);
    assert_eq!(zones, scrub);
    let mut others = 0;
    for dir in ["missions", "matches"] {
        for file in std::fs::read_dir(assets().join(dir)).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|e| e == "ron") && path != mission_path() {
                let def = read_match(&path);
                assert_eq!(sf_bridge::mission_cover(&def, &defs), Ok(None), "{path:?}");
                others += 1;
            }
        }
    }
    assert!(others >= 3, "{others}");
}

/// Acceptance test 2, the first half: a scout parked in the scrub within sight 5 of the patrol and of the gate
/// guards, for more than a round of the patrol. Without the cover of the file he is seen and shot.
#[test]
fn a_scout_standing_in_scrub_by_the_west_gate_is_not_noticed() {
    let mut p = Edit::shipped().put("scout_1", IN_SCRUB).play();
    let scout = p.object("scout_1");
    let full = p.hp("scout_1").unwrap();
    let mut near = 0;
    for _ in 0..1300 {
        p.step(&[]);
        assert!(p.g.world.is_hidden(scout), "tick {}", p.tick());
        let by = |c: &At| {
            let (dx, dy) = (c.0 - IN_SCRUB.0, c.1 - IN_SCRUB.1);
            dx * dx + dy * dy <= 25
        };
        near += u32::from(p.cells(P1, "rifleman").iter().filter(|c| by(c)).count() > 2);
    }
    assert!(near > 100, "the patrol was close for {near} ticks");
    assert_eq!(p.variable("alarm_level"), 0);
    assert_eq!(p.hp("scout_1"), Some(full));
    assert_eq!(p.heard(SEEN), 0);

    let mut p = Edit::shipped()
        .replace(COVER, "")
        .put("scout_1", IN_SCRUB)
        .play();
    p.run(100);
    assert_eq!(p.variable("alarm_level"), 1);
    assert!(p.hp("scout_1") < Some(full));
}

/// Acceptance test 2, the second half: moved, he is noticed after two seconds in sight, with one MSG_04; standing
/// again he is gone. One guard, four cells off (in sight and in reach), so he lives through it.
#[test]
fn a_scout_that_moves_in_scrub_is_noticed_after_two_seconds() {
    let mut p = Edit::shipped()
        .without_patrol()
        .without(&GUARDS[1..])
        .put("gate_w_1", (40, 27))
        .put("scout_1", IN_SCRUB)
        .play();
    let scout = p.object("scout_1");
    let full = p.hp("scout_1").unwrap();
    p.run(200);
    assert_eq!(p.variable("alarm_level"), 0);
    assert_eq!(p.hp("scout_1"), Some(full));
    // To and fro inside the patch, a new order before he arrives.
    let ordered = p.tick();
    let mut south = true;
    while p.variable("alarm_level") == 0 {
        if (p.tick() - ordered).is_multiple_of(10) {
            p.walk("scout_1", 365, if south { 293 } else { 277 });
            south = !south;
        } else {
            p.step(&[]);
        }
        assert!(!p.g.world.is_hidden(scout));
        assert!(p.tick() <= ordered + 40, "not noticed: {:?}", p.said);
    }
    assert_eq!(p.tick(), ordered + 40, "the fortieth tick of the sighting");
    p.run(2);
    assert_eq!(p.heard(SEEN), 1);
    // He stands again: unseen, and the guard lets go of him.
    p.until(60, |p| p.g.world.is_hidden(scout));
    let hp = p.hp("scout_1").expect("alive");
    p.run(100);
    assert_eq!(p.hp("scout_1"), Some(hp));
    assert_eq!(p.variable("alarm_level"), 1);
}

/// Acceptance test 4: the mast destroyed unseen is one step of the alarm, not two. The transmitters see nothing
/// (sight 0): the engineer waits four cells from the mast and nobody knows. Ordered onto it he destroys it; idle beside
/// it he does so by himself.
#[test]
fn the_charge_on_the_mast_is_one_step_of_the_alarm_and_the_transmitters_see_nothing() {
    let mut p = Edit::shipped()
        .without_guards()
        .put("eng_1", (44, 30))
        .put("rifle_1", (43, 25))
        .put("scout_1", (58, 13))
        .play();
    p.run(200);
    assert_eq!(p.variable("alarm_level"), 0, "seen by a transmitter");
    assert_eq!(p.hp("mast"), Some(400), "four cells away is too far");
    // A rifle beside the mast does not take it for a target.
    assert_eq!(p.g.world.order_of(p.object("rifle_1")), Some(Order::Idle));
    let mast = p.object("mast");
    p.order(&["eng_1"], Order::Attack(mast));
    p.until(400, |p| p.hp("mast").is_none());
    p.run(100);
    assert_eq!(p.variable("alarm_level"), 1);
    assert_eq!((p.variable("mast_down"), p.variable("objective_a")), (1, 2));
    assert_eq!(
        (p.heard(MAST_DOWN), p.heard(SEEN), p.heard(ALARM)),
        (1, 1, 0)
    );
    assert!(p.cells(P1, "light_tank").is_empty());
    assert_eq!(p.verdict(), None);
    // Idle within reach of it (0.75 cells), he needs no order.
    let mut p = Edit::shipped()
        .without_guards()
        .put("eng_1", (44, 27))
        .play();
    p.run(40);
    assert_eq!(p.hp("mast"), None);
}

/// The alarm on the whole garrison, set by the test: the response team musters for 90 seconds, comes down the road,
/// sweeps back along the path, and is in the service yard about four minutes after the alarm. The player's team
/// waits in the channel.
#[test]
fn the_response_team_musters_sweeps_and_ends_in_the_yard() {
    let mut edit = Edit::shipped().at(100, "AddVariable(variable: \"alarm_level\", amount: 2)");
    for (i, name) in TEAM.iter().enumerate() {
        edit = edit.put(name, (10 + i as i32, 46));
    }
    let mut p = edit.play();
    p.run_to(102);
    assert_eq!(
        (p.heard(ALARM), p.heard(SEEN)),
        (1, 0),
        "from nothing to two"
    );
    let tank = |p: &Play| p.cells(P1, "light_tank")[0];
    // 90 seconds at the north entry.
    p.run_to(100 + 1795);
    assert!(tank(&p).1 <= 4, "{:?}", tank(&p));
    let compound = f1_m02::zone("z_compound");
    p.until(1200, |p| f1_m02::within(tank(p), compound));
    let in_compound = p.tick();
    // The sweep west: the tank comes back along the service path to the start.
    let path = f1_m02::zone("z_start");
    p.until(2400, |p| f1_m02::within(tank(p), path));
    let at_start = p.tick();
    let yard = f1_m02::zone("z_service_yard");
    p.until(3000, |p| f1_m02::within(tank(p), yard));
    let in_yard = p.tick();
    println!("response: compound {in_compound}, start {at_start}, yard {in_yard}");
    // The alarm is at tick 100: the fallback of the design is 240 s (4800 ticks) after it.
    assert!((4300..=5700).contains(&(in_yard - 100)), "{in_yard}");
    assert_eq!(p.verdict(), None, "the channel is not swept");
}

/// Acceptance test 5, and the second way to TR_07.
#[test]
fn the_lead_technician_gives_the_second_set_away() {
    // Without him the yard is dark.
    let quiet = || {
        Edit::shipped()
            .without(&["yard_1", "yard_2"])
            .without_patrol()
    };
    let mut dark = quiet().play();
    dark.run(20);
    assert!(!dark.knows((58, 8)));
    assert_eq!(dark.variable("objective_b"), 0);
    // A soldier three cells from him, before anything has happened to the mast.
    let mut p = quiet().put("rifle_1", (51, 14)).play();
    p.run(20);
    assert_eq!((p.heard(TWIST), p.variable("objective_b")), (1, 1));
    assert!(p.knows((58, 8)), "the second set is revealed");
    assert_eq!(p.variable("mast_down"), 0);
    // In the yard but not near him: nothing, until the mast is down.
    let mut p = quiet()
        .put("rifle_1", (50, 8))
        .at(100, &destroy(&["mast"]))
        .play();
    p.run_to(99);
    assert_eq!(p.heard(TWIST), 0);
    p.run(20);
    assert_eq!((p.heard(TWIST), p.variable("objective_b")), (1, 1));
}

/// Acceptance test 6: the lead technician dead, the yard is shown without his words, and one dead is no loss.
#[test]
fn a_dead_lead_technician_leaves_the_second_set_to_be_found() {
    let mut p = Edit::shipped()
        .at(20, &destroy(&["lead_tech"]))
        .at(40, &destroy(&["mast"]))
        .play();
    p.run(30);
    assert_eq!((p.heard(FIND), p.variable("civilians_killed")), (0, 1));
    p.run(30);
    assert_eq!((p.heard(FIND), p.heard(TWIST)), (1, 0));
    assert_eq!(
        (p.variable("objective_b"), p.variable("objective_b_find")),
        (0, 1)
    );
    assert!(p.knows((58, 8)));
    assert_eq!(p.verdict(), None);
}

/// Acceptance test 7: the second set first. Both must be gone, and then the found set counts for B.
#[test]
fn both_sets_must_fall_in_whatever_order() {
    let mut p = Edit::shipped()
        .put("rifle_1", (50, 8))
        .without(&["yard_1", "yard_2"])
        .at(20, &destroy(&["hidden_set"]))
        .at(60, &destroy(&["mast"]))
        .play();
    p.run(50);
    assert_eq!((p.variable("hidden_down"), p.heard(BOTH_SILENT)), (0, 0));
    p.run(30);
    assert_eq!((p.variable("hidden_down"), p.heard(BOTH_SILENT)), (1, 1));
    assert_eq!(
        (p.variable("objective_b"), p.variable("objective_d")),
        (2, 1)
    );
    assert_eq!(p.heard(TWIST), 0, "nobody speaks of a set that is gone");
    assert!(p.knows((44, 46)), "the exit is revealed");

    let mut p = Edit::shipped()
        .at(20, &destroy(&["lead_tech", "mast"]))
        .at(60, &destroy(&["hidden_set"]))
        .play();
    p.run(80);
    assert_eq!(
        (p.variable("objective_b"), p.variable("objective_b_find")),
        (0, 2)
    );
}

#[test]
fn the_loss_of_both_engineers_loses() {
    let mut p = Edit::shipped()
        .at(20, &destroy(&["eng_1"]))
        .at(60, &destroy(&["eng_2"]))
        .play();
    p.run(50);
    assert_eq!((p.variable("engineers_dead"), p.verdict()), (1, None));
    p.run(30);
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
    assert_eq!(p.heard(TEAM_LOST), 1);
}

#[test]
fn a_team_that_is_gone_has_lost_and_hears_it_once() {
    let mut p = Edit::shipped().at(20, &destroy(&TEAM)).play();
    p.run(40);
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
    assert_eq!(p.heard(TEAM_LOST), 1);
}

/// Two technicians dead by the player's own rifles, on the production path: they are left alone until ordered.
#[test]
fn technicians_are_left_alone_and_two_shot_dead_lose() {
    let edit = || {
        Edit::shipped()
            .put("rifle_1", (53, 14))
            .put("rifle_2", (55, 14))
    };
    // With the yard guards there and the riflemen beside the technicians: nobody picks them.
    let mut p = edit().without_patrol().play();
    p.run(600);
    for name in ["tech_1", "lead_tech", "tech_3"] {
        assert_eq!(p.hp(name), Some(25), "{name}");
    }
    let mut p = edit()
        .without(&["yard_1", "yard_2"])
        .without_patrol()
        .play();
    p.run(20);
    let first = p.object("tech_1");
    p.order(&["rifle_1", "rifle_2"], Order::Attack(first));
    p.until(400, |p| p.variable("civilians_killed") == 1);
    assert_eq!(p.verdict(), None, "one is not the end");
    p.run(20);
    let second = p.object("tech_3");
    p.order(&["rifle_1", "rifle_2"], Order::Attack(second));
    p.until(400, |p| p.verdict().is_some());
    assert_eq!(p.verdict(), Some(Verdict::Won(P1)));
    assert_eq!((p.heard(CIVILIANS), p.variable("objective_c")), (1, 3));
}

/// TR_10: both sets gone, a unit comes onto the footbridge while an engineer lives. One technician dead does not
/// stand in the way; a unit that was on the bridge before has to come onto a cell of it again. It stands on the
/// westmost cell, so that walking off west crosses no other.
#[test]
fn the_team_wins_on_the_footbridge_after_both_sets() {
    let mut p = Edit::shipped()
        .put("scout_1", (43, 46))
        .at(40, &destroy(&["lead_tech", "mast", "hidden_set", "eng_2"]))
        .play();
    p.run(200);
    assert_eq!(p.variable("hidden_down"), 1);
    assert_eq!(p.verdict(), None, "standing there since the start");
    p.walk("scout_1", 405, 465);
    p.run(120);
    assert!(!f1_m02::within(
        p.cells(P0, "scout")[1],
        f1_m02::zone("z_exit")
    ));
    assert_eq!(p.verdict(), None);
    p.walk("scout_1", 435, 465);
    p.until(200, |p| p.verdict().is_some());
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
    assert_eq!(p.variable("objective_d"), 2);
    assert_eq!(p.variable("evidence_m02_frequency"), 1);
    assert_eq!(p.variable("objective_c"), 1);
    // One engineer is enough.
    assert_eq!(p.variable("engineers_dead"), 1);
}

/// A unit parked on the footbridge does not stand in the way of the one that comes after it.
#[test]
fn a_unit_parked_on_the_footbridge_does_not_keep_the_team_from_winning() {
    let mut p = Edit::shipped()
        .put("scout_1", (44, 46))
        .put("rifle_1", (50, 46))
        .at(40, &destroy(&["mast", "hidden_set"]))
        .play();
    p.run(200);
    assert_eq!((p.variable("hidden_down"), p.verdict()), (1, None));
    p.walk("rifle_1", 455, 465);
    p.until(400, |p| p.verdict().is_some());
    assert_eq!(p.verdict(), Some(Verdict::Won(P0)));
}

/// TR_02: a soldier who comes onto the service path hears MSG_03, once.
#[test]
fn the_service_path_speaks_once() {
    const PATH: &str = "MIRA: A scout standing still in scrub";
    let mut p = Edit::shipped().without_patrol().play();
    p.run(100);
    assert_eq!(p.heard(PATH), 0, "nobody is on the path yet");
    p.walk("rifle_1", 105, 245);
    p.until(400, |p| p.heard(PATH) == 1);
    p.walk("rifle_1", 55, 245);
    p.run(200);
    p.walk("rifle_1", 105, 245);
    p.run(200);
    assert_eq!(p.heard(PATH), 1);
}

/// An engineer ordered onto a transmitter comes to rest beside it, the middle of the cell or nearly so, and from
/// there the charge reaches (range 0.75; at 0.5 he stood there for ever).
#[test]
fn the_charge_reaches_both_transmitters_from_every_side_they_are_walked_to() {
    for (name, froms) in [
        (
            "mast",
            [(44, 30), (45, 33), (40, 26), (50, 26), (44, 22), (43, 25)],
        ),
        (
            "hidden_set",
            [(54, 8), (52, 8), (56, 11), (58, 13), (59, 13), (54, 14)],
        ),
    ] {
        for from in froms {
            let mut p = Edit::shipped().without_guards().put("eng_1", from).play();
            let target = p.object(name);
            p.order(&["eng_1"], Order::Attack(target));
            p.run(600);
            assert_eq!(p.hp(name), None, "{name} from {from:?}");
        }
    }
}

// --- Whole games (WP12.9-6) ---------------------------------------------------------------------------------

/// The longest a game of the plans below is let run.
const BOUND: u64 = 12_000;
const SCOUTS: [&str; 2] = ["scout_1", "scout_2"];
const ENGINEERS: [&str; 2] = ["eng_1", "eng_2"];
const RIFLES: [&str; 4] = ["rifle_1", "rifle_2", "rifle_3", "rifle_4"];
const SHOOTERS: [&str; 6] = [
    "rifle_1", "rifle_2", "rifle_3", "rifle_4", "scout_1", "scout_2",
];
/// The engineers and the riflemen.
const STRIKE: [&str; 6] = ["eng_1", "eng_2", "rifle_1", "rifle_2", "rifle_3", "rifle_4"];
const WHOLE_MAP: Area = ((0, 0), (63, 63));

impl Play {
    fn over(&self) -> bool {
        self.verdict().is_some() || self.tick() >= BOUND
    }

    fn losses(&self) -> (u32, u32) {
        let tally = |p| self.g.world.tally_of(p).losses;
        (tally(P0), tally(P1))
    }

    fn at_cell(&self, id: EntityId) -> Option<At> {
        let v = self.g.world.snapshot().get(id)?;
        Some((v.pos.x.floor_int() as i32, v.pos.y.floor_int() as i32))
    }

    fn living<'a>(&self, names: &[&'a str]) -> Vec<&'a str> {
        let alive = names.iter().copied().filter(|n| self.hp(n).is_some());
        alive.collect()
    }

    /// Waits until `done`, the end of the game or the bound.
    fn wait(&mut self, done: impl Fn(&Play) -> bool) {
        while !self.over() && !done(self) {
            self.step(&[]);
        }
    }

    /// Sends the living of `names` to the middle of a cell.
    fn send(&mut self, names: &[&str], (x, y): At) {
        let names = self.living(names);
        if !names.is_empty() && !self.over() {
            let at = |c: i32| Fx::from_ratio(i64::from(c) * 10 + 5, 10);
            self.order(&names, Order::Move(Vec2::new(at(x), at(y))));
        }
    }

    /// Waits until the living of `names` are within two cells of `to`.
    fn arrive(&mut self, names: &[&str], (x, y): At) {
        self.wait(|p| {
            p.living(names).iter().all(|n| {
                let (cx, cy) = p.at_cell(p.object(n)).unwrap();
                (cx - x).abs() <= 2 && (cy - y).abs() <= 2
            })
        });
    }

    fn go(&mut self, names: &[&str], to: At) {
        self.send(names, to);
        self.arrive(names, to);
    }

    /// The soldiers and tanks of the garrison in `area`.
    fn hostiles(&self, area: Area) -> Vec<(EntityId, At)> {
        let kind = |role| self.g.defs.kind_of(role).unwrap();
        let kinds = [kind("rifleman"), kind("light_tank")];
        self.g
            .world
            .snapshot()
            .iter()
            .filter(|v| v.owner == P1 && kinds.contains(&v.kind.0))
            .filter_map(|v| Some((v.id, self.at_cell(v.id)?)))
            .filter(|(_, c)| f1_m02::within(*c, area))
            .collect()
    }

    /// The men of the patrol: the garrison's that are not named guards.
    fn patrol(&self) -> Vec<At> {
        let guards = GUARDS.map(|name| self.object(name));
        let men = self.hostiles(WHOLE_MAP).into_iter();
        men.filter(|h| !guards.contains(&h.0))
            .map(|h| h.1)
            .collect()
    }

    /// All of `names` attack one hostile after another until `area` is empty, the nearest to the first man first.
    fn clear(&mut self, names: &[&str], area: Area) {
        let mut target = None;
        loop {
            let men = self.living(names);
            let hostiles = self.hostiles(area);
            if self.over() || men.is_empty() || hostiles.is_empty() {
                return;
            }
            if target.is_some_and(|t| hostiles.iter().any(|h| h.0 == t)) {
                self.step(&[]);
                continue;
            }
            let (x, y) = self.at_cell(self.object(men[0])).unwrap();
            let far = |c: At| (c.0 - x).pow(2) + (c.1 - y).pow(2);
            let next = hostiles.iter().min_by_key(|h| far(h.1)).unwrap().0;
            target = Some(next);
            self.order(&men, Order::Attack(next));
        }
    }

    /// The engineers set the charge on a transmitter.
    fn charge(&mut self, object: &str) {
        let names = self.living(&ENGINEERS);
        if names.is_empty() || self.over() || self.hp(object).is_none() {
            return;
        }
        let target = self.object(object);
        self.order(&names, Order::Attack(target));
        self.wait(|p| p.hp(object).is_none() || p.living(&ENGINEERS).is_empty());
    }
}

/// The win, after the walkthrough of the design: the scouts lead, the riflemen take the west gate while the patrol
/// is at the north one, the engineers charge the mast from the south when the patrol has its back turned, the yard
/// is taken from the east side of the map, away from the road, and the channel leads out.
fn sneak_in(p: &mut Play) {
    p.send(&SCOUTS, (30, 25));
    p.send(&ENGINEERS, (33, 34));
    p.go(&RIFLES, (32, 25));
    p.wait(|p| p.patrol().iter().all(|c| c.1 <= 21));
    p.go(&RIFLES, (35, 26));
    p.clear(&RIFLES, ((36, 23), (40, 29)));
    p.send(&RIFLES, (29, 25));
    p.send(&SCOUTS, (28, 25));
    p.go(&ENGINEERS, (44, 34));
    p.wait(|p| p.patrol().iter().all(|c| c.1 <= 23));
    p.charge("mast");
    // Out to the south through the fence, and round to the yard.
    p.send(&ENGINEERS, (44, 34));
    p.send(&RIFLES, (40, 34));
    p.send(&SCOUTS, (30, 34));
    p.arrive(&ENGINEERS, (44, 34));
    p.send(&SCOUTS, (30, 46));
    p.send(&ENGINEERS, (60, 34));
    p.go(&RIFLES, (34, 38));
    p.go(&RIFLES, (56, 38));
    p.go(&RIFLES, (60, 18));
    p.arrive(&ENGINEERS, (60, 34));
    p.clear(&RIFLES, ((48, 7), (60, 16)));
    p.go(&RIFLES, (53, 14));
    p.charge("hidden_set");
    p.go(&STRIKE, (62, 14));
    p.go(&STRIKE, (61, 45));
    p.send(&STRIKE, (44, 46));
    p.wait(|_| false);
}

/// The loss: everybody walks up the path and on to the mast, past the guards of the west gate.
fn walk_in(p: &mut Play) {
    p.go(&TEAM, (33, 25));
    p.send(&SHOOTERS, (44, 29));
    p.charge("mast");
    p.wait(|_| false);
}

/// No sneaking: `shooters` take the west gate and the compound as they come, then the yard round the north gate,
/// and everybody goes home along the east side.
fn fight_from_the_gate(p: &mut Play, shooters: &[&str]) {
    p.send(&ENGINEERS, (28, 25));
    p.go(shooters, (33, 25));
    p.go(shooters, (35, 26));
    p.clear(shooters, ((35, 22), (43, 30)));
    p.clear(shooters, ((35, 20), (51, 31)));
    p.charge("mast");
    p.go(shooters, (40, 13));
    p.send(&ENGINEERS, (40, 13));
    p.go(shooters, (48, 12));
    p.clear(shooters, ((48, 7), (60, 16)));
    p.arrive(&ENGINEERS, (40, 13));
    p.charge("hidden_set");
    p.go(&TEAM, (58, 18));
    p.go(&TEAM, (58, 46));
    p.send(&TEAM, (44, 46));
    p.wait(|_| false);
}

/// No sneaking: the yard first, straight across the map, then the compound from the south.
fn fight_the_yard_first(p: &mut Play, shooters: &[&str]) {
    p.send(&ENGINEERS, (8, 46));
    p.go(shooters, (8, 46));
    p.go(shooters, (62, 45));
    p.arrive(&ENGINEERS, (8, 46));
    p.send(&ENGINEERS, (60, 45));
    p.go(shooters, (61, 14));
    p.clear(shooters, ((48, 7), (60, 16)));
    p.charge("hidden_set");
    p.go(shooters, (50, 33));
    p.clear(shooters, ((35, 20), (51, 31)));
    p.charge("mast");
    p.go(&TEAM, (45, 33));
    p.go(&TEAM, (45, 46));
    p.wait(|_| false);
}

fn played(plan: impl Fn(&mut Play)) -> Play {
    let mut p = Edit::shipped().play();
    plan(&mut p);
    p
}

/// The balance of the design: fighting through can win, but it costs at least half of the team. State-driven, no tick
/// pinned (`docs/rules/mission_f1_m02.md` has the measured numbers).
#[test]
fn fighting_instead_of_sneaking_is_paid_for() {
    let sneak = played(sneak_in);
    assert_eq!(sneak.verdict(), Some(Verdict::Won(P0)));
    assert_eq!(sneak.losses().0, 0);
    for (name, p) in [
        (
            "gate, riflemen",
            played(|p| fight_from_the_gate(p, &RIFLES)),
        ),
        ("gate, six", played(|p| fight_from_the_gate(p, &SHOOTERS))),
        (
            "yard, riflemen",
            played(|p| fight_the_yard_first(p, &RIFLES)),
        ),
        ("yard, six", played(|p| fight_the_yard_first(p, &SHOOTERS))),
    ] {
        println!(
            "{name}: {:?} at tick {}, alarm {}, losses {:?}",
            p.verdict(),
            p.tick(),
            p.variable("alarm_level"),
            p.losses()
        );
        assert!(p.verdict().is_some(), "{name}");
        assert!(p.losses().0 >= 4, "{name}");
    }
}

// --- The pinned games ---------------------------------------------------------------------------------------

/// The tick `f1_m02_win` is won in.
const WON: u64 = 6_925;
/// The tick `f1_m02_loss` is lost in, and the player's losses.
const LOST_AT: u64 = 942;
const LOSS_LOSSES: u32 = 8;

fn pinned_scenario(name: &str) -> Scenario {
    Scenario::load(&scenario_path(&format!("{name}.ron"))).unwrap()
}

#[test]
fn the_pinned_games_play_the_shipped_mission() {
    // Only the definitions are frozen; when the mission or its props change, copy them and pin the games again.
    for (frozen, shipped) in [
        ("mission.ron", mission_path()),
        ("props.ron", dir().join("props.ron")),
    ] {
        let frozen = std::fs::read_to_string(scenario_path(&format!("f1_m02_win_defs/{frozen}")));
        let shipped_text = std::fs::read_to_string(&shipped).unwrap();
        assert!(frozen.unwrap() == shipped_text, "{}", shipped.display());
    }
    // Both games are one world but for the commands.
    let world = |name: &str| {
        let s = pinned_scenario(name).build_fresh_world().unwrap();
        s.rules_digest()
    };
    assert_eq!(world("f1_m02_win"), world("f1_m02_loss"));
    // The scenario's world has the cover of the mission (WP12.9-7): without it, it has other rules.
    let mut bare = pinned_scenario("f1_m02_win");
    assert!(bare.match_cover.is_some());
    bare.match_cover = None;
    let bare = bare.build_fresh_world().unwrap().rules_digest();
    assert_ne!(bare, world("f1_m02_win"));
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
        "{name}: {:?}, checksum {last:#018x}, losses {} and {}, variables {:?}",
        w.match_result(),
        w.tally_of(P0).losses,
        w.tally_of(P1).losses,
        w.trigger_variables()
    );
    (w, last)
}

fn variable_of(w: &World, name: &str) -> i32 {
    let at = mission().variables.iter().position(|v| v.name == name);
    w.trigger_variables()[at.unwrap()]
}

#[test]
fn the_script_wins_in_the_pinned_tick() {
    let (w, last) = run_pinned("f1_m02_win");
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(WON),
            verdict: Verdict::Won(P0),
        })
    );
    assert_eq!(w.tally_of(P0).losses, 0);
    assert_eq!(w.tally_of(P1).losses, 6, "the gate, the yard, two sets");
    for (name, value) in [
        ("alarm_level", 4),
        ("civilians_killed", 0),
        ("evidence_m02_frequency", 1),
        ("objective_a", 2),
        ("objective_b", 2),
        ("objective_d", 2),
    ] {
        assert_eq!(variable_of(&w, name), value, "{name}");
    }
    assert_eq!(last, expected("f1_m02_win"));
}

#[test]
fn walking_in_loses_in_the_pinned_tick() {
    let (w, last) = run_pinned("f1_m02_loss");
    assert_eq!(
        w.match_result(),
        Some(MatchResult {
            tick: Tick(LOST_AT),
            verdict: Verdict::Won(P1),
        })
    );
    assert_eq!(w.tally_of(P0).losses, LOSS_LOSSES);
    assert_eq!(variable_of(&w, "engineers_dead"), 2);
    assert_eq!(variable_of(&w, "mast_down"), 0);
    assert_eq!(last, expected("f1_m02_loss"));
}

#[test]
fn a_save_in_the_middle_ends_in_the_same_checksum() {
    for name in ["f1_m02_win", "f1_m02_loss"] {
        let claims = [MATCH_BEGUN, FOG, ENGAGED, DECIDED];
        let last = run_through_saves_until(name, 97, u64::MAX, &claims).unwrap();
        assert_eq!(last, expected(name), "{name}");
    }
}

/// A command as a line of a scenario file.
fn line(tick: u64, command: &Command) -> String {
    let Command::Order {
        ids,
        order,
        queued: false,
    } = command
    else {
        panic!("no line for {command:?}");
    };
    let ids: Vec<String> = ids
        .iter()
        .map(|e| format!("Id({}, {})", e.index(), e.generation()))
        .collect();
    let ids = ids.join(", ");
    let text = match order {
        Order::Move(to) => format!(
            "OrderMove(ids: [{ids}], target: ({}, {}))",
            to.x.floor_int(),
            to.y.floor_int()
        ),
        Order::Attack(t) => format!(
            "OrderAttack(ids: [{ids}], target: ({}, {}))",
            t.index(),
            t.generation()
        ),
        other => panic!("no line for {other:?}"),
    };
    format!("        (tick: {tick}, player: 0, command: {text}),")
}

/// Plays the two plans on the shipped data and writes their commands into the scenario files, then prints the end
/// each file comes to and its checksum.
#[test]
#[ignore = "writes; run it when the mission changes and the games are pinned again"]
fn print_the_commands_of_the_pinned_games() {
    for (name, plan) in [
        ("f1_m02_win", sneak_in as fn(&mut Play)),
        ("f1_m02_loss", walk_in),
    ] {
        let p = played(plan);
        println!(
            "{name} played: {:?} at tick {}, alarm {}, losses {:?}, said {:?}",
            p.verdict(),
            p.tick(),
            p.variable("alarm_level"),
            p.losses(),
            p.said
                .iter()
                .map(|(t, s)| (*t, s.chars().take(24).collect::<String>()))
                .collect::<Vec<_>>()
        );
        let lines: Vec<String> = p.given.iter().map(|(t, c)| line(*t, c)).collect();
        let path = scenario_path(&format!("{name}.ron"));
        let text = std::fs::read_to_string(&path).unwrap();
        let head = text.split("    commands: [").next().unwrap();
        let text = format!("{head}    commands: [\n{}\n    ],\n)\n", lines.join("\n"));
        std::fs::write(&path, &text).unwrap();
        run_scenario(name, &Scenario::load_text(&path, &text).unwrap());
    }
}

/// WP12.8-9: the plan of the pinned win also wins on Easy and on Hard, through the record's path (`ai_level`), and
/// the walk past the west gate still loses.
#[test]
fn every_level_is_won_by_sneaking_and_lost_by_walking_in() {
    use sf_bridge::Difficulty::{Easy, Hard};
    for level in [Easy, Hard] {
        let at = |plan: fn(&mut Play)| {
            let mut p = Play::new(shipped::game_at(&mission_path(), true, level));
            plan(&mut p);
            p
        };
        let win = at(sneak_in);
        println!(
            "{level:?}: {:?} at {}, alarm {}, losses {:?}",
            win.verdict(),
            win.tick(),
            win.variable("alarm_level"),
            win.losses()
        );
        assert_eq!(win.verdict(), Some(Verdict::Won(P0)), "{level:?}");
        assert_eq!(at(walk_in).verdict(), Some(Verdict::Won(P1)), "{level:?}");
    }
}
