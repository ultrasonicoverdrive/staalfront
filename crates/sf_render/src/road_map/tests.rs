//! Where the roads run (WP11.18c3).

use super::*;

const ROAD: u8 = 1;
const BRIDGE: u8 = 5;

/// The shipped lanes, 6 m each, with bands that neither wander nor are worn away: where a road runs is tested without them.
fn plain() -> Lanes {
    let looks = crate::terrain_look::TerrainLooks::embedded();
    let lanes = looks.road().unwrap().lanes;
    assert_eq!(lanes.lane_m, 6.0);
    Lanes {
        wobble_m: 0.0,
        broken: 0.0,
        ..lanes
    }
}

fn layer(side: u32, id: impl Fn(u32, u32) -> u8) -> TerrainLayer {
    let ids = (0..side * side).map(|i| id(i % side, i / side)).collect();
    TerrainLayer::new(side, side, ids).unwrap()
}

/// What the shader reads at a texel: metres inside the edge, metres from the middle of the lane, and the way that grows.
fn read(m: &RoadMap, x: u32, z: u32) -> (f32, f32, [f32; 2]) {
    let i = ((z * m.width + x) * 4) as usize;
    let v = |k: usize| f32::from(m.rgba[i + k]) / 255.0;
    (
        (v(0) - 0.5) * 2.0 * EDGE_M,
        v(1) * LANE_M,
        [v(2) * 2.0 - 1.0, v(3) * 2.0 - 1.0],
    )
}

#[test]
fn a_map_without_a_road_has_no_map_of_it() {
    assert_eq!(build(&layer(8, |_, _| 0), ROAD, &[BRIDGE], &plain()), None);
    // A bridge the line does not run on over is no road.
    assert_eq!(build(&layer(8, |_, _| BRIDGE), ROAD, &[], &plain()), None);
}

/// A bridge has lanes of its own, exactly along it and over its whole width, also without a road (WP11.18c4): two on one three
/// cells wide, their middles 3 m from its sides.
#[test]
fn a_bridge_has_lanes_without_a_road() {
    for along_x in [true, false] {
        let l = layer(16, |x, z| {
            let (t, a) = if along_x { (x, z) } else { (z, x) };
            if (5..11).contains(&t) && (6..9).contains(&a) {
                BRIDGE
            } else {
                0
            }
        });
        let m = build(&l, ROAD, &[BRIDGE], &plain()).unwrap();
        // It lies from 24 to 36 m across and 20 to 44 m along.
        for t in [20, 31, 43] {
            for a in 24..36u32 {
                let (x, z) = if along_x { (t, a) } else { (a, t) };
                let (_, lane, way) = read(&m, x, z);
                let off = (a as f32 + 0.5 - 24.0) % 6.0 - 3.0;
                assert!((lane - off.abs()).abs() <= 0.02, "{t} {a}: {lane:.2}");
                let across = if along_x { way[1] } else { way[0] };
                assert!(across * off.signum() >= 0.98, "{t} {a}: {way:?}");
            }
        }
        // Nothing is written beside it.
        let beside = if along_x { (30, 23) } else { (23, 30) };
        assert_eq!(read(&m, beside.0, beside.1).0, -EDGE_M);
    }
}

/// Which way a bridge runs: from road to road, also when it is wider than long, and a lone one along its length. Two bridges
/// answer for themselves.
#[test]
fn a_bridge_runs_from_road_to_road() {
    let l = layer(16, |x, z| match (x, z) {
        // Two cells long and four wide, a road at both ends in x.
        (4..6, 2..6) => BRIDGE,
        (2..4 | 6..8, 2..6) => ROAD,
        // Along z, no road.
        (10..12, 8..14) => BRIDGE,
        _ => 0,
    });
    let d = decks(&l, BRIDGE, &[ROAD]);
    let at = |x: usize, z: usize| d[z * 16 + x];
    assert_eq!(at(4, 2), Some(true));
    assert_eq!(at(5, 5), Some(true));
    assert_eq!(at(10, 8), Some(false));
    assert_eq!(at(11, 13), Some(false));
    assert_eq!(at(3, 3), None);
    // Without the road it would run the other way.
    assert_eq!(decks(&l, BRIDGE, &[])[2 * 16 + 4], Some(false));
}

/// On a straight road two cells wide the middle is the middle of its cells, the distance grows straight away from it, along
/// z on a road along x and along x on one along z, and the edge is the edge of the cells.
#[test]
fn a_straight_road_runs_along_its_cells() {
    for along_x in [true, false] {
        let l = layer(16, |x, z| {
            let a = if along_x { z } else { x };
            u8::from((7..9).contains(&a))
        });
        let m = build(&l, ROAD, &[], &plain()).unwrap();
        assert_eq!((m.width, m.height), (64, 64));
        // The road lies from 28 to 36 m; its middle is at 32.
        for t in [16, 25, 32, 47] {
            for a in 28..36u32 {
                let (x, z) = if along_x { (t, a) } else { (a, t) };
                let (edge, lane, way) = read(&m, x, z);
                let off = a as f32 + 0.5 - 32.0;
                let want = (4.0 - off.abs()).min(EDGE_M);
                assert!(
                    (edge - want).abs() <= 0.3,
                    "{along_x} {t} {a}: edge {edge:.2}, {want:.2}"
                );
                assert!(
                    (lane - off.abs()).abs() <= 0.1,
                    "{along_x} {t} {a}: lane {lane:.2}"
                );
                let across = if along_x { way[1] } else { way[0] };
                assert!(
                    across * off.signum() >= 0.98,
                    "{along_x} {t} {a}: way {way:?}"
                );
            }
        }
    }
}

