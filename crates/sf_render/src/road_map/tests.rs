//! Where the roads run (WP11.18c3).

use super::*;

const ROAD: u8 = 1;
const BRIDGE: u8 = 5;
const LANE: f32 = 6.0;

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
    assert_eq!(build(&layer(8, |_, _| 0), ROAD, &[BRIDGE], LANE), None);
    // A bridge alone is no road.
    assert_eq!(build(&layer(8, |_, _| BRIDGE), ROAD, &[BRIDGE], LANE), None);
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
        let m = build(&l, ROAD, &[], LANE).unwrap();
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
        LANE,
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
    let m = build(&l, ROAD, &[], LANE).unwrap();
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
    let across = |joins: &[u8]| read(&build(&l, ROAD, joins, LANE).unwrap(), 14, 34).2[1].abs();
    let (with, without) = (across(&[BRIDGE]), across(&[]));
    assert!(
        with >= 0.98 && without <= 0.5,
        "{with:.2}, without the bridge {without:.2}"
    );
}
