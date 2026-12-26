//! Map props as the picture draws them (WP11.14i, `docs/rules/props_view.md`): the book of every prop, what the
//! local player last saw of each, and the motions the instancer draws.
//!
//! * The book is made from the whole table once ([`PropBook::install`], `prop_events::table_of`) and kept
//!   current by the events of the sim thread ([`PropBook::apply`]); the snapshot carries none of it.
//! * **Last seen.** In a world with vision rules a prop is drawn as the local player last saw it: a prop on a
//!   visible cell is written into the book as it is now, a prop on a cell that is only explored (fog) keeps what
//!   was last written, and a prop whose cells were never explored is not drawn. A tree that falls out of sight
//!   stands until its cell is seen again. In a world without vision rules every prop is shown as it is.
//! * **Stage.** A standing prop is drawn as the damage stage its hit points are in (`damage.ron`, the thresholds
//!   structures use), with the stage model when the art has one; a fallen prop as what it left, along the
//!   direction it fell in.
//! * **Place.** A tree or a rock stands a little off the middle of its cell and is a little smaller or larger than its
//!   model (WP11.14g, `loose` in `prop_looks.ron`), fixed by its cell; what it leaves, its dust and its smoke go
//!   along. The cell a click finds it by is the simulation's.
//! * **Ids.** A prop's motion has the id `(PROP_SLOT_BASE + index, PROP_GENERATION)`: a slot no entity can have, so
//!   a pick of a prop names no entity (a force-fire order of a later WP reads the index out of it with
//!   [`prop_index_of`]).
//!
//! Presentation only: nothing here reaches the simulation.

use sf_data::damage::{Damage, Stage};
use sf_data::props::PropDefs;
use sf_math::{Facing, Fx, Vec2};
use sf_render::{FallPose, Motion, UnitId};
use sf_sim::props::{FALL_STEPS, PropView};
use sf_sim::{Cell, Visibility};

use crate::looks::{Looks, PROP_COLOUR_BASE, PROP_GENERATION, PROP_SLOT_BASE};
use crate::prop_events::PropEvent;
use crate::prop_fx::{Burning, Fall, FallStyle, PropFx};
use crate::prop_looks::{Loose, PropLooks, PropPiece};
use crate::sim_snapshot::SimSnapshot;
use crate::tree_fire::{self, Heat, TreeFireCfg, TreeFires};
use sf_data::props::Patch;

/// The facing steps one fall direction is: a full turn of 256 steps over [`FALL_STEPS`] directions.
const FACING_PER_FALL_STEP: u8 = (256 / FALL_STEPS as u32) as u8;

/// The index of the prop an id of the picture names, or `None` for the id of anything else.
pub fn prop_index_of(id: UnitId) -> Option<u32> {
    (id.generation() == PROP_GENERATION)
        .then(|| id.index().checked_sub(PROP_SLOT_BASE))
        .flatten()
}

/// What the local player has seen of a prop.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Never: the prop is not drawn.
    Never,
    /// It stood, in this damage stage.
    Standing(Stage),
    /// It had fallen, in this direction.
    Fallen(u8),
}

/// A prop as the sim reports it.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Row {
    kind: u16,
    cell: Cell,
    footprint: (u8, u8),
    /// Where it is drawn, in cells ([`place_of`]).
    at: Vec2,
    /// Its size, times that of its model.
    size: f32,
    facing: u8,
    hp: u32,
    max_hp: u32,
    fell: Option<u8>,
    /// The tick the event that brought the fall was filed for; `None` for a prop that stands or one that was
    /// already down when the table was read (a loaded game): its fall is not played.
    fell_tick: Option<u64>,
}

/// A fall the picture is watching: the stage the prop stood in when it went, and the tick its fall began.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Anim {
    start: u64,
    stage: Stage,
    fall: &'static Fall,
}

/// A prop that has landed: the dust the picture raises where it stood (taken with [`PropBook::take_impacts`]).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Impact {
    /// The prop's index.
    pub index: u32,
    /// Where it is drawn, in cells.
    pub at: Vec2,
    /// Dust puffs.
    pub count: u32,
    /// The dust starts within this radius, metres.
    pub radius_m: f32,
}

/// What a smoking prop gives off now.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Smoke {
    /// It stands damaged: the smoke and fire of a structure in this stage (`damage.ron`).
    Burning(Stage),
    /// It lies in ruins: `per_second` puffs of the wreck smoke, times `fade` (1 down to 0 over the end).
    Rubble { per_second: f32, fade: f32 },
}

/// A prop that smokes, as the picture sees it (see [`PropBook::smoke_sources`]).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SmokeSource {
    /// The prop's index.
    pub index: u32,
    /// Where it is drawn, in cells.
    pub at: Vec2,
    /// The longer side of its footprint, cells.
    pub length_cells: u8,
    /// What it gives off.
    pub smoke: Smoke,
}

