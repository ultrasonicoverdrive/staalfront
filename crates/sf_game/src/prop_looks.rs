//! How map props are drawn (WP11.14i, `docs/rules/props_view.md`): the model or box of every prop kind, standing
//! and fallen, and the palette colours of the boxes. The numbers live in `assets/config/prop_looks.ron`,
//! compiled in like `wrecks.ron` and checked when it is parsed and against `prop_defs.ron`. Presentation only:
//! nothing here reaches the simulation.

use std::sync::OnceLock;

use serde::Deserialize;
use sf_data::props::PropDefs;
use sf_render::decal::mix_bits;

/// The text of `assets/config/prop_looks.ron`, compiled in.
pub const EMBEDDED_PROP_LOOKS: &str = include_str!("../../../assets/config/prop_looks.ron");

/// The most palette entries the file may add after the wreck and ghost colours.
pub const MAX_PALETTE: usize = 16;

/// The tallest box, in tenths of a metre.
pub const MAX_HEIGHT_TENTHS: i64 = 200;

/// Which picture of a prop kind: as it stands intact, as it stands damaged or heavily damaged (the damage stages
/// of `damage.ron`), or what it left.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PropPiece {
    /// Standing, above the damaged threshold.
    Standing,
    /// Standing, at or below the damaged threshold.
    Damaged,
    /// Standing, at or below the heavily damaged threshold.
    Heavy,
    /// Fallen.
    Fallen,
    /// Burnt bare and black (a tree, WP11.12u).
    Burnt,
}

impl PropPiece {
    /// The piece of a standing prop in damage stage `stage`.
    pub fn of_stage(stage: sf_data::damage::Stage) -> PropPiece {
        match stage {
            sf_data::damage::Stage::Intact => PropPiece::Standing,
            sf_data::damage::Stage::Damaged => PropPiece::Damaged,
            sf_data::damage::Stage::Heavy => PropPiece::Heavy,
        }
    }
}

/// One picture of a prop.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Look {
    /// The glTF file under `assets/`, fitted to the footprint (or, with `natural_size`, as it is); `None`: the box.
    pub model: Option<String>,
    /// How high the box is, tenths of a metre (the box stands in for a model that is missing or not given).
    pub height_tenths: i64,
    /// The palette colour of the box (and of the team parts of a model), a name of `palette`.
    pub colour: String,
    /// The model is made in true metres (art set v6, WP11.12o) and is drawn at that size: not scaled to the
    /// footprint, which would make a sapling as wide as an oak and shrink a fallen tree to one cell. Left out =
    /// false: the v5 models are fitted to the footprint.
    #[serde(default)]
    pub natural_size: bool,
}

/// How the props of a kind differ from each other (WP11.14g): each stands beside the middle of its cell and is a
/// little smaller or larger than its model, both fixed by its cell. The cell itself stays what the simulation says.
#[derive(Copy, Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Loose {
    /// The most it stands off the middle along x and along y, per mille of a cell.
    pub offset: u32,
    /// The smallest and the largest size, per mille of the model.
    pub size: (u32, u32),
}

impl Loose {
    /// The most `offset` may be: with it the trunk of a tree is still inside its cell. The roots of a broadleaf may reach
    /// 1.6 m into the next one (`the_rocks_and_the_trunk_stay_inside_the_cell`).
    pub const MAX_OFFSET: u32 = 400;

    /// Where the prop whose cell is `(x, y)` stands, in per mille of a cell off the middle, and its size in per mille.
    pub fn of(&self, x: u32, y: u32) -> ((i32, i32), u32) {
        // Three numbers from one cell: a different salt for each.
        let roll = |salt: u32, below: u32| mix_bits(mix_bits(x ^ (salt << 16)) ^ y) % below;
        let off = |salt| roll(salt, 2 * self.offset + 1) as i32 - self.offset as i32;
        let (small, large) = self.size;
        ((off(1), off(2)), small + roll(3, large - small + 1))
    }
}

