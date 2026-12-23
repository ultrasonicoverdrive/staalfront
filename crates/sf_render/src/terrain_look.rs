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
/// Style bit: a liquid; the shader draws a light line along its shore.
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
    /// Pieces of broken rock lying in earth (ore, WP11.11j4a). The tile has `period` by `period` places for a
    /// stone, each with its own spot, size, shape and turn; the stones cover the asked share of the tile
    /// exactly (the size at which a stone starts to show is the matching quantile over the tile), so a fill
    /// level of 50 percent draws half the stone of 100: the small ones go, the big ones shrink. A stone has a
    /// side towards the light (up and left on the map, where the sun of every light preset stands) and a dark
    /// side, and darkens the earth beside it. Far away the mip chain averages them, so they do not shimmer.
    Flecks {
        /// The colour of the rock. The one place it is written: what else shows this ore (a load, a crystal)
        /// takes it from here ([`TerrainLooks::stone_color`]).
        color: [u8; 3],
        /// Places for a stone across the 4 m tile (12: one in 33 cm).
        period: u32,
        /// Percent of the tile that is stone at the full level.
        share_percent: f32,
        /// Width of a stone's soft edge, in the unit of `size`.
        ramp: f32,
        /// The largest stone, in places, and how rare big ones are (the power of an even draw: 1 = every
        /// size as often, 3 = mostly pebbles).
        size: f32,
        size_power: f32,
        /// How much the stones gather in patches of `cluster_period` lattice points across the tile
        /// (0: evenly spread).
        cluster: f32,
        cluster_period: u32,
        /// How much lighter the lit side and darker the far side of a stone is (0: flat).
        relief: f32,
        /// How much a stone darkens the earth on its far side.
        shadow: f32,
    },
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
    /// A liquid: gets the shore line.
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
    pub shore: [f32; 3],
    pub shore_amount: f32,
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
    /// How many of the glints of the look's `Flecks` pattern are drawn, in percent of its
    /// `share_percent` (0: none, 100: as the look itself).
    pub flecks_percent: u8,
    /// The flat colour of a cell of this level on the minimap, sRGB.
    pub minimap: [u8; 3],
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
    /// How the repeat of the 4 m tile is hidden on this type's layers, and on no others.
    pub repeat: GroundRepeat,
}

