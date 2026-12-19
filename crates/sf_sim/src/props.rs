//! Map props in the simulation (WP11.14b, `docs/rules/props.md`): trees, hedges, fences, walls, houses,
//! rocks, cliffs and tank traps that stand on cells, keep units out of them, are hurt by splash and fall
//! over when their hit points run out.
//!
//! * **Blocking.** A standing prop marks every cell of its footprint with what it keeps out
//!   ([`PropBlocks`]). The mark lives next to the structures in the occupancy grid, so the movement, the
//!   route planner and the flowfields read it through the one question they already ask
//!   (`Ground::cost`): `All` keeps every class that terrain restricts out, `Vehicles` every such class but
//!   the infantry classes of the rules. Aircraft fly over, as over a structure. A structure cannot be placed
//!   on a cell a standing prop blocks, and a unit cannot be spawned on one its class may not enter.
//! * **Damage.** Only splash hurts a prop: every detonation with a splash radius looks the props up in a
//!   per-cell index, measures from the blast to the nearest point of the footprint, and applies the same
//!   falloff as for units ([`crate::weapons`]) times the prop's own percentage for the weapon's damage type
//!   (not the armor table). All splash of the tick is summed per prop and taken off once.
//! * **Death.** In the death stage (`World::reap`), every destructible standing prop at zero falls. Its
//!   fall direction is the direction from its killer to the middle of its footprint, in [`FALL_STEPS`]
//!   steps; the killer is chosen the way kill credit chooses one (`destruction::credit_key`: most damage
//!   this tick, then where it stood), except that every shooter counts (a prop belongs to nobody). A prop
//!   whose best shooter is gone, or stands on its middle, falls in a direction from a hash of its index.
//!   Its cells are freed and the route planner refreshes them (its epoch moves). What it leaves blocks
//!   nothing.
//! * **Crushing (WP11.14c).** A kind lists the movement classes that crush it, how fast a crusher stands on
//!   it and how many hit points a crusher takes off per tick. A prop crushable by a class is passable for it
//!   (the occupancy marks the cell with the kind's crush rule, `Ground::cost` reads it) at the kind's speed;
//!   every tick a unit of such a class ends in the cell of a standing prop it crushes, the prop takes the
//!   kind's damage from it, summed with the splash. At zero the prop falls the way the unit was facing and
//!   the unit is its killer. Nothing else about the fall differs.
//! * **Checksum.** Section `p`, only in a world given props: the digest of the rules and placements, then
//!   every prop that ever took damage, in index order. A world without props hashes as before.
//! * **Report.** [`PropReport`], replaced every tick and not hashed: the props hurt and the props that fell.
//!
//! Nothing here uses a float, a hash map, the clock or I/O.

use std::fmt;

use sf_math::hash::Fnv1a64;
use sf_math::{Facing, Fx, Vec2};

use crate::destruction::{Credit, CreditKey, credit_key};
use crate::ids::{EntityId, PlayerId, Tick};
use crate::terrain::Cell;

/// The index value of a cell no prop stands on.
pub const NO_PROP: u32 = u32::MAX;
/// How many directions a prop can fall in: a full turn in sixteenths.
pub const FALL_STEPS: u8 = 16;
/// Most props in one world (as many as a props file may list).
pub const MAX_PROPS: usize = 20_000;
/// Longest side of a footprint, in cells.
pub const MAX_SIDE: u8 = 8;
/// Largest damage percentage.
pub const MAX_PERCENT: u16 = 1000;

/// Largest speed of a crusher on a prop, in thousandths: normal speed.
pub const FULL_PERMILLE: u16 = 1000;

/// The fall column of a prop that stands.
const STANDING: u8 = u8::MAX;

/// What a standing prop keeps out of its cells. The discriminant is hashed.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum PropBlocks {
    /// Nothing: a decoration.
    None = 0,
    /// Every ground class except the infantry classes of the rules.
    Vehicles = 1,
    /// Every ground class.
    All = 2,
}