/// The looks of one kind.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PropLook {
    /// The kind's id in `prop_defs.ron`.
    pub id: String,
    /// As it stands.
    pub standing: Look,
    /// What it leaves; `Some` exactly when the kind can be destroyed.
    pub fallen: Option<Look>,
    /// A tree after a fire: bare and black (WP11.12u). Left out for what does not burn.
    #[serde(default)]
    pub burnt: Option<Look>,
    /// How each prop of the kind stands off its cell's middle and how large it is; left out for what joins its
    /// neighbours or was placed exactly (a hedge, a wall, a house): it stands in the middle at the model's size.
    #[serde(default)]
    pub loose: Option<Loose>,
}

/// The whole of `prop_looks.ron`, checked.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PropLooks {
    /// The colours of the boxes: `(name, sRGB)`; the first is palette entry [`crate::looks::PROP_COLOUR_BASE`].
    pub palette: Vec<(String, (u8, u8, u8))>,
    /// One entry per kind of `prop_defs.ron`.
    pub looks: Vec<PropLook>,
    /// How a prop in a `scrub` patch of its map is drawn (WP12.9-8).
    pub scrub: Scrub,
    /// How a house in a `ruins` patch of its map is drawn (WP12.8-11).
    pub ruins: Ruins,
    /// The kinds whose neighbouring props are closed with a piece between them (WP12.8-11).
    pub joined: Joined,
    /// The growth along the banks of a `ditches` patch (WP12.9-8).
    pub reeds: Reeds,
}

/// Growth along both long banks of a ditch: clusters of small clumps with long bare stretches between them, the standing
/// model of a kind drawn small; here and there a cluster has a bush.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Reeds {
    pub of: String,
    /// The smallest and the largest size of a tuft, and of a bush, per mille of the model.
    pub size: (u32, u32),
    pub bush: (u32, u32),
    /// From one place a cluster may be to the next along a bank, per mille of a cell, and the share of them left bare,
    /// per mille.
    pub step: u32,
    pub gaps: u32,
    /// The fewest and the most tufts of a cluster.
    pub tufts: (u32, u32),
    /// The share of the clusters that have a bush, per mille.
    pub bushy: u32,
    /// How far a tuft stands from the middle of its cluster along the bank and across it, per mille of a cell.
    pub long: u32,
    pub wander: u32,
}

/// One clump: where it stands, per mille of a cell from the north-west corner of the map, its size and facing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Clump {
    pub at: (i64, i64),
    pub size: u32,
    pub facing: u8,
}

impl Reeds {
    /// The clumps of one ditch, along its two longer sides.
    pub fn clumps_of(&self, patch: &sf_data::props::Patch) -> Vec<Clump> {
        let along_x = patch.size.0 >= patch.size.1;
        let (from, long, side, wide) = if along_x {
            (patch.cell.0, patch.size.0, patch.cell.1, patch.size.1)
        } else {
            (patch.cell.1, patch.size.1, patch.cell.0, patch.size.0)
        };
        let mut out = Vec::new();
        for (bank, edge) in [side, side + wide].into_iter().enumerate() {
            for k in 0..long * 1000 / self.step {
                let roll = |salt: u32, below: u32| {
                    mix_bits(mix_bits(k ^ (salt << 16)) ^ (edge * 2 + bank as u32)) % below
                };
                if roll(1, 1000) < self.gaps {
                    continue;
                }
                let middle = i64::from(from * 1000 + k * self.step + roll(2, self.step));
                // Drawn in from the edge, towards the bed.
                let inward = if bank == 0 { 200 } else { -200 };
                let line = i64::from(edge * 1000) + inward;
                let (few, many) = self.tufts;
                let tufts = few + roll(3, many - few + 1);
                let bushes = u32::from(roll(4, 1000) < self.bushy);
                for i in 0..tufts + bushes {
                    let near = |salt: u32, below: u32| roll(salt + 8 * (i + 1), below);
                    let off =
                        |salt, most: u32| i64::from(near(salt, 2 * most + 1)) - i64::from(most);
                    let (small, large) = if i < tufts { self.size } else { self.bush };
                    let along = middle + off(1, self.long);
                    let across = line + off(2, self.wander);
                    out.push(Clump {
                        at: if along_x {
                            (along, across)
                        } else {
                            (across, along)
                        },
                        size: small + near(3, large - small + 1),
                        facing: near(4, 256) as u8,
                    });
                }
            }
        }
        out
    }
}

