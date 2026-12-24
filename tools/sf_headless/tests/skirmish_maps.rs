//! The skirmish maps of `gen_skirmish_maps` (WP15.1b-1, `docs/rules/maps.md`), table-driven over its
//! registry: the committed files are what the generator draws, every map is symmetric cell by cell, its layout is
//! pinned, the start sites reach each other (on foot, on wheels, on tracks, over each crossing alone and with a
//! vehicle wider than any in the game), all ore is reachable, the bases are open, there is no dead corner, the
//! match files name the right cells, the routes of the large maps are broad, the river of `m7` is a ship's way,
//! and a short AI game on each duel runs deterministically.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::mission::{Controller, MissionDef};
use sf_data::movement::MovementCosts;
use sf_data::production::ProductionSettings;
use sf_data::terrain::TerrainTypes;
use sf_data::units::Faction;
use sf_headless::tournament::{Ending, STALEMATE_WINDOW, load_setup, play_game, prepare};
use sf_sim::{Cell, Command, Kind, PlayerId};

#[allow(dead_code)]
#[path = "../examples/gen_skirmish_maps/main.rs"]
mod maps;

use maps::{Layout, MAPS, Rect, Symmetry};

/// The literals of one map. A change to a layout or to a match file shows here.
struct Pins {
    name: &'static str,
    size: (u32, u32),
    /// The smallest and largest side this kind of map may have: m3 to m5 are the small ones, m6 and m7 the
    /// large ones (WP15.1d).
    sides: (u32, u32),
    symmetry: Symmetry,
    /// Cells of grass, road, water, rock, ore and bridge.
    counts: [usize; 6],
    /// FNV-1a (64 bit) over the terrain ids row by row: the counts alone stay the same when a field moves.
    digest: u64,
    /// The construction centres of player 0 and player 1.
    centres: [(u32, u32); 2],
    crossings: &'static [&'static str],
}

/// The sides of the maps of WP15.1b-1.
const SMALL: (u32, u32) = (96, 144);

/// The sides of the large maps of WP15.1d.
const LARGE: (u32, u32) = (224, 256);

const PINS: &[Pins] = &[
    Pins {
        name: "m3",
        size: (96, 96),
        sides: SMALL,
        symmetry: Symmetry::Rot,
        counts: [8484, 370, 0, 96, 266, 0],
        digest: 0x0774_6b58_804c_a7cf,
        centres: [(18, 80), (74, 12)],
        crossings: &[],
    },
    Pins {
        name: "m4",
        size: (96, 96),
        sides: SMALL,
        symmetry: Symmetry::MirrorY,
        counts: [8102, 128, 0, 696, 290, 0],
        digest: 0x8ed8_d879_e789_cdc5,
        centres: [(46, 80), (46, 12)],
        crossings: &["west", "centre", "east"],
    },
    Pins {
        name: "m5",
        size: (112, 112),
        sides: SMALL,
        symmetry: Symmetry::Rot,
        counts: [9286, 164, 2552, 64, 298, 180],
        digest: 0x563f_f2cc_a770_8a41,
        centres: [(20, 88), (88, 20)],
        crossings: &["west", "east", "island"],
    },
    Pins {
        name: "m6",
        size: (224, 224),
        sides: LARGE,
        symmetry: Symmetry::Rot,
        counts: [44448, 2012, 0, 2442, 1274, 0],
        digest: 0x10ca_853d_118e_b17b,
        centres: [(48, 172), (172, 48)],
        crossings: &["centre", "north-west", "south-east"],
    },
    Pins {
        name: "m7",
        size: (224, 224),
        sides: LARGE,
        symmetry: Symmetry::Rot,
        counts: [38328, 2098, 7094, 632, 1218, 806],
        digest: 0x8fa1_09c1_41b4_58f5,
        centres: [(56, 160), (164, 60)],
        crossings: &["west", "west island", "east island", "east"],
    },
];

fn pins(name: &str) -> &'static Pins {
    PINS.iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("{name} has no pinned layout in PINS"))
}

/// The steps within which every ground cell lies of a start, an ore field or a crossing.
const REACH_STEPS: u32 = 45;

/// The most steps from a start to the nearest ore cell of each of its own fields.
const OWN_ORE_STEPS: u32 = 24;

/// Terrain ids, pinned in `the_layouts_are_pinned`.
const GRASS: u8 = 0;
const WATER: u8 = 2;
const ROCK: u8 = 3;
const ORE: u8 = 4;
const BRIDGE: u8 = 5;

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The committed map with its layout.
struct Ground {
    l: Layout,
    ids: Vec<u8>,
}

