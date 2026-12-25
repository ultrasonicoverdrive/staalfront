//! The sprite atlas of the effects (WP11.12s): what `fx_manifest.ron` says about `fx_atlas.png`, read
//! and checked here so the generator, the renderer and the game share one set of types (WP11.11q1a).
//! The generator (`tools/sf_fx_gen`) writes the manifest with these types' names; the engine reads it
//! with [`SpriteAtlas::from_manifest`], which refuses a file whose cells leave the picture, overlap,
//! or contradict their own frame counts. The events that use the entries are in
//! [`crate::sprite_table`]; the rules are in `docs/rules/sprite_look.md`.
//!
//! ```
//! use sf_data::sprites::SpriteAtlas;
//!
//! let atlas = SpriteAtlas::embedded();
//! assert_eq!(atlas.size, (2048, 1024));
//! assert!(atlas.entry("muzzle_rifle").is_some());
//! ```

use std::fmt;

use serde::Deserialize;

/// The shipped manifest, compiled in like the other tables.
pub const EMBEDDED_MANIFEST: &str = include_str!("../../../assets/fx/fx_manifest.ron");

/// The least clear border round a frame, texels: two mip levels of averaging (`docs/pipeline/fx_gen.md`).
pub const MIN_GUTTER: u32 = 4;

/// The largest side of the picture, texels: what a GPU without extra limits takes.
pub const MAX_ATLAS_PX: u32 = 8192;

/// How the colour of an image goes with its alpha.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Alpha {
    /// RGB is the light itself, already times the cover: blend `One, OneMinusSrcAlpha`.
    Premultiplied,
}

/// What a sprite of the atlas shows (WP11.12s).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum SpriteKind {
    Dot,
    Fireball,
    Flame,
    Earth,
    Wisp,
    Dust,
    Chunk,
    Spark,
    Ember,
    MuzzleRifle,
    MuzzleMachineGun,
    MuzzleCannon,
}

impl SpriteKind {
    /// True when the frames are moments of one thing, not variants to choose from.
    pub fn is_book(self) -> bool {
        matches!(
            self,
            Self::Fireball | Self::Flame | Self::Earth | Self::Wisp | Self::Dust
        )
    }

    /// True when it is looked through in slices: it needs a thickness (`thick_pct` of the generator's
    /// config), or nothing is drawn.
    pub fn is_cloud(self) -> bool {
        matches!(self, Self::Fireball | Self::Earth | Self::Wisp | Self::Dust)
    }

    /// True for the three muzzle flashes: the entries that are never dropped to save fill.
    pub fn is_muzzle(self) -> bool {
        matches!(
            self,
            Self::MuzzleRifle | Self::MuzzleMachineGun | Self::MuzzleCannon
        )
    }
}

/// How the engine may turn a sprite.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Turn {
    /// Any way.
    Free,
    /// It stands up; only mirrored left and right.
    Upright,
    /// Its +x lies along a direction on the screen (the barrel, the velocity).
    Along,
}

/// One entry of the sprite atlas. Frame `i` starts at cell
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

impl SpriteEntry {
    /// The cell of frame `i` (its top left corner, in cells), for an `i` under `frames` of a checked atlas.
    pub fn frame_cell(&self, i: u32) -> (u32, u32) {
        (
            self.cell.0 + i % self.columns * self.span.0,
            self.cell.1 + i / self.columns * self.span.1,
        )
    }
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

/// Why a manifest was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpriteError(pub String);

impl fmt::Display for SpriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fx_manifest.ron sprite_atlas: {}", self.0)
    }
}

impl std::error::Error for SpriteError {}

fn err<T>(message: impl Into<String>) -> Result<T, SpriteError> {
    Err(SpriteError(message.into()))
}

/// The one field of the whole manifest this reader wants; the rest (decals, craters, flipbooks) is
/// read by their own readers, and a field this struct does not name is ignored.
#[derive(Deserialize)]
struct ManifestSprites {
    sprite_atlas: SpriteAtlas,
}

impl SpriteAtlas {
    /// Reads the `sprite_atlas` of a manifest text and checks it.
    pub fn from_manifest(text: &str) -> Result<SpriteAtlas, SpriteError> {
        let m: ManifestSprites = ron::from_str(text).map_err(|e| SpriteError(e.to_string()))?;
        m.sprite_atlas.check()?;
        Ok(m.sprite_atlas)
    }