/// Ruins: a standing prop of a kind `of` inside a `ruins` patch is drawn broken, with its fallen model (at `rubble` per
/// mille of its size) on top and darkened to `soot` per mille.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Ruins {
    pub of: Vec<String>,
    pub rubble: u32,
    pub soot: u32,
}

/// Joined walls: the kinds `of`, and the size of the piece between two, per mille.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Joined {
    pub of: Vec<String>,
    pub size: u32,
}

/// Scrub: a standing prop of kind `of` inside a `scrub` patch of the map's props file is drawn as bushes instead.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Scrub {
    /// The kind that is scrub there.
    pub of: String,
    /// The most a bush stands off the middle of its cell along x and along y, per mille of a cell.
    pub spread: u32,
    /// The bushes of a cell: the kind whose standing model is drawn, and its smallest and largest size per mille.
    pub bushes: Vec<(String, (u32, u32))>,
    /// The darkest and the lightest a bush is drawn, per mille.
    pub tone: (u32, u32),
}

/// One bush of a scrub cell: the kind it is the model of, where it stands off the middle of its cell (per mille of a
/// cell), its size per mille and its facing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Bush<'a> {
    pub kind: &'a str,
    pub off: (i32, i32),
    pub size: u32,
    pub facing: u8,
    /// How light it is drawn, per mille.
    pub tone: u32,
}

impl Scrub {
    /// The bushes of the cell `(x, y)`, the same every time.
    pub fn bushes_of(&self, x: u32, y: u32) -> impl Iterator<Item = Bush<'_>> {
        self.bushes
            .iter()
            .zip(0u32..)
            .map(move |((kind, (small, large)), k)| {
                let roll = |salt: u32, below: u32| {
                    mix_bits(mix_bits(x ^ ((k * 4 + salt) << 16)) ^ y) % below
                };
                // One bush after the other takes a quarter of the cell, so that no cell is bare in its middle or on a side.
                let off = |salt, side: u32| {
                    let v = roll(salt, self.spread + 1) as i32;
                    if side == 0 { -v } else { v }
                };
                let (dark, light) = self.tone;
                Bush {
                    kind,
                    off: (off(8, k & 1), off(9, (k >> 1) & 1)),
                    tone: dark + roll(12, light - dark + 1),
                    size: small + roll(10, large - small + 1),
                    facing: roll(11, 256) as u8,
                }
            })
    }
}

impl PropLooks {
    /// Parses and checks `text` by itself: names, ranges, models are `.glb` files. What needs the kinds is
    /// [`PropLooks::check_against`].
    pub fn from_ron(text: &str) -> Result<PropLooks, String> {
        let looks: PropLooks = ron::from_str(text).map_err(|e| e.to_string())?;
        looks.check()?;
        Ok(looks)
    }

