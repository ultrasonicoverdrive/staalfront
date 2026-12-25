//! The decal atlas (WP11.11e): one RGBA8 sRGB picture (straight alpha) with a rectangle per decal, and
//! the list of those rectangles.
//!
//! Two sources, one shape:
//!
//! * **The files of `tools/sf_fx_gen`** (WP11.12f): `ground_decals.png` and the manifest
//!   `fx_manifest.ron`, named in `decal_look.ron`. [`DecalAtlas::from_parts`] reads the manifest's
//!   `decal_atlas` table (the same field names as `sf_fx_gen::manifest`; its `flipbooks` are not read
//!   here) and checks it against the picture.
//! * **A placeholder** that the engine draws itself from the colours of `decal_look.ron`
//!   ([`DecalAtlas::placeholder`]): soft blobs of the right colours, so the game has decals before the
//!   files exist and when they are missing or wrong ([`DecalAtlas::load`] says why it fell back).
//!
//! Every entry has a one-kind-per-entry `kind`, a rectangle in texels without padding, its size on the
//! ground in millimetres, and whether it repeats along its height (`tile_y`).

use std::path::Path;

use serde::Deserialize;
use sf_data::decal_look::{DecalLook, PlaceholderColours, Relief};

use crate::texture::BaseTexture;

/// What a decal is. The names are the manifest's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum DecalKind {
    /// A pad under a structure.
    Apron,
    /// A burnt patch.
    Scorch,
    /// A hollow with a rim.
    Crater,
    /// A strip of track marks that repeats along its height.
    Track,
}

impl DecalKind {
    /// The four kinds, in the order the checks run.
    pub const ALL: [DecalKind; 4] = [
        DecalKind::Apron,
        DecalKind::Scorch,
        DecalKind::Crater,
        DecalKind::Track,
    ];
}

/// One rectangle of the atlas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtlasEntry {
    pub name: String,
    pub kind: DecalKind,
    /// `[x, y, w, h]` in texels, without the padding.
    pub rect: [u32; 4],
    /// The size on the ground, millimetres `[across, along]`.
    pub world_mm: [u32; 2],
    /// Whether it repeats along its height (rows wrap inside the rectangle).
    pub tile_y: bool,
}

/// Which shells a relief crater is of (WP11.20c). The names are the manifest's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum CraterClass {
    Small,
    Medium,
    Large,
}

/// The craters as relief (WP11.20c): RGBA8 linear, RG = normal, B = height, A = cover.
#[derive(Clone, Debug)]
pub struct CraterRelief {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Class and `[x, y, w, h]` in texels of every picture, cut off where `look.fringe` ends.
    pub entries: Vec<(CraterClass, [u32; 4])>,
    /// Half a picture's side over the radius of its rim.
    pub spread: f32,
    /// The range of B under and over the ground, in half sides of a picture.
    pub low: f32,
    pub high: f32,
    /// How they are drawn.
    pub look: Relief,
}

impl CraterRelief {
    /// The normalised rectangle of picture `i`, its left and right changed over with `mirrored`.
    pub fn uv_rect(&self, i: usize, mirrored: bool) -> [f32; 4] {
        let [x, y, w, h] = self.entries[i].1;
        let (aw, ah) = (self.width as f32, self.height as f32);
        let (u0, u1) = (x as f32 / aw, (x + w) as f32 / aw);
        let (u0, u1) = if mirrored { (u1, u0) } else { (u0, u1) };
        [u0, y as f32 / ah, u1, (y + h) as f32 / ah]
    }