/// What a fallen prop leaves. It never blocks anything. The discriminant is hashed.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum PropLeaves {
    /// Nothing (an indestructible prop, which never falls).
    Nothing = 0,
    /// A stump.
    Stump = 1,
    /// Broken pieces.
    Broken = 2,
    /// A heap of rubble.
    Rubble = 3,
}

/// One kind of prop, as the simulation sees it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PropKind {
    /// The permanent kind number.
    pub kind: u16,
    /// Hit points; zero for an indestructible prop.
    pub hp: u32,
    /// Width and height in cells, each `1..=`[`MAX_SIDE`], anchored at the top-left cell.
    pub footprint: (u8, u8),
    /// What it keeps out while it stands.
    pub blocks: PropBlocks,
    /// `(damage type, percent)`: the percent of a splash of that damage type that goes through. A damage
    /// type left out takes nothing. Each type once, each percent at most [`MAX_PERCENT`].
    pub damage_percent: Vec<(u16, u16)>,
    /// What it leaves when it falls.
    pub leaves: PropLeaves,
    /// The movement classes that drive over it and crush it (WP11.14c); each once. Only for a destructible
    /// prop that blocks something.
    pub crushable_by: Vec<u16>,
    /// The speed of a crusher on it in thousandths of its own, `1..=`[`FULL_PERMILLE`] (only with
    /// `crushable_by`; otherwise [`FULL_PERMILLE`]).
    pub crush_speed_permille: u16,
    /// What a crusher takes off its hit points per tick, at least 1 (only with `crushable_by`; otherwise 0).
    pub crush_damage: u32,
}

impl PropKind {
    fn percent(&self, damage_type: u16) -> u16 {
        self.damage_percent
            .iter()
            .find(|&&(d, _)| d == damage_type)
            .map_or(0, |&(_, p)| p)
    }
}

/// One prop on the map.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct PropPlacement {
    /// Its kind number.
    pub kind: u16,
    /// The top-left cell of its footprint.
    pub cell: Cell,
    /// Which way it looks (presentation; in the digest with the placement).
    pub facing: Facing,
}

/// Why prop rules were refused.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum PropsError {
    /// Two kinds with this number.
    DuplicateKind(u16),
    /// A footprint side outside `1..=MAX_SIDE`.
    Footprint(u16),
    /// A percentage above [`MAX_PERCENT`] or a damage type listed twice.
    Percent(u16),
    /// An indestructible kind (zero hit points) that leaves something or lists percentages, or a
    /// destructible one that leaves nothing.
    Durability(u16),
    /// A crush rule that cannot work: a class listed twice, a speed outside `1..=1000`, no damage, or crush
    /// fields on an indestructible kind, on one that blocks nothing, or without any class (WP11.14c).
    Crush(u16),
    /// More than [`MAX_PROPS`] props.
    TooMany,
    /// The prop at this index names a kind the rules lack.
    UnknownKind(u32),
    /// The footprint of the prop at this index leaves the map.
    OffMap(u32),
    /// The prop at this index shares a cell with an earlier one.
    Overlap(u32),
    /// The rules were given twice, or after the world started.
    AfterStart,
}

impl fmt::Display for PropsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PropsError::DuplicateKind(k) => write!(f, "prop kind {k} is listed twice"),
            PropsError::Footprint(k) => {
                write!(f, "prop kind {k} has a footprint side outside 1 to 8")
            }
            PropsError::Percent(k) => write!(
                f,
                "prop kind {k} has a damage percentage above 1000 or a damage type twice"
            ),
            PropsError::Durability(k) => write!(
                f,
                "prop kind {k}: an indestructible prop leaves nothing and takes no damage, a destructible one leaves something"
            ),
            PropsError::Crush(k) => write!(
                f,
                "prop kind {k}: crushing needs a destructible prop that blocks, each class once, a speed of 1 to 1000 and damage"
            ),
            PropsError::TooMany => write!(f, "more than {MAX_PROPS} props"),
            PropsError::UnknownKind(i) => write!(f, "props[{i}] names a kind the rules lack"),
            PropsError::OffMap(i) => write!(f, "props[{i}] leaves the map"),
            PropsError::Overlap(i) => write!(f, "props[{i}] shares a cell with an earlier prop"),
            PropsError::AfterStart => {
                write!(f, "the props must be given once, before the world starts")
            }
        }
    }
}

