//! The build pictures (WP11.17h, `docs/pipeline/hud_pictures.md`, `docs/rules/sidebar.md`): small
//! pictures of each priced role, rendered by `sf_icon_gen --pictures` from the role's own model (the
//! glTF file the game draws for that faction) and committed under `assets/ui/pictures/`.
//!
//! Two files live there:
//! - `recipe.ron` ([`Recipe`]): how a picture is made (camera, light, sizes, the post step);
//! - `pictures.ron` ([`Manifest`]): what was made, one entry per role and faction, with the hash of
//!   the inputs it was made from ([`input_hash`]).
//!
//! A picture is stale when its inputs changed after it was made: the model file, an image the model
//! names, the recipe or the light preset the recipe names. [`stale_pictures`] says which; the asset
//! check fails on any, and the fix is one command (`cargo run -p sf_icon_gen -- --pictures`). The
//! check compares inputs, never a fresh drawing: the GPU adapters do not draw byte-equal pictures
//! (measured in WP11.17h, see the pipeline page), so a compare with a new render would fail on every
//! machine that did not make them. It does compare each file's bytes with the hash the generator
//! wrote ([`Entry::pngs`]), and flags files no entry names ([`orphans`]).
//!
//! ```
//! use sf_data::pictures::{Manifest, Recipe};
//!
//! let recipe = Recipe::embedded();
//! assert!(recipe.sizes.len() >= 1);
//! let manifest = Manifest::embedded();
//! assert!(!manifest.pictures.is_empty());
//! ```

pub mod filter;

use std::path::Path;

use serde::Deserialize;
use sf_math::hash::Fnv1a64;

use crate::light_look::LightLook;
use crate::units::{Category, Faction, Model, UnitDefs};

/// The recipe, compiled in.
pub const EMBEDDED_RECIPE: &str = include_str!("../../../assets/ui/pictures/recipe.ron");
/// The manifest, compiled in.
pub const EMBEDDED_MANIFEST: &str = include_str!("../../../assets/ui/pictures/pictures.ron");
/// Where the pictures live, relative to `assets/`.
pub const PICTURE_DIR: &str = "ui/pictures";
/// The recipe's path, relative to `assets/`.
pub const RECIPE_FILE: &str = "ui/pictures/recipe.ron";
/// The manifest's path, relative to `assets/`.
pub const MANIFEST_FILE: &str = "ui/pictures/pictures.ron";

/// The largest side of a picture, in pixels (a sanity bound of the recipe check, not a look).
const MAX_SIDE: u16 = 512;

/// The dark rim drawn one pixel out from the picture's alpha edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rim {
    /// sRGB.
    pub color: (u8, u8, u8),
    /// Opacity of the rim where the model next to it is opaque, percent.
    pub alpha_pct: u8,
}

/// The soft ground shadow: an ellipse under the model's lowest point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundShadow {
    /// sRGB.
    pub color: (u8, u8, u8),
    /// Opacity in its centre, percent.
    pub alpha_pct: u8,
    /// Width of the ellipse in percent of the model's width in the picture.
    pub width_pct: u8,
    /// Height of the ellipse in percent of the picture's height.
    pub height_pct: u8,
}

/// The two colours of the sign in the corner of an infantry picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Badge {
    /// What is light in the icon (its disc), sRGB.
    pub disc: (u8, u8, u8),
    /// What is dark in it (the sign).
    pub sign: (u8, u8, u8),
}

/// The colours of a scene (WP11.17m-4), sRGB: each side has its own weather and its own earth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Air {
    /// The sky at the top and at the horizon, and what the low sun adds round it.
    pub top: (u8, u8, u8),
    pub low: (u8, u8, u8),
    pub glow: (u8, u8, u8),
    /// The hills behind and before.
    pub far: (u8, u8, u8),
    pub near: (u8, u8, u8),
    /// The ground at the horizon and at the lower edge.
    pub earth: (u8, u8, u8),
    pub foot: (u8, u8, u8),
    /// The same two of the sea.
    pub sea: (u8, u8, u8),
    pub deep: (u8, u8, u8),
    /// The colour of the light on the model: times this, per channel.
    pub gain_pct: (u8, u8, u8),
}

/// A line of hills: its foot over the horizon and its height, percent of the picture's height, and how wide
/// a hill is, pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hills {
    pub over_pct: u8,
    pub rise_pct: u8,
    pub cell_px: u8,
}

/// How a vessel lies in the sea (WP11.17m-4). Heights in pixels from its waterline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hull {
    /// The foam against it: how far it reaches and how white it is.
    pub foam_px: u8,
    pub foam_pct: u8,
    /// A tuft of it, width and height.
    pub tuft_px: (u8, u8),
    /// Its mirror image in the water, dark: how far that reaches and how strong it is.
    pub mirror_px: u8,
    pub mirror_pct: u8,
}

