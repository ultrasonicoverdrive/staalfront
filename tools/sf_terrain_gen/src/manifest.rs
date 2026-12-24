//! The manifest `splat_manifest.ron` written next to the tiles: every layer by name with its two
//! files, the tile size on the ground and the measured mean colour, so the engine package (j1)
//! reads data and not code constants. The types here are what that package deserialises.

use std::fmt::Write as _;

use serde::Deserialize;

use crate::config::Config;
use crate::ore::OreTile;
use crate::tile::Tile;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LayerEntry {
    pub name: String,
    /// RGBA8 sRGB: RGB = colour, A = height (0 lowest, 255 highest).
    pub albedo: String,
    /// RGBA8 linear: R, G = normal along world X and world Z (`128 + 127 * n`), B = roughness,
    /// A = metal (0, reserved).
    pub nr: String,
    /// Mean colour of the albedo (sRGB arithmetic mean of the texels), as measured on the file.
    pub mean: (u8, u8, u8),
    /// The colour the engine shows far away: the mean in linear light written back as sRGB (the
    /// mips average in linear light, so past the detail range the tile is this, not `mean`).
    pub far_mean: (u8, u8, u8),
    /// Mean of the height in the albedo alpha.
    pub height_mean: u8,
    /// Share in the check mix, percent: a value the generator's mix test uses, not an engine input
    /// (11.11j1 sets the shares per map from slope, patch noise and wear).
    pub check_mix_pct: u32,
}

/// The ore ground (WP11.11j4a), the road and the rock (WP11.18c3): packed like a layer, but not one of the grass family.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OreEntry {
    pub name: String,
    pub albedo: String,
    /// As a layer's, but A = the rank of the stone (0 the last to go, 255 the first).
    pub nr: String,
    pub mean: (u8, u8, u8),
    pub far_mean: (u8, u8, u8),
    pub height_mean: u8,
    /// Mean colour of the orange stones alone (linear mean as sRGB) and their share of the tile, percent.
    pub stone_mean: (u8, u8, u8),
    pub stone_pct: u32,
    /// Lowest to highest point.
    pub relief_mm: u32,
}

/// The deck of a bridge (WP11.18c4): packed like a layer, but A of `nr` is the middle of the plank across the tile.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeckEntry {
    pub name: String,
    pub albedo: String,
    pub nr: String,
    pub mean: (u8, u8, u8),
    pub far_mean: (u8, u8, u8),
    pub height_mean: u8,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Texels per tile side (every file is square, level 0 only; the engine makes the mips).
    pub side: u32,
    /// Ground one tile covers, millimetres per side (UV = world XZ / tile).
    pub tile_mm: u32,
    pub layers: Vec<LayerEntry>,
    pub ore: OreEntry,
    pub road: OreEntry,
    pub rock: OreEntry,
    pub deck: DeckEntry,
}

/// Mean RGB and mean alpha of an image.
pub fn means(img: &sf_fx_gen::image::Image) -> ([u8; 3], u8) {
    let mut sum = [0u64; 4];
    for t in img.rgba.chunks_exact(4) {
        for k in 0..4 {
            sum[k] += u64::from(t[k]);
        }
    }
    let n = (img.rgba.len() / 4).max(1) as u64;
    let m = |k: usize| ((sum[k] + n / 2) / n) as u8;
    ([m(0), m(1), m(2)], m(3))
}

/// The file names of a layer.
pub fn albedo_file(name: &str) -> String {
    format!("{name}_albedo.png")
}

pub fn nr_file(name: &str) -> String {
    format!("{name}_nr.png")
}

/// The manifest as RON text, written by hand so the bytes are fixed.
pub fn to_ron(config: &Config, tiles: &[Tile], grounds: &[OreTile; 3], deck: &Tile) -> String {
    let mut s = String::new();
    s.push_str(
        "// Written by `cargo run -p sf_terrain_gen` from assets/config/terrain_gen.ron: do not edit.\n\
         // albedo: RGBA8 sRGB, RGB = colour, A = height (0 lowest, 255 highest).\n\
         // nr: RGBA8 linear, R = normal along world X, G = normal along world Z (128 + 127 * n, the tile's\n\
         // texel rows run along +Z), B = roughness (0..255 = 0..1), A = metal (0). Level 0 only; tileable.\n\
         // far_mean: the mean in linear light as sRGB (the colour past the detail range). check_mix_pct:\n\
         // the generator's check mix, not an engine input (11.11j1 sets the shares per map).\n\
         // ore: the ore ground; packed the same, but A of nr = rank of the stone (a field shows it while its fill is\n\
         // above rank / 255). stone_mean, stone_pct: colour and share of the orange stones alone.\n\
         // road, rock: grounds packed like the ore, drawn over the grass family where the map has that type.\n\
         // deck: the planks of a bridge, packed like a layer, but A of nr = the middle of the plank across the tile.\n(\n",
    );
    let _ = writeln!(
        s,
        "    side: {},\n    tile_mm: {},\n    layers: [",
        config.side, config.tile_mm
    );
    for (l, t) in config.layers.iter().zip(tiles) {
        let (m, h) = means(&t.albedo);
        let f = crate::light::far_mean(&t.albedo);
        let _ = writeln!(
            s,
            "        (name: \"{}\", albedo: \"{}\", nr: \"{}\", mean: ({}, {}, {}), far_mean: ({}, {}, {}), height_mean: {}, check_mix_pct: {}),",
            l.name,
            albedo_file(&l.name),
            nr_file(&l.name),
            m[0],
            m[1],
            m[2],
            f[0],
            f[1],
            f[2],
            h,
            l.mix_pct
        );
    }
    s.push_str("    ],\n");
    for (key, g) in ["ore", "road", "rock"].iter().zip(grounds) {
        let t = &g.tile;
        let (m, h) = means(&t.albedo);
        let f = crate::light::far_mean(&t.albedo);
        let c = g.stone_mean;
        let _ = writeln!(
            s,
            "    {key}: (name: \"{}\", albedo: \"{}\", nr: \"{}\", mean: ({}, {}, {}), far_mean: ({}, {}, {}), height_mean: {}, stone_mean: ({}, {}, {}), stone_pct: {}, relief_mm: {}),",
            t.name,
            albedo_file(&t.name),
            nr_file(&t.name),
            m[0],
            m[1],
            m[2],
            f[0],
            f[1],
            f[2],
            h,
            c[0],
            c[1],
            c[2],
            g.stone_pct,
            g.relief_mm
        );
    }
    let (m, h) = means(&deck.albedo);
    let f = crate::light::far_mean(&deck.albedo);
    let _ = writeln!(
        s,
        "    deck: (name: \"{}\", albedo: \"{}\", nr: \"{}\", mean: ({}, {}, {}), far_mean: ({}, {}, {}), height_mean: {}),",
        deck.name,
        albedo_file(&deck.name),
        nr_file(&deck.name),
        m[0],
        m[1],
        m[2],
        f[0],
        f[1],
        f[2],
        h
    );
    s.push_str(")\n");
    s
}
