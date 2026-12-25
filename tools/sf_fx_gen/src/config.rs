//! The generator's numbers, read from `assets/config/fx_gen.ron` (compiled in, so a run does not
//! depend on the working directory) and range-checked when they load (PLAN §5 rule 6: presentation
//! data lives in RON).

use std::collections::BTreeSet;

use serde::Deserialize;

/// The shipped config file.
pub const CONFIG_RON: &str = include_str!("../../../assets/config/fx_gen.ron");

/// Largest image either output kind may have, in texels per side.
pub const MAX_SIDE: u32 = 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum DecalKind {
    Apron,
    Scorch,
    Crater,
    Track,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum FlipKind {
    Smoke,
    Dust,
    Burst,
}

/// Colours of the decals (sRGB), muted and earthy.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub apron_dry: [u8; 3],
    pub apron_mud: [u8; 3],
    pub scorch_core: [u8; 3],
    pub scorch_edge: [u8; 3],
    pub crater_floor: [u8; 3],
    pub crater_slope: [u8; 3],
    pub crater_rim: [u8; 3],
    pub crater_ejecta: [u8; 3],
    pub track_dark: [u8; 3],
    pub track_ridge: [u8; 3],
    /// Colour of atlas texels no entry covers (alpha 0), so that mips never blend with black.
    pub atlas_bleed: [u8; 3],
}

/// One decal of the atlas. Percent fields are of the entry's half size.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DecalCfg {
    pub name: String,
    pub kind: DecalKind,
    /// Width and height in texels.
    pub size_px: (u32, u32),
    /// The size the decal covers on the ground, in millimetres.
    pub world_mm: (u32, u32),
    pub seed: u32,
    /// Outer extent of the shape (track: distance of a track band's centre from the strip centre).
    pub radius_pct: u32,
    /// Largest outward or inward move of the edge by noise.
    pub irregularity_pct: u32,
    /// Width of the soft edge.
    pub softness_pct: u32,
    /// Size of one noise feature in texels.
    pub noise_px: u32,
    pub octaves: u32,
    /// Highest alpha, 0..=255.
    pub peak_alpha: u32,
    /// Track only: half width of one band, and the cross bars per tile.
    #[serde(default)]
    pub band_pct: u32,
    #[serde(default)]
    pub bars: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DecalsCfg {
    pub file: String,
    pub atlas_size: u32,
    /// Texels kept free (and bled) around every entry.
    pub padding: u32,
    pub palette: Palette,
    pub entries: Vec<DecalCfg>,
    /// The normal atlas next to the colour atlas (WP11.12r).
    pub normals: NormalsCfg,
}

/// The decal normal atlas (WP11.12r): same size and rectangles as the colour atlas, RG = normal x
/// and y in the decal's frame (x = texel column, y = texel row), B = 255, A = the colour atlas's
/// alpha. Only the craters and the track strip have relief; everything else is flat.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NormalsCfg {
    pub file: String,
    /// Depth of a track rut where the band is fully covered, millimetres.
    pub track_depth_mm: u32,
    /// Height of a cross bar (tread ridge) above the rut floor, millimetres.
    pub track_ridge_mm: u32,
    /// Depth of a crater's bowl and height of its rim, per mille of the crater's diameter.
    pub crater_depth_permille: u32,
    pub crater_rim_permille: u32,
}

