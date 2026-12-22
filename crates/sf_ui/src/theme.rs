//! The shared look of the menus and the HUD (WP11.17a): `assets/config/ui_theme.ron`.
//!
//! The theme names four materials (painted steel, canvas, map-table paper, instrument recess) that
//! [`crate::skin`] generates into the atlas, the text colours, the faction accents, the type rules
//! (upper-case spaced labels, the floor of every text size) and the marks of the button states.
//! Everything that tunes what the player sees is here (PLAN.md section 5 rule 6); the code only
//! knows the recipes. [`Theme::from_ron_str`] checks the numbers and the contrast of every text
//! colour against the lightest (or, for dark ink, the darkest) texel of the generated material it
//! sits on, so a theme that would make text hard to read does not load.

use serde::Deserialize;

use crate::color::Color;

/// One generated material (see [`crate::skin::material`] for the recipe).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Material {
    /// The face colour; its alpha is the alpha of the whole material.
    pub base: Color,
    /// Wear on the edges, the stitched line, the lower lip.
    pub light: Color,
    /// The seam round the edge.
    pub dark: Color,
    /// Largest mottling step, sRGB levels plus and minus.
    pub noise: u8,
    pub seed: u32,
    /// Side of the square image.
    pub size_texels: u32,
    /// Nine-slice corner in texels, and how wide it is drawn (logical px).
    pub border_texels: u32,
    pub border_px: u16,
    pub seam_texels: u32,
    /// The clipped top-right corner (0 = square).
    pub clip_texels: u32,
    /// How much of the edge band shows wear, percent at the very edge.
    pub wear_pct: u8,
    /// Inset of a dashed stitched line (0 = none).
    pub stitch_texels: u32,
    /// A lighter lower edge and a darker upper edge: a recess.
    pub lip: bool,
    /// Fold lines through the middle: paper.
    pub folds: bool,
    /// A band inside the seam lit from above: top and left lighter, bottom and right darker by
    /// `bevel_levels` sRGB levels (0 texels = flat).
    pub bevel_texels: u32,
    pub bevel_levels: u8,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Materials {
    pub steel: Material,
    pub canvas: Material,
    pub paper: Material,
    pub recess: Material,
}

/// Which material a plate is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialKind {
    Steel,
    Canvas,
    Paper,
    Recess,
}

impl MaterialKind {
    pub const ALL: [MaterialKind; 4] = [
        MaterialKind::Steel,
        MaterialKind::Canvas,
        MaterialKind::Paper,
        MaterialKind::Recess,
    ];
}

impl Materials {
    pub fn get(&self, kind: MaterialKind) -> &Material {
        match kind {
            MaterialKind::Steel => &self.steel,
            MaterialKind::Canvas => &self.canvas,
            MaterialKind::Paper => &self.paper,
            MaterialKind::Recess => &self.recess,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TextColors {
    pub label: Color,
    pub label_idle_pct: u8,
    pub body: Color,
    pub heading: Color,
    pub hint: Color,
    pub ink: Color,
    pub disabled: Color,
    pub warning: Color,
    /// A softer label on a live plate (a sidebar tab with nothing to build; still 4.5:1).
    pub dim: Color,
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
    /// The plate is multiplied by these (vertex colour): idle, hover, pressed, disabled.
    pub idle_shade: Color,
    pub hover_shade: Color,
    pub pressed_shade: Color,
    pub disabled_shade: Color,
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
    pub materials: Materials,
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
        for kind in MaterialKind::ALL {
            let m = self.materials.get(kind);
            let name = format!("{kind:?}");
            if !(8..=128).contains(&m.size_texels) {
                out.push(format!(
                    "{name}: size_texels {} not in 8..=128",
                    m.size_texels
                ));
            }
            if m.border_texels == 0 || 2 * m.border_texels >= m.size_texels {
                out.push(format!(
                    "{name}: border_texels {} must be above 0 and under half the size",
                    m.border_texels
                ));
            }
            if m.seam_texels >= m.border_texels || m.clip_texels >= m.border_texels {
                out.push(format!(
                    "{name}: the seam and the clipped corner must lie inside the border"
                ));
            }
            if m.seam_texels + m.bevel_texels >= m.border_texels || m.bevel_levels > 64 {
                out.push(format!(
                    "{name}: the bevel must lie inside the border and be up to 64 levels"
                ));
            }
            if m.stitch_texels >= m.border_texels {
                out.push(format!(
                    "{name}: the stitched line must lie inside the border"
                ));
            }
            if m.wear_pct > 100 || m.noise > 32 {
                out.push(format!("{name}: wear_pct up to 100 and noise up to 32"));
            }
            if m.border_px == 0 {
                out.push(format!("{name}: border_px must be above 0"));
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
                    "{:?} text on {:?} ({:?}): contrast {}.{:02}:1 under {}.{:02}:1",
                    rule.text,
                    rule.material,
                    rule.region,
                    got / 100,
                    got % 100,
                    rule.min_x100 / 100,
                    rule.min_x100 % 100
                ));
            }
        }
        out
    }

