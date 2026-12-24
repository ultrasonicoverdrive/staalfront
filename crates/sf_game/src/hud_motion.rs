//! How the HUD moves (WP11.17m-6, `docs/rules/hud.md`, "Motion"): `assets/config/hud_motion.ron`, its times and
//! sizes, and the few movements more than one block of the HUD has. What is on its way is kept by the UI
//! ([`sf_ui::motion`]) and runs on the clock of the frame that [`crate::hud::HudStats::motion_ms`] gives it; without a
//! clock ("Reduce motion") everything is at its end. Presentation only: nothing here reaches the simulation.

use serde::Deserialize;
use sf_ui::motion::Key;
use sf_ui::{BoxLook, Color, Cut, Glide, Rect, Ui};

/// The shipped file, compiled in, like the other tables.
pub const EMBEDDED_HUD_MOTION: &str = include_str!("../../../assets/config/hud_motion.ron");

/// A part that comes in from `px` logical pixels off its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    pub glide: Glide,
    pub px: u16,
}

/// The light on a tile whose item is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Done {
    /// The progress in permille from which an item that is gone was done and not cancelled.
    pub from: u16,
    pub ms: u16,
    pub light: Color,
}

/// A slow wave between `low_pct` and all of a light.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pulse {
    pub ms: u16,
    pub low_pct: u8,
}

/// What a hit took from a health bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trail {
    pub hold_ms: u16,
    pub ms: u16,
    pub color: Color,
}

/// The credits that do not suffice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refuse {
    pub ms: u16,
    pub px: u16,
    pub turns: u8,
}

/// All of `hud_motion.ron`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HudMotion {
    pub hover: Glide,
    pub press: Glide,
    pub press_px: u16,
    pub tooltip: Slide,
    pub selection: Slide,
    pub content: Glide,
    pub tab: Glide,
    pub progress: Glide,
    pub done: Done,
    pub pulse: Pulse,
    pub health: Glide,
    pub trail: Trail,
    pub count: Glide,
    pub refuse: Refuse,
    pub alert: Slide,
}

impl HudMotion {
    /// Reads and checks the file. The error says what is wrong.
    pub fn parse(text: &str) -> Result<HudMotion, String> {
        let m: HudMotion = ron::from_str(text).map_err(|e| e.to_string())?;
        // Nothing keeps the player waiting: the longest times the HUD may take.
        for (name, g, most) in [
            ("hover", m.hover, 200),
            ("press", m.press, 200),
            ("tooltip", m.tooltip.glide, 200),
            ("selection", m.selection.glide, 200),
            ("content", m.content, 200),
            ("tab", m.tab, 200),
            ("progress", m.progress, 100),
            ("health", m.health, 200),
            ("count", m.count, 300),
            ("alert", m.alert.glide, 160),
        ] {
            if g.up_ms.max(g.down_ms) > most {
                return Err(format!("{name}: at most {most} ms"));
            }
        }
        if m.progress.down_ms != 0 {
            return Err("progress never runs back: down_ms must be 0".into());
        }
        if m.done.from > 1000 || m.done.ms > 400 || m.refuse.ms > 400 || m.trail.ms > 1000 {
            return Err("done, refuse or trail takes too long".into());
        }
        // Slower than once in a second: nothing on the screen flickers.
        if m.pulse.ms < 1000 || m.pulse.low_pct > 100 {
            return Err("pulse: a wave of a second or longer, low_pct at most 100".into());
        }
        Ok(m)
    }

    /// The shipped file. Panics if it is wrong (a test reads it).
    pub fn embedded() -> HudMotion {
        HudMotion::parse(EMBEDDED_HUD_MOTION)
            .unwrap_or_else(|e| panic!("assets/config/hud_motion.ron: {e}"))
    }
}

/// The shipped motion, read once.
pub fn shipped() -> &'static HudMotion {
    static MOTION: std::sync::OnceLock<HudMotion> = std::sync::OnceLock::new();
    MOTION.get_or_init(HudMotion::embedded)
}

/// How far the light of the pointer is on `key`, 0 to 1.
pub fn hover(ui: &mut Ui, key: Key, over: bool) -> f32 {
    let to = f64::from(u8::from(over));
    ui.glide(key, to, to, shipped().hover) as f32
}

/// A plate that is `rest` or, under the pointer, `lit`: between the two while the light comes or goes. Returns how
/// far it is.
pub fn lit(
    ui: &mut Ui,
    key: Key,
    rect: Rect,
    (rest, lit): (&BoxLook, &BoxLook),
    over: bool,
) -> f32 {
    let t = hover(ui, key, over);
    if t < 1.0 {
        ui.painted(rect, rest, Cut::None);
    }
    ui.painted_ex(rect, lit, Cut::None, 0.0, (t * 255.0).round() as u8);
    t
}