/// One flipbook. Percent fields are of half the frame size unless said otherwise.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FlipbookCfg {
    pub name: String,
    pub kind: FlipKind,
    pub file: String,
    pub frame_px: u32,
    /// Columns and rows of the sheet.
    pub grid: (u32, u32),
    pub frames: u32,
    /// Time one frame is shown, for the engine (milliseconds).
    pub frame_ms: u32,
    pub world_mm: (u32, u32),
    pub seed: u32,
    pub noise_px: u32,
    pub octaves: u32,
    pub radius_start_pct: u32,
    pub radius_end_pct: u32,
    /// Width of the cloud against its height, 100 = round.
    pub aspect_pct: u32,
    /// Centre height at the first and the last frame (positive = down in the picture).
    pub center_y_start_pct: i32,
    pub center_y_end_pct: i32,
    pub irregularity_pct: u32,
    pub softness_pct: u32,
    /// Share of the density that does not depend on the texture noise.
    pub core_pct: u32,
    /// The texture noise below `tex_lo_pct` counts as 0 and above `tex_hi_pct` as 1.
    pub tex_lo_pct: u32,
    pub tex_hi_pct: u32,
    /// Lattice cells per frame the noise drifts up, and the time axis advances.
    pub flow_pct: u32,
    pub evolve_pct: u32,
    /// Strength of the baked normal.
    pub bump_pct: u32,
    pub peak_alpha: u32,
    /// Share of the life spent fading in and out.
    pub fade_in_pct: u32,
    pub fade_out_pct: u32,
    /// Largest mean change of alpha between neighbouring frames, in 1/255 (checked by a test).
    pub max_frame_delta: u32,
}

/// Which shells a relief crater is of.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum CraterClass {
    Small,
    Medium,
    Large,
}

/// One relief crater (WP11.20c). Percent fields are of the radius of its rim.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CraterCfg {
    pub name: String,
    pub class: CraterClass,
    pub seed: u32,
    /// Depth of the bowl and mean height of the rim.
    pub depth_pct: u32,
    pub rim_pct: u32,
    /// How far the outline wanders in and out.
    pub ragged_pct: u32,
    /// Sprays of thrown earth, and lumps of it.
    pub streaks: u32,
    pub clods: u32,
}

/// The atlas of relief craters: normal, height and cover, no colour.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CratersCfg {
    pub file: String,
    pub cell_px: u32,
    pub padding: u32,
    pub columns: u32,
    /// Half the side of a picture, percent of the radius of the rim: the room for what is thrown out.
    pub spread_pct: u32,
    /// The range of the height channel under and over the ground, percent of half the side of a picture.
    pub low_pct: u32,
    pub high_pct: u32,
    pub entries: Vec<CraterCfg>,
}

impl CratersCfg {
    fn validate(&self) -> Result<(), String> {
        let rows = (self.entries.len() as u32).div_ceil(self.columns.max(1));
        if !(32..=512).contains(&self.cell_px)
            || self.columns == 0
            || self.columns * self.cell_px > MAX_SIDE
            || rows * self.cell_px > MAX_SIDE
            || !(1..=16).contains(&self.padding)
        {
            return Err("craters: the atlas is out of range".into());
        }
        if !(130..=400).contains(&self.spread_pct)
            || !(1..=100).contains(&self.low_pct)
            || !(1..=100).contains(&self.high_pct)
        {
            return Err("craters: spread or height range out of range".into());
        }
        for class in [CraterClass::Small, CraterClass::Medium, CraterClass::Large] {
            if !self.entries.iter().any(|e| e.class == class) {
                return Err(format!("craters: none of class {class:?}"));
            }
        }
        let mut names = BTreeSet::new();
        for e in &self.entries {
            if !names.insert(&e.name) {
                return Err(format!("crater {} twice", e.name));
            }
            if !(5..=80).contains(&e.depth_pct)
                || e.rim_pct > e.depth_pct
                || e.ragged_pct > 40
                || e.streaks > 32
                || e.clods > 400
                // The deepest point must fit the height channel.
                || e.depth_pct * 100 > self.low_pct * self.spread_pct
            {
                return Err(format!("crater {}: a value is out of range", e.name));
            }
        }
        Ok(())
    }
}

/// What a sprite of the atlas shows (WP11.12s).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum SpriteKind {
    Dot,
    Fireball,
    Flame,
    Earth,
    Wisp,
    Dust,
    Chunk,
    Spark,
    Ember,
    MuzzleRifle,
    MuzzleMachineGun,
    MuzzleCannon,
}

