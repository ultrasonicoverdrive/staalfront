//! The shared look of the menus (WP11.17a, WP11.17n): `assets/config/ui_theme.ron`.
//!
//! The theme names the plates of the panels, the rows and the buttons in each of their states (one painted
//! box each, [`crate::plate`]), the text colours, the accents, the type rules (upper-case spaced labels, the
//! floor of every text size) and the marks of the button states. Everything that tunes what the player sees
//! is here (PLAN.md section 5 rule 6). [`Theme::from_ron_str`] checks the numbers and the contrast of every
//! text colour against the lightest (for dark ink, the darkest) paint of the plate it stands on, so a theme
//! that would make text hard to read does not load.

use serde::Deserialize;

use crate::color::Color;
use crate::plate::BoxLook;

macro_rules! plates {
    ($($(#[$doc:meta])* $field:ident $kind:ident),* $(,)?) => {
        /// The plates of the theme.
        #[derive(Clone, Debug, PartialEq, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct Plates {
            $($(#[$doc])* pub $field: BoxLook,)*
        }

        /// Which plate of the theme.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum PlateKind {
            $($kind,)*
        }

        impl PlateKind {
            pub const ALL: &'static [PlateKind] = &[$(PlateKind::$kind,)*];
        }

        impl Plates {
            pub fn get(&self, kind: PlateKind) -> &BoxLook {
                match kind {
                    $(PlateKind::$kind => &self.$field,)*
                }
            }
        }
    };
}

plates! {
    /// Behind lists, settings and notes.
    panel Panel,
    /// The band behind a row of a list.
    row Row,
    button Button,
    hover Hover,
    pressed Pressed,
    /// A disabled button.
    off Off,
    /// The current choice: the open tab, the chosen map.
    chosen Chosen,
    /// The button of a screen that goes on, and that button under the pointer and held down.
    primary Primary,
    primary_hover PrimaryHover,
    primary_pressed PrimaryPressed,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TextColors {
    pub label: Color,
    pub label_idle_pct: u8,
    pub body: Color,
    pub heading: Color,
    pub hint: Color,
    /// The dark label of a primary button.
    pub ink: Color,
    /// The name of the chosen row.
    pub chosen: Color,
    pub disabled: Color,
    pub warning: Color,
}

/// The faction accents (chrome only).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Accents {
    pub ochre: Color,
    pub crimson: Color,
}

/// Which accent the chrome wears: the faction of the player (neutral = ochre).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    Ochre,
    Crimson,
}

impl Accents {
    pub fn get(&self, a: Accent) -> Color {
        match a {
            Accent::Ochre => self.ochre,
            Accent::Crimson => self.crimson,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TypeRules {
    pub label_upper: bool,
    pub label_tracking_pct: u8,
    pub heading_tracking_pct: u8,
    /// A heading row of a menu (the condensed face looks small at the body's size): this many percent of the body's size.
    pub heading_text_pct: u16,
    pub label_pad_px: u16,
    /// The floor of every text size, physical pixels.
    pub min_text_px: u16,
    /// The face of menu titles and of headings (fix round of WP11.17a: the condensed display face).
    pub title_face: crate::text::Face,
    pub heading_face: crate::text::Face,
    /// The face of the labels of small plates (the sidebar's tabs and mode buttons), where the
    /// body face does not fit upper case.
    pub compact_label_face: crate::text::Face,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct States {
    /// The bar at the left edge of a hovered or pressed button.
    pub bar: Color,
    pub bar_px: u16,
    pub pressed_bar_px: u16,
    pub bracket_px: u16,
    pub bracket_len_px: u16,
    pub bracket: Color,
    pub hatch_px: u16,
    pub hatch_gap_px: u16,
    pub hatch_strokes: u8,
    pub hatch: Color,
    pub underline_px: u16,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Contrast {
    pub label_x100: u16,
    pub body_x100: u16,
}

/// `assets/config/ui_theme.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Theme {
    pub plates: Plates,
    /// How far the band of a row stands out beside and above its row, logical pixels.
    pub row_out_px: (u16, u16),
    pub text: TextColors,
    pub accents: Accents,
    pub type_: TypeRules,
    pub states: States,
    pub contrast: Contrast,
}

/// The shipped theme, compiled into the game.
pub const EMBEDDED: &str = include_str!("../../../assets/config/ui_theme.ron");

impl Theme {
    /// The shipped theme. It is checked by a test, so this cannot fail in a build that passed.
    pub fn embedded() -> Self {
        Self::from_ron_str(EMBEDDED).expect("the shipped ui_theme.ron parses and passes its checks")
    }

    /// Parse and check a theme.
    pub fn from_ron_str(text: &str) -> Result<Self, String> {
        let theme: Theme = ron::from_str(text).map_err(|e| format!("ui_theme.ron: {e}"))?;
        let problems = theme.check();
        if problems.is_empty() {
            Ok(theme)
        } else {
            Err(format!("ui_theme.ron: {}", problems.join("; ")))
        }
    }

    /// Everything wrong with the theme (empty = fine): sizes in range, and every text colour
    /// readable on the material it is drawn on.
    pub fn check(&self) -> Vec<String> {
        let mut out = Vec::new();
        for &kind in PlateKind::ALL {
            let look = self.plates.get(kind);
            let name = format!("{kind:?}");
            out.extend(look.check(&name).err());
            if look.glow.3 > 0 || look.light.3 > 0 {
                out.push(format!(
                    "{name}: a plate under text has no glow and no light"
                ));
            }
            if look.paint.iter().any(|(_, c)| c.3 != 255) {
                out.push(format!("{name}: the paint under text is opaque"));
            }
        }
        if self.text.label_idle_pct == 0 || self.text.label_idle_pct > 100 {
            out.push("text.label_idle_pct must be 1 to 100".into());
        }
        let t = &self.type_;
        if !(12..=24).contains(&t.min_text_px) {
            out.push(format!(
                "type_.min_text_px {} not in 12..=24 (12 px is the text floor)",
                t.min_text_px
            ));
        }
        if !(100..=150).contains(&t.heading_text_pct) {
            out.push("type_.heading_text_pct must be 100 to 150".into());
        }
        if t.label_tracking_pct > 30 || t.heading_tracking_pct > 30 {
            out.push("type_: tracking up to 30 percent of the em".into());
        }
        let s = &self.states;
        if s.bar_px == 0 || s.pressed_bar_px <= s.bar_px {
            out.push("states: bar_px above 0 and pressed_bar_px wider than it".into());
        }
        if s.bracket_px == 0 || s.bracket_len_px <= s.bracket_px {
            out.push("states: bracket_px above 0 and bracket_len_px longer than it".into());
        }
        if s.hatch_px == 0 || s.hatch_strokes == 0 || s.hatch_gap_px <= s.hatch_px {
            out.push(
                "states: hatch_px and hatch_strokes above 0, hatch_gap_px wider than a stroke"
                    .into(),
            );
        }
        if s.underline_px == 0 {
            out.push("states: underline_px above 0".into());
        }
        if self.contrast.label_x100 < 700 || self.contrast.body_x100 < 450 {
            out.push("contrast: at least 7:1 for labels and 4.5:1 for body text".into());
        }
        for rule in self.contrast_rules() {
            let got = self.worst_contrast_x100(&rule);
            if got < u32::from(rule.min_x100) {
                out.push(format!(
                    "{:?} text on {:?}: contrast {}.{:02}:1 under {}.{:02}:1",
                    rule.text,
                    rule.plate,
                    got / 100,
                    got % 100,
                    rule.min_x100 / 100,
                    rule.min_x100 % 100
                ));
            }
        }
        out
    }

    /// Which text is drawn on which plate, and the contrast it needs. A disabled label is exempt.
    pub fn contrast_rules(&self) -> Vec<ContrastRule> {
        use PlateKind::*;
        use TextRole::*;
        let (l, b) = (self.contrast.label_x100, self.contrast.body_x100);
        let rule = |text, plate, min_x100| ContrastRule {
            text,
            plate,
            min_x100,
        };
        vec![
            rule(Label, Button, l),
            rule(Label, Hover, l),
            rule(Label, Pressed, l),
            rule(Label, PlateKind::Chosen, l),
            rule(Ink, Primary, l),
            rule(Ink, PrimaryHover, l),
            // Held down for a moment: body contrast.
            rule(Ink, PrimaryPressed, b),
            rule(Label, Panel, l),
            rule(Body, Panel, b),
            rule(Heading, Panel, b),
            rule(Hint, Panel, b),
            rule(Warning, Panel, b),
            rule(Body, Row, b),
            rule(TextRole::Chosen, Row, b),
        ]
    }

    pub fn text_color(&self, role: TextRole) -> Color {
        match role {
            TextRole::Label => self.text.label,
            TextRole::Body => self.text.body,
            TextRole::Heading => self.text.heading,
            TextRole::Hint => self.text.hint,
            TextRole::Ink => self.text.ink,
            TextRole::Warning => self.text.warning,
            TextRole::Chosen => self.text.chosen,
        }
    }

    /// The lowest contrast (times 100) of the rule's text against any paint of its plate. An idle label is
    /// drawn at `label_idle_pct` of its alpha: it is taken as the mix of the two.
    pub fn worst_contrast_x100(&self, rule: &ContrastRule) -> u32 {
        let ink = self.text_color(rule.text);
        let part = if rule.text == TextRole::Label
            && matches!(rule.plate, PlateKind::Button | PlateKind::Chosen)
        {
            f32::from(self.text.label_idle_pct) / 100.0
        } else {
            1.0
        };
        let paint = &self.plates.get(rule.plate).paint;
        let worst = paint.iter().map(|&(_, c)| {
            let back = luminance_srgb(c);
            contrast_x100(luminance_srgb(ink) * part + back * (1.0 - part), back)
        });
        worst.min().unwrap_or(0)
    }
}

/// Which text colour of the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    Label,
    Body,
    Heading,
    Hint,
    Ink,
    Warning,
    Chosen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContrastRule {
    pub text: TextRole,
    pub plate: PlateKind,
    pub min_x100: u16,
}

/// sRGB level to linear light (0..1).
pub fn srgb_to_linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light (0..1) to an sRGB level.
pub fn linear_to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round() as u8
}

/// WCAG relative luminance of an sRGB colour.
pub fn luminance_srgb(c: Color) -> f32 {
    0.2126 * srgb_to_linear(c.0) + 0.7152 * srgb_to_linear(c.1) + 0.0722 * srgb_to_linear(c.2)
}

/// WCAG contrast ratio of two luminances, times 100, rounded to the nearest.
pub fn contrast_x100(a: f32, b: f32) -> u32 {
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    ((hi + 0.05) / (lo + 0.05) * 100.0).round() as u32
}

#[cfg(test)]
mod tests;