impl Ground {
    fn load(name: &str) -> Ground {
        let map = Map::load(&assets().join("maps").join(name)).unwrap();
        let l = maps::layout(name);
        assert_eq!(map.size_in_cells(), (l.w, l.h), "{name}");
        let ids = map.terrain().unwrap().ids().to_vec();
        Ground { l, ids }
    }

    fn at(&self, x: u32, y: u32) -> u8 {
        self.ids[(y * self.l.w + x) as usize]
    }

    fn cells(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..self.l.h).flat_map(move |y| (0..self.l.w).map(move |x| (x, y)))
    }

    /// One flag per cell: what `class` (a name of `unit_classes.ron`) can enter, with the cells of `closed`
    /// taken out.
    fn open(&self, class: &str, closed: &[Rect]) -> Vec<bool> {
        let table = MovementCosts::embedded();
        let class = table.class_by_name(class).unwrap();
        self.cells()
            .map(|(x, y)| {
                class
                    .cost_on(self.at(x, y))
                    .is_some_and(|c| c.is_passable())
                    && !closed.iter().any(|r| r.contains(x, y))
            })
            .collect()
    }

    /// The cells round which the whole `n` x `n` block (`n` odd) is open: where the middle of a body that
    /// wide can be.
    fn eroded(&self, open: &[bool], n: u32) -> Vec<bool> {
        let r = n / 2;
        self.cells()
            .map(|(x, y)| {
                x >= r
                    && y >= r
                    && x + r < self.l.w
                    && y + r < self.l.h
                    && (y - r..=y + r)
                        .all(|j| (x - r..=x + r).all(|i| open[(j * self.l.w + i) as usize]))
            })
            .collect()
    }

    /// Steps (4-connected) from the nearest of `from` to every cell of `open`; `u32::MAX` where none leads.
    fn steps(&self, open: &[bool], from: &[(u32, u32)]) -> Vec<u32> {
        let (w, h) = (self.l.w, self.l.h);
        let mut steps = vec![u32::MAX; (w * h) as usize];
        let mut queue = VecDeque::new();
        for &(x, y) in from {
            let i = (y * w + x) as usize;
            if open[i] && steps[i] == u32::MAX {
                steps[i] = 0;
                queue.push_back((x, y));
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            let d = steps[(y * w + x) as usize];
            let next = [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ];
            for (nx, ny) in next {
                if nx < w && ny < h {
                    let i = (ny * w + nx) as usize;
                    if open[i] && steps[i] == u32::MAX {
                        steps[i] = d + 1;
                        queue.push_back((nx, ny));
                    }
                }
            }
        }
        steps
    }

    /// The cell of a centre's 4 x 4 footprint from which the walks start.
    fn start(&self, anchor: (u32, u32)) -> (u32, u32) {
        (anchor.0 + 1, anchor.1 + 1)
    }

    /// The closings to walk with: none, and every crossing alone (all others closed).
    fn closings(&self) -> Vec<(String, Vec<Rect>)> {
        let mut out = vec![("all open".to_string(), Vec::new())];
        for alone in &self.l.crossings {
            let closed = self
                .l
                .crossings
                .iter()
                .filter(|c| c.name != alone.name)
                .map(|c| c.rect)
                .collect();
            out.push((format!("{} alone", alone.name), closed));
        }
        out
    }
}

/// The ragged mass of `draw.rs` that no map of this generator uses yet: it is symmetric, keeps its core, reaches no
/// farther than its roughness allows, has a ragged edge and is the same on every run.
#[test]
fn a_ragged_mass_is_symmetric_ragged_and_repeatable() {
    let rough = maps::Rough {
        lobes: 2,
        period: 5,
        grain: 150,
    };
    let draw = |seed| {
        let mut canvas = maps::Canvas::new(64, 64, Symmetry::Rot);
        canvas.ragged(Rect::new(10, 10, 33, 21), 3, canvas.rock, seed, rough);
        let rock = canvas.rock;
        (0..64 * 64)
            .map(|i| canvas.get(i % 64, i / 64) == rock)
            .collect::<Vec<bool>>()
    };
    let mass = draw(7);
    assert_eq!(mass, draw(7));
    assert_ne!(mass, draw(8));
    let at = |x: u32, y: u32| mass[(y * 64 + x) as usize];
    for y in 0..64 {
        for x in 0..64 {
            assert_eq!(at(x, y), at(63 - x, 63 - y), "({x}, {y})");
            let near = |r: Rect| r.contains(x, y);
            let (core, reach) = (Rect::new(14, 13, 29, 18), Rect::new(7, 7, 36, 24));
            let image = |r: Rect| r.image(Symmetry::Rot, 64, 64);
            if near(core) || near(image(core)) {
                assert!(at(x, y), "core ({x}, {y})");
            }
            if at(x, y) {
                assert!(near(reach) || near(image(reach)), "far ({x}, {y})");
            }
        }
    }
    // The northern edge is not one straight line.
    let tops: std::collections::BTreeSet<u32> = (13..31)
        .map(|x| (0..32).find(|&y| at(x, y)).unwrap())
        .collect();
    assert!(tops.len() >= 3, "{tops:?}");
}