/// A burning tree for the flames.
#[derive(Copy, Clone, Debug)]
pub struct TreeFlame {
    /// The prop's index.
    pub index: u32,
    /// Where it stands, metres `[x, z]`.
    pub at: [f32; 2],
    /// Its own number.
    pub seed: u64,
    /// The tick it caught.
    pub lit: u64,
    pub tree: &'static tree_fire::Tree,
}

/// The palette colours of a kind, by the piece they belong to.
#[derive(Copy, Clone, Debug)]
struct KindColours {
    standing: u8,
    fallen: u8,
}

/// The props of the scene. See the module documentation.
#[derive(Debug, Default)]
pub struct PropBook {
    /// The scrub patches of the map, for the picture alone (WP12.9-8).
    scrub: Vec<Patch>,
    /// The ruin patches of the map (WP12.8-11), for the picture alone.
    ruins: Vec<Patch>,
    /// By prop: it is a ruin from the start.
    is_ruin: Vec<bool>,
    /// The pieces that close the gaps between neighbouring wall props (WP12.8-11).
    joints: Vec<Joint>,
    /// By prop: it is scrub, and drawn as bushes while it stands.
    is_scrub: Vec<bool>,
    /// The kind numbers of the bushes of `prop_looks.ron` `scrub`, in its order.
    bush_kinds: Vec<u16>,
    /// The trees that catch fire (WP11.12u).
    fires: TreeFires,
    /// The lit trees and the step of their look the motions were made with.
    fire_drawn: Vec<(u32, u64)>,
    rows: Vec<Row>,
    seen: Vec<Seen>,
    motions: Vec<Motion>,
    /// By kind number.
    colours: Vec<Option<KindColours>>,
    /// Something changed since the motions were made.
    dirty: bool,
    /// The book changed (a table, an event) since `seen` was last brought up to date.
    stale: bool,
    /// The fall the picture is watching, by prop (WP11.14j).
    anims: Vec<Option<Anim>>,
    /// Whether any cell of the prop was visible when `seen` was last brought up to date.
    visible: Vec<bool>,
    /// By kind number: how it falls and how it burns, from `prop_fx.ron`.
    kind_fx: Vec<(Option<&'static Fall>, Option<&'static Burning>)>,
    /// The props whose kind burns, ascending.
    smokers: Vec<u32>,
    /// The landings since [`PropBook::take_impacts`].
    impacts: Vec<Impact>,
    /// The trees in sight that stand scorched ground since [`PropBook::take_burns`]: where, metres, and how wide.
    burns: Vec<([f32; 2], f32)>,
    /// The props whose ground is scorched already, ascending.
    scorched: Vec<u32>,
    /// The snapshot tick of the last [`PropBook::update`].
    tick: u64,
    /// Falls played to the end since the book was made.
    landings: u64,
    /// How many props have a fall being watched (the `Some`s of `anims`), so that a tick with none costs nothing.
    active: usize,
    /// The fog version `seen` was last brought up to date with.
    fog: Option<u64>,
    events_applied: u64,
    rebuilds: u64,
}

impl PropBook {
    /// A book of a world without props.
    pub fn new() -> PropBook {
        PropBook::default()
    }

    /// The scrub patches of the map; say it before the table is installed.
    pub fn set_scrub(&mut self, patches: &[Patch]) {
        self.scrub = patches.to_vec();
    }

    /// The ruin patches of the map; say it before the table is installed.
    pub fn set_ruins(&mut self, patches: &[Patch]) {
        self.ruins = patches.to_vec();
    }

