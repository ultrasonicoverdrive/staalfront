//! Debug gizmo lines (WP1.18), `assets/config/debug_look.ron`. Presentation only; no checksum
//! depends on it. The rules are in `docs/rules/debug_gizmos.md`.
//!
//! ```
//! use sf_data::debug_look::DebugLook;
//!
//! let look = DebugLook::embedded();
//! assert!(look.gizmos.max_lines >= 1024);
//! ```

use serde::Deserialize;

/// The shipped file, compiled in like the other look files.
pub const EMBEDDED_DEBUG_LOOK: &str = include_str!("../../../assets/config/debug_look.ron");

/// The gizmo block of the debug look: the CPU buffer's limits and one colour per category.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gizmos {
    /// Lines the CPU buffer holds; the rest of a frame that would need more are dropped and counted.
    /// `1024..=65536`.
    pub max_lines: u32,
    /// Segments of a weapon range or body radius circle. `8..=64`.
    pub circle_segments: u32,
    /// World metres the lines are lifted above the ground. `0.0..=1.0`.
    pub lift_m: f32,
    /// Clip-space depth pulled toward the camera, a fraction of `clip.w`. `0.0..=0.01`.
    pub depth_pull: f32,
    /// RGBA, linear light, straight alpha. Each channel `0.0..=1.0`, alpha above 0.
    pub weapon_range: [f32; 4],
    pub footprint: [f32; 4],
    pub body: [f32; 4],
    pub haze_island: [f32; 4],
    pub sun_fit: [f32; 4],
    pub tile_drawn: [f32; 4],
    pub tile_culled: [f32; 4],
}

/// The debug look (`debug_look.ron`): today only the gizmo lines; 1.19 adds a `timing` block to the
/// same file.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DebugLook {
    pub gizmos: Gizmos,
}

