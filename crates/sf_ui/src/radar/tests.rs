//! The picture of the radar map: what each ground looks like, what fog hides, that painting a part gives what
//! painting the whole does.

use super::*;
use crate::minimap::{FOG, SHROUD, VISIBLE};

const N: usize = 24;
const SIDE: u32 = 192;

/// 24 x 24 cells of open ground with a block of 4 x 4 of each other kind.
fn grounds() -> Vec<Ground> {
    let blocks = [
        (3, 3, Ground::Water),
        (10, 3, Ground::Rock),
        (17, 3, Ground::Road),
        (3, 14, Ground::Bridge),
        (10, 14, Ground::Ore),
    ];
    let at = |i: usize| {
        let (x, y) = (i % N, i / N);
        let inside = |b: &&(usize, usize, Ground)| {
            (b.0..b.0 + 4).contains(&x) && (b.1..b.1 + 4).contains(&y)
        };
        blocks.iter().find(inside).map_or(Ground::Open, |b| b.2)
    };
    (0..N * N).map(at).collect()
}

fn painter(look: &RadarLook) -> Painter {
    let mut p = Painter::new(grounds(), (N, N));
    p.lay_ground(look, (SIDE, SIDE), 1.0);
    p
}

fn paint(p: &Painter, look: &RadarLook, states: Option<&[u8]>) -> Vec<u8> {
    let mut out = vec![0; (SIDE * SIDE * 4) as usize];
    let fog = states.map(|s| Fog::new((N, N), s));
    p.paint(look, fog.as_ref(), &[p.whole()], &mut out);
    out
}

/// The mean colour of the 2 x 2 cells in the middle of the block whose first cell is `(x, y)`.
fn middle(out: &[u8], x: u32, y: u32) -> [f32; 3] {
    let per = SIDE / N as u32;
    let mut sum = [0.0; 3];
    for i in 0..4 * per * per {
        let at = |c: u32, i: u32| (c + 1) * per + i;
        let texel = ((at(y, i / (2 * per)) * SIDE + at(x, i % (2 * per))) * 4) as usize;
        for c in 0..3 {
            sum[c] += f32::from(out[texel + c]) / (4 * per * per) as f32;
        }
    }
    sum
}

/// The owner's rule: ore is warm orange, full, empty and under fog. The others: water a clear blue, rock and
/// bridge grey and lighter than the ground, open ground dark teal; each far from every other.
#[test]
fn every_ground_is_told_apart_and_ore_is_orange() {
    let look = RadarLook::embedded();
    let mut p = painter(&look);
    let full = paint(&p, &look, None);
    let orange = |c: [f32; 3]| c[0] > c[1] * 1.3 && c[1] > c[2] * 1.3;
    let [water, rock, bridge, ore, open] =
        [(3, 3), (10, 3), (3, 14), (10, 14), (18, 14)].map(|(x, y)| middle(&full, x, y));
    assert!(
        water[2] > water[0] + 80.0 && water[2] > water[1] + 30.0,
        "water {water:?}"
    );
    assert!(orange(ore) && ore[0] > 180.0, "ore {ore:?}");
    assert!(open[1] > open[0] + 25.0 && open[1] < 110.0, "open {open:?}");
    for (name, c) in [("rock", rock), ("bridge", bridge)] {
        let spread = c.iter().fold(0.0, |m: f32, v| m.max(*v)) - c[2];
        assert!(spread < 50.0 && c[1] > open[1] + 20.0, "{name} {c:?}");
    }
    let all = [water, rock, bridge, ore, open];
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let d = (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>().sqrt();
            assert!(d > 45.0, "{a:?} and {b:?} are {d} apart");
        }
    }
    let fogged = middle(&paint(&p, &look, Some(&[FOG; N * N])), 10, 14);
    assert!(orange(fogged) && fogged[0] > 120.0, "under fog {fogged:?}");
    for i in 0..16 {
        assert!(p.set_ore(10 + i % 4, 14 + i / 4, 0.0));
    }
    let empty = middle(&paint(&p, &look, None), 10, 14);
    assert!(
        empty[0] > open[0] + 30.0 && empty[0] < ore[0] - 40.0,
        "empty {empty:?}"
    );
}

/// Nothing of a cell that was never seen shows, whatever lies there: its texels are those of a map on which
/// nothing was seen, alpha 0. A cell seen before is darker than one seen now.
#[test]
fn the_shroud_shows_nothing_and_fog_dims() {
    let look = RadarLook::embedded();
    let p = painter(&look);
    let none = paint(&p, &look, Some(&[SHROUD; N * N]));
    assert!(none.chunks(4).all(|t| t[3] == 0));
    // Stripes of the three states over every block.
    let states: Vec<u8> = (0..N * N)
        .map(|i| [SHROUD, FOG, VISIBLE][i % N / 2 % 3])
        .collect();
    let some = paint(&p, &look, Some(&states));
    let clear = paint(&p, &look, None);
    let per = SIDE as usize / N;
    for (i, texel) in some.chunks(4).enumerate() {
        let (x, y) = (i % SIDE as usize, i / SIDE as usize);
        if states[y / per * N + x / per] == SHROUD {
            assert_eq!(texel, &none[i * 4..i * 4 + 4], "({x}, {y})");
        }
    }
    let sum = |v: &[u8]| {
        v.chunks(4)
            .map(|t| u64::from(t[0]) + u64::from(t[1]))
            .sum::<u64>()
    };
    let fog = paint(&p, &look, Some(&[FOG; N * N]));
    assert!(sum(&none) < sum(&fog) && sum(&fog) < sum(&clear) * 7 / 10);
    assert_eq!(paint(&p, &look, Some(&[VISIBLE; N * N])), clear);
}