/// A road as wide as two lanes has two middles.
#[test]
fn a_wide_road_has_more_lanes() {
    let m = build(
        &layer(16, |_, z| u8::from((6..9).contains(&z))),
        ROAD,
        &[],
        &plain(),
    )
    .unwrap();
    // 24 to 36 m: the middles at 27 and 33, the farthest place between them at 30.
    let lane = |z| read(&m, 32, z).1;
    assert!(
        lane(26) <= 0.7 && lane(33) <= 0.7,
        "{} {}",
        lane(26),
        lane(33)
    );
    assert!(
        lane(29) >= 2.2 && lane(24) >= 2.2,
        "{} {}",
        lane(29),
        lane(24)
    );
}

/// A staircase of cells is a slanting road: the way across it is the diagonal, and the edge does not step with the cells.
/// It never leaves them by more than `OUT_M`, nor comes further inside than `IN_M`.
#[test]
fn a_staircase_becomes_a_slanting_road() {
    let l = layer(24, |x, z| u8::from((0..3).contains(&(x as i32 - z as i32))));
    let m = build(&l, ROAD, &[], &plain()).unwrap();
    let cells = Cells {
        layer: &l,
        line: &[ROAD],
    };
    let mut ways = Vec::new();
    for z in 32..64 {
        for x in 32..64 {
            let p = [x as f32 + 0.5, z as f32 + 0.5];
            if !cells.at(p) {
                continue;
            }
            let (edge, lane, way) = read(&m, x, z);
            let own = cells.inside(p);
            assert!(
                edge >= (own - IN_M).min(EDGE_M) - 0.05,
                "({x}, {z}): {edge:.2} of {own:.2}"
            );
            assert!(
                edge <= own + OUT_M + 0.05,
                "({x}, {z}): {edge:.2} of {own:.2}"
            );
            if lane > 0.5 {
                ways.push((way[0].abs() - way[1].abs()).abs());
            }
        }
    }
    let mean = ways.iter().sum::<f32>() / ways.len() as f32;
    assert!(mean <= 0.15, "the bands do not slant: {mean:.2}");
    // Along the slanting middle line the distance to the middle hardly moves; by cells it would jump by metres.
    let along: Vec<f32> = (40..56).map(|t| read(&m, t + 4, t).1).collect();
    let (lo, hi) = along
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi - lo <= 0.8, "the middle steps: {lo:.2} to {hi:.2}");
}

/// The line of the road runs on over a bridge: a last cell of road before it, wider than long, still lies along it.
#[test]
fn the_line_runs_on_over_a_bridge() {
    let l = layer(16, |x, z| match (x, z) {
        (3, 7..9) => ROAD,
        (4..12, 7..9) => BRIDGE,
        _ => 0,
    });
    let across = |joins: &[u8]| read(&build(&l, ROAD, joins, &plain()).unwrap(), 14, 34).2[1].abs();
    let (with, without) = (across(&[BRIDGE]), across(&[]));
    assert!(
        with >= 0.98 && without <= 0.5,
        "{with:.2}, without the bridge {without:.2}"
    );
}

/// Every texel of a crossing: how long the way across is, by its distance from the middle of the map in metres.
fn ways(m: &RoadMap, layer: &TerrainLayer) -> Vec<([f32; 2], f32, f32)> {
    let mid = m.width as f32 / 2.0;
    (0..m.width * m.height)
        .map(|i| (i % m.width, i / m.width))
        .filter(|&(x, z)| layer.get(x / 4, z / 4) == Some(ROAD))
        .map(|(x, z)| {
            let (_, lane, way) = read(m, x, z);
            let p = [x as f32 + 0.5 - mid, z as f32 + 0.5 - mid];
            (p, lane, way[0].hypot(way[1]))
        })
        .collect()
}