/// A colour field's name and getter, for the range check and its error message.
type ColourField = (&'static str, fn(&Gizmos) -> [f32; 4]);

/// One colour field's name and value, for the range check and its error message.
const COLOUR_FIELDS: [ColourField; 7] = [
    ("weapon_range", |g| g.weapon_range),
    ("footprint", |g| g.footprint),
    ("body", |g| g.body),
    ("haze_island", |g| g.haze_island),
    ("sun_fit", |g| g.sun_fit),
    ("tile_drawn", |g| g.tile_drawn),
    ("tile_culled", |g| g.tile_culled),
];

impl DebugLook {
    /// Reads and checks the look. The error says what is wrong.
    pub fn parse(text: &str) -> Result<DebugLook, String> {
        let look: DebugLook = ron::from_str(text).map_err(|e| e.to_string())?;
        look.validate()?;
        Ok(look)
    }

    fn validate(&self) -> Result<(), String> {
        let g = &self.gizmos;
        let range_u32 = |name: &str, v: u32, lo: u32, hi: u32| {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("gizmos.{name} must be {lo} to {hi}, not {v}"))
            }
        };
        let range_f32 = |name: &str, v: f32, lo: f32, hi: f32| {
            if v.is_finite() && (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("gizmos.{name} must be {lo} to {hi}, not {v}"))
            }
        };
        range_u32("max_lines", g.max_lines, 1024, 65536)?;
        range_u32("circle_segments", g.circle_segments, 8, 64)?;
        range_f32("lift_m", g.lift_m, 0.0, 1.0)?;
        range_f32("depth_pull", g.depth_pull, 0.0, 0.01)?;
        for (name, get) in COLOUR_FIELDS {
            let c = get(g);
            for (channel, &v) in ["r", "g", "b", "a"].iter().zip(c.iter()) {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    return Err(format!(
                        "gizmos.{name}.{channel} must be 0.0 to 1.0, not {v}"
                    ));
                }
            }
            if c[3] <= 0.0 {
                return Err(format!("gizmos.{name}.a must be above 0.0, not {}", c[3]));
            }
        }
        Ok(())
    }

    /// The shipped look. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> DebugLook {
        DebugLook::parse(EMBEDDED_DEBUG_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/debug_look.ron: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_debug_look_is_pinned() {
        let look = DebugLook::embedded();
        let g = look.gizmos;
        assert_eq!(g.max_lines, 16384);
        assert_eq!(g.circle_segments, 32);
        assert_eq!(g.lift_m, 0.10);
        assert_eq!(g.depth_pull, 0.0005);
        assert_eq!(g.weapon_range, [1.0, 0.25, 0.25, 0.85]);
        assert_eq!(g.footprint, [0.2, 0.85, 0.9, 0.85]);
        assert_eq!(g.body, [0.95, 0.9, 0.2, 0.85]);
        assert_eq!(g.haze_island, [0.25, 0.9, 0.35, 0.75]);
        assert_eq!(g.sun_fit, [1.0, 0.55, 0.05, 0.9]);
        assert_eq!(g.tile_drawn, [0.3, 0.55, 1.0, 0.6]);
        assert_eq!(g.tile_culled, [0.85, 0.2, 0.85, 0.6]);
        // Every colour is distinct (the picture tells them apart).
        let all = [
            g.weapon_range,
            g.footprint,
            g.body,
            g.haze_island,
            g.sun_fit,
            g.tile_drawn,
            g.tile_culled,
        ];
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(all[i], all[j], "colours {i} and {j} must differ");
            }
        }
    }

    #[test]
    fn a_value_out_of_range_is_refused() {
        let good = EMBEDDED_DEBUG_LOOK;
        let bad = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            DebugLook::parse(&good.replacen(from, to, 1)).unwrap_err()
        };
        assert!(bad("max_lines: 16384", "max_lines: 100").contains("max_lines"));
        assert!(bad("max_lines: 16384", "max_lines: 100000").contains("max_lines"));
        assert!(bad("circle_segments: 32", "circle_segments: 4").contains("circle_segments"));
        assert!(bad("circle_segments: 32", "circle_segments: 100").contains("circle_segments"));
        assert!(bad("lift_m: 0.10", "lift_m: -0.1").contains("lift_m"));
        assert!(bad("lift_m: 0.10", "lift_m: 5.0").contains("lift_m"));
        assert!(bad("depth_pull: 0.0005", "depth_pull: -0.001").contains("depth_pull"));
        assert!(bad("depth_pull: 0.0005", "depth_pull: 1.0").contains("depth_pull"));
        assert!(
            bad(
                "weapon_range: (1.0, 0.25, 0.25, 0.85)",
                "weapon_range: (1.5, 0.25, 0.25, 0.85)"
            )
            .contains("weapon_range")
        );
        assert!(
            bad(
                "footprint: (0.2, 0.85, 0.9, 0.85)",
                "footprint: (0.2, -0.1, 0.9, 0.85)"
            )
            .contains("footprint")
        );
        assert!(
            bad(
                "body: (0.95, 0.9, 0.2, 0.85)",
                "body: (0.95, 0.9, 0.2, 0.0)"
            )
            .contains("body.a")
        );
        assert!(
            bad(
                "haze_island: (0.25, 0.9, 0.35, 0.75)",
                "haze_island: (0.25, 0.9, 2.0, 0.75)"
            )
            .contains("haze_island")
        );
        assert!(
            bad(
                "sun_fit: (1.0, 0.55, 0.05, 0.9)",
                "sun_fit: (1.0, 0.55, 0.05, -0.1)"
            )
            .contains("sun_fit.a")
        );
        assert!(
            bad(
                "tile_drawn: (0.3, 0.55, 1.0, 0.6)",
                "tile_drawn: (0.3, 0.55, 1.0, 0.0)"
            )
            .contains("tile_drawn.a")
        );
        assert!(
            bad(
                "tile_culled: (0.85, 0.2, 0.85, 0.6)",
                "tile_culled: (0.85, 0.2, 0.85, -1.0)"
            )
            .contains("tile_culled")
        );
        // A field that is not there is not a typo that passes.
        assert!(
            DebugLook::parse(&good.replacen("max_lines: 16384", "max_lines: 16384, extra: 1", 1))
                .is_err()
        );
    }
}
