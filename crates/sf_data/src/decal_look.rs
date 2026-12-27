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

/// What use does to the ground (WP11.18c2): how worn it gets, 0 to 1, round structures, between them and under traffic.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wear {
    pub enabled: bool,
    /// No use wears the ground further than this, but for the places of `mud`.
    pub cap: f32,
    pub skirt: Skirt,
    pub path: Path,
    pub traffic: Traffic,
    pub mud: WornMud,
    pub rut: Rut,
    pub field: Field,
    pub ditch: Ditch,
    pub litter: Litter,
    /// The most that goes to the graphics card in a frame, KiB, `2..=256`.
    pub upload_kib: u32,
}

/// Trodden ground round a structure.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skirt {
    /// Wear at the wall; it falls to nothing at `reach_m`, plus up to `noise_m` by a noise, plus up to `exit_m` on the
    /// side that faces a road within `road_m` or, without one, the nearest structure of the same owner.
    pub wear: f32,
    pub reach_m: f32,
    pub noise_m: f32,
    pub exit_m: f32,
    pub road_m: f32,
    /// The share of that reach at the back, about; the front, where the way out goes, has all of it.
    pub back: f32,
    /// How much of it is gone round a corner.
    pub corner: f32,
    /// How much it swells and shrinks from place to place, and over how many metres.
    pub slow: f32,
    pub slow_m: f32,
}

/// Paths between the structures of one owner and from a refinery to its ore.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Path {
    pub wear: f32,
    pub width_m: f32,
    /// How far a path bends off the straight line.
    pub bend_m: f32,
    /// No path is longer than this from middle to middle.
    pub max_m: f32,
}

/// The wear of units on the move: a soft disc of `radius_m` for every `step_m`, by movement class.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traffic {
    pub step_m: f32,
    pub radius_m: f32,
    pub tracked: f32,
    pub wheeled: f32,
    pub foot: f32,
    /// A unit that goes further between two looks has jumped, and starts anew.
    pub max_gap_m: f32,
}

/// Where use is heaviest and the ground turns to mud, in patches.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WornMud {
    /// The most wear there, `wear.cap..=0.8`; more would read as water.
    pub cap: f32,
    /// Mud lies only where a noise with this spacing is over `from`, and is whole `soft` over it.
    pub patch_m: f32,
    pub from: f32,
    pub soft: f32,
    /// Every so many metres there is a dry spot with this radius.
    pub dry_every_m: f32,
    pub dry_m: f32,
    /// How far from a wall, how far round the dock of a refinery, and how wide on the way of its harvesters to the ore.
    pub wall_m: f32,
    pub dock_m: f32,
    pub route_m: f32,
    /// The wear of one disc under a harvester, in place of that of its class.
    pub harvester: f32,
}

/// The ruts vehicles press into the ground where they drove (WP11.18c4).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rut {
    /// The share of the depth still missing that one pass adds, by movement class and under a harvester: the first passes
    /// count most.
    pub tracked: f32,
    pub wheeled: f32,
    pub harvester: f32,
    /// A pass within this of the track that lies there, metres, deepens it; any other wears it away, by this share of what it
    /// would add, and takes its place when nothing is left.
    pub same_m: f32,
    pub fade: f32,
}

/// The furrows of a ploughed plot (`sf_data::props::Ploughed`), there from the start of a game.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// The wear on the ridge of a furrow, at most `wear.cap`, and between two.
    pub ridge: f32,
    pub hollow: f32,
    /// From one furrow to the next.
    pub every_m: f32,
    /// How far the rim is ragged.
    pub rim_m: f32,
}

/// The bed of a drainage channel (`ditches` of a props file, WP12.9-8), there from the start of a game.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ditch {
    /// The wear of its wet mud, `cap..=0.8`; more would read as water.
    pub mud: f32,
    /// How far the edge of the mud is ragged, metres.
    pub rim_m: f32,
    /// Half the width of the strip of standing water, narrowest and widest, metres.
    pub water_half_m: (f32, f32),
    /// How far the strip wanders off the middle of the bed, metres, and over how many metres it does.
    pub wander_m: f32,
    pub wander_every_m: f32,
}