    /// Replaces everything with the whole table `table` (the first drain after the sim thread was made, or after a
    /// jump): nothing is seen yet.
    pub fn install(&mut self, table: &[PropView]) {
        let defs = PropDefs::embedded();
        let looks = PropLooks::shipped();
        let max_kind = defs
            .props
            .iter()
            .map(|d| d.kind)
            .max()
            .map_or(0, usize::from);
        self.colours = vec![None; max_kind + 1];
        for d in &defs.props {
            let Some(look) = looks.look_of(&d.id) else {
                continue;
            };
            let colour =
                |name: &str| PROP_COLOUR_BASE + looks.colour_index(name).unwrap_or(0) as u8;
            self.colours[usize::from(d.kind)] = Some(KindColours {
                standing: colour(&look.standing.colour),
                fallen: look.fallen.as_ref().map_or(0, |f| colour(&f.colour)),
            });
        }
        let fx = PropFx::shipped();
        self.kind_fx = vec![(None, None); max_kind + 1];
        for d in &defs.props {
            self.kind_fx[usize::from(d.kind)] = (fx.fall_of(&d.id), fx.burning_of(&d.id));
        }
        let max_hp_of = |kind: u16| {
            defs.props
                .iter()
                .find(|d| d.kind == kind)
                .map_or(0, |d| match d.durability {
                    sf_data::props::Durability::Hp(hp) => hp,
                    sf_data::props::Durability::Indestructible => 0,
                })
        };
        let mut loose = vec![None; max_kind + 1];
        for d in &defs.props {
            loose[usize::from(d.kind)] = looks.look_of(&d.id).and_then(|l| l.loose);
        }
        self.rows = table
            .iter()
            .map(|v| {
                (
                    v,
                    place_of(v, loose.get(usize::from(v.kind)).copied().flatten()),
                )
            })
            .map(|(v, (at, size))| Row {
                kind: v.kind,
                cell: v.cell,
                footprint: v.footprint,
                at,
                size,
                facing: v.facing.raw(),
                hp: v.hp,
                max_hp: max_hp_of(v.kind),
                fell: v.fell,
                fell_tick: None,
            })
            .collect();
        self.fires.clear();
        self.fire_drawn.clear();
        self.burns.clear();
        self.scorched.clear();
        for (i, row) in self.rows.iter().enumerate() {
            if let Some(d) = defs.props.iter().find(|d| d.kind == row.kind) {
                let at = sf_math::render_bridge::vec2_cells_to_metres(row.at);
                self.fires
                    .add(i as u32, &d.id, (row.cell.x, row.cell.y), at);
            }
        }
        let kind_of = |id: &str| defs.get(id).map_or(0, |d| d.kind);
        let scrub_of = kind_of(&looks.scrub.of);
        self.bush_kinds = looks.scrub.bushes.iter().map(|b| kind_of(&b.0)).collect();
        self.is_scrub = table
            .iter()
            .map(|v| v.kind == scrub_of && self.scrub.iter().any(|p| p.holds(v.cell.x, v.cell.y)))
            .collect();
        self.is_ruin = table
            .iter()
            .map(|v| {
                looks.ruins.of.iter().any(|id| kind_of(id) == v.kind)
                    && self.ruins.iter().any(|p| p.holds(v.cell.x, v.cell.y))
            })
            .collect();
        let joined: Vec<u16> = looks.joined.of.iter().map(|id| kind_of(id)).collect();
        self.joints = joints_of(table, &joined);
        self.seen = vec![Seen::Never; self.rows.len()];
        self.anims = vec![None; self.rows.len()];
        self.active = 0;
        self.visible = vec![false; self.rows.len()];
        self.impacts.clear();
        self.smokers = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                self.kind_fx
                    .get(usize::from(r.kind))
                    .is_some_and(|k| k.1.is_some())
            })
            .map(|(i, _)| i as u32)
            .collect();
        self.motions.clear();
        self.fog = None;
        self.stale = true;
        self.dirty = true;
    }

    /// Takes in the events of the sim thread: the props they name are now as they say.
    pub fn apply(&mut self, events: &[PropEvent]) {
        for e in events {
            let Some(row) = self.rows.get_mut(e.index as usize) else {
                continue;
            };
            row.hp = e.hp;
            let fell = (e.fell != crate::prop_events::STANDING).then_some(e.fell);
            row.fell_tick = match (row.fell, fell) {
                (None, Some(_)) => Some(e.tick),
                (Some(_), Some(_)) => row.fell_tick,
                _ => None,
            };
            row.fell = fell;
            self.events_applied += 1;
            self.stale = true;
        }
    }

    /// How many props the book has.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the book has no props.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The prop that stands on the cell under `point` and can be hurt (WP11.14k): its index. A fallen prop, an
    /// indestructible one (no hit points) and one the local player has not explored are not there for a force-fire
    /// click. Props are never picked as units (they are `inert`), so this is the one lookup of the game. On a cell in
    /// sight it reads the book's own rows; on one only explored it reads what the local player last saw, as the
    /// picture does, so the cursor never tells of a fall nobody watched (sweep K2, 17-12-2026).
    pub fn prop_at(&self, snap: &SimSnapshot, point: Vec2) -> Option<u32> {
        let cell = snap.cell_at(point)?;
        let fogged = snap.fog_version().is_some();
        self.rows
            .iter()
            .enumerate()
            .position(|(i, r)| {
                let under = cell.x >= r.cell.x
                    && cell.y >= r.cell.y
                    && cell.x < r.cell.x + u32::from(r.footprint.0)
                    && cell.y < r.cell.y + u32::from(r.footprint.1);
                if !under || r.max_hp == 0 {
                    return false;
                }
                let truth = r.fell.is_none() && r.hp > 0;
                match if fogged {
                    best_visibility(snap, r)
                } else {
                    Visibility::Visible
                } {
                    Visibility::Visible => truth,
                    Visibility::Fog => match self.seen.get(i) {
                        Some(Seen::Standing(_)) => true,
                        Some(Seen::Never) => truth,
                        _ => false,
                    },
                    Visibility::Shroud => false,
                }
            })
            .map(|i| i as u32)
    }

    /// What the local player has seen of prop `index`.
    pub fn seen_of(&self, index: u32) -> Option<Seen> {
        self.seen.get(index as usize).copied()
    }

    /// The hit points and the fall direction of prop `index` as the book knows them (what the sim reported, not what
    /// was seen).
    pub fn state_of(&self, index: u32) -> Option<(u32, Option<u8>)> {
        self.rows.get(index as usize).map(|r| (r.hp, r.fell))
    }

    /// Events taken in since the book was made.
    pub fn events_applied(&self) -> u64 {
        self.events_applied
    }

    /// How many times the motions were made anew.
    pub fn rebuilds(&self) -> u64 {
        self.rebuilds
    }

    /// Falls played to the end since the book was made.
    pub fn landings(&self) -> u64 {
        self.landings
    }

    /// How many falls are being watched now.
    pub fn falling(&self) -> usize {
        self.active
    }

    /// The landings since the last call, ascending by prop: the dust to raise. The picture asks once per frame.
    pub fn take_impacts(&mut self) -> Vec<Impact> {
        std::mem::take(&mut self.impacts)
    }

    /// The ground to scorch since the last call: each tree once, when it is first seen burning or charred.
    pub fn take_burns(&mut self) -> Vec<([f32; 2], f32)> {
        std::mem::take(&mut self.burns)
    }

    /// The props that smoke now: a house the local player sees (a cell of it is visible) that stands damaged,
    /// and the rubble of one that fell not long ago. Ascending by index.
    pub fn smoke_sources(&self) -> impl Iterator<Item = SmokeSource> + '_ {
        self.smokers.iter().filter_map(move |&i| {
            let (row, seen) = (&self.rows[i as usize], self.seen[i as usize]);
            if !self.visible[i as usize] {
                return None;
            }
            let burn = self.kind_fx.get(usize::from(row.kind))?.1?;
            let smoke = match (self.anims[i as usize], seen) {
                (Some(a), _) => Smoke::Burning(a.stage),
                (None, Seen::Standing(Stage::Intact)) => return None,
                (None, Seen::Standing(stage)) => Smoke::Burning(stage),
                (None, Seen::Fallen(_)) => {
                    let elapsed = self.tick.checked_sub(row.fell_tick?)?;
                    let ticks = u64::from(burn.rubble_smoke_ticks);
                    if elapsed >= ticks {
                        return None;
                    }
                    let tail = (ticks as f32 * burn.rubble_fade_fraction).max(1.0);
                    Smoke::Rubble {
                        per_second: burn.rubble_per_second,
                        fade: ((ticks - elapsed) as f32 / tail).min(1.0),
                    }
                }
                (None, Seen::Never) => return None,
            };
            Some(SmokeSource {
                index: i,
                at: row.at,
                length_cells: row.footprint.0.max(row.footprint.1),
                smoke,
            })
        })
    }

    /// The props the instancer draws: those the local player has seen, in index order. Valid after
    /// [`PropBook::update`].
    pub fn motions(&self) -> &[Motion] {
        &self.motions
    }

    /// Brings what was seen up to date with `snap` and makes the motions anew if anything they depend on changed.
    /// Cheap when nothing changed: a world with fog is read again only when its fog version moved or an event came;
    /// a world without fog only when an event came.
    pub fn update(&mut self, snap: &SimSnapshot, looks: &Looks) {
        let Some(roster) = looks.roster() else {
            // The crowd has no props.
            if !self.motions.is_empty() {
                self.motions.clear();
            }
            return;
        };
        let fog = snap.fog_version();
        self.tick = snap.tick().0;
        if self.stale || fog != self.fog {
            self.refresh_seen(snap, roster.damage());
            self.fog = fog;
            self.stale = false;
        }
        self.advance_falls();
        self.advance_fires(snap);
        if self.dirty {
            self.rebuild(roster);
            self.dirty = false;
        }
    }

    /// Trees catch fire from the wrecks of `snap` and from what [`PropBook::heat`] queued, and burn on.
    fn advance_fires(&mut self, snap: &SimSnapshot) {
        if self.fires.is_empty() {
            return;
        }
        for w in snap.wrecks() {
            if w.ticks_left > 0 && w.lifetime > 0 {
                let at = sf_math::render_bridge::vec2_cells_to_metres(w.pos);
                let key = (w.pos.x.raw(), w.pos.y.raw());
                self.fires.wreck(w.born.0, key, at);
            }
        }
        let rows = &self.rows;
        self.fires.admit(self.tick, |i, start| {
            rows.get(i as usize)
                .is_none_or(|r| r.fell.is_some() && r.fell_tick.is_none_or(|t| t <= start))
        });
        let visible = &self.visible;
        self.fires
            .see(|i| visible.get(i as usize).copied().unwrap_or(false));
        // The burning trees change together every fourth tick; a tree burnt bare and a charred one never.
        let cfg = TreeFireCfg::shipped();
        let now: Vec<(u32, u64)> = self
            .fires
            .lit()
            .iter()
            .map(|&i| {
                let step = match self.fires.look(i, self.tick) {
                    tree_fire::Look::Green => 0,
                    tree_fire::Look::Burning { ticks } => {
                        let bare = self.fires.since(i, self.tick).is_some_and(|(t, _)| {
                            ticks * 1000 >= u64::from(t.burn_ticks * cfg.char_at_permille)
                        });
                        match bare {
                            true => u64::MAX - 1,
                            false => 1 + self.tick / 4,
                        }
                    }
                    tree_fire::Look::Charred => u64::MAX,
                };
                (i, step)
            })
            .collect();
        for &(i, step) in &now {
            if step == 0 || self.visible.get(i as usize) != Some(&true) {
                continue;
            }
            let Err(at) = self.scorched.binary_search(&i) else {
                continue;
            };
            if let (Some((tree, _)), Some((_, place, _))) =
                (self.fires.since(i, self.tick), self.fires.flame_of(i))
            {
                self.scorched.insert(at, i);
                self.burns.push((place, tree.scorch_m));
            }
        }
        if now != self.fire_drawn {
            self.fire_drawn = now;
            self.dirty = true;
        }
    }

    /// Takes in what is hot (hits and deaths of the fight). Returns where splinters fly: the trees in sight that
    /// stand close to it.
    pub fn heat(&mut self, heats: &[Heat]) -> Vec<(Heat, [f32; 2])> {
        let cfg = TreeFireCfg::shipped();
        let mut hit = Vec::new();
        for h in heats {
            for (i, at) in self.fires.near(h.pos, cfg.splinter_radius_m) {
                let i = i as usize;
                if self.visible.get(i) == Some(&true) && self.rows[i].fell.is_none() {
                    hit.push((*h, at));
                }
            }
            self.fires.heat(h);
        }
        hit
    }

    /// What the local player takes prop `index` to look like.
    pub fn fire_look(&self, index: u32) -> tree_fire::Look {
        self.fires.look(index, self.tick)
    }

    /// The flames to draw: the standing trees in sight that burn.
    pub fn tree_flames(&self) -> impl Iterator<Item = TreeFlame> + '_ {
        self.fires.lit().iter().filter_map(|&i| {
            let tree_fire::Look::Burning { .. } = self.fires.look(i, self.tick) else {
                return None;
            };
            if !self.visible[i as usize] || self.rows[i as usize].fell.is_some() {
                return None;
            }
            let (tree, _) = self.fires.since(i, self.tick)?;
            let (lit, at, seed) = self.fires.flame_of(i)?;
            Some(TreeFlame {
                index: i,
                at,
                seed,
                lit,
                tree,
            })
        })
    }

    /// Moves the falls on to the snapshot's tick: a fall that is over becomes its landing (dust) and the prop lies as
    /// what it left; one that goes on makes the motions anew every tick, because its pose changed.
    fn advance_falls(&mut self) {
        if self.active == 0 {
            return;
        }
        for i in 0..self.anims.len() {
            let Some(a) = self.anims[i] else {
                continue;
            };
            self.dirty = true;
            if self.tick.saturating_sub(a.start) < u64::from(a.fall.ticks) {
                continue;
            }
            self.anims[i] = None;
            self.active -= 1;
            self.landings += 1;
            if self.visible[i] && a.fall.dust_count > 0 {
                self.impacts.push(Impact {
                    index: i as u32,
                    at: self.rows[i].at,
                    count: a.fall.dust_count,
                    radius_m: a.fall.dust_radius_m,
                });
            }
        }
    }

    fn refresh_seen(&mut self, snap: &SimSnapshot, damage: &Damage) {
        let fogged = snap.fog_version().is_some();
        let tick = snap.tick().0;
        for (i, row) in self.rows.iter().enumerate() {
            let best = if fogged {
                best_visibility(snap, row)
            } else {
                Visibility::Visible
            };
            self.visible[i] = best == Visibility::Visible;
            let now = match best {
                Visibility::Visible => seen_now(row, damage),
                // Explored but out of sight: what was last seen stays; a prop never seen but on explored ground
                // (a loaded game, a catch-up pass that skipped the moment) is taken as it is.
                Visibility::Fog if self.seen[i] == Seen::Never => seen_now(row, damage),
                _ => self.seen[i],
            };
            if now != self.seen[i] {
                // A tree seen going from standing to down within its fall time is watched falling; a prop that
                // appears down (never seen, a loaded game, a fall out of sight) lies at once.
                let watched = match (self.seen[i], now, best, row.fell_tick) {
                    (Seen::Standing(stage), Seen::Fallen(_), Visibility::Visible, Some(start)) => {
                        self.kind_fx
                            .get(usize::from(row.kind))
                            .and_then(|k| k.0)
                            .filter(|f| tick.saturating_sub(start) < u64::from(f.ticks))
                            .map(|fall| Anim { start, stage, fall })
                    }
                    _ => None,
                };
                self.active = self.active + usize::from(watched.is_some())
                    - usize::from(self.anims[i].is_some());
                self.anims[i] = watched;
                self.seen[i] = now;
                self.dirty = true;
            }
        }
    }

    fn rebuild(&mut self, roster: &crate::roster::Roster) {
        self.rebuilds += 1;
        self.motions.clear();
        for (i, (row, seen)) in self.rows.iter().zip(&self.seen).enumerate() {
            let colours = self.colours.get(usize::from(row.kind)).copied().flatten();
            let watched = self.anims[i].map(|a| {
                let elapsed = self.tick.saturating_sub(a.start);
                Watched {
                    stage: a.stage,
                    tip: a.fall.style == FallStyle::Tip,
                    prev: a.fall.pose_at(elapsed.saturating_sub(1)),
                    now: a.fall.pose_at(elapsed),
                }
            });
            // Scrub stands as bushes, which also go down as such; once down it looks as the hedge it is.
            if self.is_scrub[i] && (matches!(seen, Seen::Standing(_)) || watched.is_some()) {
                self.motions.extend(bush_motions(
                    roster,
                    row,
                    &self.bush_kinds,
                    i as u32,
                    colours,
                    watched,
                ));
            } else if self.is_ruin[i] && *seen != Seen::Never {
                let up = matches!(seen, Seen::Standing(_));
                self.motions
                    .extend(ruin_motions(roster, row, i as u32, colours, up, watched));
            } else if let Some(m) = prop_motion(
                roster,
                row,
                *seen,
                i as u32,
                colours,
                watched,
                self.fires.look(i as u32, self.tick),
                self.fires.since(i as u32, self.tick).map(|s| s.0),
            ) {
                self.motions.push(m);
            }
        }
        let size = PropLooks::shipped().joined.size;
        for j in &self.joints {
            let (a, b) = (j.ends.0 as usize, j.ends.1 as usize);
            let (Seen::Standing(stage), Seen::Standing(_)) = (self.seen[a], self.seen[b]) else {
                continue;
            };
            let kind = self.rows[a].kind;
            let colours = self.colours.get(usize::from(kind)).copied().flatten();
            let shape = roster
                .prop_shape(kind, PropPiece::of_stage(stage))
                .or_else(|| roster.prop_shape(kind, PropPiece::Standing));
            let (Some(shape), Some(colours)) = (shape, colours) else {
                continue;
            };
            let facing = Facing::new(j.facing);
            self.motions.push(
                Motion::from_fixed(shape, colours.standing, j.at, j.at, facing, facing)
                    .with_size(size as f32 / 1000.0)
                    .with_id(UnitId::from_parts(
                        PROP_SLOT_BASE + j.ends.0,
                        PROP_GENERATION,
                    ))
                    .with_structure(true)
                    .with_no_icon(true),
            );
        }
    }
}

