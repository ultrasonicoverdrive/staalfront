//! How the terrain types look (WP2.2): the data file
//! `assets/config/terrain_look.ron`, the procedural texture of every look and
//! the per-cell index the terrain shader reads.
//!
//! The gameplay terrain type of a 4 m cell (`sf_data::terrain`, WP2.1) decides
//! what the ground looks like, so what you see is what units can do. A map
//! with a terrain layer is drawn from it: one texture-array layer per entry of
//! the terrain types table (in id order) and one index texel per gameplay
//! cell. The material map of the map file (one material per 1 m sample) is not
//! used then; a map without a terrain layer is drawn from it as before
//! (WP1.7), with one texel per sample.
//!
//! The mapping type -> look lives in data, by type *name* (the ids are what map
//! files store, the names are what the tools use). A type without an entry
//! gets a colour derived from its name, so a new type renders before somebody
//! has chosen its colours; the test `every_shipped_type_has_a_look` makes sure
//! the shipped ones are all chosen.
//!
//! The index texel is two bytes: the texture-array layer and the style bits
//! ([`STYLE_FLAT`], [`STYLE_LIQUID`]). The shader blends the four nearest cell
//! centres with a narrow ramp around the cell border (see `terrain.wgsl`).

use serde::Deserialize;
use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;

use crate::terrain::{TEXTURE_SIZE, material_texture, name_hash, tile_noise};

/// The shipped looks, compiled in like the terrain types table.
pub const EMBEDDED_TERRAIN_LOOK: &str = include_str!("../../../assets/config/terrain_look.ron");

/// Style bit: drawn flat, without hill shading (water, a bridge deck).
pub const STYLE_FLAT: u8 = 1;
/// Style bit: a liquid; the shader draws a wet bank and broken foam along its shore.
pub const STYLE_LIQUID: u8 = 2;

/// The procedural pattern of a look.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Pattern {
    /// Soft patches of three sizes (ground, road).
    Noise,
    /// Patches with dark cracks (rock).
    Cracks,
    /// Thin light wave crests (water).
    Ripples,
    /// `count` planks across the 4 m tile with dark gaps (a deck).
    Planks { count: u32 },
    /// Bright specks on a darker ground (ore).
    Flecks { color: [u8; 3] },
}

/// One look: what a terrain type is drawn like.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainLook {
    /// Name of the terrain type (`terrain_types.ron`).
    pub terrain: String,
    /// Base colour, sRGB.
    pub color: [u8; 3],
    /// Strength of the variation, `0..=1`.
    pub contrast: f32,
    pub pattern: Pattern,
    /// No hill shading: the ground is drawn level.
    #[serde(default)]
    pub flat: bool,
    /// A liquid: gets a shore.
    #[serde(default)]
    pub liquid: bool,
    /// The flat colour of the type on the minimap (WP2.3), sRGB, when it
    /// should differ from `color`: the minimap shows one colour per cell, so a
    /// look whose texture is far from its base colour (ore: dark ground with
    /// bright flecks) names its average here. Without it the minimap uses
    /// `color`. A test keeps it near the mean of the texture.
    #[serde(default)]
    pub minimap: Option<[u8; 3]>,
}

/// How two types meet (see the file comment of `terrain_look.ron`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub ramp_m: f32,
    pub wobble_m: f32,
    /// The line of foam along a shore (linear) and its strength; without `bank` it is not drawn.
    pub shore: [f32; 3],
    pub shore_amount: f32,
    #[serde(default)]
    pub bank: Option<Bank>,
}

/// The two sides of a shore (WP11.18c4, `terrain.wgsl` `wash_shore`): a wet dark bank on the land, shallows and a thin
/// broken line of foam on the water. Colours are linear.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bank {
    /// Wet earth: its colour, how much of it lies over the ground there, and its roughness.
    pub color: [f32; 3],
    pub amount: f32,
    pub roughness: f32,
    /// The bed seen through the water at its edge, and how much of it.
    pub shallow: [f32; 3],
    pub shallow_amount: f32,
    /// The foam: how much of the length of a shore has it, how wide it is and how far from the middle of the border, metres.
    pub foam_share: f32,
    pub foam_m: f32,
    pub foam_off_m: f32,
    /// How far noise moves the bank and the line, metres.
    pub ragged_m: f32,
}

impl Bank {
    fn validate(&self) -> Result<(), String> {
        let numbers = [
            ("amount", self.amount, 0.0, 1.0),
            ("roughness", self.roughness, 0.04, 1.0),
            ("shallow_amount", self.shallow_amount, 0.0, 1.0),
            ("foam_share", self.foam_share, 0.0, 1.0),
            ("foam_m", self.foam_m, 0.02, 1.0),
            ("foam_off_m", self.foam_off_m, 0.0, 0.8),
            ("ragged_m", self.ragged_m, 0.0, 1.0),
        ];
        let colours = self.color.map(|c| ("color", c, 0.0, 1.0));
        let shallow = self.shallow.map(|c| ("shallow", c, 0.0, 1.0));
        for (name, v, lo, hi) in numbers.into_iter().chain(colours).chain(shallow) {
            if !(v.is_finite() && (lo..=hi).contains(&v)) {
                return Err(format!("edge.bank.{name} must be {lo}..={hi}"));
            }
        }
        Ok(())
    }
}

/// How a resource cell looks at one fill level (WP7.1): the ore cell is drawn from the first
/// level whose `up_to_percent` is at least the cell's fill, so a field shows what is left in it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLevel {
    /// The highest fill, in percent of the cell maximum, this level shows. 0 is an empty cell;
    /// the last level is 100.
    pub up_to_percent: u8,
    /// Base colour of the ground at this level, sRGB.
    pub color: [u8; 3],
    /// How many of the bright flecks of the look's `Flecks` pattern are drawn, in percent
    /// (0: none, 100: as the look itself).
    pub flecks_percent: u8,
    /// The flat colour of a cell of this level on the minimap, sRGB.
    pub minimap: [u8; 3],
    /// How full of stones the ore ground is drawn (WP11.11j4a): the stones whose rank is under it lie there.
    /// 0 = none; over 1 also the bare crust between them covers the earth.
    pub fill: f32,
}

/// The looks of a resource terrain type by fill level (WP7.1, `docs/rules/economy.md`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLooks {
    /// The terrain type (by name) whose cells show their fill. Its own look has the
    /// `Flecks` pattern.
    pub terrain: String,
    /// From empty to full.
    pub levels: Vec<ResourceLevel>,
    /// The colour of the ore's stones, sRGB: the one source for all else that shows this ore (a harvester's load,
    /// a crystal). A test holds it on the measured colour of the tile.
    pub stone_color: [u8; 3],
    pub ground: GroundLay,
}

/// How the tile of a ground of the splat set is laid: the ore (WP11.11j4a), the road and the rock (WP11.18c3,
/// `terrain.wgsl` `eval_ground`). Not used while the splat is
/// off: the type is then drawn from its painted look.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundLay {
    /// The 4 m tile must not show as a grid: patches of about this size take it at another offset (0 = off).
    pub patch_cell_m: f32,
    /// A slow light and dark: lattice spacing in metres and strength.
    pub vary_cell_m: f32,
    pub vary_amount: f32,
    /// The ragged edge of a field: the spacing of its two noises in metres, how far they move it, where between
    /// the middle of the next cell (0) and that of the field's own cell (1) the first stones lie and over what
    /// part of that way they fill up.
    pub edge_coarse_m: f32,
    pub edge_fine_m: f32,
    pub edge_noise: f32,
    pub edge_from: f32,
    pub edge_width: f32,
    /// Softness of a stone's outline (in rank) close by and far away, and how much longer the high middle of a
    /// stone stays than its rim.
    pub soft_near: f32,
    pub soft_far: f32,
    pub height_pull: f32,
    /// Seen from far the ground is sampled `1 + far_blur` times coarser and keeps `far_relief` of its slopes, so that
    /// it is calm; that comes in between two footprints (log2 of the tile's texels under a pixel).
    pub far_blur: f32,
    pub far_relief: f32,
    pub far_from_lod: f32,
    pub far_until_lod: f32,
    /// What ore dust does to the earth of the field: a factor per channel and how much of it.
    pub dust_tint: [f32; 3],
    pub dust_amount: f32,
    /// Specular colour of the stones at normal incidence, linear.
    pub specular: [f32; 3],
    /// The least roughness the ground is lit with; standing water goes under it.
    pub min_roughness: f32,
}

