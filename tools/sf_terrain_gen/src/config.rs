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
    /// Trodden, crumbly soil: drawn by the `soil` ground of the config (ore.rs), graded onto this layer's numbers.
    Soil,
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

/// What a tuft cell holds.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum TuftKind {
    /// Green blades (some dry ones when `dry_pct` > 0: the mixed cell).
    Grass,
    /// Straw-coloured blades.
    Dry,
    /// A small cluster of stones.
    Stones,
}

/// One cell of the tuft atlas (WP11.12r r2). Lengths on the ground are millimetres.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TuftCellCfg {
    pub name: String,
    pub kind: TuftKind,
    pub seed: u32,
    /// The card's size in the world, width x height, millimetres (the inner rect of the cell).
    pub world_mm: (u32, u32),
    /// Blades or stones in the cell.
    pub count: u32,
    /// Grass: blade height range; stones: stone width range; millimetres.
    pub size_mm: (u32, u32),
    /// Grass: blade width at the root, texels (the tip is a point); stones: height as a percent of
    /// the width.
    pub width: (u32, u32),
    /// How far the roots (or stones) spread from the middle, percent of the half width.
    pub spread_pct: u32,
    /// Grass: the largest lean of a blade tip, percent of its height (0 for stones).
    pub lean_pct: u32,
    /// Grass: share of the blades in the dry colour (the mixed cell), percent.
    pub dry_pct: u32,
}

/// The tuft atlas (WP11.12r r2): cards the engine package 11.11j2 scatters over grass.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TuftsCfg {
    /// Atlas size, texels (columns x rows of `cell` texels).
    pub size: (u32, u32),
    /// Side of a square cell, texels.
    pub cell: u32,
    /// Clear texels inside each cell's edge (so bilinear and mip taps do not reach a neighbour).
    pub border: u32,
    /// How much lighter than the ground's tile mean the blades are, percent of luma (tips catch
    /// the light).
    pub lift_pct: u32,
    pub cells: Vec<TuftCellCfg>,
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

/// One size class of the ore's stones (WP11.11j4a).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct StoneClass {
    /// How many are placed on the tile (fewer when they do not find a place in 12 tries each).
    pub count: u32,
    /// Smallest and largest radius (small ones are more common), and height in percent of the radius.
    pub radius_mm: (u32, u32),
    pub height_pct: u32,
    /// How far inside a strand (percent of the noise's range over the strand's rim) it keeps; 0 = anywhere in it.
    pub heart_pct: u32,
    /// Share of the tries outside its strand that still place a stone, percent.
    pub bed_pct: u32,
    /// Shift along the ore's colour ramp, percent (small stones darker).
    pub tone_pct: i32,
    /// The range of ranks its stones draw from, percent: a class with low ranks is the last to go at an edge.
    #[serde(default = "all_ranks")]
    pub rank_pct: (u32, u32),
    /// How far the top may lean, percent of the height over the radius.
    #[serde(default = "ore_tilt")]
    pub tilt_pct: u32,
    /// Share of its stones in the colours of `grey_ramp`, percent.
    #[serde(default)]
    pub grey_pct: u32,
}

fn all_ranks() -> (u32, u32) {
    (0, 100)
}

fn ore_tilt() -> u32 {
    38
}

fn ore_sink() -> u32 {
    16
}

fn ore_floor() -> (u32, u32) {
    (30, 12)
}

/// Pressed spots in a ground: the hint of a boot (a sole and a heel), at any place and turn.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PrintsCfg {
    pub count: u32,
    pub depth_mm: u32,
}

/// Thin roots lying on a ground.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RootsCfg {
    pub count: u32,
    pub length_mm: u32,
    pub width_mm: u32,
    pub color: [u8; 3],
}

/// What a ground is graded onto after it is drawn, like a layer: mean colour and luma standard deviation.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GradeCfg {
    pub mean: [u8; 3],
    pub contrast: u32,
}

