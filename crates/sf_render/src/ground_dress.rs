//! Where the pieces of the rock outcrop kit stand on a map (WP11.20d-2, `docs/rules/ground_dress.md`): a list made from the
//! rock cells and a seed taken from them, with whole numbers only, so the same map gives the same list on every machine.
//!
//! What holds for every piece but the scree:
//! * it stands on rock cells alone, and inside the map;
//! * it hides no ground beside the rock along any view ray of [`Dress::rays`], the corners of the screen at zoom 0.30. Seen
//!   from closer by, the top of the screen looks flatter, and there a piece can cover a strip of ground.
//!
//! The order: a corner at every outer corner, ledges of the two kinds by turns along every border, caps over the middle, on a
//! big rock groups of pieces with open ground between them, what is still bare with the piece that covers most of it, knolls, low
//! pieces in the openings a tank could take to that open ground, and scree along the foot and where no piece fits.
//!
//! On a slope a piece is sunk until it stands as it would on level ground as low as the lowest it hides ([`lower`]).
//!
//! Presentation only: nothing here reaches the simulation.

use serde::Deserialize;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;

/// The shipped file.
pub const EMBEDDED_GROUND_DRESS: &str = include_str!("../../../assets/config/ground_dress.ron");
const EMBEDDED_KIT: &str = include_str!("../../../assets/config/outcrop_kit.ron");

/// The models, in the order of `outcrop_kit.ron`; [`Put::piece`] is an index into them.
pub const PIECES: [&str; 7] = [
    "set_v6/neutral_outcrop_cap.glb",
    "set_v6/neutral_outcrop_cap_b.glb",
    "set_v6/neutral_outcrop_corner.glb",
    "set_v6/neutral_outcrop_knoll.glb",
    "set_v6/neutral_outcrop_ledge_a.glb",
    "set_v6/neutral_outcrop_ledge_b.glb",
    "set_v6/neutral_outcrop_scree.glb",
];
pub const CAP: u8 = 0;
pub const CAP_B: u8 = 1;
pub const CORNER: u8 = 2;
pub const KNOLL: u8 = 3;
pub const LEDGE_A: u8 = 4;
pub const LEDGE_B: u8 = 5;
pub const SCREE: u8 = 6;