/// A road one cell wide, bent or along points at any angle, has no diagonal gap: it is one piece by the four
/// neighbours.
#[test]
fn a_road_one_cell_wide_is_in_one_piece() {
    let mut bent = maps::Canvas::new(64, 64, Symmetry::Rot);
    bent.bent_road(true, (2, 60), 12, 1, 3, 2, 5);
    let mut pointed = maps::Canvas::new(64, 64, Symmetry::Rot);
    pointed.path_road(&[(2, 4), (30, 14), (36, 28), (60, 30)], 1, 3, 5);
    for (what, canvas, from) in [("bent_road", bent, (2, 12)), ("path_road", pointed, (2, 4))] {
        let road = canvas.road;
        // The road itself, without its half turn.
        let cells: Vec<(u32, u32)> = (0..32)
            .flat_map(|y| (0..64).map(move |x| (x, y)))
            .filter(|&(x, y)| canvas.get(x, y) == road)
            .collect();
        assert!(cells.len() > 58, "{what}: {} cells", cells.len());
        assert!(cells.contains(&from), "{what}");
        let mut seen = vec![from];
        let mut at = 0;
        while at < seen.len() {
            let (x, y) = seen[at];
            at += 1;
            for &(nx, ny) in &cells {
                if nx.abs_diff(x) + ny.abs_diff(y) == 1 && !seen.contains(&(nx, ny)) {
                    seen.push((nx, ny));
                }
            }
        }
        assert_eq!(seen.len(), cells.len(), "{what}: the road breaks");
        // It bends: the road is not one straight line.
        assert!(cells.iter().any(|c| c.1 != from.1), "{what}");
    }
}

#[test]
fn every_map_of_the_registry_is_pinned() {
    let pinned: Vec<&str> = PINS.iter().map(|p| p.name).collect();
    assert_eq!(pinned, MAPS);
}

#[test]
fn the_committed_maps_are_what_the_generator_draws() {
    for name in MAPS {
        let committed = Map::load(&assets().join("maps").join(name)).unwrap();
        let drawn = maps::draw(name);
        assert_eq!(
            committed.size_in_cells(),
            drawn.size_in_cells(),
            "{name}: size"
        );
        assert_eq!(
            committed.terrain().unwrap().ids(),
            drawn.terrain().unwrap().ids(),
            "{name}: re-run: cargo run -p sf_headless --example gen_skirmish_maps -- {name} assets/maps/{name}"
        );
        assert!(
            committed == drawn,
            "{name}: heights, materials or map.ron differ from the generator; re-run it"
        );
    }
}

#[test]
fn every_cell_equals_its_image() {
    for name in MAPS {
        let g = Ground::load(name);
        assert_eq!(g.l.symmetry, pins(name).symmetry, "{name}");
        for (x, y) in g.cells() {
            let (mx, my) = g.l.symmetry.image(g.l.w, g.l.h, (x, y));
            assert_eq!(
                g.at(x, y),
                g.at(mx, my),
                "{name}: cell ({x}, {y}) and its image"
            );
        }
        assert_eq!(
            g.l.centre_b,
            Layout::centre_image(g.l.symmetry, g.l.w, g.l.h, g.l.centre_a),
            "{name}: the centres are images"
        );
        for d in &g.l.contested_ore {
            assert!(
                g.l.contested_ore
                    .contains(&d.image(g.l.symmetry, g.l.w, g.l.h)),
                "{name}: the image of a contested field"
            );
        }
        for c in &g.l.crossings {
            let image = c.rect.image(g.l.symmetry, g.l.w, g.l.h);
            assert!(
                g.l.crossings.iter().any(|d| d.rect == image),
                "{name}: the image of crossing {}",
                c.name
            );
        }
    }
}