impl GroundLay {
    /// Range checks, each refusal naming its key.
    fn validate(&self) -> Result<(), String> {
        let check = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("ground.{name} must be {lo}..={hi}"))
            }
        };
        if self.patch_cell_m != 0.0 {
            check("patch_cell_m (or 0 for off)", self.patch_cell_m, 1.0, 64.0)?;
        }
        check("vary_cell_m", self.vary_cell_m, 1.0, 64.0)?;
        check("vary_amount", self.vary_amount, 0.0, 0.3)?;
        check("edge_coarse_m", self.edge_coarse_m, 0.2, 8.0)?;
        check("edge_fine_m", self.edge_fine_m, 0.1, 8.0)?;
        check("edge_noise", self.edge_noise, 0.0, 4.0)?;
        // No stone in the middle of the next cell, all of them in the middle of the field's own.
        check("edge_from", self.edge_from, 0.0, 0.9)?;
        check("edge_width", self.edge_width, 0.05, 1.0)?;
        if self.edge_from + self.edge_width > 1.0 {
            return Err("ground.edge_from + edge_width must be at most 1".into());
        }
        check("soft_near", self.soft_near, 0.005, 0.5)?;
        check("soft_far", self.soft_far, self.soft_near, 1.0)?;
        check("height_pull", self.height_pull, 0.0, 0.5)?;
        check("far_blur", self.far_blur, 0.0, 2.0)?;
        check("far_relief", self.far_relief, 0.0, 1.0)?;
        check("far_from_lod", self.far_from_lod, 0.0, 8.0)?;
        check("far_until_lod", self.far_until_lod, 0.1, 9.0)?;
        if self.far_until_lod <= self.far_from_lod {
            return Err("ground.far_until_lod must be over far_from_lod".into());
        }
        for t in self.dust_tint {
            check("dust_tint", t, 0.3, 2.0)?;
        }
        check("dust_amount", self.dust_amount, 0.0, 1.0)?;
        for s in self.specular {
            check("specular", s, 0.0, 0.3)?;
        }
        check("min_roughness", self.min_roughness, 0.04, 1.0)
    }
}

impl ResourceLooks {
    /// The level a cell shows when it holds `amount` of at most `max`: the first level whose
    /// `up_to_percent` is at least the fill (a non-empty cell shows at least 1 percent).
    pub fn level_of(&self, amount: u16, max: u16) -> usize {
        let max = u32::from(max.max(1));
        let percent = if amount == 0 {
            0
        } else {
            (u32::from(amount) * 100 / max).max(1)
        };
        self.levels
            .iter()
            .position(|l| u32::from(l.up_to_percent) >= percent)
            .unwrap_or(self.levels.len() - 1)
    }
}

/// What wheels make of a road (WP11.18c3, `terrain.wgsl` `wear_lanes`): two bands in every lane, along the road.
/// Lengths are metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lanes {
    /// A road about this wide gets one more lane.
    pub lane_m: f32,
    /// From the middle of one wheel band to that of the other, the width of a band and the softness of its rim.
    pub gauge_m: f32,
    pub band_m: f32,
    pub rim_m: f32,
    /// The steepest slope of the rim, as the sideways part of the normal.
    pub depth: f32,
    /// How far the bands wander, how much of them is gone in places, and the strength of the streaks along them.
    pub wobble_m: f32,
    pub broken: f32,
    pub streak: f32,
    /// Factors on colour and roughness in a band.
    pub worn_tint: [f32; 3],
    pub worn_rough: f32,
    /// The damp strip between the bands: colour factor and width.
    pub damp_tint: [f32; 3],
    pub damp_m: f32,
    /// How much lighter the dry road is drawn than its tile, so that the wet and muddy places leave its mean as it was.
    pub lift: f32,
    /// Soaked stretches (WP11.18c2): the slow noise of the road under which it is soaked all through and from which it is
    /// dry; how low the damp strip lies (0 to 1.25) where water begins to stand and stands; colour factor and roughness.
    pub soaked_until: f32,
    pub dry_from: f32,
    pub water_from: f32,
    pub water_full: f32,
    pub wet_tint: [f32; 3],
    pub wet_rough: f32,
    /// How much of the shine of a puddle the water of a road has, and how much of it the high places of the tile keep off.
    pub wet_sheen: f32,
    pub wet_stones: f32,
    /// Damp ruts: how much darker the wheel bands are there, the slow noise under which they are damp all through and over
    /// which they are dry, and their roughness.
    pub rut_dark: f32,
    pub rut_until: f32,
    pub rut_gone: f32,
    pub rut_rough: f32,
    /// Mud dragged in from the sides: how far, colour factor and how much of it.
    pub mud_m: f32,
    pub mud_tint: [f32; 3],
    pub mud_amount: f32,
}

impl Lanes {
    fn validate(&self) -> Result<(), String> {
        let numbers = [
            ("lane_m", self.lane_m, 2.0, 16.0),
            ("gauge_m", self.gauge_m, 0.5, 4.0),
            ("band_m", self.band_m, 0.1, 2.0),
            ("rim_m", self.rim_m, 0.05, 1.0),
            ("depth", self.depth, 0.0, 0.8),
            ("wobble_m", self.wobble_m, 0.0, 1.0),
            ("broken", self.broken, 0.0, 1.0),
            ("streak", self.streak, 0.0, 1.0),
            ("worn_rough", self.worn_rough, 0.2, 2.0),
            ("damp_m", self.damp_m, 0.1, 4.0),
            ("lift", self.lift, 0.8, 1.3),
            ("soaked_until", self.soaked_until, 0.0, 1.0),
            ("dry_from", self.dry_from, 0.0, 1.0),
            ("water_from", self.water_from, 0.0, 1.25),
            ("water_full", self.water_full, 0.0, 1.5),
            ("wet_rough", self.wet_rough, 0.04, 1.0),
            ("wet_sheen", self.wet_sheen, 0.0, 1.0),
            ("wet_stones", self.wet_stones, 0.0, 1.0),
            ("rut_dark", self.rut_dark, 0.0, 0.8),
            ("rut_until", self.rut_until, 0.0, 1.0),
            ("rut_gone", self.rut_gone, 0.0, 1.0),
            ("rut_rough", self.rut_rough, 0.04, 1.0),
            ("mud_m", self.mud_m, 0.1, 4.0),
            ("mud_amount", self.mud_amount, 0.0, 1.0),
        ];
        let tints = [self.worn_tint, self.damp_tint, self.wet_tint, self.mud_tint];
        let tints = tints.into_iter().flatten();
        let tints = tints.map(|t| ("worn_tint, damp_tint, wet_tint and mud_tint", t, 0.3, 2.0));
        for (name, v, lo, hi) in numbers.into_iter().chain(tints) {
            if !(v.is_finite() && (lo..=hi).contains(&v)) {
                return Err(format!("lanes.{name} must be {lo}..={hi}"));
            }
        }
        if self.dry_from <= self.soaked_until || self.water_full <= self.water_from {
            return Err(
                "lanes.dry_from must be over soaked_until and water_full over water_from".into(),
            );
        }
        if self.rut_gone <= self.rut_until {
            return Err("lanes.rut_gone must be over rut_until".into());
        }
        Ok(())
    }
}

/// The road drawn as packed earth over the grass family (WP11.18c3).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadGround {
    /// The terrain type (by name), and the types its line runs on over (a bridge).
    pub terrain: String,
    pub joins: Vec<String>,
    pub ground: GroundLay,
    pub lanes: Lanes,
}

