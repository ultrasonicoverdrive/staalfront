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
use sf_ui::{Atlas, AtlasRect, Color, Rect, Ui, atlas};

/// One picture in the atlas: the colour picture and the team mask under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub color: AtlasRect,
    pub mask: AtlasRect,
}

/// One role's picture in the set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    kind: Kind,
    sprite: Sprite,
}

/// Rows of the two blocks of the atlas the pictures live in ([`PictureRoom`]), without the margin.
/// Engine constants (texture sizes, not a look). `SMALL_ROWS` holds 25 pictures and their masks at
/// the wells of a 1080p window at any UI scale and of a 1440p one up to scale 1.5; `LARGE_ROWS` up to
/// about 140 x 102 (a 4K window at scale 2). Together with the skin, the cursors and the minimap they
/// leave over 400 of the atlas's 2048 rows for glyphs.
const SMALL_ROWS: u32 = 342;
const LARGE_ROWS: u32 = 838;
/// Width of a block: the whole atlas less the margin.
const BLOCK_WIDTH: u32 = atlas::WIDTH - 2 * atlas::PAD;

/// The room of the build pictures in a UI atlas: at most two blocks, each taken once and written
/// again for every size and faction. The atlas cannot free room, so a set never takes room of its
/// own: however often the well changes size, no more than these two blocks are ever used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PictureRoom {
    small: Option<AtlasRect>,
    large: Option<AtlasRect>,
}

/// How many bitmaps of `size` stand side by side and one under the other in a block `rows` high,
/// each with its margin.
fn cells(rows: u32, size: (u16, u16)) -> (u32, u32) {
    let pad = 2 * atlas::PAD;
    (
        (BLOCK_WIDTH + pad) / (u32::from(size.0) + pad),
        (rows + pad) / (u32::from(size.1) + pad),
    )
}

/// The largest size of the shape of `asked`, and not above it, at which `n` bitmaps fit a block
/// `rows` high.
fn fit(rows: u32, n: u32, asked: (u16, u16)) -> (u16, u16) {
    let (w, h) = (u32::from(asked.0.max(1)), u32::from(asked.1.max(1)));
    (1..=w)
        .rev()
        .map(|x| (x as u16, ((h * x + w / 2) / w).max(1) as u16))
        .find(|&s| {
            let (cols, lines) = cells(rows, s);
            cols * lines >= n
        })
        .unwrap_or((1, 1))
}

impl PictureRoom {
    /// The block for `n` bitmaps of `asked` pixels and the size they get in it: the small block when
    /// it holds them, else the large one, else (the atlas has no room for a large one) the size that
    /// fits the block there is. `None` when the atlas has no room for any block.
    fn take(
        &mut self,
        atlas: &mut Atlas,
        n: u32,
        asked: (u16, u16),
    ) -> Option<(AtlasRect, (u16, u16))> {
        if fit(SMALL_ROWS, n, asked) != asked {
            self.large = self.large.or_else(|| atlas.alloc(BLOCK_WIDTH, LARGE_ROWS));
            if let Some(b) = self.large {
                return Some((b, fit(LARGE_ROWS, n, asked)));
            }
        }
        if self.small.is_none() && self.large.is_none() {
            self.small = atlas.alloc(BLOCK_WIDTH, SMALL_ROWS);
        }
        let b = self.small.or(self.large)?;
        Some((b, fit(b.h, n, asked)))
    }
}

/// The tile pictures of one faction, packed into a UI atlas.
#[derive(Clone, Debug, PartialEq)]
pub struct TilePictures {
    faction: Faction,
    /// The size asked for: the tile's well, pixels.
    asked: (u16, u16),
    /// The size of every picture in the atlas: `asked`, or less when the block cannot hold that.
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

/// Reads the master picture `file` (the recipe's largest size): RGBA8, the picture over its mask.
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

impl TilePictures {
    /// [`TilePictures::load_in`] with the shipped manifest, at the recipe's tile size (60 x 44), in a
    /// room of its own.
    pub fn load(
        assets: &Path,
        defs: &UnitDefs,
        faction: Faction,
        atlas: &mut Atlas,
    ) -> Result<TilePictures, String> {
        Self::load_in(
            assets,
            &Manifest::embedded(),
            defs,
            faction,
            atlas,
            &mut PictureRoom::default(),
            Recipe::embedded().tile_size(),
        )
    }