/// Painting only the part of a changed cell gives the picture that painting all of it does, for fog and ore.
#[test]
fn a_part_holds_everything_a_cell_changes() {
    let look = RadarLook::embedded();
    let mut p = painter(&look);
    let mut states = vec![VISIBLE; N * N];
    let mut out = paint(&p, &look, Some(&states));
    for (n, (x, y)) in [(4, 4), (11, 5), (0, 0), (23, 23), (12, 15), (9, 13)]
        .into_iter()
        .enumerate()
    {
        states[y * N + x] = [SHROUD, FOG][n % 2];
        p.set_ore(10 + n as u32 % 4, 15, 0.1 * n as f32);
        let part = p
            .part_of(x as u32, y as u32)
            .with(p.part_of(10 + n as u32 % 4, 15));
        p.paint(&look, Some(&Fog::new((N, N), &states)), &[part], &mut out);
        assert!(out == paint(&p, &look, Some(&states)), "cell ({x}, {y})");
    }
    let one = p.part_of(4, 4);
    assert!(
        (one.x1 - one.x0) * (one.y1 - one.y0) < SIDE * SIDE / 16,
        "{one:?}"
    );
}

/// A round pond on cells has one cell that sticks out on each side: a swell, not a pip. A river of one cell
/// and its end stay water.
#[test]
fn a_single_cell_on_a_shore_is_a_swell_and_a_channel_stays() {
    let row = |y: usize| match y {
        2 => 7..8,
        3..=11 => 3..12,
        _ => 0..0,
    };
    let mut v: Vec<f32> = (0..15 * 15)
        .map(|i| f32::from(u8::from(row(i / 15).contains(&(i % 15)))))
        .collect();
    let mut pond = Cells {
        w: 15,
        h: 15,
        v: v.clone(),
    };
    pond.round_shore();
    assert_eq!(pond.v[2 * 15 + 7], 0.5);
    v.iter_mut()
        .enumerate()
        .for_each(|(i, v)| *v = f32::from(u8::from(i % 15 == 7 && i / 15 > 3)));
    let mut river = Cells { w: 15, h: 15, v };
    river.round_shore();
    for y in 4..15 {
        assert!(
            river.v[y * 15 + 7] > 0.55,
            "row {y}: {}",
            river.v[y * 15 + 7]
        );
    }
    assert!(river.v[8 * 15 + 6] < 0.44, "the land beside it stays land");
}

#[test]
fn a_wrong_look_is_refused_by_name() {
    let good = include_str!("../../../../assets/config/radar_look.ron");
    for (from, to, name) in [
        ("turn_ms: 6000", "turn_ms: 10", "turn_ms"),
        ("fog: 500", "fog: 1500", "unseen.fog"),
        ("squares: 6", "squares: 0", "grid.squares"),
        ("vehicle: (64, 56)", "vehicle: (640, 56)", "marks.vehicle"),
        ("line: 15,", "line: 1,", "frame.line"),
    ] {
        assert!(good.contains(from), "{from}");
        let e = RadarLook::parse(&good.replacen(from, to, 1)).unwrap_err();
        assert!(e.contains(name), "{to}: {e}");
    }
    let look = RadarLook::embedded();
    assert_eq!(look.sweep.turn_ms, 6000, "one turn in 6 s");
    assert_eq!(
        [0, 1500, 7500].map(|ms| look.sweep.turn(ms)),
        [0.0, 0.25, 0.25]
    );
    // Every name in `kinds` is a terrain type.
    let types = sf_data::terrain::TerrainTypes::embedded();
    for (name, _) in &look.kinds {
        assert!(types.id_of(name).is_some(), "{name}");
    }
}