/// Where the prop `v` is drawn, in cells, and its size times that of its model: the middle of its footprint at 1, or off
/// it by what `loose` gives its cell.
fn place_of(v: &PropView, loose: Option<Loose>) -> (Vec2, f32) {
    let ((dx, dy), size) = loose.map_or(((0, 0), 1000), |l| l.of(v.cell.x, v.cell.y));
    let along = |cell: u32, cells: u8, off: i32| {
        Fx::from_ratio(
            i64::from(cell) * 2000 + i64::from(cells) * 1000 + i64::from(off) * 2,
            2000,
        )
    };
    let at = Vec2::new(
        along(v.cell.x, v.footprint.0, dx),
        along(v.cell.y, v.footprint.1, dy),
    );
    (at, size as f32 / 1000.0)
}

/// A fall being watched, as `prop_motion` draws it: the stage the prop stood in, whether it tips toward the way it
/// falls (else it keeps its facing), and its pose at the end of the previous and of the current tick.
#[derive(Copy, Clone)]
struct Watched {
    stage: Stage,
    tip: bool,
    prev: FallPose,
    now: FallPose,
}

fn seen_now(row: &Row, damage: &Damage) -> Seen {
    match row.fell {
        Some(d) => Seen::Fallen(d),
        None => Seen::Standing(damage.stage(row.hp, row.max_hp)),
    }
}

