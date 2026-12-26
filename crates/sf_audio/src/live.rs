//! The kira-backed player. Generic over the kira backend so tests can run
//! the whole path against kira's `MockBackend` without a sound device.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use kira::backend::Backend;
use kira::sound::PlaybackState;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, Panning, Tween};

use crate::voices::{DEFAULT_MAX_TOTAL, Refused, VoiceLimiter};

/// A fully resolved play request (bank, category and spatial mix applied).
pub(crate) struct Play<'a> {
    pub name: &'a str,
    pub path: &'a Path,
    /// Final linear amplitude.
    pub gain: f32,
    pub pan: f32,
    /// Playback rate, `1.0` = original pitch.
    pub rate: f64,
    pub max_instances: u32,
    pub looped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Played,
    /// Dropped by voice limiting.
    Limited,
    /// File could not be loaded or kira refused the sound.
    Failed,
    /// Music: this track is already playing.
    AlreadyPlaying,
}

/// What [`crate::AudioSystem`] needs from an output.
pub(crate) trait Player: Send {
    fn play(&mut self, play: &Play) -> Outcome;
    fn play_music(&mut self, play: &Play, crossfade: Duration) -> Outcome;
    fn stop_music(&mut self, fade_out: Duration);
    /// New final amplitude for the running music track (category volume change).
    fn set_music_gain(&mut self, gain: f32);
    /// Name of the running music track, if any.
    fn music_name(&self) -> Option<&str>;
    /// Whether a voice of the sound `name` is still sounding (WP11.2: one unit voice at a time).
    fn playing(&self, name: &str) -> bool;
    /// Housekeeping once per frame: forget finished voices.
    fn tick(&mut self);
    /// Drop decoded files (after a bank reload) so edits are picked up.
    fn clear_cache(&mut self);
    /// Register already decoded audio under a synthetic path (original Red
    /// Alert sounds); kept across [`clear_cache`](Self::clear_cache).
    fn inject(&mut self, key: PathBuf, data: StaticSoundData);
    /// New numbers for the master limiter on the main track (WP11.3c).
    fn set_limiter(&mut self, ceiling: f32, release_ms: f32);
    /// The one spoken line of a briefing (WP12.8-7), from `offset` on; it takes the place of the one before.
    fn play_line(&mut self, path: &Path, gain: f32, offset: Duration) -> Outcome;
    fn pause_line(&mut self);
    fn resume_line(&mut self);
    fn stop_line(&mut self);
}

pub(crate) fn amplitude_to_db(a: f32) -> Decibels {
    if a.is_finite() && a > 0.001 {
        Decibels(20.0 * a.log10())
    } else {
        Decibels::SILENCE
    }
}

fn fade(d: Duration) -> Tween {
    Tween {
        duration: d,
        ..Tween::default()
    }
}

struct Music {
    name: String,
    handle: StaticSoundHandle,
}

pub(crate) struct Live<B: Backend> {
    manager: AudioManager<B>,
    /// Decoded files by path; `None` = failed once (not retried until the cache is cleared).
    cache: BTreeMap<PathBuf, Option<StaticSoundData>>,
    /// Decoded in memory, not from a file (see [`Player::inject`]).
    injected: BTreeMap<PathBuf, StaticSoundData>,
    warned: BTreeSet<PathBuf>,
    voices: VoiceLimiter<StaticSoundHandle>,
    music: Option<Music>,
    line: Option<StaticSoundHandle>,
    /// Previous tracks still fading out.
    fading: Vec<StaticSoundHandle>,
    /// The master limiter on the main track (WP11.3c).
    limiter: crate::limiter::LimiterHandle,
}

impl<B: Backend> Live<B> {
    pub fn new(mut settings: AudioManagerSettings<B>) -> Result<Self, B::Error> {
        // The master limiter first, with the shipped numbers; `AudioSystem::set_limiter` applies the file's.
        let shipped = crate::config::LimiterConfig::default();
        let handle =
            settings
                .main_track_builder
                .add_effect(crate::limiter::MasterLimiterBuilder::new(
                    shipped.ceiling,
                    shipped.release_ms,
                ));
        Ok(Self {
            limiter: handle,
            manager: AudioManager::new(settings)?,
            cache: BTreeMap::new(),
            injected: BTreeMap::new(),
            warned: BTreeSet::new(),
            voices: VoiceLimiter::new(DEFAULT_MAX_TOTAL),
            music: None,
            line: None,
            fading: Vec::new(),
        })
    }