    /// Reads the picture and its part of the manifest and checks them against each other.
    pub fn from_parts(png: &[u8], manifest: &str, look: &Relief) -> Result<CraterRelief, String> {
        let file = crater_file(manifest)?;
        let base =
            BaseTexture::decode(png, Some("image/png")).map_err(|e| format!("craters: {e}"))?;
        if (base.width(), base.height()) != file.size {
            return Err("craters: the picture has not the size of the manifest".to_owned());
        }
        let mut entries: Vec<_> = file
            .entries
            .iter()
            .map(|e| (e.class, [e.rect.x, e.rect.y, e.rect.w, e.rect.h]))
            .collect();
        for (_, [x, y, w, h]) in &entries {
            if *w == 0
                || *h == 0
                || x.checked_add(*w).is_none_or(|r| r > base.width())
                || y.checked_add(*h).is_none_or(|b| b > base.height())
            {
                return Err("craters: an entry lies outside the picture".to_owned());
            }
        }
        for class in [CraterClass::Small, CraterClass::Medium, CraterClass::Large] {
            if !entries.iter().any(|e| e.0 == class) {
                return Err(format!("craters: no entry of class {class:?}"));
            }
        }
        if file.spread_pct < 100 || file.low_pct == 0 || file.high_pct == 0 {
            return Err("craters: spread or height range out of range".to_owned());
        }
        // Only the middle is drawn, as far as the earth reaches: every pixel of a quad costs.
        let whole = file.spread_pct as f32 / 100.0;
        let side = entries[0].1[2];
        if entries
            .iter()
            .any(|(_, [_, _, w, h])| *w != side || *h != side)
        {
            return Err("craters: the pictures are not all of one size".to_owned());
        }
        let off = (side as f32 * 0.5 * (1.0 - look.fringe.1 / whole)).max(0.0) as u32;
        for (_, rect) in &mut entries {
            let [x, y, w, h] = *rect;
            *rect = [x + off, y + off, w - 2 * off, h - 2 * off];
        }
        let kept = (side - 2 * off) as f32 / side as f32;
        Ok(CraterRelief {
            width: base.width(),
            height: base.height(),
            rgba: base.rgba().to_vec(),
            entries,
            spread: whole * kept,
            low: file.low_pct as f32 / 100.0 / kept,
            high: file.high_pct as f32 / 100.0 / kept,
            look: *look,
        })
    }
}

fn crater_file(manifest: &str) -> Result<CraterFile, String> {
    ron::from_str::<CraterManifest>(manifest)
        .map(|m| m.crater_atlas)
        .map_err(|e| format!("manifest: {e}"))
}

/// The picture and its entries.
#[derive(Clone, Debug)]
pub struct DecalAtlas {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, RGBA8 sRGB, straight alpha, rows top to bottom.
    pub rgba: Vec<u8>,
    pub entries: Vec<AtlasEntry>,
    /// The relief craters; without them the flat ones of `entries` are drawn.
    pub craters: Option<CraterRelief>,
}

/// The padding the placeholder leaves round every entry, texels.
pub const PLACEHOLDER_PADDING: i32 = 4;

#[derive(Deserialize)]
struct RectFile {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

#[derive(Deserialize)]
struct EntryFile {
    name: String,
    kind: DecalKind,
    rect: RectFile,
    world_mm: (u32, u32),
    tile_y: bool,
}

#[derive(Deserialize)]
struct AtlasFile {
    size: (u32, u32),
    entries: Vec<EntryFile>,
}

#[derive(Deserialize)]
struct ManifestFile {
    decal_atlas: AtlasFile,
}

#[derive(Deserialize)]
struct CraterEntryFile {
    class: CraterClass,
    rect: RectFile,
}

#[derive(Deserialize)]
struct CraterFile {
    file: String,
    size: (u32, u32),
    spread_pct: u32,
    low_pct: u32,
    high_pct: u32,
    entries: Vec<CraterEntryFile>,
}

#[derive(Deserialize)]
struct CraterManifest {
    crater_atlas: CraterFile,
}

impl DecalAtlas {
    /// The entry indices of one kind, in file order.
    pub fn of_kind(&self, kind: DecalKind) -> impl Iterator<Item = usize> + '_ {
        self.entries
            .iter()
            .enumerate()
            .filter(move |(_, e)| e.kind == kind)
            .map(|(i, _)| i)
    }