/// The planks of a bridge (WP11.18c4, `terrain.wgsl` `lay_deck`): they lie across it, so its lanes run over them. Lengths are
/// metres. The wheel bands have the gauge and the width of those of the road.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeckLook {
    /// The terrain type (by name).
    pub terrain: String,
    /// The beam along a side over water: its width, which is that of the first plank of the tile, and its colour factor. A
    /// post stands on it every `post_m`, `post_side_m` square.
    pub beam_m: f32,
    pub beam_tint: [f32; 3],
    pub post_m: f32,
    pub post_side_m: f32,
    /// Factors on colour and roughness in a wheel band, and how much lighter or darker the deck is drawn so that its mean stays.
    pub worn_tint: [f32; 3],
    pub worn_rough: f32,
    pub lift: f32,
    /// How much darker the planks are along a side over water, and how far in.
    pub damp: f32,
    pub damp_m: f32,
    /// How unequal in tone the planks are, by their place in the world: a plank is at most half of this lighter or darker.
    pub plank_tone: f32,
    /// The beam stands over the planks: how dark its shadow on them is, and how wide.
    pub foot: f32,
    pub foot_m: f32,
    /// How much mud from the road (`lanes.mud_tint`) lies in the wheel bands and near the ends on land.
    pub dirt: f32,
    /// How much darker the water is right beside the deck, and how far out.
    pub shade: f32,
    pub shade_m: f32,
    /// How far earth lies over the ends of the deck, at most: its rim is torn.
    pub spill_m: f32,
    /// The part of the tile's slopes that is drawn, and the least roughness it is lit with.
    pub relief: f32,
    pub min_roughness: f32,
    pub kit: DeckKit,
}

/// How the ground makes room for the wooden kit (WP11.19c): the width left of the painted beam, and the mud before the ends of the
/// bridge: its colour (linear), amount, least reach, how much further its torn edge goes and how soft that is, metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeckKit {
    pub beam_m: f32,
    pub mud: [f32; 3],
    pub mud_amount: f32,
    pub mud_m: f32,
    pub torn_m: f32,
    pub soft_m: f32,
    /// How dark the wheel tracks along the deck are (0 none), half as dark away from its ends on land.
    pub rut_dark: f32,
}

impl DeckLook {
    fn validate(&self) -> Result<(), String> {
        let numbers = [
            ("beam_m", self.beam_m, 0.0, 1.0),
            ("post_m", self.post_m, 1.0, 16.0),
            ("post_side_m", self.post_side_m, 0.0, 1.0),
            ("worn_rough", self.worn_rough, 0.2, 2.0),
            ("lift", self.lift, 0.8, 1.3),
            ("damp", self.damp, 0.0, 0.8),
            ("damp_m", self.damp_m, 0.1, 2.0),
            ("plank_tone", self.plank_tone, 0.0, 1.0),
            ("foot", self.foot, 0.0, 0.9),
            ("foot_m", self.foot_m, 0.02, 1.0),
            ("dirt", self.dirt, 0.0, 1.0),
            ("shade", self.shade, 0.0, 0.9),
            ("shade_m", self.shade_m, 0.1, 1.9),
            ("spill_m", self.spill_m, 0.0, 1.0),
            ("relief", self.relief, 0.0, 2.0),
            ("min_roughness", self.min_roughness, 0.04, 1.0),
            ("kit.beam_m", self.kit.beam_m, 0.0, 0.14),
            ("kit.mud_amount", self.kit.mud_amount, 0.0, 1.0),
            ("kit.mud_m", self.kit.mud_m, 0.3, 1.9),
            ("kit.torn_m", self.kit.torn_m, 0.0, 1.0),
            ("kit.soft_m", self.kit.soft_m, 0.02, 1.0),
            ("kit.rut_dark", self.kit.rut_dark, 0.0, 0.8),
            // The ground knows of a bridge half a cell away.
            (
                "kit.mud_m + torn_m",
                self.kit.mud_m + self.kit.torn_m,
                0.0,
                2.0,
            ),
        ];
        let mud = self.kit.mud.map(|t| ("kit.mud", t, 0.0, 1.0));
        let beam = self.beam_tint.map(|t| ("beam_tint", t, 0.3, 2.0));
        let worn = self.worn_tint.map(|t| ("worn_tint", t, 0.3, 2.0));
        for (name, v, lo, hi) in numbers.into_iter().chain(beam).chain(worn).chain(mud) {
            if !(v.is_finite() && (lo..=hi).contains(&v)) {
                return Err(format!("deck.{name} must be {lo}..={hi}"));
            }
        }
        Ok(())
    }
}

/// Rock drawn as slabs over the grass family (WP11.18c3).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RockGround {
    /// The terrain type (by name).
    pub terrain: String,
    pub ground: GroundLay,
    pub seams: Seams,
    pub line: RockLine,
}

/// The line rock ends on ([`crate::rock_line`], WP11.20d-2), metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RockLine {
    /// How round the corners of the cells become.
    pub round_m: u8,
    /// How far the line wanders and on what wave.
    pub wander_m: f32,
    pub wave_m: f32,
    /// The farthest it may lie from the border of the cells.
    pub most_m: f32,
    /// The farthest it wanders into the rock; a corner that is rounded off goes in farther.
    pub in_m: f32,
    /// Half the width over which the slabs thin out.
    pub soft_m: f32,
}

impl RockLine {
    fn validate(&self) -> Result<(), String> {
        for (name, v, lo, hi) in [
            ("round_m", f32::from(self.round_m), 0.0, 2.0),
            ("wander_m", self.wander_m, 0.0, 3.0),
            ("wave_m", self.wave_m, 1.0, 40.0),
            // The blend of the cells ends half a cell in: farther off, the line would be cut there.
            ("most_m", self.most_m, 0.0, 1.5),
            ("in_m", self.in_m, 0.0, self.most_m),
            (
                "most_m and soft_m together",
                self.most_m + self.soft_m,
                0.2,
                1.95,
            ),
            ("soft_m", self.soft_m, 0.2, 1.0),
        ] {
            if !(v.is_finite() && (lo..=hi).contains(&v)) {
                return Err(format!("line.{name} must be {lo}..={hi}"));
            }
        }
        Ok(())
    }
}

/// Seams of dark, damp earth and moss through rock (WP11.18c2, `terrain.wgsl` `lay_ground`): they run where the slow noise
/// of the ground (`vary_cell_m`) is in its middle.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seams {
    /// Half the width of a seam and the softness of its rim, as distance of the noise to its middle (0 to 1).
    pub half: f32,
    pub soft: f32,
    /// About how long a seam runs before it closes, metres.
    pub piece_m: f32,
    /// How many of the stones are gone in a seam, how much lighter all stones are drawn so that the mean stays, and factor
    /// on the colour and roughness of the damp earth.
    pub gone: f32,
    pub lift: f32,
    pub dark: f32,
    pub roughness: f32,
    /// Moss beside a seam: colour factor, how much, and how far it reaches.
    pub moss_tint: [f32; 3],
    pub moss_amount: f32,
    pub moss_reach: f32,
}

impl Seams {
    fn validate(&self) -> Result<(), String> {
        let numbers = [
            ("half", self.half, 0.0, 0.5),
            ("soft", self.soft, 0.01, 0.5),
            ("piece_m", self.piece_m, 1.0, 64.0),
            ("gone", self.gone, 0.0, 1.0),
            ("dark", self.dark, 0.2, 1.0),
            ("lift", self.lift, 0.8, 1.3),
            ("roughness", self.roughness, 0.04, 1.0),
            ("moss_amount", self.moss_amount, 0.0, 1.0),
            ("moss_reach", self.moss_reach, 0.01, 1.0),
        ];
        let tints = self.moss_tint.map(|t| ("moss_tint", t, 0.3, 2.0));
        for (name, v, lo, hi) in numbers.into_iter().chain(tints) {
            if !(v.is_finite() && (lo..=hi).contains(&v)) {
                return Err(format!("seams.{name} must be {lo}..={hi}"));
            }
        }
        Ok(())
    }
}

