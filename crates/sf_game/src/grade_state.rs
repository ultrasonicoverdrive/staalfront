//! The colour grade of the game (WP11.11a): which preset of `assets/config/grade_look.ron` is in
//! force, the grain seed of the frame, the cycle control of the F1 panel and the reload of the file.
//! Presentation only: nothing here is read by the simulation, and the clock it uses is the frame
//! clock of the window, never a tick.
//!
//! The renderer does the grading ([`sf_render::Renderer::set_grade`]); this holds the choice.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use sf_data::grade_look::{GradeLook, GradeParams};

/// How often the file is looked at for a change (debug builds only), as the shader watch does.
const WATCH_INTERVAL: Duration = Duration::from_millis(250);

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
    watch: Option<Watch>,
}

/// A file looked at for a change (debug builds only), shared with the light of WP11.11b.
pub(crate) struct Watch {
    path: PathBuf,
    seen: Option<SystemTime>,
    next: Instant,
}

impl Watch {
    /// Watch `path` from now on (the state of the file now counts as seen).
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            seen: mtime(&path),
            path,
            next: Instant::now() + WATCH_INTERVAL,
        }
    }

    /// The text of the file when it changed since the last call (looked at every 250 ms at most).
    pub(crate) fn changed(&mut self, now: Instant) -> Option<String> {
        if now < self.next {
            return None;
        }
        self.next = now + WATCH_INTERVAL;
        let current = mtime(&self.path)?;
        if self.seen == Some(current) {
            return None;
        }
        let text = std::fs::read_to_string(&self.path).ok()?;
        self.seen = Some(current);
        Some(text)
    }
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
            watch: None,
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

    /// Watch `path` for changes (debug builds only: a release build embeds the file and never
    /// looks), as the scene shader is watched.
    pub fn watch(&mut self, path: PathBuf) {
        if cfg!(debug_assertions) {
            self.watch = Some(Watch::new(path));
        }
    }

    /// Reads the file again when it changed. `Some(Ok(()))` after a good reload (the preset in
    /// force stays when the new file still has it, otherwise the file's active one is used),
    /// `Some(Err(message))` when the new file is refused (the old presets stay), `None` when
    /// nothing changed or nothing is watched.
    pub fn poll_reload(&mut self, now: Instant) -> Option<Result<(), String>> {
        let text = self.watch.as_mut()?.changed(now)?;
        Some(self.reload(&text))
    }

    /// Replaces the presets by those of `text` (see [`Self::poll_reload`]).
    pub fn reload(&mut self, text: &str) -> Result<(), String> {
        let look = GradeLook::parse(text)?;
        if look.preset(&self.name).is_none() {
            self.name = look.active.clone();
        }
        self.look = look;
        Ok(())
    }
}

pub(crate) fn mtime(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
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
    fn the_shipped_game_starts_on_bleach() {
        let g = GradeState::embedded();
        assert_eq!(g.name(), "bleach");
        assert_eq!(g.params().saturation, 0.9);
    }

    #[test]
    fn the_cycle_visits_every_preset_and_comes_back() {
        let mut g = GradeState::embedded();
        let mut seen = vec![g.name().to_owned()];
        for _ in 0..4 {
            g.cycle();
            seen.push(g.name().to_owned());
        }
        assert_eq!(seen, ["bleach", "overcast", "dusk", "neutral", "bleach"]);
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
        g.cycle();
        assert_eq!(g.name(), "overcast");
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
        assert_eq!(g.name(), "bleach");
    }
}
