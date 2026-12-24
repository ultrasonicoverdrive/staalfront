//! The colour grade of the game (WP11.11a): which preset of `assets/config/grade_look.ron` is in
//! force, the grain seed of the frame, the cycle control of the F1 panel and the reload of the file.
//! Presentation only: nothing here is read by the simulation, and the clock it uses is the frame
//! clock of the window, never a tick.
//!
//! The renderer does the grading ([`sf_render::Renderer::set_grade`]); this holds the choice.

use std::time::{Duration, Instant};

use sf_data::grade_look::{GradeLook, GradeParams};

/// The grain seed of a moment: the number of whole film frames since the game began, at `hz`
/// frames a second. The same seed is held for a film frame, so the grain moves at that rate
/// whatever the frame rate of the game is.
pub fn grain_seed(since_start: Duration, hz: u32) -> u32 {
    (since_start.as_secs_f64() * f64::from(hz)) as u32
}

/// The presets, the one in force and the file they came from.
pub struct GradeState {
    look: GradeLook,
    name: String,
    born: Instant,
}

impl GradeState {
    /// The shipped presets with the shipped active one.
    pub fn embedded() -> Self {
        Self::new(GradeLook::embedded())
    }

    /// `look` with its own active preset.
    pub fn new(look: GradeLook) -> Self {
        let name = look.active.clone();
        Self {
            look,
            name,
            born: Instant::now(),
        }
    }

    /// The numbers in force.
    pub fn params(&self) -> &GradeParams {
        self.look
            .preset(&self.name)
            .expect("the name is always one of the presets")
    }

    /// The name of the preset in force.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// All the presets (the light file's grade names are checked against them).
    pub fn look(&self) -> &GradeLook {
        &self.look
    }

    /// Use the preset `name` (the `--grade` option). `false` for a name that is not there.
    pub fn choose(&mut self, name: &str) -> bool {
        if self.look.preset(name).is_none() {
            return false;
        }
        self.name = name.to_owned();
        true
    }

    /// The next preset in file order, wrapping round (the F1 panel's control).
    pub fn cycle(&mut self) {
        self.name = self.look.next_name(&self.name).to_owned();
    }

    /// The seed of the grain at `now`.
    pub fn seed(&self, now: Instant) -> u32 {
        grain_seed(now.saturating_duration_since(self.born), self.look.grain_hz)
    }

    /// The seed of the grain of a frame: from the drawn sim `tick` when one is given (`--shots` and
    /// `--bench`, so their pictures do not depend on the wall clock), else from `now` ([`Self::seed`]).
    pub fn frame_seed(&self, now: Instant, tick: Option<u64>) -> u32 {
        match tick {
            Some(t) => grain_seed(
                Duration::from_secs_f64(t as f64 / f64::from(sf_math::TICKS_PER_SECOND)),
                self.look.grain_hz,
            ),
            None => self.seed(now),
        }
    }

    /// Replaces the presets by those of `text`. The preset in force stays when the new file still
    /// has it, otherwise the file's active one is used.
    pub fn reload(&mut self, text: &str) -> Result<(), String> {
        let look = GradeLook::parse(text)?;
        if look.preset(&self.name).is_none() {
            self.name = look.active.clone();
        }
        self.look = look;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::grade_look::EMBEDDED_GRADE_LOOK;

    /// Under `--shots` and `--bench` the grain follows the drawn tick, not the wall clock (sweep fix
    /// of WP11.11a): the same tick gives the same seed at any time, and a later tick a later one.
    #[test]
    fn the_grain_of_shots_and_bench_follows_the_tick() {
        let g = GradeState::embedded();
        let now = Instant::now();
        let later = now + Duration::from_secs(7);
        assert_eq!(g.frame_seed(now, Some(200)), g.frame_seed(later, Some(200)));
        let hz = g.look.grain_hz;
        assert_eq!(
            g.frame_seed(later, Some(200)),
            10 * hz,
            "200 ticks of 20 Hz = 10 s"
        );
        assert_ne!(g.frame_seed(now, Some(200)), g.frame_seed(now, Some(400)));
        // Without a tick: the wall clock, as before.
        assert_eq!(g.frame_seed(later, None), g.seed(later));
    }

    #[test]
    fn the_shipped_game_starts_on_the_clear_day() {
        let g = GradeState::embedded();
        assert_eq!(g.name(), "clear_day");
        assert_eq!(g.params().saturation, 1.0);
        assert!(g.params().tone.is_some());
    }

    #[test]
    fn the_cycle_visits_every_preset_and_comes_back() {
        let mut g = GradeState::embedded();
        let mut seen = vec![g.name().to_owned()];
        for _ in 0..7 {
            g.cycle();
            seen.push(g.name().to_owned());
        }
        assert_eq!(
            seen,
            [
                "clear_day",
                "low_dusk",
                "grey_day",
                "neutral",
                "bleach",
                "overcast",
                "dusk",
                "clear_day"
            ]
        );
        assert!(g.choose("dusk"));
        assert_eq!(g.name(), "dusk");
        assert!(!g.choose("dawn"));
        assert_eq!(g.name(), "dusk", "a name that is not there changes nothing");
    }

    #[test]
    fn the_grain_is_held_for_a_film_frame_and_moves_at_the_rate_of_the_file() {
        let at = |ms: u64| grain_seed(Duration::from_millis(ms), 24);
        assert_eq!(at(0), 0);
        // 24 Hz: a frame lasts 41.67 ms.
        assert_eq!(at(41), 0);
        assert_eq!(at(42), 1);
        assert_eq!(at(1000), 24);
        assert_eq!(grain_seed(Duration::from_millis(1000), 12), 12);
        // At 144 Hz of display the seed still changes 24 times a second, not 144.
        let seeds: std::collections::BTreeSet<u32> = (0..144).map(|i| at(i * 1000 / 144)).collect();
        assert_eq!(seeds.len(), 24);
    }

    #[test]
    fn a_reloaded_file_keeps_the_chosen_preset_and_a_bad_one_keeps_the_old_presets() {
        let mut g = GradeState::embedded();
        assert!(g.choose("overcast"));
        // The saturation of the overcast preset (the second "saturation: 0.9," of the file is not the
        // bleach one: cut the text at the overcast preset).
        let at = EMBEDDED_GRADE_LOOK.find("name: \"overcast\"").unwrap();
        let with = |to: &str| {
            let (head, tail) = EMBEDDED_GRADE_LOOK.split_at(at);
            format!("{head}{}", tail.replacen("saturation: 0.9,", to, 1))
        };
        let edited = with("saturation: 0.5,");
        g.reload(&edited).unwrap();
        assert_eq!((g.name(), g.params().saturation), ("overcast", 0.5));
        let broken = with("saturation: 9.0,");
        assert!(g.reload(&broken).is_err());
        assert_eq!(g.params().saturation, 0.5);
        // The chosen preset is gone from the new file: the file's own choice is used.
        let renamed = EMBEDDED_GRADE_LOOK.replacen("name: \"overcast\"", "name: \"grey\"", 1);
        g.reload(&renamed).unwrap();
        assert_eq!(g.name(), "clear_day");
    }
}