/// Repeat break-up settings for the terrain splat shader (WP11.11j1).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplatRepeat {
    /// Frequency factor of the second offset sample (`(0, 1]`).
    pub far_scale: f32,
    /// Modulation strength of the second sample (`0..=1`).
    pub far_amount: f32,
    /// Lattice spacing of the slow colour variation noise, in metres (`> 0`).
    pub vary_cell_m: f32,
    /// Strength of the slow variation (`0..=1`): 0 = none, 1 = the two colour factors below at its ends.
    pub vary_amount: f32,
    /// Lattice spacing of a second, finer noise in the slow variation, in metres (`> 0`), and its share (`0..=1`).
    pub vary_fine_m: f32,
    pub vary_fine_share: f32,
    /// Colour factors at the low end (green grass only) and at the high end of the variation: cool and warm.
    pub vary_cool: [f32; 3],
    pub vary_warm: [f32; 3],
    /// The share of a pixel's ground that is ore, road or rock from which nothing of the variation is left (`(0, 1]`).
    pub field_end: f32,
}

/// Puddles on trodden ground (WP11.18c2, `terrain.wgsl` `puddle`): a turned grid of cells, each with one or none.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Puddles {
    /// Side of a cell in metres and the share of the cells that hold a puddle.
    pub cell_m: f32,
    pub share: f32,
    /// The wear from which there are puddles, and from which they have their full size.
    pub wear_from: f32,
    pub wear_full: f32,
    /// Half the length of the smallest and the largest, metres; the width over the length; how much low ground draws
    /// the water.
    pub half_min_m: f32,
    pub half_max_m: f32,
    pub width: f32,
    pub low_pull: f32,
    /// Colour factor and roughness of the ground under water, how strongly the water shines, and how
    /// dark the damp rim is beside it (1 = as dark).
    pub tint: [f32; 3],
    pub roughness: f32,
    pub sheen: [f32; 3],
    pub rim: f32,
}

impl Puddles {
    fn validate(&self) -> Result<(), String> {
        let numbers = [
            ("cell_m", self.cell_m, 2.0, 64.0),
            ("share", self.share, 0.0, 1.0),
            ("wear_from", self.wear_from, 0.01, 1.0),
            ("wear_full", self.wear_full, 0.02, 1.0),
            ("half_min_m", self.half_min_m, 0.1, 8.0),
            ("half_max_m", self.half_max_m, 0.1, 8.0),
            ("width", self.width, 0.2, 1.0),
            ("low_pull", self.low_pull, 0.0, 2.0),
            ("roughness", self.roughness, 0.04, 1.0),
            ("rim", self.rim, 0.0, 1.0),
        ];
        let tints = self.tint.map(|t| ("tint", t, 0.3, 1.5));
        let sheen = self.sheen.map(|t| ("sheen", t, 0.0, 10.0));
        for (name, v, lo, hi) in numbers.into_iter().chain(tints).chain(sheen) {
            if !(v.is_finite() && (lo..=hi).contains(&v)) {
                return Err(format!("puddles.{name} must be {lo}..={hi}"));
            }
        }
        if self.wear_full <= self.wear_from {
            return Err("puddles.wear_full must be over wear_from".into());
        }
        // The rim ends at `wear::PUDDLE_RIM` times half the length, and a puddle keeps inside its cell.
        let across = 2.0 * crate::wear::PUDDLE_RIM;
        if self.half_max_m < self.half_min_m || across * self.half_max_m > self.cell_m {
            return Err(format!(
                "puddles.half_max_m must be half_min_m up to cell_m / {across}"
            ));
        }
        Ok(())
    }
}

/// Standing water in a ditch (WP12.9-8, `terrain.wgsl`): the murky water over the mud of a channel.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandingWater {
    /// Colours, linear light: the water, and the patches of silt and scum in it.
    pub deep: [f32; 3],
    pub silt: [f32; 3],
    pub scum: [f32; 3],
    /// The slope of its ripples, and the share of a puddle's sky it mirrors.
    pub ripple: f32,
    pub sheen: f32,
    /// The share of light the damp floor of a ditch loses.
    pub damp: f32,
}

impl StandingWater {
    fn validate(&self) -> Result<(), String> {
        let colours = [
            ("deep", self.deep),
            ("silt", self.silt),
            ("scum", self.scum),
        ];
        let numbers = [
            ("ripple", self.ripple),
            ("sheen", self.sheen),
            ("damp", self.damp),
        ];
        let all = colours
            .into_iter()
            .flat_map(|(name, c)| c.map(|v| (name, v)))
            .chain(numbers);
        for (name, v) in all {
            if !(v.is_finite() && (0.0..=1.0).contains(&v)) {
                return Err(format!("standing.{name} must be 0..=1"));
            }
        }
        Ok(())
    }
}

/// Ruts in the open ground where vehicles drove (WP11.18c4, `terrain.wgsl` `press_ruts`): two wheel bands along the track the
/// game remembers. Lengths are metres.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ruts {
    /// From the middle of one band to that of the other, the width of a band and the softness of its rim.
    pub gauge_m: f32,
    pub band_m: f32,
    pub rim_m: f32,
    /// The steepest slope of the rim, how much darker the deepest rut is, and its roughness.
    pub slope: f32,
    pub dark: f32,
    pub roughness: f32,
    /// How unequally deep they are along the way, and how much of the deepest pieces holds water.
    pub broken: f32,
    pub water: f32,
}

impl Ruts {
    fn validate(&self) -> Result<(), String> {
        let numbers = [
            ("gauge_m", self.gauge_m, 0.5, 4.0),
            ("band_m", self.band_m, 0.1, 2.0),
            ("rim_m", self.rim_m, 0.05, 1.0),
            ("slope", self.slope, 0.0, 0.8),
            ("dark", self.dark, 0.0, 0.8),
            ("roughness", self.roughness, 0.04, 1.0),
            ("broken", self.broken, 0.0, 1.0),
            ("water", self.water, 0.0, 1.0),
        ];
        for (name, v, lo, hi) in numbers {
            if !(v.is_finite() && (lo..=hi).contains(&v)) {
                return Err(format!("ruts.{name} must be {lo}..={hi}"));
            }
        }
        // The game keeps the track up to `RUT_M` to its sides (`sf_game::wear_feed`).
        if (self.gauge_m + self.band_m) / 2.0 + self.rim_m > crate::wear::RUT_M {
            return Err(format!(
                "ruts.gauge_m, band_m and rim_m must end within {} m of the middle",
                crate::wear::RUT_M
            ));
        }
        Ok(())
    }
}

/// The ragged border between two ground layers of the splat: the weights are pushed about by two noises, most
/// where a layer weighs half.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplatFray {
    /// Lattice spacing of the two noises, in metres (`> 0`).
    pub coarse_m: f32,
    pub fine_m: f32,
    /// How far they push (`0..=4`); 0 = the smooth border of the mask.
    pub amount: f32,
}

/// Settings for the grass-family terrain splat system (WP11.11j1).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplatLook {
    /// Whether the splat system is enabled by default.
    pub enabled: bool,
    /// Path to `splat_manifest.ron`, relative to the asset root.
    pub manifest: String,
    /// Terrain type names (from `terrain_types.ron`) that use the grass-family weight mask.
    pub family: Vec<String>,
    /// Mishkinis height-blend sharpness window (`0.01..=1.0`).
    pub height_sharpness: f32,
    /// World-space normal perturbation strength (`0.0..=2.0`).
    pub normal_strength: f32,
    /// Sun GGX specular multiplier (`0.0..=2.0`).
    pub specular: f32,
    /// Hemisphere environment specular multiplier (`0.0..=2.0`).
    pub ambient_specular: f32,
    /// Minimum roughness floor (`0.04..=1.0`).
    pub min_roughness: f32,
    /// Specular anti-aliasing strength (`0.0..=2.0`).
    pub specular_aa: f32,
    /// Distance (m) where detail begins fading to the per-layer linear `far_mean`.
    pub detail_from_m: f32,
    /// Distance (m) where detail has fully faded to `far_mean`.
    pub detail_until_m: f32,
    /// Wear level where grass starts transitioning strongly into mud (`(0, 1)`).
    pub wear_mud_start: f32,
    /// Wear level where the ground is mud (over `wear_mud_start`, up to 1).
    pub wear_mud_full: f32,
    /// Repeat break-up parameters for the dominant layer.
    pub repeat: SplatRepeat,
    /// The ragged border between two layers.
    pub fray: SplatFray,
    /// What mud leaves of the light it reflects (`0..=1` each): (1, 1, 1) mirrors the sky and reads as slate.
    pub mud_sheen: [f32; 3],
    pub puddles: Puddles,
    pub standing: StandingWater,
    pub ruts: Ruts,
}