#[test]
fn the_layouts_are_pinned() {
    let types = TerrainTypes::embedded();
    let id = |n: &str| types.id_of(n).unwrap();
    assert_eq!(
        [
            id("grass"),
            id("road"),
            id("water"),
            id("rock"),
            id("ore"),
            id("bridge")
        ],
        [0, 1, 2, 3, 4, 5]
    );
    for name in MAPS {
        let g = Ground::load(name);
        let p = pins(name);
        assert_eq!((g.l.w, g.l.h), p.size, "{name}: size");
        let sides = p.sides.0..=p.sides.1;
        assert!(
            sides.contains(&g.l.w) && sides.contains(&g.l.h),
            "{name}: size in range"
        );
        assert_eq!((g.l.w % 8, g.l.h % 8), (0, 0), "{name}: whole chunks");
        let counts: [usize; 6] =
            std::array::from_fn(|t| g.ids.iter().filter(|&&i| usize::from(i) == t).count());
        assert_eq!(counts, p.counts, "{name}: grass road water rock ore bridge");
        assert_eq!(counts.iter().sum::<usize>(), g.ids.len(), "{name}");
        let digest = g.ids.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &i| {
            (h ^ u64::from(i)).wrapping_mul(0x0100_0000_01b3)
        });
        assert_eq!(digest, p.digest, "{name}: digest 0x{digest:016x}");
        assert_eq!([g.l.centre_a, g.l.centre_b], p.centres, "{name}: centres");
        let names: Vec<&str> = g.l.crossings.iter().map(|c| c.name).collect();
        assert_eq!(names, p.crossings, "{name}: crossings");
    }
}

/// What a change of the outlines must not touch: per map these rectangles and their images, with the digest
/// (FNV-1a over the terrain ids of their cells in row order) of the cells as they were before the outlines
/// were drawn (WP15.1b-1). The rectangles are the construction centres with 3 cells round them, the passes of
/// `m4`, and for `m5` each bridge road with 3 cells round it and a quay by each base where a shipyard can
/// stand, with the water in its exit radius (the image of the quay of one base is the quay of the other), and a
/// piece of the western coast whose image serves the eastern shipyard places of base B.
/// `m6` and `m7` (WP15.1d) had natural outlines from the start; for them these are the centres with 3 cells round
/// them and the crossing rectangles, and the digests are those of the committed cells.
const PROTECTED: &[(&str, &[Rect], u64)] = &[
    ("m3", &[Rect::new(15, 77, 24, 86)], 0x3702_7190_f725_c8c5),
    (
        "m4",
        &[
            Rect::new(43, 77, 52, 86),
            Rect::new(16, 44, 22, 51),
            Rect::new(44, 44, 51, 51),
            Rect::new(73, 44, 79, 51),
        ],
        0xbbc2_0981_087b_39a5,
    ),
    (
        "m5",
        &[
            Rect::new(17, 85, 26, 94),
            Rect::new(27, 46, 38, 65),
            Rect::new(50, 35, 61, 76),
            Rect::new(9, 97, 32, 108),
            Rect::new(5, 79, 8, 84),
        ],
        0xd656_37b1_f043_3925,
    ),
    (
        "m6",
        &[
            Rect::new(45, 169, 54, 178),
            Rect::new(96, 96, 127, 127),
            Rect::new(0, 0, 46, 46),
        ],
        0x831e_de93_13b0_ac27,
    ),
    (
        "m7",
        &[
            Rect::new(53, 157, 62, 166),
            Rect::new(50, 98, 57, 125),
            Rect::new(80, 84, 87, 139),
        ],
        0xb310_6fb1_f870_4cf5,
    ),
];

#[test]
fn the_protected_cells_are_as_before_the_outlines() {
    assert_eq!(PROTECTED.iter().map(|p| p.0).collect::<Vec<_>>(), MAPS);
    for &(name, rects, want) in PROTECTED {
        let g = Ground::load(name);
        let all: Vec<Rect> = rects
            .iter()
            .flat_map(|r| [*r, r.image(g.l.symmetry, g.l.w, g.l.h)])
            .collect();
        let held = |x, y| all.iter().any(|r| r.contains(x, y));
        // The starts and every crossing are among them, and so is every bridge.
        for centre in [g.l.centre_a, g.l.centre_b] {
            for (x, y) in g.cells().filter(|&(x, y)| {
                x + 3 >= centre.0 && x <= centre.0 + 6 && y + 3 >= centre.1 && y <= centre.1 + 6
            }) {
                assert!(held(x, y), "{name}: ({x}, {y}) by a start");
            }
        }
        for (x, y) in g.cells() {
            if g.at(x, y) == BRIDGE || g.l.crossings.iter().any(|c| c.rect.contains(x, y)) {
                assert!(held(x, y), "{name}: ({x}, {y}) of a crossing");
            }
        }
        let digest = g
            .cells()
            .filter(|&(x, y)| held(x, y))
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, (x, y)| {
                (h ^ u64::from(g.at(x, y))).wrapping_mul(0x0100_0000_01b3)
            });
        assert_eq!(digest, want, "{name}: digest 0x{digest:016x}");
    }
}

