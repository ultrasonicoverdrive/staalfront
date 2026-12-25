//! `--fx-full` (a benchmark switch, WP11.11q1b): every frame as many effect sprites as `sprites.ron` lets cover the
//! screen, and as many short lights, so that `--bench` measures a full load of them (`docs/rules/sprite_pass.md`).

use std::path::Path;

use sf_data::sprite_table::SpriteTable;
use sf_render::glam::Mat4;
use sf_render::renderer::Renderer;
use sf_render::sprite::{SpriteSheet, full_load};

/// The sheet, once it is read.
#[derive(Default)]
pub struct FxLoad {
    sheet: Option<Result<SpriteSheet, String>>,
    /// The screens the sprites and the lights cover.
    screens: [f32; 2],
}

impl FxLoad {
    /// Hands `renderer` the load for its camera; `ground` is the height the camera looks at. Reads the atlas the first
    /// time; without one it says so once and does nothing.
    pub fn frame(&mut self, renderer: &mut Renderer, assets: &Path, view_proj: Mat4, ground: f32) {
        let sheet = self.sheet.get_or_insert_with(|| {
            let read = SpriteSheet::load(assets);
            match &read {
                Ok(_) => {
                    println!("fx: a full load of effect sprites every frame, for the benchmark")
                }
                Err(e) => eprintln!("sf_game: --fx-full: {e}"),
            }
            let table = SpriteTable::embedded();
            self.screens = [table.fill.max_fill_screens, table.lights.max_light_screens];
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
        let (sprites, lights) = full_load(
            sheet,
            view_proj,
            renderer.size(),
            ground,
            self.screens[0],
            self.screens[1],
        );
        renderer.set_sprites(&sprites);
        renderer.set_fx_lights(&lights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_atlas_can_be_drawn() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let sheet = SpriteSheet::load(&assets).unwrap();
        assert!(sheet.index_of("fireball").is_some());
        assert!(SpriteSheet::load(Path::new("no such place")).is_err());
    }
}