impl std::error::Error for PropsError {}

/// The props of a world: the kinds, the infantry classes and where every prop stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PropRules {
    kinds: Vec<PropKind>,
    infantry: Vec<u16>,
    placed: Vec<PropPlacement>,
}

impl PropRules {
    /// Checks the kinds and the count. Whether every prop fits on the map is checked by
    /// [`crate::World::with_props`], which knows the map.
    pub fn new(
        mut kinds: Vec<PropKind>,
        mut infantry: Vec<u16>,
        placed: Vec<PropPlacement>,
    ) -> Result<PropRules, PropsError> {
        kinds.sort_by_key(|k| k.kind);
        for pair in kinds.windows(2) {
            if pair[0].kind == pair[1].kind {
                return Err(PropsError::DuplicateKind(pair[0].kind));
            }
        }
        for k in &mut kinds {
            let (w, h) = k.footprint;
            if !(1..=MAX_SIDE).contains(&w) || !(1..=MAX_SIDE).contains(&h) {
                return Err(PropsError::Footprint(k.kind));
            }
            k.damage_percent.sort_unstable();
            if k.damage_percent.iter().any(|&(_, p)| p > MAX_PERCENT)
                || k.damage_percent.windows(2).any(|p| p[0].0 == p[1].0)
            {
                return Err(PropsError::Percent(k.kind));
            }
            k.crushable_by.sort_unstable();
            let crushable = !k.crushable_by.is_empty();
            if k.crushable_by.windows(2).any(|p| p[0] == p[1])
                || !(1..=FULL_PERMILLE).contains(&k.crush_speed_permille)
                || (crushable && (k.crush_damage == 0 || k.hp == 0 || k.blocks == PropBlocks::None))
                || (!crushable && (k.crush_damage != 0 || k.crush_speed_permille != FULL_PERMILLE))
            {
                return Err(PropsError::Crush(k.kind));
            }
            let indestructible = k.hp == 0;
            if indestructible != (k.leaves == PropLeaves::Nothing)
                || (indestructible && !k.damage_percent.is_empty())
            {
                return Err(PropsError::Durability(k.kind));
            }
        }
        if placed.len() > MAX_PROPS {
            return Err(PropsError::TooMany);
        }
        for (i, p) in placed.iter().enumerate() {
            if kinds.binary_search_by_key(&p.kind, |k| k.kind).is_err() {
                return Err(PropsError::UnknownKind(i as u32));
            }
        }
        infantry.sort_unstable();
        infantry.dedup();
        Ok(PropRules {
            kinds,
            infantry,
            placed,
        })
    }

    /// The kinds, sorted by number.
    pub fn kinds(&self) -> &[PropKind] {
        &self.kinds
    }

    /// The props, in file order.
    pub fn placed(&self) -> &[PropPlacement] {
        &self.placed
    }

    /// Whether any kind can be crushed.
    pub fn crushes(&self) -> bool {
        self.kinds.iter().any(|k| !k.crushable_by.is_empty())
    }

    /// The infantry classes, ascending.
    pub fn infantry(&self) -> &[u16] {
        &self.infantry
    }