#[test]
fn the_start_sites_reach_each_other_over_every_crossing_alone() {
    for name in MAPS {
        let g = Ground::load(name);
        let (a, b) = (g.start(g.l.centre_a), g.start(g.l.centre_b));
        for class in ["foot", "wheeled", "tracked"] {
            for (what, closed) in g.closings() {
                let open = g.open(class, &closed);
                for (from, to) in [(a, b), (b, a)] {
                    let to = (to.1 * g.l.w + to.0) as usize;
                    assert_ne!(
                        g.steps(&open, &[from])[to],
                        u32::MAX,
                        "{name}: {class}, {what}"
                    );
                }
            }
            // The control: the crossings are all the ways there are, so closing them cuts the map. A map with
            // no crossings (open ground) has nothing to cut.
            if !g.l.crossings.is_empty() {
                let all: Vec<Rect> = g.l.crossings.iter().map(|c| c.rect).collect();
                let open = g.open(class, &all);
                assert_eq!(
                    g.steps(&open, &[a])[(b.1 * g.l.w + b.0) as usize],
                    u32::MAX,
                    "{name}: {class}: no way with every crossing closed"
                );
            }
        }
    }
}

/// The widest body is the harvester at 2.2 cells; the walks here are of a body five cells wide.
#[test]
fn a_wide_vehicle_takes_every_route_and_no_ground_is_a_sliver() {
    for name in MAPS {
        let g = Ground::load(name);
        let open = g.open("tracked", &[]);
        // Every ground cell lies in a fully passable 3 x 3 block.
        let three = g.eroded(&open, 3);
        for (x, y) in g.cells() {
            if !open[(y * g.l.w + x) as usize] {
                continue;
            }
            let held = (x.saturating_sub(1)..=(x + 1).min(g.l.w - 1)).any(|i| {
                (y.saturating_sub(1)..=(y + 1).min(g.l.h - 1))
                    .any(|j| three[(j * g.l.w + i) as usize])
            });
            assert!(held, "{name}: ground cell ({x}, {y}) is a sliver");
        }
        // Where the middle of a 5 x 5 body can be is one piece, and it holds both starts over every crossing
        // alone.
        let (a, b) = (g.start(g.l.centre_a), g.start(g.l.centre_b));
        let five = g.eroded(&open, 5);
        let from_a = g.steps(&five, &[a]);
        for (x, y) in g.cells() {
            let i = (y * g.l.w + x) as usize;
            assert!(
                !five[i] || from_a[i] != u32::MAX,
                "{name}: a 5 x 5 body at ({x}, {y}) is cut off"
            );
        }
        for (what, closed) in g.closings() {
            let five = g.eroded(&g.open("tracked", &closed), 5);
            let to = (b.1 * g.l.w + b.0) as usize;
            assert_ne!(g.steps(&five, &[a])[to], u32::MAX, "{name}: 5 x 5, {what}");
        }
    }
}

#[test]
fn every_ore_field_is_reachable_from_both_starts() {
    for name in MAPS {
        let g = Ground::load(name);
        let open = g.open("tracked", &[]);
        for centre in [g.l.centre_a, g.l.centre_b] {
            let steps = g.steps(&open, &[g.start(centre)]);
            let mut ore = 0;
            for (x, y) in g.cells() {
                if g.at(x, y) == ORE {
                    ore += 1;
                    assert_ne!(
                        steps[(y * g.l.w + x) as usize],
                        u32::MAX,
                        "{name}: ore at ({x}, {y})"
                    );
                }
            }
            assert!(ore > 0, "{name}: there is ore");
        }
        // Two fields by each base and at least one contested one, each with ore in it.
        assert_eq!(g.l.own_ore.len(), 2, "{name}: two own fields");
        assert!(!g.l.contested_ore.is_empty(), "{name}: a contested field");
        let images =
            g.l.own_ore
                .iter()
                .map(|d| d.image(g.l.symmetry, g.l.w, g.l.h));
        for d in g.l.own_ore.iter().copied().chain(images) {
            let cells = g
                .cells()
                .filter(|&(x, y)| d.contains(x, y) && g.at(x, y) == ORE)
                .count();
            assert!(cells >= 20, "{name}: field {d:?} has {cells} ore cells");
        }
        // An own field is near its own start and nearer to it than to the other one.
        let open = g.open("tracked", &[]);
        let near = g.steps(&open, &[g.start(g.l.centre_a)]);
        let far = g.steps(&open, &[g.start(g.l.centre_b)]);
        for d in &g.l.own_ore {
            let least = |steps: &[u32]| {
                g.cells()
                    .filter(|&(x, y)| d.contains(x, y) && g.at(x, y) == ORE)
                    .map(|(x, y)| steps[(y * g.l.w + x) as usize])
                    .min()
                    .unwrap()
            };
            let (own, other) = (least(&near), least(&far));
            assert!(
                own <= OWN_ORE_STEPS && own < other,
                "{name}: own field {d:?} is {own} steps from its start, {other} from the other"
            );
        }
        for d in &g.l.contested_ore {
            let cells = g
                .cells()
                .filter(|&(x, y)| d.contains(x, y) && g.at(x, y) == ORE)
                .count();
            assert!(cells >= 20, "{name}: field {d:?} has {cells} ore cells");
        }
    }
}