/// What stands behind and under a model (WP11.17m-4). Places in percent of the picture's height or width.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub meridian: Air,
    pub veyran: Air,
    /// Where sky and ground meet, from the top: one of three for each card.
    pub horizons_pct: [u8; 3],
    /// The low sun: how far from the left and how far over the horizon its middle stands, one of three for each
    /// card, and its radii.
    pub suns_pct: [(u8, u8); 3],
    pub glow_radius_pct: (u8, u8),
    /// Two layers of cloud: width and height of a spot in pixels, and how many grey levels it moves the sky.
    pub clouds: ((u8, u8, u8), (u8, u8, u8)),
    pub far: Hills,
    pub near: Hills,
    /// The trees on the near hills: the width of one and the most it stands over them, pixels.
    pub trees_px: (u8, u8),
    /// How much of the hills' feet the mist takes, percent.
    pub mist_pct: u8,
    /// Two layers of soft spots on the ground, lying in perspective: their size and the levels they move it.
    pub grain: ((u8, u8), (u8, u8)),
    /// The tracks in the ground: the levels they darken it.
    pub tracks: u8,
    /// The roles that lie on the sea, with how many pixels of each are under water, and the levels of its
    /// waves.
    pub afloat: Vec<(String, u8)>,
    pub waves: u8,
    pub hull: Hull,
    /// The pool of light on the ground: its middle, its radii, and the brightness outside and in the middle.
    pub pool_at_pct: (u8, u8),
    pub pool_radius_pct: (u8, u8),
    pub pool_low_pct: u8,
    pub pool_high_pct: u8,
    /// How much darker the corners are, percent.
    pub vignette_pct: u8,
    pub seed: u32,
}

impl Scene {
    /// How deep `role` lies in the sea, pixels; `None` = it stands on the ground.
    pub fn draft_of(&self, role: &str) -> Option<i64> {
        let of = self.afloat.iter().find(|(r, _)| r == role);
        of.map(|(_, draft)| i64::from(*draft))
    }

    /// The colours of `faction`'s scene.
    pub fn air(&self, faction: Faction) -> &Air {
        match faction {
            Faction::Veyran => &self.veyran,
            Faction::Meridian | Faction::Neutral => &self.meridian,
        }
    }
}

/// The shadow a model throws on the ground: its own outline, laid down away from the sun.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thrown {
    /// The reach of one of the three passes that soften it, pixels.
    pub blur_px: u8,
    /// The height of the shadow against the model's, percent.
    pub flat_pct: u8,
    /// How far its top leans to the right, percent of the model's height.
    pub lean_pct: u8,
    pub alpha_pct: u8,
    /// Right under the model's own lower line: how far down it is dark, pixels, and how dark.
    pub contact_px: u8,
    pub contact_pct: u8,
}

/// The cool light from behind that draws the model's edge (WP11.17m-4): a drawing of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackLight {
    /// The way it travels, hundredths, as [`Recipe::sun_direction_pct`].
    pub direction_pct: (i16, i16, i16),
    /// Its linear strength per channel, percent.
    pub color_pct: (u16, u16, u16),
}

/// The light of the finished picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grade {
    /// The brightness of the model in the upper left corner and in the lower right one.
    pub key_pct: u8,
    pub key_far_pct: u8,
    /// How much of the local contrast is added.
    pub sharpen_pct: u8,
    /// Grain, the same in all three channels: at most this many grey levels up or down; 0 = none.
    pub grain: u8,
}

/// The upright picture of what is selected (WP11.17m-6), made from the same models: what is different from the
/// cards. The camera stands low and nearly before the model, so that a soldier shows a face and a vehicle its
/// front. How a model is framed is a rule over its own outline ([`Cut`]); no role has numbers of its own but one that
/// has to be `turned`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Portrait {
    /// The size written: one and a half times the largest place it has in the panel at scale 1.
    pub size: (u16, u16),
    /// As those of [`Recipe`].
    pub yaw_deg: i16,
    pub pitch_deg: i16,
    /// The pictures (by their file) whose model shows this camera the back of what it is known by, or hides it: how
    /// far it is turned, degrees, under the same light.
    pub turned: Vec<(String, i16)>,
    pub fill_pct: u8,
    pub infantry_top_pct: u8,
    pub crew_top_pct: u8,
    pub foot_pct: u8,
    /// How much wider than its frame a model may be, percent of the frame: that much is cut off.
    pub wider_pct: u8,
    /// The same of a structure: with the camera at its corner the longer of its two sides fills the frame then.
    pub structure_wider_pct: u8,
    /// The top of a figure that is never cut at the sides, percent of its height: its head.
    pub crown_pct: u8,
    /// Where sky and ground meet: lower than on a card, for the camera is lower.
    pub horizons_pct: [u8; 3],
    /// How deep a vessel lies, percent of its depth on a card: it is drawn larger.
    pub draft_pct: u8,
    /// Where across the picture the front of anything but a figure stands, percent: the middle of what a frame
    /// narrower than the picture shows ([`Entry::focus_pct`]). A figure has its head there.
    pub front_focus_pct: u8,
    /// The light, as the fields of [`Recipe`] with these names: a key from one side, little from the sky.
    pub sun_direction_pct: (i16, i16, i16),
    pub exposure_pct: u16,
    pub ambient_pct: u8,
    pub back_light: BackLight,
    pub self_shadow_pct: u8,
    pub smooth_deg: u8,
    /// As [`Grade::grain`].
    pub grain: u8,
}

