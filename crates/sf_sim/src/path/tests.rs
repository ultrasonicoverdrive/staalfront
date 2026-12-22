//! Tests of the planner through `Pathing`: whole routes on small maps, checked
//! against a plain grid search.

use sf_math::{Fx, Vec2};

use super::*;
use crate::movement::ClassCosts;
use crate::terrain::{TerrainDef, TerrainFlags, TerrainId};

pub(super) const GRASS: TerrainId = TerrainId(0);
pub(super) const ROAD: TerrainId = TerrainId(1);
pub(super) const WATER: TerrainId = TerrainId(2);
pub(super) const ROCK: TerrainId = TerrainId(3);
pub(super) const BRIDGE: TerrainId = TerrainId(5);

pub(super) const FOOT: u16 = 0;
const BOAT: u16 = 1;
const FLYER: u16 = 2;

pub(super) fn defs() -> Vec<TerrainDef> {
    let open = TerrainDef {
        id: GRASS,
        flags: TerrainFlags::OPEN,
    };
    let blocked = TerrainFlags::default();
    vec![
        open,
        TerrainDef {
            id: ROAD,
            flags: TerrainFlags::OPEN,
        },
        TerrainDef {
            id: WATER,
            flags: blocked,
        },
        TerrainDef {
            id: ROCK,
            flags: blocked,
        },
        TerrainDef {
            id: TerrainId(4),
            flags: TerrainFlags::OPEN,
        },
        TerrainDef {
            id: BRIDGE,
            flags: TerrainFlags::OPEN,
        },
    ]
}

pub(super) fn movement() -> MovementTable {
    let x = Cost::Impassable;
    let s = Cost::Speed;
    let class = |class, list: [Cost; 6]| ClassCosts {
        class,
        costs: [0_u8, 1, 2, 3, 4, 5]
            .into_iter()
            .map(TerrainId)
            .zip(list)
            .collect(),
    };
    MovementTable::new(vec![
        class(FOOT, [s(1000), s(1500), x, x, s(500), s(1200)]),
        class(BOAT, [x, x, s(1000), x, x, s(1000)]),
        class(FLYER, [s(1000); 6]),
    ])
    .unwrap()
}

/// A map from rows of text: `.` grass, `r` road, `~` water, `#` rock, `=` bridge.
pub(super) fn terrain(rows: &[&str]) -> Terrain {
    let (w, h) = (rows[0].len() as u32, rows.len() as u32);
    let ids: Vec<u8> = rows
        .iter()
        .flat_map(|r| r.bytes())
        .map(|c| match c {
            b'.' => GRASS.0,
            b'r' => ROAD.0,
            b'~' => WATER.0,
            b'#' => ROCK.0,
            b'=' => BRIDGE.0,
            other => panic!("unknown map character {}", other as char),
        })
        .collect();
    Terrain::from_layer(w, h, &ids, &defs()).unwrap()
}

fn pathing_for(terrain: &Terrain) -> Pathing {
    let occupancy = Occupancy::new(terrain.width(), terrain.height());
    Pathing::build(
        terrain,
        &movement(),
        &occupancy,
        DEFAULT_NODE_BUDGET,
        DEFAULT_FLOWFIELD_THRESHOLD,
    )
}

pub(super) fn mid(x: u32, y: u32) -> Vec2 {
    Vec2::new(
        Fx::from_i64(i64::from(x)) + Fx::HALF,
        Fx::from_i64(i64::from(y)) + Fx::HALF,
    )
}

/// The length of a polyline in raw fixed point.
fn length(from: Vec2, waypoints: &[Vec2]) -> i64 {
    let mut at = from;
    let mut total = 0;
    for &w in waypoints {
        total += at.distance(w).raw();
        at = w;
    }
    total
}

const ORTH: i64 = 65_536;
const DIAG: i64 = 92_682;