/// The best sight the local player has of any cell of the footprint of `row`.
fn best_visibility(snap: &SimSnapshot, row: &Row) -> Visibility {
    let mut best = Visibility::Shroud;
    for dy in 0..u32::from(row.footprint.1) {
        for dx in 0..u32::from(row.footprint.0) {
            match snap.visibility(Cell::new(row.cell.x + dx, row.cell.y + dy)) {
                Visibility::Visible => return Visibility::Visible,
                Visibility::Fog => best = Visibility::Fog,
                Visibility::Shroud => {}
            }
        }
    }
    best
}

/// A wall piece between two wall props, only in the picture.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Joint {
    ends: (u32, u32),
    at: Vec2,
    facing: u8,
}

/// The pieces that close the runs of the `joined` kinds (WP12.8-11). Neighbours are cells beside each other, or
/// diagonal ones with no wall in either cell they share. A piece is a cell long (1000) and lies along x (facing 0) or
/// y (64). Where the nearest ends of two neighbours do not meet, a piece goes between them; where they are less than a
/// piece apart it ends at the far one instead of sticking out past it.
fn joints_of(table: &[PropView], joined: &[u16]) -> Vec<Joint> {
    let walls: std::collections::BTreeMap<(i64, i64), usize> = table
        .iter()
        .enumerate()
        .filter(|(_, v)| joined.contains(&v.kind) && v.footprint == (1, 1))
        .map(|(i, v)| ((i64::from(v.cell.x), i64::from(v.cell.y)), i))
        .collect();
    // In thousandths of a cell.
    let ends = |i: usize| {
        let v = &table[i];
        let c = (
            i64::from(v.cell.x) * 1000 + 500,
            i64::from(v.cell.y) * 1000 + 500,
        );
        if v.facing.raw() % 128 == 64 {
            [(c.0, c.1 - 500), (c.0, c.1 + 500)]
        } else {
            [(c.0 - 500, c.1), (c.0 + 500, c.1)]
        }
    };
    let mut joints = Vec::new();
    for (&(x, y), &i) in &walls {
        for (dx, dy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
            let Some(&k) = walls.get(&(x + dx, y + dy)) else {
                continue;
            };
            let diagonal = dx != 0 && dy != 0;
            if diagonal && (walls.contains_key(&(x + dx, y)) || walls.contains_key(&(x, y + dy))) {
                continue;
            }
            let apart = |(a, b): ((i64, i64), (i64, i64))| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2);
            let (ei, ek) = (ends(i), ends(k));
            let near = ei
                .iter()
                .flat_map(|&a| ek.iter().map(move |&b| (a, b)))
                .min_by_key(|&p| apart(p));
            let Some((a, b)) = near.filter(|&p| apart(p) > 0) else {
                continue;
            };
            let d = (b.0 - a.0, b.1 - a.1);
            // Facing by eighths of a turn: along x, a diagonal, along y, the other diagonal.
            let (dir, facing) = match (d.0.signum(), d.1.signum()) {
                (_, 0) => ((1, 0), 0),
                (0, _) => ((0, 1), 64),
                (s, t) if s == t => ((1, 1), 32),
                _ => ((1, -1), 96),
            };
            let mut at = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
            if dir.0 * dir.1 == 0 && d.0.abs() + d.1.abs() < 1000 {
                at = (b.0 - d.0.signum() * 500, b.1 - d.1.signum() * 500);
            }
            joints.push(Joint {
                ends: (i as u32, k as u32),
                at: Vec2::new(Fx::from_ratio(at.0, 1000), Fx::from_ratio(at.1, 1000)),
                facing,
            });
        }
    }
    joints
}

