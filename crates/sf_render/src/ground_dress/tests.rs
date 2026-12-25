use super::*;
use crate::camera::{Camera, CameraConfig, DVec2};
use std::f64::consts::TAU;
use std::path::Path;

fn kit_rows() -> Vec<KitRow> {
    ron::from_str::<KitFile>(EMBEDDED_KIT).unwrap().pieces
}

/// The way along the ground (east, north) of a view ray for each metre it comes down, from the camera itself: `at` is the
/// place on a 16:9 screen, -1 to 1, y up.
fn ray(zoom: f64, at: (f64, f64)) -> (f64, f64) {
    let base = CameraConfig::default();
    let cfg = CameraConfig {
        map_size: DVec2::new(512.0, 512.0),
        ..base
    };
    let mut cam = Camera::new(cfg, 1920, 1080);
    cam.set_zoom(zoom);
    cam.set_focus(DVec2::new(256.0, 256.0));
    let px = DVec2::new((at.0 + 1.0) * 960.0, (1.0 - at.1) * 540.0);
    let hit = cam.ground_point(px).expect("the ray meets the ground");
    let eye = cam.eye();
    ((hit.x - eye.x) / eye.y, (eye.z - hit.y) / eye.y)
}

/// The rays through the edge of the screen.
fn edge_rays(zoom: f64) -> Vec<(f64, f64)> {
    let steps = || (0..=8).map(|i| f64::from(i) / 4.0 - 1.0);
    let sides = steps().flat_map(|v| [(-1.0, v), (1.0, v), (v, -1.0), (v, 1.0)]);
    sides.map(|at| ray(zoom, at)).collect()
}

/// A map drawn with `#` rock, `.` grass and `~` anything else.
struct Grid {
    rows: Vec<Vec<u8>>,
    /// The map the heights are read from; level without one.
    relief: Option<Map>,
}

impl Grid {
    fn new(rows: &[&str]) -> Grid {
        Grid {
            rows: rows.iter().map(|r| r.as_bytes().to_vec()).collect(),
            relief: None,
        }
    }

    fn of(map: &Map) -> Grid {
        let types = TerrainTypes::embedded();
        let (rock, grass) = (types.id_of("rock"), types.id_of("grass"));
        let layer = map.terrain().unwrap();
        let cell = |x, z| match layer.get(x, z) {
            id if id == rock => b'#',
            id if id == grass => b'.',
            _ => b'~',
        };
        let row = |z| (0..layer.width()).map(|x| cell(x, z)).collect();
        Grid {
            rows: (0..layer.height()).map(row).collect(),
            // A level map is told apart here: the tests ask for a height very often.
            relief: (!map.heights().iter().all(|h| *h == map.heights()[0])).then(|| map.clone()),
        }
    }

    /// The height of the ground, metres.
    fn height(&self, x: f64, z: f64) -> f64 {
        let at = |m: &Map| f64::from(m.height_at(x as f32, z as f32));
        self.relief.as_ref().map_or(0.0, at)
    }

    /// How far a view ray along (`e`, `n`) comes down from a point before it meets the ground.
    fn falls(&self, (x, y, z): (f64, f64, f64), (e, n): (f64, f64)) -> f64 {
        let over = |s: f64| y - s - self.height(x + e * s, z - n * s);
        let level = over(0.0).max(0.0);
        if self.relief.is_none() {
            return level;
        }
        let steps = (0..400).map(|i| f64::from(i) * 0.02);
        steps.into_iter().find(|s| over(*s) <= 0.0).unwrap_or(8.0)
    }

    /// What lies at a point in metres; `None` outside the map.
    fn at(&self, x: f64, z: f64) -> Option<u8> {
        let (cx, cz) = ((x / 4.0).floor(), (z / 4.0).floor());
        if cx < 0.0 || cz < 0.0 {
            return None;
        }
        self.rows.get(cz as usize)?.get(cx as usize).copied()
    }