    /// A digest of everything in the rules, in a fixed order (at the head of section `p`).
    pub fn digest(&self) -> u64 {
        let mut h = Fnv1a64::new();
        h.write_bytes(b"sf_sim/props/v1");
        h.write_u64(self.kinds.len() as u64);
        for k in &self.kinds {
            h.write_u32(u32::from(k.kind));
            h.write_u32(k.hp);
            h.write_u8(k.footprint.0);
            h.write_u8(k.footprint.1);
            h.write_u8(k.blocks as u8);
            h.write_u8(k.leaves as u8);
            h.write_u64(k.damage_percent.len() as u64);
            for &(d, p) in &k.damage_percent {
                h.write_u32(u32::from(d));
                h.write_u32(u32::from(p));
            }
        }
        h.write_u64(self.infantry.len() as u64);
        for &c in &self.infantry {
            h.write_u32(u32::from(c));
        }
        h.write_u64(self.placed.len() as u64);
        for p in &self.placed {
            h.write_u32(u32::from(p.kind));
            h.write_u32(p.cell.x);
            h.write_u32(p.cell.y);
            h.write_u8(p.facing.raw());
        }
        // Crushing (WP11.14c), after everything above and only when some kind can be crushed: rules
        // without it hash as before.
        if self.crushes() {
            h.write_bytes(b"sf_sim/props/crush/v1");
            for k in self.kinds.iter().filter(|k| !k.crushable_by.is_empty()) {
                h.write_u32(u32::from(k.kind));
                h.write_u64(k.crushable_by.len() as u64);
                for &c in &k.crushable_by {
                    h.write_u32(u32::from(c));
                }
                h.write_u32(u32::from(k.crush_speed_permille));
                h.write_u32(k.crush_damage);
            }
        }
        h.finish()
    }
}

/// What a prop looks like now, for the presentation and the tests.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct PropView {
    /// Its index (its place in the props file).
    pub index: u32,
    /// Its kind number.
    pub kind: u16,
    /// The top-left cell of its footprint.
    pub cell: Cell,
    /// Its footprint.
    pub footprint: (u8, u8),
    /// Which way it looks.
    pub facing: Facing,
    /// Hit points left (zero for an indestructible one and a fallen one).
    pub hp: u32,
    /// `None` while it stands; once it fell, the direction (`0..FALL_STEPS`, step 0 along `+x`, counting
    /// the way [`Facing`] does).
    pub fell: Option<u8>,
    /// The tick it fell in.
    pub fell_at: Option<Tick>,
    /// What it leaves.
    pub leaves: PropLeaves,
}

/// A prop that fell in the last tick.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct PropFall {
    /// Its index.
    pub index: u32,
    /// The direction it fell in, `0..FALL_STEPS`.
    pub direction: u8,
    /// Who brought it down: the shooter ranked first, if it still stands.
    pub killer: Option<EntityId>,
    /// What it leaves.
    pub leaves: PropLeaves,
}

/// What happened to the props in the last tick, for the renderer. Replaced every tick; not hashed (it
/// follows from the hashed state).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PropReport {
    /// The tick it is about.
    pub tick: Tick,
    /// `(index, damage)` of every prop the splash of the tick hurt, ascending by index.
    pub hurt: Vec<(u32, u32)>,
    /// The props that fell, ascending by index.
    pub fell: Vec<PropFall>,
}

/// One piece of splash on one prop, kept until the death stage of the tick.
#[derive(Copy, Clone, PartialEq, Eq, Debug, PartialOrd, Ord)]
struct PropHurt {
    prop: u32,
    shooter: EntityId,
    damage: u32,
    player: PlayerId,
}

/// A detonation with a splash, as the weapon stage hands it over.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) struct SplashPoint {
    pub at: Vec2,
    pub damage: u32,
    pub damage_type: u16,
    pub radius: Fx,
    pub inner: Fx,
    pub shooter: EntityId,
    pub player: PlayerId,
}

/// A unit that may crush what it stands on, as the world hands it over (WP11.14c).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Crusher {
    pub shooter: EntityId,
    pub player: PlayerId,
    /// The unit's movement class.
    pub class: u16,
    /// The cell its position is in.
    pub cell: Cell,
    /// Which way it faces: the way a prop it brings down falls.
    pub facing: Facing,
}

