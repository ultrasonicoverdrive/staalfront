//! The light of the world (WP11.11b), in `assets/config/light_look.ron`: named presets with the sun
//! (direction, colour), the hemisphere ambient (sky colour from above, ground colour from below), how
//! strongly the team colour of the world is muted, and the name of the colour grade that goes with the
//! light. Presentation only; no checksum depends on it. How each number acts is in
//! `docs/rules/light_look.md`.
//!
//! A mission can name its light with the optional `light` field of `MissionDef`; [`LightLook::for_mission`]
//! finds the preset (the file's `active` one when the mission names none).
//!
//! ```
//! use sf_data::light_look::LightLook;
//!
//! let look = LightLook::embedded();
//! assert!(look.preset("neutral").is_some());
//! ```

use serde::Deserialize;

use crate::grade_look::GradeLook;

/// The shipped file, compiled in like the other tables.
pub const EMBEDDED_LIGHT_LOOK: &str = include_str!("../../../assets/config/light_look.ron");

/// One light. Linear RGB colours; the numbers of the `neutral` preset are the engine's own default.
#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightParams {
    /// The direction the sun's light travels in (from the sun into the scene), not normalised; each
    /// component `-1.0..=1.0`, the vertical one below `-0.1` (the sun stands above the horizon).
    pub sun_direction: [f32; 3],
    /// Colour and strength of the sun, each channel `0.0..=4.0`.
    pub sun_color: [f32; 3],
    /// Ambient light a surface facing straight up receives, each channel `0.0..=1.0`.
    pub sky: [f32; 3],
    /// Ambient light a surface facing straight down receives, each channel `0.0..=1.0`. A surface
    /// in between gets the blend by the up-component of its normal.
    pub ground: [f32; 3],
    /// Saturation of the team colour in the world (units and buildings), `0.0..=1.0`: 1 is the
    /// colour of the player, 0 its grey. Icons, the HUD and the minimap are not touched by it.
    pub team_saturation: f32,
    /// Brightness factor of the team colour in the world, `0.3..=1.0`.
    pub team_value: f32,
    /// The glow of lit window panes in this light (WP11.11r); absent = the panes stay dark glass.
    #[serde(default)]
    pub windows: Option<WindowGlow>,
}

/// Written like the derived one, but without `windows` when there are none: the icon pictures hash this text
/// of their light (`sf_data::pictures::light_text`), and a light without lit windows is the same light as before.
impl std::fmt::Debug for LightParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // No `..`: a new field must be placed here, or it would not reach the hash.
        let Self {
            sun_direction,
            sun_color,
            sky,
            ground,
            team_saturation,
            team_value,
            windows,
        } = self;
        let mut s = f.debug_struct("LightParams");
        s.field("sun_direction", sun_direction)
            .field("sun_color", sun_color)
            .field("sky", sky)
            .field("ground", ground)
            .field("team_saturation", team_saturation)
            .field("team_value", team_value);
        if let Some(windows) = windows {
            s.field("windows", windows);
        }
        s.finish()
    }
}

/// Lit window panes (`docs/rules/light_look.md`, "Windows").
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowGlow {
    /// The light a lit pane adds, linear RGB, each channel `0.0..=4.0`.
    pub glow: [f32; 3],
    /// The share of panes that are lit, `0.0..=1.0`.
    pub share: f32,
    /// Half width of the dark mullions in an opening without a painted frame, share of the pane, `0.0..=0.25`.
    pub bar: f32,
    /// The share of such an opening's light gone at its foot, `0.0..=1.0`.
    pub falloff: f32,
    /// The factor on the glow in such an opening, `0.0..=1.0`.
    pub opening: f32,
    /// The distance of its two uprights from the sides, share of the pane, `0.0..=0.5`.
    pub upright: f32,
    /// The height of its crossbar above the foot, share of the pane, `0.0..=1.0`.
    pub transom: f32,
}

/// A named light and the grade it goes with.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightPreset {
    pub name: String,
    /// The name of the preset of `grade_look.ron` the game uses with this light.
    pub grade: String,
    pub light: LightParams,
    /// The sun shadow of this light (WP11.11c): how dark and how soft.
    pub shadow: ShadowParams,
    /// The colours of the distance haze in this light (WP11.11k).
    pub haze: HazeColours,
    /// How strong the bloom is in this light (WP11.11l).
    pub bloom: BloomLight,
    /// The short lights of flashes and fires times this, `0.0..=4.0` (WP11.11q1b): little by day, more at dusk.
    pub flash: f32,
}