impl SpriteKind {
    /// True when the frames are moments of one thing, not variants to choose from.
    pub fn is_book(self) -> bool {
        matches!(
            self,
            Self::Fireball | Self::Flame | Self::Earth | Self::Wisp | Self::Dust
        )
    }

    /// True when it is looked through in slices: it needs `thick_pct`, or nothing is drawn.
    pub fn is_cloud(self) -> bool {
        matches!(self, Self::Fireball | Self::Earth | Self::Wisp | Self::Dust)
    }
}

/// How the engine may turn a sprite.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Turn {
    /// Any way.
    Free,
    /// It stands up; only mirrored left and right.
    Upright,
    /// Its +x lies along a direction on the screen (the barrel, the velocity).
    Along,
}

/// One entry of the sprite atlas.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SpriteCfg {
    pub name: String,
    pub kind: SpriteKind,
    /// The first cell (column, row), the cells of one frame, and the frames beside each other.
    pub cell: (u32, u32),
    pub span: (u32, u32),
    pub columns: u32,
    pub frames: u32,
    /// Time a frame is shown, milliseconds; 0 = the frames are variants, not moments.
    pub frame_ms: u32,
    #[serde(default)]
    pub loops: bool,
    /// The size of a frame inside its gutter, millimetres.
    pub world_mm: (u32, u32),
    /// The point of the frame that lies on the place of the effect, percent from the left and from the top.
    pub pivot_pct: (u32, u32),
    pub turn: Turn,
    /// True when sun and sky light it; false when it gives light itself.
    pub lit: bool,
    pub seed: u32,
    /// The colour of its matter (sRGB): soot, soil, smoke.
    pub colour: [u8; 3],
    /// How thick a cloud is, percent.
    #[serde(default)]
    pub thick_pct: u32,
}

impl SpriteCfg {
    pub fn thick(&self) -> f64 {
        f64::from(self.thick_pct) / 100.0
    }
}

/// The sprite atlas: premultiplied light, see `sprites`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SpritesCfg {
    pub file: String,
    pub size: (u32, u32),
    pub cell_px: u32,
    /// Clear texels inside every side of a frame; at least 4, which keeps two mip levels clean of the neighbours.
    pub gutter: u32,
    pub entries: Vec<SpriteCfg>,
}

/// Largest sprite atlas, in texels.
pub const MAX_SPRITES: (u32, u32) = (2048, 1024);

