//! The numbers of the v6 props, read from `assets/design/props_v6.ron` (compiled in): the palette, the triangle budgets
//! per level, and every size, count and position a recipe uses (WP11.12o; PLAN section 5 rule 6: what tunes the look is
//! data). A recipe asks for a number by name ([`Config::d`]) or for a table of rows ([`Config::t`]); a name that is not
//! in the file is a panic that names it, a name the recipes never ask for is found by [`Config::unused`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::kit::Mat;

/// The shipped file.
pub const PROPS_RON: &str = include_str!("../../../../../assets/design/props_v6.ron");

/// The most triangles a model may have in each of its three levels.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    /// The file stem (`prop_oak`, `prop_oak_damaged`, ...), or a stem prefix ending in `*` (every stage of a kind).
    pub stem: String,
    pub tris: [usize; 3],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The material slots of every prop model: `(name, sRGB)`, in slot order.
    pub materials: Vec<(String, [u8; 3])>,
    /// Triangle budgets, the first row that matches a stem counts.
    pub budgets: Vec<Budget>,
    /// Round parts per level: `(rings, segs)` of a clump at level 0, 1, 2.
    pub clump_detail: [(u32, u32); 3],
    /// Named whole numbers (millimetres unless the name says otherwise).
    pub dims: BTreeMap<String, i32>,
    /// Named tables of rows of whole numbers.
    pub tables: BTreeMap<String, Vec<Vec<i32>>>,
    #[serde(skip)]
    used: RefCell<BTreeSet<String>>,
}

impl Config {
    /// Parse and check a file.
    ///
    /// # Errors
    /// What is wrong with it, naming the field.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Config = ron::from_str(text).map_err(|e| e.to_string())?;
        if c.materials.is_empty() || c.materials.len() > 40 {
            return Err(format!(
                "materials: {} slots, want 1 to 40",
                c.materials.len()
            ));
        }
        for (i, (n, _)) in c.materials.iter().enumerate() {
            if n.is_empty() || c.materials[..i].iter().any(|(o, _)| o == n) {
                return Err(format!("materials[{i}]: name `{n}` empty or twice"));
            }
        }
        for (i, b) in c.budgets.iter().enumerate() {
            if b.tris[0] == 0 || b.tris[1] > b.tris[0] || b.tris[2] > b.tris[1] || b.stem.is_empty()
            {
                return Err(format!(
                    "budgets[{i}] `{}`: {:?} must fall from level to level and not be 0",
                    b.stem, b.tris
                ));
            }
        }
        for (i, (rings, segs)) in c.clump_detail.iter().enumerate() {
            if *rings < 2 || *segs < 3 {
                return Err(format!(
                    "clump_detail[{i}]: {rings} rings, {segs} segs: want 2 and 3 at least"
                ));
            }
        }
        for (k, rows) in &c.tables {
            if rows.is_empty() || rows.iter().any(|r| r.len() != rows[0].len()) {
                return Err(format!("tables.{k}: empty, or rows of different lengths"));
            }
        }
        if let Some(k) = c.dims.keys().find(|k| k.is_empty()) {
            return Err(format!("dims.{k}: empty name"));
        }
        Ok(c)
    }

    /// The shipped file.
    ///
    /// # Panics
    /// When it does not parse (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(PROPS_RON).unwrap_or_else(|e| panic!("assets/design/props_v6.ron: {e}"))
    }

    /// A whole number by name.
    ///
    /// # Panics
    /// When the file has no such name.
    pub fn d(&self, key: &str) -> i32 {
        self.used.borrow_mut().insert(format!("dims.{key}"));
        *self
            .dims
            .get(key)
            .unwrap_or_else(|| panic!("props_v6.ron: dims.{key} is missing"))
    }

    /// A table by name.
    ///
    /// # Panics
    /// When the file has no such name.
    pub fn t(&self, key: &str) -> &[Vec<i32>] {
        self.used.borrow_mut().insert(format!("tables.{key}"));
        self.tables
            .get(key)
            .unwrap_or_else(|| panic!("props_v6.ron: tables.{key} is missing"))
    }

    /// The names the file has and nothing asked for since the config was made.
    pub fn unused(&self) -> Vec<String> {
        let used = self.used.borrow();
        self.dims
            .keys()
            .map(|k| format!("dims.{k}"))
            .chain(self.tables.keys().map(|k| format!("tables.{k}")))
            .filter(|k| !used.contains(k))
            .collect()
    }

    /// The slot of the material `name`.
    ///
    /// # Panics
    /// When there is none.
    pub fn mat(&self, name: &str) -> Mat {
        let i = self
            .materials
            .iter()
            .position(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("props_v6.ron: no material `{name}`"));
        Mat(i as u8)
    }

    /// Three materials by name: dark, middle, light.
    pub fn trio(&self, names: [&str; 3]) -> [Mat; 3] {
        names.map(|n| self.mat(n))
    }

    /// The triangle budget of a model by stem: the first matching row (`stem*` matches a prefix).
    pub fn budget(&self, stem: &str) -> Option<[usize; 3]> {
        self.budgets
            .iter()
            .find(|b| match b.stem.strip_suffix('*') {
                Some(p) => stem.starts_with(p),
                None => b.stem == stem,
            })
            .map(|b| b.tris)
    }
}