    /// The normalised rectangle of entry `i`: `[u0, v0, u1, v1]`.
    pub fn uv_rect(&self, i: usize) -> [f32; 4] {
        let [x, y, w, h] = self.entries[i].rect;
        let (aw, ah) = (self.width as f32, self.height as f32);
        [
            x as f32 / aw,
            y as f32 / ah,
            (x + w) as f32 / aw,
            (y + h) as f32 / ah,
        ]
    }

    /// Reads a PNG and its manifest and checks them against each other: the picture's size is the
    /// manifest's, every rectangle lies inside it, no side is zero, and every kind has an entry.
    pub fn from_parts(png: &[u8], manifest: &str) -> Result<DecalAtlas, String> {
        let file: ManifestFile = ron::from_str(manifest).map_err(|e| format!("manifest: {e}"))?;
        let base = BaseTexture::decode(png, Some("image/png")).map_err(|e| format!("png: {e}"))?;
        let atlas = file.decal_atlas;
        if (base.width(), base.height()) != atlas.size {
            return Err(format!(
                "the picture is {} x {} but the manifest says {} x {}",
                base.width(),
                base.height(),
                atlas.size.0,
                atlas.size.1
            ));
        }
        let entries: Vec<AtlasEntry> = atlas
            .entries
            .into_iter()
            .map(|e| AtlasEntry {
                name: e.name,
                kind: e.kind,
                rect: [e.rect.x, e.rect.y, e.rect.w, e.rect.h],
                world_mm: [e.world_mm.0, e.world_mm.1],
                tile_y: e.tile_y,
            })
            .collect();
        let out = DecalAtlas {
            width: base.width(),
            height: base.height(),
            rgba: base.rgba().to_vec(),
            entries,
            craters: None,
        };
        out.check()?;
        Ok(out)
    }

    /// The checks of [`DecalAtlas::from_parts`], also run on the placeholder by a test.
    pub fn check(&self) -> Result<(), String> {
        for e in &self.entries {
            let [x, y, w, h] = e.rect;
            if w == 0 || h == 0 || e.world_mm[0] == 0 || e.world_mm[1] == 0 {
                return Err(format!("entry {} has a side of zero", e.name));
            }
            if x.checked_add(w).is_none_or(|r| r > self.width)
                || y.checked_add(h).is_none_or(|b| b > self.height)
            {
                return Err(format!("entry {} lies outside the picture", e.name));
            }
        }
        for kind in DecalKind::ALL {
            if self.of_kind(kind).next().is_none() {
                return Err(format!("no entry of kind {kind:?}"));
            }
        }
        if self.rgba.len() != self.width as usize * self.height as usize * 4 {
            return Err("the picture has the wrong number of bytes".to_owned());
        }
        Ok(())
    }

    /// The atlas `look` names under `assets`, or the placeholder and the reason for it: the look names no
    /// atlas, a file cannot be read, or the files do not agree. When only the relief of the craters fails, the atlas
    /// without it and the reason. The reason ends with what is drawn instead.
    pub fn load(look: &DecalLook, assets: &Path) -> (DecalAtlas, Option<String>) {
        let Some(files) = &look.atlas else {
            return (DecalAtlas::placeholder(&look.placeholder), None);
        };
        // The craters are a picture of their own: without it only they are the flat ones of before.
        let craters = |manifest: &str| -> Result<CraterRelief, String> {
            // Beside the manifest, as the other picture is.
            let name = crater_file(manifest)?.file;
            let path = assets.join(&files.manifest).with_file_name(&name);
            let png = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
            CraterRelief::from_parts(&png, manifest, &look.relief)
        };
        let read = || -> Result<(DecalAtlas, Option<String>), String> {
            let png = std::fs::read(assets.join(&files.png))
                .map_err(|e| format!("{}: {e}", files.png))?;
            let manifest = std::fs::read_to_string(assets.join(&files.manifest))
                .map_err(|e| format!("{}: {e}", files.manifest))?;
            let mut atlas = DecalAtlas::from_parts(&png, &manifest)?;
            let mut why = None;
            if look.relief.enabled {
                match craters(&manifest) {
                    Ok(relief) => atlas.craters = Some(relief),
                    Err(e) => why = Some(format!("{e}; the craters are drawn flat")),
                }
            }
            Ok((atlas, why))
        };
        match read() {
            Ok(read) => read,
            Err(e) => (
                DecalAtlas::placeholder(&look.placeholder),
                Some(format!("{e}; drawing the placeholder atlas")),
            ),
        }
    }