impl SpritesCfg {
    fn validate(&self) -> Result<(), String> {
        let (w, h) = self.size;
        if w > MAX_SPRITES.0
            || h > MAX_SPRITES.1
            || !(32..=512).contains(&self.cell_px)
            || w % self.cell_px != 0
            || h % self.cell_px != 0
            || !(4..=8).contains(&self.gutter)
        {
            return Err("sprites: the atlas is out of range".into());
        }
        let (cols, rows) = (w / self.cell_px, h / self.cell_px);
        let mut taken = BTreeSet::new();
        let mut names = BTreeSet::new();
        for e in &self.entries {
            let n = &e.name;
            if !names.insert(n) {
                return Err(format!("sprite {n} twice"));
            }
            if !(1..=64).contains(&e.frames)
                || !(1..=64).contains(&e.columns)
                || !(1..=4).contains(&e.span.0)
                || !(1..=4).contains(&e.span.1)
                || !(1..=20_000).contains(&e.world_mm.0)
                || !(1..=20_000).contains(&e.world_mm.1)
                || e.pivot_pct.0 > 100
                || e.pivot_pct.1 > 100
                || e.frame_ms > 1000
                || e.thick_pct > 5000
            {
                return Err(format!("sprite {n}: a value is out of range"));
            }
            let book = e.kind.is_book();
            if book != (e.frame_ms > 0) || (book && e.frames < 2) || (e.loops && !book) {
                return Err(format!(
                    "sprite {n}: frames, frame_ms and kind do not agree"
                ));
            }
            if e.kind.is_cloud() && e.thick_pct == 0 {
                return Err(format!("sprite {n}: a cloud needs thick_pct"));
            }
            for i in 0..e.frames {
                let x = e.cell.0 + i % e.columns * e.span.0;
                let y = e.cell.1 + i / e.columns * e.span.1;
                for c in 0..e.span.0 * e.span.1 {
                    let at = (x + c % e.span.0, y + c / e.span.0);
                    if at.0 >= cols || at.1 >= rows {
                        return Err(format!("sprite {n}: outside the atlas"));
                    }
                    if !taken.insert(at) {
                        return Err(format!("sprite {n}: a cell is taken"));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Only used by the preview pictures, never by the engine.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PreviewCfg {
    pub ground: [u8; 3],
    pub sky: [u8; 3],
    /// Light direction (x right, y up, z toward the viewer), any length.
    pub light: (i32, i32, i32),
    pub ambient_pct: u32,
    pub smoke_tint: [u8; 3],
    pub dust_tint: [u8; 3],
    pub burst_hot: [u8; 3],
    pub burst_cold: [u8; 3],
    /// Every n-th flipbook frame goes on the contact sheet, at this size per frame.
    pub frame_step: u32,
    pub frame_view_px: u32,
    /// Placement of decals on the contact sheet scene: (entry name, x, y, repeats down).
    pub scene: Vec<(String, i32, i32, u32)>,
    pub scene_size: (u32, u32),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub decals: DecalsCfg,
    pub craters: CratersCfg,
    pub sprites: SpritesCfg,
    pub flipbooks: Vec<FlipbookCfg>,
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
        Self::parse(CONFIG_RON).expect("assets/config/fx_gen.ron")
    }

    fn validate(&self) -> Result<(), String> {
        let d = &self.decals;
        if !(64..=MAX_SIDE).contains(&d.atlas_size) {
            return Err(format!(
                "atlas_size {} not in 64..={MAX_SIDE}",
                d.atlas_size
            ));
        }
        if d.padding > 16 {
            return Err("padding above 16".into());
        }
        let nm = &d.normals;
        if nm.file == d.file
            || nm.track_depth_mm == 0
            || nm.track_depth_mm > 300
            || nm.track_ridge_mm > nm.track_depth_mm
            || nm.crater_depth_permille == 0
            || nm.crater_depth_permille > 200
            || nm.crater_rim_permille > nm.crater_depth_permille
        {
            return Err("normals: a value is out of range".into());
        }
        let mut names = BTreeSet::new();
        for e in &d.entries {
            let n = &e.name;
            if !names.insert(n.clone()) {
                return Err(format!("decal {n} twice"));
            }
            let (w, h) = e.size_px;
            if !(16..=d.atlas_size).contains(&w) || !(16..=d.atlas_size).contains(&h) {
                return Err(format!("decal {n}: size {w}x{h} out of range"));
            }
            if e.world_mm.0 == 0 || e.world_mm.1 == 0 || e.world_mm.0 > 100_000 {
                return Err(format!("decal {n}: world_mm out of range"));
            }
            if !(4..=256).contains(&e.noise_px) || !(1..=6).contains(&e.octaves) {
                return Err(format!("decal {n}: noise_px or octaves out of range"));
            }
            if e.peak_alpha == 0 || e.peak_alpha > 255 {
                return Err(format!("decal {n}: peak_alpha not in 1..=255"));
            }
            if e.softness_pct == 0 || e.softness_pct > 60 {
                return Err(format!("decal {n}: softness_pct not in 1..=60"));
            }
            // The shape must stay off the entry's border so that entries do not bleed.
            let reach = if e.kind == DecalKind::Track {
                e.radius_pct + e.band_pct
            } else {
                e.radius_pct
            };
            if e.irregularity_pct > 40 || reach + e.irregularity_pct > 97 {
                return Err(format!("decal {n}: shape reaches the border"));
            }
            if e.kind == DecalKind::Track {
                if e.band_pct == 0 || e.bars == 0 || e.bars > 64 {
                    return Err(format!("decal {n}: band_pct or bars out of range"));
                }
                // The cross bars must close the loop along v: a whole number of bar periods per
                // strip, each at least 4 texels long (shorter bars alias in the first mip).
                if e.size_px.1 % e.bars != 0 || e.size_px.1 / e.bars < 4 {
                    return Err(format!(
                        "decal {n}: bars must divide the height into periods of >= 4 texels to tile"
                    ));
                }
                if e.size_px.1 % e.noise_px != 0 {
                    return Err(format!(
                        "decal {n}: height must be a multiple of noise_px to tile"
                    ));
                }
            } else if e.size_px.0 != e.size_px.1 {
                return Err(format!("decal {n}: not square"));
            }
        }
        self.craters.validate()?;
        let mut files = BTreeSet::new();
        files.insert(d.file.clone());
        files.insert(nm.file.clone());
        if !files.insert(self.craters.file.clone()) {
            return Err("craters: file twice".into());
        }
        self.sprites.validate()?;
        if !files.insert(self.sprites.file.clone()) {
            return Err("sprites: file twice".into());
        }
        for f in &self.flipbooks {
            let n = &f.name;
            if !names.insert(n.clone()) || !files.insert(f.file.clone()) {
                return Err(format!("flipbook {n}: name or file twice"));
            }
            if !(16..=MAX_SIDE).contains(&f.frame_px)
                || f.grid.0 == 0
                || f.grid.1 == 0
                || f.frame_px * f.grid.0 > MAX_SIDE
                || f.frame_px * f.grid.1 > MAX_SIDE
            {
                return Err(format!("flipbook {n}: sheet larger than {MAX_SIDE}"));
            }
            if f.frames < 2 || f.frames > f.grid.0 * f.grid.1 {
                return Err(format!("flipbook {n}: frames not in 2..=grid cells"));
            }
            if !(4..=256).contains(&f.noise_px) || !(1..=6).contains(&f.octaves) {
                return Err(format!("flipbook {n}: noise_px or octaves out of range"));
            }
            if f.radius_start_pct == 0 || f.radius_end_pct == 0 {
                return Err(format!("flipbook {n}: zero radius"));
            }
            if !(25..=400).contains(&f.aspect_pct)
                || f.irregularity_pct > 60
                || f.softness_pct == 0
                || f.softness_pct > 100
                || f.core_pct > 100
                || f.tex_lo_pct >= f.tex_hi_pct
                || f.tex_hi_pct > 100
                || f.fade_in_pct > 100
                || f.fade_out_pct > 100
                || f.peak_alpha == 0
                || f.peak_alpha > 255
                || f.frame_ms == 0
                || f.world_mm.0 == 0
                || f.world_mm.1 == 0
                || f.flow_pct > 400
                || f.evolve_pct > 400
                || f.bump_pct > 1000
                || f.center_y_start_pct.abs() > 100
                || f.center_y_end_pct.abs() > 100
            {
                return Err(format!("flipbook {n}: a value is out of range"));
            }
        }
        let p = &self.preview;
        if p.frame_step == 0 || !(16..=256).contains(&p.frame_view_px) || p.ambient_pct > 100 {
            return Err("preview: frame_step, frame_view_px or ambient_pct out of range".into());
        }
        if p.scene_size.0 > 2048 || p.scene_size.1 > 2048 {
            return Err("preview: scene larger than 2048".into());
        }
        for (name, _, _, _) in &p.scene {
            if !d.entries.iter().any(|e| &e.name == name) {
                return Err(format!("preview scene: no decal {name}"));
            }
        }
        Ok(())
    }
}