/// How many tufts stand on a square metre of each leading ground, as a share of
/// [`TuftLook::per_m2`] (WP11.11j2). Mud has none.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuftDensity {
    pub green: f32,
    pub dry: f32,
    /// Stone clusters where cracked earth leads.
    pub stones_on_earth: f32,
    /// Stone clusters where pebbles lead.
    pub stones_on_stone: f32,
}

/// Grass tufts on the grass family (WP11.11j2, `docs/rules/terrain.md` "Grass tufts").
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuftLook {
    /// Whether the game draws tufts by default.
    pub enabled: bool,
    /// Path to `tufts_manifest.ron`, relative to the asset root.
    pub manifest: String,
    /// Seed of the scatter hash.
    pub seed: u32,
    /// Tufts per square metre at density 1.
    pub per_m2: f32,
    pub density: TuftDensity,
    /// Dry byte of the weight mask from which a green texel gets the `mixed` tuft.
    pub mixed_from: u8,
    /// No tuft root this close to a cell outside the family, metres.
    pub border_clear_m: f32,
    /// Smallest and largest size of a tuft, times the manifest's `world_mm`.
    pub scale_min: f32,
    pub scale_max: f32,
    /// Alpha below this is cut away.
    pub cutoff: f32,
    /// How far a tuft's colour is pulled to the `far_mean` of the ground it stands on.
    pub ground_blend: f32,
    /// How far the card leans back: the share of the camera's pitch by which the card's up axis leans away
    /// from the vertical (0 = upright).
    pub lean: f32,
    /// The largest yaw of a tuft from the camera's right axis, degrees either way (0 = all parallel).
    pub yaw_jitter_deg: f32,
    /// The pull to the ground's colour at the foot of the card, in place of `ground_blend`, and the share of
    /// the card's height where only `ground_blend` is left.
    pub foot_blend: f32,
    pub foot_until: f32,
    /// How far a tuft's own tone goes from its picture's: brightness, and the hue between yellow and blue
    /// (red up and blue down by this share), each evenly spread over plus and minus the number.
    pub vary_light: f32,
    pub vary_hue: f32,
    /// How much lighter the tip and darker the foot of a tuft is than its picture.
    pub height_light: f32,
    /// Shift of the mip level: under 0 the blades stay sharper with distance (and shimmer sooner).
    pub mip_bias: f32,
    /// Grass tufts thin out where the ground reads as bare: the bare share (earth, mud and stone weight
    /// over 255) at which the density starts to fall, and where no grass tuft is left.
    pub bare_from: f32,
    pub bare_until: f32,
    /// Distance from the eye where the tufts start to thin out, and where the last one is gone.
    pub fade_from_m: f32,
    pub fade_until_m: f32,
    /// Wear (0..1) where a tuft starts to shrink, and where it is gone.
    pub wear_from: f32,
    pub wear_cut: f32,
    /// Side of a chunk of instances, metres.
    pub chunk_m: u32,
    /// Most instances drawn in a frame, and most on a map.
    pub max_drawn: u32,
    pub max_total: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LookFile {
    edge: Edge,
    looks: Vec<TerrainLook>,
    #[serde(default)]
    resource: Option<ResourceLooks>,
    #[serde(default)]
    road: Option<RoadGround>,
    #[serde(default)]
    rock: Option<RockGround>,
    #[serde(default)]
    deck: Option<DeckLook>,
    #[serde(default)]
    splat: Option<SplatLook>,
    #[serde(default)]
    tufts: Option<TuftLook>,
    #[serde(default)]
    water: Option<crate::water::WaterLook>,
}

/// Why a looks file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookError(pub String);

impl std::fmt::Display for LookError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "terrain looks: {}", self.0)
    }
}

impl std::error::Error for LookError {}

/// A validated looks file.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainLooks {
    pub edge: Edge,
    looks: Vec<TerrainLook>,
    resource: Option<ResourceLooks>,
    road: Option<RoadGround>,
    rock: Option<RockGround>,
    deck: Option<DeckLook>,
    splat: Option<SplatLook>,
    tufts: Option<TuftLook>,
    water: Option<crate::water::WaterLook>,
}

impl TerrainLooks {
    /// Parse and validate: unique names, `contrast` in `0..=1`, a ramp of at
    /// most one cell, a wobble of at most one metre and a half, plank counts
    /// 1 to 64, shore colour and strength `0..=1`. Whether the names are real
    /// terrain types is [`TerrainLooks::check_names`], against the table.
    pub fn from_ron(text: &str) -> Result<Self, LookError> {
        // `minimap: (r, g, b)` without `Some(...)`: implicit options.
        let file: LookFile = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(text)
            .map_err(|e| LookError(e.to_string()))?;
        let cell = sf_math::render_bridge::METRES_PER_CELL;
        let e = file.edge;
        if !(0.0..=cell).contains(&e.ramp_m) {
            return Err(LookError(format!("ramp_m must be 0..={cell}")));
        }
        if !(0.0..=1.5).contains(&e.wobble_m) {
            return Err(LookError("wobble_m must be 0..=1.5".into()));
        }
        if !(0.0..=1.0).contains(&e.shore_amount) {
            return Err(LookError("shore_amount must be 0..=1".into()));
        }
        if !e.shore.iter().all(|c| (0.0..=1.0).contains(c)) {
            return Err(LookError("shore must be a linear colour, 0..=1".into()));
        }
        if let Some(b) = &e.bank {
            b.validate().map_err(LookError)?;
        }
        for (i, l) in file.looks.iter().enumerate() {
            if !(0.0..=1.0).contains(&l.contrast) {
                return Err(LookError(format!("{}: contrast must be 0..=1", l.terrain)));
            }
            if let Pattern::Planks { count } = l.pattern
                && !(1..=64).contains(&count)
            {
                return Err(LookError(format!("{}: planks count 1..=64", l.terrain)));
            }
            if file.looks[..i].iter().any(|o| o.terrain == l.terrain) {
                return Err(LookError(format!("{} appears twice", l.terrain)));
            }
        }
        if let Some(r) = &file.resource {
            r.ground
                .validate()
                .map_err(|e| LookError(format!("{}: {e}", r.terrain)))?;
            let fills = r.levels.iter().map(|l| l.fill);
            if !fills.clone().all(|f| (0.0..=2.0).contains(&f))
                || !fills.is_sorted_by(|a, b| a < b)
                || r.levels.first().is_some_and(|l| l.fill != 0.0)
            {
                return Err(LookError(format!(
                    "{}: the fill of the levels must start at 0 and rise strictly, at most 2",
                    r.terrain
                )));
            }
            let ls = &r.levels;
            let ok = (1..=8).contains(&ls.len())
                && ls[0].up_to_percent == 0
                && ls.last().is_some_and(|l| l.up_to_percent == 100)
                && ls
                    .windows(2)
                    .all(|w| w[0].up_to_percent < w[1].up_to_percent)
                && ls.iter().all(|l| l.flecks_percent <= 100);
            if !ok {
                return Err(LookError(format!(
                    "{}: resource levels must be 1 to 8, start at up_to_percent 0, end at 100, \
                     rise strictly, with flecks_percent at most 100",
                    r.terrain
                )));
            }
            let flecks = file
                .looks
                .iter()
                .any(|l| l.terrain == r.terrain && matches!(l.pattern, Pattern::Flecks { .. }));
            if !flecks {
                return Err(LookError(format!(
                    "{}: a resource needs a look with the Flecks pattern",
                    r.terrain
                )));
            }
        }
        if let Some(r) = &file.road {
            r.ground
                .validate()
                .and_then(|()| r.lanes.validate())
                .map_err(|e| LookError(format!("{}: {e}", r.terrain)))?;
        }
        if let Some(r) = &file.rock {
            r.ground
                .validate()
                .and_then(|()| r.seams.validate())
                .and_then(|()| r.line.validate())
                .map_err(|e| LookError(format!("{}: {e}", r.terrain)))?;
        }
        if let Some(d) = &file.deck {
            d.validate()
                .map_err(|e| LookError(format!("{}: {e}", d.terrain)))?;
        }
        if let Some(s) = &file.splat {
            validate_splat(s)?;
        }
        if let Some(w) = &file.water {
            w.validate()?;
        }
        if let Some(t) = &file.tufts {
            t.validate()?;
        }
        Ok(Self {
            edge: e,
            looks: file.looks,
            resource: file.resource,
            road: file.road,
            rock: file.rock,
            deck: file.deck,
            splat: file.splat,
            tufts: file.tufts,
            water: file.water,
        })
    }