/// The props of a world: the rules and the state of every prop.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Props {
    rules: PropRules,
    digest: u64,
    width: u32,
    height: u32,
    /// Per prop: the position of its kind in `rules.kinds`.
    def: Vec<u16>,
    /// Per prop: hit points left.
    hp: Vec<u32>,
    /// Per prop: [`STANDING`] or the fall direction.
    fell: Vec<u8>,
    /// Per prop: the tick it fell (zero while it stands).
    fell_at: Vec<Tick>,
    /// Per map cell (row-major): the prop standing on it, or [`NO_PROP`]. A fallen prop keeps its cells
    /// here (the splash skips it); what blocks is the occupancy's mark.
    cell_prop: Vec<u32>,
    /// The props that ever took damage, ascending: the ones section `p` lists.
    touched: Vec<u32>,
    /// The splash of this tick, sorted, until the death stage.
    hurt: Vec<PropHurt>,
    /// The crushers of this tick, `(prop, crusher, fall direction)`, sorted, until the death stage.
    crushed: Vec<(u32, EntityId, u8)>,
    report: PropReport,
}

impl Props {
    /// Places the props on a `width` x `height` map: every footprint on the map, no two sharing a cell.
    pub(crate) fn new(rules: PropRules, width: u32, height: u32) -> Result<Props, PropsError> {
        let n = rules.placed.len();
        let mut cell_prop = vec![NO_PROP; width as usize * height as usize];
        let mut def = Vec::with_capacity(n);
        let mut hp = Vec::with_capacity(n);
        for (i, p) in rules.placed.iter().enumerate() {
            let at = rules
                .kinds
                .binary_search_by_key(&p.kind, |k| k.kind)
                .map_err(|_| PropsError::UnknownKind(i as u32))?;
            let k = &rules.kinds[at];
            let (w, h) = (u32::from(k.footprint.0), u32::from(k.footprint.1));
            if p.cell.x.checked_add(w).is_none_or(|e| e > width)
                || p.cell.y.checked_add(h).is_none_or(|e| e > height)
            {
                return Err(PropsError::OffMap(i as u32));
            }
            for y in p.cell.y..p.cell.y + h {
                for x in p.cell.x..p.cell.x + w {
                    let c = &mut cell_prop[(y * width + x) as usize];
                    if *c != NO_PROP {
                        return Err(PropsError::Overlap(i as u32));
                    }
                    *c = i as u32;
                }
            }
            def.push(at as u16);
            hp.push(k.hp);
        }
        Ok(Props {
            digest: rules.digest(),
            rules,
            width,
            height,
            def,
            hp,
            fell: vec![STANDING; n],
            fell_at: vec![Tick::ZERO; n],
            cell_prop,
            touched: Vec::new(),
            hurt: Vec::new(),
            crushed: Vec::new(),
            report: PropReport::default(),
        })
    }

    /// The digest of the rules and placements (the rules digest of a save has it).
    pub(crate) fn digest(&self) -> u64 {
        self.digest
    }