/// The cheapest walk between two cells on a grid of uniform speed, by plain
/// Dijkstra over the eight neighbours with the movement rule; `None` if there
/// is none. In raw fixed point, where one cell is 65 536 units of it.
fn reference(terrain: &Terrain, from: (u32, u32), to: (u32, u32)) -> Option<i64> {
    let (w, h) = (terrain.width() as i64, terrain.height() as i64);
    let table = movement();
    let open = |x: i64, y: i64| {
        x >= 0
            && y >= 0
            && x < w
            && y < h
            && table
                .get(FOOT, terrain.id_at(Cell::new(x as u32, y as u32)).unwrap())
                .flatten()
                .is_some_and(Cost::is_passable)
    };
    let mut dist = vec![i64::MAX; (w * h) as usize];
    let start = (from.1 as i64 * w + from.0 as i64) as usize;
    dist[start] = 0;
    let mut heap = std::collections::BinaryHeap::new();
    heap.push(std::cmp::Reverse((0_i64, start)));
    while let Some(std::cmp::Reverse((d, b))) = heap.pop() {
        if d > dist[b] {
            continue;
        }
        let (x, y) = (b as i64 % w, b as i64 / w);
        for (dx, dy) in [
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, 0),
            (1, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
        ] {
            let (nx, ny) = (x + dx, y + dy);
            if !open(nx, ny) || (dx != 0 && dy != 0 && !(open(nx, y) && open(x, ny))) {
                continue;
            }
            let step = if dx != 0 && dy != 0 { DIAG } else { ORTH };
            let n = (ny * w + nx) as usize;
            if d + step < dist[n] {
                dist[n] = d + step;
                heap.push(std::cmp::Reverse((d + step, n)));
            }
        }
    }
    let d = dist[(to.1 as i64 * w + to.0 as i64) as usize];
    (d != i64::MAX).then_some(d)
}

fn cell_of(p: Vec2) -> (u32, u32) {
    let (x, y) = p.cell();
    (x as u32, y as u32)
}

#[test]
fn open_ground_is_a_straight_line_in_a_few_waypoints() {
    let t = terrain(&vec![&".".repeat(80)[..]; 60]);
    let p = pathing_for(&t);
    let (from, to) = (mid(2, 3), mid(75, 52));
    let plan = p.plan(FOOT, from, to).unwrap();
    assert!(!plan.unreachable);
    assert_eq!(plan.waypoints.last(), Some(&to));
    let walked = length(from, &plan.waypoints);
    // Not longer than the best walk along the grid (which cannot cut across
    // cells), and nowhere near one waypoint per cell.
    let best = reference(&t, (2, 3), (75, 52)).unwrap();
    assert!(walked <= best, "{walked} against {best}");
    assert!(walked * 100 <= from.distance(to).raw() * 106);
    assert!(
        plan.waypoints.len() <= 14,
        "{} waypoints",
        plan.waypoints.len()
    );
}

#[test]
fn a_wall_with_a_gap_is_walked_around_through_the_gap() {
    let mut rows = vec![".".repeat(64); 64];
    for (y, row) in rows.iter_mut().enumerate() {
        if y != 40 {
            row.replace_range(32..34, "##");
        }
    }
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    let t = terrain(&refs);
    let p = pathing_for(&t);
    let plan = p.plan(FOOT, mid(5, 10), mid(58, 12)).unwrap();
    assert!(!plan.unreachable);
    // Every waypoint is on open ground, and the gap is passed.
    for w in &plan.waypoints {
        let c = cell_of(*w);
        assert_ne!(t.id_at(Cell::new(c.0, c.1)), Some(ROCK), "{c:?}");
    }
    assert!(
        plan.waypoints
            .iter()
            .any(|w| (32..34).contains(&cell_of(*w).0) || cell_of(*w).1 == 40),
        "no waypoint at the gap: {:?}",
        plan.waypoints
    );
    let best = reference(&t, (5, 10), (58, 12)).unwrap();
    let walked = length(mid(5, 10), &plan.waypoints);
    assert!(walked * 10 <= best * 11, "walked {walked}, best {best}");
}

#[test]
fn an_island_is_unreachable_and_the_route_leads_to_the_nearest_shore() {
    let mut rows = vec![".".repeat(64); 40];
    // A lake across the whole map with an island of grass in it.
    for row in rows.iter_mut().take(30).skip(10) {
        row.replace_range(0..64, &"~".repeat(64));
    }
    for row in rows.iter_mut().take(24).skip(18) {
        row.replace_range(40..48, "........");
    }
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    let t = terrain(&refs);
    let p = pathing_for(&t);
    let plan = p.plan(FOOT, mid(44, 5), mid(44, 21)).unwrap();
    assert!(plan.unreachable);
    // The north shore, straight above the island (column 44, row 9).
    assert_eq!(plan.goal, Cell::new(44, 9));
    let last = *plan.waypoints.last().unwrap();
    assert_eq!(cell_of(last), (44, 9));
}

#[test]
fn a_goal_in_blocked_ground_leads_to_the_nearest_open_cell() {
    let t = terrain(&[
        "................",
        "......###.......",
        "......###.......",
        "................",
    ]);
    let p = pathing_for(&t);
    let plan = p.plan(FOOT, mid(1, 1), mid(7, 1)).unwrap();
    assert!(plan.unreachable);
    // (7, 1) is rock: the nearest open cells are (5, 1) and (9, 1) are 2 away;
    // (7, 0) is one away.
    assert_eq!(plan.goal, Cell::new(7, 0));
}