    fn place(&self, d: &Dress) -> Vec<Put> {
        let (w, h) = (self.rows[0].len() as u32, self.rows.len() as u32);
        let cell = |x: u32, z: u32| {
            let c = self.rows[z as usize][x as usize];
            (c == b'#', c == b'.')
        };
        place_on(w, h, cell, d, &Kit::new(d))
    }

    /// How far a point lies from the nearest rock or the outside of the map, metres, at most 9.
    fn off_rock(&self, x: f64, z: f64) -> f64 {
        let (cx, cz) = ((x / 4.0).floor(), (z / 4.0).floor());
        let gap = |v: f64, c: f64| (c * 4.0 - v).max(v - (c + 1.0) * 4.0).max(0.0);
        let near = |i: i32| {
            let (nx, nz) = (cx + f64::from(i % 5 - 2), cz + f64::from(i / 5 - 2));
            let free = matches!(self.at(nx * 4.0 + 2.0, nz * 4.0 + 2.0), Some(c) if c != b'#');
            (!free).then(|| gap(x, nx).hypot(gap(z, nz)))
        };
        (0..25).filter_map(near).fold(9.0, f64::min)
    }
}

/// The corners of a piece on the map: (east, height, south) in metres, the height over that of the ground at its origin. The turn as `Motion` turns a model.
fn corners(p: &Put, rows: &[KitRow]) -> Vec<(f64, f64, f64)> {
    let (s, c) = (f64::from(p.turn) / 16.0 * TAU).sin_cos();
    let k = f64::from(p.size) / 1e6;
    let at = |&(x, y, z): &(i64, i64, i64)| {
        let (x, y, z) = (x as f64 * k, y as f64 * k, z as f64 * k);
        (
            f64::from(p.x) / 1000.0 + x * c - z * s,
            y - f64::from(p.sunk) / 1000.0,
            f64::from(p.z) / 1000.0 + x * s + z * c,
        )
    };
    rows[usize::from(p.piece)].hull_mm.iter().map(at).collect()
}

/// The rules of `docs/rules/ground_dress.md` for every piece of a map, worked out anew from the camera and the corners of the
/// models; what is wrong, in words.
fn faults(g: &Grid, puts: &[Put], d: &Dress) -> Vec<String> {
    let rows = kit_rows();
    let at_30 = edge_rays(0.30);
    let at_0 = edge_rays(0.0);
    let mut out = Vec::new();
    // Rounding of the outline to whole millimetres.
    const SLACK: f64 = 0.01;
    for p in puts {
        let mut bad = |what: String| out.push(format!("{what}: {p:?}"));
        let base = g.height(f64::from(p.x) / 1000.0, f64::from(p.z) / 1000.0);
        for (x, y, z) in corners(p, &rows) {
            // Over the ground right there.
            let up = y + base - g.height(x, z);
            // The under side of the models lies 3 cm and more below their origin.
            let k = f64::from(p.size) / 1000.0;
            if y < -0.029 * k - f64::from(p.sunk) / 1000.0 + 1e-6 && up > 0.01 {
                bad(format!("hangs {up:.2} m above the ground"));
            }
            if p.piece == SCREE {
                match g.at(x, z) {
                    Some(b'#' | b'.') => {}
                    c => bad(format!("scree on {c:?}")),
                }
                let off = g.off_rock(x, z);
                if off > f64::from(d.scree.over as i32) / 1000.0 + 0.02 {
                    bad(format!("a stone {off:.2} m from the rock"));
                }
                if off > 0.0 && up > 0.16 {
                    bad(format!("a stone {up:.2} m high where units walk"));
                }
                continue;
            }
            // Nudged to the middle of the piece, so that a side on the border itself passes.
            let nudge = |v: f64, mid: i32| v + (f64::from(mid) / 1000.0 - v).signum() * SLACK;
            let (x, z) = (nudge(x, p.x), nudge(z, p.z));
            if g.at(x, z) != Some(b'#') {
                bad(format!("stands on {:?}", g.at(x, z)));
            }
            for (e, n) in &at_30 {
                let y = g.falls((x, y + base, z), (*e, *n));
                for part in [0.3, 0.6, 1.0] {
                    let (x, z) = (x + e * y * part, z - n * y * part + SLACK);
                    if g.off_rock(x, z) > 0.06 {
                        bad(format!("hides ground at zoom 0.30 along ({e:.2}, {n:.2})"));
                    }
                }
            }
            for (e, n) in &at_0 {
                let y = g.falls((x, y + base, z), (*e, *n));
                let hidden = g.off_rock(x + e * y, z - n * y);
                if hidden > 2.0 {
                    bad(format!("hides {hidden:.2} m of ground at zoom 0"));
                }
                // A soldier's waist.
                let y = y - 0.9;
                if y > 0.0 && g.off_rock(x + e * y, z - n * y) > 0.06 {
                    bad(format!("hides a soldier above the waist at zoom 0, {y:.2}"));
                }
            }
        }
    }
    out.truncate(12);
    out
}

