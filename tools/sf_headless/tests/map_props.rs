//! The props of the maps (WP11.14g, `docs/rules/props.md` "Props on the maps"): every file that
//! `assets/design/map_props.ron` lists is what the tool writes, and what stands on the map keeps the promises of the
//! rules. The distances asked for here are literals, measured by this file and not by the tool: a rule that is
//! loosened in the data, or a tool that forgets it, fails here. The maps are read from the rules, so a new map is
//! tested by listing it; only the numbers in `the_counts_are_pinned` and the ways of m1 and m2 are per map.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::props::{MAX_PROPS, PropDefs, PropsFile};

#[allow(dead_code)]
#[path = "../examples/gen_map_props.rs"]
mod gen_map_props;

use gen_map_props::{
    At, ByHand, Ground, MapRule, Object, RULES, Rules, Scatter, Symmetry, load_rules, objects_of,
    scatter,
};

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// A map with its committed props, read without the tool's scatter.
struct Committed {
    name: String,
    rule: MapRule,
    ground: Ground,
    objects: Vec<Object>,
    /// Kind, anchor, facing, footprint.
    props: Vec<(String, At, u8, At)>,
    /// The cells under a prop.
    under: Vec<bool>,
}

impl Committed {
    fn all() -> Vec<Committed> {
        let rules = load_rules(&assets()).unwrap();
        assert!(rules.maps.len() >= 2, "m1 and m2 at least");
        rules.maps.iter().map(Committed::of).collect()
    }

    fn named(name: &str) -> Committed {
        Committed::all()
            .into_iter()
            .find(|c| c.name == name)
            .unwrap()
    }

    fn of(rule: &MapRule) -> Committed {
        let dir = assets().join("maps").join(&rule.map);
        let ground = Ground::of(&Map::load(&dir).unwrap()).unwrap();
        let file = PropsFile::from_ron(&read(&dir.join(&rule.file))).unwrap();
        let defs = PropDefs::embedded();
        file.check(&defs, (ground.w as u32, ground.h as u32))
            .unwrap();
        let props: Vec<_> = file
            .props
            .iter()
            .map(|p| {
                let (w, h) = defs.get(&p.def).unwrap().footprint;
                let cell = (p.cell.0 as i32, p.cell.1 as i32);
                (p.def.clone(), cell, p.facing, (i32::from(w), i32::from(h)))
            })
            .collect();
        let mut c = Committed {
            name: rule.map.clone(),
            rule: rule.clone(),
            objects: objects_of(&assets(), &rule.matches).unwrap(),
            under: vec![false; ground.names.len()],
            ground,
            props,
        };
        for (_, (x, y), _, (w, h)) in c.props.clone() {
            for cy in y..y + h {
                for cx in x..x + w {
                    let i = c.i(cx, cy);
                    c.under[i] = true;
                }
            }
        }
        c
    }

    fn i(&self, x: i32, y: i32) -> usize {
        (y * self.ground.w + x) as usize
    }

    fn on(&self, x: i32, y: i32) -> bool {
        (0..self.ground.w).contains(&x) && (0..self.ground.h).contains(&y)
    }

    fn name_at(&self, x: i32, y: i32) -> &str {
        &self.ground.names[self.i(x, y)]
    }

    /// The cells under props.
    fn cells(&self) -> Vec<At> {
        (0..self.under.len() as i32)
            .filter(|&i| self.under[i as usize])
            .map(|i| (i % self.ground.w, i / self.ground.w))
            .collect()
    }

    /// Whether terrain of a type lies within `r` cells.
    fn terrain_within(&self, (x, y): At, r: i32, terrain: &str) -> bool {
        square(r).any(|(dx, dy)| self.on(x + dx, y + dy) && self.name_at(x + dx, y + dy) == terrain)
    }

    /// Whether the middle of the widest vehicle (2.2 cells) can be here with another one passing: ground three cells
    /// wide and no prop within `room` cells.
    fn wide(&self, (x, y): At, room: i32) -> bool {
        square(1)
            .all(|(dx, dy)| self.on(x + dx, y + dy) && self.ground.passable(self.i(x + dx, y + dy)))
            && square(room)
                .all(|(dx, dy)| !self.on(x + dx, y + dy) || !self.under[self.i(x + dx, y + dy)])
    }