#[test]
fn a_class_the_terrain_does_not_restrict_has_no_graph() {
    let t = terrain(&["....", "....", "....", "...."]);
    let p = pathing_for(&t);
    assert!(p.paths_class(FOOT));
    assert!(p.paths_class(BOAT));
    assert!(!p.paths_class(FLYER));
    assert!(p.plan(FLYER, mid(0, 0), mid(3, 3)).is_none());
}

#[test]
fn a_bridge_is_the_only_way_across_a_river_for_foot_and_the_boat_goes_under_it() {
    let mut rows = vec![".".repeat(48); 32];
    for row in rows.iter_mut() {
        row.replace_range(20..24, "~~~~");
    }
    rows[9].replace_range(20..24, "====");
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    let t = terrain(&refs);
    let p = pathing_for(&t);
    let plan = p.plan(FOOT, mid(4, 25), mid(43, 25)).unwrap();
    assert!(!plan.unreachable);
    // It goes up to the bridge row and across it.
    assert!(plan.waypoints.iter().any(|w| cell_of(*w).1 <= 10));
    let best = reference(&t, (4, 25), (43, 25)).unwrap();
    let walked = length(mid(4, 25), &plan.waypoints);
    assert!(walked * 10 <= best * 11, "walked {walked}, best {best}");
    // The boat sails the river from one end to the other, under the bridge.
    let boat = p.plan(BOAT, mid(21, 1), mid(22, 30)).unwrap();
    assert!(!boat.unreachable);
    assert_eq!(boat.waypoints.last(), Some(&mid(22, 30)));
}

/// A deterministic generator for the quality tests.
fn xorshift(seed: u64) -> impl FnMut() -> u64 {
    let mut s = seed;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    }
}

/// A map of 70 by 55 cells with clumps of rock of three densities (by `round`),
/// and its rock cells.
fn random_rock_map(round: usize, next: &mut impl FnMut() -> u64) -> (Terrain, Vec<bool>) {
    let (w, h) = (70_u32, 55_u32);
    // Clumps of rock: a seed per cell, then each seed grows a few cells.
    let mut rock = vec![false; (w * h) as usize];
    let density = [18, 24, 30][round % 3];
    for _ in 0..(w * h * density / 100 / 5) {
        let (x, y) = (next() as u32 % w, next() as u32 % h);
        let (cw, ch) = (1 + next() as u32 % 4, 1 + next() as u32 % 4);
        for dy in 0..ch {
            for dx in 0..cw {
                if x + dx < w && y + dy < h {
                    rock[((y + dy) * w + x + dx) as usize] = true;
                }
            }
        }
    }
    let rows: Vec<String> = (0..h)
        .map(|y| {
            (0..w)
                .map(|x| if rock[(y * w + x) as usize] { '#' } else { '.' })
                .collect()
        })
        .collect();
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    (terrain(&refs), rock)
}

/// The shortest route a unit could walk by the rules of the game, from the
/// middle of one cell to the middle of another: any angle, every segment clear
/// by the thick line of sight and at most [`los::LOS_MAX_CELLS`] long (longer
/// stretches are made of several, which costs nothing on a straight line).
/// Theta*: A* over the cells in which a node may take its parent's parent when
/// that one sees it, with the straight distance as the heuristic. `None` if
/// the goal cannot be reached. In raw fixed point.
fn any_angle_reference(grid: &Grid, from: (u32, u32), to: (u32, u32)) -> Option<i64> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let w = grid.width();
    let at = |i: usize| mid(i as u32 % w, i as u32 / w);
    let sees = |a: usize, b: usize| {
        let (p, q) = (at(a), at(b));
        los::short_enough(p, q) && los::thick_clear(grid, p, q).0
    };
    let n = (w * grid.height()) as usize;
    let (start, goal) = ((from.1 * w + from.0) as usize, (to.1 * w + to.0) as usize);
    let mut dist = vec![i64::MAX; n];
    let mut parent = vec![usize::MAX; n];
    let mut done = vec![false; n];
    dist[start] = 0;
    parent[start] = start;
    let mut heap = BinaryHeap::new();
    heap.push(Reverse((at(start).distance(at(goal)).raw(), start)));
    while let Some(Reverse((_, s))) = heap.pop() {
        if done[s] {
            continue;
        }
        done[s] = true;
        if s == goal {
            return Some(dist[s]);
        }
        let (sx, sy) = (s as u32 % w, s as u32 / w);
        for (dx, dy) in grid::DIRS {
            if !grid.can_step(sx, sy, dx, dy) {
                continue;
            }
            let m = ((i64::from(sy) + dy) as u32 * w + (i64::from(sx) + dx) as u32) as usize;
            if done[m] {
                continue;
            }
            let p = parent[s];
            let (via, d) = if p != s && sees(p, m) {
                (p, dist[p] + at(p).distance(at(m)).raw())
            } else {
                (s, dist[s] + at(s).distance(at(m)).raw())
            };
            if d < dist[m] {
                dist[m] = d;
                parent[m] = via;
                heap.push(Reverse((d + at(m).distance(at(goal)).raw(), m)));
            }
        }
    }
    None
}