/// What the picture costs (`--ignored --nocapture`): the whole of it and one cell of fog.
#[test]
#[ignore]
fn measure_the_painter() {
    let look = RadarLook::embedded();
    let grounds: Vec<Ground> = (0..128 * 128)
        .map(|i| grounds()[i / 128 % N * N + i % 128 % N])
        .collect();
    for side in [148, 202, 266, 404] {
        let best = |mut f: Box<dyn FnMut() + '_>| {
            let one = |_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e3
            };
            (0..15).map(one).fold(f64::MAX, f64::min)
        };
        let mut p = Painter::new(grounds.clone(), (128, 128));
        let lay = best(Box::new(|| p.lay_ground(&look, (side, side), 1.0)));
        let mut out = vec![0; (side * side * 4) as usize];
        let states = vec![FOG; 128 * 128];
        let fog = best(Box::new(|| drop(Fog::new((128, 128), &states))));
        let f = Fog::new((128, 128), &states);
        let whole = best(Box::new(|| {
            p.paint(&look, Some(&f), &[p.whole()], &mut out)
        }));
        let cell = best(Box::new(|| {
            p.paint(&look, Some(&f), &[p.part_of(50, 50)], &mut out)
        }));
        // One cell in each of two opposite corners: as one part on one thread, as before WP11.17m-4, and as two.
        let ends = [p.part_of(4, 4), p.part_of(123, 123)];
        let one = best(Box::new(|| {
            p.paint_rows(&look, Some(&f), ends[0].with(ends[1]), &mut out)
        }));
        let two = best(Box::new(|| p.paint(&look, Some(&f), &ends, &mut out)));
        // Fog that changes all over the map: the 36 groups of the minimap, on one thread and in bands.
        let groups: Vec<Part> = (0..36)
            .map(|g| (g % 6 * 21, g / 6 * 21))
            .map(|(x, y)| p.part_of(x, y).with(p.part_of(x + 20, y + 20)))
            .collect();
        let row = side as usize * 4;
        let single = best(Box::new(|| {
            for g in &groups {
                p.paint_rows(&look, Some(&f), *g, &mut out[g.y0 as usize * row..]);
            }
        }));
        let bands = best(Box::new(|| p.paint(&look, Some(&f), &groups, &mut out)));
        println!(
            "{side} px: ground {lay:.2} ms, fog {fog:.2}, paint {whole:.2}, one cell {cell:.3}, \
             two far cells {two:.3} (as one part {one:.2}), all over {bands:.2} (one thread {single:.2})"
        );
    }
}

/// Every number of the shipped look.
#[test]
fn the_shipped_look_is_pinned() {
    let c = |r, g, b, a| Color(r, g, b, a);
    let area = |fill, second, edge, pitch, stroke| Area {
        fill,
        second,
        edge,
        pitch,
        stroke,
    };
    let kinds = [
        ("grass", Ground::Open),
        ("road", Ground::Road),
        ("water", Ground::Water),
        ("rock", Ground::Rock),
        ("ore", Ground::Ore),
        ("bridge", Ground::Bridge),
    ];
    let want = RadarLook {
        kinds: kinds.map(|(n, g)| (n.to_owned(), g)).to_vec(),
        glass: (c(24, 74, 71, 255), c(13, 48, 49, 255)),
        grid: Grid {
            squares: 6,
            line: c(90, 190, 180, 20),
            rings: [160, 320, 480],
            ring: c(90, 190, 180, 30),
        },
        contour: Contour {
            swells: 5,
            step: 0.42,
            line: c(104, 196, 182, 66),
            every: 4,
            strong: c(104, 196, 182, 104),
            rock: 1.1,
            water: -1.3,
            reach_cells: 1.5,
        },
        water: area(
            c(30, 112, 168, 255),
            c(20, 84, 140, 255),
            c(112, 198, 232, 255),
            4.0,
            0.0,
        ),
        rock: area(
            c(62, 84, 78, 255),
            c(142, 166, 150, 255),
            c(176, 198, 182, 255),
            3.5,
            1.0,
        ),
        road: area(
            c(128, 150, 132, 70),
            c(0, 0, 0, 0),
            c(150, 172, 152, 60),
            4.0,
            0.0,
        ),
        bridge: area(
            c(206, 196, 160, 255),
            c(120, 110, 84, 255),
            c(236, 228, 196, 255),
            3.0,
            1.0,
        ),
        ore: Ore {
            fill: c(176, 92, 28, 235),
            grain: c(255, 172, 72, 255),
            grains: (120, 560),
            edge: c(244, 160, 70, 220),
            empty: 320,
        },
        unseen: Unseen {
            shroud: c(4, 13, 15, 255),
            fog: 500,
            fog_ore: 260,
        },
        marks: crate::radar_marks::MarksLook {
            large_structure: (90, 76),
            structure: (66, 58),
            vessel: (76, 66),
            vehicle: (64, 56),
            soldier: (42, 39),
            large_cells: 9,
            edge: 13,
            edge_alpha: 245,
            lift: 340,
            apart: 30,
            ghost: c(150, 160, 168, 255),
        },
        frame: crate::radar_marks::FrameLook {
            line: 15,
            shade: 10,
            line_colour: c(243, 247, 238, 255),
            shade_colour: c(3, 16, 15, 170),
            fill: c(240, 255, 250, 8),
        },
        sweep: crate::radar_marks::SweepLook {
            turn_ms: 6000,
            trail: 150,
            reach: 960,
            light: c(120, 240, 215, 21),
            unseen: 250,
        },
    };
    assert_eq!(RadarLook::embedded(), want);
}