/// A ground of stones on a crust (WP11.11j4a, `ore.rs`): the ore, and since WP11.18c3 the road, the rock and the
/// trodden soil.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GroundCfg {
    pub name: String,
    pub seed: u32,
    /// Orange stone from rust to a fresh face, and the crust from dark to light (sRGB, mixed in linear light).
    pub stone_ramp: Vec<[u8; 3]>,
    pub crust_ramp: Vec<[u8; 3]>,
    /// Ore dust on the bare crust, and its largest share, percent.
    pub dust: [u8; 3],
    pub dust_pct: u32,
    /// The strands the stones lie in: noise cells across the tile (coarse, fine), how far it is bent and the
    /// share of the tile inside a strand, percent; how much higher a strand lies.
    pub strand_cells: (u32, u32),
    pub strand_bend_pct: u32,
    pub strand_pct: u32,
    pub ridge_mm: u32,
    /// Largest class first.
    pub stones: Vec<StoneClass>,
    /// Stones of bare crust inside a strand, and orange stones among those in the bed, percent.
    pub crust_stone_pct: u32,
    pub bed_ore_pct: u32,
    /// How much longer than round a stone may be, percent.
    pub stretch_pct: u32,
    /// Roughness of the faces, mm.
    pub chip_mm: u32,
    /// How far the colour moves along the ramp from the rim of a strand (rust) to its heart (amber), by stone, by
    /// face and by fine noise, percent.
    pub heart_tone_pct: u32,
    pub stone_tone_pct: u32,
    pub facet_tone_pct: u32,
    pub mottle_pct: u32,
    /// How much of a rinded face is crust, how fresh an edge is, percent.
    pub rind_pct: u32,
    pub edge_pct: u32,
    /// The least light left in a deep gap, percent.
    pub gap_floor_pct: u32,
    /// The keys below came with WP11.18c3; left out they draw the ore as before.
    ///
    /// How deep a stone stands in what it lies on, percent of its radius.
    #[serde(default = "ore_sink")]
    pub sink_pct: u32,
    /// Height of the lumps and of the fine grain of the crust, mm.
    #[serde(default = "ore_floor")]
    pub floor_mm: (u32, u32),
    /// How much darker and smoother the damp hollows are, percent.
    #[serde(default)]
    pub damp_pct: u32,
    /// Stones that are not of the ground itself.
    #[serde(default)]
    pub grey_ramp: Vec<[u8; 3]>,
    #[serde(default)]
    pub prints: PrintsCfg,
    #[serde(default)]
    pub roots: RootsCfg,
    #[serde(default)]
    pub grade: Option<GradeCfg>,
}

/// The deck of a bridge (WP11.18c4, `deck.rs`): planks along the texel rows.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeckCfg {
    pub name: String,
    pub seed: u32,
    /// Planks across the tile, and how much wider than the narrowest one may be, percent.
    pub planks: u32,
    pub width_var_pct: u32,
    /// How far the edge of a plank wanders, the gap between two and the joint of two boards in one row, mm.
    pub edge_mm: u32,
    pub gap_mm: u32,
    pub joint_mm: u32,
    /// Share of the rows with two boards a tile, percent; the others have one.
    pub two_boards_pct: u32,
    /// How unequally high the boards lie, percent of the relief, and the relief, mm.
    pub step_pct: u32,
    pub relief_mm: u32,
    /// The wood from dark to light (sRGB, mixed in linear light), and how far a board and its grain move along it, percent.
    pub ramp: Vec<[u8; 3]>,
    pub tone_pct: u32,
    pub grain_pct: u32,
    /// Weathered boards: their colour and the most of it, percent.
    pub grey: [u8; 3],
    pub grey_pct: u32,
    /// How much darker damp places and the rust of a nail are, percent.
    pub damp_pct: u32,
    pub stain_pct: u32,
    /// Radius of a nail, mm, and its colour.
    pub nail_mm: u32,
    pub nail_color: [u8; 3],
    /// The light left in a gap, percent.
    pub gap_floor_pct: u32,
    pub grade: GradeCfg,
}