    #[cfg(test)]
    pub fn manager_mut(&mut self) -> &mut AudioManager<B> {
        &mut self.manager
    }

    #[cfg(test)]
    pub fn fading_states(&self) -> Vec<PlaybackState> {
        self.fading.iter().map(|h| h.state()).collect()
    }

    #[cfg(test)]
    pub fn live_voices(&self, name: &str) -> usize {
        self.voices.count(name)
    }

    fn data(&mut self, path: &Path) -> Option<StaticSoundData> {
        if let Some(d) = self.injected.get(path) {
            return Some(d.clone());
        }
        if !self.cache.contains_key(path) {
            let loaded = match StaticSoundData::from_file(path) {
                Ok(d) => Some(d),
                Err(e) => {
                    if self.warned.insert(path.to_path_buf()) {
                        eprintln!("sf_audio: cannot load '{}': {e}; skipping", path.display());
                    }
                    None
                }
            };
            self.cache.insert(path.to_path_buf(), loaded);
        }
        self.cache.get(path).cloned().flatten()
    }

    fn configured(data: StaticSoundData, p: &Play, fade_in: Option<Tween>) -> StaticSoundData {
        let data = data
            .volume(amplitude_to_db(p.gain))
            .panning(Panning(p.pan.clamp(-1.0, 1.0)))
            .playback_rate(p.rate)
            .fade_in_tween(fade_in);
        if p.looped { data.loop_region(..) } else { data }
    }
}

impl<B: Backend + Send> Player for Live<B> {
    fn play(&mut self, p: &Play) -> Outcome {
        self.voices.prune(|h| h.state() != PlaybackState::Stopped);
        match self.voices.check(p.name, p.max_instances) {
            Ok(()) => {}
            Err(Refused::SoundFull | Refused::TotalFull) => return Outcome::Limited,
        }
        let Some(data) = self.data(p.path) else {
            return Outcome::Failed;
        };
        match self.manager.play(Self::configured(data, p, None)) {
            Ok(handle) => {
                self.voices.add(p.name, handle);
                Outcome::Played
            }
            Err(e) => {
                eprintln!("sf_audio: cannot play '{}': {e}", p.name);
                Outcome::Failed
            }
        }
    }

    fn play_music(&mut self, p: &Play, crossfade: Duration) -> Outcome {
        if let Some(m) = &self.music
            && m.name == p.name
            && m.handle.state() != PlaybackState::Stopped
            && m.handle.state() != PlaybackState::Stopping
        {
            return Outcome::AlreadyPlaying;
        }
        let Some(data) = self.data(p.path) else {
            return Outcome::Failed; // keep the current track running
        };
        let tween = fade(crossfade);
        let fade_in = (!crossfade.is_zero() && self.music.is_some()).then_some(tween);
        match self.manager.play(Self::configured(data, p, fade_in)) {
            Ok(handle) => {
                if let Some(mut old) = self.music.take() {
                    old.handle.stop(tween);
                    self.fading.push(old.handle);
                }
                self.music = Some(Music {
                    name: p.name.to_string(),
                    handle,
                });
                Outcome::Played
            }
            Err(e) => {
                eprintln!("sf_audio: cannot play music '{}': {e}", p.name);
                Outcome::Failed
            }
        }
    }

    fn stop_music(&mut self, fade_out: Duration) {
        if let Some(mut m) = self.music.take() {
            m.handle.stop(fade(fade_out));
            self.fading.push(m.handle);
        }
    }

    fn set_music_gain(&mut self, gain: f32) {
        if let Some(m) = &mut self.music {
            m.handle
                .set_volume(amplitude_to_db(gain), fade(Duration::from_millis(50)));
        }
    }