#[test]
fn both_base_rectangles_are_open() {
    for name in MAPS {
        let g = Ground::load(name);
        let a = g.l.base_a;
        assert!(
            a.x1 - a.x0 + 1 >= 30 && a.y1 - a.y0 + 1 >= 30,
            "{name}: room for a base"
        );
        for base in [a, a.image(g.l.symmetry, g.l.w, g.l.h)] {
            for (x, y) in g.cells().filter(|&(x, y)| base.contains(x, y)) {
                assert!(
                    !matches!(g.at(x, y), WATER | ROCK),
                    "{name}: rock or water at ({x}, {y}) in a base"
                );
            }
        }
    }
}

#[test]
fn there_is_no_dead_corner() {
    for name in MAPS {
        let g = Ground::load(name);
        let mut from = vec![g.start(g.l.centre_a), g.start(g.l.centre_b)];
        from.extend(g.cells().filter(|&(x, y)| {
            g.at(x, y) == ORE || g.l.crossings.iter().any(|c| c.rect.contains(x, y))
        }));
        let open = g.open("tracked", &[]);
        let steps = g.steps(&open, &from);
        for (x, y) in g.cells() {
            let i = (y * g.l.w + x) as usize;
            assert!(
                !open[i] || steps[i] <= REACH_STEPS,
                "{name}: ({x}, {y}) is {} steps from anything",
                steps[i]
            );
        }
    }
}

#[test]
fn the_match_files_put_the_right_player_on_the_right_site() {
    for name in MAPS {
        let g = Ground::load(name);
        for (suffix, ai_seats) in [("ai", vec![1u8]), ("duel", vec![0, 1])] {
            let file = format!("{name}_{suffix}");
            let text =
                std::fs::read_to_string(assets().join(format!("matches/{file}.ron"))).unwrap();
            let def = MissionDef::from_ron(&text).unwrap();
            assert_eq!((def.name.as_str(), def.map.as_str()), (file.as_str(), name));
            assert_eq!(def.players.len(), 2, "{file}");
            for (i, (player, cell)) in def.players.iter().zip(pins(name).centres).enumerate() {
                assert_eq!(usize::from(player.id), i, "{file}: player order");
                assert_eq!(player.credits, 4000, "{file}");
                assert_eq!(player.objects.len(), 1, "{file}");
                assert_eq!(player.objects[0].role, "construction_center", "{file}");
                assert_eq!(player.objects[0].cell, cell, "{file} player {i}");
                for dy in 0..4 {
                    for dx in 0..4 {
                        assert_eq!(
                            g.at(cell.0 + dx, cell.1 + dy),
                            GRASS,
                            "{file}: grass under the centre"
                        );
                    }
                }
            }
            let factions: Vec<_> = def.players.iter().map(|p| p.faction).collect();
            assert_eq!(factions, [Faction::Meridian, Faction::Veyran], "{file}");
            let ai: Vec<u8> = def
                .players
                .iter()
                .filter(
                    |p| matches!(&p.controller, Controller::Ai { profile } if profile == "normal"),
                )
                .map(|p| p.id)
                .collect();
            assert_eq!(ai, ai_seats, "{file}: the computer seats");
        }
    }
}

