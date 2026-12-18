//! The ground decals (WP11.11e), in `assets/config/decal_look.ron`: structure aprons, scorch marks,
//! craters and vehicle tracks. Presentation only; no checksum depends on it. The rules are in
//! `docs/rules/decal_look.md`.
//!
//! ```
//! use sf_data::decal_look::DecalLook;
//!
//! let look = DecalLook::embedded();
//! assert!(look.tracks.capacity > 0 && look.tracks.fade_s <= look.tracks.lifetime_s);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_DECAL_LOOK: &str = include_str!("../../../assets/config/decal_look.ron");

/// An sRGB colour, bytes.
pub type Rgb = (u8, u8, u8);

/// Where the atlas files are, under the assets folder.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AtlasFiles {
    pub png: String,
    pub manifest: String,
}

/// The colours the placeholder atlas is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceholderColours {
    pub apron: Rgb,
    pub scorch: Rgb,
    pub crater_floor: Rgb,
    pub crater_rim: Rgb,
    pub track: Rgb,
}

/// The pad under a structure.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Apron {
    /// The least footprint (cells covered) that gets a pad, `1..=64`.
    pub min_cells: u32,
    /// How far the pad reaches past the footprint on every side, metres, `0.0..=6.0`.
    pub margin_m: f32,
    pub opacity: f32,
}

/// A scorch mark where something is destroyed.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scorch {
    /// A body smaller than this (its longer side, metres) leaves none.
    pub min_body_m: f32,
    pub size_factor: f32,
    pub min_m: f32,
    pub max_m: f32,
    pub opacity: f32,
    pub lifetime_s: f32,
    pub fade_s: f32,
}

/// A crater where a splash goes off or a structure falls.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crater {
    /// The least splash radius (metres) that digs one.
    pub min_splash_m: f32,
    pub size_factor: f32,
    pub min_m: f32,
    pub max_m: f32,
    /// How wide the crater of a destroyed structure is.
    pub structure_m: f32,
    pub opacity: f32,
    pub lifetime_s: f32,
    pub fade_s: f32,
}

/// The ring of scorch marks and craters.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marks {
    pub capacity: u32,
    /// WP11.11t: the zoom (0 nearest, 1 farthest) past which no mark is drawn, `0.0..=1.0`; 1 = never cut.
    pub far_at: f32,
    /// The zooms before `far_at` over which a mark's opacity falls to nothing, `0.01..=1.0`.
    pub fade_band: f32,
}

/// The tracks of vehicles.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tracks {
    /// Segments in the ring; the oldest is overwritten when it is full.
    pub capacity: u32,
    pub segment_m: f32,
    pub width_m: f32,
    pub opacity: f32,
    pub lifetime_s: f32,
    pub fade_s: f32,
    pub max_gap_m: f32,
    /// WP11.11t: the zoom (0 nearest, 1 farthest) past which no track piece is drawn, `0.0..=1.0`; 1 = never cut.
    pub far_at: f32,
    /// The zooms before `far_at` over which a piece's opacity falls to nothing, `0.01..=1.0`.
    pub fade_band: f32,
}

/// The ground decals: on or off, the atlas, and the rules per kind.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecalLook {
    pub enabled: bool,
    /// Metres a decal floats over the ground under it, `0.0..=0.5`.
    pub lift: f32,
    /// More lift for every metre of the decal's longer side, `0.0..=0.1`.
    pub lift_per_m: f32,
    pub atlas: Option<AtlasFiles>,
    pub placeholder: PlaceholderColours,
    pub apron: Apron,
    pub scorch: Scorch,
    pub crater: Crater,
    pub marks: Marks,
    pub tracks: Tracks,
}

/// The most segments or marks a ring may hold: a bound on the buffer, not a tuning value.
pub const MAX_RING: u32 = 65_536;

