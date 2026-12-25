//! `sf_fx_gen` (WP11.12f): the effect textures of `assets/fx`, made procedurally and byte for byte
//! the same on every platform (integer noise, fixed point; floats only in `craters` and `sprites`, see there).
//!
//! * `ground_decals.png`: an atlas of building aprons, scorch marks, shell craters and a tileable
//!   track strip (RGBA8 sRGB, straight alpha, colour bled into the transparent texels).
//! * `ground_decals_nrm.png` (WP11.12r): the same layout as a linear normal atlas (RG = normal,
//!   B = 255, A = the decal alpha); relief on the craters and the track strip only.
//! * `ground_craters.png` (WP11.20c): shell craters as relief (RG = normal, B = height, A = cover), without
//!   colour: the engine draws them in the colour of the ground.
//! * `smoke_puff.png`, `dust_puff.png`, `explosion_smoke.png`: flipbook sheets, RGB = baked normal,
//!   A = density.
//! * `fx_atlas.png` (WP11.12s): the sprites of the fight, premultiplied light: muzzle flashes, fireballs, flames,
//!   thrown earth, torn smoke, dust, stones, sparks, embers.
//! * `fx_manifest.ron`: names, rectangles, world sizes and frame grids.
//!
//! Every number lives in `assets/config/fx_gen.ron`.

pub mod config;
pub mod craters;
pub mod decals;
pub mod flipbook;
pub mod image;
pub mod manifest;
pub mod noise;
pub mod preview;
pub mod sprites;

use config::Config;
use decals::Atlas;
use image::Image;

/// Everything the generator draws, before encoding.
pub struct Rendered {
    pub atlas: Atlas,
    /// The normal atlas of the decals (WP11.12r).
    pub normals: Image,
    /// The relief craters (WP11.20c).
    pub craters: craters::CraterAtlas,
    /// The sprites of the fight (WP11.12s).
    pub sprites: Image,
    /// One sheet per flipbook, in config order.
    pub sheets: Vec<Image>,
}

/// Draw all images of a config.
pub fn render(config: &Config) -> Rendered {
    let atlas = decals::build_atlas(config);
    Rendered {
        normals: decals::build_normal_atlas(config, &atlas),
        atlas,
        craters: craters::build(&config.craters),
        sprites: sprites::render(&config.sprites),
        sheets: config.flipbooks.iter().map(flipbook::build_sheet).collect(),
    }
}

/// The files of `assets/fx`: (file name, bytes), in a fixed order.
pub fn files_of(config: &Config, r: &Rendered) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![
        (config.decals.file.clone(), r.atlas.image.to_png()),
        (
            config.decals.normals.file.clone(),
            r.normals.to_png_linear(),
        ),
        (config.craters.file.clone(), r.craters.image.to_png_linear()),
    ];
    out.push((config.sprites.file.clone(), r.sprites.to_png()));
    for (f, sheet) in config.flipbooks.iter().zip(&r.sheets) {
        out.push((f.file.clone(), sheet.to_png()));
    }
    out.push((
        "fx_manifest.ron".to_owned(),
        manifest::to_ron(config, r).into_bytes(),
    ));
    out
}

/// The files of the shipped config.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let config = Config::shipped();
    files_of(&config, &render(&config))
}
