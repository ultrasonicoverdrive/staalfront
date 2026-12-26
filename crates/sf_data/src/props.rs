//! Map props (WP11.14a): the kinds of thing that stand on a map without being a unit or a structure (trees,
//! hedges, fences, walls, sandbags, civilian houses, rocks, cliffs, tank traps) and the file that places them.
//! Data only: nothing in `sf_sim` reads these types yet (WP11.14b), no checksum depends on them. The rules and
//! the reasons are in `docs/rules/props.md`.
//!
//! Two files:
//!
//! * `assets/config/prop_defs.ron` ([`PropDefs`]): one record per kind of prop.
//! * a props file in a map directory ([`PropsFile`], `assets/maps/m1/props_example.ron`), named by the optional
//!   `props` field of the mission (`MissionDef::props`): where the props stand.
//!
//! ```
//! use sf_data::props::{Blocks, PropDefs};
//!
//! let defs = PropDefs::embedded();
//! assert_eq!(defs.get("pine").unwrap().blocks, Blocks::All);
//! ```

use std::collections::BTreeSet;
use std::fmt;

use serde::Deserialize;

use crate::units::ClassTables;

/// The shipped definitions, compiled in like the other tables.
pub const EMBEDDED_PROP_DEFS: &str = include_str!("../../../assets/config/prop_defs.ron");

/// The shipped example props file (a map's `props_example.ron`), compiled in for the doctest and the tests.
pub const EMBEDDED_PROPS_EXAMPLE: &str = include_str!("../../../assets/maps/m1/props_example.ron");

/// Longest name of a prop kind.
pub const MAX_NAME: usize = 32;
/// Most hit points of a destructible prop (a civilian house is the largest).
pub const MAX_HP: u32 = 20_000;
/// Longest side of a footprint, in cells.
pub const MAX_SIDE: u8 = 8;
/// Largest damage multiplier, in percent (10 times).
pub const MAX_PERCENT: u16 = 1000;
/// Hit points a crushing vehicle takes off per tick when `crush_damage` is left out: more than any prop has,
/// so the prop is destroyed on the tick the vehicle reaches it.
pub const CRUSH_AT_ONCE: u32 = MAX_HP;
/// Normal speed in thousandths: what `crush_speed_permille` defaults to (no slowdown).
pub const FULL_PERMILLE: u16 = 1000;
/// Most props in one props file (the bench of WP11.14m uses 5,000).
pub const MAX_PROPS: usize = 20_000;

/// What is wrong in a props definition or a props file. The text names the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropError(pub String);

impl fmt::Display for PropError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PropError {}

fn err<T>(message: impl Into<String>) -> Result<T, PropError> {
    Err(PropError(message.into()))
}

/// What a standing prop keeps units out of. Applies to every cell of the footprint, so a tree (one cell) blocks
/// its own cell and a forest blocks per tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Blocks {
    /// Units walk and drive through (a decoration only).
    None,
    /// Vehicles and vessels cannot enter, infantry can.
    Vehicles,
    /// Nothing enters.
    All,
}

/// How tough a prop is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Durability {
    /// Cannot be damaged and is never removed (rocks, cliffs, tank traps).
    Indestructible,
    /// Hit points before it is destroyed.
    Hp(u32),
}

/// What a destroyed prop leaves on the ground. What it leaves never blocks anything (a fallen trunk does not
/// block, like a wreck), so there is no field for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Leaves {
    /// Nothing (only for an indestructible prop, which is never destroyed).
    Nothing,
    /// A stump and, for a tree, a fallen top.
    Stump,
    /// Broken pieces (a fence, a hedge, sandbags).
    Broken,
    /// A heap of rubble (a wall, a house).
    Rubble,
}

/// One kind of prop, as written in `prop_defs.ron`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropDef {
    /// The permanent number: never changed, never reused (a removed kind leaves a number in `retired`).
    pub kind: u16,
    /// The name a props file refers to: 1 to [`MAX_NAME`] lower-case letters, digits or `_`.
    pub id: String,
    /// Hit points, or indestructible.
    pub durability: Durability,
    /// Width and height in cells (the anchor cell is the top-left one; the footprint is not turned with the
    /// facing): each `1..=`[`MAX_SIDE`].
    pub footprint: (u8, u8),
    /// What the standing prop keeps out of its cells.
    pub blocks: Blocks,
    /// The movement classes (by name in `unit_classes.ron`) that drive over it and crush it. Only for a
    /// destructible prop that blocks something.
    #[serde(default)]
    pub crushable_by: Vec<String>,
    /// The speed, in thousandths of its own, of a crushing vehicle that stands on the prop (WP11.14c):
    /// `1..=1000`, default 1000. Only with `crushable_by`.
    #[serde(default)]
    pub crush_speed_permille: Option<u16>,
    /// The hit points a crushing vehicle takes off the prop on every tick it stands on it (WP11.14c):
    /// `1..=`[`MAX_HP`], default [`CRUSH_AT_ONCE`]. Only with `crushable_by`.
    #[serde(default)]
    pub crush_damage: Option<u32>,
    /// Percent of a hit that goes through, per damage type (by name in `unit_classes.ron`): 100 is the
    /// weapon's damage as written. Kept here and not in the armor table, so the weapon digest does not move.
    /// A destructible prop lists every damage type once; an indestructible one lists none.
    #[serde(default)]
    pub damage_percent: Vec<(String, u16)>,
    /// What the destroyed prop leaves.
    pub leaves: Leaves,
}

