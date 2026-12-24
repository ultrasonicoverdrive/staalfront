//! The build pictures of the HUD (WP11.17h, WP11.17m-1; `docs/rules/hud.md`,
//! `docs/pipeline/hud_pictures.md`): each priced role's own model, rendered by `sf_icon_gen --pictures`
//! and committed under `assets/ui/pictures/`. This reads the master of every picture of both factions
//! **once** and lays them, one layer each, in the picture array of the UI ([`sf_ui::PictureArray`]). The
//! graphics card scales them, so the tiles, the queue, the group and the one large picture of a
//! selection are the same layer at another size, and no picture is ever filtered here.
//!
//! A file holds the picture over its team mask. In a layer the two are one: the team area has the light
//! of the mask in its colour and how much of a pixel it is in alpha, and the UI shader multiplies that
//! part by the player's muted colour ([`tint`]). A role without a picture keeps the coloured tile with
//! its short name.
//!
//! What is selected has an upright **portrait** (WP11.17m-6), made from the same model with a lower camera.
//! One is on the screen at a time, so the graphics card holds one: the layers of all of them stay in memory
//! and the one asked for goes into the UI's portrait texture ([`draw_portrait`]). A role whose portrait
//! cannot be read shows its card in the same place, so nothing goes without a picture for it.
//!
//! The manifest and the recipe are compiled in (`sf_data::pictures`); the pixels are read from disk.

use std::path::Path;

use sf_data::light_look::LightParams;
use sf_data::pictures::{Manifest, PICTURE_DIR, Recipe};
use sf_data::units::{Faction, UnitDefs};
use sf_render::glam::Vec3;
use sf_render::scene::Lighting;
use sf_sim::Kind;
use sf_ui::{Color, Rect, Ui};

use crate::hud_material::{Framing, shipped as material};

/// Which layer of the picture array shows what.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PictureSet {
    /// By faction and kind, ascending.
    layers: Vec<((u8, Kind), u8)>,
    size: (u16, u16),
    /// By layer: the portrait of the same picture, as [`layer_of`] makes one; `None` = it could not be read.
    portraits: Vec<Option<Vec<u8>>>,
    portrait_size: (u16, u16),
    /// By layer: where across its portrait the head or the front stands (`Entry::focus_pct`).
    focus_pct: Vec<u8>,
    /// Why the first portrait that is missing is.
    missing: Option<String>,
}

/// A faction's place in the order of the layers; `Neutral` has no pictures.
fn rank(f: Faction) -> Option<u8> {
    match f {
        Faction::Meridian => Some(0),
        Faction::Veyran => Some(1),
        Faction::Neutral => None,
    }
}

/// Reads the picture `file` of size `master`: RGBA8, the picture over its mask.
fn read_master(assets: &Path, file: &str, master: (u16, u16)) -> Result<Vec<u8>, String> {
    let (mw, mh) = (u32::from(master.0), u32::from(master.1));
    let path = assets.join(PICTURE_DIR).join(file);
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
    Ok(img.pixels)
}

/// One layer from a master, its picture over its mask: the colour of the picture where nobody's colour
/// is, the light of the mask where the player's is, and that share in alpha. What a picture leaves open
/// is `ground` (a layer has no see-through part: alpha is the team area).
pub fn layer_of(master: &[u8], ground: Color) -> Vec<u8> {
    let (picture, mask) = master.split_at(master.len() / 2);
    let mix = |over: u8, under: u8, a: u8| -> u8 {
        let a = u32::from(a);
        ((u32::from(over) * a + u32::from(under) * (255 - a) + 127) / 255) as u8
    };
    let ground = ground.to_array();
    let mut out = Vec::with_capacity(picture.len());
    for (p, m) in picture.chunks_exact(4).zip(mask.chunks_exact(4)) {
        for c in 0..3 {
            out.push(mix(m[c], mix(p[c], ground[c], p[3]), m[3]));
        }
        out.push(m[3]);
    }
    out
}

impl PictureSet {
    /// Reads the pictures of both factions from `assets/ui/pictures/` and lays them in the array of `ui`.
    /// Fails, with the array as it was, on a file that cannot be read or has the wrong size and on a role
    /// the definitions do not have.
    pub fn load(assets: &Path, ui: &mut Ui) -> Result<PictureSet, String> {
        Self::load_in(assets, &Manifest::embedded(), &UnitDefs::embedded(), ui)
    }

