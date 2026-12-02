//! Photo terrain tiles (WP11.10-0, a spike behind a dev switch): PNG tiles for some terrain types,
//! drawn instead of the generated 128 x 128 look. The numbers live in
//! `assets/config/terrain_photo.ron`; the tiles are made by `tools/terrain/build_tiles.py`.
//!
//! Every tile has the same side. They go into a second texture array of the terrain pipeline (full
//! mip chain, averaged in linear light by [`BaseTexture::mip_chain`], so the base sample falls to the
//! tile's mean, which the build script grades onto the type's colour of `terrain_look.ron`; the step 1 sample
//! has 7 times larger texels on screen, reaches that mean later and so keeps modulating at the far zoom). A type
//! without a tile keeps its generated look. With no set loaded the shader does exactly what it did
//! before.

use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

use crate::texture::BaseTexture;

/// The shipped file, relative to the asset root.
pub const PHOTO_CONFIG_PATH: &str = "config/terrain_photo.ron";

/// The most terrain layers (types plus ore levels) the shader maps to a tile.
pub const MAX_LAYERS: usize = 16;

/// How the repeat of a tile is hidden (steps 1 to 3 of the plan, all built).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct RepeatFix {
    /// Step 1: a second sample of the same tile at `far_scale` times the frequency (below 1 = larger
    /// features), whose difference from the tile mean modulates the colour. 0 amount = off.
    pub far_scale: f32,
    pub far_amount: f32,
    /// Step 2: low-frequency value noise, one lattice point per `vary_cell_m` metres, scaling the
    /// colour by up to plus or minus `vary_amount`. 0 amount = off.
    pub vary_cell_m: f32,
    pub vary_amount: f32,
    /// Step 3: the tile is sampled at random offsets that change over one lattice point of slow noise per
    /// `patch_cell_m` metres, two neighbours blended where they change. 0 = off.
    pub patch_cell_m: f32,
}

/// One entry of the file.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PhotoTileSpec {
    /// The terrain type's name.
    pub terrain: String,
    /// PNG path relative to the asset root.
    pub file: String,
    /// World size of one repeat of the tile in metres.
    pub tile_m: f32,
    /// For the resource type (ore): the fill level (0 = empty) this tile is drawn at, as
    /// `terrain_look.ron` `resource` numbers them. No level = the type's one tile.
    #[serde(default)]
    pub level: Option<u8>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PhotoConfig {
    pub repeat: RepeatFix,
    pub tiles: Vec<PhotoTileSpec>,
}

/// A loaded tile.
#[derive(Clone, Debug)]
pub struct PhotoTile {
    pub terrain: String,
    pub level: Option<u8>,
    pub tile_m: f32,
    pub texture: Arc<BaseTexture>,
}

/// The tiles and the repeat fix, ready for the GPU.
#[derive(Clone, Debug)]
pub struct PhotoSet {
    pub repeat: RepeatFix,
    pub tiles: Vec<PhotoTile>,
    /// Side of every tile in texels.
    pub side: u32,
}

impl PhotoConfig {
    /// Parse and check: at least one tile, unique (terrain, level) pairs, positive sizes, amounts in
    /// `0..=1`, and the levels of a type a full run `0..k` (no gaps). Whether the levelled type is the
    /// resource type and `k` its level count is only known with `terrain_look.ron`; [`check_levels`]
    /// checks that where the terrain is built.
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let c: PhotoConfig = ron::from_str(text).map_err(|e| e.to_string())?;
        if c.tiles.is_empty() {
            return Err("no tiles".into());
        }
        for (i, t) in c.tiles.iter().enumerate() {
            if c.tiles[..i]
                .iter()
                .any(|o| o.terrain == t.terrain && o.level == t.level)
            {
                let level = t.level.map_or(String::new(), |n| format!(" at level {n}"));
                return Err(format!("{}{level} appears twice", t.terrain));
            }
            if !(t.tile_m.is_finite() && t.tile_m > 0.0) {
                return Err(format!("{}: tile_m must be positive", t.terrain));
            }
            if t.file.contains("..") || Path::new(&t.file).is_absolute() {
                return Err(format!(
                    "{}: file must stay inside the asset root",
                    t.terrain
                ));
            }
        }
        for t in &c.tiles {
            let count = c
                .tiles
                .iter()
                .filter(|o| o.terrain == t.terrain && o.level.is_some())
                .count();
            if let Some(n) = t.level
                && usize::from(n) >= count
            {
                return Err(format!(
                    "{}: levels must run from 0 without gaps (level {n} of {count})",
                    t.terrain
                ));
            }
        }
        let r = c.repeat;
        let unit = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        if !unit(r.far_amount) || !unit(r.vary_amount) {
            return Err("repeat amounts must be in 0..=1".into());
        }
        if !(r.far_scale.is_finite() && r.far_scale > 0.0 && r.far_scale <= 1.0) {
            return Err("far_scale must be in (0, 1]".into());
        }
        if !(r.patch_cell_m.is_finite() && r.patch_cell_m >= 0.0) {
            return Err("patch_cell_m must be 0 (off) or positive".into());
        }
        if !(r.vary_cell_m.is_finite() && r.vary_cell_m > 0.0) {
            return Err("vary_cell_m must be positive".into());
        }
        Ok(c)
    }
}