    fn music_name(&self) -> Option<&str> {
        self.music.as_ref().map(|m| m.name.as_str())
    }

    fn playing(&self, name: &str) -> bool {
        self.voices
            .any_alive(name, |h| h.state() != PlaybackState::Stopped)
    }

    fn tick(&mut self) {
        self.voices.prune(|h| h.state() != PlaybackState::Stopped);
        self.fading.retain(|h| h.state() != PlaybackState::Stopped);
        if self
            .music
            .as_ref()
            .is_some_and(|m| m.handle.state() == PlaybackState::Stopped)
        {
            self.music = None;
        }
    }

    fn clear_cache(&mut self) {
        self.cache.clear();
        self.warned.clear();
    }

    fn inject(&mut self, key: PathBuf, data: StaticSoundData) {
        self.injected.insert(key, data);
    }

    fn set_limiter(&mut self, ceiling: f32, release_ms: f32) {
        self.limiter.set(ceiling, release_ms);
    }

    fn play_line(&mut self, path: &Path, gain: f32, offset: Duration) -> Outcome {
        self.stop_line();
        let Some(data) = self.data(path) else {
            return Outcome::Failed;
        };
        let data = data
            .volume(amplitude_to_db(gain))
            .start_position(offset.as_secs_f64());
        match self.manager.play(data) {
            Ok(handle) => {
                self.line = Some(handle);
                Outcome::Played
            }
            Err(e) => {
                eprintln!("sf_audio: cannot play '{}': {e}", path.display());
                Outcome::Failed
            }
        }
    }

    fn pause_line(&mut self) {
        if let Some(h) = &mut self.line {
            h.pause(Tween::default());
        }
    }

    fn resume_line(&mut self) {
        if let Some(h) = &mut self.line {
            h.resume(Tween::default());
        }
    }