impl DeckCfg {
    fn validate(&self, tile_mm: u32) -> Result<(), String> {
        let ranges = [
            ("planks", self.planks, 4, 32),
            ("width_var_pct", self.width_var_pct, 0, 200),
            ("edge_mm", self.edge_mm, 0, 60),
            ("gap_mm", self.gap_mm, 8, 80),
            ("joint_mm", self.joint_mm, 4, 80),
            ("two_boards_pct", self.two_boards_pct, 0, 100),
            // With the rounding, the grain and a nail a board stays under the full height.
            ("step_pct", self.step_pct, 0, 30),
            ("relief_mm", self.relief_mm, 1, 100),
            ("tone_pct", self.tone_pct, 0, 200),
            ("grain_pct", self.grain_pct, 0, 200),
            ("grey_pct", self.grey_pct, 0, 100),
            ("damp_pct", self.damp_pct, 0, 100),
            ("stain_pct", self.stain_pct, 0, 100),
            ("nail_mm", self.nail_mm, 4, 40),
            ("gap_floor_pct", self.gap_floor_pct, 0, 100),
            ("grade.contrast", self.grade.contrast, 1, 60),
        ];
        for (key, v, lo, hi) in ranges {
            if !(lo..=hi).contains(&v) {
                return Err(format!("{key} not in {lo}..={hi}"));
            }
        }
        if self.name.is_empty() || !self.name.chars().all(|c| c.is_ascii_lowercase()) {
            return Err("name must be lower case".into());
        }
        if self.ramp.len() < 2 {
            return Err("ramp needs two colours".into());
        }
        // The narrowest plank still shows between two gaps.
        let narrow = tile_mm * 100 / (self.planks * (100 + self.width_var_pct));
        if narrow < 2 * (self.gap_mm + self.edge_mm) {
            return Err("planks: too many for the gap_mm and edge_mm".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Texels per tile side.
    pub side: u32,
    /// Ground covered by one tile, millimetres per side.
    pub tile_mm: u32,
    pub layers: Vec<LayerCfg>,
    pub ore: GroundCfg,
    /// The packed earth of a road, the slabs of rock, and what the `Soil` layer is drawn from.
    pub road: GroundCfg,
    pub rock: GroundCfg,
    pub soil: GroundCfg,
    pub deck: DeckCfg,
    pub tufts: TuftsCfg,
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
        for o in [&self.ore, &self.road, &self.rock] {
            if !names.insert(o.name.clone()) {
                return Err(format!("{0}: {0} is also a layer", o.name));
            }
        }
        for o in [&self.ore, &self.road, &self.rock, &self.soil] {
            self.validate_ground(o)
                .map_err(|e| format!("{}: {e}", o.name))?;
        }
        if !self
            .layers
            .iter()
            .any(|l| l.kind == Kind::Soil && l.name == self.soil.name)
        {
            return Err(format!("soil: no Soil layer named {}", self.soil.name));
        }
        self.deck
            .validate(self.tile_mm)
            .map_err(|e| format!("deck: {e}"))?;
        if !names.insert(self.deck.name.clone()) {
            return Err(format!("deck: {} is also a layer", self.deck.name));
        }
        self.validate_tufts()?;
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

    fn validate_ground(&self, o: &GroundCfg) -> Result<(), String> {
        if o.name.is_empty() || !o.name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            return Err("name must be lower case and _".into());
        }
        if o.stone_ramp.len() < 2 || o.crust_ramp.len() < 2 {
            return Err("a ramp needs two colours".into());
        }
        let (a, b) = o.strand_cells;
        if !(2..=32).contains(&a) || !(2..=32).contains(&b) {
            return Err("strand_cells not in 2..=32".into());
        }
        if !(5..=95).contains(&o.strand_pct) || o.strand_bend_pct > 25 || o.ridge_mm > 200 {
            return Err("strand_pct, strand_bend_pct or ridge_mm out of range".into());
        }
        for p in [
            o.dust_pct,
            o.crust_stone_pct,
            o.bed_ore_pct,
            o.stretch_pct,
            o.chip_mm,
            o.heart_tone_pct,
            o.stone_tone_pct,
            o.facet_tone_pct,
            o.mottle_pct,
            o.rind_pct,
            o.edge_pct,
            o.gap_floor_pct,
            o.sink_pct,
            o.damp_pct,
        ] {
            if p > 100 {
                return Err("a percent over 100".into());
            }
        }
        if o.floor_mm.0 > 100 || o.floor_mm.1 > 100 {
            return Err("floor_mm out of range".into());
        }
        if o.stones.iter().any(|s| s.grey_pct > 0) && o.grey_ramp.len() < 2 {
            return Err("grey_pct needs a grey_ramp of two colours".into());
        }
        if o.prints.count > 200 || o.prints.depth_mm > 60 {
            return Err("prints out of range".into());
        }
        let r = &o.roots;
        if r.count > 200 || r.length_mm > self.tile_mm / 2 || r.width_mm > 60 {
            return Err("roots out of range".into());
        }
        if o.grade
            .as_ref()
            .is_some_and(|g| !(1..=60).contains(&g.contrast))
        {
            return Err("grade: contrast not in 1..=60".into());
        }
        if o.stones.is_empty() {
            return Err("no stones".into());
        }
        for (i, s) in o.stones.iter().enumerate() {
            let (r0, r1) = s.radius_mm;
            // Under two texels a stone is noise; over a third of the tile it meets itself round the seam.
            if r0 < 2 * self.tile_mm / self.side || r0 > r1 || r1 > self.tile_mm / 3 {
                return Err(format!("stones {i}: radius_mm out of range"));
            }
            if s.count > 4000
                || !(10..=150).contains(&s.height_pct)
                || s.heart_pct > 30
                || s.bed_pct > 100
                || s.tone_pct.abs() > 60
                || s.rank_pct.0 >= s.rank_pct.1
                || s.rank_pct.1 > 100
                || s.tilt_pct > 60
                || s.grey_pct > 100
            {
                return Err(format!("stones {i}: a value is out of range"));
            }
        }
        Ok(())
    }

    fn validate_tufts(&self) -> Result<(), String> {
        let t = &self.tufts;
        if t.cell == 0
            || !t.size.0.is_multiple_of(t.cell)
            || !t.size.1.is_multiple_of(t.cell)
            || t.size.0 > 2048
        {
            return Err("tufts: size must be whole cells, at most 2048 wide".into());
        }
        if t.border < 2 || 4 * t.border >= t.cell || t.lift_pct > 50 {
            return Err("tufts: border or lift_pct out of range".into());
        }
        let slots = (t.size.0 / t.cell) * (t.size.1 / t.cell);
        if t.cells.is_empty() || t.cells.len() as u32 > slots {
            return Err(format!("tufts: {} cells for {slots} slots", t.cells.len()));
        }
        for layer in ["grass_green", "grass_dry", "stone_pebbles"] {
            if !self.layers.iter().any(|l| l.name == layer) {
                return Err(format!("tufts: the tints need layer {layer}"));
            }
        }
        let mut names = BTreeSet::new();
        for c in &t.cells {
            let n = &c.name;
            if !names.insert(n.clone()) {
                return Err(format!("tuft {n}: name twice"));
            }
            let (w, h) = c.world_mm;
            if !(50..=2000).contains(&w) || !(50..=2000).contains(&h) {
                return Err(format!("tuft {n}: world_mm out of range"));
            }
            // The tallest blade (or widest stone) must stay off the top row and the sides.
            let reach = if c.kind == TuftKind::Stones { w } else { h };
            if c.size_mm.0 == 0 || c.size_mm.0 > c.size_mm.1 || c.size_mm.1 * 10 > reach * 9 {
                return Err(format!("tuft {n}: size_mm out of range"));
            }
            if c.width.0 == 0 || c.width.0 > c.width.1 || c.width.1 > 100 {
                return Err(format!("tuft {n}: width out of range"));
            }
            if c.count == 0
                || c.count > 400
                || c.spread_pct > 90
                || c.lean_pct > 60
                || c.dry_pct > 100
            {
                return Err(format!("tuft {n}: a value is out of range"));
            }
        }
        Ok(())
    }
}