    /// The compiled-in file, checked against the shipped `prop_defs.ron`. A test keeps it valid.
    pub fn shipped() -> &'static PropLooks {
        static SHIPPED: OnceLock<PropLooks> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            let looks = PropLooks::from_ron(EMBEDDED_PROP_LOOKS)
                .unwrap_or_else(|e| panic!("assets/config/prop_looks.ron: {e}"));
            looks
                .check_against(&PropDefs::embedded())
                .unwrap_or_else(|e| panic!("assets/config/prop_looks.ron: {e}"));
            looks
        })
    }

    fn check(&self) -> Result<(), String> {
        if self.palette.is_empty() || self.palette.len() > MAX_PALETTE {
            return Err(format!(
                "palette: {} colours, want 1 to {MAX_PALETTE}",
                self.palette.len()
            ));
        }
        for (i, (name, _)) in self.palette.iter().enumerate() {
            if name.is_empty() || self.palette[..i].iter().any(|(o, _)| o == name) {
                return Err(format!("palette[{i}]: name \"{name}\" empty or twice"));
            }
        }
        let check_look = |at: &str, look: &Look| -> Result<(), String> {
            if let Some(model) = &look.model
                && !(model.len() > 4 && model.ends_with(".glb") && !model.starts_with('/'))
            {
                return Err(format!(
                    "{at}: model \"{model}\" must be a relative .glb path"
                ));
            }
            if !(1..=MAX_HEIGHT_TENTHS).contains(&look.height_tenths) {
                return Err(format!(
                    "{at}: height_tenths {} must be 1 to {MAX_HEIGHT_TENTHS}",
                    look.height_tenths
                ));
            }
            if self.colour_index(&look.colour).is_none() {
                return Err(format!(
                    "{at}: colour \"{}\" is not in the palette",
                    look.colour
                ));
            }
            Ok(())
        };
        for (i, l) in self.looks.iter().enumerate() {
            if l.id.is_empty() || self.looks[..i].iter().any(|o| o.id == l.id) {
                return Err(format!("looks[{i}]: id \"{}\" empty or twice", l.id));
            }
            check_look(&format!("{} standing", l.id), &l.standing)?;
            if let Some(b) = &l.burnt {
                check_look(&format!("{} burnt", l.id), b)?;
            }
            if let Some(f) = &l.fallen {
                check_look(&format!("{} fallen", l.id), f)?;
            }
            if let Some(Loose {
                offset,
                size: (small, large),
            }) = l.loose
                && (offset > Loose::MAX_OFFSET || small < 500 || large < small || large > 1500)
            {
                return Err(format!(
                    "{}: loose wants an offset up to {} and a size of 500 to 1500, small first",
                    l.id,
                    Loose::MAX_OFFSET
                ));
            }
        }
        let s = &self.scrub;
        if s.spread > 1000
            || s.bushes.is_empty()
            || s.bushes.len() > 8
            || s.bushes
                .iter()
                .any(|(_, (small, large))| *small < 100 || large < small || *large > 1500)
        {
            return Err(
                "scrub wants a spread up to 1000 and 1 to 8 bushes of 100 to 1500".to_owned(),
            );
        }
        let r = &self.reeds;
        let range = |(small, large): (u32, u32)| small >= 30 && large >= small && large <= 1500;
        if !range(r.size)
            || !range(r.bush)
            || r.step < 100
            || r.gaps > 1000
            || r.bushy > 1000
            || r.tufts.1 < r.tufts.0
            || r.tufts.1 > 16
            || r.long > 2000
            || r.wander > 500
            || self.scrub.tone.1 < self.scrub.tone.0
            || self.scrub.tone.1 > 1000
        {
            return Err("reeds or the tone of scrub are out of range".to_owned());
        }
        Ok(())
    }

    /// Every kind of `defs` has one look, no look names another kind, a destructible kind has a fallen look and
    /// an indestructible one has none.
    pub fn check_against(&self, defs: &PropDefs) -> Result<(), String> {
        for d in &defs.props {
            let Some(look) = self.looks.iter().find(|l| l.id == d.id) else {
                return Err(format!("prop \"{}\" has no look", d.id));
            };
            if d.destructible() != look.fallen.is_some() {
                return Err(format!(
                    "prop \"{}\": a destructible kind has a fallen look and an indestructible one has none",
                    d.id
                ));
            }
        }
        let parts = [self.ruins.rubble, self.ruins.soot, self.joined.size];
        if parts.iter().any(|v| !(100..=1500).contains(v)) {
            return Err("ruins or joined are out of range".to_owned());
        }
        let named = [&self.scrub.of, &self.reeds.of]
            .into_iter()
            .chain(self.scrub.bushes.iter().map(|b| &b.0))
            .chain(&self.ruins.of)
            .chain(&self.joined.of);
        for id in named {
            if defs.get(id).is_none() {
                return Err(format!("scrub: \"{id}\" is no prop kind"));
            }
        }
        for l in &self.looks {
            if defs.get(&l.id).is_none() {
                return Err(format!("look \"{}\" is no prop kind", l.id));
            }
        }
        Ok(())
    }

    /// The position of the palette colour `name`.
    pub fn colour_index(&self, name: &str) -> Option<usize> {
        self.palette.iter().position(|(n, _)| n == name)
    }

    /// The look of the kind `id`.
    pub fn look_of(&self, id: &str) -> Option<&PropLook> {
        self.looks.iter().find(|l| l.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers the game ships with, as literals: a change of the file is a deliberate one.
    #[test]
    fn the_shipped_prop_looks_are_valid_and_pinned() {
        let p = PropLooks::shipped();
        let names: Vec<_> = p.palette.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        assert_eq!(
            names,
            [
                ("foliage", (58, 92, 48)),
                ("hedge", (70, 100, 56)),
                ("wood", (140, 112, 78)),
                ("sandbag", (150, 138, 104)),
                ("stone", (128, 124, 118)),
                ("house", (176, 160, 132)),
                ("rubble", (96, 90, 84)),
                ("steel", (90, 92, 96)),
            ]
        );
        // (id, standing model, box height, box colour, natural size, fallen: model, box height, colour).
        type Row<'a> = (
            &'a str,
            Option<&'a str>,
            i64,
            &'a str,
            bool,
            Option<(Option<&'a str>, i64, &'a str)>,
        );
        let rows: Vec<Row> = p
            .looks
            .iter()
            .map(|l| {
                // Every model of this file is made in true metres: standing and fallen agree.
                if let Some(f) = &l.fallen {
                    assert_eq!(f.natural_size, l.standing.natural_size, "{}", l.id);
                }
                (
                    l.id.as_str(),
                    l.standing.model.as_deref(),
                    l.standing.height_tenths,
                    l.standing.colour.as_str(),
                    l.standing.natural_size,
                    l.fallen
                        .as_ref()
                        .map(|f| (f.model.as_deref(), f.height_tenths, f.colour.as_str())),
                )
            })
            .collect();
        let s = &p.scrub;
        let bushes: Vec<_> = s
            .bushes
            .iter()
            .map(|(k, size)| (k.as_str(), *size))
            .collect();
        assert_eq!(
            (s.of.as_str(), s.spread, s.tone),
            ("hedge", 640, (620, 1000))
        );
        assert_eq!(
            bushes,
            [
                ("broadleaf", (270, 430)),
                ("broadleaf", (180, 300)),
                ("broadleaf", (120, 240)),
                ("broadleaf", (170, 340)),
                ("broadleaf", (100, 190)),
                ("sapling", (500, 900)),
                ("pine", (110, 200)),
                ("sapling", (300, 560)),
            ]
        );
        let r = &p.reeds;
        assert_eq!(
            (r.of.as_str(), r.size, r.bush, r.step, r.gaps),
            ("broadleaf", (55, 120), (150, 270), 1300, 360)
        );
        assert_eq!(
            (r.tufts, r.bushy, r.long, r.wander),
            ((4, 14), 300, 700, 200)
        );
        let fallen = |m: &'static str, h: i64, c: &'static str| Some((Some(m), h, c));
        // The trees have a burnt model (WP11.12u), nothing else has.
        let burnt: Vec<_> = p
            .looks
            .iter()
            .filter_map(|l| {
                let b = l.burnt.as_ref()?;
                Some((l.id.as_str(), b.model.as_deref()?, b.natural_size))
            })
            .collect();
        assert_eq!(
            burnt,
            [
                ("sapling", "set_v6/neutral_prop_sapling_burnt.glb", true),
                ("pine", "set_v6/neutral_prop_pine_burnt.glb", true),
                ("broadleaf", "set_v6/neutral_prop_broadleaf_burnt.glb", true),
            ]
        );
        assert_eq!(
            rows,
            [
                (
                    "sapling",
                    Some("set_v6/neutral_prop_sapling.glb"),
                    30,
                    "foliage",
                    true,
                    fallen("set_v6/neutral_prop_sapling_fallen.glb", 3, "wood")
                ),
                (
                    "pine",
                    Some("set_v6/neutral_prop_pine.glb"),
                    80,
                    "foliage",
                    true,
                    fallen("set_v6/neutral_prop_pine_fallen.glb", 3, "wood")
                ),
                (
                    "broadleaf",
                    Some("set_v6/neutral_prop_broadleaf.glb"),
                    70,
                    "foliage",
                    true,
                    fallen("set_v6/neutral_prop_broadleaf_fallen.glb", 3, "wood")
                ),
                (
                    "hedge",
                    Some("set_v6/neutral_prop_hedge.glb"),
                    12,
                    "hedge",
                    true,
                    fallen("set_v6/neutral_prop_hedge_fallen.glb", 3, "wood")
                ),
                (
                    "fence",
                    Some("set_v6/neutral_prop_fence.glb"),
                    10,
                    "wood",
                    true,
                    fallen("set_v6/neutral_prop_fence_fallen.glb", 2, "wood")
                ),
                (
                    "sandbag_wall",
                    Some("set_v6/neutral_prop_sandbag_wall.glb"),
                    10,
                    "sandbag",
                    true,
                    fallen("set_v6/neutral_prop_sandbag_wall_fallen.glb", 3, "sandbag")
                ),
                (
                    "stone_wall",
                    Some("set_v6/neutral_prop_stone_wall.glb"),
                    22,
                    "stone",
                    true,
                    fallen("set_v6/neutral_prop_stone_wall_fallen.glb", 5, "rubble")
                ),
                (
                    "house_small",
                    Some("set_v6/neutral_prop_house_small.glb"),
                    40,
                    "house",
                    true,
                    fallen("set_v6/neutral_prop_house_small_fallen.glb", 8, "rubble")
                ),
                (
                    "house_large",
                    Some("set_v6/neutral_prop_house_large.glb"),
                    45,
                    "house",
                    true,
                    fallen("set_v6/neutral_prop_house_large_fallen.glb", 8, "rubble")
                ),
                (
                    "rock_small",
                    Some("set_v6/neutral_prop_rock_small.glb"),
                    10,
                    "stone",
                    true,
                    None
                ),
                (
                    "rock_large",
                    Some("set_v6/neutral_prop_rock_large.glb"),
                    20,
                    "stone",
                    true,
                    None
                ),
                (
                    "cliff",
                    Some("set_v6/neutral_prop_cliff.glb"),
                    25,
                    "stone",
                    true,
                    None
                ),
                (
                    "tank_trap",
                    Some("set_v6/neutral_prop_tank_trap.glb"),
                    12,
                    "steel",
                    true,
                    None
                ),
            ]
        );
        // What stands loose in its cell: the trees and the rocks, never what joins its neighbours.
        let loose: Vec<_> = p
            .looks
            .iter()
            .filter_map(|l| l.loose.map(|s| (l.id.as_str(), s.offset, s.size)))
            .collect();
        assert_eq!(
            loose,
            [
                ("sapling", 350, (750, 1150)),
                ("pine", 350, (850, 1150)),
                ("broadleaf", 350, (850, 1150)),
                ("rock_small", 100, (700, 1000)),
                ("rock_large", 0, (900, 1020)),
            ]
        );
        // Every model the file names is on disk.
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for l in &p.looks {
            for look in std::iter::once(&l.standing).chain(l.fallen.as_ref()) {
                if let Some(m) = &look.model {
                    assert!(assets.join(m).is_file(), "{m} missing");
                }
            }
        }
    }

    /// What is solid stays inside the ground the simulation says is taken: the farthest point of a rock from its middle, at its largest
    /// and at its farthest off the middle, so at every turn, is at most half its footprint, and so is the trunk of a broadleaf; its roots
    /// reach 1.6 m over the line, and no more.
    #[test]
    fn the_rocks_and_the_trunk_stay_inside_the_cell() {
        const CELL_M: f32 = 4.0;
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let defs = PropDefs::embedded();
        // The farthest the part of half extent `half` of the model of `id` comes from the middle of its footprint, and
        // half that footprint, in metres.
        let reach = |id: &str, half: f32| {
            let loose = PropLooks::shipped().look_of(id).unwrap().loose.unwrap();
            let side = defs.get(id).unwrap().footprint;
            assert_eq!(side.0, side.1, "{id}");
            (
                half * loose.size.1 as f32 / 1000.0 + CELL_M * loose.offset as f32 / 1000.0,
                CELL_M * f32::from(side.0) / 2.0,
            )
        };
        for (id, wide) in [("rock_small", 1.372), ("rock_large", 3.865)] {
            let file = PropLooks::shipped().look_of(id).unwrap();
            let file = assets.join(file.standing.model.as_ref().unwrap());
            let axes = sf_render::glb::AxisConvention::ENGINE;
            let model = sf_render::glb::load_glb_file(&file, &axes).unwrap();
            // The farthest any point of the rock is from its middle on the ground: turned so that point lies along an axis,
            // that is how far the rock reaches at the worst turn.
            let mut half = 0.0_f32;
            for part in &model.levels[0].parts {
                assert!(part.parent.is_none(), "{id}: one part expected");
                for v in &part.mesh.vertices {
                    let p = part
                        .rest
                        .transform_point3(sf_render::glam::Vec3::from(v.position));
                    half = half.max(p.x.hypot(p.z));
                }
            }
            println!("{id}: farthest point {half} m");
            assert!((half - wide).abs() < 0.005, "{id}: {half}");
            let (far, room) = reach(id, half);
            assert!(far <= room, "{id}: {far} m of {room} m");
        }
        // Of the oak as it is modelled (art set v6): the trunk 0.46 m and the roots 1.90 m from the middle.
        let (trunk, room) = reach("broadleaf", 0.46);
        assert!(trunk <= room, "the trunk: {trunk} m of {room} m");
        let (roots, room) = reach("broadleaf", 1.90);
        assert!(roots - room <= 1.6, "the roots: {roots} m of {room} m");
    }

    /// Over a whole map: every value inside its range and up to both ends of it, no drift to a side, neighbours differ.
    #[test]
    fn a_loose_prop_stands_off_the_middle_by_its_cell_inside_the_range() {
        let l = Loose {
            offset: 350,
            size: (850, 1150),
        };
        let all: Vec<_> = (0..96)
            .flat_map(|y| (0..96).map(move |x| (x, y)))
            .map(|(x, y)| l.of(x, y))
            .collect();
        let range = |v: Vec<i32>| (*v.iter().min().unwrap(), *v.iter().max().unwrap());
        assert_eq!(range(all.iter().map(|a| a.0.0).collect()), (-350, 350));
        assert_eq!(range(all.iter().map(|a| a.0.1).collect()), (-350, 350));
        assert_eq!(range(all.iter().map(|a| a.1 as i32).collect()), (850, 1150));
        let mean = |v: i64| v / all.len() as i64;
        assert!(mean(all.iter().map(|a| i64::from(a.0.0)).sum()).abs() < 15);
        assert!(mean(all.iter().map(|a| i64::from(a.0.1)).sum()).abs() < 15);
        assert!(all.windows(2).filter(|w| w[0] == w[1]).count() == 0);
    }

    /// Each broken edit of the shipped file is refused.
    #[test]
    fn a_broken_prop_looks_file_is_refused() {
        // The edits match on "\n": a checkout that turned the file into CRLF must not make them miss.
        let ok = &EMBEDDED_PROP_LOOKS.replace("\r\n", "\n");
        let defs = PropDefs::embedded();
        let by_itself = [
            // A palette name twice.
            ok.replacen("(\"hedge\", (70", "(\"foliage\", (70", 1),
            // A colour that is not in the palette.
            ok.replacen("colour: \"steel\"", "colour: \"pink\"", 1),
            // A model that is no glb.
            ok.replacen("neutral_prop_fence.glb", "neutral_prop_fence.obj", 1),
            // `natural_size` is a yes or no.
            ok.replacen("natural_size: true)", "natural_size: maybe)", 1),
            // A box of no height.
            ok.replacen(
                "height_tenths: 12, colour: \"steel\", natural_size: true",
                "height_tenths: 0, colour: \"steel\", natural_size: true",
                1,
            ),
            // A tree that would stand in its neighbour's cell, one of no size, and a range the wrong way round.
            ok.replacen("offset: 350", "offset: 401", 1),
            ok.replacen("size: (850, 1150)", "size: (499, 1150)", 1),
            ok.replacen("size: (850, 1150)", "size: (1150, 850)", 1),
            // An id twice.
            ok.replacen("id: \"pine\"", "id: \"sapling\"", 1),
            // An unknown field.
            ok.replacen("palette:", "paletta: [],\n    palette:", 1),
            // Scrub that spreads out of its cell; reeds with more gaps than there is bank; a tone the wrong way round.
            ok.replacen("spread: 640", "spread: 1001", 1),
            ok.replacen("gaps: 360", "gaps: 1001", 1),
            ok.replacen("tone: (620, 1000)", "tone: (1000, 620)", 1),
        ];
        for (i, text) in by_itself.iter().enumerate() {
            assert_ne!(text, ok, "edit {i} did not apply");
            assert!(PropLooks::from_ron(text).is_err(), "edit {i} was accepted");
        }
        let against = [
            // Scrub or reeds of a kind there is not.
            ok.replacen("scrub: (of: \"hedge\"", "scrub: (of: \"gorse\"", 1),
            ok.replacen("reeds: (of: \"broadleaf\"", "reeds: (of: \"rush\"", 1),
            ok.replacen("(\"sapling\", (500, 900))", "(\"gorse\", (500, 900))", 1),
            // A kind without a look: rename one.
            ok.replacen("id: \"cliff\"", "id: \"cliffs\"", 1),
            // A destructible kind without a fallen look.
            ok.replacen(
                "fallen: Some((model: Some(\"set_v6/neutral_prop_fence_fallen.glb\"), height_tenths: 2, colour: \"wood\", natural_size: true))),",
                "fallen: None),",
                1,
            ),
            // An indestructible kind with one.
            ok.replacen(
                "colour: \"steel\", natural_size: true), fallen: None)",
                "colour: \"steel\", natural_size: true), fallen: Some((model: None, height_tenths: 1, colour: \"steel\")))",
                1,
            ),
        ];
        for (i, text) in against.iter().enumerate() {
            assert_ne!(text, ok, "edit {i} did not apply");
            let looks = PropLooks::from_ron(text).expect("each is fine by itself");
            assert!(looks.check_against(&defs).is_err(), "edit {i} was accepted");
        }
        assert!(PropLooks::from_ron(ok).is_ok());
    }
}