    /// The cells the widest vehicle reaches from a start position over ground five cells free of props, with the
    /// cells of `shut` closed.
    fn drive(&self, from: At, shut: impl Fn(At) -> bool) -> BTreeSet<At> {
        let open = |c: At, room: i32| self.wide(c, room) && !shut(c);
        let mut seen = BTreeSet::from([from]);
        let mut queue = VecDeque::from([from]);
        while let Some((x, y)) = queue.pop_front() {
            for (dx, dy) in square(1) {
                let to = (x + dx, y + dy);
                // Across a corner the cells beside it are passed by half a vehicle: one cell of room there.
                if !seen.contains(&to)
                    && open(to, 2)
                    && open((x + dx, y), 1)
                    && open((x, y + dy), 1)
                {
                    seen.insert(to);
                    queue.push_back(to);
                }
            }
        }
        seen
    }

    /// [`Committed::drive`] on the map without any prop.
    fn drive_bare(&self, from: At) -> BTreeSet<At> {
        let bare = Committed {
            name: self.name.clone(),
            rule: self.rule.clone(),
            ground: self.ground.clone(),
            objects: self.objects.clone(),
            props: Vec::new(),
            under: vec![false; self.under.len()],
        };
        bare.drive(from, |_| false)
    }

    fn starts(&self) -> Vec<At> {
        let starts: Vec<At> = self
            .objects
            .iter()
            .filter(|o| o.centre)
            .map(Object::middle)
            .collect();
        assert!(starts.len() >= 2, "{}: two start positions", self.name);
        starts
    }
}

fn square(r: i32) -> impl Iterator<Item = At> {
    (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy)))
}

#[test]
fn the_committed_files_are_what_the_tool_writes() {
    let rules = load_rules(&assets()).unwrap();
    for rule in &rules.maps {
        let done = scatter(&assets(), &rules, rule).unwrap();
        let path = assets().join("maps").join(&rule.map).join(&rule.file);
        assert!(
            read(&path) == done.render(),
            "maps/{}/{} differs; re-run: cargo run -p sf_headless --example gen_map_props",
            rule.map,
            rule.file
        );
        // The seed counts: another one gives another map.
        let other = MapRule {
            seed: rule.seed + 1,
            ..rule.clone()
        };
        let other = scatter(&assets(), &rules, &other).unwrap();
        assert_ne!(other.props, done.props, "{}: the seed", rule.map);
    }
}

/// How many props a map has, by kind. A change of the rules, the seed or the tool shows here; a map that is added gets
/// its row.
#[test]
fn the_counts_are_pinned() {
    let kinds = [
        "pine",
        "broadleaf",
        "sapling",
        "hedge",
        "fence",
        "stone_wall",
        "house_large",
        "house_small",
        "rock_large",
        "rock_small",
    ];
    let expected = [
        ("m1", [169, 162, 149, 55, 90, 3, 3, 3, 4, 67]),
        ("m2", [238, 188, 214, 94, 76, 2, 2, 2, 16, 180]),
        ("m3", [126, 128, 140, 202, 34, 2, 2, 2, 0, 32]),
        ("m4", [172, 152, 194, 106, 66, 2, 2, 2, 6, 102]),
        ("m5", [134, 264, 184, 118, 64, 2, 2, 2, 0, 30]),
        ("m6", [792, 1018, 1092, 718, 374, 12, 12, 12, 64, 638]),
        ("m7", [616, 908, 804, 480, 270, 12, 12, 12, 18, 214]),
    ];
    let maps = Committed::all();
    assert_eq!(maps.len(), expected.len(), "a row for every map");
    for (c, (name, want)) in maps.iter().zip(expected) {
        assert_eq!(c.name, name);
        let got = kinds.map(|k| c.props.iter().filter(|p| p.0 == k).count());
        assert_eq!(got, want, "{name}: {kinds:?}");
        assert_eq!(
            c.props.len(),
            want.iter().sum::<usize>(),
            "{name}: no other kind"
        );
    }
}