/// Where roads cross, where one ends on another and in a square yard nothing says which way wheels run: there are no bands
/// and no strip, so no lines end in the middle of the road and no box of them stands on it. Down the arms they are back.
#[test]
fn crossings_junctions_and_yards_have_no_bands() {
    let bar = |z: u32| (11..13).contains(&z);
    let cross = layer(24, |x, z| u8::from(bar(x) || bar(z)));
    let tee = layer(24, |x, z| u8::from(bar(z) || bar(x) && z > 12));
    let yard = layer(24, |x, z| {
        u8::from((9..15).contains(&x) && (9..15).contains(&z))
    });
    for (name, l, arms) in [
        ("cross", &cross, true),
        ("tee", &tee, true),
        ("yard", &yard, false),
    ] {
        let all = ways(&build(l, ROAD, &[], &plain()).unwrap(), l);
        for &(p, lane, left) in &all {
            // The square the roads share, and the yard without its rim.
            let reach = if arms { 3.5 } else { 9.0 };
            if p[0].abs() < reach && p[1].abs() < reach {
                assert!(left <= 0.1, "{name} {p:?}: a way of {left:.2}");
                assert!(lane >= LANE_M - 0.1, "{name} {p:?}: a strip at {lane:.2}");
            }
            if arms && (p[0].abs() > 20.0 || p[1].abs() > 20.0) {
                assert!(
                    left >= 0.9,
                    "{name} {p:?}: no bands down the arm ({left:.2})"
                );
            }
        }
        if !arms {
            continue;
        }
        // From one texel to the next along the road the bands never stop short.
        let m = build(l, ROAD, &[], &plain()).unwrap();
        let left = |x: u32, z: u32| {
            let way = read(&m, x, z).2;
            way[0].hypot(way[1])
        };
        let step = (17..m.width - 17)
            .map(|x| (left(x, 46) - left(x + 1, 46)).abs())
            .fold(0.0f32, f32::max);
        assert!(step <= 0.45, "{name}: the bands stop short ({step:.2})");
    }
}

/// A bend is no junction: it keeps its bands.
#[test]
fn a_bend_keeps_its_bands() {
    let l = layer(24, |x, z| {
        u8::from((11..13).contains(&z) && x < 13 || (11..13).contains(&x) && z > 10)
    });
    let all = ways(&build(&l, ROAD, &[], &plain()).unwrap(), &l);
    let kept = all.iter().filter(|(_, _, left)| *left >= 0.9).count();
    assert!(kept * 100 >= all.len() * 95, "{kept} of {}", all.len());
}

/// The bands of the shipped look wander and are worn away in places, but never so far that they look like a crossing.
#[test]
fn the_bands_wander_and_wear() {
    let looks = crate::terrain_look::TerrainLooks::embedded();
    let l = layer(64, |_, z| u8::from((31..33).contains(&z)));
    let m = build(&l, ROAD, &[], &looks.road().unwrap().lanes).unwrap();
    let row: Vec<(f32, f32)> = (0..m.width)
        .map(|x| {
            let (_, lane, way) = read(&m, x, 129);
            (lane, way[0].hypot(way[1]))
        })
        .collect();
    let range = |f: fn(&(f32, f32)) -> f32| {
        let v = row.iter().map(f);
        (
            v.clone().fold(f32::MAX, f32::min),
            v.fold(f32::MIN, f32::max),
        )
    };
    let (near, far) = range(|r| r.0);
    assert!(
        far - near >= 0.4,
        "the bands are straight: {near:.2} to {far:.2}"
    );
    let (worn, whole) = range(|r| r.1);
    assert!(worn <= 0.6 && whole >= 0.95, "{worn:.2} to {whole:.2}");
    assert!(worn >= LANE_WORN - 0.02, "{worn:.2}");
}

/// The shader reads the channels with the same numbers.
#[test]
fn the_shader_reads_the_channels_as_they_are_written() {
    let wgsl = include_str!("../../../../assets/shaders/terrain.wgsl");
    for (name, v) in [
        ("EDGE_M", EDGE_M),
        ("LANE_M", LANE_M),
        ("LANE_WORN", LANE_WORN),
    ] {
        let line = format!("const {name}: f32 = {v:?};");
        assert!(wgsl.contains(&line), "{line}");
    }
}

/// WP12.8-11: where the road loses its direction the bands keep their place and only fade; a distance that grows there
/// bends the two bands of a lane together into a loop.
#[test]
fn the_bands_do_not_close_at_a_crossing() {
    // Two roads of 8 m that cross: one lane each.
    let l = layer(16, |x, z| {
        u8::from((7..9).contains(&x) || (7..9).contains(&z))
    });
    let m = build(&l, ROAD, &[], &plain()).unwrap();
    // Along the arm towards the crossing: 2 m beside the middle stays 2 m beside it, or nothing is left to draw.
    for x in 4..30 {
        let (_, lane, way) = read(&m, x, 29);
        let left = way[0].hypot(way[1]);
        assert!(
            left < 0.05 || (lane - 2.5).abs() < 0.6,
            "{x}: {lane:.2} {left:.2}"
        );
    }
}

/// WP12.8-11: a road gets its second lane from one and three quarters of a lane (10.5 m): 10 m is still one.
#[test]
fn a_road_that_swells_a_little_stays_one_lane() {
    // 3 m beside the middle: one lane has its middle in the road's, two have theirs a quarter from the sides.
    let lane = |wide| {
        let t = texel([0.0, 0.0], [0.0, 1.0], 3.0, wide, 1.0, 0.0, &plain());
        f32::from(t[1]) / 255.0 * LANE_M
    };
    assert!((lane(10.0) - 3.0).abs() < 0.02, "{}", lane(10.0));
    assert!((lane(10.6) - 0.35).abs() < 0.02, "{}", lane(10.6));
}