/// The share of the rock (points half a metre apart) that a piece other than scree, and that any piece, stands on.
fn cover(g: &Grid, puts: &[Put]) -> [f64; 2] {
    cover_of(g, puts, |_, _| true)
}

/// [`cover`] of the cells `of` says yes to.
fn cover_of(g: &Grid, puts: &[Put], of: impl Fn(usize, usize) -> bool) -> [f64; 2] {
    let d = Dress::embedded();
    let kit = Kit::new(&d);
    let mut all = 0;
    let mut under = [0; 2];
    let forms: Vec<(bool, Vec<P2>)> = puts
        .iter()
        .map(|p| {
            let on = |q: &P2| p.on_map(*q, i64::from(p.size));
            (
                p.piece == SCREE,
                outline(kit.form(p).foot.iter().map(on).collect()),
            )
        })
        .collect();
    for (cz, row) in g.rows.iter().enumerate() {
        for cx in (0..row.len()).filter(|&x| row[x] == b'#' && of(x, cz)) {
            for i in 0..64 {
                let at = (
                    cx as i64 * CELL + i % 8 * 500 + 250,
                    cz as i64 * CELL + i / 8 * 500 + 250,
                );
                let on =
                    |v: &Vec<P2>| (0..v.len()).all(|k| cross(v[k], v[(k + 1) % v.len()], at) >= 0);
                all += 1;
                under[0] += i32::from(forms.iter().any(|(scree, v)| !scree && on(v)));
                under[1] += i32::from(forms.iter().any(|(_, v)| on(v)));
            }
        }
    }
    under.map(|n| f64::from(n) / f64::from(all))
}

