use super::*;

const LAND: u8 = 0;
const WATER: u8 = 2;
const BRIDGE: u8 = 5;

/// The border of the cells itself.
const PLAIN: Line = Line {
    round_m: 0,
    wave_m: 10.0,
    wander_m: 0.0,
    most_m: 0.0,
    tear_m: 0.0,
    mud_m: 1.0,
    mud_torn_m: 0.0,
    lit_level: 0.0,
};

fn plain(layer: &TerrainLayer) -> Option<WaterMap> {
    let line = ShoreLine::new(layer, WATER, &[BRIDGE], &PLAIN);
    build(layer, WATER, &[BRIDGE], &line)
}

/// A map of `w` x `h` cells.
fn map_of(w: u32, h: u32, id: impl Fn(u32, u32) -> u8) -> WaterMap {
    let ids = (0..w * h).map(|i| id(i % w, i / w)).collect();
    let layer = TerrainLayer::new(w, h, ids).unwrap();
    plain(&layer).unwrap()
}

/// A river of four cells along x (rows 8 to 11), from edge to edge.
fn river(_x: u32, y: u32) -> u8 {
    if (8..12).contains(&y) { WATER } else { LAND }
}

#[test]
fn a_map_without_water_has_no_map_of_it() {
    let layer = TerrainLayer::new(4, 4, vec![LAND; 16]).unwrap();
    assert!(plain(&layer).is_none());
}

#[test]
fn the_distance_grows_out_from_the_shore_and_is_negative_on_land() {
    let m = map_of(20, 20, river);
    assert_eq!((m.width, m.height), (80, 80));
    // The shore lies at z = 32 and 48.
    for (z, want) in [(33, 1.5), (36, 4.5), (39, 7.5), (40, 7.5), (46, 1.5)] {
        assert!(
            (m.shore_m(40, z) - want).abs() < 0.05,
            "{z}: {}",
            m.shore_m(40, z)
        );
    }
    for (z, want) in [(31, -0.5), (29, -2.5), (48, -0.5), (20, -4.0)] {
        assert!(
            (m.shore_m(40, z) - want).abs() < 0.05,
            "{z}: {}",
            m.shore_m(40, z)
        );
    }
    // The edge of the map is no shore.
    assert!((m.shore_m(0, 39) - 7.5).abs() < 0.05);
}

#[test]
fn wide_water_stops_counting_at_the_far_end() {
    let m = map_of(20, 20, |_, y| if y < 14 { WATER } else { LAND });
    assert!((m.shore_m(40, 10) - FAR_M).abs() < 0.05);
    assert!((m.shore_m(40, 50) - 5.5).abs() < 0.05);
}

#[test]
fn a_bridge_is_no_shore_and_the_current_goes_through() {
    let m = map_of(20, 20, |x, y| match river(x, y) {
        WATER if (9..11).contains(&x) => BRIDGE,
        id => id,
    });
    let open = map_of(20, 20, river);
    // The current is the same all over. The distances are too, but at the bridge.
    for (x, y) in (0..80).flat_map(|y| (0..80).map(move |x| (x, y))) {
        assert_eq!(m.current(x, y), open.current(x, y), "{x}, {y}");
        let beside = (32..48).contains(&x);
        assert!(
            beside || m.shore_m(x, y) == open.shore_m(x, y),
            "{x}, {y}: {} and {}",
            m.shore_m(x, y),
            open.shore_m(x, y)
        );
    }
}

#[test]
fn a_river_runs_along_itself_one_way() {
    let along_x = map_of(20, 20, river);
    let along_z = map_of(20, 20, |x, y| river(y, x));
    let way = along_x.current(40, 40)[0].signum();
    let down = along_z.current(40, 40)[1].signum();
    for t in (4..76).step_by(4) {
        let c = along_x.current(t, 40);
        assert!(c[0] * way > 0.9 && c[1].abs() < 0.2, "{t}: {c:?}");
        let c = along_z.current(40, t);
        assert!(c[1] * down > 0.9 && c[0].abs() < 0.2, "{t}: {c:?}");
    }
    // Land has none, and the water is slower at the bank.
    assert_eq!(along_x.current(40, 10), [0.0, 0.0]);
    assert!(along_x.current(40, 32)[0].abs() < 0.8);
}

