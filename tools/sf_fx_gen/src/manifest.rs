//! The manifest `fx_manifest.ron` written next to the images: every atlas entry and flipbook by
//! name, so the engine reads data and not code constants. The types here are what an engine
//! package deserialises (no matching loader pattern exists yet in `sf_data`; the first engine
//! package that reads it may move these types there).

use std::fmt::Write as _;

use serde::Deserialize;

use crate::Rendered;
use crate::config::{Config, CraterClass, DecalKind, FlipKind, SpriteKind, Turn};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct DecalEntry {
    pub name: String,
    pub kind: DecalKind,
    /// Texels of the entry, without padding.
    pub rect: Rect,
    /// Size on the ground in millimetres.
    pub world_mm: (u32, u32),
    /// True when the entry repeats seamlessly along its height (the engine wraps `v` inside the
    /// rectangle; the padding above and below holds the wrapped texels for filtering).
    pub tile_y: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct DecalAtlas {
    pub file: String,
    /// The normal atlas with the same layout (WP11.12r): RGBA8 linear, RG = normal x (texel
    /// column) and y (texel row), B = 255, A = the decal alpha.
    #[serde(default)]
    pub normal_file: Option<String>,
    pub size: (u32, u32),
    pub padding: u32,
    pub entries: Vec<DecalEntry>,
}

/// One relief crater (WP11.20c).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct CraterEntry {
    pub name: String,
    pub class: CraterClass,
    pub rect: Rect,
}

/// The relief craters: RGBA8 linear, RG = normal, B = height, A = cover.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct CraterAtlas {
    pub file: String,
    pub size: (u32, u32),
    pub padding: u32,
    /// Half a picture's side over the radius of the rim in it, percent.
    pub spread_pct: u32,
    /// The range of B under and over the ground, percent of half a picture's side.
    pub low_pct: u32,
    pub high_pct: u32,
    pub entries: Vec<CraterEntry>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct FlipbookEntry {
    pub name: String,
    pub kind: FlipKind,
    pub file: String,
    pub size: (u32, u32),
    pub frame_px: u32,
    /// Columns and rows; frame `i` is at column `i % cols`, row `i / cols`.
    pub grid: (u32, u32),
    pub frames: u32,
    pub frame_ms: u32,
    pub world_mm: (u32, u32),
}

/// How the colour of an image goes with its alpha.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Alpha {
    /// RGB is the light itself, already times the cover: blend `One, OneMinusSrcAlpha`.
    Premultiplied,
}

/// One entry of the sprite atlas (WP11.12s). Frame `i` starts at cell
/// `(cell.0 + i % columns * span.0, cell.1 + i / columns * span.1)`; its picture is inside the gutter.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SpriteEntry {
    pub name: String,
    pub kind: SpriteKind,
    pub cell: (u32, u32),
    pub span: (u32, u32),
    pub columns: u32,
    pub frames: u32,
    /// 0 = the frames are variants to choose from.
    pub frame_ms: u32,
    pub loops: bool,
    pub world_mm: (u32, u32),
    pub pivot_pct: (u32, u32),
    pub turn: Turn,
    pub lit: bool,
}

/// The sprites of fire, smoke and earth: RGBA8 sRGB, premultiplied in linear light.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SpriteAtlas {
    pub file: String,
    pub size: (u32, u32),
    pub cell_px: u32,
    pub gutter: u32,
    pub alpha: Alpha,
    pub entries: Vec<SpriteEntry>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub decal_atlas: DecalAtlas,
    pub crater_atlas: CraterAtlas,
    pub sprite_atlas: SpriteAtlas,
    pub flipbooks: Vec<FlipbookEntry>,
}

/// The manifest as RON text, written by hand so the bytes are fixed.
pub fn to_ron(config: &Config, r: &Rendered) -> String {
    let atlas = &r.atlas;
    let mut s = String::new();
    s.push_str(
        "// Written by `cargo run -p sf_fx_gen` from assets/config/fx_gen.ron: do not edit.\n\
         // Decals: RGBA8 sRGB, straight alpha. Flipbooks: RGB = baked normal, A = density.\n\
         // Decal normals (normal_file): RGBA8 linear, RG = normal x and y, B = 255, A = the decal alpha.\n\
         // Craters: RGBA8 linear, RG = normal x and y, B = height, A = cover.\n\
         // Sprites: RGBA8 sRGB, PREMULTIPLIED in linear light (rgb = the light, a = the cover).\n(\n",
    );
    let d = &config.decals;
    let _ = writeln!(
        s,
        "    decal_atlas: (\n        file: \"{}\",\n        normal_file: Some(\"{}\"),\n        size: ({}, {}),\n        padding: {},\n        entries: [",
        d.file, d.normals.file, atlas.image.w, atlas.image.h, d.padding
    );
    for e in &atlas.entries {
        let _ = writeln!(
            s,
            "            (name: \"{}\", kind: {:?}, rect: (x: {}, y: {}, w: {}, h: {}), world_mm: ({}, {}), tile_y: {}),",
            e.name, e.kind, e.x, e.y, e.w, e.h, e.world_mm.0, e.world_mm.1, e.tile_y
        );
    }
    let c = &config.craters;
    let _ = writeln!(
        s,
        "        ],\n    ),\n    crater_atlas: (\n        file: \"{}\",\n        size: ({}, {}),\n        padding: {},\n        spread_pct: {},\n        low_pct: {},\n        high_pct: {},\n        entries: [",
        c.file,
        r.craters.image.w,
        r.craters.image.h,
        c.padding,
        c.spread_pct,
        c.low_pct,
        c.high_pct
    );
    for e in &r.craters.entries {
        let _ = writeln!(
            s,
            "            (name: \"{}\", class: {:?}, rect: (x: {}, y: {}, w: {}, h: {})),",
            e.name, e.class, e.x, e.y, e.side, e.side
        );
    }
    let p = &config.sprites;
    let _ = writeln!(
        s,
        "        ],\n    ),\n    sprite_atlas: (\n        file: \"{}\",\n        size: ({}, {}),\n        cell_px: {},\n        gutter: {},\n        alpha: Premultiplied,\n        entries: [",
        p.file, p.size.0, p.size.1, p.cell_px, p.gutter
    );
    for e in &p.entries {
        let _ = writeln!(
            s,
            "            (name: \"{}\", kind: {:?}, cell: {:?}, span: {:?}, columns: {}, frames: {}, frame_ms: {}, loops: {}, world_mm: {:?}, pivot_pct: {:?}, turn: {:?}, lit: {}),",
            e.name,
            e.kind,
            e.cell,
            e.span,
            e.columns,
            e.frames,
            e.frame_ms,
            e.loops,
            e.world_mm,
            e.pivot_pct,
            e.turn,
            e.lit
        );
    }
    s.push_str("        ],\n    ),\n    flipbooks: [\n");
    for f in &config.flipbooks {
        let _ = writeln!(
            s,
            "        (name: \"{}\", kind: {:?}, file: \"{}\", size: ({}, {}), frame_px: {}, grid: ({}, {}), frames: {}, frame_ms: {}, world_mm: ({}, {})),",
            f.name,
            f.kind,
            f.file,
            f.grid.0 * f.frame_px,
            f.grid.1 * f.frame_px,
            f.frame_px,
            f.grid.0,
            f.grid.1,
            f.frames,
            f.frame_ms,
            f.world_mm.0,
            f.world_mm.1
        );
    }
    s.push_str("    ],\n)\n");
    s
}