    /// How the road and the rock are laid over the grass family, if the file says so.
    pub fn road(&self) -> Option<&RoadGround> {
        self.road.as_ref()
    }

    pub fn rock(&self) -> Option<&RockGround> {
        self.rock.as_ref()
    }

    /// How the planks of a bridge are drawn, if the file says so.
    pub fn deck(&self) -> Option<&DeckLook> {
        self.deck.as_ref()
    }

    /// The fill levels of the resource terrain type, if the file has them.
    pub fn resource(&self) -> Option<&ResourceLooks> {
        self.resource.as_ref()
    }

    /// The colour of the ore's stones, sRGB: the one source for everything else that shows the same ore.
    pub fn stone_color(&self) -> Option<[u8; 3]> {
        self.resource.as_ref().map(|r| r.stone_color)
    }

    /// The terrain splat settings, if the file has them.
    pub fn splat(&self) -> Option<&SplatLook> {
        self.splat.as_ref()
    }

    /// The grass tuft settings, if the file has them (WP11.11j2).
    pub fn tufts(&self) -> Option<&TuftLook> {
        self.tufts.as_ref()
    }

    /// The moving water (WP11.19a), if the file has it.
    pub fn water(&self) -> Option<&crate::water::WaterLook> {
        self.water.as_ref()
    }

    /// Bitmask over terrain-array layer indices (in `types.iter()` order) belonging to
    /// `splat.family`. Bit `i` is set when layer `i`'s terrain type name is listed in
    /// `splat.family`. Returns 0 when there is no `splat` block.
    pub fn splat_family_mask(&self, types: &TerrainTypes) -> u32 {
        let Some(s) = &self.splat else {
            return 0;
        };
        let mut mask = 0u32;
        for (i, t) in types.iter().enumerate() {
            if i < 32 && s.family.iter().any(|name| name == &t.name) {
                mask |= 1u32 << i;
            }
        }
        mask
    }

    /// Every entry names a type of `types`: a misspelt name would silently
    /// leave its type in the derived colour.
    pub fn check_names(&self, types: &TerrainTypes) -> Result<(), LookError> {
        if let Some(r) = &self.resource
            && types.id_of(&r.terrain).is_none()
        {
            return Err(LookError(format!("{}: no such terrain type", r.terrain)));
        }
        let road = self
            .road
            .iter()
            .flat_map(|r| r.joins.iter().chain([&r.terrain]));
        let rock = self.rock.iter().map(|r| &r.terrain);
        let deck = self.deck.iter().map(|d| &d.terrain);
        let water = self
            .water
            .iter()
            .flat_map(|w| w.joins.iter().chain([&w.terrain]));
        if let Some(bad) = road
            .chain(rock)
            .chain(deck)
            .chain(water)
            .find(|n| types.id_of(n).is_none())
        {
            return Err(LookError(format!("{bad}: no such terrain type")));
        }
        // The planks, the kit that stands on them and the floats in the water are those of one type.
        if let Some((d, w)) = self.deck.as_ref().zip(self.water.as_ref())
            && w.joins != [d.terrain.clone()]
        {
            return Err(LookError(format!(
                "water.joins must be the type of the deck alone ({})",
                d.terrain
            )));
        }
        // Moving water leaves its bed out, and only `water.terrain` gets water over it: another liquid would be a dark hole.
        if let Some(w) = &self.water
            && let Some(bad) = self
                .looks
                .iter()
                .find(|l| l.liquid && l.terrain != w.terrain)
        {
            return Err(LookError(format!(
                "{}: a liquid that is not water.terrain ({})",
                bad.terrain, w.terrain
            )));
        }
        if let Some(s) = &self.splat
            && let Some(bad) = s.family.iter().find(|n| types.id_of(n).is_none())
        {
            return Err(LookError(format!(
                "splat.family: {bad}: no such terrain type"
            )));
        }
        match self
            .looks
            .iter()
            .find(|l| types.id_of(&l.terrain).is_none())
        {
            Some(l) => Err(LookError(format!("{}: no such terrain type", l.terrain))),
            None => Ok(()),
        }
    }

    /// The shipped file.
    ///
    /// # Panics
    ///
    /// If the shipped file is invalid, which a test rules out.
    pub fn embedded() -> Self {
        Self::from_ron(EMBEDDED_TERRAIN_LOOK).expect("the embedded terrain_look.ron is valid")
    }

    /// The entry for a terrain type name, if the file has one.
    pub fn get(&self, name: &str) -> Option<&TerrainLook> {
        self.looks.iter().find(|l| l.terrain == name)
    }

    /// The look of a terrain type: its entry, or a plain one in a colour
    /// derived from the name.
    pub fn look_for(&self, name: &str) -> TerrainLook {
        self.get(name).cloned().unwrap_or_else(|| {
            let h = name_hash(name);
            TerrainLook {
                terrain: name.to_owned(),
                color: [
                    64 + (h & 0x7f) as u8,
                    64 + ((h >> 8) & 0x7f) as u8,
                    64 + ((h >> 16) & 0x7f) as u8,
                ],
                contrast: 0.25,
                pattern: Pattern::Noise,
                flat: false,
                liquid: false,
                minimap: None,
            }
        })
    }
}

impl TerrainLook {
    /// The flat colour of this type on the minimap: `minimap` if the look
    /// names one, otherwise its base `color`. The 3D look is the one source
    /// of a type's colour (WP2.3); the gameplay table has none.
    pub fn minimap_color(&self) -> [u8; 3] {
        self.minimap.unwrap_or(self.color)
    }

    /// The style bits of the cell index.
    pub fn style_bits(&self) -> u8 {
        (if self.flat { STYLE_FLAT } else { 0 }) | (if self.liquid { STYLE_LIQUID } else { 0 })
    }

    /// RGBA8 sRGB pixels of the tileable texture, [`TEXTURE_SIZE`] squared,
    /// mip level 0. It repeats every `TILE_METERS` (4 m: one gameplay cell,
    /// aligned to the cells).
    pub fn texture(&self) -> Vec<u8> {
        self.texture_with_flecks(100)
    }

    /// The texture of a fill level of a resource look (WP7.1): the look with `level`'s ground
    /// colour and its share of flecks. The fleck pattern is the same, so the flecks that remain
    /// stay where they were.
    pub fn level_texture(&self, level: &ResourceLevel) -> Vec<u8> {
        let mut look = self.clone();
        look.color = level.color;
        look.texture_with_flecks(u32::from(level.flecks_percent))
    }

    fn texture_with_flecks(&self, fleck_percent: u32) -> Vec<u8> {
        let seed = name_hash(&self.terrain);
        let n = TEXTURE_SIZE;
        let mut out = Vec::with_capacity((n * n * 4) as usize);
        for y in 0..n {
            for x in 0..n {
                let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
                let rgb = self.texel(seed, u, v, fleck_percent);
                out.extend_from_slice(&rgb);
                out.push(255);
            }
        }
        out
    }