/// Millimetres of a cell.
const CELL: i64 = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Same {
    pub apart: i64,
    pub turns: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Caps {
    pub step: (i64, i64),
    pub wander: i64,
    pub least: i64,
    pub sunk: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ledges {
    pub step: (i64, i64),
    pub deepest: i64,
    pub least: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Knolls {
    pub apart: i64,
    pub wide: i64,
}

/// The middle of a big rock: groups of pieces on open ground.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Groups {
    pub from: (i64, i64),
    pub step: i64,
    pub wander: i64,
    pub gaps: i64,
    pub small: i64,
    pub rim: i64,
    pub sizes: (i64, i64),
    pub sunk: i64,
}

/// The openings in the rim of a big rock that are closed.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rim {
    pub wide: i64,
    pub deep: i64,
    pub stops: i64,
    pub sizes: (i64, i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scree {
    pub step: (i64, i64),
    pub gaps: i64,
    pub over: i64,
    pub middle: (i64, i64),
    pub sunk: i64,
}

/// `assets/config/ground_dress.ron`, which says what each number is.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dress {
    pub enabled: bool,
    pub rock: String,
    pub foot_on: Vec<String>,
    pub rays: ((i64, i64), (i64, i64)),
    pub sizes: Vec<i64>,
    pub same: Same,
    pub caps: Caps,
    pub ledges: Ledges,
    pub knolls: Knolls,
    pub groups: Groups,
    pub rim: Rim,
    pub scree: Scree,
}

impl Dress {
    /// Reads and checks the file.
    ///
    /// # Errors
    /// The field that is wrong and what it may be.
    pub fn parse(text: &str) -> Result<Dress, String> {
        let d: Dress = ron::from_str(text).map_err(|e| e.to_string())?;
        let types = TerrainTypes::embedded();
        for name in d.foot_on.iter().chain([&d.rock]) {
            if types.id_of(name).is_none() {
                return Err(format!("{name:?} is no terrain type"));
            }
        }
        if d.foot_on.contains(&d.rock) {
            return Err("foot_on: the rock is no ground beside itself".into());
        }
        let ((fx, fz), (nx, nz)) = d.rays;
        let g = d.groups;
        let (ledge, heap, middle) = (d.ledges.step, d.scree.step, d.scree.middle);
        for (name, v, lo, hi) in [
            ("rays", fx, 0, 3000),
            ("rays", fz, -1000, 3000),
            ("rays", nx, 0, 3000),
            ("rays", nz, -1000, 3000),
            ("same.apart", d.same.apart, 0, 20_000),
            ("same.turns", d.same.turns, 0, 4),
            ("caps.step", d.caps.step.0, 2000, 20_000),
            ("caps.step", d.caps.step.1, 2000, 20_000),
            ("caps.wander", d.caps.wander, 0, 2000),
            ("caps.least", d.caps.least, 100, 10_000),
            ("caps.sunk", d.caps.sunk, 0, 700),
            ("ledges.step", ledge.0, 2000, 10_000),
            ("ledges.step", ledge.1, ledge.0, 10_000),
            ("ledges.deepest", d.ledges.deepest, 1000, 8000),
            ("ledges.least", d.ledges.least, 100, 10_000),
            ("knolls.apart", d.knolls.apart, 4000, 100_000),
            ("knolls.wide", d.knolls.wide, 0, 20_000),
            ("groups.from", g.from.0, 0, 12_000),
            ("groups.from", g.from.1, g.from.0, 12_000),
            ("groups.step", g.step, 8000, 100_000),
            ("groups.wander", g.wander, 0, g.step / 2),
            ("groups.gaps", g.gaps, 0, 1000),
            ("groups.small", g.small, 0, 1000),
            ("groups.rim", g.rim, 0, 1000),
            ("groups.sizes", g.sizes.0, 400, 1500),
            ("groups.sizes", g.sizes.1, g.sizes.0, 1500),
            ("groups.sunk", g.sunk, 0, 1200),
            ("rim.wide", d.rim.wide, 1000, 12_000),
            ("rim.deep", d.rim.deep, 1000, 10_000),
            ("rim.stops", d.rim.stops, 0, 2000),
            ("rim.sizes", d.rim.sizes.0, 400, 1100),
            ("rim.sizes", d.rim.sizes.1, d.rim.sizes.0, 1100),
            ("scree.step", heap.0, 1000, 20_000),
            ("scree.step", heap.1, heap.0, 20_000),
            ("scree.gaps", d.scree.gaps, 0, 1000),
            ("scree.over", d.scree.over, 0, 1500),
            ("scree.middle", middle.0, -3000, 1500),
            ("scree.middle", middle.1, middle.0, 1500),
            ("scree.sunk", d.scree.sunk, 0, 200),
        ] {
            if !(lo..=hi).contains(&v) {
                return Err(format!("{name} must be {lo} to {hi}, not {v}"));
            }
        }
        let falling = d.sizes.windows(2).all(|w| w[0] > w[1]);
        if d.sizes.is_empty() || !falling || d.sizes.iter().any(|s| !(400..=1100).contains(s)) {
            return Err("sizes must fall, each 400 to 1100".into());
        }
        Ok(d)
    }

    /// The shipped file. Panics if it is wrong (a test reads it).
    pub fn embedded() -> Dress {
        Dress::parse(EMBEDDED_GROUND_DRESS)
            .unwrap_or_else(|e| panic!("assets/config/ground_dress.ron: {e}"))
    }
}

#[derive(Deserialize)]
struct KitFile {
    pieces: Vec<KitRow>,
}

#[derive(Deserialize)]
struct KitRow {
    file: String,
    hull_mm: Vec<(i64, i64, i64)>,
}

type P2 = (i64, i64);

/// A piece at a turn: the outline of what it stands on, and of that with all the ground it hides (both convex, round the
/// origin of the piece, x east and z south).
#[derive(Clone, Debug, Default)]
struct Form {
    /// Every point of the kit file, on the ground.
    points: Vec<P2>,
    /// The height of the highest of them.
    high: i64,
    foot: Vec<P2>,
    hides: Vec<P2>,
}

/// The pieces as the placing reads them: `forms[piece][turn]`.
#[derive(Clone, Debug)]
pub struct Kit {
    forms: Vec<Vec<Form>>,
}

/// Sine of `k` sixteenths of a turn, times 65536.
fn sin16(k: i64) -> i64 {
    const S: [i64; 5] = [0, 25080, 46341, 60547, 65536];
    let k = k.rem_euclid(16) as usize;
    match k {
        0..=4 => S[k],
        5..=8 => S[8 - k],
        9..=12 => -S[k - 8],
        _ => -S[16 - k],
    }
}

/// The way `k` sixteenths from south over east: (east, south), times 65536.
fn way(k: i64) -> P2 {
    (sin16(k), sin16(k + 4))
}

fn cross(o: P2, a: P2, b: P2) -> i64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

/// The convex outline of `points`, with the inside on the side where [`cross`] is more than 0.
fn outline(mut points: Vec<P2>) -> Vec<P2> {
    points.sort_unstable();
    points.dedup();
    let mut out: Vec<P2> = Vec::new();
    for _ in 0..2 {
        let from = out.len();
        for &p in &points {
            while out.len() >= from + 2 && cross(out[out.len() - 2], out[out.len() - 1], p) <= 0 {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        points.reverse();
    }
    out
}

impl Kit {
    /// The kit of `outcrop_kit.ron` under the view rays of `dress`.
    pub fn new(dress: &Dress) -> Kit {
        let file: KitFile =
            ron::from_str(EMBEDDED_KIT).unwrap_or_else(|e| panic!("outcrop_kit.ron: {e}"));
        let files: Vec<&str> = file.pieces.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(files, PIECES, "outcrop_kit.ron");
        let form = |row: &KitRow, turn: i64| {
            let (s, c) = way(turn);
            let (mut foot, mut hides) = (Vec::new(), Vec::new());
            for &(x, y, z) in &row.hull_mm {
                let at = ((x * c - z * s) >> 16, (x * s + z * c) >> 16);
                foot.push(at);
                for (e, n) in [dress.rays.0, dress.rays.1] {
                    let (e, n) = (y.max(0) * e / 1000, y.max(0) * n / 1000);
                    hides.extend([(at.0 - e, at.1 - n), (at.0 + e, at.1 - n)]);
                }
            }
            let points = foot.clone();
            let foot = outline(foot);
            hides.extend(&foot);
            let hides = outline(hides);
            Form {
                points,
                high: row.hull_mm.iter().map(|p| p.1).max().unwrap_or(0),
                foot,
                hides,
            }
        };
        let turns = |p: &KitRow| (0..16).map(|t| form(p, t)).collect();
        Kit {
            forms: file.pieces.iter().map(turns).collect(),
        }
    }

    /// The cells a piece stands on, also those outside the map.
    pub fn cells(&self, p: &Put) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        cells_under(&self.form(p).foot, p, CELL, |x, z| {
            out.push((x as i32, z as i32));
            true
        });
        out
    }

    fn form(&self, p: &Put) -> &Form {
        &self.forms[usize::from(p.piece)][usize::from(p.turn)]
    }
}

/// A piece on the map. Millimetres from the north-west corner, x east and z south.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Put {
    /// Index into [`PIECES`].
    pub piece: u8,
    pub x: i32,
    pub z: i32,
    /// Sixteenths of a turn (16 of 256 facing steps each).
    pub turn: u8,
    /// Per mille of the model.
    pub size: u16,
    /// How deep it is sunk.
    pub sunk: u16,
}

impl Put {
    /// The cell its origin lies on.
    pub fn cell(&self) -> (i32, i32) {
        let c = CELL as i32;
        (self.x.div_euclid(c), self.z.div_euclid(c))
    }

    /// A point of an outline of the piece, on the map.
    fn on_map(&self, q: P2, size: i64) -> P2 {
        (
            i64::from(self.x) + q.0 * size / 1000,
            i64::from(self.z) + q.1 * size / 1000,
        )
    }
}

const OTHER: u8 = 0;
const ROCK: u8 = 1;
const FOOT: u8 = 2;

struct Placer<'a> {
    kit: &'a Kit,
    d: &'a Dress,
    w: i64,
    h: i64,
    /// What each cell is: [`ROCK`], ground the foot may lie on ([`FOOT`]), or [`OTHER`].
    kind: Vec<u8>,
    /// Cells to the nearest one that is no rock.
    deep: Vec<u8>,
    /// The square metres of each cell that lie in the open middle of a big rock ([`Groups`]), a bit each.
    open: Vec<u16>,
    /// The square metres of each cell that no piece covers yet, a bit each; the open ones are not counted.
    bare: Vec<u16>,
    /// The last piece on each cell, and the one before each piece on the same cell.
    last: Vec<u32>,
    before: Vec<u32>,
    puts: Vec<Put>,
    seed: u32,
}

fn mix(mut h: u32) -> u32 {
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

/// A number of `lo..=hi` for a throw of the dice.
fn between((lo, hi): (i64, i64), dice: i64) -> i64 {
    lo + dice % (hi - lo + 1)
}

/// Asks `visit` for every square of `side` the outline `form` of `p` lies on, until it says no. Whether it never did.
fn cells_under(form: &[P2], p: &Put, side: i64, mut visit: impl FnMut(i64, i64) -> bool) -> bool {
    // In micrometres, so that nothing is rounded: an outline rounded to millimetres is no longer quite convex, and a side of
    // a millimetre then seems to keep a cell metres away apart.
    let cell_um = side * 1000;
    let (px, pz) = (i64::from(p.x) * 1000, i64::from(p.z) * 1000);
    let size = i64::from(p.size);
    let at = |q: &P2| (px + q.0 * size, pz + q.1 * size);
    let v: Vec<P2> = form.iter().map(at).collect();
    let (mut lo, mut hi) = ((i64::MAX, i64::MAX), (i64::MIN, i64::MIN));
    for o in &v {
        lo = (lo.0.min(o.0), lo.1.min(o.1));
        hi = (hi.0.max(o.0), hi.1.max(o.1));
    }
    for z in lo.1.div_euclid(cell_um)..=(hi.1 - 1).div_euclid(cell_um) {
        for x in lo.0.div_euclid(cell_um)..=(hi.0 - 1).div_euclid(cell_um) {
            // The square lies outside when all of it is beyond one side of the outline.
            let apart = (0..v.len()).any(|i| {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                let (dx, dz) = (b.0 - a.0, b.1 - a.1);
                // The corner of the square that lies farthest in.
                let cell = (x + i64::from(dz <= 0), z + i64::from(dx > 0));
                cross(a, b, (cell.0 * cell_um, cell.1 * cell_um)) <= 0
            });
            if !apart && !visit(x, z) {
                return false;
            }
        }
    }
    true
}

impl Placer<'_> {
    /// What a cell is; `None` outside the map.
    fn kind(&self, x: i64, z: i64) -> Option<u8> {
        (x >= 0 && z >= 0 && x < self.w && z < self.h).then(|| self.kind[self.index(x, z)])
    }

    fn index(&self, x: i64, z: i64) -> usize {
        (z * self.w + x) as usize
    }

    fn rock(&self, x: i64, z: i64) -> bool {
        self.kind(x, z) == Some(ROCK)
    }

    fn rock_at(&self, (x, z): P2) -> bool {
        self.rock(x.div_euclid(CELL), z.div_euclid(CELL))
    }

    /// A throw of the dice for three numbers, the same for the same map.
    fn dice(&self, a: i64, b: i64, c: i64) -> i64 {
        i64::from(mix(mix(mix(self.seed ^ a as u32) ^ b as u32) ^ c as u32) >> 1)
    }

    /// Whether a piece may stand here (the two rules of the module documentation).
    fn fits(&self, p: &Put) -> bool {
        let (cx, cz) = p.cell();
        let (cx, cz) = (i64::from(cx), i64::from(cz));
        if !self.rock(cx, cz) {
            return false;
        }
        // No piece reaches farther than two cells, the ground it hides included (`no_piece_reaches_farther_than_two_cells`).
        let deep = i64::from(self.deep[self.index(cx, cz)]);
        if deep > 2 && (deep - 1) * 1000 >= 2 * i64::from(p.size) {
            return true;
        }
        let form = self.kit.form(p);
        // Nobody stands outside the map: ground may be hidden there, but no piece stands on it.
        cells_under(&form.hides, p, CELL, |x, z| {
            self.kind(x, z).is_none_or(|k| k == ROCK)
        }) && cells_under(&form.foot, p, CELL, |x, z| self.rock(x, z))
    }

    /// Whether a heap of scree may lie here: on rock and the ground of `foot_on`, no stone more than `over` past the rock.
    fn foot_fits(&self, p: &Put) -> bool {
        let form = self.kit.form(p);
        let over = self.d.scree.over;
        let near = |q: &P2| {
            let q = p.on_map(*q, i64::from(p.size));
            let (cx, cz) = (q.0.div_euclid(CELL), q.1.div_euclid(CELL));
            let gap = |v: i64, c: i64| (c * CELL - v).max(v - (c + 1) * CELL).max(0);
            (-1..=1).any(|dz| {
                (-1..=1).any(|dx| {
                    let (x, z) = (cx + dx, cz + dz);
                    let (gx, gz) = (gap(q.0, x), gap(q.1, z));
                    self.rock(x, z) && gx * gx + gz * gz <= over * over
                })
            })
        };
        // Not the outline alone: in a bay of the rock a stone inside it may lie farther off than every corner.
        form.points.iter().all(near)
            && cells_under(&form.foot, p, CELL, |x, z| {
                self.kind(x, z).is_some_and(|k| k != OTHER)
            })
    }

    /// The pieces nearer than `far` to a point.
    fn around(&self, x: i64, z: i64, far: i64) -> impl Iterator<Item = &Put> {
        let c = |v: i64| v.div_euclid(CELL);
        let (x0, x1) = (c(x - far).max(0), c(x + far).min(self.w - 1));
        let (z0, z1) = (c(z - far).max(0), c(z + far).min(self.h - 1));
        (z0..=z1)
            .flat_map(move |cz| (x0..=x1).map(move |cx| self.index(cx, cz)))
            .flat_map(move |i| {
                let mut at = self.last[i];
                std::iter::from_fn(move || {
                    let p = self.puts.get(at as usize)?;
                    at = self.before[at as usize];
                    Some(p)
                })
            })
            .filter(move |p| {
                let (dx, dz) = (i64::from(p.x) - x, i64::from(p.z) - z);
                dx * dx + dz * dz < far * far
            })
    }

    /// Whether the same piece stands near by at about the same turn.
    fn twin(&self, p: &Put) -> bool {
        let s = self.d.same;
        let mut near = self.around(i64::from(p.x), i64::from(p.z), s.apart);
        near.any(|q| {
            let d = i64::from(p.turn.abs_diff(q.turn));
            q.piece == p.piece && d.min(16 - d) < s.turns
        })
    }

    /// The square metres of rock a piece covers, its loose rim left out: `visit` gets the cell and the bit.
    fn covers(&self, p: &Put, mut visit: impl FnMut(usize, u16)) {
        let size = i64::from(p.size) * 85 / 100;
        let v: Vec<P2> = self
            .kit
            .form(p)
            .foot
            .iter()
            .map(|q| p.on_map(*q, size))
            .collect();
        let rows = v.iter().map(|q| q.1.div_euclid(1000));
        let (z0, z1) = (rows.clone().min().unwrap_or(0), rows.max().unwrap_or(-1));
        for zm in z0..=z1 {
            // The stretch of the outline on the middle line of this row of metres.
            let z = zm * 1000 + 500;
            let (mut lo, mut hi) = (i64::MAX, i64::MIN);
            for i in 0..v.len() {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                if (a.1 <= z) != (b.1 <= z) {
                    let x = a.0 + (b.0 - a.0) * (z - a.1) / (b.1 - a.1);
                    (lo, hi) = (lo.min(x), hi.max(x));
                }
            }
            if lo > hi {
                continue;
            }
            for xm in (lo + 500).div_euclid(1000)..=(hi - 500).div_euclid(1000) {
                let (cx, cz) = (xm.div_euclid(4), zm.div_euclid(4));
                if self.rock(cx, cz) {
                    let bit = 1u16 << (zm.rem_euclid(4) * 4 + xm.rem_euclid(4));
                    visit(self.index(cx, cz), bit);
                }
            }
        }
    }

    /// The bare square metres a piece would cover.
    fn gain(&self, p: &Put) -> i64 {
        let mut n = 0;
        self.covers(p, |i, bit| n += i64::from(self.bare[i] & bit != 0));
        n
    }

    fn put(&mut self, p: Put) {
        let mut bare = std::mem::take(&mut self.bare);
        if p.piece != SCREE {
            self.covers(&p, |i, bit| bare[i] &= !bit);
        }
        self.bare = bare;
        let (cx, cz) = p.cell();
        let n = self.puts.len() as u32;
        let last = if self.kind(i64::from(cx), i64::from(cz)).is_some() {
            let i = self.index(i64::from(cx), i64::from(cz));
            std::mem::replace(&mut self.last[i], n)
        } else {
            u32::MAX
        };
        self.before.push(last);
        self.puts.push(p);
    }

    /// Puts the first of `pieces` that fits with its outer side to `out`, or a step off it, as big and as near to the border as
    /// it goes: from the point `at` of the border inward. Whether one did.
    fn against(&mut self, pieces: &[u8], at: P2, out: i64, dice: i64) -> bool {
        let (dx, dz) = way(out);
        let kit = self.d;
        for &size in &kit.sizes {
            for &piece in pieces {
                for k in 0..3 {
                    let turn = (16 - out + (dice + k) % 3 - 1).rem_euclid(16) as u8;
                    let at_inset = |inset: i64| Put {
                        piece,
                        x: (at.0 - ((dx * inset) >> 16)) as i32,
                        z: (at.1 - ((dz * inset) >> 16)) as i32,
                        turn,
                        size: size as u16,
                        sunk: 0,
                    };
                    let mut insets = (size..=kit.ledges.deepest * size / 1000).step_by(300);
                    let Some(p) = insets.find_map(|i| Some(at_inset(i)).filter(|p| self.fits(p)))
                    else {
                        continue;
                    };
                    if !self.twin(&p) && self.gain(&p) * 100 >= kit.ledges.least {
                        self.put(p);
                        return true;
                    }
                }
            }
        }
        false
    }

    /// The stretches of border of the rock: (first cell, cells, side), the side in sixteenths from south over east.
    fn runs(&self) -> Vec<(P2, i64, i64)> {
        let mut out = Vec::new();
        for (side, dx, dz) in [(0, 0, 1), (4, 1, 0), (8, 0, -1), (12, -1, 0)] {
            let along = dx == 0;
            let (rows, len) = if along {
                (self.h, self.w)
            } else {
                (self.w, self.h)
            };
            let cell = |r: i64, i: i64| if along { (i, r) } else { (r, i) };
            for r in 0..rows {
                let mut from = None;
                for i in 0..=len {
                    let (x, z) = cell(r, i);
                    let open = self.rock(x, z) && !self.rock(x + dx, z + dz);
                    match (from, open) {
                        (None, true) => from = Some(i),
                        (Some(f), false) => {
                            out.push((cell(r, f), i - f, side));
                            from = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        out
    }

    fn place(&mut self) {
        let rock: Vec<P2> = (0..self.h)
            .flat_map(|z| (0..self.w).map(move |x| (x, z)))
            .filter(|c| self.rock(c.0, c.1))
            .collect();
        for &(x, z) in &rock {
            for (out, dx, dz) in [(2, 1, 1), (6, 1, -1), (10, -1, -1), (14, -1, 1)] {
                if !self.rock(x + dx, z) && !self.rock(x, z + dz) {
                    let at = ((x + (dx + 1) / 2) * CELL, (z + (dz + 1) / 2) * CELL);
                    let dice = self.dice(x, z, out);
                    self.against(&[CORNER], at, out, dice);
                }
            }
        }
        let runs = self.runs();
        for run in &runs {
            let ((x, z), cells, side) = *run;
            let mut along = 1500 + self.dice(x, z, 20 + side) % 1500;
            let mut a_next = self.dice(x, z, 30 + side) % 2 == 0;
            while along < cells * CELL - 1000 {
                let dice = self.dice(along, x * 512 + z, 40 + side);
                let turns = if a_next {
                    [LEDGE_A, LEDGE_B]
                } else {
                    [LEDGE_B, LEDGE_A]
                };
                let at = on_run(run, along);
                // Where the open middle comes near, the border has gaps of bare ground.
                let (dx, dz) = way(side);
                let inner = (at.0 - ((dx * 4500) >> 16), at.1 - ((dz * 4500) >> 16));
                let gap = self.open_at(inner) && dice / 13 % 1000 < self.d.groups.rim;
                if !gap && self.against(&turns, at, side, dice) {
                    a_next = self.puts.last().is_some_and(|p| p.piece == LEDGE_B);
                }
                along += between(self.d.ledges.step, dice / 7);
            }
        }
        self.caps();
        self.groups();
        self.fill(&rock);
        self.knolls();
        self.close(&rock);
        self.foot(&runs, &rock);
    }

    fn caps(&mut self) {
        let (kit, c) = (self.d, self.d.caps);
        for j in 0..=self.h * CELL / c.step.1 {
            for i in 0..=self.w * CELL / c.step.0 {
                let off = |k| between((-c.wander, c.wander), self.dice(i, j, k));
                let (x, z) = (i * c.step.0 + off(1), j * c.step.1 + off(2));
                if !self.rock_at((x, z)) || self.open_at((x, z)) {
                    continue;
                }
                let dice = self.dice(i, j, 3);
                // Not all of them at their full size.
                let first = (dice / 16 % 3) as usize % kit.sizes.len();
                let tries = kit.sizes[first..]
                    .iter()
                    .take(4)
                    .flat_map(|s| (0..8).map(move |k| (*s, k)));
                for (size, k) in tries {
                    let p = Put {
                        piece: if (i + j + k) % 2 == 0 { CAP } else { CAP_B },
                        x: x as i32,
                        z: z as i32,
                        turn: ((dice + k * 5) % 16) as u8,
                        size: size as u16,
                        // What it hides is counted as if it stood on the ground, so sinking it only takes from that.
                        sunk: (dice / 64 % 4 * c.sunk / 3) as u16,
                    };
                    if self.fits(&p) && !self.twin(&p) && self.gain(&p) * 100 >= c.least {
                        self.put(p);
                        break;
                    }
                }
            }
        }
    }

    /// Whether a point of the rock lies in the open middle.
    fn open_at(&self, (x, z): P2) -> bool {
        let bit = 1 << (z.rem_euclid(CELL) / 1000 * 4 + x.rem_euclid(CELL) / 1000);
        self.rock_at((x, z)) && self.open[self.index(x / CELL, z / CELL)] & bit != 0
    }

    /// Marks the open middle: what lies farther from every border than a distance that wanders between the two of `from`. Only
    /// where five cells near by lie two or more from the border: on a rock of 6 by 7 cells or a strip five wide. A smaller one is
    /// dressed all over.
    fn mark_open(&mut self) {
        /// Metres of the mesh the distance wanders on.
        const WAVE: i64 = 12;
        let from = self.d.groups.from;
        for cz in 0..self.h {
            for cx in 0..self.w {
                let i = self.index(cx, cz);
                let around = || (-2..=2).flat_map(|z| (-2..=2).map(move |x| (cx + x, cz + z)));
                let deep = |(x, z): P2| self.kind(x, z).map_or(0, |_| self.deep[self.index(x, z)]);
                if self.deep[i] == 0 || around().filter(|c| deep(*c) > 2).count() < 5 {
                    continue;
                }
                // Every cell that is no rock within reach of `from`.
                let edges: Vec<P2> = (-3..=3)
                    .flat_map(|z| (-3..=3).map(move |x| (cx + x, cz + z)))
                    .filter(|c| !self.rock(c.0, c.1))
                    .collect();
                let mut bits = 0;
                for b in 0..16 {
                    let (xm, zm) = (cx * 4 + b % 4, cz * 4 + b / 4);
                    let (i, j) = (xm / WAVE, zm / WAVE);
                    let (u, v) = (xm % WAVE, zm % WAVE);
                    let at = |i, j| self.dice(i, j, 100) % 1000;
                    let row = |j| at(i, j) * (WAVE - u) + at(i + 1, j) * u;
                    let wave = (row(j) * (WAVE - v) + row(j + 1) * v) / (WAVE * WAVE);
                    // The mean of throws keeps to the middle: twice as far from it.
                    let wave = (wave * 2 - 500).clamp(0, 1000);
                    let far = from.0 + (from.1 - from.0) * wave / 1000;
                    let (x, z) = (xm * 1000 + 500, zm * 1000 + 500);
                    let gap = |v: i64, c: i64| (c * CELL - v).max(v - (c + 1) * CELL).max(0);
                    let near = |c: &P2| {
                        let (gx, gz) = (gap(x, c.0), gap(z, c.1));
                        gx * gx + gz * gz < far * far
                    };
                    if !edges.iter().any(near) {
                        bits |= 1 << b;
                    }
                }
                self.open[i] = bits;
                self.bare[i] &= !bits;
            }
        }
    }

    /// Puts a piece in the open middle unless it does not fit or its twin stands near.
    fn try_put(&mut self, p: Put) -> bool {
        let ok = self.fits(&p) && !self.twin(&p);
        if ok {
            self.put(p);
        }
        ok
    }

    /// The outcrops of the open middle. Each has a steep side any way round: one to four caps with the smaller ones behind and
    /// beside the first, ledges along the steep side, at times a knoll, and stones before it. Some are a ledge or two alone.
    /// The deeper one is sunk, the less than its edge shows.
    fn groups(&mut self) {
        let (kit, g) = (self.d, self.d.groups);
        for j in 0..=self.h * CELL / g.step {
            for i in 0..=self.w * CELL / g.step {
                let mut n = 100;
                let mut throw = |lo: i64, hi: i64| {
                    n += 1;
                    between((lo, hi), self.dice(i, j, n) / 16)
                };
                let mut off = || throw(-g.wander, g.wander);
                // Every other row stands half a step on.
                let mid = (i * g.step + j % 2 * g.step / 2 + off(), j * g.step + off());
                if !self.open_at(mid) || throw(0, 999) < g.gaps {
                    continue;
                }
                let side = throw(0, 15);
                let small = throw(0, 999) < g.small;
                let size = throw(g.sizes.0, g.sizes.1);
                // Most stand high, a few show an edge alone.
                let sunk = g.sunk * throw(0, 100) * throw(20, 100) / 10_000 * size / 1000;
                // A point `ahead` of the middle to the steep side and `beside` it, for a group of size 1000.
                let (ax, az) = way(side);
                let (bx, bz) = way(side + 4);
                let put = |piece: u8, (ahead, beside): P2, turn: i64, size: i64, sunk: i64| {
                    let at = |a: i64, b: i64| (a * ahead + b * beside) >> 16;
                    let (x, z) = (mid.0 + at(ax, bx), mid.1 + at(az, bz));
                    // One bigger than the models only 12 m or more from every border: seen from close by, a high one hides more.
                    let inner =
                        self.rock_at((x, z)) && self.deep[self.index(x / CELL, z / CELL)] > 3;
                    let most = if inner { 1500 } else { kit.sizes[0] };
                    Put {
                        piece,
                        x: x as i32,
                        z: z as i32,
                        turn: turn.rem_euclid(16) as u8,
                        size: size.clamp(400, most.max(400)) as u16,
                        sunk: sunk.clamp(0, 1200) as u16,
                    }
                };
                let mut wish = Vec::new();
                let long = |p: i64| p * size / 1000;
                if !small {
                    let first = throw(0, 1) as u8;
                    let cap = |k: i64| {
                        if (i64::from(first) + k) % 2 == 0 {
                            CAP
                        } else {
                            CAP_B
                        }
                    };
                    let turn = throw(0, 15);
                    wish.push(put(cap(0), (0, 0), turn, size, sunk));
                    let mut beside = if throw(0, 1) == 0 { 1 } else { -1 };
                    for k in 1..=throw(0, 3) {
                        let at = (long(throw(-5500, 500)), long(beside * throw(3000, 6500)));
                        beside = -beside;
                        let less = size * throw(500, 900) / 1000;
                        let sunk = sunk + throw(0, 450);
                        wish.push(put(cap(k), at, turn + throw(3, 13), less, sunk));
                    }
                    if throw(0, 2) == 0 {
                        let at = (long(throw(-1500, 500)), long(throw(-1500, 1500)));
                        wish.push(put(KNOLL, at, throw(0, 15), size * 9 / 10, sunk));
                    }
                }
                let ledges = if small { throw(1, 2) } else { throw(0, 3) };
                for k in 0..ledges {
                    let ahead = if small { 0 } else { long(throw(2600, 4600)) };
                    let at = (ahead, long(k * 5200 - ledges * 2600 + throw(1200, 3800)));
                    let piece = match throw(0, 4) {
                        0..2 => LEDGE_A,
                        2..4 => LEDGE_B,
                        _ => CORNER,
                    };
                    let less = size * throw(600, 1000) / 1000;
                    let sunk = sunk * 2 / 3 + throw(0, 250);
                    wish.push(put(piece, at, throw(-1, 1) - side, less, sunk));
                }
                for k in 0..if small { 2 } else { throw(2, 4) } {
                    let ahead = long(throw(4200, 7500)) / if small { 2 } else { 1 };
                    let at = (ahead, long(k * 4000 - 6000 + throw(-1500, 1500)));
                    let sunk = kit.scree.sunk;
                    wish.push(put(SCREE, at, throw(0, 15), throw(800, 1400), sunk));
                }
                for p in wish {
                    let (x, z) = (i64::from(p.x), i64::from(p.z));
                    let knoll = |q: &Put| q.piece == KNOLL;
                    if knoll(&p) && self.around(x, z, kit.knolls.apart).any(knoll) {
                        continue;
                    }
                    self.try_put(p);
                }
            }
        }
    }

    /// The middle of the bare metres of a cell, and how many there are.
    fn bare_middle(&self, x: i64, z: i64) -> (P2, i64) {
        let bits = self.bare[self.index(x, z)];
        let n = i64::from(bits.count_ones());
        let (mut sx, mut sz) = (0, 0);
        for b in (0..16).filter(|b| bits & (1 << b) != 0) {
            sx += b % 4 * 1000 + 500;
            sz += b / 4 * 1000 + 500;
        }
        let all = n.max(1);
        ((x * CELL + sx / all, z * CELL + sz / all), n)
    }

    /// What is still bare: on the middle of the bare metres of a cell the piece that covers most of them.
    fn fill(&mut self, rock: &[P2]) {
        const LEAST: i64 = 4;
        let kit = self.d;
        for &(cx, cz) in rock {
            for _ in 0..2 {
                let ((x, z), n) = self.bare_middle(cx, cz);
                if n < LEAST {
                    break;
                }
                let dice = self.dice(cx, cz, 50 + n);
                let mut best: Option<(i64, Put)> = None;
                for (k, piece) in [CAP, CAP_B, LEDGE_B, LEDGE_A, CORNER]
                    .into_iter()
                    .enumerate()
                {
                    let tries = kit.sizes.iter().flat_map(|s| (0..4).map(move |t| (*s, t)));
                    let found = tries
                        .map(|(size, t)| Put {
                            piece,
                            x: x as i32,
                            z: z as i32,
                            turn: ((dice + k as i64 * 3 + t * 5) % 16) as u8,
                            size: size as u16,
                            sunk: 0,
                        })
                        .find(|p| self.fits(p) && !self.twin(p));
                    if let Some(p) = found {
                        let gain = self.gain(&p);
                        if gain >= LEAST && best.is_none_or(|b| gain > b.0) {
                            best = Some((gain, p));
                        }
                    }
                }
                let Some((_, p)) = best else { break };
                self.put(p);
            }
        }
    }

    fn knolls(&mut self) {
        let k = self.d.knolls;
        for j in 0..=self.h * CELL / k.apart {
            for i in 0..=self.w * CELL / k.apart {
                // A few throws in every square of a mesh.
                for n in 0..4 {
                    let dice = self.dice(i, j, 60 + n);
                    let x = i * k.apart + dice % k.apart;
                    let z = j * k.apart + dice / 8192 % k.apart;
                    let wide = |w: i64| {
                        let (dx, dz) = way(w);
                        self.rock_at((x + ((dx * k.wide) >> 16), z + ((dz * k.wide) >> 16)))
                    };
                    let p = Put {
                        piece: KNOLL,
                        x: x as i32,
                        z: z as i32,
                        turn: (dice / 3 % 16) as u8,
                        size: self.d.sizes[(dice / 5 % 2) as usize % self.d.sizes.len()] as u16,
                        sunk: 0,
                    };
                    let alone = self.around(x, z, k.apart).all(|q| q.piece != KNOLL);
                    if alone && !self.open_at((x, z)) && self.fits(&p) && (0..16).all(wide) {
                        self.put(p);
                        break;
                    }
                }
            }
        }
    }

    /// How far a point lies from the nearest cell that is no rock, the outside of the map not counted; at most two cells.
    fn off_border(&self, (x, z): P2) -> i64 {
        let (cx, cz) = (x.div_euclid(CELL), z.div_euclid(CELL));
        let gap = |v: i64, c: i64| (c * CELL - v).max(v - (c + 1) * CELL).max(0);
        let near = (-2..=2)
            .flat_map(|dz| (-2..=2).map(move |dx| (cx + dx, cz + dz)))
            .filter(|c| self.kind(c.0, c.1).is_some_and(|k| k != ROCK))
            .map(|c| (gap(x, c.0).pow(2) + gap(z, c.1).pow(2)).isqrt());
        near.min().unwrap_or(2 * CELL).min(2 * CELL)
    }

    /// Closes the rim of a big rock: where a tank could drive from the ground beside it to the open middle, a low piece is put in
    /// its way, until there is no such way. A tank is a disc of `rim.wide`, and it is in once its middle is `rim.deep` from the
    /// border and on open ground. What is lower than `rim.stops` does not count as in the way.
    fn close(&mut self, rock: &[P2]) {
        /// Points on the side of a cell.
        const N: i64 = 8;
        const STEP: i64 = CELL / N;
        let r = self.d.rim;
        if self.open.iter().all(|o| *o == 0) {
            return;
        }
        let (w, h) = (self.w * N, self.h * N);
        let index = |x: i64, z: i64| (z * w + x) as usize;
        let middle = |i: usize| {
            let (x, z) = (i as i64 % w, i as i64 / w);
            (x * STEP + STEP / 2, z * STEP + STEP / 2)
        };
        // The disc is taken half the step to a corner of the mesh smaller, so that none slips through between the points.
        let reach = r.wide / 2 - STEP * 71 / 100;
        let disc: Vec<P2> = (-N..=N)
            .flat_map(|z| (-N..=N).map(move |x| (x, z)))
            .filter(|(x, z)| (x * x + z * z) * STEP * STEP <= reach * reach)
            .collect();
        // Where the middle of a tank cannot be for the pieces that stand there.
        let mut shut = vec![false; (w * h) as usize];
        let bar = |shut: &mut Vec<bool>, kit: &Kit, p: &Put| {
            let form = kit.form(p);
            if p.piece == SCREE
                || form.high * i64::from(p.size) / 1000 - i64::from(p.sunk) < r.stops
            {
                return;
            }
            let foot: Vec<P2> = form
                .foot
                .iter()
                .map(|q| p.on_map(*q, i64::from(p.size)))
                .collect();
            let (lo, hi) = bounds(&foot);
            for z in lo.1.div_euclid(STEP).max(0)..=hi.1.div_euclid(STEP).min(h - 1) {
                for x in lo.0.div_euclid(STEP).max(0)..=hi.0.div_euclid(STEP).min(w - 1) {
                    let at = (x * STEP + STEP / 2, z * STEP + STEP / 2);
                    if !inside(&foot, at) {
                        continue;
                    }
                    for (dx, dz) in &disc {
                        let (x, z) = (x + dx, z + dz);
                        if (0..w).contains(&x) && (0..h).contains(&z) {
                            shut[index(x, z)] = true;
                        }
                    }
                }
            }
        };
        for p in &self.puts {
            bar(&mut shut, self.kit, p);
        }
        // Where a tank comes on the rock: the points of its cells next to a cell that is none.
        let mut starts = Vec::new();
        for &(cx, cz) in rock.iter().filter(|c| self.deep[self.index(c.0, c.1)] == 1) {
            for b in 0..N * N {
                let (x, z) = (cx * N + b % N, cz * N + b / N);
                if self.off_border((x * STEP + STEP / 2, z * STEP + STEP / 2)) <= STEP / 2 {
                    starts.push(index(x, z));
                }
            }
        }
        const NONE: u32 = u32::MAX;
        // Every round closes each opening once; a broad one takes more than one piece.
        for round in 0..40 {
            let mut from = vec![NONE; shut.len()];
            let mut queue: Vec<usize> = Vec::new();
            for &s in starts.iter().filter(|s| !shut[**s]) {
                from[s] = s as u32;
                queue.push(s);
            }
            let mut at = 0;
            let mut put = false;
            let first = self.puts.len();
            while at < queue.len() {
                let i = queue[at];
                at += 1;
                if shut[i] {
                    // Closed since it was reached.
                    continue;
                }
                let p = middle(i);
                if self.open_at(p) && self.off_border(p) >= r.deep {
                    let mut way = vec![i];
                    while from[way[way.len() - 1]] as usize != way[way.len() - 1] {
                        way.push(from[way[way.len() - 1]] as usize);
                    }
                    if way.iter().any(|k| shut[*k]) {
                        continue;
                    }
                    way.reverse();
                    if let Some(p) =
                        self.stopper(&way.iter().map(|k| middle(*k)).collect::<Vec<_>>(), round)
                    {
                        bar(&mut shut, self.kit, &p);
                        self.put(p);
                        put = true;
                    }
                    continue;
                }
                let (x, z) = (i as i64 % w, i as i64 / w);
                for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let (x, z) = (x + dx, z + dz);
                    if x < 0 || z < 0 || x >= w || z >= h || !self.rock(x / N, z / N) {
                        continue;
                    }
                    let k = index(x, z);
                    if from[k] == NONE && !shut[k] {
                        from[k] = i as u32;
                        queue.push(k);
                    }
                }
            }
            debug_assert_eq!(put, self.puts.len() > first);
            if !put {
                break;
            }
        }
    }

    /// A low piece on the way of a tank from the border inward, as near to the border as one fits.
    fn stopper(&self, way: &[P2], round: i64) -> Option<Put> {
        let r = self.d.rim;
        for (n, &(x, z)) in way.iter().enumerate() {
            let dice = self.dice(x, z, 110 + round);
            // Not in one line along the border.
            if n % 2 == 1 || self.off_border((x, z)) < 700 + dice % 1500 {
                continue;
            }
            for k in 0..24 {
                let dice = self.dice(x, z, 200 + k);
                // The later ones smaller.
                let most = r.sizes.1 - (r.sizes.1 - r.sizes.0) * k / 24;
                let p = Put {
                    piece: [LEDGE_A, CORNER, LEDGE_B, CORNER, LEDGE_A, CAP_B][(dice % 6) as usize],
                    x: x as i32,
                    z: z as i32,
                    turn: (dice / 8 % 16) as u8,
                    size: between((r.sizes.0, most), dice / 128) as u16,
                    sunk: 0,
                };
                if self.fits(&p) && !self.twin(&p) {
                    return Some(p);
                }
            }
        }
        None
    }

    fn foot(&mut self, runs: &[(P2, i64, i64)], rock: &[P2]) {
        let s = self.d.scree;
        for run in runs {
            let ((x, z), cells, side) = *run;
            let (dx, dz) = way(side);
            let mut along = self.dice(x, z, 70 + side) % s.step.0;
            while along < cells * CELL {
                let dice = self.dice(along, x * 512 + z, 80 + side);
                let at = on_run(run, along);
                along += between(s.step, dice / 11);
                if dice / 3 % 1000 < s.gaps {
                    continue;
                }
                // Nearer to the rock until no stone lies too far off or on other ground.
                let mut out = between(s.middle, dice / 17);
                while out > -3000 {
                    let p = Put {
                        piece: SCREE,
                        x: (at.0 + ((dx * out) >> 16)) as i32,
                        z: (at.1 + ((dz * out) >> 16)) as i32,
                        turn: (16 - side + dice / 5 % 3 - 1).rem_euclid(16) as u8,
                        size: (850 + dice / 23 % 200) as u16,
                        sunk: s.sunk as u16,
                    };
                    if self.foot_fits(&p) && !self.twin(&p) {
                        self.put(p);
                        break;
                    }
                    out -= 300;
                }
            }
        }
        // Loose stones on the rock that is still bare: the strip along a north border, and where no piece fits.
        for &(cx, cz) in rock {
            let ((x, z), n) = self.bare_middle(cx, cz);
            if n < 6 {
                continue;
            }
            let dice = self.dice(cx, cz, 90);
            let heap = (0..4)
                .map(|t| Put {
                    piece: SCREE,
                    x: x as i32,
                    z: z as i32,
                    turn: ((dice + t * 5) % 16) as u8,
                    size: (800 + dice / 16 % 250) as u16,
                    sunk: s.sunk as u16,
                })
                .find(|p| self.foot_fits(p) && !self.twin(p));
            if let Some(p) = heap {
                self.put(p);
            }
        }
    }
}

/// The corners of the box round some points.
fn bounds(v: &[P2]) -> (P2, P2) {
    v.iter().fold(
        ((i64::MAX, i64::MAX), (i64::MIN, i64::MIN)),
        |(lo, hi), q| {
            (
                (lo.0.min(q.0), lo.1.min(q.1)),
                (hi.0.max(q.0), hi.1.max(q.1)),
            )
        },
    )
}

fn inside(form: &[P2], at: P2) -> bool {
    (0..form.len()).all(|k| cross(form[k], form[(k + 1) % form.len()], at) >= 0)
}

/// Sinks a piece on a slope as deep as the ground falls from its origin to the lowest point of what it hides (scree: of what it
/// lies on). So no side of it hangs above the ground, and it hides nothing it would not hide on level ground: a view ray over its
/// top is down at that lowest level inside the same outline.
fn lower(p: &mut Put, map: &Map, kit: &Kit) {
    // Micrometres of a vertex; the vertices stand a metre apart.
    let scale = (f64::from(map.height_scale()) * 1e6).round() as i64;
    let vertex = |x: i64, z: i64| i64::from(map.raw_height(x, z)) * scale / 65535;
    let form = kit.form(p);
    let hides = if p.piece == SCREE {
        &form.foot
    } else {
        &form.hides
    };
    let mut low = i64::MAX;
    cells_under(hides, p, 1000, |x, z| {
        for (x, z) in [(x, z), (x + 1, z), (x, z + 1), (x + 1, z + 1)] {
            low = low.min(vertex(x, z));
        }
        true
    });
    let (x, z) = (i64::from(p.x), i64::from(p.z));
    let (vx, vz) = (x.div_euclid(1000), z.div_euclid(1000));
    let (u, v) = (x.rem_euclid(1000), z.rem_euclid(1000));
    let row = |z: i64| vertex(vx, z) * (1000 - u) + vertex(vx + 1, z) * u;
    let at = (row(vz) * (1000 - v) + row(vz + 1) * v) / 1_000_000;
    let drop = (at - low).max(0) / 1000;
    p.sunk = p
        .sunk
        .saturating_add(u16::try_from(drop).unwrap_or(u16::MAX));
}

/// The point `along` millimetres from the beginning of a stretch of border.
fn on_run(&((x, z), _, side): &(P2, i64, i64), along: i64) -> P2 {
    let (x, z) = (x * CELL, z * CELL);
    match side {
        0 => (x + along, z + CELL),
        4 => (x + CELL, z + along),
        8 => (x + along, z),
        _ => (x, z + along),
    }
}

/// How many cells (a diagonal counts one) the nearest one that is no rock lies away, the outside of the map included.
fn depth(kind: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut d: Vec<u8> = kind
        .iter()
        .map(|k| if *k == ROCK { u8::MAX } else { 0 })
        .collect();
    let (wi, hi) = (w as i64, h as i64);
    for (back, s) in [(false, -1), (true, 1)] {
        for n in 0..w * h {
            let i = if back { w * h - 1 - n } else { n };
            if d[i] == 0 {
                continue;
            }
            let (x, z) = ((i % w) as i64, (i / w) as i64);
            for (dx, dz) in [(s, 0), (-1, s), (0, s), (1, s)] {
                let (x, z) = (x + dx, z + dz);
                let inside = x >= 0 && z >= 0 && x < wi && z < hi;
                let near = if inside { d[(z * wi + x) as usize] } else { 0 };
                d[i] = d[i].min(near.saturating_add(1));
            }
        }
    }
    d
}

/// The pieces on a grid of `w` by `h` cells: `cell` says whether one is rock, and whether the foot may lie on it.
pub fn place_on(
    w: u32,
    h: u32,
    cell: impl Fn(u32, u32) -> (bool, bool),
    d: &Dress,
    kit: &Kit,
) -> Vec<Put> {
    let cells = (0..h).flat_map(|z| (0..w).map(move |x| (x, z)));
    let kind: Vec<u8> = cells
        .map(|(x, z)| match cell(x, z) {
            (true, _) => ROCK,
            (_, true) => FOOT,
            _ => OTHER,
        })
        .collect();
    if !d.enabled || !kind.contains(&ROCK) {
        return Vec::new();
    }
    // FNV-1a over the rock.
    let seed = kind.iter().fold(0x811c_9dc5_u32, |s, k| {
        (s ^ u32::from(*k == ROCK)).wrapping_mul(0x0100_0193)
    });
    let bare = |k: &u8| if *k == ROCK { u16::MAX } else { 0 };
    let mut p = Placer {
        kit,
        d,
        w: i64::from(w),
        h: i64::from(h),
        deep: depth(&kind, w as usize, h as usize),
        open: vec![0; kind.len()],
        bare: kind.iter().map(bare).collect(),
        last: vec![u32::MAX; kind.len()],
        kind,
        before: Vec::new(),
        puts: Vec::new(),
        seed,
    };
    p.mark_open();
    p.place();
    p.puts
}

/// The pieces on the rock of `map`.
pub fn place(map: &Map, d: &Dress, kit: &Kit) -> Vec<Put> {
    let types = TerrainTypes::embedded();
    let Some(layer) = map.terrain() else {
        return Vec::new();
    };
    let rock = types.id_of(&d.rock);
    let foot: Vec<_> = d.foot_on.iter().map(|n| types.id_of(n)).collect();
    let cell = |x, z| {
        let id = layer.get(x, z);
        (id == rock, id.is_some() && foot.contains(&id))
    };
    let mut puts = place_on(layer.width(), layer.height(), cell, d, kit);
    for p in &mut puts {
        lower(p, map, kit);
    }
    puts
}

#[cfg(test)]
mod tests;