/// The sea and every arm of the river are one water, vessels have bridges to pass under, and each start can have a
/// shipyard by the game's own placement rule, with water within the exit radius where its vessels appear.
/// `buildings`: per player the anchors of the power plant, refinery and factory a shipyard needs; `keep`: per player
/// the lowest cells that must stay shipyard places. Returns how many places each player has.
fn one_water_and_shipyards(
    name: &str,
    buildings: [[(u32, u32); 3]; 2],
    keep: [&[Rect]; 2],
) -> [usize; 2] {
    let g = Ground::load(name);
    let water = g.open("water", &[]);
    let first = g
        .cells()
        .find(|&(x, y)| water[(y * g.l.w + x) as usize])
        .unwrap();
    let steps = g.steps(&water, &[first]);
    for (x, y) in g.cells() {
        let i = (y * g.l.w + x) as usize;
        assert!(
            !water[i] || steps[i] != u32::MAX,
            "water at ({x}, {y}) is cut off"
        );
    }
    let bridges = g.ids.iter().filter(|&&i| i == BRIDGE).count();
    assert!(bridges > 0, "vessels have bridges to pass under");

    // The kinds of `unit_defs.ron`: power plant 1, refinery 2, vehicle factory 4, shipyard 8.
    let (shipyard, radius) = (
        Kind(8),
        u32::from(ProductionSettings::embedded().exit_radius),
    );
    assert_eq!(radius, 4);
    let setup = load_setup(
        &assets(),
        &assets().join(format!("matches/{name}_duel.ron")),
    )
    .unwrap();
    let mut world = prepare(&setup, [Faction::Meridian, Faction::Veyran], 1, 2)
        .unwrap()
        .world;
    // The buildings a shipyard needs.
    for (owner, anchors) in [(0u8, buildings[0]), (1, buildings[1])] {
        for (kind, (x, y)) in [1, 2, 4].into_iter().zip(anchors) {
            let command = Command::PlaceStructure {
                kind: Kind(kind),
                cell: Cell::new(x, y),
                owner: PlayerId(owner),
            };
            world
                .schedule(world.tick(), PlayerId(owner), command)
                .unwrap();
        }
    }
    world.step();
    let mut places = [0, 0];
    for (player, keep) in [PlayerId(0), PlayerId(1)].into_iter().zip(keep) {
        let is_site = |x: u32, y: u32| {
            let p = world.preview_placement(shipyard, Cell::new(x, y), player);
            p.verdict.is_ok()
                && p.exit.is_some_and(|e| {
                    g.cells().any(|(i, j)| {
                        water[(j * g.l.w + i) as usize]
                            && i.abs_diff(e.cell.x) <= radius
                            && j.abs_diff(e.cell.y) <= radius
                    })
                })
        };
        for (x, y) in g.cells() {
            if is_site(x, y) {
                places[usize::from(player.0)] += 1;
            }
            if keep.iter().any(|r| r.contains(x, y)) {
                assert!(
                    is_site(x, y),
                    "player {}: the shipyard site ({x}, {y}) is gone",
                    player.0
                );
            }
        }
    }
    places
}

#[test]
fn m5_has_one_water_and_room_for_a_shipyard_by_each_base() {
    // On grass north of centre A and south of centre B (clear of the sea). The kept places are the lowest cells of
    // every place there was before the outlines (WP15.1b-1): none of them may go.
    let places = one_water_and_shipyards(
        "m5",
        [
            [(22, 78), (26, 78), (31, 78)],
            [(80, 30), (84, 30), (89, 30)],
        ],
        [
            &[Rect::new(8, 98, 32, 99)],
            &[Rect::new(76, 8, 100, 9), Rect::new(96, 10, 100, 32)],
        ],
    );
    assert!(places.iter().all(|&n| n > 0), "{places:?}");
}

/// The cells from which an `n` x `n` block of `open` cells reaches up and to the right: where a body that wide can
/// stand (`n` may be even, unlike [`Ground::eroded`]).
fn blocks(g: &Ground, open: &[bool], n: u32) -> Vec<bool> {
    g.cells()
        .map(|(x, y)| {
            x + n <= g.l.w
                && y + n <= g.l.h
                && (y..y + n).all(|j| (x..x + n).all(|i| open[(j * g.l.w + i) as usize]))
        })
        .collect()
}

/// The block positions of `blocks` that lie wholly inside `r`.
fn inside(r: Rect, n: u32) -> impl Iterator<Item = (u32, u32)> {
    (r.y0..=r.y1 + 1 - n).flat_map(move |y| (r.x0..=r.x1 + 1 - n).map(move |x| (x, y)))
}

/// Whether a walk over `open` leads from the cells `from` to any of the cells `to`.
fn reaches(
    g: &Ground,
    open: &[bool],
    from: Vec<(u32, u32)>,
    to: impl Iterator<Item = (u32, u32)>,
) -> bool {
    let steps = g.steps(open, &from);
    let mut to = to;
    to.any(|(x, y)| steps[(y * g.l.w + x) as usize] != u32::MAX)
}

/// Each route of `m6` is broad: a body 12 cells wide gets from one base to the other over it alone. Each bridge of
/// `m7` is at least 6 cells wide: a body 6 cells wide crosses over it alone.
#[test]
fn every_route_of_the_large_maps_is_broad() {
    for (name, width, routes) in [("m6", 12, 3), ("m7", 6, 4)] {
        let g = Ground::load(name);
        assert_eq!(g.l.crossings.len(), routes, "{name}");
        for (what, closed) in g.closings() {
            let open = blocks(&g, &g.open("tracked", &closed), width);
            let a = g.l.base_a;
            let b = a.image(g.l.symmetry, g.l.w, g.l.h);
            assert!(
                reaches(&g, &open, inside(a, width).collect(), inside(b, width)),
                "{name}: {width} cells wide, {what}"
            );
        }
    }
}

/// The narrowest a channel of `m7` may be outside the bridges.
const CHANNEL: u32 = 8;