    fn stop_line(&mut self) {
        if let Some(mut h) = self.line.take() {
            h.stop(Tween::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kira::backend::mock::{MockBackend, MockBackendSettings};

    fn click() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio/sfx/test_click.wav")
    }

    fn live() -> Live<MockBackend> {
        let settings = AudioManagerSettings::<MockBackend> {
            backend_settings: MockBackendSettings { sample_rate: 22050 },
            ..Default::default()
        };
        Live::new(settings).unwrap()
    }

    /// WP11.3c: a `Live` output starts with the shipped limiter numbers and `Player::set_limiter` changes them
    /// on the effect that is on the main track.
    #[test]
    fn the_master_limiter_is_on_the_main_track_and_follows_set_limiter() {
        let mut l = live();
        let shipped = crate::config::LimiterConfig::default();
        assert_eq!(l.limiter.current(), (shipped.ceiling, shipped.release_ms));
        assert_eq!((shipped.ceiling, shipped.release_ms), (0.95, 150.0));
        Player::set_limiter(&mut l, 0.5, 80.0);
        assert_eq!(l.limiter.current(), (0.5, 80.0));
        // The mixer runs with the effect in place.
        run(&mut l, 2);
    }

    /// Run the mock mixer for `frames` internal buffers.
    fn run(l: &mut Live<MockBackend>, buffers: usize) {
        for _ in 0..buffers {
            l.manager_mut().backend_mut().on_start_processing();
            l.manager_mut().backend_mut().process();
        }
    }

    fn req<'a>(name: &'a str, path: &'a Path, max: u32) -> Play<'a> {
        Play {
            name,
            path,
            gain: 0.5,
            pan: 0.2,
            rate: 1.0,
            max_instances: max,
            looped: false,
        }
    }

    #[test]
    fn db_conversion() {
        assert_eq!(amplitude_to_db(1.0), Decibels::IDENTITY);
        assert!((amplitude_to_db(0.5).0 + 6.0206).abs() < 1e-3);
        assert_eq!(amplitude_to_db(0.0), Decibels::SILENCE);
        assert_eq!(amplitude_to_db(f32::NAN), Decibels::SILENCE);
    }

    #[test]
    fn plays_the_shipped_sound_and_limits_voices() {
        let path = click();
        let mut l = live();
        let outcomes: Vec<_> = (0..10).map(|_| l.play(&req("click", &path, 3))).collect();
        assert_eq!(
            outcomes.iter().filter(|o| **o == Outcome::Played).count(),
            3
        );
        assert_eq!(
            outcomes.iter().filter(|o| **o == Outcome::Limited).count(),
            7
        );
        assert_eq!(l.live_voices("click"), 3);

        // The click is 0.15 s = 3307 frames at 22.05 kHz; render it all.
        run(&mut l, 40);
        l.tick();
        assert_eq!(l.live_voices("click"), 0, "finished voices are released");
        assert_eq!(l.play(&req("click", &path, 3)), Outcome::Played);
    }

    #[test]
    fn playing_follows_a_voice_from_start_to_end() {
        let path = click();
        let mut l = live();
        assert!(!l.playing("click"), "nothing started yet");
        assert_eq!(l.play(&req("click", &path, 3)), Outcome::Played);
        assert!(l.playing("click"));
        assert!(!l.playing("other"), "only the named sound counts");
        // No `tick` in between: a finished voice does not count even before it is pruned.
        run(&mut l, 40);
        assert!(!l.playing("click"));
    }

    #[test]
    fn missing_file_fails_softly_and_only_warns_once() {
        let mut l = live();
        let bad = Path::new("/no/such/file.wav");
        assert_eq!(l.play(&req("x", bad, 1)), Outcome::Failed);
        assert_eq!(l.play(&req("x", bad, 1)), Outcome::Failed);
        assert_eq!(l.warned.len(), 1);
        assert_eq!(
            l.play_music(&req("m", bad, 1), Duration::from_secs(1)),
            Outcome::Failed
        );
    }

    #[test]
    fn music_crossfades_and_stops() {
        let path = click();
        let mut l = live();
        // 0.5 s = 11025 frames at 22.05 kHz = ~87 mixer buffers of 128 frames.
        let fade = Duration::from_millis(500);
        let looped = |name| {
            let mut p = req(name, &path, 1);
            p.looped = true;
            p
        };
        assert_eq!(l.play_music(&looped("a"), fade), Outcome::Played);
        assert_eq!(l.music_name(), Some("a"));
        assert_eq!(l.play_music(&looped("a"), fade), Outcome::AlreadyPlaying);
        assert!(l.fading_states().is_empty());

        assert_eq!(l.play_music(&looped("b"), fade), Outcome::Played);
        assert_eq!(l.music_name(), Some("b"));
        // The old track is fading out, not cut: still sounding well into the fade ...
        run(&mut l, 30);
        l.tick();
        assert_eq!(l.fading_states(), vec![PlaybackState::Stopping]);
        // ... and gone once the fade time has passed. The new track plays on.
        run(&mut l, 80);
        l.tick();
        assert!(l.fading_states().is_empty(), "old track must be stopped");
        assert_eq!(l.music_name(), Some("b"));

        l.set_music_gain(0.3);
        run(&mut l, 5);
        // Stopping fades out too, then the track is gone.
        l.stop_music(fade);
        assert_eq!(l.music_name(), None);
        run(&mut l, 30);
        l.tick();
        assert_eq!(l.fading_states(), vec![PlaybackState::Stopping]);
        run(&mut l, 80);
        l.tick();
        assert!(l.fading_states().is_empty());
        l.stop_music(fade); // stopping nothing is fine
    }

    #[test]
    fn looped_music_keeps_playing_past_the_file_end() {
        let path = click();
        let mut l = live();
        let mut p = req("loop", &path, 1);
        p.looped = true;
        l.play_music(&p, Duration::ZERO);
        run(&mut l, 60); // far longer than the 0.15 s file
        l.tick();
        assert_eq!(l.music_name(), Some("loop"));
    }

    #[test]
    fn finished_music_is_forgotten() {
        let path = click();
        let mut l = live();
        l.play_music(&req("once", &path, 1), Duration::ZERO);
        run(&mut l, 60);
        l.tick();
        assert_eq!(l.music_name(), None);
    }
}