/// The litter under scrub (`scrub` of a props file, WP12.9-8), there from the start of a game.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Litter {
    /// The wear between two spots and in one, `0 <= low <= high <= 0.8`; spots `spot_m` across.
    pub low: f32,
    pub high: f32,
    pub spot_m: f32,
    /// How far it reaches past the patch, ragged, metres.
    pub over_m: f32,
}

/// A scorch mark where something is destroyed.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scorch {
    /// A body smaller than this (its longer side, metres) leaves none.
    pub min_body_m: f32,
    pub size_factor: f32,
    /// The factor under a vehicle that leaves a wreck (WP11.12n-7), in place of `size_factor`.
    pub wreck_size_factor: f32,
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

/// The craters as relief (WP11.20c): a shape in the colour of the ground, lit by the sun.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relief {
    /// Off: the flat craters of before.
    pub enabled: bool,
    /// The rim across, as a share of the size [`Crater`] gives, and how much that varies from one to the next.
    pub rim_share: f32,
    pub vary: f32,
    /// From which size the medium and the large pictures are taken, metres.
    pub medium_m: f32,
    pub large_m: f32,
    /// A shell within this many radii of an older crater deepens that one, which grows by `grow`, up to `max_rim_m`.
    pub merge: f32,
    pub grow: f32,
    pub max_rim_m: f32,
    /// No tuft within this many radii of the rim.
    pub bare: f32,
    /// What comes out of the ground, by the ground; `own` is the factor on the colour of bare earth, mud and stones.
    pub soil: Rgb,
    pub road: Rgb,
    pub rock: Rgb,
    pub ore: Rgb,
    pub own: f32,
    /// The colour factor at the bottom of the bowl and on the rim.
    pub bowl: f32,
    pub rim: f32,
    /// From and to where what was thrown out thins to nothing, radii of the rim.
    pub fringe: (f32, f32),
    /// How much colour the soil loses under a sun without blue.
    pub warm_grey: f32,
    pub normal: f32,
    pub parallax: f32,
    /// The share of the sun the rim keeps from the bowl, and of the sky light the bowl loses.
    pub shadow: f32,
    pub occlusion: f32,
    /// How much of the grain of the earth tile is seen, and how far it tears the outline.
    pub grain: f32,
    pub fray: f32,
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
    pub relief: Relief,
    pub marks: Marks,
    pub tracks: Tracks,
    pub wear: Wear,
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
        let w = look.wear;
        range("wear.cap", w.cap, 0.0, 1.0)?;
        count("wear.upload_kib", w.upload_kib, 4, 256)?;
        range("wear.skirt.wear", w.skirt.wear, 0.0, 1.0)?;
        range("wear.skirt.reach_m", w.skirt.reach_m, 0.5, 16.0)?;
        range("wear.skirt.noise_m", w.skirt.noise_m, 0.0, 16.0)?;
        range("wear.skirt.exit_m", w.skirt.exit_m, 0.0, 16.0)?;
        range("wear.skirt.road_m", w.skirt.road_m, 0.0, 128.0)?;
        range("wear.skirt.back", w.skirt.back, 0.0, 0.85)?;
        range("wear.skirt.corner", w.skirt.corner, 0.0, 1.0)?;
        range("wear.skirt.slow", w.skirt.slow, 0.0, 1.0)?;
        range("wear.skirt.slow_m", w.skirt.slow_m, 2.0, 64.0)?;
        range("wear.path.wear", w.path.wear, 0.0, 1.0)?;
        range("wear.path.width_m", w.path.width_m, 0.5, 16.0)?;
        range("wear.path.bend_m", w.path.bend_m, 0.0, 8.0)?;
        range("wear.path.max_m", w.path.max_m, 0.0, 256.0)?;
        range("wear.traffic.step_m", w.traffic.step_m, 0.25, 8.0)?;
        range("wear.traffic.radius_m", w.traffic.radius_m, 0.5, 8.0)?;
        range("wear.traffic.tracked", w.traffic.tracked, 0.0, 1.0)?;
        range("wear.traffic.wheeled", w.traffic.wheeled, 0.0, 1.0)?;
        range("wear.traffic.foot", w.traffic.foot, 0.0, 1.0)?;
        range(
            "wear.traffic.max_gap_m",
            w.traffic.max_gap_m,
            w.traffic.step_m,
            64.0,
        )?;
        range("wear.field.ridge", w.field.ridge, 0.0, w.cap)?;
        range("wear.field.hollow", w.field.hollow, 0.0, w.field.ridge)?;
        range("wear.field.every_m", w.field.every_m, 2.0, 16.0)?;
        range("wear.field.rim_m", w.field.rim_m, 0.0, 8.0)?;
        range("wear.litter.high", w.litter.high, 0.0, 0.8)?;
        range("wear.litter.low", w.litter.low, 0.0, w.litter.high)?;
        range("wear.litter.spot_m", w.litter.spot_m, 0.5, 8.0)?;
        range("wear.litter.over_m", w.litter.over_m, 0.0, 4.0)?;
        range("wear.ditch.mud", w.ditch.mud, w.cap, 0.8)?;
        range("wear.ditch.rim_m", w.ditch.rim_m, 0.0, 3.0)?;
        range(
            "wear.ditch.water_half_m.0",
            w.ditch.water_half_m.0,
            0.0,
            3.0,
        )?;
        range(
            "wear.ditch.water_half_m.1",
            w.ditch.water_half_m.1,
            w.ditch.water_half_m.0,
            3.0,
        )?;
        range("wear.ditch.wander_m", w.ditch.wander_m, 0.0, 3.0)?;
        range(
            "wear.ditch.wander_every_m",
            w.ditch.wander_every_m,
            2.0,
            64.0,
        )?;
        range("wear.mud.cap", w.mud.cap, w.cap, 0.8)?;
        range("wear.mud.patch_m", w.mud.patch_m, 0.5, 16.0)?;
        range("wear.mud.from", w.mud.from, 0.0, 1.0)?;
        range("wear.mud.soft", w.mud.soft, 0.01, 1.0)?;
        range("wear.mud.dry_every_m", w.mud.dry_every_m, 1.0, 16.0)?;
        range("wear.mud.dry_m", w.mud.dry_m, 0.0, 8.0)?;
        range("wear.mud.wall_m", w.mud.wall_m, 0.0, 8.0)?;
        range("wear.mud.dock_m", w.mud.dock_m, 0.0, 8.0)?;
        range("wear.mud.route_m", w.mud.route_m, 0.0, 8.0)?;
        range("wear.mud.harvester", w.mud.harvester, 0.0, 1.0)?;
        range("wear.rut.tracked", w.rut.tracked, 0.0, 1.0)?;
        range("wear.rut.wheeled", w.rut.wheeled, 0.0, 1.0)?;
        range("wear.rut.harvester", w.rut.harvester, 0.0, 1.0)?;
        range("wear.rut.same_m", w.rut.same_m, 0.1, 2.0)?;
        range("wear.rut.fade", w.rut.fade, 0.0, 1.0)?;
        let s = look.scorch;
        range("scorch.min_body_m", s.min_body_m, 0.0, 20.0)?;
        range("scorch.size_factor", s.size_factor, 0.25, 4.0)?;
        range("scorch.wreck_size_factor", s.wreck_size_factor, 0.25, 4.0)?;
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
        let r = look.relief;
        range("relief.rim_share", r.rim_share, 0.2, 1.0)?;
        range("relief.vary", r.vary, 0.0, 0.5)?;
        range("relief.medium_m", r.medium_m, 0.0, 20.0)?;
        range("relief.large_m", r.large_m, r.medium_m, 20.0)?;
        range("relief.merge", r.merge, 0.0, 1.0)?;
        range("relief.grow", r.grow, 1.0, 1.5)?;
        range("relief.max_rim_m", r.max_rim_m, 0.5, 20.0)?;
        range("relief.bare", r.bare, 0.0, 3.0)?;
        range("relief.own", r.own, 0.0, 2.0)?;
        range("relief.bowl", r.bowl, 0.0, 1.0)?;
        range("relief.rim", r.rim, 1.0, 2.0)?;
        range("relief.fringe.0", r.fringe.0, 1.0, 4.0)?;
        range("relief.fringe.1", r.fringe.1, r.fringe.0 + 0.05, 5.0)?;
        range("relief.warm_grey", r.warm_grey, 0.0, 1.0)?;
        range("relief.normal", r.normal, 0.0, 3.0)?;
        range("relief.parallax", r.parallax, 0.0, 1.5)?;
        range("relief.shadow", r.shadow, 0.0, 1.0)?;
        range("relief.occlusion", r.occlusion, 0.0, 1.0)?;
        range("relief.grain", r.grain, 0.0, 1.0)?;
        range("relief.fray", r.fray, 0.0, 4.0)?;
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
                opacity: 0.50
            }
        );
        assert_eq!(
            look.wear,
            Wear {
                enabled: true,
                cap: 0.42,
                skirt: Skirt {
                    wear: 0.42,
                    reach_m: 3.2,
                    noise_m: 1.8,
                    exit_m: 3.0,
                    road_m: 24.0,
                    back: 0.22,
                    corner: 0.55,
                    slow: 0.45,
                    slow_m: 9.0
                },
                path: Path {
                    wear: 0.30,
                    width_m: 2.5,
                    bend_m: 1.5,
                    max_m: 48.0
                },
                traffic: Traffic {
                    step_m: 1.2,
                    radius_m: 1.2,
                    tracked: 0.055,
                    wheeled: 0.03,
                    foot: 0.005,
                    max_gap_m: 6.0
                },
                mud: WornMud {
                    cap: 0.54,
                    patch_m: 1.9,
                    from: 0.40,
                    soft: 0.15,
                    dry_every_m: 3.4,
                    dry_m: 1.3,
                    wall_m: 1.7,
                    dock_m: 3.4,
                    route_m: 2.2,
                    harvester: 0.08
                },
                rut: Rut {
                    tracked: 0.05,
                    wheeled: 0.03,
                    harvester: 0.11,
                    same_m: 0.7,
                    fade: 0.5
                },
                ditch: Ditch {
                    mud: 0.72,
                    rim_m: 1.3,
                    water_half_m: (0.6, 1.4),
                    wander_m: 1.1,
                    wander_every_m: 11.0
                },
                litter: Litter {
                    low: 0.10,
                    high: 0.62,
                    spot_m: 2.4,
                    over_m: 1.5
                },
                field: Field {
                    ridge: 0.42,
                    hollow: 0.20,
                    every_m: 4.0,
                    rim_m: 1.5
                },
                upload_kib: 16
            }
        );
        assert_eq!(
            look.scorch,
            Scorch {
                min_body_m: 1.5,
                size_factor: 1.3,
                wreck_size_factor: 1.7,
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
            look.relief,
            Relief {
                enabled: true,
                rim_share: 0.62,
                vary: 0.22,
                medium_m: 3.6,
                large_m: 5.7,
                merge: 0.75,
                grow: 1.08,
                max_rim_m: 5.0,
                bare: 1.5,
                soil: (118, 88, 55),
                road: (128, 104, 72),
                rock: (150, 141, 124),
                ore: (98, 56, 32),
                own: 1.3,
                bowl: 0.48,
                rim: 1.22,
                fringe: (1.05, 2.0),
                warm_grey: 0.55,
                normal: 1.0,
                parallax: 0.9,
                shadow: 0.80,
                occlusion: 0.40,
                grain: 1.0,
                fray: 1.2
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
        assert!(err(bad("merge: 0.75", "merge: 1.5")).contains("relief.merge"));
        assert!(err(bad("large_m: 5.7", "large_m: 1.0")).contains("relief.large_m"));
        assert!(err(bad("fringe: (1.05, 2.0)", "fringe: (0.9, 2.0)")).contains("relief.fringe.0"));
        assert!(err(bad("fringe: (1.05, 2.0)", "fringe: (1.05, 1.0)")).contains("relief.fringe.1"));
        assert!(err(bad("warm_grey: 0.55", "warm_grey: 2.0")).contains("relief.warm_grey"));
        assert!(err(bad("grow: 1.08", "grow: 0.5")).contains("relief.grow"));
        assert!(err(bad("min_cells: 6", "min_cells: 0")).contains("apron.min_cells"));
        for (from, to, key) in [
            ("cap: 0.42", "cap: 1.1", "wear.cap"),
            ("mud: 0.72", "mud: 0.9", "wear.ditch.mud"),
            ("high: 0.62", "high: 0.9", "wear.litter.high"),
            ("low: 0.10", "low: 0.7", "wear.litter.low"),
            ("spot_m: 2.4", "spot_m: 0.1", "wear.litter.spot_m"),
            ("over_m: 1.5", "over_m: 9.0", "wear.litter.over_m"),
            ("rim_m: 1.3", "rim_m: 9.0", "wear.ditch.rim_m"),
            (
                "water_half_m: (0.6",
                "water_half_m: (3.5",
                "wear.ditch.water_half_m.0",
            ),
            ("wander_m: 1.1", "wander_m: 9.0", "wear.ditch.wander_m"),
            (
                "wander_every_m: 11.0",
                "wander_every_m: 1.0",
                "wear.ditch.wander_every_m",
            ),
            ("mud: (cap: 0.54", "mud: (cap: 0.41", "wear.mud.cap"),
            ("mud: (cap: 0.54", "mud: (cap: 0.81", "wear.mud.cap"),
            ("patch_m: 1.9", "patch_m: 0.0", "wear.mud.patch_m"),
            ("from: 0.40", "from: 1.1", "wear.mud.from"),
            ("soft: 0.15", "soft: 0.0", "wear.mud.soft"),
            (
                "dry_every_m: 3.4",
                "dry_every_m: 0.5",
                "wear.mud.dry_every_m",
            ),
            (" dry_m: 1.3", " dry_m: 9.0", "wear.mud.dry_m"),
            ("wall_m: 1.7", "wall_m: 9.0", "wear.mud.wall_m"),
            ("dock_m: 3.4", "dock_m: 9.0", "wear.mud.dock_m"),
            ("route_m: 2.2", "route_m: 9.0", "wear.mud.route_m"),
            ("harvester: 0.08", "harvester: 1.1", "wear.mud.harvester"),
            ("ridge: 0.42", "ridge: 0.43", "wear.field.ridge"),
            ("hollow: 0.20", "hollow: 0.43", "wear.field.hollow"),
            ("every_m: 4.0", "every_m: 1.0", "wear.field.every_m"),
            ("rim_m: 1.5", "rim_m: 9.0", "wear.field.rim_m"),
            ("upload_kib: 16", "upload_kib: 1", "wear.upload_kib"),
            (
                "rut: (tracked: 0.05",
                "rut: (tracked: 1.1",
                "wear.rut.tracked",
            ),
            (
                "0.05, wheeled: 0.03",
                "0.05, wheeled: 1.1",
                "wear.rut.wheeled",
            ),
            ("harvester: 0.11", "harvester: 1.1", "wear.rut.harvester"),
            ("same_m: 0.7", "same_m: 0.0", "wear.rut.same_m"),
            ("fade: 0.5", "fade: 1.1", "wear.rut.fade"),
            ("skirt: (wear: 0.42", "skirt: (wear: 1.1", "wear.skirt.wear"),
            ("reach_m: 3.2", "reach_m: 0.0", "wear.skirt.reach_m"),
            ("noise_m: 1.8", "noise_m: -1.0", "wear.skirt.noise_m"),
            ("exit_m: 3.0", "exit_m: 17.0", "wear.skirt.exit_m"),
            ("road_m: 24.0", "road_m: -1.0", "wear.skirt.road_m"),
            ("back: 0.22", "back: 0.9", "wear.skirt.back"),
            ("corner: 0.55", "corner: 1.1", "wear.skirt.corner"),
            ("slow: 0.45", "slow: 1.1", "wear.skirt.slow"),
            ("slow_m: 9.0", "slow_m: 1.0", "wear.skirt.slow_m"),
            ("path: (wear: 0.30", "path: (wear: 1.1", "wear.path.wear"),
            ("width_m: 2.5", "width_m: 0.0", "wear.path.width_m"),
            ("bend_m: 1.5", "bend_m: 9.0", "wear.path.bend_m"),
            ("max_m: 48.0", "max_m: 999.0", "wear.path.max_m"),
            (
                "traffic: (step_m: 1.2",
                "traffic: (step_m: 0.0",
                "wear.traffic.step_m",
            ),
            ("radius_m: 1.2", "radius_m: 0.0", "wear.traffic.radius_m"),
            ("tracked: 0.055", "tracked: 1.1", "wear.traffic.tracked"),
            ("wheeled: 0.03", "wheeled: 1.1", "wear.traffic.wheeled"),
            ("foot: 0.005", "foot: 1.1", "wear.traffic.foot"),
            (
                "foot: 0.005, max_gap_m: 6.0",
                "foot: 0.005, max_gap_m: 0.5",
                "wear.traffic.max_gap_m",
            ),
        ] {
            let e = err(bad(from, to));
            assert!(e.contains(key), "{to}: {e}");
        }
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
