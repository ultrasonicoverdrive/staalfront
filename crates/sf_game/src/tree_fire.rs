//! Trees that catch fire (WP11.12u, `docs/rules/props_view.md`): which impacts and wrecks set a tree alight, when,
//! and how long it burns. The numbers are in `assets/config/tree_fire.ron`.
//!
//! Picture only. No random source and no wall clock: whether a tree catches and after how long is a hash of the tick
//! of what set it off and the tree's cell, so two replays of one match show the same fires. A candidate waits for its
//! own tick and candidates are let in by (tick, prop), so it does not matter which frame brought them. Nothing is
//! saved: after loading a game only the wrecks that still lie set their trees alight again (from their own tick), a
//! tree that an impact had burnt is green again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Deserialize;
use sf_data::sprite_table::{Flames, Piece};

/// The text of `assets/config/tree_fire.ron`, compiled in.
pub const EMBEDDED_TREE_FIRE: &str = include_str!("../../../assets/config/tree_fire.ron");

/// Metres of one cell.
const CELL_M: f32 = sf_math::render_bridge::METRES_PER_CELL;

/// One kind of prop that burns.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    /// The kind's id in `prop_defs.ron`.
    pub id: String,
    pub burn_ticks: u32,
    pub body_m: f32,
    /// The two heights of its flames, metres.
    pub crown: (f32, f32),
    /// How far from the trunk its flames stand, metres.
    pub crown_radius_m: f32,
    /// How wide the ground under it is scorched, metres.
    pub scorch_m: f32,
}

/// What one sort of source does to the trees round it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    pub radius_m: f32,
    pub chance_permille: u32,
    /// Least and most ticks from the source to the flames.
    pub delay_ticks: (u32, u32),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Impacts {
    pub damage_types: Vec<String>,
    pub radius_m: f32,
    pub chance_permille: u32,
    pub delay_ticks: (u32, u32),
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Deaths {
    pub min_m: f32,
    pub radius_m: f32,
    pub chance_permille: u32,
    pub delay_ticks: (u32, u32),
}

/// `tree_fire.ron`, checked.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TreeFireCfg {
    pub trees: Vec<Tree>,
    pub max_burning: u32,
    pub char_at_permille: u32,
    /// The colour a burning crown goes to (sRGB), and the share of its leaves left when the bare model takes over.
    pub singe: (u8, u8, u8),
    pub leaves_left_permille: u32,
    pub charred_log_dim_permille: u32,
    pub impacts: Impacts,
    pub deaths: Deaths,
    pub wrecks: Reach,
    pub splinter_radius_m: f32,
    pub splinter_height_m: f32,
    pub wood: (u8, u8, u8),
    pub splinters: Vec<Piece>,
    pub flames: Flames,
}

impl TreeFireCfg {
    /// Parses and checks `text`.
    pub fn from_ron(text: &str) -> Result<TreeFireCfg, String> {
        let c: TreeFireCfg = ron::from_str(text).map_err(|e| e.to_string())?;
        for t in &c.trees {
            if t.burn_ticks == 0 || t.body_m <= 0.0 {
                return Err(format!("trees \"{}\": burn_ticks and body_m above 0", t.id));
            }
        }
        for (name, (least, most), chance) in [
            ("impacts", c.impacts.delay_ticks, c.impacts.chance_permille),
            ("deaths", c.deaths.delay_ticks, c.deaths.chance_permille),
            ("wrecks", c.wrecks.delay_ticks, c.wrecks.chance_permille),
        ] {
            // A source is taken in by a later frame than its tick: the delay covers that.
            if least < 10 || most < least || chance > 1000 {
                return Err(format!(
                    "{name}: delay 10 or more and rising, chance to 1000"
                ));
            }
        }
        if c.char_at_permille == 0 || c.char_at_permille > 1000 {
            return Err("char_at_permille: 1 to 1000".into());
        }
        Ok(c)
    }

    /// The compiled-in file.
    pub fn shipped() -> &'static TreeFireCfg {
        static SHIPPED: OnceLock<TreeFireCfg> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            TreeFireCfg::from_ron(EMBEDDED_TREE_FIRE)
                .unwrap_or_else(|e| panic!("assets/config/tree_fire.ron: {e}"))
        })
    }

    /// The row of the kind `id`, or `None` for what does not burn.
    pub fn tree(&self, id: &str) -> Option<&Tree> {
        self.trees.iter().find(|t| t.id == id)
    }
}

/// Something hot, as the effects took it from the sim: a hit or the death of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heat {
    pub tick: u64,
    /// Metres, `[x, z]`.
    pub pos: [f32; 2],
    pub source: Source,
}

/// Which sort of source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Impact,
    Death,
    Wreck,
}