impl PropDef {
    /// The multiplier for a damage type, in percent; `None` for a name the prop does not list.
    pub fn percent(&self, damage_type: &str) -> Option<u16> {
        self.damage_percent
            .iter()
            .find(|(n, _)| n == damage_type)
            .map(|&(_, p)| p)
    }

    /// The speed of a crushing vehicle on the prop, in thousandths ([`FULL_PERMILLE`] when left out).
    pub fn crush_speed(&self) -> u16 {
        self.crush_speed_permille.unwrap_or(FULL_PERMILLE)
    }

    /// The hit points a crushing vehicle takes off per tick ([`CRUSH_AT_ONCE`] when left out).
    pub fn crush_damage_per_tick(&self) -> u32 {
        self.crush_damage.unwrap_or(CRUSH_AT_ONCE)
    }

    /// Whether the prop can be destroyed.
    pub fn destructible(&self) -> bool {
        matches!(self.durability, Durability::Hp(_))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DefsFile {
    props: Vec<PropDef>,
    #[serde(default)]
    retired: Vec<u16>,
    #[serde(default)]
    infantry_classes: Vec<String>,
}

/// The checked table, sorted by `kind`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropDefs {
    /// Every kind, sorted by `kind`.
    pub props: Vec<PropDef>,
    /// Numbers of removed kinds, never to be reused.
    pub retired: Vec<u16>,
    /// The movement classes (by name in `unit_classes.ron`) that walk through a prop that blocks `Vehicles`
    /// (WP11.14b); every other ground class is kept out. Empty: `Vehicles` keeps every ground class out.
    pub infantry_classes: Vec<String>,
}

fn check_name(at: &str, field: &str, name: &str) -> Result<(), PropError> {
    if name.is_empty()
        || name.len() > MAX_NAME
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return err(format!(
            "{at}: {field} \"{name}\" must be 1 to {MAX_NAME} lower-case letters, digits or '_'"
        ));
    }
    Ok(())
}

