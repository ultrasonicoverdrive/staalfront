//! The map of campaign mission F1-M02 (WP12.9-4, `docs/rules/mission_f1_m02.md`). The committed files are what
//! `gen_campaign_maps` draws, the zones and points the mission file names are pinned, the ways the mission needs
//! exist on foot and for the light tank, and the drainage channel is out of the sight of every guard, worked out
//! with the simulation's own disc (`sf_sim::Mask`).

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;

use sf_data::map::Map;
use sf_data::movement::MovementCosts;
use sf_data::props::{Blocks, PropDefs, PropsFile};
use sf_data::units::UnitDefs;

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
    assert_eq!(fnv(heights), 0x5372_1fdd_6765_1301);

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
/// the sight of 7 the alarm gives them, the patrol anywhere in the compound, the yard guards within 4 cells of
/// the workshop, and the two transmitters. A square stands for a guard radius, which is more than the guard walks.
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
    assert_eq!(sight("guarded_transmitter"), 5000);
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
    // Acceptance test 2 of the design: in the eastern patch a scout is within sight 5 of the patrol at the gate.
    let (gx, gy) = point("p_west_gate");
    let mask = sf_sim::Mask::new(5000);
    assert!(area(f1_m02::zone("z_scrub_east")).any(|(x, y)| mask.contains(x - gx, y - gy)));
}