impl Portrait {
    /// How far the model of the picture `file` is turned for its portrait, degrees.
    pub fn turn_of(&self, file: &str) -> i16 {
        let mut all = self.turned.iter();
        all.find(|t| t.0 == file).map_or(0, |t| t.1)
    }

    fn check(&self, sizes: &[(u16, u16)]) -> Result<(), String> {
        let (w, h) = self.size;
        if !(8..=MAX_SIDE).contains(&w) || !(8..=MAX_SIDE).contains(&h) || w >= h {
            return Err(format!(
                "portrait.size {w}x{h}: upright, each side 8..={MAX_SIDE}"
            ));
        }
        if sizes.contains(&self.size) {
            return Err("portrait.size: a card has that size".into());
        }
        if !(-180..=180).contains(&self.yaw_deg) || !(1..=89).contains(&self.pitch_deg) {
            return Err("portrait: yaw_deg -180..=180, pitch_deg 1..=89".into());
        }
        if self.turned.iter().any(|t| !(-180..=180).contains(&t.1)) {
            return Err("portrait.turned: -180..=180 degrees".into());
        }
        if !(50..=100).contains(&self.fill_pct) || !(30..=100).contains(&self.infantry_top_pct) {
            return Err("portrait: fill_pct 50..=100, infantry_top_pct 30..=100".into());
        }
        if self.wider_pct > 100 || !(5..=30).contains(&self.crown_pct) {
            return Err("portrait: wider_pct at most 100, crown_pct 5..=30".into());
        }
        if !self.horizons_pct.iter().all(|h| (10..=80).contains(h)) {
            return Err("portrait.horizons_pct: 10..=80".into());
        }
        if !(50..=250).contains(&self.draft_pct) {
            return Err("portrait.draft_pct: 50..=250".into());
        }
        if !(self.infantry_top_pct..=100).contains(&self.crew_top_pct) {
            return Err("portrait.crew_top_pct: infantry_top_pct..=100".into());
        }
        if !(60..=95).contains(&self.foot_pct) || self.front_focus_pct > 100 {
            return Err("portrait: foot_pct 60..=95, front_focus_pct at most 100".into());
        }
        if !(self.wider_pct..=100).contains(&self.structure_wider_pct) {
            return Err("portrait.structure_wider_pct: wider_pct..=100".into());
        }
        check_light(self.sun_direction_pct, self.exposure_pct, &self.back_light)
            .and_then(|()| check_figure(self.self_shadow_pct, self.smooth_deg, self.grain))
            .map_err(|e| format!("portrait: {e}"))
    }
}

/// The light of a picture: its sun, how bright it is, and the light from behind.
fn check_light(
    (x, y, z): (i16, i16, i16),
    exposure_pct: u16,
    back: &BackLight,
) -> Result<(), String> {
    if [x, y, z].iter().any(|v| !(-100..=100).contains(v)) || y > -10 {
        return Err(format!(
            "sun_direction_pct {:?}: each part -100..=100, the vertical one below -10",
            (x, y, z)
        ));
    }
    if !(50..=400).contains(&exposure_pct) {
        return Err(format!("exposure_pct {exposure_pct} is not in 50..=400"));
    }
    let (bx, by, bz) = back.direction_pct;
    if [bx, by, bz].iter().any(|v| !(-100..=100).contains(v)) || (bx, by, bz) == (0, 0, 0) {
        return Err("back_light.direction_pct: each part -100..=100, not all 0".into());
    }
    Ok(())
}

/// The shadow a model throws on itself, the smoothing of a figure and the grain.
fn check_figure(self_shadow_pct: u8, smooth_deg: u8, grain: u8) -> Result<(), String> {
    if self_shadow_pct > 100 || smooth_deg > 89 || grain > 16 {
        return Err("self_shadow_pct at most 100, smooth_deg 89, grain 16".into());
    }
    Ok(())
}

/// What may be cut off at the sides of a model that is wider than its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Nothing: the whole width stands in the picture.
    Nothing,
    /// The rear, at the right: the front, which looks left, is whole.
    Rear { wider_pct: u8 },
    /// Either side of a figure, but nothing of the top `crown_pct` of its height: the head is whole.
    BesideTheCrown { wider_pct: u8, crown_pct: u8 },
}