/// On a map the rules call symmetric every prop has its half turn, so no side has an advantage.
#[test]
fn a_symmetric_map_has_symmetric_props() {
    let mut symmetric = 0;
    for c in Committed::all() {
        let symmetry = c.rule.symmetry;
        if symmetry == Symmetry::None {
            continue;
        }
        symmetric += 1;
        let all: BTreeSet<_> = c.props.iter().cloned().collect();
        for (kind, (x, y), facing, (w, h)) in &c.props {
            let turned = (
                kind.clone(),
                symmetry.image((c.ground.w, c.ground.h), (*x, *y), (*w, *h)),
                symmetry.facing(u32::from(*facing)) as u8,
                (*w, *h),
            );
            assert!(all.contains(&turned), "{}: {kind} at ({x}, {y})", c.name);
        }
        // The start positions are images of each other too, or the clear rooms would favour one.
        let starts = c.starts();
        for o in c.objects.iter().filter(|o| o.centre) {
            let (tx, ty) = symmetry.image((c.ground.w, c.ground.h), (o.x, o.y), (o.w, o.h));
            let turned = Object { x: tx, y: ty, ..*o };
            assert!(c.objects.contains(&turned), "{}: {starts:?}", c.name);
        }
    }
    assert_eq!(symmetric, 6, "m2 to m7");
    // The tool refuses the word for a map that is not.
    let rules = load_rules(&assets()).unwrap();
    let m1 = MapRule {
        symmetry: Symmetry::HalfTurn,
        ..rules.maps[0].clone()
    };
    assert_eq!(m1.map, "m1");
    let e = scatter(&assets(), &rules, &m1).err().unwrap();
    assert!(e.contains("map m1: symmetry"), "{e}");
}

#[test]
fn nothing_stands_on_or_beside_what_must_stay_clear() {
    for c in Committed::all() {
        let name = &c.name;
        for (x, y) in c.cells() {
            let at = format!("{name}: a prop on ({x}, {y})");
            assert_eq!(c.name_at(x, y), "grass", "{at}");
            assert!(!c.terrain_within((x, y), 3, "ore"), "{at}: ore");
            assert!(!c.terrain_within((x, y), 1, "road"), "{at}: road");
            assert!(!c.terrain_within((x, y), 4, "bridge"), "{at}: bridge");
            assert!(!c.terrain_within((x, y), 2, "water"), "{at}: shore");
            assert!(
                x >= 1 && y >= 1 && x < c.ground.w - 1 && y < c.ground.h - 1,
                "{at}: the border"
            );
            for o in &c.objects {
                let least = if o.centre { 5 } else { 3 };
                assert!(o.gap(x, y) >= least, "{at}: beside {o:?}");
            }
        }
        // The building area: within the 14 cells round a centre only the four small copses of the yard, of at most five
        // cells each.
        for o in c.objects.iter().filter(|o| o.centre) {
            let near: Vec<At> = c
                .cells()
                .into_iter()
                .filter(|&(x, y)| o.gap(x, y) <= 14)
                .collect();
            println!("{name}: {} prop cells within 14 of {o:?}", near.len());
            assert!(near.len() <= 20, "{name}: {near:?}");
            for &(x, y) in &near {
                assert!(o.gap(x, y) <= 9, "{name}: ({x}, {y}) is no yard copse");
            }
        }
    }
}

/// The ground before a base stays open: where an army gathers for the attack, 12 to 26 cells from the start position on the
/// straight line to the other one, with five cells to each side. A wood there decided matches between computer players.
#[test]
fn nothing_stands_where_an_army_gathers_before_a_base() {
    for c in Committed::all() {
        for a in c.starts() {
            for b in c.starts().into_iter().filter(|&b| b != a) {
                let long = (b.0 - a.0).abs().max((b.1 - a.1).abs());
                for k in 12..=26 {
                    let at = (a.0 + (b.0 - a.0) * k / long, a.1 + (b.1 - a.1) * k / long);
                    for (dx, dy) in square(5) {
                        let (x, y) = (at.0 + dx, at.1 + dy);
                        assert!(
                            !c.on(x, y) || !c.under[c.i(x, y)],
                            "{}: ({x}, {y}) before the base at {a:?}",
                            c.name
                        );
                    }
                }
            }
        }
    }
}