/// A house that is a ruin from the start (WP12.8-11): its broken stage (`up`, or going down as `watched` says),
/// darkened by soot, with the rubble of the fallen model round it. The rubble stays as it is when the rest falls.
/// Both have the prop's id.
fn ruin_motions(
    roster: &crate::roster::Roster,
    row: &Row,
    index: u32,
    colours: Option<KindColours>,
    up: bool,
    watched: Option<Watched>,
) -> impl Iterator<Item = Motion> {
    let look = &PropLooks::shipped().ruins;
    let facing = Facing::new(row.facing);
    let none = (FallPose::default(), FallPose::default());
    let heavy = (up || watched.is_some()).then(|| {
        (
            PropPiece::of_stage(Stage::Heavy),
            colours.map(|c| c.standing),
            1000,
            watched.map_or(none, |w| (w.prev, w.now)),
        )
    });
    let rubble = (
        PropPiece::Fallen,
        colours.map(|c| c.fallen),
        look.rubble,
        none,
    );
    heavy
        .into_iter()
        .chain([rubble])
        .filter_map(|(piece, colour, size, pose)| {
            Some((roster.prop_shape(row.kind, piece)?, colour?, size, pose))
        })
        .map(|(shape, colour, size, (prev, now))| {
            Motion::from_fixed(shape, colour, row.at, row.at, facing, facing)
                .with_size(row.size * size as f32 / 1000.0)
                .with_fall(prev, now)
                .with_dim(look.soot as f32 / 1000.0)
                .with_id(UnitId::from_parts(PROP_SLOT_BASE + index, PROP_GENERATION))
                .with_structure(true)
                .with_no_icon(true)
        })
        .collect::<Vec<_>>()
        .into_iter()
}