    /// Gives `occupancy` the prop layer of these props: what every standing prop keeps out of its cells and
    /// its crush rule; a prop that fell marks nothing. The one place that marks the grid, for a world given
    /// props and for one restored from a save (the grid is rebuilt from the state, WP11.14d).
    pub(crate) fn mark_occupancy(&self, occupancy: &mut crate::terrain::Occupancy) {
        occupancy.with_prop_layer(self.rules.infantry(), self.crush_rules());
        for i in 0..self.len() {
            let blocks = self.blocks_of(i);
            let crush = self.crush_rule_of(i);
            for cell in self.cells_of(i) {
                if let Some(index) = occupancy.index(cell) {
                    occupancy.set_prop_block(index, blocks);
                    occupancy.set_prop_crush(index, crush);
                }
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.def.len()
    }

    fn kind_of(&self, i: usize) -> &PropKind {
        &self.rules.kinds[usize::from(self.def[i])]
    }

    /// What the prop at `i` keeps out while it stands; nothing once it fell.
    pub(crate) fn blocks_of(&self, i: usize) -> PropBlocks {
        if self.fell[i] == STANDING {
            self.kind_of(i).blocks
        } else {
            PropBlocks::None
        }
    }

    /// The cells of prop `i`, row by row.
    pub(crate) fn cells_of(&self, i: usize) -> Vec<Cell> {
        let p = self.rules.placed[i];
        let (w, h) = self.kind_of(i).footprint;
        let (w, h) = (u32::from(w), u32::from(h));
        (p.cell.y..p.cell.y + h)
            .flat_map(|y| (p.cell.x..p.cell.x + w).map(move |x| Cell::new(x, y)))
            .collect()
    }

    pub(crate) fn view(&self, i: usize) -> PropView {
        let p = self.rules.placed[i];
        let k = self.kind_of(i);
        let fell = (self.fell[i] != STANDING).then_some(self.fell[i]);
        PropView {
            index: i as u32,
            kind: k.kind,
            cell: p.cell,
            footprint: k.footprint,
            facing: p.facing,
            hp: self.hp[i],
            fell,
            fell_at: fell.map(|_| self.fell_at[i]),
            leaves: k.leaves,
        }
    }

    pub(crate) fn report(&self) -> &PropReport {
        &self.report
    }

    /// The middle of prop `i`'s footprint.
    pub(crate) fn middle(&self, i: usize) -> Vec2 {
        let p = self.rules.placed[i];
        let (w, h) = self.kind_of(i).footprint;
        Vec2::new(
            Fx::from_i64(i64::from(p.cell.x)) + Fx::from_ratio(i64::from(w), 2),
            Fx::from_i64(i64::from(p.cell.y)) + Fx::from_ratio(i64::from(h), 2),
        )
    }

    /// What a force-fire order at prop `i` aims at (WP11.14k): the middle of the footprint and half its longer
    /// side, the reach added to the weapon's. `None` for a prop that is not standing or cannot be hurt
    /// (an indestructible one is no target), and for an index past the end.
    pub(crate) fn aim_of(&self, i: usize) -> Option<(Vec2, Fx)> {
        if i >= self.len() || self.fell[i] != STANDING || self.hp[i] == 0 || self.kind_of(i).hp == 0
        {
            return None;
        }
        let (w, h) = self.kind_of(i).footprint;
        Some((self.middle(i), Fx::from_ratio(i64::from(w.max(h)), 2)))
    }

    /// The distance from `at` to the nearest point of prop `i`'s footprint (zero inside it).
    fn edge_distance(&self, i: usize, at: Vec2) -> Fx {
        let p = self.rules.placed[i];
        let (w, h) = self.kind_of(i).footprint;
        let x0 = Fx::from_i64(i64::from(p.cell.x));
        let y0 = Fx::from_i64(i64::from(p.cell.y));
        let x1 = x0 + Fx::from_i64(i64::from(w));
        let y1 = y0 + Fx::from_i64(i64::from(h));
        let dx = (x0 - at.x).max(at.x - x1).max(Fx::ZERO);
        let dy = (y0 - at.y).max(at.y - y1).max(Fx::ZERO);
        Vec2::new(dx, dy).length()
    }

    /// The splash of the tick (`docs/rules/props.md`): for every detonation, every standing destructible
    /// prop whose footprint is nearer than the radius takes the weapon's damage times the falloff times its
    /// percentage for the damage type. Summed per prop and taken off once, saturating at zero. Starts the
    /// report of `tick`.
    #[cfg(test)]
    pub(crate) fn splash(&mut self, tick: Tick, splashes: &[SplashPoint]) {
        self.settle(tick, splashes, &[]);
    }

    /// The crush rule of kind position `def` for the occupancy: `(classes, speed)`; `None` for a kind
    /// nothing crushes.
    pub(crate) fn crush_rules(&self) -> Vec<(Vec<u16>, u16)> {
        self.rules
            .kinds
            .iter()
            .map(|k| (k.crushable_by.clone(), k.crush_speed_permille))
            .collect()
    }

    /// The crush rule number of prop `i` for the occupancy (1 + the position of its kind), zero for a prop
    /// nothing crushes and for one that fell.
    pub(crate) fn crush_rule_of(&self, i: usize) -> u16 {
        if self.kind_of(i).crushable_by.is_empty() || self.fell[i] != STANDING {
            0
        } else {
            self.def[i] + 1
        }
    }

    /// Whether the world has to look for crushers at all.
    pub(crate) fn crushes(&self) -> bool {
        self.rules.crushes()
    }

    /// The damage of the tick (WP11.14c): the splash as [`Props::splash`] says, and every crusher that
    /// stands on a standing prop its class crushes takes the kind's `crush_damage` off it. All of it is
    /// summed per prop and taken off once. Starts the report of `tick`.
    pub(crate) fn settle(&mut self, tick: Tick, splashes: &[SplashPoint], crushers: &[Crusher]) {
        self.report = PropReport {
            tick,
            ..PropReport::default()
        };
        self.hurt.clear();
        self.crushed.clear();
        for c in crushers {
            let Some(&p) = self
                .cell_prop
                .get(c.cell.y as usize * self.width as usize + c.cell.x as usize)
                .filter(|&&p| p != NO_PROP)
            else {
                continue;
            };
            let i = p as usize;
            let kind = self.kind_of(i);
            if self.fell[i] != STANDING
                || self.hp[i] == 0
                || kind.crushable_by.binary_search(&c.class).is_err()
            {
                continue;
            }
            self.hurt.push(PropHurt {
                prop: p,
                shooter: c.shooter,
                damage: kind.crush_damage,
                player: c.player,
            });
            self.crushed.push((p, c.shooter, fall_step(c.facing)));
        }
        self.crushed.sort_unstable();
        let mut near: Vec<u32> = Vec::new();
        for s in splashes {
            if s.radius <= Fx::ZERO {
                continue;
            }
            // Every cell that a footprint nearer than the radius has one of: the square round the blast.
            let lo = s.at - Vec2::splat(s.radius);
            let hi = s.at + Vec2::splat(s.radius);
            let clamp = |v: Fx, side: u32| v.floor_int().clamp(0, i64::from(side) - 1) as u32;
            let (x0, x1) = (clamp(lo.x, self.width), clamp(hi.x, self.width));
            let (y0, y1) = (clamp(lo.y, self.height), clamp(hi.y, self.height));
            near.clear();
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let p = self.cell_prop[(y * self.width + x) as usize];
                    if p != NO_PROP {
                        near.push(p);
                    }
                }
            }
            near.sort_unstable();
            near.dedup();
            let width = (s.radius - s.inner).raw().unsigned_abs();
            for &p in &near {
                let i = p as usize;
                let kind = self.kind_of(i);
                if kind.hp == 0 || self.fell[i] != STANDING || self.hp[i] == 0 {
                    continue;
                }
                let edge = self.edge_distance(i, s.at);
                if edge >= s.radius {
                    continue;
                }
                let (num, den) = if edge <= s.inner {
                    (1, 1)
                } else {
                    ((s.radius - edge).raw().unsigned_abs(), width)
                };
                let damage =
                    crate::armor::scaled_damage(s.damage, kind.percent(s.damage_type), num, den);
                if damage > 0 {
                    self.hurt.push(PropHurt {
                        prop: p,
                        shooter: s.shooter,
                        damage,
                        player: s.player,
                    });
                }
            }
        }
        self.hurt.sort_unstable();
        let mut rest = self.hurt.as_slice();
        while let Some(first) = rest.first() {
            let p = first.prop;
            let n = rest.iter().take_while(|h| h.prop == p).count();
            let sum: u64 = rest[..n].iter().map(|h| u64::from(h.damage)).sum();
            let sum = u32::try_from(sum).unwrap_or(u32::MAX);
            let i = p as usize;
            self.hp[i] = self.hp[i].saturating_sub(sum);
            self.report.hurt.push((p, sum));
            if let Err(at) = self.touched.binary_search(&p) {
                self.touched.insert(at, p);
            }
            rest = &rest[n..];
        }
    }

