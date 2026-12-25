//! `--fx-full` (a benchmark switch, WP11.11q1b): every frame half a screen of effect sprites and a screen's share of
//! short lights, so that `--bench` measures a full load of them (`docs/rules/sprite_pass.md`).
//!
//! The atlas's table is parsed here because nothing in the game draws sprites yet; the package that gives the weapons
//! their sprites hands the renderer the table of `sf_data` and takes this parse away.

use std::path::Path;

use sf_render::glam::Mat4;
use sf_render::renderer::Renderer;
use sf_render::sprite::{SpriteEntry, SpriteSheet, Turn, full_load};
use sf_render::texture::BaseTexture;

/// The screens the sprites cover together.
const SCREENS: f32 = 0.5;

/// The sheet, once it is read.
#[derive(Default)]
pub struct FxLoad {
    sheet: Option<Result<SpriteSheet, String>>,
}

impl FxLoad {
    /// Hands `renderer` the load for its camera; `ground` is the height the camera looks at. Reads the atlas the first
    /// time; without one it says so once and does nothing.
    pub fn frame(&mut self, renderer: &mut Renderer, assets: &Path, view_proj: Mat4, ground: f32) {
        let sheet = self.sheet.get_or_insert_with(|| {
            let read = read_sheet(assets);
            match &read {
                Ok(_) => {
                    println!("fx: a full load of effect sprites every frame, for the benchmark")
                }
                Err(e) => eprintln!("sf_game: --fx-full: {e}"),
            }
            read
        });
        let Ok(sheet) = sheet else {
            return;
        };
        if !renderer.has_sprite_sheet()
            && let Err(e) = renderer.set_sprite_sheet(Some(sheet))
        {
            eprintln!("sf_game: --fx-full: {e}");
            self.sheet = Some(Err(e));
            return;
        }
        let (sprites, lights) = full_load(sheet, view_proj, renderer.size(), ground, SCREENS);
        renderer.set_sprites(&sprites);
        renderer.set_fx_lights(&lights);
    }
}

#[derive(serde::Deserialize)]
struct Manifest {
    sprite_atlas: Atlas,
}

#[derive(serde::Deserialize)]
struct Atlas {
    file: String,
    cell_px: u32,
    gutter: u32,
    entries: Vec<Entry>,
}

#[derive(serde::Deserialize)]
struct Entry {
    name: String,
    cell: (u32, u32),
    span: (u32, u32),
    columns: u32,
    frames: u32,
    frame_ms: u32,
    loops: bool,
    world_mm: (u32, u32),
    pivot_pct: (u32, u32),
    turn: ManifestTurn,
    lit: bool,
}

#[derive(serde::Deserialize)]
enum ManifestTurn {
    Along,
    Upright,
    Free,
}

/// The shipped atlas (`fx/fx_manifest.ron` under `assets`).
fn read_sheet(assets: &Path) -> Result<SpriteSheet, String> {
    let dir = assets.join("fx");
    let read = |name: &str| std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let text = read("fx_manifest.ron")?;
    let atlas = ron::de::from_bytes::<Manifest>(&text)
        .map_err(|e| format!("fx_manifest.ron: {e}"))?
        .sprite_atlas;
    let picture = BaseTexture::decode(&read(&atlas.file)?, Some("image/png"))
        .map_err(|e| format!("{}: {e}", atlas.file))?;
    let entries = atlas.entries.into_iter().map(|e| SpriteEntry {
        name: e.name,
        cell: e.cell,
        span: e.span,
        columns: e.columns,
        frames: e.frames,
        frame_ms: e.frame_ms,
        loops: e.loops,
        world_m: [e.world_mm.0 as f32 / 1000.0, e.world_mm.1 as f32 / 1000.0],
        pivot: [e.pivot_pct.0 as f32 / 100.0, e.pivot_pct.1 as f32 / 100.0],
        turn: match e.turn {
            ManifestTurn::Along => Turn::Along,
            ManifestTurn::Upright => Turn::Upright,
            ManifestTurn::Free => Turn::Free,
        },
        lit: e.lit,
    });
    let sheet = SpriteSheet {
        size: (picture.width(), picture.height()),
        cell_px: atlas.cell_px,
        gutter: atlas.gutter,
        entries: entries.collect(),
        rgba: picture.rgba().to_vec(),
    };
    sheet.check().map(|()| sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_atlas_can_be_drawn() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let sheet = read_sheet(&assets).unwrap();
        assert!(sheet.index_of("fireball").is_some());
        assert!(read_sheet(Path::new("no such place")).is_err());
    }
}