/// How a picture is made (`assets/ui/pictures/recipe.ron`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    /// Bumped whenever the generator's code changes what it draws: it is part of every input hash,
    /// so a new version makes every picture stale.
    pub version: u32,
    /// The preset of `light_look.ron` whose colours light the model.
    pub light: String,
    /// The way the sun's light travels in the picture, in hundredths (x east, y up, z south as in
    /// `light_look.ron`): the picture's own sun, so both faces the camera sees are lit whatever the
    /// preset's sun does on the field. The vertical part below -10.
    pub sun_direction_pct: (i16, i16, i16),
    /// The preset's sun and sky times this, percent: the pictures sit on dark wells, so the model is
    /// lit brighter than on the field (an exposure, before the sRGB encode).
    pub exposure_pct: u16,
    /// The light of sky and ground times this on top of it: less makes the shaded sides darker.
    pub ambient_pct: u8,
    /// How much of the sun a part loses that another part of the model stands before, percent; 0 = the model
    /// throws no shadow on itself.
    pub self_shadow_pct: u8,
    /// A figure is shaded round where its faces meet at no more than this angle, degrees; 0 = as its normals are.
    pub smooth_deg: u8,
    /// The camera's turn round the model, degrees from the model's front (+X) towards +Z.
    pub yaw_deg: i16,
    /// How far the camera looks down, degrees above the horizon (1..=89).
    pub pitch_deg: i16,
    /// The model is drawn at this many times the largest size, then filtered down.
    pub supersample: u8,
    /// The sizes written, width and height in pixels; the game loads the largest.
    pub sizes: Vec<(u16, u16)>,
    /// How much of the picture the model (with its shadow) fills on its limiting side, percent.
    pub fill_pct: u8,
    /// How far a whole model stands over the middle, percent of the picture's height: the dark foot of a
    /// tile lies over the lower part.
    pub raise_pct: u8,
    /// Where the lowest row of a whole model stands at least, percent of the picture's height from the top: a low
    /// one has the sky over it and not the ground before it. 0 = by `raise_pct` alone.
    pub foot_pct: u8,
    /// An infantry role shows only the top of its figure, this many percent of its height (head to
    /// thigh, standing on the picture's lower edge, no ground shadow): a whole figure is a thin
    /// sliver in a wide well and the kinds cannot be told apart. 100 = the whole figure.
    pub infantry_top_pct: u8,
    /// Infantry roles shown whole all the same (with their ground shadow): a crew whose weapon
    /// stands beside it on the ground (the heavy gun team), which the cut would take away.
    pub whole: Vec<String>,
    /// How much of the height of such a crew is shown, percent.
    pub crew_top_pct: u8,
    /// The side of the role's strategic icon (`icon` in `unit_defs.ron`, `assets/icons/<icon>.png`)
    /// baked into the bottom-left corner of every infantry picture, percent of the picture's height;
    /// 0 = none. Rifleman, scout and engineer models look alike at tile size; their signs do not.
    pub glyph_pct: u8,
    /// How far over the lower edge that icon stands, percent of the picture's height: over the name in the
    /// foot of a tile.
    pub glyph_up_pct: u8,
    /// The colours of that icon in the picture.
    pub badge: Badge,
    /// The team colour the picture is drawn with (sRGB, a muted neutral); the game tints the team
    /// area with the player's colour through the mask.
    pub team_neutral: (u8, u8, u8),
    /// A pixel belongs to the team area when the white-team and the black-team drawings differ by
    /// more than this on some channel (0..=255).
    pub mask_threshold: u8,
    /// Saturation kept by the post step, percent (100 = as drawn).
    pub saturation_pct: u8,
    /// The rim.
    pub rim: Rim,
    /// The ground shadow.
    pub shadow: GroundShadow,
    /// The light from behind.
    pub back_light: BackLight,
    /// The scene, the thrown shadow and the light of the finished picture.
    pub scene: Scene,
    pub thrown: Thrown,
    pub grade: Grade,
    /// The upright picture of what is selected.
    pub portrait: Portrait,
}