    /// Reads the picture of every role `faction` has an entry for in `manifest` from
    /// `assets/ui/pictures/`, filters it from the master size down to `asked` (the exact size of the
    /// tile's well, so the picture is drawn 1:1; less when the well is too large for the atlas) and
    /// writes all of them, picture and mask, into `room`, over the set that was there. The atlas
    /// changes once, in one rectangle. Fails, with the atlas and the set in it as they were, on a file
    /// that cannot be read or has the wrong size, on a role the definitions do not have, and when the
    /// atlas has no room.
    pub fn load_in(
        assets: &Path,
        manifest: &Manifest,
        defs: &UnitDefs,
        faction: Faction,
        atlas: &mut Atlas,
        room: &mut PictureRoom,
        asked: (u16, u16),
    ) -> Result<TilePictures, String> {
        let asked = (asked.0.max(1), asked.1.max(1));
        let master = Recipe::embedded().largest();
        let mut entries = entries(manifest, defs, faction)?;
        entries.sort_by_key(|(kind, _)| *kind);
        let n = 2 * entries.len() as u32;
        // The files first: a set that cannot be read leaves the atlas alone.
        let masters = entries
            .iter()
            .map(|(_, e)| read_master(assets, &e.file_of(master), master))
            .collect::<Result<Vec<_>, _>>()?;
        let (block, size) = room
            .take(atlas, n, asked)
            .ok_or("the UI atlas has no room for the pictures")?;
        let (w, h) = (u32::from(size.0), u32::from(size.1));
        let (cols, _) = cells(block.h, size);
        let pad = 2 * atlas::PAD;
        // The whole block is written, so nothing of a former set stays between the pictures.
        let mut buf = vec![0u8; (block.w * block.h * 4) as usize];
        let mut put = |i: u32, pixels: &[u8]| -> AtlasRect {
            let (x, y) = (i % cols * (w + pad), i / cols * (h + pad));
            let line = (w * 4) as usize;
            for (row, src) in pixels.chunks_exact(line).enumerate() {
                let at = (((y + row as u32) * block.w + x) * 4) as usize;
                buf[at..at + line].copy_from_slice(src);
            }
            AtlasRect {
                x: block.x + x,
                y: block.y + y,
                w,
                h,
            }
        };
        let (mw, mh) = (u32::from(master.0), u32::from(master.1));
        let half = (mw * mh * 4) as usize;
        let mut slots = Vec::with_capacity(entries.len());
        for (i, ((kind, _), px)) in (0u32..).zip(entries.iter().zip(&masters)) {
            let color = put(2 * i, &box_filter(&px[..half], mw, mh, w, h));
            let mask = put(2 * i + 1, &box_filter(&px[half..], mw, mh, w, h));
            slots.push(Slot {
                kind: *kind,
                sprite: Sprite { color, mask },
            });
        }
        atlas.write(block, &buf);
        Ok(TilePictures {
            faction,
            asked,
            size,
            slots,
        })
    }

    /// The well this set was made for, pixels.
    pub fn asked(&self) -> (u16, u16) {
        self.asked
    }

    /// Keeps the pictures as they are for a well of `asked` pixels (they could not be read again).
    pub(crate) fn keep_for(&mut self, asked: (u16, u16)) {
        self.asked = asked;
    }

    /// Whose pictures these are.
    pub fn faction(&self) -> Faction {
        self.faction
    }