/// Outlines, each with the least share of it that pieces other than scree cover.
fn outlines() -> Vec<(&'static str, Grid, f64)> {
    let g = Grid::new;
    let big = "...####################...";
    let empty = "..........................";
    let mut large = vec![big; 16];
    large.insert(0, empty);
    large.push(empty);
    vec![
        (
            "one cell",
            g(&[".....", ".....", "..#..", ".....", "....."]),
            0.20,
        ),
        (
            "strip east",
            g(&["..........", ".########.", ".........."]),
            0.20,
        ),
        (
            "strip south",
            g(&["...", ".#.", ".#.", ".#.", ".#.", ".#.", ".#.", "..."]),
            0.20,
        ),
        (
            "2 wide east",
            g(&["..........", ".########.", ".########.", ".........."]),
            0.45,
        ),
        (
            "2 wide south",
            g(&["....", ".##.", ".##.", ".##.", ".##.", ".##.", "...."]),
            0.40,
        ),
        (
            "3 wide",
            g(&[".......", ".#####.", ".#####.", ".#####.", "......."]),
            0.55,
        ),
        ("2 x 2", g(&["....", ".##.", ".##.", "...."]), 0.40),
        (
            "L",
            g(&[
                "........", ".##.....", ".##.....", ".##.....", ".######.", ".######.", "........",
            ]),
            0.45,
        ),
        (
            "ring",
            g(&[
                "..........",
                ".########.",
                ".########.",
                ".##....##.",
                ".##....##.",
                ".########.",
                ".########.",
                "..........",
            ]),
            0.40,
        ),
        (
            "diagonal",
            g(&["#.....", ".#....", "..#...", "...#..", "....#."]),
            0.10,
        ),
        (
            "across the edge",
            g(&["##....", "##....", "##....", "......", "...###"]),
            0.25,
        ),
        (
            "bays",
            g(&[
                "#.#.#.#.", "........", "#..#..#.", "#..#..#.", "........", "##.##.##",
            ]),
            0.20,
        ),
        ("whole map", g(&["######"; 6]), 0.80),
        (
            "edge",
            g(&["###...", "####..", "###...", "......", "..####", "..####"]),
            0.50,
        ),
        (
            "by water, road and ore",
            g(&["~~~~~~~~", "~####~~~", "~####~..", "~####~..", "~~~~~~.."]),
            0.55,
        ),
        // A big rock: its middle is open ground (`the_middle_of_a_big_rock_is_open_ground_with_groups`).
        ("large", Grid::new(&large), 0.50),
    ]
}

#[test]
fn the_rules_hold_on_every_outline() {
    let d = Dress::embedded();
    for (name, g, least) in outlines() {
        let puts = g.place(&d);
        let bad = faults(&g, &puts, &d);
        assert!(bad.is_empty(), "{name}: {bad:#?}");
        let [stone, any] = cover(&g, &puts);
        println!(
            "{name}: {} pieces, {stone:.2} covered, {any:.2} with scree",
            puts.len()
        );
        assert!(
            stone >= least,
            "{name}: only {stone:.2} of the rock is covered"
        );
        assert_eq!(puts, g.place(&d), "{name}: the same rock, the same list");
    }
}

/// How many cells (a diagonal counts one) the nearest one that is no rock lies away, at most 4.
fn cells_in(g: &Grid, x: usize, z: usize) -> i32 {
    let rock = |dx: i32, dz: i32| {
        let at = |v: usize, d: i32| (v as i32 + d) as f64 * 4.0 + 2.0;
        g.at(at(x, dx), at(z, dz)) == Some(b'#')
    };
    let ring = |r: i32| (-r..=r).all(|a| rock(a, -r) && rock(a, r) && rock(-r, a) && rock(r, a));
    (1..4).find(|r| !ring(*r)).unwrap_or(4)
}

/// The middle of a big rock is no closed floor and no bare one: between a quarter and six tenths of what lies 12 m or more
/// from every border is under pieces that are not scree, and the groups differ: in their turn, their size and their depth.
#[test]
fn the_middle_of_a_big_rock_is_open_ground_with_groups() {
    let d = Dress::embedded();
    let large = outlines().pop().unwrap().1;
    for (name, g) in [
        ("large", large),
        ("m4", Grid::of(&map("m4"))),
        ("m6", Grid::of(&map("m6"))),
    ] {
        let puts = g.place(&d);
        let inner = |x: usize, z: usize| cells_in(&g, x, z) == 4;
        let near: Vec<Put> = puts.iter().filter(|p| p.piece != SCREE).copied().collect();
        let [stone, _] = cover_of(&g, &near, inner);
        println!("{name}: {stone:.2} of the middle covered");
        assert!((0.25..0.60).contains(&stone), "{name}: {stone:.2}");
        let caps: Vec<&Put> = near
            .iter()
            .filter(|p| p.piece <= CAP_B && inner(p.x as usize / 4000, p.z as usize / 4000))
            .collect();
        let kinds = |f: fn(&Put) -> u16| {
            let all: std::collections::BTreeSet<u16> = caps.iter().map(|p| f(p)).collect();
            all.len()
        };
        let least = caps.len().min(10) / 2;
        assert!(least >= 2, "{name}: {} caps", caps.len());
        assert!(kinds(|p| u16::from(p.turn)) >= least, "{name}: turns");
        assert!(kinds(|p| p.size / 100) >= least.min(4), "{name}: sizes");
        assert!(kinds(|p| p.sunk / 100) >= least.min(4), "{name}: depths");
    }
}