/// The bushes a standing or falling scrub prop is drawn as (WP12.9-8): all have the prop's id.
fn bush_motions<'a>(
    roster: &'a crate::roster::Roster,
    row: &'a Row,
    kinds: &'a [u16],
    index: u32,
    colours: Option<KindColours>,
    watched: Option<Watched>,
) -> impl Iterator<Item = Motion> + 'a {
    PropLooks::shipped()
        .scrub
        .bushes_of(row.cell.x, row.cell.y)
        .zip(kinds)
        .filter_map(move |(bush, &kind)| {
            let shape = roster.prop_shape(kind, PropPiece::Standing)?;
            let off = |v: i32| Fx::from_ratio(i64::from(v), 1000);
            let at = Vec2::new(row.at.x + off(bush.off.0), row.at.y + off(bush.off.1));
            let facing = Facing::new(bush.facing);
            let (prev, now) = watched.map_or((FallPose::default(), FallPose::default()), |w| {
                (w.prev, w.now)
            });
            Some(
                Motion::from_fixed(shape, colours?.standing, at, at, facing, facing)
                    .with_size(bush.size as f32 / 1000.0)
                    .with_dim(bush.tone as f32 / 1000.0)
                    .with_fall(prev, now)
                    .with_id(UnitId::from_parts(PROP_SLOT_BASE + index, PROP_GENERATION))
                    .with_structure(true)
                    .with_no_icon(true),
            )
        })
}