impl PropDefs {
    /// Reads a `prop_defs.ron` and checks everything the file says by itself: the shape, the names, the
    /// numbers, the ranges and the combinations. What needs `unit_classes.ron` (do the class and damage type
    /// names exist, is every damage type listed) is [`PropDefs::check`]. The error names the field.
    pub fn parse(text: &str) -> Result<PropDefs, PropError> {
        let file: DefsFile = ron::from_str(text).map_err(|e| PropError(e.to_string()))?;
        let mut props = file.props;
        let mut kinds = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for r in &file.retired {
            if !kinds.insert(*r) {
                return err(format!("retired: kind {r} is listed twice"));
            }
        }
        for p in &props {
            let at = format!("prop \"{}\"", p.id);
            check_name(&at, "id", &p.id)?;
            if !kinds.insert(p.kind) {
                return err(format!(
                    "{at}: kind {} is used twice (or is retired)",
                    p.kind
                ));
            }
            if !ids.insert(p.id.as_str()) {
                return err(format!("{at}: id is used twice"));
            }
            let (w, h) = p.footprint;
            for (side, v) in [("width", w), ("height", h)] {
                if !(1..=MAX_SIDE).contains(&v) {
                    return err(format!(
                        "{at}: footprint {side} {v} is outside 1 to {MAX_SIDE}"
                    ));
                }
            }
            let mut seen = BTreeSet::new();
            for (name, percent) in &p.damage_percent {
                check_name(&at, "damage_percent name", name)?;
                if !seen.insert(name.as_str()) {
                    return err(format!("{at}: damage_percent \"{name}\" is listed twice"));
                }
                if *percent > MAX_PERCENT {
                    return err(format!(
                        "{at}: damage_percent \"{name}\" {percent} is above {MAX_PERCENT}"
                    ));
                }
            }
            let mut seen = BTreeSet::new();
            for name in &p.crushable_by {
                check_name(&at, "crushable_by name", name)?;
                if !seen.insert(name.as_str()) {
                    return err(format!("{at}: crushable_by \"{name}\" is listed twice"));
                }
            }
            if p.crushable_by.is_empty()
                && (p.crush_speed_permille.is_some() || p.crush_damage.is_some())
            {
                return err(format!(
                    "{at}: crush_speed_permille and crush_damage mean nothing without crushable_by"
                ));
            }
            if let Some(speed) = p.crush_speed_permille
                && !(1..=FULL_PERMILLE).contains(&speed)
            {
                return err(format!(
                    "{at}: crush_speed_permille {speed} is outside 1 to {FULL_PERMILLE}"
                ));
            }
            if let Some(damage) = p.crush_damage
                && !(1..=MAX_HP).contains(&damage)
            {
                return err(format!(
                    "{at}: crush_damage {damage} is outside 1 to {MAX_HP}"
                ));
            }
            match p.durability {
                Durability::Hp(hp) => {
                    if !(1..=MAX_HP).contains(&hp) {
                        return err(format!("{at}: hp {hp} is outside 1 to {MAX_HP}"));
                    }
                    if p.leaves == Leaves::Nothing {
                        return err(format!(
                            "{at}: a destructible prop must leave something (Stump, Broken or Rubble), not Nothing"
                        ));
                    }
                    if p.damage_percent.is_empty() {
                        return err(format!(
                            "{at}: a destructible prop needs damage_percent for every damage type"
                        ));
                    }
                    if !p.crushable_by.is_empty() && p.blocks == Blocks::None {
                        return err(format!(
                            "{at}: crushable_by on a prop that blocks nothing has no meaning"
                        ));
                    }
                }
                Durability::Indestructible => {
                    if p.leaves != Leaves::Nothing {
                        return err(format!(
                            "{at}: an indestructible prop leaves Nothing, not {:?}",
                            p.leaves
                        ));
                    }
                    if !p.damage_percent.is_empty() {
                        return err(format!(
                            "{at}: an indestructible prop has no damage_percent"
                        ));
                    }
                    if !p.crushable_by.is_empty() {
                        return err(format!("{at}: an indestructible prop cannot be crushed"));
                    }
                }
            }
        }
        props.sort_by_key(|p| p.kind);
        let mut retired = file.retired;
        retired.sort_unstable();
        let mut seen = BTreeSet::new();
        for name in &file.infantry_classes {
            check_name("infantry_classes", "name", name)?;
            if !seen.insert(name.as_str()) {
                return err(format!("infantry_classes: \"{name}\" is listed twice"));
            }
        }
        Ok(PropDefs {
            props,
            retired,
            infantry_classes: file.infantry_classes,
        })
    }