/// A place in the open middle of a big rock a tank gets to from the ground beside it, if there is one: metres. Worked out from the
/// models on a mesh of half a metre. A tank is a disc three metres wide; what is less than 0.25 m high does not hold it up. It is
/// in when it stands 5 m or more from the border with twice the room it needs round it.
fn way_in(g: &Grid, puts: &[Put]) -> Option<(f64, f64)> {
    let rows = kit_rows();
    let (w, h) = (g.rows[0].len() * 8, g.rows.len() * 8);
    let point = |i: usize| ((i % w) as f64 / 2.0 + 0.1, (i / w) as f64 / 2.0 + 0.1);
    // Metres from each point to the nearest piece, as far as 4.
    let mut room = vec![4.0_f64; w * h];
    for p in puts.iter().filter(|p| p.piece != SCREE) {
        let v = corners(p, &rows);
        if v.iter().all(|c| c.1 < 0.25) {
            continue;
        }
        let mm = |c: &(f64, f64, f64)| ((c.0 * 1e3) as i64, (c.2 * 1e3) as i64);
        let o: Vec<(f64, f64)> = outline(v.iter().map(mm).collect())
            .iter()
            .map(|q| (q.0 as f64 / 1e3, q.1 as f64 / 1e3))
            .collect();
        let (cx, cz) = (f64::from(p.x) / 1e3, f64::from(p.z) / 1e3);
        for i in 0..32 * 32 * 4 {
            let (dx, dz) = (i % 64, i / 64);
            let (x, z) = ((cx * 2.0) as i64 - 32 + dx, (cz * 2.0) as i64 - 32 + dz);
            if x < 0 || z < 0 || x >= w as i64 || z >= h as i64 {
                continue;
            }
            let k = z as usize * w + x as usize;
            let at = point(k);
            let mut in_it = true;
            let mut far = f64::MAX;
            for (n, a) in o.iter().enumerate() {
                let b = o[(n + 1) % o.len()];
                let (ux, uz) = (b.0 - a.0, b.1 - a.1);
                let (vx, vz) = (at.0 - a.0, at.1 - a.1);
                in_it &= ux * vz - uz * vx >= 0.0;
                let t = ((ux * vx + uz * vz) / (ux * ux + uz * uz)).clamp(0.0, 1.0);
                far = far.min((vx - ux * t).hypot(vz - uz * t));
            }
            room[k] = room[k].min(if in_it { 0.0 } else { far });
        }
    }
    let rock = |k: usize| g.at(point(k).0, point(k).1) == Some(b'#');
    // From the border inward, outside the map not counted.
    let border = |k: usize| {
        let (x, z) = point(k);
        let (cx, cz) = ((x / 4.0).floor(), (z / 4.0).floor());
        let gap = |v: f64, c: f64| (c * 4.0 - v).max(v - (c + 1.0) * 4.0).max(0.0);
        let cells = (0..25).map(|i| (cx + f64::from(i % 5 - 2), cz + f64::from(i / 5 - 2)));
        cells
            .filter(|c| matches!(g.at(c.0 * 4.0 + 2.0, c.1 * 4.0 + 2.0), Some(t) if t != b'#'))
            .map(|c| gap(x, c.0).hypot(gap(z, c.1)))
            .fold(9.0, f64::min)
    };
    let mut been = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h)
        .filter(|&k| rock(k) && room[k] >= 1.5 && border(k) <= 0.5)
        .collect();
    while let Some(k) = stack.pop() {
        if std::mem::replace(&mut been[k], true) {
            continue;
        }
        if room[k] >= 4.0 && border(k) >= 5.0 {
            return Some(point(k));
        }
        let (x, z) = (k % w, k / w);
        let mut go = |to: usize| {
            if !been[to] && rock(to) && room[to] >= 1.5 {
                stack.push(to);
            }
        };
        if x > 0 {
            go(k - 1)
        }
        if x + 1 < w {
            go(k + 1)
        }
        if z > 0 {
            go(k - w)
        }
        if z + 1 < h {
            go(k + w)
        }
    }
    None
}