/// Checks the levelled tiles against the resource type of `terrain_look.ron`: only the type
/// `resource` may have levelled tiles, and if it has any it has one for every level `0..levels`.
/// With no resource type (`None`) no tile may have a level.
pub fn check_levels<'a>(
    tiles: impl IntoIterator<Item = (&'a str, Option<u8>)>,
    resource: Option<(&str, u8)>,
) -> Result<(), String> {
    let mut seen = [false; 256];
    for (terrain, level) in tiles {
        let Some(n) = level else { continue };
        match resource {
            Some((name, _)) if name != terrain => {
                return Err(format!(
                    "{terrain} has a level tile but has no fill levels (only {name} has)"
                ));
            }
            None => {
                return Err(format!(
                    "{terrain} has a level tile but no type has fill levels"
                ));
            }
            Some((_, levels)) if n >= levels => {
                return Err(format!(
                    "{terrain}: level {n} is not below the {levels} fill levels"
                ));
            }
            Some(_) => seen[usize::from(n)] = true,
        }
    }
    let have = seen.iter().filter(|&&b| b).count();
    if let Some((name, levels)) = resource
        && have != 0
        && have != usize::from(levels)
    {
        return Err(format!(
            "{name}: {have} of {levels} fill levels have a tile (a field may not mix photo and generated)"
        ));
    }
    Ok(())
}

impl PhotoSet {
    /// [`check_levels`] on this set's tiles.
    pub fn check_levels(&self, resource: Option<(&str, u8)>) -> Result<(), String> {
        check_levels(
            self.tiles.iter().map(|t| (t.terrain.as_str(), t.level)),
            resource,
        )
    }

    /// Reads `config/terrain_photo.ron` and its PNGs below `asset_root`.
    pub fn load(asset_root: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(asset_root.join(PHOTO_CONFIG_PATH))
            .map_err(|e| format!("{PHOTO_CONFIG_PATH}: {e}"))?;
        Self::from_config(&PhotoConfig::from_ron(&text)?, |file| {
            std::fs::read(asset_root.join(file)).map_err(|e| format!("{file}: {e}"))
        })
    }

    /// Builds the set from a checked config, reading each file through `read`.
    pub fn from_config(
        config: &PhotoConfig,
        read: impl Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        if config.tiles.len() > MAX_LAYERS {
            return Err(format!("more than {MAX_LAYERS} tiles"));
        }
        let mut tiles = Vec::new();
        let mut side = 0;
        for spec in &config.tiles {
            let bytes = read(&spec.file)?;
            let tex = BaseTexture::decode(&bytes, Some("image/png"))
                .map_err(|e| format!("{}: {e}", spec.file))?;
            if tex.width() != tex.height() || !tex.width().is_power_of_two() {
                return Err(format!(
                    "{}: tiles must be square, a power of two",
                    spec.file
                ));
            }
            if side != 0 && side != tex.width() {
                return Err(format!("{}: all tiles must have the same side", spec.file));
            }
            side = tex.width();
            tiles.push(PhotoTile {
                terrain: spec.terrain.clone(),
                level: spec.level,
                tile_m: spec.tile_m,
                texture: Arc::new(tex),
            });
        }
        Ok(Self {
            repeat: config.repeat,
            tiles,
            side,
        })
    }

    /// The tile of a terrain type, if it has one (the one without a fill level).
    pub fn tile_of(&self, terrain: &str) -> Option<usize> {
        self.tile_of_level(terrain, None)
    }

    /// The tile of a terrain type at a fill level (`None` = the type's own tile).
    pub fn tile_of_level(&self, terrain: &str, level: Option<u8>) -> Option<usize> {
        self.tiles
            .iter()
            .position(|t| t.terrain == terrain && t.level == level)
    }

    /// The tile a cell of the type draws without any ore state: its own tile, or, for the resource
    /// type, the tile of its highest fill level (the generated ore look is the full one).
    pub fn plain_tile_of(&self, terrain: &str) -> Option<usize> {
        self.tile_of(terrain).or_else(|| {
            let top = self
                .tiles
                .iter()
                .filter(|t| t.terrain == terrain)
                .filter_map(|t| t.level)
                .max()?;
            self.tile_of_level(terrain, Some(top))
        })
    }

    /// Mean colour (sRGB bytes) of tile `i`, as the minimap test compares it.
    pub fn mean_of(&self, i: usize) -> [f32; 3] {
        let px = self.tiles[i].texture.rgba();
        let mut sum = [0_f64; 3];
        for p in px.chunks_exact(4) {
            for c in 0..3 {
                sum[c] += f64::from(p[c]);
            }
        }
        let n = (px.len() / 4) as f64;
        sum.map(|s| (s / n) as f32)
    }

    /// GPU bytes of the tiles with their mips.
    pub fn gpu_bytes(&self) -> u64 {
        self.tiles.iter().map(|t| t.texture.gpu_bytes()).sum()
    }
}