/// Through a bend the current turns with the water and never against it: down one arm and out of the other.
#[test]
fn the_current_turns_with_a_bend() {
    let m = map_of(24, 24, |x, y| {
        let down = (4..8).contains(&x) && y < 16;
        let right = (12..16).contains(&y) && x >= 4;
        if down || right { WATER } else { LAND }
    });
    let (down, right) = (m.current(24, 16)[1], m.current(72, 56)[0]);
    println!("down the first arm {down:.2}, along the second {right:.2}");
    assert!(down.abs() > 0.9 && right.abs() > 0.9);
    assert!(down * right > 0.0, "in at one end and out at the other");
}

/// The water parts before an island and goes past it on both sides.
#[test]
fn the_current_goes_round_an_island() {
    let m = map_of(30, 20, |x, y| {
        let island = (12..18).contains(&x) && (8..12).contains(&y);
        if (4..16).contains(&y) && !island {
            WATER
        } else {
            LAND
        }
    });
    let way = m.current(20, 40)[0].signum();
    for z in [24, 56] {
        assert!(
            m.current(60, z)[0] * way > 0.8,
            "{z}: {:?}",
            m.current(60, z)
        );
    }
}

#[test]
fn a_pond_has_no_current() {
    let m = map_of(20, 20, |x, y| {
        if (6..14).contains(&x) && (6..14).contains(&y) {
            WATER
        } else {
            LAND
        }
    });
    assert!((m.shore_m(40, 40) - FAR_M).abs() < 0.05);
    for (x, y) in (24..56).flat_map(|y| (24..56).map(move |x| (x, y))) {
        assert_eq!(m.current(x, y), [0.0, 0.0]);
    }
}

/// The current is the same however often it is worked out, and does not depend on more than the layer.
#[test]
fn the_same_layer_gives_the_same_map() {
    assert_eq!(map_of(20, 20, river), map_of(20, 20, river));
}

#[test]
fn a_part_of_the_map_is_wet_when_water_or_its_shore_lies_in_it() {
    let m = map_of(24, 24, river);
    // Cells of water: z 32 to 48; a cell round it may show the torn line of the shore.
    assert!(m.wet_in([0.0, 32.0], [32.0, 64.0]));
    assert!(
        m.wet_in([0.0, 0.0], [32.0, 32.0]),
        "the row above touches it"
    );
    assert!(!m.wet_in([0.0, 0.0], [32.0, 28.0]));
    assert!(!m.wet_in([0.0, 64.0], [32.0, 96.0]));
}

/// What floats is in the fourth channel: 1 m inside it to 3 m out, in steps of 1/64 m; the rest of the map stays as it was.
#[test]
fn the_map_knows_how_far_the_floats_are() {
    let map = WaterMap {
        width: 12,
        height: 8,
        rgba: [9, 8, 7, 255].repeat(96),
        wet: vec![true; 6],
        cells: [3, 2],
    };
    let mut with = map.clone();
    with.stand_in(&[[[4.0, 2.0], [8.0, 5.0]]]);
    let far = |x: u32, y: u32| with.rgba[((y * 12 + x) * 4 + 3) as usize];
    // 0.5 m inside, 0.5 m and 1.5 m out, then more than 3 m.
    assert_eq!(
        [far(4, 3), far(3, 3), far(2, 3), far(0, 3)],
        [32, 96, 159, 255]
    );
    let rest = |m: &WaterMap| {
        m.rgba
            .chunks(4)
            .map(|t| [t[0], t[1], t[2]])
            .collect::<Vec<_>>()
    };
    assert_eq!(rest(&map), rest(&with));
}