/// A ploughed plot is open grass with a hedge or fence round it; each map has some and not every field is one.
#[test]
fn the_ploughed_plots_are_the_open_middles_of_fields() {
    for c in Committed::all() {
        let path = assets().join("maps").join(&c.name).join(&c.rule.file);
        let file = PropsFile::from_ron(&read(&path)).unwrap();
        assert!(!file.ploughed.is_empty(), "{}", c.name);
        for p in &file.ploughed {
            let (x0, y0) = (p.cell.0 as i32, p.cell.1 as i32);
            let (w, h) = (p.size.0 as i32, p.size.1 as i32);
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    assert_eq!(c.name_at(x, y), "grass", "{}: ({x}, {y})", c.name);
                    assert!(!c.under[c.i(x, y)], "{}: a prop on ({x}, {y})", c.name);
                }
            }
            let round: Vec<bool> = (-1..=h)
                .flat_map(|v| (-1..=w).map(move |u| (u, v)))
                .filter(|&(u, v)| u == -1 || v == -1 || u == w || v == h)
                .map(|(u, v)| c.under[c.i(x0 + u, y0 + v)])
                .collect();
            let closed = round.iter().filter(|&&r| r).count();
            assert!(2 * closed > round.len(), "{}: {p:?}", c.name);
        }
    }
}

/// Every way between the start positions and from each of them to every ore field stays open for the widest vehicle,
/// with room for another to pass.
#[test]
fn every_route_stays_open_for_the_widest_vehicle() {
    for c in Committed::all() {
        let starts = c.starts();
        for &from in &starts {
            let reached = c.drive(from, |_| false);
            for to in &starts {
                assert!(reached.contains(to), "{}: {from:?} to {to:?}", c.name);
            }
            let ore = |&(x, y): &At| c.name_at(x, y) == "ore";
            let all = (0..c.ground.names.len()).filter(|&i| c.ground.is(i, &["ore"]));
            // Some ore of the bare terrain is not reached by the widest vehicle either; the props add none to it.
            let mut bare = c.drive_bare(from);
            bare.retain(ore);
            let never = match c.name.as_str() {
                "m3" | "m5" => 2,
                "m4" | "m6" => 4,
                "m7" => 20,
                _ => 0,
            };
            assert_eq!(bare.len(), all.count() - never, "{}: bare", c.name);
            assert_eq!(
                reached
                    .iter()
                    .copied()
                    .filter(ore)
                    .collect::<BTreeSet<At>>(),
                bare,
                "{}: ore cells reached from {from:?}",
                c.name
            );
        }
    }
    // Both ways of each map: round the lake of m1, over either bridge of m2. With both shut there is none (the
    // control: this test can fail).
    let m1 = Committed::named("m1");
    let west = |(x, y): At| y == 44 && x < 46;
    let east = |(x, y): At| y == 44 && x >= 46;
    let m2 = Committed::named("m2");
    let north = |(x, y): At| x == 56 && y < 56;
    let south = |(x, y): At| x == 56 && y >= 56;
    let way = |c: &Committed, shut: &dyn Fn(At) -> bool| {
        c.drive(c.starts()[0], shut).contains(&c.starts()[1])
    };
    assert!(way(&m1, &west), "m1: the east way alone");
    assert!(way(&m1, &east), "m1: the west way alone");
    assert!(!way(&m1, &|p| west(p) || east(p)));
    assert!(way(&m2, &north), "m2: the south bridge alone");
    assert!(way(&m2, &south), "m2: the north bridge alone");
    assert!(!way(&m2, &|p| north(p) || south(p)));
}

/// The routes the tool keeps open: `ways` between the start positions and one to each field near enough, and no prop
/// within two cells of their middle lines.
#[test]
fn the_tool_keeps_its_routes_clear() {
    let rules = load_rules(&assets()).unwrap();
    for (rule, routes) in rules.maps.iter().zip([8, 7, 12, 14, 11, 32, 37]) {
        let done = scatter(&assets(), &rules, rule).unwrap();
        let c = Committed::of(rule);
        assert_eq!(done.routes.len(), routes, "{}", rule.map);
        for &i in done.routes.iter().flatten() {
            let (x, y) = done.at(i);
            for (dx, dy) in square(2) {
                let (a, b) = (x + dx, y + dy);
                assert!(
                    !c.on(a, b) || !c.under[c.i(a, b)],
                    "{}: ({a}, {b}) beside the route cell ({x}, {y})",
                    rule.map
                );
            }
        }
    }
}