impl Recipe {
    /// Reads and checks a recipe. The error says what is wrong.
    pub fn parse(text: &str) -> Result<Recipe, String> {
        let r: Recipe = ron::from_str(text).map_err(|e| e.to_string())?;
        if r.light.is_empty() {
            return Err("light: name a preset of light_look.ron".into());
        }
        if !(-180..=180).contains(&r.yaw_deg) {
            return Err(format!("yaw_deg {} is not in -180..=180", r.yaw_deg));
        }
        if !(1..=89).contains(&r.pitch_deg) {
            return Err(format!("pitch_deg {} is not in 1..=89", r.pitch_deg));
        }
        check_light(r.sun_direction_pct, r.exposure_pct, &r.back_light)?;
        check_figure(r.self_shadow_pct, r.smooth_deg, r.grade.grain)?;
        if !(1..=8).contains(&r.supersample) {
            return Err(format!("supersample {} is not in 1..=8", r.supersample));
        }
        if r.sizes.is_empty() {
            return Err("sizes: at least one".into());
        }
        for &(w, h) in &r.sizes {
            if !(8..=MAX_SIDE).contains(&w) || !(8..=MAX_SIDE).contains(&h) {
                return Err(format!("size {w}x{h}: each side 8..={MAX_SIDE}"));
            }
        }
        let mut sorted = r.sizes.clone();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.len() != r.sizes.len() {
            return Err("sizes: a size is listed twice".into());
        }
        if !(50..=100).contains(&r.fill_pct) {
            return Err(format!("fill_pct {} is not in 50..=100", r.fill_pct));
        }
        if !(30..=100).contains(&r.infantry_top_pct) {
            return Err(format!(
                "infantry_top_pct {} is not in 30..=100",
                r.infantry_top_pct
            ));
        }
        if !(30..=100).contains(&r.crew_top_pct) || r.foot_pct > 95 {
            return Err("crew_top_pct 30..=100, foot_pct at most 95".into());
        }
        let mut whole = r.whole.clone();
        whole.sort_unstable();
        whole.dedup();
        if whole.len() != r.whole.len() || whole.iter().any(String::is_empty) {
            return Err("whole: role ids, each once".into());
        }
        if r.glyph_pct > 50 {
            return Err(format!("glyph_pct {} is above 50", r.glyph_pct));
        }
        if r.saturation_pct > 100 {
            return Err(format!("saturation_pct {} is above 100", r.saturation_pct));
        }
        if r.rim.alpha_pct > 100 || r.shadow.alpha_pct > 100 {
            return Err("rim.alpha_pct and shadow.alpha_pct: at most 100".into());
        }
        if !(1..=100).contains(&r.shadow.width_pct) || !(1..=50).contains(&r.shadow.height_pct) {
            return Err("shadow: width_pct 1..=100, height_pct 1..=50".into());
        }
        if u32::from(r.glyph_pct) + u32::from(r.glyph_up_pct) > 95 {
            return Err("glyph_pct and glyph_up_pct: together at most 95".into());
        }
        if r.raise_pct > 20 {
            return Err(format!("raise_pct {} is above 20", r.raise_pct));
        }
        let g = &r.scene;
        let horizons = g.horizons_pct.iter().all(|h| (10..=80).contains(h));
        if !horizons || g.mist_pct > 100 || g.vignette_pct > 100 {
            return Err(
                "scene: horizons_pct 10..=80, mist_pct and vignette_pct at most 100".into(),
            );
        }
        if g.suns_pct.iter().any(|s| s.0 > 50 || s.1 > 10) {
            return Err(
                "scene: suns_pct at most 50 from the left (the shadows lean right), 10 up".into(),
            );
        }
        let k = &g.hull;
        if k.tuft_px.0 == 0 || k.tuft_px.1 == 0 {
            return Err("scene.hull: a tuft_px of at least 1".into());
        }
        if k.foam_px == 0 || k.mirror_px == 0 || k.foam_pct > 100 || k.mirror_pct > 100 {
            return Err("scene.hull: foam_px and mirror_px above 0, shares at most 100".into());
        }
        let radii = [g.glow_radius_pct, g.pool_radius_pct];
        if radii.iter().any(|r| r.0 == 0 || r.1 == 0) {
            return Err("scene: glow_radius_pct and pool_radius_pct must be above 0".into());
        }
        if g.pool_low_pct > g.pool_high_pct {
            return Err("scene: pool_low_pct at most pool_high_pct".into());
        }
        let cells = [g.grain.0.0, g.grain.1.0, g.far.cell_px, g.near.cell_px];
        let clouds = [g.clouds.0.0, g.clouds.0.1, g.clouds.1.0, g.clouds.1.1];
        if cells.iter().chain(&clouds).any(|&c| c == 0) || g.trees_px.0 < 2 {
            return Err("scene: spots and hills of at least 1 pixel, trees of 2".into());
        }
        if !(1..=32).contains(&r.thrown.blur_px)
            || r.thrown.alpha_pct > 100
            || r.thrown.contact_pct > 100
            || r.thrown.contact_px == 0
            || !(1..=100).contains(&r.thrown.flat_pct)
        {
            return Err("thrown: blur_px 1..=32, flat_pct 1..=100, alpha_pct at most 100".into());
        }
        if r.grade.key_far_pct > r.grade.key_pct || r.grade.sharpen_pct > 200 {
            return Err("grade: key_far_pct at most key_pct, sharpen_pct at most 200".into());
        }
        r.portrait.check(&r.sizes)?;
        Ok(r)
    }

    /// The shipped recipe. Panics if it is wrong (a test reads it).
    pub fn embedded() -> Recipe {
        Recipe::parse(EMBEDDED_RECIPE).unwrap_or_else(|e| panic!("assets/{RECIPE_FILE}: {e}"))
    }

    /// The largest size the recipe writes.
    pub fn largest(&self) -> (u16, u16) {
        self.sizes
            .iter()
            .copied()
            .max_by_key(|&(w, h)| u32::from(w) * u32::from(h))
            .unwrap_or((8, 8))
    }

    /// Every size written for a picture: the cards', then the portrait's. In this order are the files of an
    /// entry and their hashes.
    pub fn all_sizes(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        self.sizes
            .iter()
            .copied()
            .chain(std::iter::once(self.portrait.size))
    }

    /// The recipe of the portraits: this one with the size, the camera, the framing and the light of
    /// [`Recipe::portrait`], and without the badge (the name stands beside a portrait).
    pub fn for_portrait(&self) -> Recipe {
        let p = &self.portrait;
        let mut r = self.clone();
        r.sizes = vec![p.size];
        (r.yaw_deg, r.pitch_deg) = (p.yaw_deg, p.pitch_deg);
        (r.fill_pct, r.raise_pct) = (p.fill_pct, 0);
        (r.infantry_top_pct, r.crew_top_pct) = (p.infantry_top_pct, p.crew_top_pct);
        r.foot_pct = p.foot_pct;
        r.sun_direction_pct = p.sun_direction_pct;
        (r.exposure_pct, r.ambient_pct) = (p.exposure_pct, p.ambient_pct);
        r.back_light = p.back_light;
        (r.self_shadow_pct, r.smooth_deg) = (p.self_shadow_pct, p.smooth_deg);
        r.grade.grain = p.grain;
        (r.glyph_pct, r.glyph_up_pct) = (0, 0);
        r.scene.horizons_pct = p.horizons_pct;
        for (_, draft) in &mut r.scene.afloat {
            let deep = u32::from(*draft) * u32::from(p.draft_pct) / 100;
            *draft = u8::try_from(deep).unwrap_or(u8::MAX);
        }
        r
    }