    /// Which text is drawn on which material, and the contrast it needs.
    pub fn contrast_rules(&self) -> Vec<ContrastRule> {
        use MaterialKind::*;
        use Region::*;
        use TextRole::*;
        let (l, b) = (self.contrast.label_x100, self.contrast.body_x100);
        vec![
            // Button labels sit anywhere on a plate inside its seam and bevel (small plates put
            // text over the rest of the edge band, the worn part).
            rule(Label, Steel, Inner, l),
            // The softer label of a live plate (an empty sidebar tab): body contrast.
            rule(Dim, Steel, Inner, b),
            // Titles and body text inside a panel; the edge band holds the stitched line.
            rule(Label, Canvas, Face, l),
            rule(Body, Canvas, All, b),
            rule(Heading, Canvas, Face, b),
            rule(Hint, Canvas, Face, b),
            rule(Warning, Canvas, Face, b),
            rule(Body, Recess, All, b),
            // Paper's seam and fold lines are darker than its face; text keeps inside the border.
            rule(Ink, Paper, Face, b),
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
            TextRole::Dim => self.text.dim,
        }
    }

    /// The lowest contrast (times 100) of the rule's text against any texel of its material in
    /// the rule's region, with the plate at its brightest state (hover is the full material).
    pub fn worst_contrast_x100(&self, rule: &ContrastRule) -> u32 {
        let m = self.materials.get(rule.material);
        let img = crate::skin::material(m);
        let text = luminance_srgb(self.text_color(rule.text));
        let s = m.size_texels;
        let inner = match rule.region {
            Region::All => 0,
            Region::Inner => m.seam_texels + m.bevel_texels,
            Region::Face => m.border_texels,
        };
        let mut worst = u32::MAX;
        for y in inner..s - inner {
            for x in inner..s - inner {
                let i = ((y * s + x) * 4) as usize;
                if img[i + 3] == 0 {
                    continue;
                }
                // The texels are linear light (see `skin::material`); a translucent texel is taken
                // over white, the worst case for light text, and over black for dark ink.
                let a = f32::from(img[i + 3]) / 255.0;
                let lum = luminance_linear([img[i], img[i + 1], img[i + 2]]);
                let back = if text > 0.5 {
                    lum * a + (1.0 - a)
                } else {
                    lum * a
                };
                worst = worst.min(contrast_x100(text, back));
            }
        }
        worst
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
    Dim,
}

/// Where on a material text may stand: anywhere, inside the seam and the bevel, or only inside the
/// nine-slice border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    All,
    Inner,
    Face,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContrastRule {
    pub text: TextRole,
    pub material: MaterialKind,
    pub region: Region,
    pub min_x100: u16,
}

fn rule(text: TextRole, material: MaterialKind, region: Region, min: u16) -> ContrastRule {
    ContrastRule {
        text,
        material,
        region,
        min_x100: min,
    }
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

/// Relative luminance of a texel that holds linear light.
pub fn luminance_linear(c: [u8; 3]) -> f32 {
    (0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])) / 255.0
}

/// WCAG contrast ratio of two luminances, times 100, rounded to the nearest.
pub fn contrast_x100(a: f32, b: f32) -> u32 {
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    ((hi + 0.05) / (lo + 0.05) * 100.0).round() as u32
}

#[cfg(test)]
mod tests;