    fn texel(&self, seed: u32, u: f32, v: f32, fleck_percent: u32) -> [u8; 3] {
        let coarse = tile_noise(seed, u, v, 4);
        let medium = tile_noise(seed ^ 1, u, v, 16);
        let fine = tile_noise(seed ^ 2, u, v, 64);
        let base = 0.45 * coarse + 0.35 * medium + 0.20 * fine;
        let mut color = self.color.map(f32::from);
        let t = match &self.pattern {
            Pattern::Noise => base,
            Pattern::Cracks => {
                let r = 1.0 - (2.0 * tile_noise(seed ^ 3, u, v, 8) - 1.0).abs();
                0.6 * base + 0.4 * r * r
            }
            Pattern::Ripples => {
                // Waves run along u; the whole number of periods keeps the tile
                // seamless. Thin bright crests on a calm base.
                let phase = v * 6.0 + 0.8 * (coarse - 0.5);
                let wave = 0.5 + 0.5 * (std::f32::consts::TAU * phase).sin();
                0.5 * (0.6 * coarse + 0.4 * medium) + 0.5 * wave * wave * wave
            }
            Pattern::Planks { count } => {
                let c = *count as f32;
                let (index, along) = ((v * c).floor(), (v * c).fract());
                // A dark gap between planks, a shade of its own per plank and
                // grain along it.
                let gap = if !(0.07..=0.93).contains(&along) {
                    0.62
                } else {
                    1.0
                };
                let shade = 0.80
                    + 0.40
                        * ((crate::terrain::hash(seed, index as u32, 7) >> 8) as f32
                            / 16_777_216.0);
                for ch in &mut color {
                    *ch *= gap * shade;
                }
                0.5 + 0.5 * (fine - 0.5)
            }
            Pattern::Flecks { color: fleck } => {
                let speck = tile_noise(seed ^ 5, u, v, 24);
                // 100 percent is the threshold of the look itself (0.64); fewer flecks raise it.
                let threshold = 1.0 - 0.36 * fleck_percent as f32 / 100.0;
                let k = ((speck - threshold) / 0.06).clamp(0.0, 1.0);
                for (ch, f) in color.iter_mut().zip(fleck) {
                    *ch += (f32::from(*f) - *ch) * k;
                }
                base
            }
        };
        let k = 1.0 + (t - 0.5) * 2.0 * self.contrast;
        color.map(|c| (c * k).clamp(0.0, 255.0).round() as u8)
    }
}

/// Everything the terrain shader needs from a map, on the CPU: built by
/// [`terrain_surface`], uploaded by `terrain_gpu`.
#[derive(Clone, Debug)]
pub struct TerrainSurface {
    /// RGBA8 sRGB level-0 texture of every texture-array layer.
    pub layers: Vec<Vec<u8>>,
    /// Two bytes per texel (layer, style bits), row-major.
    pub index: Vec<u8>,
    /// Size of the index in texels.
    pub size: (u32, u32),
    /// Metres per index texel: one gameplay cell, or 1 m without a layer.
    pub index_meters: f32,
    /// Half the width of the blend ramp, in texels (`0.5` = the whole way from
    /// one texel centre to the next).
    pub ramp: f32,
    /// Wobble of the borders, in texels.
    pub wobble: f32,
    /// Colour (linear) and strength of the foam along a shore, and its two sides.
    pub shore: [f32; 3],
    pub shore_amount: f32,
    pub bank: Option<Bank>,
    /// The resource type's fill levels (WP7.1): the texture-array layer of the first level (the
    /// others follow it), the terrain type id whose cells they replace and the style bits of
    /// that type. `None` without a terrain layer or without `resource` in the looks.
    pub resource: Option<ResourceLayers>,
}

/// Where the fill levels of the resource type are in the texture array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceLayers {
    /// The terrain type id of the resource (`ore`).
    pub type_id: u8,
    /// The layer of the type itself: a map drawn without ore state.
    pub plain_layer: u8,
    /// The layer of level 0; level `n` is `first_layer + n`.
    pub first_layer: u8,
    /// The style bits of the type, kept in the index texel.
    pub style: u8,
    /// The number of fill levels: valid levels are `0..levels`.
    pub levels: u8,
}

impl ResourceLayers {
    /// The index texel `[layer, style]` of fill level `level`, or `None` for a level the look
    /// does not have (so a bad level never points past the level layers or overflows).
    pub fn texel(&self, level: u8) -> Option<[u8; 2]> {
        if level >= self.levels {
            return None;
        }
        Some([self.first_layer.checked_add(level)?, self.style])
    }
}

/// The surface of a map: from its terrain layer if it has one (the table of
/// terrain types and the looks decide), otherwise from its material map.
pub fn terrain_surface(map: &Map, types: &TerrainTypes, looks: &TerrainLooks) -> TerrainSurface {
    let edge = looks.edge;
    let Some(terrain) = map.terrain() else {
        // Without a terrain layer: the material of every 1 m sample, blended
        // over the full distance between sample centres, as WP1.7 did.
        return TerrainSurface {
            layers: map
                .materials()
                .iter()
                .map(|n| material_texture(n))
                .collect(),
            index: map.cells().iter().flat_map(|&m| [m, 0]).collect(),
            size: (map.width(), map.height()),
            index_meters: 1.0,
            ramp: 0.5,
            wobble: 0.0,
            shore: edge.shore,
            shore_amount: 0.0,
            bank: None,
            resource: None,
        };
    };
    let mut layer_of = [0_u8; 256];
    let mut style_of = [0_u8; 256];
    let mut layers = Vec::with_capacity(types.len());
    for (i, t) in types.iter().enumerate() {
        let look = looks.look_for(&t.name);
        layer_of[usize::from(t.id)] = i as u8;
        style_of[usize::from(t.id)] = look.style_bits();
        layers.push(look.texture());
    }
    // The fill levels of the resource type: extra layers after the types'.
    let resource = looks.resource().and_then(|r| {
        let type_id = types.id_of(&r.terrain)?;
        let look = looks.look_for(&r.terrain);
        // Checked: more than 256 layers in all cannot be indexed by a u8 texel, so the fill levels
        // are then left out rather than pointing at the wrong layer.
        let first_layer = u8::try_from(layers.len()).ok()?;
        let levels = u8::try_from(r.levels.len()).ok()?;
        u8::try_from(layers.len() + r.levels.len() - 1).ok()?;
        for level in &r.levels {
            layers.push(look.level_texture(level));
        }
        Some(ResourceLayers {
            type_id,
            plain_layer: layer_of[usize::from(type_id)],
            first_layer,
            style: look.style_bits(),
            levels,
        })
    });
    debug_assert!(
        terrain.ids().iter().all(|&id| types.get(id).is_some()),
        "the terrain layer holds an id that is not in the table of terrain types"
    );
    let cell = sf_math::render_bridge::METRES_PER_CELL;
    TerrainSurface {
        layers,
        index: terrain
            .ids()
            .iter()
            .flat_map(|&id| [layer_of[usize::from(id)], style_of[usize::from(id)]])
            .collect(),
        size: (terrain.width(), terrain.height()),
        index_meters: cell,
        ramp: edge.ramp_m / cell * 0.5,
        wobble: edge.wobble_m / cell,
        shore: edge.shore,
        shore_amount: edge.shore_amount,
        bank: edge.bank,
        resource,
    }
}

