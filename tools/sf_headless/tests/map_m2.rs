//! The second skirmish map `m2` (WP15.1a, `docs/rules/match.md` "The map m2"): the committed files are what the
//! generator draws, the map is point symmetric cell by cell, the two start sites reach each other on foot and
//! by vehicle (and still do over either bridge alone), the match files name cells of it, and a short AI game on
//! `m2_duel` runs deterministically.

mod common;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use sf_data::map::Map;
use sf_data::movement::MovementCosts;
use sf_data::terrain::TerrainTypes;
use sf_headless::tournament::{Ending, STALEMATE_WINDOW, load_setup, play_game};

#[allow(dead_code)]
#[path = "../examples/gen_map_m2.rs"]
mod gen_map_m2;

use gen_map_m2::{CENTRE_A, CENTRE_B, H, W};

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn committed() -> Map {
    Map::load(&assets().join("maps/m2")).unwrap()
}

fn ids(map: &Map) -> Vec<u8> {
    map.terrain().unwrap().ids().to_vec()
}

fn at(ids: &[u8], x: u32, y: u32) -> u8 {
    ids[(y * W + x) as usize]
}

#[test]
fn the_committed_map_is_what_the_generator_draws() {
    let drawn = gen_map_m2::draw();
    let map = committed();
    assert_eq!(map.size_in_cells(), (112, 112));
    assert_eq!(
        ids(&map),
        ids(&drawn),
        "re-run: cargo run -p sf_headless --example gen_map_m2 -- assets/maps/m2"
    );
}

#[test]
fn every_cell_equals_its_half_turn() {
    let ids = ids(&committed());
    for y in 0..H {
        for x in 0..W {
            assert_eq!(
                at(&ids, x, y),
                at(&ids, W - 1 - x, H - 1 - y),
                "cell ({x}, {y}) and its half turn"
            );
        }
    }
}

/// Literal ids of the shipped terrain types, and the numbers of the layout (a change to it shows here).
#[test]
fn the_layout_is_pinned() {
    let types = TerrainTypes::embedded();
    let id = |n: &str| types.id_of(n).unwrap();
    let (grass, road, water, rock, ore, bridge) = (0, 1, 2, 3, 4, 5);
    assert_eq!(
        [
            id("grass"),
            id("road"),
            id("water"),
            id("rock"),
            id("ore"),
            id("bridge")
        ],
        [grass, road, water, rock, ore, bridge]
    );
    let ids = ids(&committed());
    let count = |t: u8| ids.iter().filter(|&&i| i == t).count();
    // 8 x 112 river cells less 2 x 8 x 3 bridge cells; 2 x 3 x 16 road cells; 408 rock cells; six ore discs of
    // radius 3 (29 cells each).
    assert_eq!(count(water), 896 - 48);
    assert_eq!(count(bridge), 48);
    assert_eq!(count(road), 96);
    assert_eq!((count(rock), count(ore)), (408, 6 * 29));
    assert_eq!(ids.len(), 112 * 112);
    // The bridges: both lie on the river, in the rows the layout names.
    for (x, y) in [(52, 28), (59, 30), (52, 81), (59, 83)] {
        assert_eq!(at(&ids, x, y), bridge, "bridge at ({x}, {y})");
    }
    assert_eq!(at(&ids, 55, 27), water);
    assert_eq!(at(&ids, 55, 31), water);
    assert_eq!(at(&ids, 55, 0), water);
    assert_eq!(at(&ids, 55, 111), water);
}