    /// The death stage for the props: every destructible standing prop at zero falls. `place` gives where
    /// a shooter stands now, `None` for one that is gone. Returns the falls (also in the report); the
    /// caller frees their cells.
    pub(crate) fn reap(
        &mut self,
        tick: Tick,
        place: impl Fn(EntityId) -> Option<Vec2>,
    ) -> Vec<PropFall> {
        let mut falls = Vec::new();
        let hurt = std::mem::take(&mut self.hurt);
        let crushed = std::mem::take(&mut self.crushed);
        let mut rest = hurt.as_slice();
        // `hurt` is sorted by prop, then shooter: only a prop hurt this tick can be at zero and standing,
        // so the dead are found from it, in index order.
        while let Some(first) = rest.first() {
            let p = first.prop;
            let n = rest.iter().take_while(|h| h.prop == p).count();
            let i = p as usize;
            if self.hp[i] == 0 && self.fell[i] == STANDING {
                let killer = rank(&rest[..n], &place).into_iter().next();
                // A crusher brings the prop down in the way it faces; a shooter, away from where it stands.
                let crushed_by = killer.and_then(|(c, _)| {
                    crushed
                        .binary_search_by_key(&(p, c.shooter), |&(q, s, _)| (q, s))
                        .ok()
                        .map(|at| crushed[at].2)
                });
                let direction = crushed_by.unwrap_or_else(|| {
                    killer
                        .and_then(|(_, at)| (self.middle(i) - at?).facing())
                        .map_or_else(|| fallback_direction(p), fall_step)
                });
                self.fell[i] = direction;
                self.fell_at[i] = tick;
                falls.push(PropFall {
                    index: p,
                    direction,
                    killer: killer
                        .filter(|(_, at)| at.is_some())
                        .map(|(c, _)| c.shooter),
                    leaves: self.kind_of(i).leaves,
                });
            }
            rest = &rest[n..];
        }
        self.report.fell.clone_from(&falls);
        falls
    }