/// A big rock is impassable, and looks it: seen from the ground beside it no opening of the rim is wide enough for a tank. On the
/// shipped maps with a big rock (`m4` at its north border and `m6` at its right one had such openings) and on a bare one.
#[test]
fn no_tank_finds_a_way_into_a_big_rock() {
    let d = Dress::embedded();
    let large = outlines().pop().unwrap().1;
    // The measure itself: without pieces there is a way in.
    assert!(way_in(&large, &[]).is_some());
    let mut all = vec![("large", large)];
    all.extend(["m4", "m6", "m7", "f1_m01"].map(|m| (m, Grid::of(&map(m)))));
    for (name, g) in all {
        // As the game places them.
        let puts = match name {
            "large" => g.place(&d),
            m => place(&map(m), &d, &Kit::new(&d)),
        };
        assert_eq!(way_in(&g, &puts), None, "{name}: a way in, metres");
    }
}

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn map(name: &str) -> Map {
    Map::load(&assets().join("maps").join(name)).unwrap()
}

/// The maps of the game, and that the list is the same on every machine: a number over every field of every piece.
#[test]
fn the_rules_hold_on_the_maps_and_the_lists_are_pinned() {
    const PINS: [(&str, usize, u64); 8] = [
        ("f1_m01", 495, 0x476d_9a3a_251c_70ca),
        ("m1", 427, 0x4121_ac3e_61c6_c9a0),
        ("m2", 703, 0xc576_e25d_b67c_ffd5),
        ("m3", 180, 0x94f0_4fc0_dd3d_380d),
        ("m4", 763, 0x42c6_0f3c_e4cf_1209),
        ("m5", 120, 0x653e_ea27_9afd_4c81),
        ("m6", 3332, 0x5829_4e41_aed4_c3a9),
        ("m7", 1020, 0x8445_9de5_b057_6649),
    ];
    let d = Dress::embedded();
    let kit = Kit::new(&d);
    let mut real = Vec::new();
    for (name, ..) in PINS {
        let map = map(name);
        let puts = place(&map, &d, &kit);
        let g = Grid::of(&map);
        let bad = faults(&g, &puts, &d);
        assert!(bad.is_empty(), "{name}: {bad:#?}");
        let sunk = |k: u8| puts.iter().filter(|p| p.piece == k).map(|p| p.sunk).max();
        println!(
            "{name}: {} pieces, deepest scree {:?}",
            puts.len(),
            sunk(SCREE)
        );
        if name != "m6" {
            println!(
                "{name}: {} pieces, {:.2?} covered",
                puts.len(),
                cover(&g, &puts)
            );
        }
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        for p in &puts {
            for v in [
                i32::from(p.piece),
                p.x,
                p.z,
                i32::from(p.turn),
                i32::from(p.size),
                i32::from(p.sunk),
            ] {
                h = (h ^ u64::from(v as u32)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        real.push((name, puts.len(), h));
    }
    assert_eq!(real, PINS, "{real:#x?}");
}

/// The rays of the file are those of the camera, and no ray of the screen at zoom 0.30 or farther out goes on farther.
#[test]
fn the_rays_are_the_corners_of_the_screen_at_zoom_030() {
    let ((fe, fn_), (ne, nn)) = Dress::embedded().rays;
    let mm = |v: f64| (v * 1000.0).round() as i64;
    let (up, down, out) = (
        ray(0.30, (1.0, 1.0)),
        ray(0.30, (1.0, -1.0)),
        ray(1.0, (1.0, -1.0)),
    );
    let real = [up.0, up.1, down.0, out.1].map(mm);
    let same = real
        .iter()
        .zip([fe, fn_, ne, nn])
        .all(|(a, b)| (a - b).abs() <= 2);
    assert!(same, "{real:?}");
    let hides = outline(vec![(0, 0), (-fe, -fn_), (fe, -fn_), (-ne, -nn), (ne, -nn)]);
    for zoom in [0.30, 0.45, 0.60, 0.80, 1.0] {
        for (e, n) in edge_rays(zoom) {
            // The outline of the rays, a finger wider.
            let at = (mm(e) * 990 / 1000, -mm(n) * 990 / 1000 - 3);
            let inside =
                (0..hides.len()).all(|k| cross(hides[k], hides[(k + 1) % hides.len()], at) >= 0);
            assert!(inside, "zoom {zoom}: ({e:.3}, {n:.3})");
        }
    }
}

/// What [`Placer::fits`] counts on when it lets a piece deep in the rock pass unseen.
#[test]
fn no_piece_reaches_farther_than_two_cells() {
    let d = Dress::embedded();
    for form in Kit::new(&d).forms[..usize::from(SCREE)].iter().flatten() {
        for &(x, z) in form.foot.iter().chain(&form.hides) {
            let far = x.abs().max(z.abs()) * d.sizes[0] / 1000;
            assert!(far <= 2 * CELL, "{far} mm");
        }
    }
}

/// The ways a rock is put together: a corner at every outer corner of a rock that is broad enough, the two ledges by turns, no
/// piece beside its twin, knolls far apart, scree with gaps.
#[test]
fn a_large_rock_is_put_together_by_the_rules() {
    let d = Dress::embedded();
    let (_, g, _) = outlines().pop().unwrap();
    let puts = g.place(&d);
    let of = |k: u8| puts.iter().filter(move |p| p.piece == k);
    let apart = |p: &Put, x: i32, z: i32| f64::from(p.x - x).hypot(f64::from(p.z - z));
    for (x, z) in [
        (12_000, 4000),
        (92_000, 4000),
        (12_000, 68_000),
        (92_000, 68_000),
    ] {
        assert!(
            of(CORNER).any(|p| apart(p, x, z) < 6500.0),
            "no corner at {x} {z}"
        );
    }
    for (i, p) in puts.iter().enumerate() {
        for q in &puts[..i] {
            let turns = i32::from(p.turn).abs_diff(i32::from(q.turn));
            let twin = p.piece == q.piece && p.piece != KNOLL && turns.min(16 - turns) < 3;
            assert!(!twin || apart(p, q.x, q.z) >= 8000.0, "{p:?} beside {q:?}");
        }
    }
    let knolls: Vec<&Put> = of(KNOLL).collect();
    assert!((2..=30).contains(&knolls.len()), "{} knolls", knolls.len());
    for (i, p) in knolls.iter().enumerate() {
        for q in &knolls[..i] {
            assert!(apart(p, q.x, q.z) >= 11_000.0, "{p:?} {q:?}");
        }
    }
    // Along the south border the two ledges take turns, 3 to 8 m apart.
    let mut south: Vec<&Put> = puts
        .iter()
        .filter(|p| [LEDGE_A, LEDGE_B].contains(&p.piece) && p.z > 63_500)
        .collect();
    south.sort_by_key(|p| p.x);
    assert!(south.len() >= 10, "{} ledges", south.len());
    let turns = south
        .windows(2)
        .filter(|w| w[0].piece != w[1].piece)
        .count();
    assert!(
        turns * 10 >= (south.len() - 1) * 7,
        "{turns} changes in {}",
        south.len()
    );
    let both = [of(CAP).count(), of(CAP_B).count()];
    assert!(
        both[0] * 3 > both[1] && both[1] * 3 > both[0],
        "caps {both:?}"
    );
    let sizes: std::collections::BTreeSet<u16> = of(CAP).chain(of(CAP_B)).map(|p| p.size).collect();
    assert!(sizes.len() >= 3, "{sizes:?}");
    // Scree: some along every border, not a closed ring.
    let foot = of(SCREE).filter(|p| p.z > 66_000).count();
    assert!((8..24).contains(&foot), "{foot} heaps along 80 m");
}

#[test]
fn a_map_without_rock_and_a_switched_off_dress_give_nothing() {
    let d = Dress::embedded();
    assert!(Grid::new(&["....", "...."]).place(&d).is_empty());
    let off = Dress {
        enabled: false,
        ..d
    };
    assert!(Grid::new(&["####"; 4]).place(&off).is_empty());
}

#[test]
fn a_bad_file_is_refused_with_the_name_of_the_field() {
    let bad = |from: &str, to: &str| {
        assert!(EMBEDDED_GROUND_DRESS.contains(from), "{from}");
        Dress::parse(&EMBEDDED_GROUND_DRESS.replacen(from, to, 1)).unwrap_err()
    };
    for (from, to, name) in [
        ("rock: \"rock\"", "rock: \"granite\"", "granite"),
        ("foot_on: [\"grass\"]", "foot_on: [\"rock\"]", "foot_on"),
        ("((1358, 1728)", "((1358, -1001)", "rays"),
        ("[1000, 900,", "[900, 1000,", "sizes"),
        ("[1000, 900, 800, 700, 600, 500]", "[]", "sizes"),
        ("600, 500]", "600, 100]", "sizes"),
        ("turns: 3", "turns: 9", "same.turns"),
        ("wander: 900", "wander: 9000", "caps.wander"),
        ("step: (4000, 5500)", "step: (5500, 4000)", "ledges.step"),
        ("apart: 11000", "apart: 10", "knolls.apart"),
        ("over: 1500", "over: 1501", "scree.over"),
        (
            "middle: (-1900, 500)",
            "middle: (500, -900)",
            "scree.middle",
        ),
        ("sunk: 110", "sunk: 900", "scree.sunk"),
        ("gaps: 330", "gap: 330", "gap"),
        ("from: (1500, 9500)", "from: (9500, 1500)", "groups.from"),
        ("wander: 4500", "wander: 6501", "groups.wander"),
        ("rim: 750", "rim: 1001", "groups.rim"),
        ("sizes: (650, 1400)", "sizes: (650, 1501)", "groups.sizes"),
        ("wide: 3000", "wide: 400", "rim.wide"),
        ("sizes: (500, 850)", "sizes: (850, 500)", "rim.sizes"),
        ("sunk: 480", "sunk: 4800", "caps.sunk"),
        ("enabled: true,", "", "enabled"),
    ] {
        let e = bad(from, to);
        assert!(e.contains(name), "{to}: {e}");
    }
}

/// How long the placing takes; a measurement (`--ignored --nocapture`, in release).
#[test]
#[ignore = "measures"]
fn time_of_the_placing() {
    for name in ["m2", "m6", "playfield256"] {
        let map = map(name);
        let d = Dress::embedded();
        let mut ms = Vec::new();
        let mut n = 0;
        for _ in 0..15 {
            let t = std::time::Instant::now();
            n = place(&map, &d, &Kit::new(&d)).len();
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        ms.sort_by(f64::total_cmp);
        println!(
            "{name}: {n} pieces, median {:.2} ms, worst {:.2} ms",
            ms[7], ms[14]
        );
    }
}
