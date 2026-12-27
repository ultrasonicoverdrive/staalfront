//! The light of the game (WP11.11b): which preset of `assets/config/light_look.ron` is in force, the
//! cycle control of the F1 panel and the reload of the file (debug builds). Presentation only: nothing
//! here is read by the simulation.
//!
//! The renderer applies the light ([`sf_render::Renderer::set_lighting`]); this holds the choice. A
//! preset also names the colour grade that goes with it ([`LightState::grade_name`]); the runner
//! puts that grade in force when the light changes, unless `--grade` named one.

use sf_data::grade_look::GradeLook;
use sf_data::light_look::{LightLook, LightParams};
use sf_render::scene::Lighting;

/// The presets, the one in force and the file they came from.
pub struct LightState {
    look: LightLook,
    name: String,
}

impl LightState {
    /// The shipped presets with the light of a mission: the preset it names, or the file's `active`
    /// one. A name that is not there is an error (the caller decides what to do about it).
    pub fn embedded(mission_light: Option<&str>) -> Result<Self, String> {
        Self::new(LightLook::embedded(), mission_light)
    }

    /// `look` with the light of a mission (see [`Self::embedded`]).
    pub fn new(look: LightLook, mission_light: Option<&str>) -> Result<Self, String> {
        let name = look.for_mission(mission_light)?.name.clone();
        Ok(Self { look, name })
    }

    /// The shipped presets with a staged light in force (the start menu's backdrop, WP11.17d).
    pub fn staged(name: &str) -> Result<Self, String> {
        let look = LightLook::embedded();
        if look.staged_preset(name).is_none() {
            return Err(format!("no staged light \"{name}\" in light_look.ron"));
        }
        Ok(Self {
            look,
            name: name.to_owned(),
        })
    }

    fn find<'a>(look: &'a LightLook, name: &str) -> Option<&'a sf_data::light_look::LightPreset> {
        look.preset(name).or_else(|| look.staged_preset(name))
    }

    fn preset(&self) -> &sf_data::light_look::LightPreset {
        Self::find(&self.look, &self.name).expect("the name is always in the file")
    }

    /// The numbers in force.
    pub fn params(&self) -> &LightParams {
        &self.preset().light
    }

    /// The light in force, as the renderer takes it.
    pub fn lighting(&self) -> Lighting {
        Lighting::from_params(self.params())
    }

    /// The colours of the distance haze in the light in force (WP11.11k).
    pub fn haze_colours(&self) -> sf_data::light_look::HazeColours {
        self.preset().haze
    }

    /// The strength and gain of the bloom in the light in force (WP11.11l).
    pub fn bloom_light(&self) -> sf_data::light_look::BloomLight {
        self.preset().bloom
    }

    /// How strong the light of flashes and fires is in the light in force (WP11.11q1b).
    pub fn flash(&self) -> f32 {
        self.preset().flash
    }

    /// The sun shadow of the light in force with the file's map settings (WP11.11c).
    pub fn sun_shadow(&self) -> sf_render::sun_shadow::SunShadow {
        sf_render::sun_shadow::SunShadow::from_params(&self.preset().shadow, &self.look.shadow_map)
    }

    /// The name of the preset in force.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The name of the colour grade that goes with the light in force.
    pub fn grade_name(&self) -> &str {
        &self.preset().grade
    }

    /// Joins the two files: every preset's grade must be one of `grades`.
    pub fn check_grades(&self, grades: &GradeLook) -> Result<(), String> {
        self.look.check_grades(grades)
    }

    /// Use the preset `name` if the file has it (a new match's light); `true` when the light changed.
    pub fn follow(&mut self, name: &str) -> bool {
        if self.name == name || Self::find(&self.look, name).is_none() {
            return false;
        }
        self.name = name.to_owned();
        true
    }

    /// The next preset in file order, wrapping round (the F1 panel's control).
    pub fn cycle(&mut self) {
        self.name = self.look.next_name(&self.name).to_owned();
    }

    /// Replaces the presets by those of `text`; the preset in force stays when the new file still has
    /// it, otherwise the file's active one is used.
    pub fn reload(&mut self, text: &str, grades: &GradeLook) -> Result<(), String> {
        let look = LightLook::parse(text)?;
        look.check_grades(grades)?;
        if Self::find(&look, &self.name).is_none() {
            self.name = look.active.clone();
        }
        self.look = look;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