/// The bloom of one light preset (WP11.11l, `docs/rules/bloom_look.md`): `gain` times the glow written into the
/// emissive target, `strength` times the blurred result added to the picture. The shape of the bloom (levels,
/// scatter, shares) is `bloom_look.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BloomLight {
    /// `0.0..=2.0`.
    pub strength: f32,
    /// `0.0..=8.0`.
    pub gain: f32,
    /// The light of the scene itself that blooms (WP11.18a); left out it is off.
    #[serde(default)]
    pub scene: SceneBloom,
}

/// The share of the scene's own light that enters the bloom (WP11.18a): `share` of what lies over
/// `threshold`, with a soft knee. Share 0 is off: no pass, the picture of before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneBloom {
    /// Linear light of the brightest channel, `0.5..=8.0` while the share is above 0.
    pub threshold: f32,
    /// Half the width of the soft start round the threshold, `0.0..=2.0` and at most the threshold.
    pub knee: f32,
    /// `0.0..=1.0`.
    pub share: f32,
}

impl SceneBloom {
    /// No light of the scene blooms.
    pub const OFF: SceneBloom = SceneBloom {
        threshold: 0.0,
        knee: 0.0,
        share: 0.0,
    };

    fn check(&self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.share) {
            return Err(format!(
                "bloom.scene.share must be 0 to 1, not {}",
                self.share
            ));
        }
        if self.share == 0.0 {
            return Ok(());
        }
        if !(0.5..=8.0).contains(&self.threshold) {
            return Err(format!(
                "bloom.scene.threshold must be 0.5 to 8, not {}",
                self.threshold
            ));
        }
        if !(0.0..=self.threshold.min(2.0)).contains(&self.knee) {
            return Err(format!(
                "bloom.scene.knee must be 0 to 2 and at most the threshold, not {}",
                self.knee
            ));
        }
        Ok(())
    }
}

impl BloomLight {
    /// Checks both numbers against their ranges. The error names the field.
    pub fn check(&self) -> Result<(), String> {
        if !self.strength.is_finite() || !(0.0..=2.0).contains(&self.strength) {
            return Err(format!(
                "bloom.strength must be 0 to 2, not {}",
                self.strength
            ));
        }
        if !self.gain.is_finite() || !(0.0..=8.0).contains(&self.gain) {
            return Err(format!("bloom.gain must be 0 to 8, not {}", self.gain));
        }
        self.scene.check()
    }
}

/// The colours of the distance haze of one light preset (WP11.11k, `docs/rules/haze_look.md`). Linear RGB,
/// each channel `0.0..=2.0`, in the light of the scene before the grade: the haze takes `colour` where the
/// camera looks away from the sun and `sun_tint` where it looks towards it (`haze_look.ron`'s `sun_glow`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HazeColours {
    pub colour: [f32; 3],
    pub sun_tint: [f32; 3],
}

impl HazeColours {
    /// Checks every channel against its range. The error names the field.
    pub fn check(&self) -> Result<(), String> {
        for (name, c) in [("colour", &self.colour), ("sun_tint", &self.sun_tint)] {
            for (i, v) in c.iter().enumerate() {
                if !(0.0..=2.0).contains(v) {
                    return Err(format!("haze.{name}[{i}] must be 0 to 2, not {v}"));
                }
            }
        }
        Ok(())
    }
}

/// The sun shadow of one light preset (WP11.11c, `docs/rules/shadow_look.md`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowParams {
    /// The share of the sun's light a fully shadowed surface loses, `0.0..=1.0` (the hemisphere
    /// ambient is never shadowed). 0 is no shadow at all.
    pub strength: f32,
    /// The spacing of the 3 x 3 filter taps in shadow-map texels, `0.5..=4.0`: larger is a softer edge.
    pub softness: f32,
    /// The shadow on the ground (terrain, tufts, decals) when it has numbers of its own (WP11.18a);
    /// `None` = the ground takes the two above with the same 3 x 3 filter.
    #[serde(default)]
    pub ground: Option<GroundShadow>,
}

/// The sun shadow as the ground receives it (WP11.18a): darker and softer than on what stands on it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundShadow {
    /// The share of the sun's light fully shadowed ground loses, `0.0..=1.0`.
    pub strength: f32,
    /// The radius of the 12-tap disc filter in shadow-map texels, `0.5..=16.0`.
    pub softness: f32,
}

impl ShadowParams {
    /// Checks both numbers against their ranges. The error names the field.
    pub fn check(&self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.strength) {
            return Err(format!(
                "shadow.strength must be 0 to 1, not {}",
                self.strength
            ));
        }
        if !(0.5..=4.0).contains(&self.softness) {
            return Err(format!(
                "shadow.softness must be 0.5 to 4, not {}",
                self.softness
            ));
        }
        if let Some(g) = &self.ground {
            for (name, v, lo, hi) in [
                ("strength", g.strength, 0.0, 1.0),
                ("softness", g.softness, 0.5, 16.0),
            ] {
                if !(lo..=hi).contains(&v) {
                    return Err(format!(
                        "shadow.ground.{name} must be {lo} to {hi}, not {v}"
                    ));
                }
            }
            if self.strength == 0.0 {
                return Err("shadow.ground needs a shadow.strength above 0".to_string());
            }
        }
        Ok(())
    }
}