    /// The shipped atlas. Panics if the shipped manifest is wrong (a test reads it).
    pub fn embedded() -> SpriteAtlas {
        SpriteAtlas::from_manifest(EMBEDDED_MANIFEST)
            .unwrap_or_else(|e| panic!("assets/fx/fx_manifest.ron: {e}"))
    }

    /// The entry of this name.
    pub fn entry(&self, name: &str) -> Option<&SpriteEntry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// The first entry of this kind: how the streaks find the spark and the fires the flame.
    pub fn of_kind(&self, kind: SpriteKind) -> Option<&SpriteEntry> {
        self.entries.iter().find(|e| e.kind == kind)
    }

    /// Checks the atlas against itself: every frame inside the picture, no two frames on the same
    /// cell, and each entry's numbers agreeing with its kind. The message names the entry.
    pub fn check(&self) -> Result<(), SpriteError> {
        if self.file.is_empty() {
            return err("file is empty");
        }
        if self.size.0 == 0 || self.size.1 == 0 {
            return err(format!("size must not be 0, it is {:?}", self.size));
        }
        if self.size.0 > MAX_ATLAS_PX || self.size.1 > MAX_ATLAS_PX {
            return err(format!(
                "size must be at most {MAX_ATLAS_PX}, it is {:?}",
                self.size
            ));
        }
        if self.cell_px == 0 {
            return err("cell_px must not be 0");
        }
        if !self.size.0.is_multiple_of(self.cell_px) || !self.size.1.is_multiple_of(self.cell_px) {
            return err(format!(
                "size {:?} is not a whole number of cells of {} px",
                self.size, self.cell_px
            ));
        }
        if self.gutter < MIN_GUTTER {
            return err(format!(
                "gutter must be at least {MIN_GUTTER} texels (two mip levels), it is {}",
                self.gutter
            ));
        }
        if self.gutter >= self.cell_px.div_ceil(2) {
            return err(format!(
                "gutter {} leaves no picture in a cell of {} px",
                self.gutter, self.cell_px
            ));
        }
        if self.entries.is_empty() {
            return err("there are no entries");
        }
        let cells = (self.size.0 / self.cell_px, self.size.1 / self.cell_px);
        // One flag per cell: a second claim on a cell is an overlap.
        let mut taken = vec![false; (cells.0 * cells.1) as usize];
        for (n, e) in self.entries.iter().enumerate() {
            if e.name.is_empty() {
                return err(format!("entry {n} has no name"));
            }
            if self.entries[..n].iter().any(|o| o.name == e.name) {
                return err(format!("entry \"{}\" is there twice", e.name));
            }
            let who = |what: &str| format!("\"{}\": {what}", e.name);
            if e.span.0 == 0 || e.span.1 == 0 {
                return err(who("span must not be 0"));
            }
            if e.columns == 0 {
                return err(who("columns must not be 0"));
            }
            if e.frames == 0 {
                return err(who("frames must not be 0"));
            }
            if e.columns > e.frames {
                return err(who(&format!(
                    "columns {} is more than frames {}",
                    e.columns, e.frames
                )));
            }
            if e.world_mm.0 == 0 || e.world_mm.1 == 0 {
                return err(who("world_mm must not be 0"));
            }
            if e.pivot_pct.0 > 100 || e.pivot_pct.1 > 100 {
                return err(who(&format!(
                    "pivot_pct must be 0 to 100, it is {:?}",
                    e.pivot_pct
                )));
            }
            if (e.kind.is_book() || e.loops) && e.frame_ms == 0 {
                return err(who(
                    "frame_ms must not be 0 for a book or a loop (0 means variants)",
                ));
            }
            if e.loops && e.frames < 2 {
                return err(who("a loop needs at least 2 frames"));
            }
            for i in 0..e.frames {
                // In u64, where no cell, span or count of a u32 can overflow.
                let start = |cell: u32, step: u32, span: u32| {
                    u64::from(cell) + u64::from(step) * u64::from(span)
                };
                let cx = start(e.cell.0, i % e.columns, e.span.0);
                let cy = start(e.cell.1, i / e.columns, e.span.1);
                let (ex, ey) = (cx + u64::from(e.span.0), cy + u64::from(e.span.1));
                if ex > u64::from(cells.0) || ey > u64::from(cells.1) {
                    return err(who(&format!(
                        "frame {i} (cells {cx},{cy} to {ex},{ey}) is outside the picture of {} x {} cells",
                        cells.0, cells.1
                    )));
                }
                for y in cy..ey {
                    for x in cx..ex {
                        let t = &mut taken[(y * u64::from(cells.0) + x) as usize];
                        if *t {
                            return err(who(&format!(
                                "frame {i} lies on cell {x},{y}, which another frame has"
                            )));
                        }
                        *t = true;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bad(from: &str, to: &str) -> Result<SpriteAtlas, SpriteError> {
        assert!(EMBEDDED_MANIFEST.contains(from), "{from}");
        SpriteAtlas::from_manifest(&EMBEDDED_MANIFEST.replacen(from, to, 1))
    }

    fn refused(from: &str, to: &str, says: &str) {
        let e = bad(from, to).expect_err(to).0;
        assert!(e.contains(says), "{to}: {e}");
    }

    /// One row of the manifest, in its order.
    #[rustfmt::skip]
    #[allow(clippy::too_many_arguments)]
    fn row(
        name: &str, kind: SpriteKind, cell: (u32, u32), span: (u32, u32), columns: u32, frames: u32,
        frame_ms: u32, loops: bool, world_mm: (u32, u32), pivot_pct: (u32, u32), turn: Turn, lit: bool,
    ) -> SpriteEntry {
        SpriteEntry {
            name: name.into(), kind, cell, span, columns, frames, frame_ms, loops, world_mm, pivot_pct, turn, lit,
        }
    }

    #[test]
    fn the_shipped_atlas_is_read_and_pinned() {
        let a = SpriteAtlas::embedded();
        assert_eq!(a.file, "fx_atlas.png");
        assert_eq!((a.size, a.cell_px, a.gutter), ((2048, 1024), 128, 4));
        assert_eq!(a.alpha, Alpha::Premultiplied);
        use SpriteKind::{
            Chunk, Dot, Dust, Earth, Ember, Fireball, Flame, MuzzleCannon, MuzzleMachineGun,
            MuzzleRifle, Spark, Wisp,
        };
        use Turn::{Along, Free, Upright};
        #[rustfmt::skip]
        let want = [
            row("earth", Earth, (0, 0), (2, 2), 8, 12, 100, false, (6500, 6500), (50, 95), Upright, true),
            row("flame", Flame, (8, 2), (1, 1), 8, 16, 60, true, (1500, 2500), (50, 95), Upright, false),
            row("fireball", Fireball, (0, 4), (1, 1), 16, 16, 50, false, (3500, 3500), (50, 60), Free, false),
            row("wisp", Wisp, (0, 5), (1, 1), 8, 8, 200, false, (3000, 3000), (50, 50), Upright, true),
            row("dust", Dust, (8, 5), (1, 1), 8, 8, 80, false, (3000, 3000), (50, 60), Upright, true),
            row("chunk", Chunk, (0, 6), (1, 1), 8, 8, 0, false, (400, 400), (50, 50), Free, true),
            row("spark", Spark, (8, 6), (1, 1), 4, 4, 0, false, (600, 100), (90, 50), Along, false),
            row("ember", Ember, (12, 6), (1, 1), 4, 4, 0, false, (150, 150), (50, 50), Free, false),
            row("muzzle_rifle", MuzzleRifle, (0, 7), (1, 1), 4, 4, 0, false, (900, 900), (4, 50), Along, false),
            row("muzzle_machine_gun", MuzzleMachineGun, (4, 7), (1, 1), 4, 4, 0, false, (1100, 1100), (4, 50), Along, false),
            row("muzzle_cannon", MuzzleCannon, (8, 7), (2, 1), 3, 3, 0, false, (3600, 1800), (2, 50), Along, false),
            row("dot", Dot, (14, 7), (1, 1), 1, 1, 0, false, (1000, 1000), (50, 50), Free, false),
        ];
        assert_eq!(a.entries, want);
        assert_eq!(a.entry("earth").unwrap().frame_cell(8), (0, 2));
        assert_eq!(a.of_kind(Flame).unwrap().name, "flame");
    }

    #[test]
    fn the_kinds_are_pinned() {
        for (k, book, cloud, muzzle) in [
            (SpriteKind::Dot, false, false, false),
            (SpriteKind::Fireball, true, true, false),
            (SpriteKind::Flame, true, false, false),
            (SpriteKind::Earth, true, true, false),
            (SpriteKind::Wisp, true, true, false),
            (SpriteKind::Dust, true, true, false),
            (SpriteKind::Chunk, false, false, false),
            (SpriteKind::Spark, false, false, false),
            (SpriteKind::Ember, false, false, false),
            (SpriteKind::MuzzleRifle, false, false, true),
            (SpriteKind::MuzzleMachineGun, false, false, true),
            (SpriteKind::MuzzleCannon, false, false, true),
        ] {
            let is = (k.is_book(), k.is_cloud(), k.is_muzzle());
            assert_eq!(is, (book, cloud, muzzle), "{k:?}");
        }
    }

    #[test]
    fn a_broken_atlas_is_refused() {
        // A cell outside the picture.
        refused(
            "cell: (8, 7), span: (2, 1)",
            "cell: (15, 7), span: (2, 1)",
            "outside the picture",
        );
        refused(
            "size: (2048, 1024)",
            "size: (2048, 896)",
            "outside the picture",
        );
        // Overlap: the flame on the earth.
        refused(
            "cell: (8, 2), span: (1, 1)",
            "cell: (6, 2), span: (1, 1)",
            "another frame",
        );
        // Zeros.
        refused(
            "size: (2048, 1024)",
            "size: (0, 1024)",
            "size must not be 0",
        );
        refused("cell_px: 128", "cell_px: 0", "cell_px must not be 0");
        refused(
            "columns: 8, frames: 12",
            "columns: 0, frames: 12",
            "columns must not be 0",
        );
        refused(
            "columns: 8, frames: 12",
            "columns: 8, frames: 0",
            "frames must not be 0",
        );
        refused("span: (2, 2)", "span: (0, 2)", "span must not be 0");
        refused(
            "world_mm: (6500, 6500)",
            "world_mm: (0, 6500)",
            "world_mm must not be 0",
        );
        // Frames against the rect.
        refused(
            "columns: 8, frames: 12",
            "columns: 13, frames: 12",
            "more than frames",
        );
        refused(
            "cell: (0, 4), span: (1, 1), columns: 16",
            "cell: (1, 4), span: (1, 1), columns: 16",
            "outside the picture",
        );
        // Time.
        refused(
            "frames: 16, frame_ms: 60",
            "frames: 16, frame_ms: 0",
            "frame_ms",
        );
        refused(
            "frames: 12, frame_ms: 100",
            "frames: 12, frame_ms: 0",
            "frame_ms",
        );
        // Pivot and gutter.
        refused(
            "pivot_pct: (50, 95), turn: Upright, lit: true",
            "pivot_pct: (50, 101), turn: Upright, lit: true",
            "pivot_pct",
        );
        refused("gutter: 4", "gutter: 3", "gutter");
        refused("gutter: 4", "gutter: 64", "no picture");
        refused("cell_px: 128", "cell_px: 100", "whole number of cells");
        // A name twice, an unknown field, a bad kind.
        refused("name: \"flame\"", "name: \"earth\"", "twice");
        assert!(bad("lit: true", "lit: maybe").is_err());
        assert!(bad("kind: Earth", "kind: Mud").is_err());
        assert!(bad("alpha: Premultiplied", "alpha: Straight").is_err());
    }

    #[test]
    fn numbers_that_would_overflow_are_refused() {
        // In u32 the end of such a frame wraps to 0, inside the picture.
        refused(
            "cell: (8, 7), span: (2, 1)",
            "cell: (4294967295, 7), span: (1, 1)",
            "outside the picture",
        );
        refused(
            "cell: (8, 7), span: (2, 1)",
            "cell: (8, 7), span: (4294967295, 4294967295)",
            "outside the picture",
        );
        refused("gutter: 4", "gutter: 2147483648", "no picture");
        refused(
            "size: (2048, 1024)",
            "size: (4294967168, 4294967168)",
            "at most 8192",
        );
    }

    #[test]
    fn a_loop_needs_two_frames() {
        refused(
            "columns: 1, frames: 1, frame_ms: 0, loops: false",
            "columns: 1, frames: 1, frame_ms: 50, loops: true",
            "at least 2 frames",
        );
    }

    #[test]
    fn the_other_parts_of_the_manifest_are_not_this_readers_business() {
        // Only the sprite atlas is read: the decal, crater and flipbook parts may change freely.
        let text = EMBEDDED_MANIFEST.replacen("flipbooks: [", "flipbooks_next: [", 1);
        assert!(SpriteAtlas::from_manifest(&text).is_ok());
    }
}