/// The river of `m7` is a ship's way: a body [`CHANNEL`] cells wide on water (bridges are passed under) gets from
/// the western edge to the eastern one, past each island on its northern and on its southern side, and down each arm
/// to the base it serves.
#[test]
fn m7_has_a_channel_past_both_sides_of_each_island_and_to_each_base() {
    let g = Ground::load("m7");
    let water: Vec<bool> = g
        .cells()
        .map(|(x, y)| matches!(g.at(x, y), WATER | BRIDGE))
        .collect();
    let mid = g.l.h / 2;
    let island: Vec<Rect> = ["west island", "east island"]
        .iter()
        .map(|n| g.l.crossings.iter().find(|c| c.name == *n).unwrap().rect)
        .collect();
    let edge = |x: u32| (0..g.l.h - CHANNEL).map(move |y| (x, y));
    // What a ship may not use: nothing, or one side of one island.
    let mut shut: Vec<(String, Vec<Rect>)> = vec![("all open".to_string(), Vec::new())];
    for r in &island {
        let (x0, x1) = (r.x0 - 2, r.x1 + 2);
        shut.push((
            format!("north of {x0} shut"),
            vec![Rect::new(x0, 0, x1, mid - 1)],
        ));
        shut.push((
            format!("south of {x0} shut"),
            vec![Rect::new(x0, mid, x1, g.l.h - 1)],
        ));
    }
    for (what, closed) in shut {
        let open: Vec<bool> = g
            .cells()
            .map(|(x, y)| {
                water[(y * g.l.w + x) as usize] && !closed.iter().any(|r| r.contains(x, y))
            })
            .collect();
        let ships = blocks(&g, &open, CHANNEL);
        assert!(
            reaches(&g, &ships, edge(0).collect(), edge(g.l.w - CHANNEL)),
            "a channel from west to east, {what}"
        );
    }
    // And down the arm to each base: the channel reaches within a shipyard's distance of the centre.
    let ships = blocks(&g, &water, CHANNEL);
    let (ax, ay) = g.l.centre_a;
    let arm = Rect::new(ax - 26, ay - 6, ax - 10, ay + 9);
    for (end, what) in [
        (arm, "the arm of base A"),
        (arm.image(g.l.symmetry, g.l.w, g.l.h), "the arm of base B"),
    ] {
        assert!(
            reaches(&g, &ships, edge(0).collect(), inside(end, CHANNEL)),
            "{what}"
        );
    }
}

/// The two island routes of `m7` go over an island: two bridges with land between them.
#[test]
fn m7_has_two_crossings_over_an_island() {
    let g = Ground::load("m7");
    for name in ["west island", "east island"] {
        let r = g.l.crossings.iter().find(|c| c.name == name).unwrap().rect;
        // Down the middle of the route: the number of bridges met.
        let x = (r.x0 + r.x1) / 2;
        let mut bridges = 0;
        for y in r.y0..=r.y1 {
            if g.at(x, y) == BRIDGE && g.at(x, y - 1) != BRIDGE {
                bridges += 1;
            }
        }
        assert_eq!(bridges, 2, "{name}");
    }
}

#[test]
fn m7_has_one_water_and_room_for_a_shipyard_by_each_base() {
    let (a, b) = (maps::layout("m7").centre_a, maps::layout("m7").centre_b);
    // On grass east of centre A and west of centre B, away from the arms.
    let places = one_water_and_shipyards(
        "m7",
        [
            [(a.0 + 5, a.1), (a.0 + 9, a.1), (a.0 + 5, a.1 - 5)],
            [(b.0 - 3, b.1), (b.0 - 7, b.1), (b.0 - 3, b.1 + 5)],
        ],
        [&[], &[]],
    );
    // The exit side of a shipyard is east for both players, so the half turn does not give them the same places.
    assert_eq!(places, [22, 122]);
}

#[test]
fn a_short_game_on_each_duel_is_deterministic() {
    for name in MAPS {
        let path = assets().join(format!("matches/{name}_duel.ron"));
        let setup = load_setup(&assets(), &path).unwrap();
        assert_eq!(setup.name(), format!("{name}_duel"));
        // Game 0 and its site-swapped twin (game 4).
        for index in [0, 4] {
            let a = play_game(&setup, 458_758, index, 4_000, STALEMATE_WINDOW).unwrap();
            let b = play_game(&setup, 458_758, index, 4_000, STALEMATE_WINDOW).unwrap();
            assert_eq!(a.final_checksum, b.final_checksum, "{name} game {index}");
            assert_eq!((a.ticks, a.ending), (4_000, Ending::Capped), "{name}");
            // Each AI acted (a do-nothing AI sends none).
            let sent: Vec<u64> = a.ais.iter().map(|r| r.commands).collect();
            assert!(
                sent.iter().all(|&n| n >= 6),
                "{name} game {index}: commands {sent:?}"
            );
        }
    }
}