/// The one shadow map of the sun (WP11.11c), the same for every preset.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowMapParams {
    /// Side of the square depth map in texels: 512, 1024, 2048 or 4096.
    pub size: u32,
    /// Constant depth bias of the casters, in the depth format's smallest steps, `0..=10000`.
    pub depth_bias: i32,
    /// Depth bias per unit of depth slope of the casters, `0.0..=8.0`.
    pub slope_bias: f32,
    /// How far a receiver is moved along its normal before the map is read, in shadow-map texels,
    /// `0.0..=4.0` (against acne on surfaces turned away from the sun).
    pub normal_offset: f32,
    /// How far above the highest receiver a caster may stand, in metres, `1.0..=200.0`: the light's
    /// box reaches this far towards the sun.
    pub caster_height: f32,
    /// The map's side in metres is rounded up to a multiple of this, `1.0..=64.0`, so that it does
    /// not change (and the shadow does not swim) for every small change of the view.
    pub extent_step: f32,
    /// The opacity of the contact blobs under units while the sun shadow is on, as a factor of
    /// their own (`shadow_look.ron`), `0.0..=1.0`: they stay as a weaker ground darkening.
    pub blob_factor: f32,
}

impl ShadowMapParams {
    /// Checks every number against its range. The error names the field.
    pub fn check(&self) -> Result<(), String> {
        if ![512, 1024, 2048, 4096].contains(&self.size) {
            return Err(format!(
                "shadow_map.size must be 512, 1024, 2048 or 4096, not {}",
                self.size
            ));
        }
        if !(0..=10000).contains(&self.depth_bias) {
            return Err(format!(
                "shadow_map.depth_bias must be 0 to 10000, not {}",
                self.depth_bias
            ));
        }
        for (name, v, lo, hi) in [
            ("slope_bias", self.slope_bias, 0.0, 8.0),
            ("normal_offset", self.normal_offset, 0.0, 4.0),
            ("caster_height", self.caster_height, 1.0, 200.0),
            ("extent_step", self.extent_step, 1.0, 64.0),
            ("blob_factor", self.blob_factor, 0.0, 1.0),
        ] {
            if !(lo..=hi).contains(&v) {
                return Err(format!("shadow_map.{name} must be {lo} to {hi}, not {v}"));
            }
        }
        Ok(())
    }
}

/// The shipped presets, in file order.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightLook {
    /// The preset a mission without a `light` of its own starts with.
    pub active: String,
    /// The sun's shadow map (WP11.11c).
    pub shadow_map: ShadowMapParams,
    pub presets: Vec<LightPreset>,
    /// Lights of staged pictures (the start menu's backdrop, WP11.17d). No game resolves them: [`LightLook::preset`],
    /// a mission and the cycle see `presets` only.
    #[serde(default)]
    pub staged: Vec<LightPreset>,
}

impl LightParams {
    /// The light the renderer starts with (the numbers of `sf_render::scene::Lighting::default`,
    /// before the hemisphere: the sky and the ground are the same colour) and of the `neutral`
    /// preset; tests compare the three.
    pub const DEFAULT: LightParams = LightParams {
        sun_direction: [0.5, -0.8, 0.4],
        sun_color: [0.85, 0.82, 0.75],
        sky: [0.22, 0.25, 0.30],
        ground: [0.22, 0.25, 0.30],
        team_saturation: 1.0,
        team_value: 1.0,
        windows: None,
    };