/// A tree as the fire knows it.
#[derive(Clone, Copy, Debug)]
struct Stand {
    /// Where it is drawn, metres.
    at: [f32; 2],
    cell: (u32, u32),
    tree: &'static Tree,
    /// The tick it caught.
    lit: Option<u64>,
    /// The local player has seen it burning or burnt.
    known: bool,
}

/// What a tree looks like now, to the local player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Green,
    /// Burning, `ticks` after it caught.
    Burning {
        ticks: u64,
    },
    Charred,
}

/// The fires of the trees of one match.
#[derive(Debug, Default)]
pub struct TreeFires {
    /// By prop index; only trees are in it.
    stands: BTreeMap<u32, Stand>,
    /// The trees by cell.
    cells: BTreeMap<(u32, u32), u32>,
    /// (the tick it would catch, prop).
    waiting: BTreeSet<(u64, u32)>,
    /// Lit trees, in the order they caught.
    lit: Vec<u32>,
    /// Wrecks already looked at, by (born, x, y).
    wrecks: BTreeSet<(u64, i64, i64)>,
}

/// A number from a tick, a cell and a salt, the same every time.
fn hash(tick: u64, cell: (u32, u32), salt: u64) -> u64 {
    let mut x = tick
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(u64::from(cell.0) << 32 | u64::from(cell.1))
        ^ salt.wrapping_mul(0xd6e8_feb8_6659_fd93);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

impl TreeFires {
    /// Forgets everything: a new table of props.
    pub fn clear(&mut self) {
        *self = TreeFires::default();
    }

    /// Prop `index` of kind `id` on `cell`, drawn at `at` metres. Nothing happens for what is no tree.
    pub fn add(&mut self, index: u32, id: &str, cell: (u32, u32), at: [f32; 2]) {
        if let Some(tree) = TreeFireCfg::shipped().tree(id) {
            self.cells.insert(cell, index);
            self.stands.insert(
                index,
                Stand {
                    at,
                    cell,
                    tree,
                    lit: None,
                    known: false,
                },
            );
        }
    }

    /// Whether there is a tree at all.
    pub fn is_empty(&self) -> bool {
        self.stands.is_empty()
    }

    /// The trees within `radius_m` of `pos`, with their place.
    pub fn near(&self, pos: [f32; 2], radius_m: f32) -> impl Iterator<Item = (u32, [f32; 2])> + '_ {
        let cell = |m: f32| (m / CELL_M).floor().max(0.0) as u32;
        // A tree stands less than a cell off the middle of its own.
        let (lx, hx) = (
            cell(pos[0] - radius_m - CELL_M),
            cell(pos[0] + radius_m + CELL_M),
        );
        let (ly, hy) = (
            cell(pos[1] - radius_m - CELL_M),
            cell(pos[1] + radius_m + CELL_M),
        );
        self.cells
            .range((lx, 0)..=(hx, u32::MAX))
            .filter(move |((_, y), _)| (ly..=hy).contains(y))
            .filter_map(move |(_, &i)| {
                let s = &self.stands[&i];
                let (dx, dz) = (s.at[0] - pos[0], s.at[1] - pos[1]);
                (dx * dx + dz * dz <= radius_m * radius_m).then_some((i, s.at))
            })
    }

    /// Puts the trees `heat` may set alight in the queue.
    pub fn heat(&mut self, heat: &Heat) {
        let cfg = TreeFireCfg::shipped();
        let (radius_m, chance, (least, most)) = match heat.source {
            Source::Impact => (
                cfg.impacts.radius_m,
                cfg.impacts.chance_permille,
                cfg.impacts.delay_ticks,
            ),
            Source::Death => (
                cfg.deaths.radius_m,
                cfg.deaths.chance_permille,
                cfg.deaths.delay_ticks,
            ),
            Source::Wreck => (
                cfg.wrecks.radius_m,
                cfg.wrecks.chance_permille,
                cfg.wrecks.delay_ticks,
            ),
        };
        let near: Vec<u32> = self.near(heat.pos, radius_m).map(|n| n.0).collect();
        for i in near {
            let s = self.stands[&i];
            if s.lit.is_some() || hash(heat.tick, s.cell, 1) % 1000 >= u64::from(chance) {
                continue;
            }
            let delay = u64::from(least) + hash(heat.tick, s.cell, 2) % u64::from(most - least + 1);
            self.waiting.insert((heat.tick + delay, i));
        }
    }

    /// A wreck born at tick `born` that lies at `pos` metres: looked at once.
    pub fn wreck(&mut self, born: u64, key: (i64, i64), pos: [f32; 2]) {
        if self.wrecks.insert((born, key.0, key.1)) {
            self.heat(&Heat {
                tick: born,
                pos,
                source: Source::Wreck,
            });
        }
    }

    /// Lets in the candidates whose tick has come, up to the cap. `fallen(i, tick)`: tree `i` was down before `tick`.
    /// Whether any tree caught.
    pub fn admit(&mut self, now: u64, fallen: impl Fn(u32, u64) -> bool) -> bool {
        let cap = TreeFireCfg::shipped().max_burning as usize;
        let mut any = false;
        while let Some(&(start, i)) = self.waiting.first() {
            if start > now {
                break;
            }
            self.waiting.pop_first();
            if self.stands[&i].lit.is_some() || fallen(i, start) {
                continue;
            }
            let burning = self
                .lit
                .iter()
                .filter(|j| {
                    let s = &self.stands[j];
                    s.lit
                        .is_some_and(|l| l + u64::from(s.tree.burn_ticks) > start)
                })
                .count();
            if burning >= cap {
                continue;
            }
            if let Some(s) = self.stands.get_mut(&i) {
                s.lit = Some(start);
                self.lit.push(i);
                any = true;
            }
        }
        any
    }

    /// The local player sees what `visible(i)` says: a lit tree in sight is known from now on. Whether one became so.
    pub fn see(&mut self, visible: impl Fn(u32) -> bool) -> bool {
        let mut any = false;
        for &i in &self.lit {
            if let Some(s) = self.stands.get_mut(&i)
                && !s.known
                && visible(i)
            {
                s.known = true;
                any = true;
            }
        }
        any
    }

    /// The lit trees, in the order they caught.
    pub fn lit(&self) -> &[u32] {
        &self.lit
    }

    /// The row and the fire of prop `i`: the tree and the ticks since it caught.
    pub fn since(&self, i: u32, now: u64) -> Option<(&'static Tree, u64)> {
        let s = self.stands.get(&i)?;
        Some((s.tree, now.checked_sub(s.lit?)?))
    }

    /// What the player takes prop `i` to look like at tick `now`: green until seen alight.
    pub fn look(&self, i: u32, now: u64) -> Look {
        match self.stands.get(&i) {
            Some(s) if s.known => match self.since(i, now) {
                Some((t, ticks)) if ticks < u64::from(t.burn_ticks) => Look::Burning { ticks },
                Some(_) => Look::Charred,
                None => Look::Green,
            },
            _ => Look::Green,
        }
    }

    /// Where the flames of prop `i` are drawn, its seed and its place in metres.
    pub fn flame_of(&self, i: u32) -> Option<(u64, [f32; 2], u64)> {
        let s = self.stands.get(&i)?;
        let lit = s.lit?;
        Some((lit, s.at, hash(lit, s.cell, 3)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` pines in a row of cells along x from (10, 10), each in the middle of its cell.
    fn wood(n: u32) -> TreeFires {
        let mut w = TreeFires::default();
        for i in 0..n {
            let cell = (10 + i, 10);
            w.add(i, "pine", cell, [cell.0 as f32 * 4.0 + 2.0, 42.0]);
        }
        w
    }

    /// Hits on every tree of `w`, at ticks 0 to 9.
    fn shell(w: &mut TreeFires, n: u32, source: Source) {
        for tick in 0..10 {
            for i in 0..n {
                w.heat(&Heat {
                    tick,
                    pos: [(10 + i) as f32 * 4.0 + 2.0, 42.0],
                    source,
                });
            }
        }
    }

    #[test]
    fn a_hit_sets_the_trees_round_it_alight_after_its_delay_and_nothing_else() {
        let mut w = wood(8);
        w.add(20, "hedge", (10, 11), [42.0, 46.0]);
        w.add(21, "house_small", (11, 11), [46.0, 46.0]);
        for tick in 0..40 {
            w.heat(&Heat {
                tick,
                pos: [42.0, 42.0],
                source: Source::Impact,
            });
        }
        assert!(!w.admit(19, |_, _| false), "no sooner than 20 ticks");
        assert!(w.lit().is_empty());
        assert!(w.admit(200, |_, _| false));
        let mut lit = w.lit().to_vec();
        lit.sort_unstable();
        // Cells are 4 m: 6 m from the first tree reaches the next one and no further; no hedge and no house.
        assert_eq!(lit, [0, 1]);
    }

    #[test]
    fn a_hit_catches_with_its_chance_and_no_more_often() {
        let caught = (0..1000)
            .filter(|&tick| {
                let mut w = wood(1);
                w.heat(&Heat {
                    tick,
                    pos: [42.0, 42.0],
                    source: Source::Impact,
                });
                !w.waiting.is_empty()
            })
            .count();
        assert!((550..650).contains(&caught), "{caught} of 1000");
    }

    #[test]
    fn the_same_hits_make_the_same_fires_whatever_the_frames() {
        let (mut a, mut b) = (wood(30), wood(30));
        for w in [&mut a, &mut b] {
            shell(w, 30, Source::Impact);
        }
        a.admit(2000, |_, _| false);
        for now in 0..2000 {
            b.admit(now, |_, _| false);
        }
        assert_eq!(a.lit(), b.lit());
        for &i in a.lit() {
            assert_eq!(a.since(i, 2000).map(|s| s.1), b.since(i, 2000).map(|s| s.1));
        }
    }

    #[test]
    fn no_more_than_twelve_burn_at_once() {
        let mut w = wood(30);
        shell(&mut w, 30, Source::Death);
        w.admit(200, |_, _| false);
        assert_eq!(w.lit().len(), 12);
        // Burnt out, there is room again.
        w.heat(&Heat {
            tick: 1000,
            pos: [(10 + 29) as f32 * 4.0 + 2.0, 42.0],
            source: Source::Death,
        });
        for tick in 1001..1010 {
            w.heat(&Heat {
                tick,
                pos: [(10 + 29) as f32 * 4.0 + 2.0, 42.0],
                source: Source::Death,
            });
        }
        w.admit(1200, |_, _| false);
        assert!(w.lit().len() > 12, "{}", w.lit().len());
    }

    #[test]
    fn a_tree_that_was_down_does_not_catch() {
        let mut w = wood(3);
        shell(&mut w, 3, Source::Death);
        w.admit(500, |i, _| i == 1);
        assert!(!w.lit().contains(&1));
        assert!(!w.lit().is_empty());
    }

    #[test]
    fn a_fire_shows_once_seen_and_the_tree_stays_charred() {
        let mut w = wood(1);
        shell(&mut w, 1, Source::Death);
        w.admit(100, |_, _| false);
        let lit = 100 - w.since(0, 100).unwrap().1;
        // Alight and unseen: green to the player, however long ago.
        w.see(|_| false);
        assert_eq!(w.look(0, lit + 10), Look::Green);
        assert_eq!(w.look(0, lit + 5000), Look::Green);
        w.see(|_| true);
        assert_eq!(w.look(0, lit + 10), Look::Burning { ticks: 10 });
        // Out of sight again: what was seen burning is charred later.
        w.see(|_| false);
        assert_eq!(w.look(0, lit + 639), Look::Burning { ticks: 639 });
        assert_eq!(w.look(0, lit + 640), Look::Charred);
        assert_eq!(w.look(0, lit + 100_000), Look::Charred);
    }

    #[test]
    fn a_wreck_is_looked_at_once() {
        let mut w = wood(8);
        for born in 0..6 {
            w.wreck(born, (0, 0), [42.0, 42.0]);
            w.wreck(born, (0, 0), [42.0, 42.0]);
        }
        let waiting = w.waiting.len();
        w.wreck(0, (0, 0), [42.0, 42.0]);
        assert_eq!(w.waiting.len(), waiting);
        assert!(waiting > 0 && waiting <= 6 * 2);
    }

    #[test]
    fn the_shipped_numbers_are_pinned() {
        let c = TreeFireCfg::shipped();
        let trees: Vec<_> = c
            .trees
            .iter()
            .map(|t| {
                let around = (t.crown_radius_m, t.scorch_m);
                (t.id.as_str(), t.burn_ticks, t.body_m, t.crown, around)
            })
            .collect();
        assert_eq!(
            trees,
            [
                ("sapling", 260, 3.0, (1.0, 2.2), (0.6, 3.5)),
                ("pine", 640, 8.0, (1.8, 6.0), (1.2, 7.0)),
                ("broadleaf", 700, 7.0, (2.6, 5.6), (2.2, 8.5)),
            ]
        );
        assert_eq!(
            (c.max_burning, c.char_at_permille, c.leaves_left_permille),
            (12, 550, 350)
        );
        assert_eq!(c.charred_log_dim_permille, 220);
        assert_eq!(c.singe, (190, 64, 24));
        let i = &c.impacts;
        assert_eq!(
            i.damage_types,
            ["shell", "cannon", "demolition", "charge", "rocket"]
        );
        assert_eq!(
            (i.radius_m, i.chance_permille, i.delay_ticks),
            (6.0, 600, (20, 60))
        );
        let d = &c.deaths;
        assert_eq!(
            (d.min_m, d.radius_m, d.chance_permille, d.delay_ticks),
            (3.0, 7.0, 700, (30, 90))
        );
        let w = &c.wrecks;
        assert_eq!(
            (w.radius_m, w.chance_permille, w.delay_ticks),
            (7.0, 650, (60, 240))
        );
        assert_eq!(
            (c.splinter_radius_m, c.splinter_height_m, c.wood),
            (4.0, 2.0, (86, 62, 40))
        );
    }
}