#[test]
fn routes_stay_close_to_the_best_on_random_maps() {
    let mut next = xorshift(0x2545_F491_4F6C_DD1D);
    // The ratio of the walked length to the best walk along the grid, per
    // thousand, of every route; unreachable pairs are checked for what they are.
    let mut ratios: Vec<i64> = Vec::new();
    for round in 0..22 {
        let (t, rock) = random_rock_map(round, &mut next);
        let (w, h) = (t.width(), t.height());
        let p = pathing_for(&t);
        for _ in 0..40 {
            let a = (next() as u32 % w, next() as u32 % h);
            let b = (next() as u32 % w, next() as u32 % h);
            if rock[(a.1 * w + a.0) as usize] || rock[(b.1 * w + b.0) as usize] {
                continue;
            }
            if a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)) < 20 {
                continue;
            }
            let plan = p.plan(FOOT, mid(a.0, a.1), mid(b.0, b.1)).unwrap();
            match reference(&t, a, b) {
                Some(best) => {
                    assert!(!plan.unreachable, "{a:?} to {b:?} is reachable");
                    let walked = length(mid(a.0, a.1), &plan.waypoints);
                    ratios.push(walked * 1000 / best);
                    // Never a waypoint on rock.
                    for w in &plan.waypoints {
                        let c = cell_of(*w);
                        assert!(!rock[(c.1 * 70 + c.0) as usize], "{c:?} is rock");
                    }
                }
                None => assert!(plan.unreachable, "{a:?} to {b:?} is not reachable"),
            }
        }
    }
    ratios.sort_unstable();
    let n = ratios.len();
    assert!(n > 200, "{n} routes checked");
    // This compares an any-angle walk with the best walk along the grid, which
    // cannot cut corners: most routes are under a thousand, and the bound is no
    // statement about the quality of the search. The test below is: it compares
    // like with like.
    let (median, p95, worst) = (ratios[n / 2], ratios[n * 95 / 100], ratios[n - 1]);
    assert!(median <= 1000, "median {median}");
    assert!(p95 <= 1040, "95th percentile {p95}");
    assert!(worst <= 1150, "worst {worst}");
}

/// The quality of the search, measured like with like: the length of the route
/// a unit walks (smoothed, any angle) against the best any-angle route there is
/// by the same line-of-sight rule ([`any_angle_reference`]). Three seeds of 22
/// maps each, about 1,100 routes of at least 20 cells.
///
/// Measured, per thousand of the best: median 1006, 99th percentile 1050, worst
/// 1075; what is left over
/// is the abstract search choosing the longer of two ways round an obstacle
/// when the portals make them look alike; with fewer portals per run (two for a
/// run of 6 to 11 positions, three from 12) the worst case was 1150 in all.
#[test]
fn routes_are_within_ten_percent_of_the_best_any_angle_route() {
    let mut ratios: Vec<(i64, String)> = Vec::new();
    for seed in [0x2545_F491_4F6C_DD1D_u64, 11, 12_345] {
        let mut next = xorshift(seed);
        for round in 0..22 {
            let (t, rock) = random_rock_map(round, &mut next);
            let (w, h) = (t.width(), t.height());
            let p = pathing_for(&t);
            let g = &p.graphs[p.graph_index(FOOT).unwrap()];
            for _ in 0..40 {
                let a = (next() as u32 % w, next() as u32 % h);
                let b = (next() as u32 % w, next() as u32 % h);
                if rock[(a.1 * w + a.0) as usize] || rock[(b.1 * w + b.0) as usize] {
                    continue;
                }
                if a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)) < 20 {
                    continue;
                }
                let plan = p.plan(FOOT, mid(a.0, a.1), mid(b.0, b.1)).unwrap();
                let Some(best) = any_angle_reference(&g.grid, a, b) else {
                    assert!(plan.unreachable);
                    continue;
                };
                let walked = length(mid(a.0, a.1), &plan.waypoints);
                ratios.push((
                    walked * 1000 / best,
                    format!("seed {seed}, round {round}: {a:?} to {b:?}"),
                ));
            }
        }
    }
    ratios.sort();
    let n = ratios.len();
    assert!(n > 900, "{n} routes checked");
    let (median, p99) = (ratios[n / 2].0, ratios[n * 99 / 100].0);
    let (worst, which) = ratios.last().cloned().unwrap();
    assert!(median <= 1020, "median {median}");
    assert!(p99 <= 1060, "99th percentile {p99}");
    assert!(worst <= 1100, "worst {worst} ({which})");
}