    /// Section `p` of the checksum: the digest, the number of props, then every prop that ever took
    /// damage in index order with its hit points, fall direction and the tick it fell.
    pub(crate) fn write_hash(&self, h: &mut Fnv1a64) {
        h.write_u64(self.digest);
        h.write_u64(self.def.len() as u64);
        h.write_u64(self.touched.len() as u64);
        for &p in &self.touched {
            let i = p as usize;
            h.write_u32(p);
            h.write_u32(self.hp[i]);
            h.write_u8(self.fell[i]);
            h.write_u64(self.fell_at[i].0);
        }
    }
}

/// The shooters of one prop's splash this tick (entries of one prop, sorted by shooter), summed per
/// shooter and ranked by the kill-credit key: the first is the killer.
fn rank(
    hurt: &[PropHurt],
    place: &impl Fn(EntityId) -> Option<Vec2>,
) -> Vec<(Credit, Option<Vec2>)> {
    let mut credits: Vec<Credit> = Vec::new();
    for h in hurt {
        match credits.last_mut() {
            Some(c) if c.shooter == h.shooter => c.damage = c.damage.saturating_add(h.damage),
            _ => credits.push(Credit {
                shooter: h.shooter,
                owner: h.player,
                damage: h.damage,
            }),
        }
    }
    let mut ranked: Vec<(CreditKey, Credit, Option<Vec2>)> = credits
        .into_iter()
        .map(|c| {
            let at = place(c.shooter);
            (credit_key(&c, at), c, at)
        })
        .collect();
    ranked.sort_by_key(|r| r.0);
    ranked.into_iter().map(|(_, c, at)| (c, at)).collect()
}

/// A facing (256 steps) to the nearest of the [`FALL_STEPS`] directions; half way rounds up.
pub fn fall_step(f: Facing) -> u8 {
    let per = (Facing::COUNT / u32::from(FALL_STEPS)) as u16;
    (((u16::from(f.raw()) + per / 2) / per) % u16::from(FALL_STEPS)) as u8
}

/// The direction of a prop with no killer to fall away from: a hash of its index.
pub fn fallback_direction(index: u32) -> u8 {
    (crate::world::mix64(u64::from(index) ^ 0x5052_4F50_4641_4C4C) % u64::from(FALL_STEPS)) as u8
}

mod save;

#[cfg(test)]
mod tests;
