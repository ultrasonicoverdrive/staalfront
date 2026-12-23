//! The build pictures on the sidebar (WP11.17h, `docs/rules/sidebar.md`, `docs/pipeline/hud_pictures.md`):
//! each priced role's own model, rendered by `sf_icon_gen --pictures` and committed under
//! `assets/ui/pictures/`. This loads the tile size of one faction's pictures into the UI atlas and
//! draws one into a tile's picture well: the picture, then its team mask tinted with the player's
//! muted colour. A role without a picture keeps the coloured tile with its short name.
//!
//! The manifest and the recipe are compiled in (`sf_data::pictures`); the pixels are read from disk.

use std::path::Path;

use sf_data::light_look::LightParams;
use sf_data::pictures::filter::box_filter;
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

/// One role's picture: what is drawn now, and the room the atlas gave it (a smaller well later
/// writes into the same room; a larger one takes new room and clears this).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    kind: Kind,
    sprite: Sprite,
    room: (AtlasRect, AtlasRect),
}

/// The tile pictures of one faction, packed into a UI atlas.
#[derive(Clone, Debug, PartialEq)]
pub struct TilePictures {
    faction: Faction,
    /// The size every picture is drawn at, pixels: the exact size of the tile's well.
    size: (u16, u16),
    /// By kind, ascending.
    slots: Vec<Slot>,
}

/// The file entries of `faction` and the role kinds they are for.
fn entries<'a>(
    manifest: &'a Manifest,
    defs: &UnitDefs,
    faction: Faction,
) -> Result<Vec<(Kind, &'a sf_data::pictures::Entry)>, String> {
    manifest
        .pictures
        .iter()
        .filter(|e| e.faction == faction)
        .map(|e| {
            defs.units()
                .iter()
                .find(|d| d.id == e.role)
                .map(|d| (Kind(d.kind), e))
                .ok_or_else(|| format!("picture of {}: no such role", e.role))
        })
        .collect()
}