/// The picture of prop `index`, or `None` when it is not drawn (never seen, or the roster has no look for it).
#[allow(clippy::too_many_arguments)]
fn prop_motion(
    roster: &crate::roster::Roster,
    row: &Row,
    seen: Seen,
    index: u32,
    colours: Option<KindColours>,
    watched: Option<Watched>,
    fire: tree_fire::Look,
    tree: Option<&tree_fire::Tree>,
) -> Option<Motion> {
    let (piece, facing, colour) = match (seen, watched) {
        (Seen::Never, _) => return None,
        // Still going down: the standing model, tipping toward the way it falls.
        (Seen::Fallen(d), Some(w)) => (
            PropPiece::of_stage(w.stage),
            if w.tip {
                d.wrapping_mul(FACING_PER_FALL_STEP)
            } else {
                row.facing
            },
            colours?.standing,
        ),
        (Seen::Standing(stage), _) => (PropPiece::of_stage(stage), row.facing, colours?.standing),
        (Seen::Fallen(d), None) => (
            PropPiece::Fallen,
            d.wrapping_mul(FACING_PER_FALL_STEP),
            colours?.fallen,
        ),
    };
    // A fire: the crown darkens, then the bare black model stands; what falls of it lies blackened.
    let cfg = TreeFireCfg::shipped();
    let (mut piece, mut singe) = (piece, 0.0);
    let (mut alight, mut charred_log) = (false, false);
    if fire != tree_fire::Look::Green {
        let share = match (fire, tree) {
            (tree_fire::Look::Burning { ticks }, Some(t)) => {
                ticks as f32 * 1000.0 / (t.burn_ticks * cfg.char_at_permille) as f32
            }
            _ => 1.0,
        };
        if piece == PropPiece::Fallen {
            // Blackened; what of its leaves sways goes. A singe and not a dim: the cutout path of the leaves reads no dim.
            singe = 1.0 - cfg.charred_log_dim_permille as f32 / 1000.0;
            charred_log = true;
        } else if share >= 1.0 {
            piece = PropPiece::Burnt;
            // The barest singe: the shader chars its ground, and with "leaves left" above 0 lets embers glow.
            singe = 1.0 / 64.0;
            alight = matches!(fire, tree_fire::Look::Burning { .. });
        } else {
            // Brown early: a crown that has caught does not stay green.
            singe = share.sqrt();
        }
    }
    // A stage with no model file of its own keeps the finished look.
    let shape = roster
        .prop_shape(row.kind, piece)
        .or_else(|| roster.prop_shape(row.kind, PropPiece::Standing))?;
    let facing = Facing::new(facing);
    let (prev, now) = watched.map_or((FallPose::default(), FallPose::default()), |w| {
        (w.prev, w.now)
    });
    Some(
        Motion::from_fixed(shape, colour, row.at, row.at, facing, facing)
            .with_size(row.size)
            .with_singe(
                match singe > 0.0 && !charred_log {
                    true => [cfg.singe.0, cfg.singe.1, cfg.singe.2]
                        .map(sf_render::style::srgb_to_linear),
                    false => [0.0; 3],
                },
                singe,
                match piece {
                    PropPiece::Fallen if charred_log => 0.0,
                    PropPiece::Burnt if alight => 0.5,
                    PropPiece::Burnt => 0.0,
                    _ => 1.0 - singe * (1.0 - cfg.leaves_left_permille as f32 / 1000.0),
                },
            )
            .with_fall(prev, now)
            .with_id(UnitId::from_parts(PROP_SLOT_BASE + index, PROP_GENERATION))
            // A prop is as big as a structure at every zoom, casts no contact shadow and is no strategic symbol.
            .with_structure(true)
            .with_no_icon(true),
    )
}