/// Ore cells in the rectangle `(x0, y0, x1, y1)`, inclusive.
fn ore_in(ids: &[u8], (x0, y0, x1, y1): (u32, u32, u32, u32)) -> usize {
    (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
        .filter(|&(x, y)| at(ids, x, y) == 4)
        .count()
}

#[test]
fn each_base_has_two_ore_fields_and_the_middle_has_a_neutral_one_each_side_of_the_river() {
    let ids = ids(&committed());
    let (x0, y0, x1, y1) = gen_map_m2::BASE_A;
    // Two discs of radius 3 (29 cells) in each base; none of them is cut by the base's edge.
    assert_eq!(ore_in(&ids, (x0, y0, x1, y1)), 58);
    assert_eq!(
        ore_in(&ids, (W - 1 - x1, H - 1 - y1, W - 1 - x0, H - 1 - y0)),
        58
    );
    // The neutral fields: one on each bank, 29 cells, outside both bases.
    assert_eq!(ore_in(&ids, (36, 52, 44, 60)), 29);
    assert_eq!(ore_in(&ids, (67, 51, 75, 59)), 29);
    // No ore in the river, on the road or on the bridge, and none in the rock.
    assert_eq!(ore_in(&ids, (52, 0, 59, 111)), 0);
}

// ---- reachability ------------------------------------------------------------------------------------

/// Whether `class` (a name of `unit_classes.ron`) gets from `from` to `to` over the map, 4-connected (the
/// narrowest reading), with the cells of `blocked` taken out.
fn reachable(
    ids: &[u8],
    class: &str,
    from: (u32, u32),
    to: (u32, u32),
    blocked: &dyn Fn(u32, u32) -> bool,
) -> bool {
    let table = MovementCosts::embedded();
    let class = table.class_by_name(class).unwrap();
    let open = |x: u32, y: u32| {
        !blocked(x, y)
            && class
                .cost_on(at(ids, x, y))
                .is_some_and(|c| c.is_passable())
    };
    assert!(
        open(from.0, from.1) && open(to.0, to.1),
        "both ends are open ground"
    );
    let mut seen = vec![false; (W * H) as usize];
    let mut queue = VecDeque::from([from]);
    seen[(from.1 * W + from.0) as usize] = true;
    while let Some((x, y)) = queue.pop_front() {
        if (x, y) == to {
            return true;
        }
        let mut next = Vec::new();
        if x > 0 {
            next.push((x - 1, y));
        }
        if x + 1 < W {
            next.push((x + 1, y));
        }
        if y > 0 {
            next.push((x, y - 1));
        }
        if y + 1 < H {
            next.push((x, y + 1));
        }
        for (nx, ny) in next {
            let i = (ny * W + nx) as usize;
            if !seen[i] && open(nx, ny) {
                seen[i] = true;
                queue.push_back((nx, ny));
            }
        }
    }
    false
}

#[test]
fn the_two_start_sites_reach_each_other_on_foot_and_by_vehicle_over_either_bridge_alone() {
    let ids = ids(&committed());
    let (a, b) = (CENTRE_A, CENTRE_B);
    let north = |x: u32, y: u32| (44..=67).contains(&x) && (27..=31).contains(&y); // the north bridge's rows, closed
    let south = |x: u32, y: u32| (44..=67).contains(&x) && (80..=84).contains(&y);
    for class in ["foot", "wheeled", "tracked"] {
        assert!(reachable(&ids, class, a, b, &|_, _| false), "{class}");
        assert!(reachable(&ids, class, b, a, &|_, _| false), "{class}");
        assert!(
            reachable(&ids, class, a, b, &north),
            "{class}: south bridge alone"
        );
        assert!(
            reachable(&ids, class, a, b, &south),
            "{class}: north bridge alone"
        );
        // The control: with both bridges closed the river cuts the map in two.
        assert!(
            !reachable(&ids, class, a, b, &|x, y| north(x, y) || south(x, y)),
            "{class}: no way over the river without a bridge"
        );
    }
    // A vessel is the opposite: the river is the only thing it reaches, and it is not between the bases.
    let table = MovementCosts::embedded();
    let water = table.class_by_name("water").unwrap();
    assert!(water.cost_on(2).unwrap().is_passable());
}

// ---- the match files ---------------------------------------------------------------------------------

/// Rock and water in a base rectangle (ore is allowed there: it is the base's own field).
fn blocked_in(ids: &[u8], (x0, y0, x1, y1): (u32, u32, u32, u32)) -> usize {
    (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
        .filter(|&(x, y)| matches!(at(ids, x, y), 2 | 3))
        .count()
}

#[test]
fn both_base_rectangles_are_free_of_rock_and_water() {
    let ids = ids(&committed());
    let (x0, y0, x1, y1) = gen_map_m2::BASE_A;
    assert_eq!(blocked_in(&ids, (x0, y0, x1, y1)), 0, "base A");
    assert_eq!(
        blocked_in(&ids, (W - 1 - x1, H - 1 - y1, W - 1 - x0, H - 1 - y0)),
        0,
        "base B"
    );
    // The control: the same count over the whole map is not zero.
    assert!(blocked_in(&ids, (0, 0, W - 1, H - 1)) > 0);
}

#[test]
fn the_match_files_put_the_right_player_on_the_right_site() {
    use sf_data::mission::{Controller, MissionDef};
    let ids = ids(&committed());
    for (name, ai_seats) in [("m2_ai", vec![1u8]), ("m2_duel", vec![0, 1])] {
        let text = std::fs::read_to_string(assets().join(format!("matches/{name}.ron"))).unwrap();
        let def = MissionDef::from_ron(&text).unwrap();
        assert_eq!((def.name.as_str(), def.map.as_str()), (name, "m2"));
        assert_eq!(def.players.len(), 2, "{name}");
        // Player 0 starts on the north-west site, player 1 on the south-east one, one construction centre
        // each, 4000 credits each; the literals are the cells the module documentation names.
        for (player, cell) in def.players.iter().zip([(12, 10), (96, 98)]) {
            assert_eq!(player.credits, 4000, "{name}");
            let centres: Vec<_> = player
                .objects
                .iter()
                .filter(|o| o.role == "construction_center")
                .collect();
            assert_eq!(centres.len(), 1, "{name}");
            assert_eq!(centres[0].cell, cell, "{name} player {}", player.id);
        }
        assert_eq!(
            (def.players[0].id, def.players[1].id),
            (0, 1),
            "{name}: player 0 comes first"
        );
        let ai: Vec<u8> = def
            .players
            .iter()
            .filter(|p| matches!(&p.controller, Controller::Ai { profile } if profile == "normal"))
            .map(|p| p.id)
            .collect();
        assert_eq!(ai, ai_seats, "{name}: the computer seats");
        // Each centre's 4 x 4 footprint is open grass.
        for player in &def.players {
            let (cx, cy) = player.objects[0].cell;
            for dy in 0..4 {
                for dx in 0..4 {
                    assert_eq!(
                        at(&ids, cx + dx, cy + dy),
                        0,
                        "{name} grass under the centre"
                    );
                }
            }
        }
    }
    // The constants of the generator agree with the files, and the two 4 x 4 footprints are half turns.
    assert_eq!((CENTRE_A, CENTRE_B), ((12, 10), (96, 98)));
    assert_eq!(
        (W - 1 - (CENTRE_A.0 + 3), H - 1 - (CENTRE_A.1 + 3)),
        CENTRE_B
    );
}

#[test]
fn a_short_game_on_m2_duel_is_deterministic_and_does_not_panic() {
    let setup = load_setup(&assets(), &assets().join("matches/m2_duel.ron")).unwrap();
    assert_eq!(setup.name(), "m2_duel");
    // Game 0 and its site-swapped twin (game 4), 6,000 ticks each: the AIs have built and mined.
    for index in [0, 4] {
        let a = play_game(&setup, 458_758, index, 6_000, STALEMATE_WINDOW).unwrap();
        let b = play_game(&setup, 458_758, index, 6_000, STALEMATE_WINDOW).unwrap();
        assert_eq!(a.final_checksum, b.final_checksum, "game {index}");
        assert_eq!(a.ticks, 6_000);
        assert_eq!(a.ending, Ending::Capped);
        // The AIs acted: each sent at least 8 commands (measured 12 to 14 in game 0; a do-nothing AI sends none).
        let sent: Vec<u64> = a.ais.iter().map(|r| r.commands).collect();
        assert!(
            sent.iter().all(|&n| n >= 8),
            "game {index}: commands {sent:?}"
        );
    }
}