    /// The size of every picture in the atlas, pixels.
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

/// The master file of every picture of both factions, from the shipped tables.
fn master_files() -> Vec<((Faction, Kind), String)> {
    let (manifest, defs) = (Manifest::embedded(), UnitDefs::embedded());
    let largest = Recipe::embedded().largest();
    [Faction::Meridian, Faction::Veyran]
        .into_iter()
        .flat_map(|f| {
            let all = entries(&manifest, &defs, f).unwrap_or_default();
            all.into_iter()
                .map(move |(kind, e)| ((f, kind), e.file_of(largest)))
        })
        .collect()
}

/// The master file of the picture of `kind` as `faction` has it, from `files` ([`master_files`]). A role that only the other faction has a
/// picture of (something captured) shows that one: there is no other model of it. `None` when nobody has
/// one, and for `Neutral`.
fn master_file(files: &[((Faction, Kind), String)], faction: Faction, kind: Kind) -> Option<&str> {
    let of = |f: Faction| {
        let file = files.iter().find(|(of, _)| *of == (f, kind));
        file.map(|(_, name)| name.as_str())
    };
    let other = match faction {
        Faction::Meridian => Faction::Veyran,
        Faction::Veyran => Faction::Meridian,
        Faction::Neutral => return None,
    };
    of(faction).or_else(|| of(other))
}

/// The large picture of the one selected thing, of any faction (WP11.17i part two): one room in the atlas
/// for the whole run, as large as a master picture and its mask beside each other, filled again only when
/// the kind, its faction or the size changes. The file is read when the kind changes; the pixels are kept,
/// so another size only filters them again. A size above the master's is drawn stretched: there is no
/// finer picture.
#[derive(Clone, Debug, Default)]
pub struct Portrait {
    room: Option<AtlasRect>,
    master: (u16, u16),
    /// The master files, listed once when the room is taken: no table is read in a frame.
    files: Vec<((Faction, Kind), String)>,
    source: Option<Source>,
    /// What stands in the room: its size and where.
    made: Option<((u16, u16), Sprite)>,
    /// The things without a large picture: there is none, or its file cannot be read (said once each, and
    /// not tried again).
    without: Vec<(Faction, Kind)>,
    /// How often a file was read and the room was filled (tests: not every frame).
    pub(crate) reads: u32,
    pub(crate) fills: u32,
}

/// The master the portrait was made from.
#[derive(Clone, Debug)]
struct Source {
    of: (Faction, Kind),
    pixels: Vec<u8>,
}

impl Portrait {
    /// Takes the room in `atlas`. An atlas without room for it leaves the portrait to the deck's picture.
    pub fn reserve(atlas: &mut Atlas) -> Portrait {
        let master = Recipe::embedded().largest();
        let (w, h) = (u32::from(master.0), u32::from(master.1));
        Portrait {
            room: atlas.alloc(2 * w + 2 * atlas::PAD, h),
            master,
            files: master_files(),
            ..Portrait::default()
        }
    }

    /// The picture of `kind` as `faction` has it at `size` pixels, made now when the room holds another.
    /// `None` when the kind has no picture or its file cannot be read.
    pub fn sprite(
        &mut self,
        atlas: &mut Atlas,
        assets: &Path,
        (faction, kind): (Faction, Kind),
        size: (u16, u16),
    ) -> Option<Sprite> {
        let room = self.room?;
        let of = (faction, kind);
        if self.without.contains(&of) {
            return None;
        }
        if self.source.as_ref().is_none_or(|s| s.of != of) {
            let file = master_file(&self.files, faction, kind);
            let pixels = file.and_then(|file| {
                self.reads += 1;
                read_master(assets, file, self.master)
                    .map_err(|e| eprintln!("sf_game: the large picture: {e}"))
                    .ok()
            });
            let Some(pixels) = pixels else {
                self.without.push(of);
                return None;
            };
            (self.source, self.made) = (Some(Source { of, pixels }), None);
        }
        let pixels = &self.source.as_ref()?.pixels;
        let size = match size.0 > self.master.0 || size.1 > self.master.1 {
            true => self.master,
            false => (size.0.max(1), size.1.max(1)),
        };
        if let Some((_, sprite)) = self.made.filter(|m| m.0 == size) {
            return Some(sprite);
        }
        self.fills += 1;
        let (mw, mh) = (u32::from(self.master.0), u32::from(self.master.1));
        let (w, h) = (u32::from(size.0), u32::from(size.1));
        // The whole room is written, so nothing of a larger picture stays beside this one.
        let mut buf = vec![0u8; (room.w * room.h * 4) as usize];
        let line = (w * 4) as usize;
        let mask_x = mw + 2 * atlas::PAD;
        let (color, mask) = pixels.split_at((mw * mh * 4) as usize);
        for (x, half) in [(0, color), (mask_x, mask)] {
            let small = box_filter(half, mw, mh, w, h);
            for (row, src) in small.chunks_exact(line).enumerate() {
                let at = ((row as u32 * room.w + x) * 4) as usize;
                buf[at..at + line].copy_from_slice(src);
            }
        }
        atlas.write(room, &buf);
        let at = |x: u32| AtlasRect {
            x: room.x + x,
            y: room.y,
            w,
            h,
        };
        let sprite = Sprite {
            color: at(0),
            mask: at(mask_x),
        };
        self.made = Some((size, sprite));
        Some(sprite)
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

/// Draws `sprite` over the whole `well`: the picture as it is, then its team mask times `tint` over
/// it. The set is made at the well's own size, so this is 1:1; only while the well is changing size
/// (`picture_settle_frames` of `hud.ron`) or when it is too large for the atlas is it stretched.
pub fn draw(ui: &mut Ui, well: Rect, sprite: Sprite, tint: Color) {
    ui.sprite(well, sprite.color, Color::WHITE);
    ui.sprite(well, sprite.mask, tint);
}

#[cfg(test)]
mod tests;
