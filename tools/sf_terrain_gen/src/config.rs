//! The generator's numbers, read from `assets/config/terrain_gen.ron` (compiled in, so a run does
//! not depend on the working directory) and range-checked when they load (PLAN §5 rule 6:
//! presentation data lives in RON).

use std::collections::BTreeSet;

use serde::Deserialize;

/// The shipped config file.
pub const CONFIG_RON: &str = include_str!("../../../assets/config/terrain_gen.ron");

/// The tile sides the generator may write (the engine's terrain tiles stay at or under 1024).
pub const SIDES: [u32; 4] = [128, 256, 512, 1024];

/// What a layer's pattern is made of; each kind has its own shaping in `layers.rs`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Kind {
    /// Blade clumps on soil, in patches.
    Grass,
    /// Voronoi plates with dark cracks and finer sub-cracks.
    Cracked,
    /// Puddles with a crisp shore between clods (no ruts: those are the track decal's).
    Mud,
    /// Pebbles on a gravel bed with a few larger stones.
    Pebbles,
}

/// One splat layer. Lengths are millimetres on the ground.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LayerCfg {
    /// The layer name the engine's splat config uses; the files are `<name>_albedo.png` and
    /// `<name>_nr.png`.
    pub name: String,
    pub kind: Kind,
    pub seed: u32,
    /// The albedo is graded onto this mean (sRGB) ...
    pub mean: [u8; 3],
    /// ... and this luma standard deviation (0..255 steps).
    pub contrast: u32,
    /// Colour of the low ground (soil, cracks, gravel bed) and of the raised features, before the
    /// grade; only their difference in hue and the pattern between them survive the grade.
    pub low: [u8; 3],
    pub high: [u8; 3],
    /// Colour the large patches lean toward, and how far (percent).
    pub patch: [u8; 3],
    pub patch_pct: u32,
    /// Size of the large patches.
    pub patch_mm: u32,
    /// Size of the main feature: grass clump, crack plate, puddle, pebble.
    pub feature_mm: u32,
    /// Size of the second feature: finer grass clumps, sub-crack plate, fine mud texture, large
    /// stone cell.
    pub feature2_mm: u32,
    /// Width of a line: grass blade, crack, rut.
    pub line_mm: u32,
    /// Share of the main features present (grass clumps, puddles) or of the large stone cells
    /// holding a stone, percent.
    pub density_pct: u32,
    /// Per-texel colour grain, steps before the grade.
    pub grain: u32,
    /// Height in the albedo alpha: lowest and highest value.
    pub height: (u8, u8),
    /// Height from the lowest to the highest point, millimetres, for the normal.
    pub relief_mm: u32,
    /// Roughness range in the normal map's blue channel, 0..=255 for 0..1.
    pub roughness: (u8, u8),
    /// The check mix: a share of the layer in one grass-family mix (percent; the layers add to 100).
    /// Not an engine input: 11.11j1 sets the shares per map. Only the mix check of the tests reads it.
    pub mix_pct: u32,
    /// Pebbles only: the three stone colours a pebble's tint is picked from by its cell (warm grey,
    /// cool grey, buff), sRGB before the grade. The tuft atlas's stone clusters use them too.
    #[serde(default)]
    pub tints: Vec<[u8; 3]>,
}

/// A named colour square on the contact sheet.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Swatch {
    pub name: String,
    pub rgb: [u8; 3],
}

/// Only used by the contact sheets, never by the engine.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PreviewCfg {
    /// Light direction (x = texel column, y = texel row, z = up), any length: a low sun.
    pub light: (i32, i32, i32),
    pub ambient_pct: u32,
    /// Screen pixels per metre of the two zoom panels.
    pub px_per_m: (u32, u32),
    /// Swatches next to the five layers: the grass type colour, the faction colours.
    pub swatches: Vec<Swatch>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Texels per tile side.
    pub side: u32,
    /// Ground covered by one tile, millimetres per side.
    pub tile_mm: u32,
    pub layers: Vec<LayerCfg>,
    pub preview: PreviewCfg,
}

impl Config {
    /// Parse and range-check a config.
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Config = ron::from_str(text).map_err(|e| e.to_string())?;
        c.validate()?;
        Ok(c)
    }

    /// The shipped config.
    ///
    /// # Panics
    /// When the shipped file does not parse or fails its checks (a test pins it).
    pub fn shipped() -> Self {
        Self::parse(CONFIG_RON).expect("assets/config/terrain_gen.ron")
    }

    /// Millimetres of one texel, times 10.
    pub fn texel_mm10(&self) -> i64 {
        i64::from(self.tile_mm) * 10 / i64::from(self.side)
    }

    fn validate(&self) -> Result<(), String> {
        if !SIDES.contains(&self.side) {
            return Err(format!("side {} not one of {SIDES:?}", self.side));
        }
        if !(1000..=16000).contains(&self.tile_mm) {
            return Err(format!("tile_mm {} not in 1000..=16000", self.tile_mm));
        }
        // Two texels at the finest side: anything smaller aliases.
        let texel_mm = self.tile_mm / self.side;
        let mut names = BTreeSet::new();
        let mut seeds = BTreeSet::new();
        let mut mix = 0;
        for l in &self.layers {
            let n = &l.name;
            if n.is_empty() || !n.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                return Err(format!("layer {n:?}: name must be lower case and _"));
            }
            if !names.insert(n.clone()) || !seeds.insert(l.seed) {
                return Err(format!("layer {n}: name or seed twice"));
            }
            for (what, mm) in [
                ("patch_mm", l.patch_mm),
                ("feature_mm", l.feature_mm),
                ("feature2_mm", l.feature2_mm),
            ] {
                if mm < 2 * texel_mm.max(1) || mm > self.tile_mm / 2 {
                    return Err(format!("layer {n}: {what} {mm} out of range"));
                }
            }
            if l.line_mm == 0 || l.line_mm > l.feature_mm {
                return Err(format!("layer {n}: line_mm not in 1..=feature_mm"));
            }
            if !(1..=60).contains(&l.contrast)
                || l.patch_pct > 100
                || l.density_pct > 100
                || l.grain > 40
            {
                return Err(format!("layer {n}: a value is out of range"));
            }
            if l.height.0 >= l.height.1 || l.roughness.0 > l.roughness.1 {
                return Err(format!("layer {n}: height or roughness range reversed"));
            }
            if !(1..=200).contains(&l.relief_mm) {
                return Err(format!("layer {n}: relief_mm not in 1..=200"));
            }
            let want_tints = if l.kind == Kind::Pebbles { 3 } else { 0 };
            if l.tints.len() != want_tints {
                return Err(format!("layer {n}: {want_tints} tints wanted"));
            }
            mix += l.mix_pct;
        }
        if self.layers.is_empty() || mix != 100 {
            return Err(format!("mix_pct of the layers adds to {mix}, not 100"));
        }
        let p = &self.preview;
        if p.ambient_pct > 100 || p.light.2 <= 0 {
            return Err("preview: ambient_pct above 100 or the light below the horizon".into());
        }
        for ppm in [p.px_per_m.0, p.px_per_m.1] {
            let tile_px = u64::from(ppm) * u64::from(self.tile_mm) / 1000;
            if tile_px == 0 || u64::from(self.side) % tile_px != 0 {
                return Err(format!(
                    "preview: {ppm} px/m does not divide the {} texel tile",
                    self.side
                ));
            }
        }
        Ok(())
    }
}