/// Reads the master picture of `entry` (the recipe's largest size, the picture over its mask) and
/// filters both halves down to `size`: `(colour, mask)` RGBA8, each `size.0 x size.1`.
fn filtered(
    assets: &Path,
    entry: &sf_data::pictures::Entry,
    master: (u16, u16),
    size: (u16, u16),
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (mw, mh) = (u32::from(master.0), u32::from(master.1));
    let path = assets.join(PICTURE_DIR).join(entry.file_of(master));
    let img =
        sf_render::image::read_png(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    if (img.width, img.height) != (mw, 2 * mh) {
        return Err(format!(
            "{}: {}x{}, expected {mw}x{} (the picture over its mask)",
            path.display(),
            img.width,
            img.height,
            2 * mh
        ));
    }
    let half = (mw * mh * 4) as usize;
    let (w, h) = (u32::from(size.0), u32::from(size.1));
    Ok((
        box_filter(&img.pixels[..half], mw, mh, w, h),
        box_filter(&img.pixels[half..], mw, mh, w, h),
    ))
}

impl TilePictures {
    /// [`TilePictures::load_sized`] at the recipe's tile size (60 x 44).
    pub fn load(
        assets: &Path,
        defs: &UnitDefs,
        faction: Faction,
        atlas: &mut Atlas,
    ) -> Result<TilePictures, String> {
        Self::load_sized(
            assets,
            defs,
            faction,
            atlas,
            Recipe::embedded().tile_size(),
        )
    }

    /// Reads the picture of every role `faction` has an entry for in the shipped manifest from
    /// `assets/ui/pictures/`, filters it from the master size down to `size` (the exact size of the
    /// tile's well: the picture is drawn 1:1) and packs each (picture and mask) into `atlas`. Fails on
    /// a file that cannot be read, has the wrong size, names a role the definitions do not have, or
    /// does not fit.
    pub fn load_sized(
        assets: &Path,
        defs: &UnitDefs,
        faction: Faction,
        atlas: &mut Atlas,
        size: (u16, u16),
    ) -> Result<TilePictures, String> {
        Self::load_from(
            assets,
            &Manifest::embedded(),
            &Recipe::embedded(),
            defs,
            faction,
            atlas,
            size,
        )
    }

    /// [`TilePictures::load_sized`] with a given manifest and recipe.
    pub fn load_from(
        assets: &Path,
        manifest: &Manifest,
        recipe: &Recipe,
        defs: &UnitDefs,
        faction: Faction,
        atlas: &mut Atlas,
        size: (u16, u16),
    ) -> Result<TilePictures, String> {
        let size = (size.0.max(1), size.1.max(1));
        let (w, h) = (u32::from(size.0), u32::from(size.1));
        let mut slots = Vec::new();
        for (kind, e) in entries(manifest, defs, faction)? {
            let (color, mask) = filtered(assets, e, recipe.largest(), size)?;
            let full = || format!("{}: the UI atlas is full", e.file);
            let color = atlas.add(w, h, &color).ok_or_else(full)?;
            let mask = atlas.add(w, h, &mask).ok_or_else(full)?;
            slots.push(Slot {
                kind,
                sprite: Sprite { color, mask },
                room: (color, mask),
            });
        }
        slots.sort_by_key(|s| s.kind);
        Ok(TilePictures {
            faction,
            size,
            slots,
        })
    }

    /// Draws the pictures at another `size` (the well changed with the window or the UI scale):
    /// filtered again from the master and written into the room each picture has when it fits, else
    /// into new room (the old room is cleared). On an error the set is unusable ([`Hud`] drops it).
    pub fn resize(
        &mut self,
        assets: &Path,
        defs: &UnitDefs,
        atlas: &mut Atlas,
        size: (u16, u16),
    ) -> Result<(), String> {
        let size = (size.0.max(1), size.1.max(1));
        if size == self.size {
            return Ok(());
        }
        let manifest = Manifest::embedded();
        let master = Recipe::embedded().largest();
        let (w, h) = (u32::from(size.0), u32::from(size.1));
        let faction = self.faction;
        for (kind, e) in entries(&manifest, defs, faction)? {
            let Ok(i) = self.slots.binary_search_by_key(&kind, |s| s.kind) else {
                continue;
            };
            let (color, mask) = filtered(assets, e, master, size)?;
            let slot = &mut self.slots[i];
            let mut put = |room: &mut AtlasRect, pixels: &[u8]| -> Result<AtlasRect, String> {
                if w > room.w || h > room.h {
                    // Too small a room: clear it, take a new one.
                    let blank = vec![0u8; (room.w * room.h * 4) as usize];
                    atlas.write(*room, &blank);
                    *room = atlas
                        .alloc(w, h)
                        .ok_or_else(|| format!("{}: the UI atlas is full", e.file))?;
                }
                // The picture on a blank room, so the pixels round it stay transparent.
                let mut buf = vec![0u8; (room.w * room.h * 4) as usize];
                for row in 0..h {
                    let (src, dst) = ((row * w * 4) as usize, (row * room.w * 4) as usize);
                    buf[dst..dst + (w * 4) as usize]
                        .copy_from_slice(&pixels[src..src + (w * 4) as usize]);
                }
                atlas.write(*room, &buf);
                Ok(AtlasRect { w, h, ..*room })
            };
            let c = put(&mut slot.room.0, &color)?;
            let m = put(&mut slot.room.1, &mask)?;
            slot.sprite = Sprite { color: c, mask: m };
        }
        self.size = size;
        Ok(())
    }

    /// Whose pictures these are.
    pub fn faction(&self) -> Faction {
        self.faction
    }

    /// The size every picture is drawn at, pixels.
    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    /// How many pictures.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The picture of `kind`, if it has one.
    pub fn sprite(&self, kind: Kind) -> Option<Sprite> {
        self.slots
            .binary_search_by_key(&kind, |s| s.kind)
            .ok()
            .map(|i| self.slots[i].sprite)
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

/// Where a picture of `size` pixels is drawn in `well`: at its own size, 1:1, never scaled (it was
/// filtered to the well's exact size), centred on whole pixels. A well smaller than the picture (a
/// rounding at an odd scale) cuts nothing off: the picture stays centred and the tile's back shows
/// no gap on the other sides.
pub fn picture_rect(well: Rect, size: (u16, u16)) -> Rect {
    let (w, h) = (f32::from(size.0), f32::from(size.1));
    Rect::new(
        (well.x + (well.w - w) * 0.5).round(),
        (well.y + (well.h - h) * 0.5).round(),
        w,
        h,
    )
}

/// Draws `sprite` into `well`: the picture as it is, then its team mask times `tint` over it.
pub fn draw(ui: &mut Ui, well: Rect, sprite: Sprite, size: (u16, u16), tint: Color) {
    let rect = picture_rect(well, size);
    ui.sprite(rect, sprite.color, Color::WHITE);
    ui.sprite(rect, sprite.mask, tint);
}

#[cfg(test)]
mod tests;