impl DecalLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<DecalLook, String> {
        let look: DecalLook = ron::from_str(text).map_err(|e| e.to_string())?;
        let range = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        let count = |name: &str, v: u32, lo: u32, hi: u32| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be {lo} to {hi}, not {v}"))
            }
        };
        range("lift", look.lift, 0.0, 0.5)?;
        range("lift_per_m", look.lift_per_m, 0.0, 0.1)?;
        count("apron.min_cells", look.apron.min_cells, 1, 64)?;
        range("apron.margin_m", look.apron.margin_m, 0.0, 6.0)?;
        range("apron.opacity", look.apron.opacity, 0.0, 1.0)?;
        let s = look.scorch;
        range("scorch.min_body_m", s.min_body_m, 0.0, 20.0)?;
        range("scorch.size_factor", s.size_factor, 0.25, 4.0)?;
        range("scorch.min_m", s.min_m, 0.5, 20.0)?;
        range("scorch.max_m", s.max_m, s.min_m, 20.0)?;
        range("scorch.opacity", s.opacity, 0.0, 1.0)?;
        range("scorch.lifetime_s", s.lifetime_s, 1.0, 3600.0)?;
        range("scorch.fade_s", s.fade_s, 0.0, s.lifetime_s)?;
        let c = look.crater;
        range("crater.min_splash_m", c.min_splash_m, 0.0, 20.0)?;
        range("crater.size_factor", c.size_factor, 0.25, 4.0)?;
        range("crater.min_m", c.min_m, 0.5, 20.0)?;
        range("crater.max_m", c.max_m, c.min_m, 20.0)?;
        range("crater.structure_m", c.structure_m, c.min_m, 20.0)?;
        range("crater.opacity", c.opacity, 0.0, 1.0)?;
        range("crater.lifetime_s", c.lifetime_s, 1.0, 3600.0)?;
        range("crater.fade_s", c.fade_s, 0.0, c.lifetime_s)?;
        count("marks.capacity", look.marks.capacity, 1, MAX_RING)?;
        range("marks.far_at", look.marks.far_at, 0.0, 1.0)?;
        range("marks.fade_band", look.marks.fade_band, 0.01, 1.0)?;
        let t = look.tracks;
        count("tracks.capacity", t.capacity, 1, MAX_RING)?;
        range("tracks.segment_m", t.segment_m, 0.25, 8.0)?;
        range("tracks.width_m", t.width_m, 0.2, 6.0)?;
        range("tracks.opacity", t.opacity, 0.0, 1.0)?;
        range("tracks.lifetime_s", t.lifetime_s, 1.0, 3600.0)?;
        range("tracks.fade_s", t.fade_s, 0.0, t.lifetime_s)?;
        range("tracks.max_gap_m", t.max_gap_m, t.segment_m, 64.0)?;
        range("tracks.far_at", t.far_at, 0.0, 1.0)?;
        range("tracks.fade_band", t.fade_band, 0.01, 1.0)?;
        Ok(look)
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> DecalLook {
        DecalLook::parse(EMBEDDED_DECAL_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/decal_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_look_is_pinned() {
        let look = DecalLook::embedded();
        assert!(look.enabled);
        assert_eq!(look.lift, 0.03);
        assert_eq!(look.lift_per_m, 0.02);
        assert_eq!(
            look.atlas,
            Some(AtlasFiles {
                png: "fx/ground_decals.png".into(),
                manifest: "fx/fx_manifest.ron".into()
            })
        );
        assert_eq!(look.placeholder.apron, (104, 94, 76));
        assert_eq!(look.placeholder.scorch, (30, 28, 26));
        assert_eq!(look.placeholder.crater_floor, (46, 40, 33));
        assert_eq!(look.placeholder.crater_rim, (120, 106, 86));
        assert_eq!(look.placeholder.track, (54, 47, 38));
        assert_eq!(
            look.apron,
            Apron {
                min_cells: 6,
                margin_m: 1.2,
                opacity: 0.90
            }
        );
        assert_eq!(
            look.scorch,
            Scorch {
                min_body_m: 1.5,
                size_factor: 1.3,
                min_m: 2.0,
                max_m: 7.0,
                opacity: 0.90,
                lifetime_s: 90.0,
                fade_s: 25.0
            }
        );
        assert_eq!(
            look.crater,
            Crater {
                min_splash_m: 2.0,
                size_factor: 0.9,
                min_m: 1.8,
                max_m: 6.0,
                structure_m: 6.0,
                opacity: 0.95,
                lifetime_s: 180.0,
                fade_s: 40.0
            }
        );
        assert_eq!(
            look.marks,
            Marks {
                capacity: 256,
                far_at: 0.8,
                fade_band: 0.15
            }
        );
        assert_eq!(
            look.tracks,
            Tracks {
                capacity: 3072,
                segment_m: 1.2,
                width_m: 1.7,
                opacity: 0.80,
                lifetime_s: 45.0,
                fade_s: 20.0,
                max_gap_m: 6.0,
                far_at: 0.6,
                fade_band: 0.15
            }
        );
    }

    #[test]
    fn a_broken_look_is_refused() {
        let good = EMBEDDED_DECAL_LOOK;
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            DecalLook::parse(&good.replacen(from, to, 1))
        };
        let err = |r: Result<DecalLook, String>| r.unwrap_err();
        assert!(err(bad("capacity: 3072", "capacity: 0")).contains("tracks.capacity"));
        assert!(err(bad("capacity: 3072", "capacity: 99999999")).contains("tracks.capacity"));
        assert!(err(bad("capacity: 256", "capacity: 0")).contains("marks.capacity"));
        assert!(err(bad("fade_s: 20.0", "fade_s: 50.0")).contains("tracks.fade_s"));
        assert!(err(bad("lifetime_s: 45.0", "lifetime_s: 0.0")).contains("tracks.lifetime_s"));
        assert!(err(bad("segment_m: 1.2", "segment_m: 0.0")).contains("tracks.segment_m"));
        assert!(err(bad("max_gap_m: 6.0", "max_gap_m: 0.5")).contains("tracks.max_gap_m"));
        assert!(err(bad("opacity: 0.80", "opacity: 1.5")).contains("tracks.opacity"));
        assert!(err(bad("max_m: 7.0", "max_m: 1.0")).contains("scorch.max_m"));
        assert!(err(bad("fade_s: 40.0", "fade_s: 400.0")).contains("crater.fade_s"));
        assert!(err(bad("min_cells: 6", "min_cells: 0")).contains("apron.min_cells"));
        assert!(err(bad("lift: 0.03", "lift: 2.0")).contains("lift"));
        assert!(err(bad("lift_per_m: 0.02", "lift_per_m: 0.5")).contains("lift_per_m"));
        assert!(bad("enabled:", "enable:").is_err());
        assert!(bad("lift: 0.03", "lift: nan").is_err());
    }

    #[test]
    fn no_atlas_is_allowed() {
        let text = EMBEDDED_DECAL_LOOK.replacen(
            "Some((png: \"fx/ground_decals.png\", manifest: \"fx/fx_manifest.ron\"))",
            "None",
            1,
        );
        assert_eq!(DecalLook::parse(&text).unwrap().atlas, None);
    }
}