    /// Checks the names against `unit_classes.ron`: every `crushable_by` is a movement class, every
    /// `damage_percent` name is a damage type, and a destructible prop lists every damage type.
    pub fn check(&self, classes: &ClassTables) -> Result<(), PropError> {
        for name in &self.infantry_classes {
            if !classes.movement_classes.iter().any(|c| &c.name == name) {
                return err(format!(
                    "infantry_classes: \"{name}\" is not a movement class"
                ));
            }
        }
        for p in &self.props {
            let at = format!("prop \"{}\"", p.id);
            for name in &p.crushable_by {
                if !classes.movement_classes.iter().any(|c| &c.name == name) {
                    return err(format!(
                        "{at}: crushable_by \"{name}\" is not a movement class"
                    ));
                }
            }
            for (name, _) in &p.damage_percent {
                if classes.damage_kind(name).is_none() {
                    return err(format!(
                        "{at}: damage_percent \"{name}\" is not a damage type"
                    ));
                }
            }
            if p.destructible() {
                for d in &classes.damage_types {
                    if p.percent(&d.name).is_none() {
                        return err(format!(
                            "{at}: damage_percent lacks the damage type \"{}\"",
                            d.name
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// The shipped definitions. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> PropDefs {
        PropDefs::parse(EMBEDDED_PROP_DEFS)
            .unwrap_or_else(|e| panic!("assets/config/prop_defs.ron: {e}"))
    }

    /// The kind with this name.
    pub fn get(&self, id: &str) -> Option<&PropDef> {
        self.props.iter().find(|p| p.id == id)
    }
}

/// One prop placed on the map.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedProp {
    /// The kind, by `id`.
    pub def: String,
    /// The anchor (top-left) cell.
    pub cell: (u32, u32),
    /// Which way it looks, in steps of 256 (as units do); default 0.
    #[serde(default)]
    pub facing: u8,
}

/// A props file: the props of one map, in the order they are made (their index is their identity later).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropsFile {
    /// Every prop.
    pub props: Vec<PlacedProp>,
    /// The ploughed plots of the map (WP11.14g). For the picture only: the simulation is not told of them.
    #[serde(default)]
    pub ploughed: Vec<Ploughed>,
    /// Road cells the picture draws as the bed of a drainage channel (WP12.9-8). For the picture only.
    #[serde(default)]
    pub ditches: Vec<Patch>,
    /// Where the picture draws the hedge props as scrub (WP12.9-8). For the picture only.
    #[serde(default)]
    pub scrub: Vec<Patch>,
    /// Where the picture draws the houses as ruins (WP12.8-11). For the picture only.
    #[serde(default)]
    pub ruins: Vec<Patch>,
}

/// A rectangle of cells.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    /// The north-west cell.
    pub cell: (u32, u32),
    /// Its cells along x and along y.
    pub size: (u32, u32),
}

impl Patch {
    /// Whether the cell `(x, y)` lies in it.
    pub fn holds(&self, x: u32, y: u32) -> bool {
        let along = |v: u32, from: u32, n: u32| v >= from && v - from < n;
        along(x, self.cell.0, self.size.0) && along(y, self.cell.1, self.size.1)
    }
}

/// A plot of ploughed ground.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ploughed {
    /// The north-west cell.
    pub cell: (u32, u32),
    /// Its cells along x and along y.
    pub size: (u32, u32),
    /// The furrows run along x (else along y).
    pub along_x: bool,
}

impl PropsFile {
    /// Reads a props file and checks its shape and size. Which kinds exist, and the cells, are
    /// [`PropsFile::check`].
    pub fn from_ron(text: &str) -> Result<PropsFile, PropError> {
        let file: PropsFile = ron::from_str(text).map_err(|e| PropError(e.to_string()))?;
        if file.props.len() > MAX_PROPS {
            return err(format!(
                "props: {} props listed, a file has at most {MAX_PROPS}",
                file.props.len()
            ));
        }
        Ok(file)
    }

    /// The shipped example, compiled in. Panics if it is wrong (a test reads it).
    pub fn embedded_example() -> PropsFile {
        PropsFile::from_ron(EMBEDDED_PROPS_EXAMPLE)
            .unwrap_or_else(|e| panic!("assets/maps/m1/props_example.ron: {e}"))
    }

    /// Checks every prop against the definitions and the map size in cells: the kind exists, the whole
    /// footprint is on the map, and no two footprints share a cell.
    pub fn check(&self, defs: &PropDefs, map_cells: (u32, u32)) -> Result<(), PropError> {
        let mut taken = BTreeSet::new();
        for (i, p) in self.ploughed.iter().enumerate() {
            let on = |from: u32, n: u32, side: u32| {
                n > 0 && from.checked_add(n).is_some_and(|end| end <= side)
            };
            if !on(p.cell.0, p.size.0, map_cells.0) || !on(p.cell.1, p.size.1, map_cells.1) {
                return err(format!("ploughed[{i}]: empty or not on the map"));
            }
        }
        for (name, list) in [
            ("ditches", &self.ditches),
            ("scrub", &self.scrub),
            ("ruins", &self.ruins),
        ] {
            for (i, p) in list.iter().enumerate() {
                let on = |from: u32, n: u32, side: u32| {
                    n > 0 && from.checked_add(n).is_some_and(|end| end <= side)
                };
                if !on(p.cell.0, p.size.0, map_cells.0) || !on(p.cell.1, p.size.1, map_cells.1) {
                    return err(format!("{name}[{i}]: empty or not on the map"));
                }
            }
        }
        for (i, p) in self.props.iter().enumerate() {
            let at = format!("props[{i}]");
            let Some(def) = defs.get(&p.def) else {
                return err(format!("{at}: def \"{}\" is not a prop kind", p.def));
            };
            let (w, h) = (u32::from(def.footprint.0), u32::from(def.footprint.1));
            let (x, y) = p.cell;
            if x.checked_add(w).is_none_or(|e| e > map_cells.0)
                || y.checked_add(h).is_none_or(|e| e > map_cells.1)
            {
                return err(format!(
                    "{at}: cell ({x}, {y}) with a footprint of {w}x{h} is outside the map of {}x{} cells",
                    map_cells.0, map_cells.1
                ));
            }
            for cy in y..y + h {
                for cx in x..x + w {
                    if !taken.insert((cx, cy)) {
                        return err(format!(
                            "{at}: cell ({cx}, {cy}) is already taken by a prop"
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}