#[test]
fn a_job_finishes_the_same_whatever_the_budget() {
    let mut rows = vec![".".repeat(96); 96];
    for (y, row) in rows.iter_mut().enumerate() {
        if y % 24 != 5 {
            row.replace_range(30..32, "##");
        }
        if y % 24 != 17 {
            row.replace_range(60..62, "##");
        }
    }
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    let t = terrain(&refs);
    let p = pathing_for(&t);
    let g = &p.graphs[p.graph_index(FOOT).unwrap()];
    let run = |slice: u32| {
        let mut work = Work::new(g.sectors.count());
        let mut route = Route::IDLE;
        route.state = RouteState::Wanted;
        route.want = g.grid.index(90, 80);
        route.ticket = 1;
        let mut job = Job::new(0, 1, 0, Mode::Fresh, 0, mid(3, 3), &route);
        let mut calls = 0;
        loop {
            let mut rem = slice;
            calls += 1;
            let before = rem;
            let progress = job.run(g, &mut work, &mut route, &mut rem, 0);
            assert!(before - rem <= slice);
            if progress == Progress::Done {
                break;
            }
            assert_eq!(progress, Progress::Yield);
        }
        (route, calls)
    };
    let (whole, calls_whole) = run(u32::MAX);
    let (sliced, calls_sliced) = run(MIN_NODE_BUDGET);
    assert_eq!(calls_whole, 1);
    assert!(calls_sliced > 1, "the budget must have mattered");
    assert_eq!(whole, sliced);
    // A budget a line of sight just fits in (60 nodes at most) cuts the local
    // searches themselves in slices.
    let (tiny, calls_tiny) = run(61);
    assert!(calls_tiny > calls_sliced * 3, "{calls_tiny} calls");
    assert_eq!(whole, tiny);
    assert!(whole.ring_len() > 0 && !whole.unreachable);
}

#[test]
fn planning_twice_gives_the_same_route() {
    let t = terrain(&["..........#..........................."; 45]);
    let p = pathing_for(&t);
    let a = p.plan(FOOT, mid(1, 1), mid(37, 40));
    let b = p.plan(FOOT, mid(1, 1), mid(37, 40));
    assert_eq!(a, b);
}

// ---- WP4.2b: a leg over a border is cut at its last entry ----

/// A map of 20 by 12 cells. Sector A holds columns 0 to 15, sector B columns 16
/// to 19 (the sector side is 16). Column 17 is rock for rows 0 to 9, so the
/// cells of column 16 for rows 0 to 8 form a pocket on B's side of the border
/// that only opens to A. The goal at (18, 10) lies in B behind it, reached
/// through the opening on the last two rows. Rock on row 4 at columns 14 and 15
/// and at (16, 9) shuts the pocket off from the row below and makes the run of
/// border cells on rows 0 to 3 a shortcut the portal graph prices high.
fn pocket_rows() -> Vec<String> {
    let mut rows = vec![vec![b'.'; 20]; 12];
    for row in rows.iter_mut().take(10) {
        row[17] = b'#';
    }
    rows[4][14] = b'#';
    rows[4][15] = b'#';
    rows[9][16] = b'#';
    rows.into_iter()
        .map(|r| String::from_utf8(r).unwrap())
        .collect()
}

/// Runs one fresh job (a unit at `from`, goal `to`) with `slice` nodes a call;
/// returns the route and the progress the job ended with.
fn run_job(t: &Terrain, from: (u32, u32), to: (u32, u32), slice: u32) -> (Route, Progress) {
    let p = pathing_for(t);
    let g = &p.graphs[p.graph_index(FOOT).unwrap()];
    let mut work = Work::new(g.sectors.count());
    let mut route = Route::IDLE;
    route.state = RouteState::Wanted;
    route.want = g.grid.index(to.0, to.1);
    route.ticket = 1;
    let mut job = Job::new(0, 1, 0, Mode::Fresh, 0, mid(from.0, from.1), &route);
    for _ in 0..10_000 {
        let mut rem = slice;
        match job.run(g, &mut work, &mut route, &mut rem, 0) {
            Progress::Yield => {}
            other => return (route, other),
        }
    }
    panic!("the job never ended");
}

fn pocket_terrain() -> Terrain {
    let rows = pocket_rows();
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    terrain(&refs)
}