    /// What a portrait of `role` (of `category`) may lose at its sides: a figure its elbows, never its head;
    /// a crew of [`Recipe::whole`] nothing; a vehicle and a vessel their rear, a structure more of it.
    pub fn portrait_cut(&self, role: &str, category: Category) -> Cut {
        let (wider_pct, crown_pct) = (self.portrait.wider_pct, self.portrait.crown_pct);
        match category {
            Category::Infantry if self.whole.iter().any(|w| w == role) => Cut::Nothing,
            Category::Infantry => Cut::BesideTheCrown {
                wider_pct,
                crown_pct,
            },
            Category::Structure => Cut::Rear {
                wider_pct: self.portrait.structure_wider_pct,
            },
            _ => Cut::Rear { wider_pct },
        }
    }

    /// How much of the model's height a picture of `role` (of `category`) keeps, percent: an infantry
    /// role keeps [`Recipe::infantry_top_pct`], one listed in [`Recipe::whole`] [`Recipe::crew_top_pct`],
    /// everything else 100.
    /// Part of the input hash, so a role that changes category or joins `whole` goes stale.
    pub fn crop_pct(&self, role: &str, category: Category) -> u8 {
        match category {
            Category::Infantry if self.whole.iter().any(|w| w == role) => self.crew_top_pct,
            Category::Infantry => self.infantry_top_pct,
            _ => 100,
        }
    }

    /// The strategic icon baked into the picture of `w`, relative to `assets/`: an infantry role's
    /// own icon when [`Recipe::glyph_pct`] is above 0. Its bytes are part of the input hash.
    pub fn glyph(&self, w: &Wanted) -> Option<String> {
        if self.glyph_pct == 0 || w.category != Category::Infantry {
            return None;
        }
        w.icon.as_ref().map(|i| format!("icons/{i}.png"))
    }
}

/// One picture that was made.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The role id of `unit_defs.ron`.
    pub role: String,
    /// The faction whose model it shows.
    pub faction: Faction,
    /// The model file, relative to `assets/` (what `UnitDef::model_for` gives for the faction).
    pub model: String,
    /// The file stem under `assets/ui/pictures/`; size `w x h` is `<file>_<w>x<h>.png`, the portrait's too.
    pub file: String,
    /// [`input_hash`] of the inputs it was made from, 16 lower-case hex digits.
    pub inputs: String,
    /// [`file_hash`] of each file as the generator wrote it, in the order of [`Recipe::all_sizes`]: a file
    /// changed after it was made (an edit by hand, a copy over it) is found.
    pub pngs: Vec<String>,
    /// Where across the portrait what must be seen stands, percent from the left: the head of a figure, between
    /// the heads of a crew, the front of anything else. A narrower frame shows the portrait round it.
    pub focus_pct: u8,
}

impl Entry {
    /// The file of size `size`, relative to `assets/ui/pictures/`.
    pub fn file_of(&self, size: (u16, u16)) -> String {
        picture_file(&self.file, size)
    }
}

/// The file name of stem `stem` at `size`.
pub fn picture_file(stem: &str, size: (u16, u16)) -> String {
    format!("{stem}_{}x{}.png", size.0, size.1)
}

/// What was made (`assets/ui/pictures/pictures.ron`), written by the generator.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The pictures, sorted by role, then faction.
    pub pictures: Vec<Entry>,
}

impl Manifest {
    /// Reads and checks a manifest: plain file stems, every role and faction pair and every stem once,
    /// hashes of 16 hex digits.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let m: Manifest = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut keys = Vec::new();
        let mut stems = Vec::new();
        for e in &m.pictures {
            if e.file.is_empty()
                || e.file.len() > 64
                || !e
                    .file
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(format!("{}: file {:?} is not a plain stem", e.role, e.file));
            }
            if e.inputs.len() != 16
                || !e
                    .inputs
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err(format!(
                    "{}: inputs {:?} is not 16 hex digits",
                    e.role, e.inputs
                ));
            }
            let hex = |h: &str| {
                h.len() == 16
                    && h.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            };
            if !e.pngs.iter().all(|h| hex(h)) {
                return Err(format!("{}: a png hash is not 16 hex digits", e.role));
            }
            if e.focus_pct > 100 {
                return Err(format!("{}: focus_pct is above 100", e.role));
            }
            keys.push((e.role.clone(), e.faction));
            stems.push(e.file.clone());
        }
        keys.sort();
        stems.sort();
        if let Some(w) = keys.windows(2).find(|w| w[0] == w[1]) {
            return Err(format!("{} {:?} is listed twice", w[0].0, w[0].1));
        }
        if let Some(w) = stems.windows(2).find(|w| w[0] == w[1]) {
            return Err(format!("file {} is used twice", w[0]));
        }
        Ok(m)
    }

    /// The shipped manifest. Panics if it is wrong (a test reads it).
    pub fn embedded() -> Manifest {
        Manifest::parse(EMBEDDED_MANIFEST).unwrap_or_else(|e| panic!("assets/{MANIFEST_FILE}: {e}"))
    }

    /// The entry of `role` for `faction`.
    pub fn entry(&self, role: &str, faction: Faction) -> Option<&Entry> {
        self.pictures
            .iter()
            .find(|e| e.role == role && e.faction == faction)
    }
}