    /// [`PictureSet::load`] with a manifest and definitions of the caller's.
    pub fn load_in(
        assets: &Path,
        manifest: &Manifest,
        defs: &UnitDefs,
        ui: &mut Ui,
    ) -> Result<PictureSet, String> {
        let recipe = Recipe::embedded();
        let (size, upright) = (recipe.largest(), recipe.portrait.size);
        let ground = material().tile.paint[0].1;
        let mut found = Vec::new();
        for e in &manifest.pictures {
            let def = defs.units().iter().find(|d| d.id == e.role);
            let def = def.ok_or_else(|| format!("picture of {}: no such role", e.role))?;
            let Some(faction) = rank(e.faction) else {
                return Err(format!("picture of {}: of no faction", e.role));
            };
            found.push((
                (faction, Kind(def.kind)),
                e.file_of(size),
                e.file_of(upright),
                e.focus_pct,
            ));
        }
        found.sort();
        if found.len() > sf_ui::picture::MAX_LAYERS {
            return Err(format!("{} pictures are too many", found.len()));
        }
        let pixels = found
            .iter()
            .map(|(_, file, ..)| Ok(layer_of(&read_master(assets, file, size)?, ground)))
            .collect::<Result<Vec<_>, String>>()?;
        ui.set_pictures((u32::from(size.0), u32::from(size.1)), pixels)?;
        let mut missing = None;
        let portraits = found
            .iter()
            .map(|(_, _, file, _)| match read_master(assets, file, upright) {
                Ok(master) => Some(layer_of(&master, ground)),
                Err(why) => {
                    missing.get_or_insert(why);
                    None
                }
            })
            .collect();
        let focus_pct = found.iter().map(|f| f.3).collect();
        let layers = (0u8..=255)
            .zip(found)
            .map(|(i, (of, ..))| (of, i))
            .collect();
        Ok(PictureSet {
            layers,
            size,
            portraits,
            portrait_size: upright,
            focus_pct,
            missing,
        })
    }

    /// The portrait of the picture in `layer`, RGBA of [`Recipe::portrait`]'s size; `None` when there is none.
    pub fn portrait(&self, layer: u8) -> Option<&[u8]> {
        self.portraits.get(usize::from(layer))?.as_deref()
    }

    /// Where across the portrait of `layer` what must be seen stands, as a part of its width: a frame narrower than the
    /// picture shows it round there.
    pub fn portrait_focus(&self, layer: u8) -> f32 {
        let pct = self.focus_pct.get(usize::from(layer)).copied();
        f32::from(pct.unwrap_or(50)) / 100.0
    }

    /// The height of the frame of `layer`'s portrait when it is `width` wide: all of the upright picture is in it, no
    /// head and no gun cut off. `None` for a layer that shows its card, which fills any frame.
    pub fn portrait_height(&self, layer: u8, width: f32) -> Option<f32> {
        self.portrait(layer)?;
        let (w, h) = self.portrait_size;
        Some((width * f32::from(h) / f32::from(w)).round())
    }

    /// The set as it is when no portrait could be read.
    #[cfg(test)]
    pub(crate) fn drop_portraits(&mut self) {
        self.portraits.iter_mut().for_each(|p| *p = None);
    }

    /// Why a portrait could not be read, the first of them; `None` when every picture has one.
    pub fn missing_portrait(&self) -> Option<&str> {
        self.missing.as_deref()
    }

    /// The size of every layer, pixels.
    pub fn size(&self) -> (u16, u16) {
        self.size
    }

    /// How many pictures.
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// The layer of `kind` as `faction` has it. A role that only the other faction has a picture of
    /// (something captured) shows that one: there is no other model of it. `None` when nobody has one,
    /// and for `Neutral`.
    pub fn layer(&self, faction: Faction, kind: Kind) -> Option<u8> {
        let own = rank(faction)?;
        let of = |f: u8| {
            self.layers
                .binary_search_by_key(&(f, kind), |(of, _)| *of)
                .ok()
                .map(|i| self.layers[i].1)
        };
        of(own).or_else(|| of(1 - own))
    }
}

/// What the HUD draws its pictures with: the set, whose pictures the deck shows and the tint of the team
/// area.
#[derive(Clone, Copy, Debug)]
pub struct Pictures<'a> {
    pub set: &'a PictureSet,
    /// The local player's faction.
    pub faction: Faction,
    /// [`tint`] of the local player's colour.
    pub tint: Color,
}

impl Pictures<'_> {
    /// The layer of `kind` as the local player's faction has it.
    pub fn layer(&self, kind: Kind) -> Option<u8> {
        self.set.layer(self.faction, kind)
    }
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

/// Draws `layer` over the whole of `rect`, cut to its shape and never stretched, its team area in `tint`.
pub fn draw(ui: &mut Ui, rect: Rect, layer: u8, tint: Color, framing: &Framing) {
    ui.picture(rect, layer, tint, framing.zoom(), framing.point());
}

/// Draws what `layer` shows as a portrait over the whole of `rect`: its upright picture, round the head or the front
/// where `rect` is narrower than it, or its card where there is none. Never stretched, its team area in `tint`.
pub fn draw_portrait(ui: &mut Ui, rect: Rect, set: &PictureSet, layer: u8, tint: Color) {
    let (w, h) = set.portrait_size;
    let upright = set.portrait(layer).is_some_and(|texels| {
        ui.set_portrait(usize::from(layer), (w.into(), h.into()), texels)
            .is_ok()
    });
    match upright {
        true => ui.portrait(rect, tint, 1.0, (set.portrait_focus(layer), 0.5)),
        false => draw(ui, rect, layer, tint, &material().portrait_framing),
    }
}

#[cfg(test)]
mod tests;