#[test]
fn a_shortcut_through_a_dead_end_pocket_does_not_stall_the_route() {
    let t = pocket_terrain();
    let (route, progress) = run_job(&t, (15, 3), (18, 10), u32::MAX);
    assert_eq!(progress, Progress::Done, "the job asked for a replan");
    assert!(route.ring_len() > 0 && !route.unreachable);
    let p = pathing_for(&t);
    let g = &p.graphs[p.graph_index(FOOT).unwrap()];
    assert!(route.complete, "the route is not complete");
    assert_eq!(route.ring_back(), Some(g.grid.index(18, 10)));
}

/// What driving routes to their end showed.
#[derive(Default, Debug)]
struct Sweep {
    tried: u32,
    /// Jobs that asked for a replan.
    replans: u32,
    /// Jobs that ended with the frontier across a border whose portals are still
    /// on the path: the ring filled up in a dip into the far sector.
    dips: u32,
    /// Routes that did not end within `DRIVE_JOBS` jobs.
    endless: u32,
}

const DRIVE_JOBS: u32 = 60;

/// Serves the route from `from` to `to` as `Pathing` does, the unit walking the
/// ring down to the refill mark between two jobs; a replan starts afresh from
/// the cell the unit is in.
fn drive(p: &Pathing, from: (u32, u32), to: (u32, u32), cautious: bool, seen: &mut Sweep) {
    let g = &p.graphs[p.graph_index(FOOT).unwrap()];
    let mut work = Work::new(g.sectors.count());
    let mut route = Route::IDLE;
    route.state = RouteState::Wanted;
    route.want = g.grid.index(to.0, to.1);
    route.ticket = 1;
    route.cautious = cautious;
    let mut at = from;
    let mut mode = Mode::Fresh;
    seen.tried += 1;
    for _ in 0..DRIVE_JOBS {
        let mut job = Job::new(0, 1, 0, mode, 0, mid(at.0, at.1), &route);
        let mut rem = u32::MAX;
        match job.run(g, &mut work, &mut route, &mut rem, 0) {
            Progress::Done => {}
            Progress::Replan => {
                seen.replans += 1;
                route.clear_plan();
                route.state = RouteState::Wanted;
                mode = Mode::Fresh;
                continue;
            }
            other => panic!("a whole budget and no overlay, yet {other:?}"),
        }
        if route.complete {
            assert_eq!(route.ring_back().unwrap_or(route.goal), route.goal);
            return;
        }
        seen.dips += u32::from(in_a_dip(g, &route));
        while route.ring_len() > route::REFILL_AT {
            at = g.grid.xy(route.ring_pop_front().unwrap());
        }
        mode = if route.truncated && route.abs_len() == 0 {
            Mode::Continue
        } else {
            Mode::Refill
        };
    }
    seen.endless += 1;
}

/// The frontier lies in the sector of the second portal of the path, with the
/// first, on the other side of the border, not passed.
fn in_a_dip(g: &ClassGraph, route: &Route) -> bool {
    let (x, y) = g.grid.xy(route.frontier);
    let here = g.sectors.of_cell(x, y);
    match (route.abs_get(0), route.abs_get(1)) {
        (Some(n), Some(m)) => graph::node_sector(n) != here && graph::node_sector(m) == here,
        _ => false,
    }
}

/// Drives routes on random maps with a rocky seam at the sector border.
fn border_sweep(maps: u32) -> Sweep {
    let mut s: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move |n: u32| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % u64::from(n)) as u32
    };
    let mut seen = Sweep::default();
    for _ in 0..maps {
        let mut rows = vec![vec![b'.'; 36]; 20];
        for row in rows.iter_mut() {
            for (x, c) in row.iter_mut().enumerate() {
                // A wall one cell into sector B with a few gaps, rocky cells
                // around it: pockets on B's side of the border.
                let odds = match x {
                    17 => 80,
                    13..=16 | 18 => 30,
                    _ => 5,
                };
                if next(100) < odds {
                    *c = b'#';
                }
            }
        }
        let rows: Vec<String> = rows
            .into_iter()
            .map(|r| String::from_utf8(r).unwrap())
            .collect();
        let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
        let p = pathing_for(&terrain(&refs));
        for _ in 0..25 {
            let (fx, fy) = (8 + next(8), next(20));
            let (tx, ty) = (16 + next(20), next(20));
            let open = |x: u32, y: u32| rows[y as usize].as_bytes()[x as usize] == b'.';
            if !open(fx, fy) || !open(tx, ty) {
                continue;
            }
            drive(&p, (fx, fy), (tx, ty), false, &mut seen);
            drive(&p, (fx, fy), (tx, ty), true, &mut seen);
        }
    }
    seen
}

#[test]
fn no_job_asks_for_a_replan_on_random_border_maps() {
    let seen = border_sweep(40);
    assert!(seen.tried > 800, "{seen:?}");
    assert_eq!((seen.replans, seen.endless), (0, 0), "{seen:?}");
}

