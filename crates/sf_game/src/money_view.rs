//! The money in the player HUD (WP7.4). Presentation only: the credits and the structures that
//! wait for them are the simulation's (`World::credits`, `World::stalled`), copied into every
//! snapshot ([`SimSnapshot::credits_of`], [`SimSnapshot::stalled`]); nothing here decides anything.
//!
//! Two things are shown. The **credits** as lamp figures ([`crate::hud_mounts::credits`]), in another colour
//! and with struck coins when they are few or a structure of the player waits ([`is_short`]). And the
//! **progress bar** of a structure that
//! waits for money: another fill and back colour and two pause strokes at its right end
//! ([`pause_strokes`]). Every number and word is `assets/config/money_look.ron`
//! ([`sf_data::money_look`]).

use sf_data::money_look::{MoneyLook, PausedLook};
use sf_ui::Color;

use crate::construction_view::BarRects;

/// The shipped look, read once.
pub fn shipped_look() -> &'static MoneyLook {
    static LOOK: std::sync::OnceLock<MoneyLook> = std::sync::OnceLock::new();
    LOOK.get_or_init(MoneyLook::embedded)
}

/// What the HUD shows of the money of the local player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoneyHud {
    /// The credits the player holds.
    pub credits: u64,
    /// Whether a structure of the player waits for money.
    pub waiting: bool,
}

/// Whether the credits are shown as short: they are few or a build waits for them.
pub fn is_short(look: &MoneyLook, credits: u64, waiting: bool) -> bool {
    waiting || credits < look.low_below
}

/// The colours of the bar of a structure that waits for money, as [`Color`]s: fill and back.
pub fn paused_colors(look: &PausedLook) -> (Color, Color) {
    let c = |c: (u8, u8, u8, u8)| Color(c.0, c.1, c.2, c.3);
    (c(look.fill), c(look.back))
}

/// The two pause strokes at the right end of the bar `rects`: two vertical quads side by side,
/// each as wide as `stroke_width_px`, `stroke_gap_px` apart, standing out `stroke_extra_px`
/// above and below the bar. The left stroke ends where the bar ends.
pub fn pause_strokes(rects: &BarRects, look: &PausedLook, ui_scale: f32) -> [[(f32, f32); 4]; 2] {
    let (right, top, bottom) = (rects.back[1].0, rects.back[0].1, rects.back[2].1);
    let extra = f32::from(look.stroke_extra_px) * ui_scale;
    let width = f32::from(look.stroke_width_px) * ui_scale;
    let gap = f32::from(look.stroke_gap_px) * ui_scale;
    let stroke = |x0: f32| {
        let (x1, y0, y1) = (x0 + width, top - extra, bottom + extra);
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    };
    [stroke(right - width), stroke(right + gap)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construction_view::bar_rects;
    use sf_data::build_stages::BarLook;

    const BAR: BarLook = BarLook {
        fill: (0, 0, 0, 0),
        back: (0, 0, 0, 0),
        height_px: 6,
        min_width_px: 18,
        max_width_px: 220,
        gap_px: 4,
    };

    /// The credits in the top strip: the figure ends at the right edge of its place whatever it is, the
    /// label stands before it.
    #[test]
    fn the_readout_says_the_label_and_the_credits() {
        let look = MoneyLook::embedded();
        let top = &crate::hud_layout::shipped_look().full.top;
        for credits in [0, 1000, 123_456] {
            let mut ui = Ui::new(sf_ui::UiConfig::default());
            ui.record_texts();
            ui.begin_frame(sf_ui::UiInput::default(), (1920, 1080), 1.0);
            let rect = Rect::new(100.0, 0.0, 300.0, 44.0);
            readout(&mut ui, rect, top, 1.0, &look, credits, false);
            let texts: Vec<_> = ui.texts().collect();
            let place = |want: &str| texts.iter().find(|(t, _)| *t == want).expect("drawn").1;
            let (figure, label) = (place(&credits.to_string()), place("Credits"));
            assert!((figure.right() - rect.right()).abs() <= 1.0, "{figure:?}");
            assert!(label.right() < figure.x && label.x >= rect.x);
        }
    }

    #[test]
    fn few_credits_or_a_waiting_build_use_the_warning_ink() {
        let look = MoneyLook::embedded();
        let ink = &crate::hud_material::shipped().ink;
        assert_eq!(readout_color(&look, 100, false), ink.credits);
        assert_eq!(readout_color(&look, 99, false), ink.rust);
        assert_eq!(readout_color(&look, 5000, true), ink.rust);
    }

    #[test]
    fn the_strokes_stand_at_the_right_end_of_the_bar_and_out_of_it() {
        let look = MoneyLook::embedded();
        let rects = bar_rects([100.0, 300.0], [200.0, 300.0], 400, &BAR, 1.0).unwrap();
        let [a, b] = pause_strokes(&rects, &look.paused, 1.0);
        // Bar: x 100..200, y 304..310. Strokes: 3 wide, 3 apart, 3 above and below.
        assert_eq!(
            a,
            [
                (197.0, 301.0),
                (200.0, 301.0),
                (200.0, 313.0),
                (197.0, 313.0)
            ]
        );
        assert_eq!(
            b,
            [
                (203.0, 301.0),
                (206.0, 301.0),
                (206.0, 313.0),
                (203.0, 313.0)
            ]
        );
        // The UI scale scales the strokes.
        let rects = bar_rects([100.0, 300.0], [300.0, 300.0], 400, &BAR, 2.0).unwrap();
        let [a, _] = pause_strokes(&rects, &look.paused, 2.0);
        assert_eq!(a[1].0 - a[0].0, 6.0);
    }
}