    /// Checks every number against its range. The error names the field.
    pub fn check(&self) -> Result<(), String> {
        let mut checks: Vec<(String, f32, f32, f32)> = vec![
            ("team_saturation".into(), self.team_saturation, 0.0, 1.0),
            ("team_value".into(), self.team_value, 0.3, 1.0),
        ];
        for (i, v) in self.sun_direction.iter().enumerate() {
            checks.push((format!("sun_direction[{i}]"), *v, -1.0, 1.0));
        }
        for (i, v) in self.sun_color.iter().enumerate() {
            checks.push((format!("sun_color[{i}]"), *v, 0.0, 4.0));
        }
        for (i, v) in self.sky.iter().enumerate() {
            checks.push((format!("sky[{i}]"), *v, 0.0, 1.0));
        }
        for (i, v) in self.ground.iter().enumerate() {
            checks.push((format!("ground[{i}]"), *v, 0.0, 1.0));
        }
        if let Some(w) = &self.windows {
            for (i, v) in w.glow.iter().enumerate() {
                checks.push((format!("windows.glow[{i}]"), *v, 0.0, 4.0));
            }
            checks.push(("windows.share".into(), w.share, 0.0, 1.0));
            checks.push(("windows.bar".into(), w.bar, 0.0, 0.25));
            checks.push(("windows.falloff".into(), w.falloff, 0.0, 1.0));
            checks.push(("windows.opening".into(), w.opening, 0.0, 1.0));
            checks.push(("windows.upright".into(), w.upright, 0.0, 0.5));
            checks.push(("windows.transom".into(), w.transom, 0.0, 1.0));
        }
        for (name, v, lo, hi) in checks {
            if !(lo..=hi).contains(&v) {
                return Err(format!("{name} must be {lo} to {hi}, not {v}"));
            }
        }
        if self.sun_direction[1] > -0.1 {
            return Err(format!(
                "sun_direction[1] must be below -0.1 (the sun is above the horizon), not {}",
                self.sun_direction[1]
            ));
        }
        Ok(())
    }
}

impl LightLook {
    /// Reads and checks the presets. The error says which preset and which number is wrong.
    pub fn parse(text: &str) -> Result<LightLook, String> {
        let look: LightLook = ron::from_str(text).map_err(|e| e.to_string())?;
        look.shadow_map.check()?;
        let all: Vec<&LightPreset> = look.presets.iter().chain(&look.staged).collect();
        for (i, p) in all.iter().enumerate() {
            if p.name.is_empty() {
                return Err(format!("preset {i} has an empty name"));
            }
            if all[..i].iter().any(|q| q.name == p.name) {
                return Err(format!("preset name \"{}\" is used twice", p.name));
            }
            p.light
                .check()
                .and_then(|()| p.shadow.check())
                .and_then(|()| p.haze.check())
                .and_then(|()| p.bloom.check())
                .and_then(|()| {
                    if (0.0..=4.0).contains(&p.flash) {
                        Ok(())
                    } else {
                        Err(format!("flash must be 0 to 4, not {}", p.flash))
                    }
                })
                .map_err(|e| format!("preset \"{}\": {e}", p.name))?;
        }
        if look.preset("neutral").is_none() {
            return Err("there must be a preset named \"neutral\"".to_string());
        }
        if look.preset(&look.active).is_none() {
            return Err(format!(
                "active preset \"{}\" is not one of the presets",
                look.active
            ));
        }
        Ok(look)
    }

    /// The shipped presets. Panics if the shipped file is wrong (a test reads it).
    pub fn embedded() -> LightLook {
        LightLook::parse(EMBEDDED_LIGHT_LOOK)
            .unwrap_or_else(|e| panic!("assets/config/light_look.ron: {e}"))
    }

    /// Every preset names a grade that is in `grades`. The two files are read apart, so this is the
    /// check that joins them (the game runs it when it starts and on a reload of either file).
    pub fn check_grades(&self, grades: &GradeLook) -> Result<(), String> {
        for p in self.presets.iter().chain(&self.staged) {
            if grades.preset(&p.grade).is_none() {
                return Err(format!(
                    "light preset \"{}\" names the grade \"{}\", which is not in grade_look.ron",
                    p.name, p.grade
                ));
            }
        }
        Ok(())
    }

    /// The preset of that name.
    pub fn preset(&self, name: &str) -> Option<&LightPreset> {
        self.presets.iter().find(|p| p.name == name)
    }

    /// The staged light of that name (not one of a game's presets).
    pub fn staged_preset(&self, name: &str) -> Option<&LightPreset> {
        self.staged.iter().find(|p| p.name == name)
    }

    /// The preset the game starts with ([`LightLook::active`]).
    pub fn active_preset(&self) -> &LightPreset {
        self.preset(&self.active)
            .expect("checked when the file was parsed")
    }

    /// The light of a mission: the preset it names, or the active one when it names none. An
    /// error for a name that is not there.
    pub fn for_mission(&self, named: Option<&str>) -> Result<&LightPreset, String> {
        match named {
            None => Ok(self.active_preset()),
            Some(n) => self.preset(n).ok_or_else(|| {
                format!("the mission names the light \"{n}\", which is not in light_look.ron")
            }),
        }
    }

    /// The name of the preset after `name` in file order, wrapping round; the first one for a
    /// name that is not there (the F1 panel's cycle control).
    pub fn next_name(&self, name: &str) -> &str {
        let at = self.presets.iter().position(|p| p.name == name);
        let next = at.map_or(0, |i| (i + 1) % self.presets.len());
        &self.presets[next].name
    }
}

#[cfg(test)]
mod tests;
