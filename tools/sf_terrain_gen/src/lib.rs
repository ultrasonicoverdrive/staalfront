//! `sf_terrain_gen` (WP11.12r): the terrain splat tile sets of `assets/terrain/splat`, made
//! procedurally and byte for byte the same on every platform (the integer noise of `sf_fx_gen`,
//! fixed point, no floats, no clock).
//!
//! Per layer two square tiles that repeat seamlessly, one tile per `tile_mm` of ground:
//! * `<layer>_albedo.png`: RGBA8 sRGB, RGB = colour graded onto the layer's mean and contrast,
//!   A = height (for a height-sharpened blend).
//! * `<layer>_nr.png`: RGBA8 linear, R, G = normal along world X and Z (Sobel of the same
//!   height), B = roughness, A = metal (0).
//! * `ore_albedo.png`, `ore_nr.png` (WP11.11j4a, `ore.rs`): the ore ground, packed the same way with a
//!   rank per stone in the alpha of `ore_nr.png`.
//! * `deck_albedo.png`, `deck_nr.png` (WP11.18c4, `deck.rs`): the planks of a bridge.
//! * `splat_manifest.ron`: the layers by name, their files and measured mean colours.
//! * `assets/terrain/tufts/tufts.png` and `tufts_manifest.ron` (r2): the tuft card atlas.
//!
//! Every number lives in `assets/config/terrain_gen.ron`. Nothing is downloaded or photographed.

pub mod config;
pub mod deck;
pub mod field;
pub mod layers;
pub mod light;
pub mod manifest;
pub mod ore;
pub mod preview;
pub mod tile;
pub mod tufts;

use config::Config;
use ore::OreTile;
use tile::Tile;

/// Draw every layer of a config, in config order.
pub fn render(config: &Config) -> Vec<Tile> {
    config
        .layers
        .iter()
        .map(|l| tile::build(config, l))
        .collect()
}

/// The files of `assets/terrain/splat`: (file name, bytes), in a fixed order.
pub fn files_of(
    config: &Config,
    tiles: &[Tile],
    grounds: &[OreTile; 3],
    deck: &Tile,
) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let grounds_and_deck = grounds.iter().map(|g| &g.tile).chain([deck]);
    for t in tiles.iter().chain(grounds_and_deck) {
        out.push((manifest::albedo_file(&t.name), t.albedo.to_png()));
        out.push((manifest::nr_file(&t.name), t.nr.to_png_linear()));
    }
    out.push((
        "splat_manifest.ron".to_owned(),
        manifest::to_ron(config, tiles, grounds, deck).into_bytes(),
    ));
    out
}

/// The files of the shipped config.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let config = Config::shipped();
    files_of(
        &config,
        &render(&config),
        &ore::build_all(&config),
        &deck::build(&config),
    )
}

/// The tuft atlas of a config, tinted from its rendered tiles.
pub fn render_tufts(config: &Config, tiles: &[Tile]) -> tufts::Atlas {
    tufts::build(config, &tufts::tints(config, tiles))
}

/// Every output under `assets/terrain`: (path relative to it, bytes): `splat/...` then `tufts/...`.
pub fn all_files(
    config: &Config,
    tiles: &[Tile],
    grounds: &[OreTile; 3],
    deck: &Tile,
    atlas: &tufts::Atlas,
) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = files_of(config, tiles, grounds, deck)
        .into_iter()
        .map(|(n, b)| (format!("splat/{n}"), b))
        .collect();
    out.extend(
        tufts::files_of(config, atlas)
            .into_iter()
            .map(|(n, b)| (format!("tufts/{n}"), b)),
    );
    out
}