    /// The placeholder: one apron, two scorch marks, two craters and one track strip, drawn from the
    /// colours. Soft round blobs with irregular edges (a value noise with its own hash, no floats that
    /// differ between platforms except `sqrt`), so the picture is the same on every machine.
    pub fn placeholder(colours: &PlaceholderColours) -> DecalAtlas {
        let (width, height) = (512u32, 256u32);
        let entry = |name: &str, kind, x, y, w, h, mm: [u32; 2], tile_y| AtlasEntry {
            name: name.to_owned(),
            kind,
            rect: [x, y, w, h],
            world_mm: mm,
            tile_y,
        };
        let entries = vec![
            entry(
                "apron_p",
                DecalKind::Apron,
                4,
                4,
                128,
                128,
                [12000, 12000],
                false,
            ),
            entry(
                "scorch_p1",
                DecalKind::Scorch,
                140,
                4,
                64,
                64,
                [3600, 3600],
                false,
            ),
            entry(
                "scorch_p2",
                DecalKind::Scorch,
                212,
                4,
                64,
                64,
                [3600, 3600],
                false,
            ),
            entry(
                "crater_p1",
                DecalKind::Crater,
                284,
                4,
                96,
                96,
                [4000, 4000],
                false,
            ),
            entry(
                "crater_p2",
                DecalKind::Crater,
                388,
                4,
                96,
                96,
                [4000, 4000],
                false,
            ),
            entry(
                "track_p",
                DecalKind::Track,
                4,
                140,
                32,
                64,
                [3200, 6400],
                true,
            ),
        ];
        let bleed = colours.apron;
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[bleed.0, bleed.1, bleed.2, 0]);
        }
        for (seed, e) in entries.iter().enumerate() {
            let [x, y, w, h] = e.rect.map(|v| v as i32);
            let pad = PLACEHOLDER_PADDING;
            for ty in (y - pad)..(y + h + pad) {
                for tx in (x - pad)..(x + w + pad) {
                    let (lx, mut ly) = (tx - x, ty - y);
                    if e.tile_y {
                        ly = ly.rem_euclid(h);
                    }
                    let inside = (0..w).contains(&lx) && (0..h).contains(&ly);
                    let (base, alpha) = if inside {
                        let u = (lx as f32 + 0.5) / w as f32;
                        let v = (ly as f32 + 0.5) / h as f32;
                        texel(e.kind, u, v, seed as u32 + 1, colours)
                    } else {
                        (kind_colour(e.kind, colours), 0)
                    };
                    let at = (ty as usize * width as usize + tx as usize) * 4;
                    rgba[at..at + 4].copy_from_slice(&[base.0, base.1, base.2, alpha]);
                }
            }
        }
        DecalAtlas {
            width,
            height,
            rgba,
            entries,
            craters: None,
        }
    }
}

fn kind_colour(kind: DecalKind, c: &PlaceholderColours) -> (u8, u8, u8) {
    match kind {
        DecalKind::Apron => c.apron,
        DecalKind::Scorch => c.scorch,
        DecalKind::Crater => c.crater_floor,
        DecalKind::Track => c.track,
    }
}