/// The ink between `rest` and `lit` at `t`.
pub fn blend(rest: Color, lit: Color, t: f32) -> Color {
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color(
        mix(rest.0, lit.0),
        mix(rest.1, lit.1),
        mix(rest.2, lit.2),
        mix(rest.3, lit.3),
    )
}

/// What was drawn since `mark` is a button on `rect` that goes down while it is held.
pub fn press(ui: &mut Ui, key: Key, rect: Rect, mark: usize, scale: f32) {
    let m = shipped();
    let to = f64::from(u8::from(ui.held_on(rect)));
    let t = ui.glide(key, to, to, m.press) as f32;
    if t > 0.0 {
        ui.carry(
            mark,
            (0.0, (f32::from(m.press_px) * scale * t).round()),
            1.0,
        );
    }
}

/// What was drawn since `mark` is the tooltip of the frame. There is one pointer, so there is one tooltip: from one
/// button to the next it stands, and only its words change.
pub fn tooltip(ui: &mut Ui, mark: usize, scale: f32) {
    let s = shipped().tooltip;
    ui.part("tooltip", 0, mark, s.glide, (0.0, f32::from(s.px) * scale));
}

/// The progress of `key` in permille as it is shown.
pub fn progress(ui: &mut Ui, key: Key, permille: u16) -> u16 {
    let to = f64::from(permille);
    ui.glide(key, to, to, shipped().progress).round() as u16
}

/// The number that makes a text the version of a part or of its content.
pub fn version(of: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_ui::Curve::{CubicInOut, CubicOut, Linear, Out};

    /// Every number of the shipped file.
    #[test]
    fn the_shipped_motion_is_pinned() {
        let g = |up_ms, down_ms, curve| Glide {
            up_ms,
            down_ms,
            curve,
        };
        let slide = |glide, px| Slide { glide, px };
        assert_eq!(
            HudMotion::embedded(),
            HudMotion {
                hover: g(90, 140, Out),
                press: g(40, 120, Out),
                press_px: 1,
                tooltip: slide(g(120, 80, CubicOut), 4),
                selection: slide(g(160, 100, CubicOut), 12),
                content: g(100, 100, Linear),
                tab: g(160, 160, CubicInOut),
                progress: g(50, 0, Linear),
                done: Done {
                    from: 950,
                    ms: 220,
                    light: Color(255, 240, 205, 150),
                },
                pulse: Pulse {
                    ms: 1600,
                    low_pct: 70,
                },
                health: g(80, 80, Out),
                trail: Trail {
                    hold_ms: 250,
                    ms: 400,
                    color: Color(236, 231, 216, 130),
                },
                count: g(300, 300, Out),
                refuse: Refuse {
                    ms: 180,
                    px: 3,
                    turns: 2,
                },
                alert: slide(g(160, 0, CubicOut), 24),
            }
        );
        // The bar reaches a tick's progress when the next one comes.
        let tick = 1000 / sf_math::TICKS_PER_SECOND;
        assert_eq!(u32::from(shipped().progress.up_ms), tick);
    }

    #[test]
    fn a_motion_that_is_too_slow_or_flickers_is_refused() {
        let broken = |from: &str, to: &str| {
            assert!(EMBEDDED_HUD_MOTION.contains(from), "{from}");
            HudMotion::parse(&EMBEDDED_HUD_MOTION.replacen(from, to, 1)).unwrap_err()
        };
        for (from, to, says) in [
            ("up_ms: 90", "up_ms: 201", "hover"),
            ("up_ms: 300", "up_ms: 301", "count"),
            ("up_ms: 160, down_ms: 0", "up_ms: 161, down_ms: 0", "alert"),
            (
                "up_ms: 50, down_ms: 0",
                "up_ms: 50, down_ms: 1",
                "runs back",
            ),
            ("ms: 220", "ms: 401", "too long"),
            ("ms: 1600", "ms: 999", "pulse"),
            ("press_px: 1", "pres_px: 1", "pres_px"),
        ] {
            let error = broken(from, to);
            assert!(error.contains(says), "{to}: {error}");
        }
    }

    #[test]
    fn a_blend_is_its_ends_at_its_ends() {
        let (a, b) = (Color(0, 100, 200, 255), Color(100, 0, 200, 55));
        assert_eq!((blend(a, b, 0.0), blend(a, b, 1.0)), (a, b));
        assert_eq!(blend(a, b, 0.5), Color(50, 50, 200, 155));
    }
}