/// No prop closes off a piece of ground: every free cell that could be reached without the props still can, step by
/// step in four directions, crushable props counted as walls.
#[test]
fn the_props_leave_no_pocket() {
    for c in Committed::all() {
        let reach = |props: bool| {
            let open = |x: i32, y: i32| {
                c.on(x, y) && c.ground.passable(c.i(x, y)) && !(props && c.under[c.i(x, y)])
            };
            let start = c.starts()[0];
            let mut seen = BTreeSet::from([start]);
            let mut queue = VecDeque::from([start]);
            while let Some((x, y)) = queue.pop_front() {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let to = (x + dx, y + dy);
                    if open(to.0, to.1) && seen.insert(to) {
                        queue.push_back(to);
                    }
                }
            }
            seen
        };
        let mut without = reach(false);
        without.retain(|&(x, y)| !c.under[c.i(x, y)]);
        assert_eq!(without, reach(true), "{}", c.name);
    }
}

/// No tree or house stands where it would hide a unit on a route, an ore field or a road: the camera looks north, and
/// a tall prop hides the ground behind it.
#[test]
fn nothing_tall_stands_right_south_of_ore_or_a_road() {
    let tall = ["pine", "broadleaf", "house_small", "house_large"];
    for c in Committed::all() {
        for (kind, (x, y), _, (w, h)) in &c.props {
            if !tall.contains(&kind.as_str()) {
                continue;
            }
            for cy in *y..y + h {
                for cx in *x..x + w {
                    for dy in 1..=2 {
                        for dx in -1..=1 {
                            let (a, b) = (cx + dx, cy - dy);
                            assert!(
                                !c.on(a, b)
                                    || !["ore", "road", "bridge"].contains(&c.name_at(a, b)),
                                "{}: {kind} on ({cx}, {cy})",
                                c.name
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Woods and hedgerows, not a sprinkle: most trees have at least two others beside them, and most hedges and fences
/// have one in line.
#[test]
fn the_props_stand_in_groups() {
    for c in Committed::all() {
        let share = |kinds: &[&str], least: usize| {
            let of: BTreeSet<At> = c
                .props
                .iter()
                .filter(|p| kinds.contains(&p.0.as_str()))
                .map(|p| p.1)
                .collect();
            let grouped = of
                .iter()
                .filter(|&&(x, y)| {
                    square(1)
                        .filter(|&(dx, dy)| (dx, dy) != (0, 0) && of.contains(&(x + dx, y + dy)))
                        .count()
                        >= least
                })
                .count();
            100 * grouped / of.len()
        };
        let trees = share(&["pine", "broadleaf", "sapling"], 2);
        let rows = share(&["hedge", "fence"], 1);
        println!("{}: {trees}% of the trees, {rows}% of the rows", c.name);
        assert!(trees >= 60, "{}: {trees}% of the trees", c.name);
        assert!(rows >= 80, "{}: {rows}% of the hedges and fences", c.name);
    }
}

// ---- the rules file -----------------------------------------------------------------------------------

fn text() -> String {
    read(&assets().join(RULES))
}

/// The distances the maps are played with, as literals: a change of the file fails here, on purpose.
#[test]
fn the_shipped_rules_are_pinned() {
    let r = Rules::from_ron(&text()).unwrap();
    let c = &r.clear;
    assert_eq!((c.yard, c.reach, c.objects, c.lane), (4, 14, 2, 3));
    assert_eq!(
        (c.ore, c.road, c.bridge, c.water, c.edge, c.tall_south),
        (3, 1, 4, 2, 1, 2)
    );
    assert_eq!((c.front.from, c.front.to, c.front.width), (12, 26, 5));
    let w = &r.wood;
    assert_eq!(
        (w.heart, w.heart_chance, w.rim_chance, w.lump, w.clearing),
        (420, 800, 260, 300, 170)
    );
    assert_eq!(r.field.ploughed, 700);
    let l = &r.lanes;
    assert_eq!((l.ways, l.apart, l.room, l.field_share), (2, 9, 2, 1500));
    let n = &r.per_10000;
    assert_eq!((n.farms, n.fields, n.woods, n.copses), (3, 5, 14, 8));
    assert_eq!(r.ground, ["grass"]);
    let maps: Vec<_> = r
        .maps
        .iter()
        .map(|m| (m.map.as_str(), m.seed, m.symmetry, m.seeded))
        .collect();
    assert_eq!(
        maps,
        [
            ("m1", 11_161, Symmetry::None, 1000),
            ("m2", 11_142, Symmetry::HalfTurn, 1000),
            ("m3", 11_513, Symmetry::HalfTurn, 1000),
            ("m4", 11_524, Symmetry::MirrorNorthSouth, 1000),
            ("m5", 11_515, Symmetry::HalfTurn, 1000),
            ("m6", 11_516, Symmetry::HalfTurn, 1000),
            ("m7", 11_517, Symmetry::HalfTurn, 1000)
        ]
    );
}

#[test]
fn broken_rules_are_refused_by_name() {
    let good = text();
    for (from, to, named) in [
        ("lane: 3,", "lane: 2,", "clear.lane"),
        ("ways: 2,", "ways: 0,", "lanes.ways"),
        ("gate: 3,", "gate: 2,", "field.gate"),
        ("radius: (4, 7)", "radius: (7, 4)", "wood.radius"),
        ("tall: [\"pine\"", "tall: [\"larch\"", "larch"),
        ("ground: [\"grass\"]", "ground: [\"moss\"]", "moss"),
        ("tries: 60", "tries: 0", "tries"),
        ("map: \"m2\"", "map: \"m1\"", "listed twice"),
        (
            "seeded: 1000, by_hand: []",
            "seeded: 1000, by_hand: [Wood((9, 9), 5, \"birch\")]",
            "birch",
        ),
        ("tries: 60", "tries: 60, extra: 1", "extra"),
    ] {
        assert!(good.contains(from), "{from}");
        let e = Rules::from_ron(&good.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains(named), "{to}: {e}");
    }
}

// ---- maps that do not exist yet ------------------------------------------------------------------------

/// Bare grass with a construction centre in two corners.
fn meadow(side: i32) -> (Ground, Vec<Object>) {
    let ground = Ground {
        w: side,
        h: side,
        names: vec!["grass".to_owned(); (side * side) as usize],
    };
    let centre = |x: i32, y: i32| Object {
        x,
        y,
        w: 4,
        h: 4,
        centre: true,
    };
    (ground, vec![centre(20, 20), centre(side - 24, side - 24)])
}

fn rule(symmetry: Symmetry, seeded: u64, by_hand: Vec<ByHand>) -> MapRule {
    MapRule {
        map: "meadow".to_owned(),
        file: "props.ron".to_owned(),
        seed: 5,
        symmetry,
        matches: Vec::new(),
        seeded,
        by_hand,
    }
}

/// A campaign map: not symmetric, every group chosen by a person, nothing from the seed but the shape of the groups.
/// The same list on a symmetric map gives every group its half turn.
#[test]
fn groups_can_be_placed_by_hand() {
    let rules = Rules::from_ron(&text()).unwrap();
    let list = || {
        vec![
            ByHand::Wood((60, 24), 6, "pine".to_owned()),
            ByHand::Farm((20, 70), true),
            ByHand::Field((40, 60), (12, 9)),
            ByHand::Copse((100, 30)),
        ]
    };
    let run = |symmetry| {
        let (ground, objects) = meadow(128);
        let map = rule(symmetry, 0, list());
        let done = Scatter::new(&rules, &map, ground, objects).unwrap().run();
        let groups: Vec<String> = done
            .groups
            .iter()
            .map(|g| g.0.clone())
            .filter(|g| !g.starts_with("yard"))
            .collect();
        (done.props.clone(), groups)
    };
    let (props, groups) = run(Symmetry::None);
    assert_eq!(
        groups,
        [
            "pine wood at (60, 24), radius 6",
            "farm at (20, 70)",
            "field at (40, 60), 12 x 9",
            "copse at (100, 30)"
        ]
    );
    let far = |x: i32, y: i32| {
        // A prop belongs to a group of the list or to a yard (within 14 cells of a centre).
        let near = |(a, b): At, r: i32| (x - a).abs().max((y - b).abs()) <= r;
        !(near((60, 24), 6)
            || near((25, 74), 6)
            || near((46, 64), 6)
            || near((100, 30), 2)
            || near((22, 22), 14)
            || near((106, 106), 14))
    };
    assert!(props.iter().all(|p| !far(p.x, p.y)), "{props:?}");
    let houses = |props: &[gen_map_props::Placed]| {
        props.iter().filter(|p| p.kind.starts_with("house")).count()
    };
    assert_eq!(houses(&props), 2);
    let (props, _) = run(Symmetry::HalfTurn);
    assert_eq!(houses(&props), 4);
}

/// A large skirmish map (256 x 256 cells): the same rules fill it, the file stays under the limit.
#[test]
fn a_map_of_256_cells_stays_under_the_limit() {
    let rules = Rules::from_ron(&text()).unwrap();
    let (ground, objects) = meadow(256);
    let map = rule(Symmetry::HalfTurn, 1000, Vec::new());
    let from = std::time::Instant::now();
    let done = Scatter::new(&rules, &map, ground, objects).unwrap().run();
    println!(
        "256 x 256: {} props in {} groups, {:?}",
        done.props.len(),
        done.groups.len(),
        from.elapsed()
    );
    assert!(done.props.len() > 3000, "{}", done.props.len());
    assert!(done.props.len() < MAX_PROPS / 2, "{}", done.props.len());
    let file = PropsFile::from_ron(&done.render()).unwrap();
    file.check(&PropDefs::embedded(), (256, 256)).unwrap();
}

// ---- mirrored maps -------------------------------------------------------------------------------------

/// The image of a prop as this file works it out, from cells and facing alone: facing 0 looks along +x and 64 along
/// +y (south), so a mirror north to south turns f into -f, one west to east f into 128 - f, and the half turn adds 128.
fn image_of(symmetry: Symmetry, (w, h): At, (x, y): At, (pw, ph): At, f: u8) -> (At, u8) {
    match symmetry {
        Symmetry::HalfTurn => ((w - pw - x, h - ph - y), f.wrapping_add(128)),
        Symmetry::MirrorNorthSouth => ((x, h - ph - y), 0u8.wrapping_sub(f)),
        Symmetry::MirrorWestEast => ((w - pw - x, y), 128u8.wrapping_sub(f)),
        Symmetry::None => panic!("no image"),
    }
}

/// Every prop has its image (kind, footprint cells, facing), no two props share a cell, and every ploughed plot
/// has its image with the furrows running the same way.
fn check_images(
    symmetry: Symmetry,
    size: At,
    props: &[gen_map_props::Placed],
    ploughed: &[(At, At, bool)],
) {
    let defs = PropDefs::embedded();
    let footprint = |kind: &str| {
        let (w, h) = defs.get(kind).unwrap().footprint;
        (i32::from(w), i32::from(h))
    };
    let all: BTreeSet<_> = props
        .iter()
        .map(|p| (p.kind.clone(), (p.x, p.y), p.facing))
        .collect();
    let mut under = BTreeSet::new();
    for p in props {
        let (w, h) = footprint(&p.kind);
        for cell in (p.y..p.y + h).flat_map(|y| (p.x..p.x + w).map(move |x| (x, y))) {
            assert!(under.insert(cell), "two props on {cell:?}");
        }
        let (at, facing) = image_of(symmetry, size, (p.x, p.y), (w, h), p.facing);
        assert!(
            all.contains(&(p.kind.clone(), at, facing)),
            "{symmetry:?}: {p:?} has no image {at:?} facing {facing}"
        );
    }
    let plots: BTreeSet<_> = ploughed.iter().copied().collect();
    for &(at, extent, along_x) in ploughed {
        let (turned, _) = image_of(symmetry, size, at, extent, 0);
        assert!(
            plots.contains(&(turned, extent, along_x)),
            "{symmetry:?}: the plot at {at:?} has no image"
        );
    }
}

/// Bare grass with a construction centre in two places that are each other's mirror.
fn mirrored_meadow(symmetry: Symmetry, side: i32) -> (Ground, Vec<Object>) {
    let (ground, mut objects) = meadow(side);
    objects[1] = match symmetry {
        Symmetry::MirrorNorthSouth => Object {
            x: 20,
            y: side - 24,
            ..objects[1]
        },
        Symmetry::MirrorWestEast => Object {
            x: side - 24,
            y: 20,
            ..objects[1]
        },
        _ => objects[1],
    };
    (ground, objects)
}

#[test]
fn a_mirrored_map_has_mirrored_props() {
    let rules = Rules::from_ron(&text()).unwrap();
    for symmetry in [Symmetry::MirrorNorthSouth, Symmetry::MirrorWestEast] {
        let (ground, objects) = mirrored_meadow(symmetry, 128);
        let by_hand = vec![
            ByHand::Farm((20, 46), false),
            ByHand::Field((48, 30), (12, 9)),
            ByHand::Wood((80, 40), 6, "pine".to_owned()),
            // Across the axis of one of the mirrors: left out there, placed for the other.
            ByHand::Field((58, 60), (12, 9)),
        ];
        let map = rule(symmetry, 1000, by_hand);
        let done = Scatter::new(&rules, &map, ground, objects).unwrap().run();
        let kinds: BTreeSet<&str> = done.props.iter().map(|p| p.kind.as_str()).collect();
        for kind in ["house_large", "house_small", "fence", "hedge", "pine"] {
            assert!(kinds.contains(kind), "{symmetry:?}: no {kind}");
        }
        assert!(done.props.len() > 300, "{symmetry:?}: {}", done.props.len());
        assert!(!done.ploughed.is_empty(), "{symmetry:?}: no plot");
        check_images(symmetry, (128, 128), &done.props, &done.ploughed);
        // The field across the middle is skipped only where the mirror lays its image across it: the image of
        // (58, 60), 12 x 9, is at (58, 59) north to south and at (58, 60), itself, west to east.
        let across = done
            .groups
            .iter()
            .any(|g| g.0.starts_with("field at (58, 60)"));
        assert_eq!(across, symmetry == Symmetry::MirrorWestEast, "{symmetry:?}");
    }
}

#[test]
fn a_mirror_is_refused_for_terrain_that_does_not_have_it() {
    let rules = Rules::from_ron(&text()).unwrap();
    for symmetry in [Symmetry::MirrorNorthSouth, Symmetry::MirrorWestEast] {
        let (mut ground, objects) = mirrored_meadow(symmetry, 64);
        // One rock cell, off the other mirror's axis too.
        ground.names[10 * 64 + 5] = "rock".to_owned();
        let map = rule(symmetry, 0, Vec::new());
        let e = Scatter::new(&rules, &map, ground, objects).err().unwrap();
        assert!(e.contains(&format!("symmetry: {symmetry:?}")), "{e}");
        assert!(e.contains("mirror"), "{e}");
    }
}

/// The ridge map is mirrored north to south. Props are placed on its terrain here and nothing is written.
#[test]
fn m4_takes_mirrored_props() {
    let rules = Rules::from_ron(&text()).unwrap();
    let ground = Ground::of(&Map::load(&assets().join("maps/m4")).unwrap()).unwrap();
    let objects = objects_of(&assets(), &["m4_duel".to_owned()]).unwrap();
    let run = |symmetry| {
        let map = rule(symmetry, 1000, Vec::new());
        Scatter::new(&rules, &map, ground.clone(), objects.clone())
            .map(Scatter::run)
            .map(|done| (done.props, done.ploughed))
    };
    for refused in [Symmetry::HalfTurn, Symmetry::MirrorWestEast] {
        assert!(run(refused).is_err(), "{refused:?}");
    }
    let (props, ploughed) = run(Symmetry::MirrorNorthSouth).unwrap();
    assert!(props.len() > 500, "{}", props.len());
    let size = (ground.w, ground.h);
    check_images(Symmetry::MirrorNorthSouth, size, &props, &ploughed);
    for p in &props {
        assert_eq!(
            ground.names[(p.y * ground.w + p.x) as usize],
            "grass",
            "{p:?}"
        );
    }
}