/// A hash of a lattice point to `0.0..1.0`.
fn lattice(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ seed.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Value noise, `0.0..1.0`; `wrap_y > 0` makes it repeat every `wrap_y` lattice rows (a tiling strip).
fn noise(x: f32, y: f32, seed: u32, wrap_y: i32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i32, y0 as i32);
    let row = |j: i32| if wrap_y > 0 { j.rem_euclid(wrap_y) } else { j };
    let at = |i: i32, j: i32| lattice(i, row(j), seed);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (smooth(fx), smooth(fy));
    let top = at(ix, iy) + (at(ix + 1, iy) - at(ix, iy)) * sx;
    let bottom = at(ix, iy + 1) + (at(ix + 1, iy + 1) - at(ix, iy + 1)) * sx;
    top + (bottom - top) * sy
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (f32, f32, f32) {
    let m = |a: u8, b: u8| f32::from(a) + (f32::from(b) - f32::from(a)) * t;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

fn bytes(c: (f32, f32, f32), k: f32) -> (u8, u8, u8) {
    let q = |v: f32| (v * k).clamp(0.0, 255.0).round() as u8;
    (q(c.0), q(c.1), q(c.2))
}

/// The colour and alpha of the placeholder at `(u, v)` of an entry (both `0.0..1.0`).
fn texel(kind: DecalKind, u: f32, v: f32, seed: u32, c: &PlaceholderColours) -> ((u8, u8, u8), u8) {
    let (px, py) = ((u - 0.5) * 2.0, (v - 0.5) * 2.0);
    let d = (px * px + py * py).sqrt();
    let alpha = |a: f32| (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    match kind {
        DecalKind::Apron => {
            let edge = 0.80 + (noise(u * 5.0, v * 5.0, seed, 0) - 0.5) * 0.22;
            let a = 1.0 - smoothstep(edge - 0.30, edge, d);
            let mottle = 0.86 + 0.28 * noise(u * 14.0, v * 14.0, seed + 40, 0);
            (bytes(mix(c.apron, c.apron, 0.0), mottle), alpha(a))
        }
        DecalKind::Scorch => {
            let edge = 0.78 + (noise(u * 4.0, v * 4.0, seed, 0) - 0.5) * 0.30;
            let a = (1.0 - smoothstep(edge - 0.55, edge, d))
                * (0.72 + 0.28 * noise(u * 9.0, v * 9.0, seed + 40, 0));
            let k = 0.8 + 0.4 * noise(u * 8.0, v * 8.0, seed + 80, 0);
            (bytes(mix(c.scorch, c.scorch, 0.0), k), alpha(a))
        }
        DecalKind::Crater => {
            let edge = 0.84 + (noise(u * 4.0, v * 4.0, seed, 0) - 0.5) * 0.12;
            let a = 1.0 - smoothstep(edge - 0.10, edge, d);
            // A hollow in the middle, a lighter rim of thrown earth, then the ground again.
            let rim = smoothstep(0.35, 0.68, d) * (1.0 - smoothstep(0.72, edge, d) * 0.35);
            let cavity = 0.82 + 0.18 * smoothstep(0.0, 0.4, d);
            let k = cavity * (0.9 + 0.2 * noise(u * 10.0, v * 10.0, seed + 40, 0));
            (bytes(mix(c.crater_floor, c.crater_rim, rim), k), alpha(a))
        }
        DecalKind::Track => {
            // Two bands side by side, cross bars along the length; the noise repeats with the strip.
            let band = |centre: f32| 1.0 - smoothstep(0.08, 0.14, (u - centre).abs());
            let bands = band(0.27).max(band(0.73));
            let bar = smoothstep(0.30, 0.50, ((v * 8.0).fract() - 0.5).abs() * 2.0);
            let grain = 0.88 + 0.12 * noise(u * 6.0, v * 4.0, seed, 4);
            let a = bands * (0.55 + 0.45 * (1.0 - bar)) * grain;
            (bytes(mix(c.track, c.track, 0.0), 1.0), alpha(a))
        }
    }
}