/// One picture the definitions ask for: a role with a price, a faction that has it (never
/// [`Faction::Neutral`]), and the model file that faction draws it with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub role: String,
    pub faction: Faction,
    /// Relative to `assets/`.
    pub model: String,
    /// The file stem: `<role>_<faction>`.
    pub file: String,
    /// The role's category (infantry is framed closer, [`Recipe::infantry_top_pct`]).
    pub category: Category,
    /// The role's strategic icon (`icon` in `unit_defs.ron`), if it names one.
    pub icon: Option<String>,
}

/// Every picture the definitions ask for, sorted by role and faction: each priced role, for each of
/// its factions, whose model for that faction is a glTF file. A role drawn as a placeholder shape has
/// none and keeps the coloured tile.
pub fn wanted(defs: &UnitDefs) -> Vec<Wanted> {
    let mut out = Vec::new();
    for d in defs.units() {
        if d.cost.is_none() || d.category == Category::Object {
            continue;
        }
        for &faction in &d.factions {
            if faction == Faction::Neutral {
                continue;
            }
            if let Model::Glb(rel) = d.model_for(Some(faction)) {
                out.push(Wanted {
                    role: d.id.clone(),
                    faction,
                    model: rel.clone(),
                    file: format!("{}_{}", d.id, faction_word(faction)),
                    category: d.category,
                    icon: d.icon.clone(),
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.role, a.faction).cmp(&(&b.role, b.faction)));
    out
}

/// The faction's word in a file stem and in the manifest's comments.
pub fn faction_word(f: Faction) -> &'static str {
    match f {
        Faction::Meridian => "meridian",
        Faction::Veyran => "veyran",
        Faction::Neutral => "neutral",
    }
}

/// The `uri` of every image a `.glb` names (the sibling base-colour PNGs of WP11.12l-3), in file
/// order. Read from the JSON chunk; an image embedded in the binary chunk has no `uri` and is part
/// of the `.glb` bytes already. A file that is not a `.glb` gives none.
pub fn glb_image_uris(glb: &[u8]) -> Vec<String> {
    // Header (12 bytes), then the JSON chunk: length (4), type "JSON" (4), the text.
    if glb.len() < 20 || &glb[0..4] != b"glTF" || &glb[16..20] != b"JSON" {
        return Vec::new();
    }
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    let Some(json) = glb.get(20..20 + len) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(json);
    let mut out = Vec::new();
    let mut rest = &text[..];
    while let Some(at) = rest.find("\"uri\"") {
        rest = &rest[at + 5..];
        let after = rest.trim_start();
        let Some(after) = after.strip_prefix(':') else {
            continue;
        };
        let after = after.trim_start();
        let Some(after) = after.strip_prefix('"') else {
            continue;
        };
        if let Some(end) = after.find('"') {
            out.push(after[..end].to_owned());
            rest = &after[end..];
        }
    }
    out
}

/// The hash of everything a picture is made from: the recipe text (line ends as `\n`), the light the
/// recipe names (its numbers, as text), the crop the role gets ([`Recipe::crop_pct`], which depends on
/// the role's category in the definitions), the model's path and bytes, and each image it names (name
/// and bytes, in the order the model names them). 64-bit FNV-1a; every part is preceded by its
/// length, so no two different inputs run together into the same stream.
pub fn input_hash(
    recipe: &str,
    light: &str,
    crop_pct: u8,
    model: &str,
    glb: &[u8],
    images: &[(String, Vec<u8>)],
) -> u64 {
    let mut h = Fnv1a64::new();
    let mut part = |bytes: &[u8]| {
        h.write_u64(bytes.len() as u64);
        h.write_bytes(bytes);
    };
    part(recipe.replace("\r\n", "\n").as_bytes());
    part(light.as_bytes());
    part(&[crop_pct]);
    part(model.as_bytes());
    part(glb);
    for (name, bytes) in images {
        part(name.as_bytes());
        part(bytes);
    }
    h.finish()
}

/// The light the recipe names, as the text that goes into the hash.
pub fn light_text(recipe: &Recipe, lights: &LightLook) -> Result<String, String> {
    lights
        .preset(&recipe.light)
        .map(|p| format!("{:?}", p.light))
        .ok_or_else(|| {
            format!(
                "recipe light {:?} is not a preset of light_look.ron",
                recipe.light
            )
        })
}

/// [`input_hash`] of the files on disk under `assets` for the model `model` (relative to `assets`),
/// cropped to `crop_pct`, with the glyph file `glyph` (relative to `assets`, [`Recipe::glyph`]) as
/// one more image after the model's own.
pub fn input_hash_on_disk(
    assets: &Path,
    recipe_text: &str,
    light: &str,
    crop_pct: u8,
    model: &str,
    glyph: Option<&str>,
) -> Result<u64, String> {
    let path = assets.join(model);
    let glb = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().unwrap_or(assets);
    let mut images = Vec::new();
    for uri in glb_image_uris(&glb) {
        let p = dir.join(&uri);
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        images.push((uri, bytes));
    }
    if let Some(g) = glyph {
        let p = assets.join(g);
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        images.push((format!("glyph:{g}"), bytes));
    }
    Ok(input_hash(
        recipe_text,
        light,
        crop_pct,
        model,
        &glb,
        &images,
    ))
}

/// The 64-bit FNV-1a of a file's bytes, as [`Entry::pngs`] holds it.
pub fn file_hash(bytes: &[u8]) -> u64 {
    let mut h = Fnv1a64::new();
    h.write_bytes(bytes);
    h.finish()
}

/// What lies in the pictures' folder `dir` that does not belong there: every file except the recipe,
/// the manifest and the files of the manifest's entries at the recipe's sizes, one line each, sorted.
/// A picture left behind by a removed role or a dropped size is found.
pub fn orphans(dir: &Path, manifest: &Manifest, recipe: &Recipe) -> Vec<String> {
    let mut known = vec!["recipe.ron".to_owned(), "pictures.ron".to_owned()];
    for e in &manifest.pictures {
        known.extend(recipe.all_sizes().map(|s| e.file_of(s)));
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = read
        .filter_map(Result::ok)
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|name| !known.contains(name))
        .map(|name| {
            format!(
                "{}: a file no picture of pictures.ron is",
                dir.join(name).display()
            )
        })
        .collect();
    out.sort();
    out
}

/// The hash as the manifest writes it.
pub fn hash_text(hash: u64) -> String {
    format!("{hash:016x}")
}

/// What is wrong with the committed pictures under `assets`, one line each; empty when they are all
/// there and fresh. Checked: every [`wanted`] picture has an entry with the same model and file stem;
/// no entry is for a picture that is not wanted; every entry's inputs hash is that of the files now;
/// every size of the recipe, the portrait's too, exists as a file whose bytes are those the generator wrote
/// ([`Entry::pngs`]); no other file lies in the folder ([`orphans`]). The pixels are not decoded here
/// (the asset check and the tests of `sf_icon_gen` measure them).
pub fn stale_pictures(
    assets: &Path,
    defs: &UnitDefs,
    manifest: &Manifest,
    recipe_text: &str,
    lights: &LightLook,
) -> Vec<String> {
    let mut problems = Vec::new();
    let recipe = match Recipe::parse(recipe_text) {
        Ok(r) => r,
        Err(e) => return vec![format!("{RECIPE_FILE}: {e}")],
    };
    let light = match light_text(&recipe, lights) {
        Ok(l) => l,
        Err(e) => return vec![e],
    };
    let wanted = wanted(defs);
    for w in &wanted {
        match manifest.entry(&w.role, w.faction) {
            None => problems.push(format!(
                "{} {:?}: no picture (model {})",
                w.role, w.faction, w.model
            )),
            Some(e) if e.model != w.model || e.file != w.file => problems.push(format!(
                "{} {:?}: the picture is of {} as {}, the definitions want {} as {}",
                w.role, w.faction, e.model, e.file, w.model, w.file
            )),
            Some(_) => {}
        }
    }
    for e in &manifest.pictures {
        let Some(w) = wanted
            .iter()
            .find(|w| w.role == e.role && w.faction == e.faction)
        else {
            problems.push(format!(
                "{} {:?}: a picture no priced role with a model asks for",
                e.role, e.faction
            ));
            continue;
        };
        let crop = recipe.crop_pct(&w.role, w.category);
        let glyph = recipe.glyph(w);
        match input_hash_on_disk(
            assets,
            recipe_text,
            &light,
            crop,
            &e.model,
            glyph.as_deref(),
        ) {
            Ok(h) if hash_text(h) == e.inputs => {}
            Ok(h) => problems.push(format!(
                "{} {:?}: stale (made from inputs {}, they are {} now)",
                e.role,
                e.faction,
                e.inputs,
                hash_text(h)
            )),
            Err(err) => problems.push(format!("{} {:?}: {err}", e.role, e.faction)),
        }
        let sizes = recipe.all_sizes().count();
        if e.pngs.len() != sizes {
            problems.push(format!(
                "{} {:?}: {} png hashes for {sizes} sizes",
                e.role,
                e.faction,
                e.pngs.len(),
            ));
        }
        for (i, size) in recipe.all_sizes().enumerate() {
            let p = assets.join(PICTURE_DIR).join(e.file_of(size));
            match std::fs::read(&p) {
                Err(_) => problems.push(format!("{}: missing", p.display())),
                Ok(bytes) => {
                    let h = hash_text(file_hash(&bytes));
                    if e.pngs.get(i).is_some_and(|want| *want != h) {
                        problems.push(format!(
                            "{}: changed after it was made (bytes {h}, written {})",
                            p.display(),
                            e.pngs[i]
                        ));
                    }
                }
            }
        }
    }
    problems.extend(orphans(&assets.join(PICTURE_DIR), manifest, &recipe));
    problems
}

#[cfg(test)]
mod tests;