/// Drives routes on random maps with a long pocket: three columns of sector B
/// beside a block of rock in A, open to A above and below the block and walled
/// off from the rest of B, with `odds` percent of loose rock. The way through
/// the pocket is long enough to fill the ring in it.
fn long_pocket_sweep(maps: u32, odds: u32, cautious: bool) -> Sweep {
    let mut s: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move |n: u32| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % u64::from(n)) as u32
    };
    let mut seen = Sweep::default();
    for _ in 0..maps {
        let block = (13 - next(8), 4, 9 + next(3));
        let rows: Vec<String> = (0..16_u32)
            .map(|y| {
                (0..24_u32)
                    .map(|x| {
                        let wall = (x == 19 && y <= 13) || ((16..19).contains(&x) && y == 13);
                        let rock = (block.0..16).contains(&x) && (block.1..=block.2).contains(&y);
                        if wall || rock || next(100) < odds {
                            '#'
                        } else {
                            '.'
                        }
                    })
                    .collect()
            })
            .collect();
        let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
        let p = pathing_for(&terrain(&refs));
        for _ in 0..4 {
            let (from, to) = ((8 + next(8), next(4)), (20 + next(4), 14 + next(2)));
            let open = |(x, y): (u32, u32)| rows[y as usize].as_bytes()[x as usize] == b'.';
            if open(from) && open(to) {
                drive(&p, from, to, cautious, &mut seen);
            }
        }
    }
    seen
}

#[test]
fn a_ring_that_fills_in_a_long_pocket_asks_for_no_replan() {
    for (odds, cautious) in [(0, true), (10, true), (20, false)] {
        let seen = long_pocket_sweep(400, odds, cautious);
        assert!(seen.dips > 0, "{odds} {cautious} {seen:?}");
        assert_eq!((seen.replans, seen.endless), (0, 0), "{seen:?}");
    }
}

#[test]
fn a_leg_over_a_border_is_cut_where_it_enters_the_far_sector() {
    // Open ground over six sectors: the job stops after its three legs, each
    // over a border, so its frontier is the cell where the third one is cut and
    // not the portal that leg was searched to.
    let row = ".".repeat(96);
    let t = terrain(&[row.as_str(); 16]);
    let (route, progress) = run_job(&t, (8, 8), (90, 8), u32::MAX);
    assert_eq!(progress, Progress::Done);
    assert!(!route.complete);
    assert_eq!(route.frontier % 96, 48, "the first column of sector 3");
    assert_eq!(route.ring_back(), Some(route.frontier));
}

#[test]
fn a_ring_that_fills_in_a_dip_goes_on_from_there() {
    // The pocket map, a cautious route with six waypoints on the ring that ends
    // at (15, 3): there is room for two cells, and both lie in the pocket.
    let t = pocket_terrain();
    let p = pathing_for(&t);
    let g = &p.graphs[p.graph_index(FOOT).unwrap()];
    let cell = |x, y| g.grid.index(x, y);
    let portal = |sector: u32, c: u32| {
        let slots = g.sector[sector as usize].portal;
        graph::node(sector, slots.iter().position(|&q| q == c).unwrap())
    };
    let mut route = Route::IDLE;
    route.state = RouteState::Active;
    route.ticket = 1;
    route.cautious = true;
    (route.want, route.goal) = (cell(18, 10), cell(18, 10));
    assert!(route.abs_push(portal(0, cell(15, 10))) && route.abs_push(portal(1, cell(16, 10))));
    for x in 10..=15 {
        assert!(route.ring_push(cell(x, 3)));
    }
    route.frontier = cell(15, 3);
    let mut work = Work::new(g.sectors.count());
    let mut refill = |route: &mut Route| {
        let mut job = Job::new(0, 1, 0, Mode::Refill, 0, mid(10, 3), route);
        job.run(g, &mut work, route, &mut { u32::MAX }, 0)
    };
    assert_eq!(refill(&mut route), Progress::Done);
    assert_eq!(
        route.frontier,
        cell(16, 4),
        "the ring is full in the pocket"
    );
    assert!(in_a_dip(g, &route));
    while route.ring_len() > route::REFILL_AT {
        route.ring_pop_front();
    }
    assert_eq!(refill(&mut route), Progress::Done, "no replan");
    let ring: Vec<(u32, u32)> = (0..route.ring_len())
        .map(|k| g.grid.xy(route.ring_get(k).unwrap()))
        .collect();
    assert_eq!(ring[..3], [(16, 3), (16, 4), (16, 5)], "{ring:?}");
    while route.ring_len() > route::REFILL_AT {
        route.ring_pop_front();
    }
    assert_eq!(refill(&mut route), Progress::Done);
    assert!(route.complete);
    assert_eq!(route.ring_back(), Some(cell(18, 10)));
}

