//! The build pictures on the sidebar (WP11.17h, `docs/rules/sidebar.md`, `docs/pipeline/hud_pictures.md`):
//! each priced role's own model, rendered by `sf_icon_gen --pictures` and committed under
//! `assets/ui/pictures/`. This loads the tile size of one faction's pictures into the UI atlas and
//! draws one into a tile's picture well: the picture, then its team mask tinted with the player's
//! muted colour. A role without a picture keeps the coloured tile with its short name.
//!
//! The manifest and the recipe are compiled in (`sf_data::pictures`); the pixels are read from disk.

use std::path::Path;

use sf_data::light_look::LightParams;
use sf_data::pictures::{Manifest, PICTURE_DIR, Recipe};
use sf_data::units::{Faction, UnitDefs};
use sf_render::glam::Vec3;
use sf_render::scene::Lighting;
use sf_sim::Kind;
use sf_ui::{Atlas, AtlasRect, Color, Rect, Ui};

/// One picture in the atlas: the colour picture and the team mask under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub color: AtlasRect,
    pub mask: AtlasRect,
}

/// The tile pictures of one faction, packed into a UI atlas.
#[derive(Clone, Debug, PartialEq)]
pub struct TilePictures {
    faction: Faction,
    /// The tile size of the recipe, pixels.
    size: (u16, u16),
    /// By kind, ascending.
    sprites: Vec<(Kind, Sprite)>,
}

impl TilePictures {
    /// Reads the tile-size picture of every role `faction` has an entry for in the shipped manifest
    /// from `assets/ui/pictures/` and packs each (picture and mask) into `atlas`. Fails on a file that
    /// cannot be read, has the wrong size, names a role the definitions do not have, or does not fit.
    pub fn load(
        assets: &Path,
        defs: &UnitDefs,
        faction: Faction,
        atlas: &mut Atlas,
    ) -> Result<TilePictures, String> {
        Self::load_from(
            assets,
            &Manifest::embedded(),
            &Recipe::embedded(),
            defs,
            faction,
            atlas,
        )
    }

    /// [`TilePictures::load`] with a given manifest and recipe.
    pub fn load_from(
        assets: &Path,
        manifest: &Manifest,
        recipe: &Recipe,
        defs: &UnitDefs,
        faction: Faction,
        atlas: &mut Atlas,
    ) -> Result<TilePictures, String> {
        let size = recipe.tile_size();
        let (w, h) = (u32::from(size.0), u32::from(size.1));
        let mut sprites = Vec::new();
        for e in manifest.pictures.iter().filter(|e| e.faction == faction) {
            let kind = defs
                .units()
                .iter()
                .find(|d| d.id == e.role)
                .map(|d| Kind(d.kind))
                .ok_or_else(|| format!("picture of {}: no such role", e.role))?;
            let path = assets.join(PICTURE_DIR).join(e.file_of(size));
            let img = sf_render::image::read_png(&path)
                .map_err(|err| format!("{}: {err}", path.display()))?;
            if (img.width, img.height) != (w, 2 * h) {
                return Err(format!(
                    "{}: {}x{}, expected {w}x{} (the picture over its mask)",
                    path.display(),
                    img.width,
                    img.height,
                    2 * h
                ));
            }
            let half = (w * h * 4) as usize;
            let full = || format!("{}: the UI atlas is full", path.display());
            let color = atlas.add(w, h, &img.pixels[..half]).ok_or_else(full)?;
            let mask = atlas.add(w, h, &img.pixels[half..]).ok_or_else(full)?;
            sprites.push((kind, Sprite { color, mask }));
        }
        sprites.sort_by_key(|(k, _)| *k);
        Ok(TilePictures {
            faction,
            size,
            sprites,
        })
    }

    /// Whose pictures these are.
    pub fn faction(&self) -> Faction {
        self.faction
    }

    /// The size of a picture, pixels.
    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    /// How many pictures.
    pub fn len(&self) -> usize {
        self.sprites.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    /// The picture of `kind`, if it has one.
    pub fn sprite(&self, kind: Kind) -> Option<Sprite> {
        self.sprites
            .binary_search_by_key(&kind, |(k, _)| *k)
            .ok()
            .map(|i| self.sprites[i].1)
    }
}

/// What the sidebar draws its pictures with: the set and the tint of the team area.
#[derive(Clone, Copy, Debug)]
pub struct Pictures<'a> {
    pub set: &'a TilePictures,
    /// [`tint`] of the local player's colour.
    pub tint: Color,
}

/// The colour the team area of a picture is drawn in: the player's colour `player` (sRGB) muted as
/// the world's light `light` mutes it on the models (`Lighting::mute_team`, the 11.11b rule), so the
/// picture shows what the model will look like on the field.
pub fn tint(player: [u8; 3], light: &LightParams) -> Color {
    let lin = Vec3::from_array(player.map(sf_render::style::srgb_to_linear));
    let muted = Lighting::from_params(light).mute_team(lin);
    let b = muted.to_array().map(sf_render::grade::linear_to_srgb8);
    Color(b[0], b[1], b[2], 255)
}

/// Where a picture of `size` pixels is drawn in `well`: at its own size times the UI scale at most,
/// smaller when the well is smaller (the aspect kept), centred, on whole pixels.
pub fn picture_rect(well: Rect, size: (u16, u16), scale: f32) -> Rect {
    let (w, h) = (f32::from(size.0), f32::from(size.1));
    let k = (well.w / w).min(well.h / h).min(scale.max(0.0));
    let (dw, dh) = ((w * k).floor(), (h * k).floor());
    Rect::new(
        (well.x + (well.w - dw) * 0.5).round(),
        (well.y + (well.h - dh) * 0.5).round(),
        dw,
        dh,
    )
}

/// Draws `sprite` into `well`: the picture as it is, then its team mask times `tint` over it.
pub fn draw(ui: &mut Ui, well: Rect, sprite: Sprite, size: (u16, u16), tint: Color) {
    let rect = picture_rect(well, size, ui.scale());
    ui.sprite(rect, sprite.color, Color::WHITE);
    ui.sprite(rect, sprite.mask, tint);
}

#[cfg(test)]
mod tests;