fn validate_splat(s: &SplatLook) -> Result<(), LookError> {
    if s.manifest.is_empty()
        || s.manifest.contains("..")
        || std::path::Path::new(&s.manifest).is_absolute()
    {
        return Err(LookError(
            "splat.manifest must be a non-empty relative path without '..'".into(),
        ));
    }
    if s.family.is_empty() {
        return Err(LookError("splat.family must not be empty".into()));
    }
    for (i, name) in s.family.iter().enumerate() {
        if s.family[..i].iter().any(|o| o == name) {
            return Err(LookError(format!("splat.family repeats '{name}'")));
        }
    }
    let in_range = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
    if !in_range(s.height_sharpness, 0.01, 1.0) {
        return Err(LookError(
            "splat.height_sharpness must be 0.01..=1.0".into(),
        ));
    }
    if !in_range(s.normal_strength, 0.0, 2.0) {
        return Err(LookError("splat.normal_strength must be 0.0..=2.0".into()));
    }
    if !in_range(s.specular, 0.0, 2.0) {
        return Err(LookError("splat.specular must be 0.0..=2.0".into()));
    }
    if !in_range(s.ambient_specular, 0.0, 2.0) {
        return Err(LookError("splat.ambient_specular must be 0.0..=2.0".into()));
    }
    if !in_range(s.min_roughness, 0.04, 1.0) {
        return Err(LookError("splat.min_roughness must be 0.04..=1.0".into()));
    }
    if !in_range(s.specular_aa, 0.0, 2.0) {
        return Err(LookError("splat.specular_aa must be 0.0..=2.0".into()));
    }
    if !(s.detail_from_m.is_finite() && s.detail_from_m >= 0.0) {
        return Err(LookError(
            "splat.detail_from_m must be finite and >= 0".into(),
        ));
    }
    if !(s.detail_until_m.is_finite() && s.detail_until_m > s.detail_from_m) {
        return Err(LookError(
            "splat.detail_until_m must be finite and > detail_from_m".into(),
        ));
    }
    if !(s.wear_mud_start.is_finite() && s.wear_mud_start > 0.0 && s.wear_mud_start < 1.0) {
        return Err(LookError("splat.wear_mud_start must be in (0, 1)".into()));
    }
    if !(s.wear_mud_full > s.wear_mud_start && s.wear_mud_full <= 1.0) {
        return Err(LookError(
            "splat.wear_mud_full must be over wear_mud_start, up to 1".into(),
        ));
    }
    let r = s.repeat;
    if !(r.far_scale.is_finite() && r.far_scale > 0.0 && r.far_scale <= 1.0) {
        return Err(LookError("splat.repeat.far_scale must be in (0, 1]".into()));
    }
    if !in_range(r.far_amount, 0.0, 1.0) {
        return Err(LookError(
            "splat.repeat.far_amount must be 0.0..=1.0".into(),
        ));
    }
    if !(r.vary_cell_m.is_finite() && r.vary_cell_m > 0.0) {
        return Err(LookError(
            "splat.repeat.vary_cell_m must be finite and > 0".into(),
        ));
    }
    if !in_range(r.vary_amount, 0.0, 1.0) {
        return Err(LookError(
            "splat.repeat.vary_amount must be 0.0..=1.0".into(),
        ));
    }
    if !(r.vary_fine_m.is_finite() && r.vary_fine_m > 0.0) {
        return Err(LookError(
            "splat.repeat.vary_fine_m must be finite and > 0".into(),
        ));
    }
    if !in_range(r.vary_fine_share, 0.0, 1.0) {
        return Err(LookError(
            "splat.repeat.vary_fine_share must be 0.0..=1.0".into(),
        ));
    }
    if !(r.field_end > 0.0 && r.field_end <= 1.0) {
        return Err(LookError("splat.repeat.field_end must be in (0, 1]".into()));
    }
    for (key, tint) in [("vary_cool", r.vary_cool), ("vary_warm", r.vary_warm)] {
        if !tint.iter().all(|c| in_range(*c, 0.5, 1.5)) {
            return Err(LookError(format!("splat.repeat.{key} must be 0.5..=1.5")));
        }
    }
    let f = s.fray;
    for (key, m) in [("coarse_m", f.coarse_m), ("fine_m", f.fine_m)] {
        if !(m.is_finite() && m > 0.0) {
            return Err(LookError(format!(
                "splat.fray.{key} must be finite and > 0"
            )));
        }
    }
    if !s.mud_sheen.iter().all(|c| in_range(*c, 0.0, 1.0)) {
        return Err(LookError("splat.mud_sheen must be 0.0..=1.0".into()));
    }
    s.puddles
        .validate()
        .map_err(|e| LookError(format!("splat.{e}")))?;
    s.standing
        .validate()
        .map_err(|e| LookError(format!("splat.{e}")))?;
    s.ruts
        .validate()
        .map_err(|e| LookError(format!("splat.{e}")))?;
    if !in_range(f.amount, 0.0, 4.0) {
        return Err(LookError("splat.fray.amount must be 0.0..=4.0".into()));
    }
    Ok(())
}

impl TuftLook {
    /// Range checks, each refusal naming its key.
    fn validate(&self) -> Result<(), LookError> {
        let ok = |good: bool, why: &str| {
            if good {
                Ok(())
            } else {
                Err(LookError(format!("tufts.{why}")))
            }
        };
        let within = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
        ok(
            !self.manifest.is_empty()
                && std::path::Path::new(&self.manifest)
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
            "manifest must be a relative path with normal components only",
        )?;
        ok(within(self.per_m2, 0.0, 4.0), "per_m2 must be 0..=4")?;
        let d = self.density;
        ok(
            [d.green, d.dry, d.stones_on_earth, d.stones_on_stone]
                .iter()
                .all(|&v| within(v, 0.0, 1.0)),
            "density: every share must be 0..=1",
        )?;
        ok(self.mixed_from >= 1, "mixed_from must be 1..=255")?;
        ok(
            within(self.border_clear_m, 0.0, 8.0),
            "border_clear_m must be 0..=8",
        )?;
        ok(
            within(self.scale_min, 0.25, 2.0)
                && within(self.scale_max, 0.25, 2.0)
                && self.scale_min <= self.scale_max,
            "scale_min and scale_max must be 0.25..=2, min <= max",
        )?;
        ok(
            within(self.cutoff, 0.05, 0.95),
            "cutoff must be 0.05..=0.95",
        )?;
        ok(
            within(self.ground_blend, 0.0, 1.0),
            "ground_blend must be 0..=1",
        )?;
        ok(within(self.lean, 0.0, 0.8), "lean must be 0..=0.8")?;
        ok(
            within(self.yaw_jitter_deg, 0.0, 30.0),
            "yaw_jitter_deg must be 0..=30",
        )?;
        ok(
            within(self.foot_blend, 0.0, 1.0),
            "foot_blend must be 0..=1",
        )?;
        ok(
            within(self.foot_until, 0.05, 1.0),
            "foot_until must be 0.05..=1",
        )?;
        ok(
            within(self.vary_light, 0.0, 0.3),
            "vary_light must be 0..=0.3",
        )?;
        ok(within(self.vary_hue, 0.0, 0.3), "vary_hue must be 0..=0.3")?;
        ok(
            within(self.height_light, 0.0, 0.6),
            "height_light must be 0..=0.6",
        )?;
        ok(within(self.mip_bias, -2.0, 0.0), "mip_bias must be -2..=0")?;
        ok(
            within(self.bare_from, 0.0, 1.0)
                && within(self.bare_until, 0.0, 1.0)
                && self.bare_from < self.bare_until,
            "bare_from and bare_until must be 0..=1, from < until",
        )?;
        ok(
            within(self.fade_from_m, 5.0, 400.0)
                && within(self.fade_until_m, 5.0, 400.0)
                && self.fade_from_m < self.fade_until_m,
            "fade_from_m and fade_until_m must be 5..=400, from < until",
        )?;
        ok(
            within(self.wear_from, 0.0, 1.0)
                && within(self.wear_cut, 0.0, 1.0)
                && self.wear_from < self.wear_cut,
            "wear_from and wear_cut must be 0..=1, from < cut",
        )?;
        ok(
            (8..=128).contains(&self.chunk_m) && self.chunk_m.is_power_of_two(),
            "chunk_m must be a power of two in 8..=128",
        )?;
        ok(self.max_drawn <= 60_000, "max_drawn must be 0..=60000")?;
        ok(self.max_total <= 1_000_000, "max_total must be 0..=1000000")
    }
}

#[cfg(test)]
mod tests;