#[test]
fn a_leg_that_goes_on_past_its_last_entry_passes_the_portals() {
    // Open ground: from (20, 8) in B the way to the goal never leaves B again,
    // though both portals of the border are still on the path. (A tie between
    // two ways of one cost can end a dip like this.)
    let row = ".".repeat(32);
    let t = terrain(&[row.as_str(); 16]);
    let p = pathing_for(&t);
    let g = &p.graphs[p.graph_index(FOOT).unwrap()];
    let slot = |s: usize, x: u32| {
        let on = |&q: &u32| q != graph::NO_PORTAL && g.grid.xy(q).0 == x;
        g.sector[s].portal.iter().position(on).unwrap()
    };
    let mut route = Route::IDLE;
    route.state = RouteState::Active;
    route.ticket = 1;
    route.goal = g.grid.index(28, 8);
    route.want = route.goal;
    assert!(route.abs_push(graph::node(0, slot(0, 15))));
    assert!(route.abs_push(graph::node(1, slot(1, 16))));
    route.frontier = g.grid.index(20, 8);
    assert!(route.ring_push(route.frontier) && in_a_dip(g, &route));
    let mut work = Work::new(g.sectors.count());
    let mut job = Job::new(0, 1, 0, Mode::Refill, 0, mid(20, 8), &route);
    let progress = job.run(g, &mut work, &mut route, &mut { u32::MAX }, 0);
    assert_eq!(progress, Progress::Done);
    assert!(route.complete && route.abs_len() == 0);
    assert_eq!(route.ring_back(), Some(route.goal));
}

#[test]
fn the_pocket_route_comes_out_in_the_near_sector() {
    let t = pocket_terrain();
    let (route, progress) = run_job(&t, (15, 3), (18, 10), u32::MAX);
    assert_eq!(progress, Progress::Done);
    let p = pathing_for(&t);
    let g = &p.graphs[p.graph_index(FOOT).unwrap()];
    // The corners of the walk: into the pocket, back into A, over to the goal.
    // (Where the leg is cut does not show here: the last leg smooths it away.)
    let ring: Vec<(u32, u32)> = (0..route.ring_len())
        .map(|k| g.grid.xy(route.ring_get(k).unwrap()))
        .collect();
    assert_eq!(ring, [(16, 3), (16, 7), (15, 8), (15, 10), (18, 10)]);
}

#[test]
fn the_dead_end_route_is_the_same_whatever_the_budget() {
    let t = pocket_terrain();
    let (whole, _) = run_job(&t, (15, 3), (18, 10), u32::MAX);
    let (small, small_end) = run_job(&t, (15, 3), (18, 10), MIN_NODE_BUDGET);
    let (tiny, tiny_end) = run_job(&t, (15, 3), (18, 10), 61);
    assert_eq!(small_end, Progress::Done);
    assert_eq!(tiny_end, Progress::Done);
    assert_eq!(whole, small);
    assert_eq!(whole, tiny);
}

#[test]
fn a_move_through_the_pocket_arrives() {
    use crate::ids::{EntityId, Kind, PlayerId};
    use crate::orders::Order;
    use crate::units::{UnitStats, UnitTable};
    use crate::world::{World, WorldConfig};
    const SOLDIER: Kind = Kind(1);
    let units = UnitTable::new(vec![UnitStats {
        kind: SOLDIER,
        hp: 100,
        movement_class: Some(FOOT),
        speed_per_tick: Fx::from_ratio(1, 4),
        turn_per_tick: 255,
        size: Fx::from_ratio(4, 10),
        footprint: None,
        weapon_range: Fx::ZERO,
        turret_per_tick: 0,
    }])
    .unwrap();
    let mut w = World::with_terrain(WorldConfig::new(3).with_map_size(20, 12), pocket_terrain())
        .unwrap()
        .with_units(units)
        .unwrap()
        .with_movement(movement())
        .unwrap();
    w.schedule(
        w.tick(),
        PlayerId(0),
        crate::Command::SpawnUnit {
            kind: SOLDIER,
            pos: mid(15, 3),
            owner: PlayerId(0),
        },
    )
    .unwrap();
    w.step();
    w.schedule(
        w.tick(),
        PlayerId(0),
        crate::Command::Order {
            ids: vec![EntityId::new(0, 0)],
            order: Order::Move(mid(18, 10)),
            queued: false,
        },
    )
    .unwrap();
    for _ in 0..200 {
        w.step();
    }
    assert_eq!(w.path_stats().waiting, 0);
    assert_eq!(w.entities.pos[0], mid(18, 10));
}