/// The repeat break of a generated ground (WP11.11j4a): patches of the ground take the tile at another offset,
/// and a slow noise makes them a little lighter and darker.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundRepeat {
    /// Lattice spacing of the noise that picks the offset, in metres.
    pub patch_cell_m: f32,
    /// Lattice spacing of the slow light and dark, in metres, and its strength (`0..=0.3`).
    pub vary_cell_m: f32,
    pub vary_amount: f32,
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
    /// Slow colour variation strength (`0..=1`).
    pub vary_amount: f32,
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
    /// Repeat break-up parameters for the dominant layer.
    pub repeat: SplatRepeat,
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
    splat: Option<SplatLook>,
    #[serde(default)]
    tufts: Option<TuftLook>,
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
    splat: Option<SplatLook>,
    tufts: Option<TuftLook>,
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
        for (i, l) in file.looks.iter().enumerate() {
            if !(0.0..=1.0).contains(&l.contrast) {
                return Err(LookError(format!("{}: contrast must be 0..=1", l.terrain)));
            }
            if let Pattern::Planks { count } = l.pattern
                && !(1..=64).contains(&count)
            {
                return Err(LookError(format!("{}: planks count 1..=64", l.terrain)));
            }
            if let Pattern::Flecks {
                period,
                share_percent,
                ramp,
                size,
                size_power,
                cluster,
                cluster_period,
                relief,
                shadow,
                ..
            } = l.pattern
                && !((4..=32).contains(&period)
                    && (0.0..=50.0).contains(&share_percent)
                    && (0.005..=0.5).contains(&ramp)
                    && (0.5..=2.0).contains(&size)
                    && (0.5..=4.0).contains(&size_power)
                    && (0.0..=2.0).contains(&cluster)
                    && (2..=period).contains(&cluster_period)
                    && (0.0..=0.8).contains(&relief)
                    && (0.0..=0.8).contains(&shadow))
            {
                return Err(LookError(format!(
                    "{}: flecks need period 4..=32 (a place of at least 4 of the 128 texels), share_percent 0..=50, ramp 0.005..=0.5, size 0.5..=2, size_power 0.5..=4, cluster 0..=2, cluster_period 2..=period, relief 0..=0.8, shadow 0..=0.8",
                    l.terrain
                )));
            }
            if file.looks[..i].iter().any(|o| o.terrain == l.terrain) {
                return Err(LookError(format!("{} appears twice", l.terrain)));
            }
        }
        if let Some(r) = &file.resource {
            let p = r.repeat;
            if !((1.0..=64.0).contains(&p.patch_cell_m)
                && (1.0..=64.0).contains(&p.vary_cell_m)
                && (0.0..=0.3).contains(&p.vary_amount))
            {
                return Err(LookError(format!(
                    "{}: repeat needs patch_cell_m and vary_cell_m 1..=64 and vary_amount 0..=0.3",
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
        if let Some(s) = &file.splat {
            validate_splat(s)?;
        }
        if let Some(t) = &file.tufts {
            t.validate()?;
        }
        Ok(Self {
            edge: e,
            looks: file.looks,
            resource: file.resource,
            splat: file.splat,
            tufts: file.tufts,
        })
    }

    /// The fill levels of the resource terrain type, if the file has them.
    pub fn resource(&self) -> Option<&ResourceLooks> {
        self.resource.as_ref()
    }

    /// The colour of the rock in the resource's ground (its `Flecks` colour), sRGB: the one source for
    /// everything else that shows the same ore.
    pub fn stone_color(&self) -> Option<[u8; 3]> {
        match self.get(&self.resource.as_ref()?.terrain)?.pattern {
            Pattern::Flecks { color, .. } => Some(color),
            _ => None,
        }
    }

    /// The terrain splat settings, if the file has them.
    pub fn splat(&self) -> Option<&SplatLook> {
        self.splat.as_ref()
    }

    /// The grass tuft settings, if the file has them (WP11.11j2).
    pub fn tufts(&self) -> Option<&TuftLook> {
        self.tufts.as_ref()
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

/// The stones of a `Flecks` tile at one texel.
#[derive(Clone, Copy, Debug)]
struct StoneTexel {
    /// How much of the texel is stone, `0..=1`.
    cover: f32,
    /// The side of the stone: 1 faces the light, -1 faces away.
    light: f32,
    /// How deep the texel's earth lies in the shade of a stone, `0..=1`.
    shade: f32,
}

/// The rise of a stone over four texels at which its side counts as fully lit or fully dark (a normalising
/// constant of the outline above; the strength of the light and dark is `relief` in the data).
const STONE_FULL_SLOPE: f32 = 0.35;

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
        let stones = self.stone_cover(seed, fleck_percent);
        let mut out = Vec::with_capacity((n * n * 4) as usize);
        for y in 0..n {
            for x in 0..n {
                let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
                let stone = stones.as_ref().map(|s| s[(y * n + x) as usize]);
                out.extend_from_slice(&self.texel(seed, u, v, stone));
                out.push(255);
            }
        }
        out
    }

    /// The stones of the tile (`Flecks` only) when `fleck_percent` of the look's share is drawn, a value per
    /// texel; `None` when nothing is.
    fn stone_cover(&self, seed: u32, fleck_percent: u32) -> Option<Vec<StoneTexel>> {
        let Pattern::Flecks {
            period,
            share_percent,
            ramp,
            size,
            size_power,
            cluster,
            cluster_period,
            ..
        } = self.pattern
        else {
            return None;
        };
        let share = share_percent / 100.0 * fleck_percent as f32 / 100.0;
        if share <= 0.0 {
            return None;
        }
        // One stone per place: its spot, its half size and the cosine and sine of its turn.
        let p = period as f32;
        let draw = |salt: u32, x: u32, y: u32| {
            (crate::terrain::hash(seed ^ salt, x, y) >> 8) as f32 / 16_777_216.0
        };
        let stones: Vec<[f32; 5]> = (0..period * period)
            .map(|i| {
                let (x, y) = (i % period, i / period);
                let px = x as f32 + 0.2 + 0.6 * draw(5, x, y);
                let py = y as f32 + 0.2 + 0.6 * draw(21, x, y);
                let patch = tile_noise(seed ^ 7, px / p, py / p, cluster_period) - 0.5;
                let half = size * draw(37, x, y).powf(size_power) + cluster * patch;
                let turn = std::f32::consts::PI * draw(53, x, y);
                [px, py, half, turn.cos(), turn.sin()]
            })
            .collect();
        // How far inside the nearest stone a texel lies (under 0: outside), in places.
        let n = TEXTURE_SIZE;
        let depth: Vec<f32> = (0..n * n)
            .map(|i| {
                let x = (i % n) as f32 / n as f32 * p;
                let y = (i / n) as f32 / n as f32 * p;
                let (cx, cy) = (x.floor() as i32, y.floor() as i32);
                let mut best = f32::NEG_INFINITY;
                for (sx, sy) in (-1..=1).flat_map(|j| (-1..=1).map(move |i| (cx + i, cy + j))) {
                    let (wx, wy) = (sx.rem_euclid(period as i32), sy.rem_euclid(period as i32));
                    let s = stones[(wy * period as i32 + wx) as usize];
                    let (dx, dy) = (x - s[0] - (sx - wx) as f32, y - s[1] - (sy - wy) as f32);
                    // A stretched six-sided outline, so a stone has flat faces and corners.
                    let a = ((s[3] * dx + s[4] * dy) * 0.8).abs();
                    let b = ((s[3] * dy - s[4] * dx) * 1.15).abs();
                    best = best.max(s[2] - 1.6 * a.max(0.5 * a + 0.87 * b));
                }
                best
            })
            .collect();
        let mut sorted = depth.clone();
        sorted.sort_by(f32::total_cmp);
        let at = (((1.0 - share) * sorted.len() as f32) as usize).min(sorted.len() - 1);
        let edge = sorted[at];
        // Half a stone at the edge itself, whole one `ramp / 2` inside it.
        let cover = |d: f32| (0.5 + (d - edge) / ramp).clamp(0.0, 1.0);
        // The light comes from up and left: the slope between the texels two steps to and from it.
        let mask = n - 1;
        let step = |x: u32, y: u32, d: u32| {
            depth[((y.wrapping_add(d) & mask) * n + (x.wrapping_add(d) & mask)) as usize]
        };
        Some(
            (0..n * n)
                .map(|i| {
                    let (x, y) = (i % n, i / n);
                    let to_light = step(x, y, 2_u32.wrapping_neg());
                    let from_light = step(x, y, 2);
                    let floor = edge - 0.3;
                    let slope = (from_light.max(floor) - to_light.max(floor)) / STONE_FULL_SLOPE;
                    let k = cover(depth[i as usize]);
                    StoneTexel {
                        cover: k,
                        light: slope.clamp(-1.0, 1.0),
                        shade: cover(to_light) * (1.0 - k),
                    }
                })
                .collect(),
        )
    }

    fn texel(&self, seed: u32, u: f32, v: f32, stone: Option<StoneTexel>) -> [u8; 3] {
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
            Pattern::Flecks {
                color: rock,
                relief,
                shadow,
                ..
            } => {
                if let Some(s) = stone {
                    for (ch, r) in color.iter_mut().zip(rock) {
                        *ch *= 1.0 - shadow * s.shade;
                        *ch += (f32::from(*r) * (1.0 + relief * s.light) - *ch) * s.cover;
                    }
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
    /// Shore line colour (linear) and strength.
    pub shore: [f32; 3],
    pub shore_amount: f32,
    /// The resource type's fill levels (WP7.1): the texture-array layer of the first level (the
    /// others follow it), the terrain type id whose cells they replace and the style bits of
    /// that type. `None` without a terrain layer or without `resource` in the looks.
    pub resource: Option<ResourceLayers>,
    /// Bitmask of the layers whose tile repeat the shader hides (the resource type and its levels), and how.
    /// 0 and `None` without a resource: every layer is then drawn as the plain tile.
    pub repeat_mask: u32,
    pub repeat: Option<GroundRepeat>,
}

/// Where the fill levels of the resource type are in the texture array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceLayers {
    /// The terrain type id of the resource (`ore`).
    pub type_id: u8,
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
            resource: None,
            repeat_mask: 0,
            repeat: None,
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
            first_layer,
            style: look.style_bits(),
            levels,
        })
    });
    // Bit i = layer i (the shader's masks hold 32 layers).
    let repeat_mask = resource.map_or(0, |r| {
        (u32::from(r.first_layer)..u32::from(r.first_layer) + u32::from(r.levels))
            .chain([u32::from(layer_of[usize::from(r.type_id)])])
            .filter(|&l| l < 32)
            .fold(0, |m, l| m | 1 << l)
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
        resource,
        repeat_mask,
        repeat: resource.and(looks.resource()).map(|r| r.repeat),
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