/// The line that is drawn on every shipped map keeps within 1 m of the border of the cells, the fine tear of the edge included: what stands
/// on a cell stands in what is drawn there. At the ends of the bridges it is the border itself. And it is no staircase: it leaves the
/// border by more than half a metre on a good part of its length.
#[test]
fn the_line_of_every_map_keeps_to_its_cells() {
    let looks = crate::terrain_look::TerrainLooks::embedded();
    let look = looks.water().unwrap().line;
    let types = sf_data::terrain::TerrainTypes::embedded();
    let (water, bridge) = (
        types.id_of("water").unwrap(),
        types.id_of("bridge").unwrap(),
    );
    let maps = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps");
    let (mut seen, mut ends, mut all, mut away) = (0, 0, 0, 0);
    for entry in std::fs::read_dir(maps).unwrap() {
        let path = entry.unwrap().path();
        let Ok(map) = sf_data::map::Map::load(&path) else {
            continue;
        };
        let Some(layer) = map.terrain().filter(|l| l.ids().contains(&water)) else {
            continue;
        };
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let line = ShoreLine::new(layer, water, &[bridge], &look);
        let (w, h) = (layer.width() as i32, layer.height() as i32);
        let id = |x: i32, y: i32| {
            let inside = (0..w).contains(&x) && (0..h).contains(&y);
            inside.then(|| layer.get(x as u32, y as u32).unwrap())
        };
        let (mut shore, mut off) = (0, 0);
        for (cx, cy) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
            let own = id(cx, cy).unwrap();
            if own == bridge {
                continue;
            }
            let other = |i: u8| i != bridge && (i == water) != (own == water);
            let around: Vec<(i32, i32)> = (-1..=1)
                .flat_map(|oy| (-1..=1).map(move |ox| (cx + ox, cy + oy)))
                .collect();
            let of = |is: &dyn Fn(u8) -> bool| -> Vec<(i32, i32)> {
                let mut at = around.clone();
                at.retain(|&(x, y)| id(x, y).is_some_and(is));
                at
            };
            let (others, bridges) = (of(&other), of(&|i| i == bridge));
            if others.is_empty() {
                continue;
            }
            for (i, j) in (0..=16).flat_map(|j| (0..=16).map(move |i| (i, j))) {
                let p = [
                    (cx * 4) as f32 + i as f32 / 4.0,
                    (cy * 4) as f32 + j as f32 / 4.0,
                ];
                let far = |cells: &[(i32, i32)]| {
                    let gap = |v: f32, c: i32| {
                        let low = (c * 4) as f32;
                        (low - v).max(v - low - 4.0).max(0.0)
                    };
                    let all = cells.iter().map(|&(x, y)| gap(p[0], x).hypot(gap(p[1], y)));
                    all.fold(9.0, f32::min)
                };
                let out = line.at(p[0], p[1]) * if own == water { 1.0 } else { -1.0 };
                let from = far(&others);
                if from > 1.0 {
                    let worst = out - look.tear_m;
                    assert!(worst > 0.0, "{name} {p:?}: {from} from the border, {out}");
                }
                if from == 0.0 {
                    shore += 1;
                    off += i32::from(out.abs() > 0.5);
                }
                if far(&bridges) == 0.0 && from == 0.0 {
                    assert!(
                        out.abs() < 0.3,
                        "{name} {p:?}: {out} at the end of a bridge"
                    );
                    ends += 1;
                }
            }
        }
        println!("{name}: {off} of {shore} points of the border lie over 0.5 m from the line");
        (all, away) = (all + shore, away + off);
        seen += 1;
    }
    assert!(seen >= 3 && ends > 0, "{seen} maps, {ends}");
    assert!(away * 10 > all, "{away} of {all}");
}
