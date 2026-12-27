//! The sound of the fight (WP11.3): the events the picture shows ([`FxPlayer::shown`]) become positional
//! sounds.
//!
//! Each frame the runner calls [`FxSound::play_frame`] after it has set the listener from the camera. Per shown
//! event [`FxPlayer::sound_name`] gives the sound event name (`weapon.fire.cannon`, `explosion.large`, ...; an
//! event with no name is silent), the event's ground position and tick make a [`Request`], and the
//! [`Planner`] of `sf_audio` picks what plays: which sounds exist (a name with nothing in the bank and no Red
//! Alert mapping is skipped without a message), what is too quiet for the camera's zoom and distance
//! (`spatial::mix`, the one model), what merges into one playback, and what is held back by the voice limit,
//! the spacing and the priority. The numbers are in `assets/config/audio.ron`; `docs/rules/audio.md` has the
//! rules. [`FxSound::plan_events`] is the device-free half; the tests call it and `play_frame` themselves.
//!
//! Nothing here reaches the simulation: it only reads the events the sim thread queued for the picture.

use std::path::Path;

use sf_audio::music::EventWeights;
use sf_audio::{
    AudioConfig, AudioSystem, Category, Cue, Listener, Mood, MoodTracker, PlanStats, Planner,
    Request, SpatialParams,
};

use crate::fx::FxPlayer;
use crate::fx_events::{FxEvent, FxKind};
use crate::settings::{Mix, SoundBase, SoundSettings, Volume};

/// What the sound of the fight did, summed over the run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoundTotals {
    pub requested: u64,
    pub silent: u64,
    pub inaudible: u64,
    pub merged: u64,
    pub limited: u64,
    pub spaced: u64,
    pub played: u64,
}

impl SoundTotals {
    fn add(&mut self, s: &PlanStats) {
        self.requested += u64::from(s.requested);
        self.silent += u64::from(s.silent);
        self.inaudible += u64::from(s.inaudible);
        self.merged += u64::from(s.merged);
        self.limited += u64::from(s.limited);
        self.spaced += u64::from(s.spaced);
        self.played += u64::from(s.planned);
    }
}

/// The audio start-up the runner does once: read `<asset_root>/config/audio.ron`, let `ra_override`
/// (`--ra-audio`) win over its `ra_audio`, switch the original audio on or off, give `audio` the file's
/// spatial numbers and sfx volume, and build the fight-sound planner from the file's rules. Returns the
/// planner and the config warning, if any (the caller prints it).
pub fn start_audio(
    asset_root: &Path,
    ra_override: Option<String>,
    audio: &mut AudioSystem,
) -> (FxSound, Option<String>) {
    let (sound, warning, _) =
        start_audio_with(asset_root, ra_override, &SoundSettings::default(), audio);
    (sound, warning)
}

/// [`start_audio`] with the player's sound settings (WP11.5b): a volume the player chose wins over the
/// one of `audio.ron`, the saved Red Alert switch and folder over the file's, and `ra_override`
/// (`--ra-audio`) over both. Also returns what the sound is with nothing chosen ([`SoundBase`], the
/// numbers of the file) for the settings page.
pub fn start_audio_with(
    asset_root: &Path,
    ra_override: Option<String>,
    saved: &SoundSettings,
    audio: &mut AudioSystem,
) -> (FxSound, Option<String>, SoundBase) {
    let (config, warning) = AudioConfig::load(asset_root);
    let base = SoundBase::from_config(&config);
    let now = saved.resolve(&base, ra_override.as_deref());
    audio.enable_original_audio(&now.ra);
    audio.set_spatial_params(config.spatial.params());
    // Dynamic music (WP11.4): crossfade and default tracks.
    audio.set_music_config(&config.music);
    // The master limiter on the output (WP11.3c).
    audio.set_limiter(config.limiter);
    apply_mix(audio, &now.mix);
    (FxSound::new(&config), warning, base)
}

/// Gives the audio the volumes of the settings: the master volume, and one for each category the
/// sliders have (the effects are the `Sfx` category, the unit voices the `Voice` category).
pub fn apply_mix(audio: &mut AudioSystem, mix: &Mix) {
    audio.set_master_volume(mix.master);
    audio.set_category_volume(Category::Sfx, mix.effects);
    audio.set_category_volume(Category::Music, mix.music);
    audio.set_category_volume(Category::Voice, mix.voices);
}

/// The sound of a slider's test button: a CC0 sound of the bank (never a Red Alert one), in the volume
/// group of that slider, so what is heard is what the slider sets: the effects' test in the effects,
/// the voices' in the voices, the master's in the interface group, which only the master volume
/// governs, so it is heard with the effects at 0 %. The music has none.
pub const TEST_SOUND: &str = "test_click";

pub fn play_test_sound(audio: &mut AudioSystem, which: Volume) {
    match which {
        Volume::Master => audio.play_as(TEST_SOUND, Category::Ui),
        Volume::Effects => audio.play_as(TEST_SOUND, Category::Sfx),
        Volume::Voices => audio.play_as(TEST_SOUND, Category::Voice),
        Volume::Music => {}
    }
}

/// Turns the shown events into sounds. See the module documentation.
pub struct FxSound {
    voices: sf_audio::VoiceConfig,
    announce: sf_audio::AnnounceConfig,
    planner: Planner,
    /// `positional.max_summed_gain` of `audio.ron`.
    max_summed_gain: f32,
    /// `positional.max_load_gain` and the per-tick fade made from `positional.load_half_life_ticks` (WP11.3c).
    max_load_gain: f32,
    /// `positional.min_cue_scale` and `positional.protected_priority`, and the rules to look the priority up in.
    min_cue_scale: f32,
    protected_priority: u8,
    positional: sf_audio::config::PositionalConfig,
    load_fade_per_tick: f32,
    /// The time-aware limiter's state: the faded sum of the gains started so far and the sim tick it is for.
    load: f32,
    load_tick: u64,
    totals: SoundTotals,
    mood: MoodTracker,
}

/// What one shown event counts for towards combat (`music.mood.weights` of `audio.ron`).
pub fn mood_weight(kind: &FxKind, w: &EventWeights) -> u32 {
    match kind {
        FxKind::Fire { .. } => w.fire,
        FxKind::Impact { .. } => w.impact,
        FxKind::Death { .. } => w.death,
    }
}

impl FxSound {
    /// The rules from `config`. The spatial numbers are not kept here: each frame they come from the
    /// [`AudioSystem`] (`spatial_params`), so the plan and the output use one copy.
    pub fn new(config: &AudioConfig) -> FxSound {
        FxSound {
            voices: config.voices,
            announce: config.announce.clone(),
            planner: Planner::new(config.positional.clone()),
            max_summed_gain: config.positional.max_summed_gain,
            max_load_gain: config.positional.max_load_gain,
            min_cue_scale: config.positional.min_cue_scale,
            protected_priority: config.positional.protected_priority,
            positional: config.positional.clone(),
            load_fade_per_tick: 0.5f32.powf(1.0 / config.positional.load_half_life_ticks),
            load: 0.0,
            load_tick: 0,
            totals: SoundTotals::default(),
            mood: MoodTracker::new(config.music.mood),
        }
    }

    /// The numbers of the unit voices' brake (`voices` of `audio.ron`, WP11.2).
    pub fn voice_config(&self) -> sf_audio::VoiceConfig {
        self.voices
    }

    /// The numbers of the announcements (`announce` of `audio.ron`, WP11.2c).
    pub fn announce_config(&self) -> sf_audio::AnnounceConfig {
        self.announce.clone()
    }

    pub fn totals(&self) -> SoundTotals {
        self.totals
    }

    /// The limiter's faded sum and its tick, and a way to set them (tests of what [`FxSound::reset`] clears).
    #[cfg(test)]
    pub(crate) fn load_for_test(&self) -> (f32, u64) {
        (self.load, self.load_tick)
    }

    #[cfg(test)]
    pub(crate) fn set_load_for_test(&mut self, load: f32, tick: u64) {
        self.load = load;
        self.load_tick = tick;
    }

    /// Forget when things last played (a new game).
    pub fn reset(&mut self) {
        self.planner.reset();
        self.mood.reset();
        self.load = 0.0;
        self.load_tick = 0;
    }

    /// The mood of the music after the shown `events`, at sim tick `now`, with the camera looking at `focus`
    /// (metres, `[x, z]`). Only events within `music.mood.radius_m` of the focus count. Device-free; the tests
    /// call it.
    pub fn mood_after(&mut self, events: &[FxEvent], focus: [f32; 2], now: u64) -> Mood {
        let cfg = *self.mood.config();
        let r2 = cfg.radius_m * cfg.radius_m;
        for ev in events {
            let (dx, dz) = (ev.pos[0] - focus[0], ev.pos[1] - focus[1]);
            if dx * dx + dz * dz <= r2 {
                self.mood.add(ev.tick, mood_weight(&ev.kind, &cfg.weights));
            }
        }
        self.mood.update(now)
    }

    /// What the runner calls once a frame, **before** [`play_frame`](Self::play_frame) (which forgets the shown
    /// events): the mood from the shown events, handed to the music. Returns the mood.
    pub fn music_frame(
        &mut self,
        fx: &FxPlayer,
        focus: [f32; 2],
        now: u64,
        audio: &mut AudioSystem,
    ) -> Mood {
        let mood = self.mood_after(fx.shown(), focus, now);
        audio.set_music_mood(mood);
        mood
    }

    /// The sounds the frame's shown events make, device-free. `has_sound` says which names have a sound.
    pub fn plan_events<'a>(
        &mut self,
        fx: &'a FxPlayer,
        events: &[FxEvent],
        listener: &Listener,
        params: &SpatialParams,
        has_sound: impl Fn(&str) -> bool,
        out: &mut Vec<Cue<'a>>,
    ) -> PlanStats {
        out.clear();
        if events.is_empty() {
            return PlanStats::default();
        }
        // The height is not heard (spatial.rs), so the ground is not asked for it.
        let requests: Vec<Request<'a>> = events
            .iter()
            .filter_map(|ev| {
                fx.sound_name(ev).map(|sound| Request {
                    sound,
                    pos: [ev.pos[0], 0.0, ev.pos[1]],
                    tick: ev.tick,
                })
            })
            .collect();
        let stats = self
            .planner
            .plan(listener, params, &requests, has_sound, out);
        self.totals.add(&stats);
        stats
    }

    /// Starts the planned `cues` on `audio`. The cue limiter (the master limiter on the output catches what is
    /// left, `sf_audio::limiter`) has three parts, in this order:
    /// 1. **Per frame**: when the gains of the frame's cues (what `AudioSystem::play_at` would give each) add up to
    ///    more than `max_summed_gain`, all are turned down by the same factor.
    /// 2. **Load over time** (WP11.3c): the gains started so far fade with a half-life (`load_half_life_ticks`, by
    ///    the cues' sim ticks) into a *load*; the frame's cues are turned down together so that the load stays at or
    ///    below `max_load_gain`. The cues of an event whose rule has a `priority` of at least `protected_priority`
    ///    (deaths and explosions) are not turned down by the load and take their share of the room first.
    /// 3. **Floor**: no cue is turned down by the load below `min_cue_scale` of its own gain, so a saturated fight
    ///    still plays every sound.
    ///
    /// A mapped original sound is neither counted nor turned down (it plays as it did before the limiter, 3c of
    /// `audio.md`). Returns the share of the frame's summed gain that was played (1.0 = untouched).
    pub fn start_cues(&mut self, audio: &mut AudioSystem, cues: &[Cue]) -> f32 {
        let gains: Vec<f32> = cues
            .iter()
            .map(|c| {
                if audio.is_original(c.sound) {
                    0.0
                } else {
                    audio.gain_at(c.sound, c.pos)
                }
            })
            .collect();
        let protected: Vec<bool> = cues
            .iter()
            .map(|c| self.positional.rule(c.sound).priority >= self.protected_priority)
            .collect();
        let sum: f32 = gains.iter().sum();
        // A frame whose ticks all lie before the last one (the sim went back without `reset`, a restart or a
        // replay seek) starts with an empty load instead of keeping the old one forever.
        if cues.iter().all(|c| c.tick < self.load_tick) && !cues.is_empty() {
            self.load = 0.0;
            self.load_tick = 0;
        }
        let tick = cues.iter().map(|c| c.tick).fold(self.load_tick, u64::max);
        // The load fades by the sim ticks since the last frame with cues (never backwards).
        self.load *= self
            .load_fade_per_tick
            .powi(i32::try_from(tick - self.load_tick).unwrap_or(i32::MAX));
        self.load_tick = tick;
        let frame = if sum > self.max_summed_gain {
            self.max_summed_gain / sum
        } else {
            1.0
        };
        let kept: f32 = gains
            .iter()
            .zip(&protected)
            .filter(|(_, p)| **p)
            .map(|(g, _)| g * frame)
            .sum();
        let loose: f32 = gains
            .iter()
            .zip(&protected)
            .filter(|(_, p)| !**p)
            .map(|(g, _)| g * frame)
            .sum();
        let room = (self.max_load_gain - self.load - kept).max(0.0);
        let by_load = if loose > room { room / loose } else { 1.0 };
        let loose_scale = frame * by_load.max(self.min_cue_scale);
        let mut played = 0.0;
        for ((cue, gain), protected) in cues.iter().zip(&gains).zip(&protected) {
            let own = if audio.is_original(cue.sound) {
                1.0
            } else if *protected {
                frame
            } else {
                loose_scale
            };
            played += gain * own;
            audio.play_at_scaled(cue.sound, cue.pos, own);
        }
        self.load += played;
        if sum > 0.0 { played / sum } else { 1.0 }
    }

    /// What the runner calls once a frame, after `fx.frame(..)`: plan the sounds of the events just shown and
    /// start them on `audio`, whose listener the caller has set from the camera. Without an output device the
    /// plan is made all the same and nothing is heard.
    pub fn play_frame(&mut self, fx: &mut FxPlayer, audio: &mut AudioSystem) -> PlanStats {
        let listener = audio.listener();
        let params = audio.spatial_params();
        let mut cues = Vec::new();
        let stats = self.plan_events(
            fx,
            fx.shown(),
            &listener,
            &params,
            |name| audio.has_sound(name),
            &mut cues,
        );
        self.start_cues(audio, &cues);
        drop(cues);
        fx.clear_shown();
        stats
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::fx::FxFrame;
    use crate::fx_events::FxKind;
    use crate::sim_snapshot::SimSnapshot;
    use sf_audio::PlayTrace;
    use sf_data::units::UnitDefs;
    use sf_render::FlatGround;
    use sf_render::glam::Mat4;
    use sf_sim::{ImpactCause, World, WorldConfig};

    /// Every sound event name effects.ron gives (pinned by `the_event_names_follow_the_scheme` in fx.rs).
    const NAMES: [&str; 17] = [
        "weapon.fire.bullet",
        "weapon.fire.precision",
        "weapon.fire.cannon",
        "weapon.fire.rocket",
        "weapon.fire.shell",
        "weapon.fire.howitzer",
        "weapon.fire.demolition",
        "impact.bullet",
        "impact.precision",
        "impact.cannon",
        "impact.rocket",
        "impact.shell",
        "impact.demolition",
        "impact.miss",
        "unit.destroyed.infantry",
        "explosion.small",
        "explosion.medium",
    ];

    fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    /// A scratch asset root under the temp dir, removed when dropped.
    struct TempRoot(PathBuf);

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// An asset root whose bank has a sound for each of `names` (the CC0 click, copied; nothing else).
    fn root_with(tag: &str, names: &[&str]) -> TempRoot {
        let d = std::env::temp_dir().join(format!("sf_game_fxsound_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(d.join("audio/sfx")).unwrap();
        std::fs::copy(
            assets().join("audio/sfx/test_click.wav"),
            d.join("audio/sfx/test_click.wav"),
        )
        .unwrap();
        let mut bank = String::from("(sounds: {\n");
        for n in names {
            bank += &format!("  \"{n}\": (file: \"audio/sfx/test_click.wav\"),\n");
        }
        bank += "})\n";
        std::fs::write(d.join("audio/bank.ron"), bank).unwrap();
        TempRoot(d)
    }

    /// A system without output that records what it would play.
    fn tracing_audio(root: &Path) -> AudioSystem {
        let mut a = AudioSystem::silent(root);
        a.set_trace(true);
        a
    }

    /// A tracing system together with the scratch root it reads, which goes when this does.
    struct Traced {
        audio: AudioSystem,
        _root: TempRoot,
    }

    impl std::ops::Deref for Traced {
        type Target = AudioSystem;
        fn deref(&self) -> &AudioSystem {
            &self.audio
        }
    }

    impl std::ops::DerefMut for Traced {
        fn deref_mut(&mut self) -> &mut AudioSystem {
            &mut self.audio
        }
    }

    fn all_names_root(tag: &str) -> TempRoot {
        let mut names = NAMES.to_vec();
        names.push("explosion.large");
        root_with(tag, &names)
    }

    fn all_names_audio(tag: &str) -> Traced {
        let root = all_names_root(tag);
        Traced {
            audio: tracing_audio(&root.0),
            _root: root,
        }
    }

    fn weapon(id: &str) -> u16 {
        UnitDefs::embedded().weapon(id).unwrap().kind
    }

    fn fire_at(weapon: u16, pos: [f32; 2], tick: u64) -> FxEvent {
        FxEvent {
            tick,
            weapon,
            pos,
            size: 6.0,
            ..FxEvent::default()
        }
    }

    fn hit_at(weapon: u16, hit: bool, splash: bool, pos: [f32; 2], tick: u64) -> FxEvent {
        FxEvent {
            kind: FxKind::Impact {
                cause: ImpactCause::Proximity,
                hit,
                splash,
                body: 0,
            },
            size: 0.0,
            ..fire_at(weapon, pos, tick)
        }
    }

    fn death_at(size_m: f32, structure: bool, pos: [f32; 2], tick: u64) -> FxEvent {
        FxEvent {
            kind: FxKind::Death {
                wreck: true,
                structure,
            },
            weapon: 0,
            size: size_m,
            ..fire_at(0, pos, tick)
        }
    }

    fn snapshot_at(ticks: u32) -> SimSnapshot {
        let mut world = World::new(WorldConfig::new(1).with_map_size(8, 8)).unwrap();
        for _ in 0..ticks {
            world.step();
        }
        SimSnapshot::capture(&world)
    }

    fn fx_frame() -> FxFrame {
        FxFrame {
            view_proj: Mat4::IDENTITY,
            focal_px: 800.0,
            viewport: [960.0, 540.0],
            model_weight: 1.0,
            reference_px: 100.0,
            icon_px: 18.0,
            dt: 0.05,
            alpha: 1.0,
        }
    }

    /// What the runner does in a frame: the picture takes the events (`FxPlayer::frame`), the listener
    /// follows the camera, `play_frame` plays. Returns what the audio got.
    fn game_frame(
        fx: &mut FxPlayer,
        sound: &mut FxSound,
        audio: &mut AudioSystem,
        snap_tick: u32,
        listener: Listener,
    ) -> (Vec<PlayTrace>, PlanStats) {
        fx.frame(&snapshot_at(snap_tick), &FlatGround::default(), &fx_frame());
        audio.set_listener(listener);
        let stats = sound.play_frame(fx, audio);
        (audio.take_trace(), stats)
    }

    fn listener(distance: f32) -> Listener {
        Listener::new([12.0, 0.0, 12.0], [1.0, 0.0, 0.0], distance)
    }

    fn setup() -> (FxPlayer, FxSound) {
        (FxPlayer::embedded(), FxSound::new(&AudioConfig::embedded()))
    }

    /// The names this file tests with are the ones effects.ron gives, and each has a rule of its own in
    /// audio.ron (not the fallback): a new effect sound without a rule is noticed here.
    #[test]
    fn every_sound_name_of_the_effects_has_a_rule() {
        let effects = sf_data::effects::Effects::embedded();
        let mut names: Vec<&str> = effects
            .effects
            .values()
            .map(|e| e.sound.as_str())
            .filter(|s| !s.is_empty())
            .collect();
        names.sort_unstable();
        let mut mine: Vec<&str> = NAMES.to_vec();
        mine.push("explosion.large");
        mine.sort_unstable();
        assert_eq!(names, mine);
        let cfg = AudioConfig::embedded().positional;
        for n in names {
            assert_ne!(
                cfg.rule(n),
                &cfg.fallback,
                "{n} falls through to the fallback"
            );
        }
    }

    #[test]
    fn each_event_plays_its_sound_at_full_volume_in_the_centre() {
        // One event per frame so nothing is thinned: ticks 0, 2, 4, ... shown by snapshots 1, 3, 5, ...
        let (mut fx, mut sound) = setup();
        // This bank plays every name at volume 1.0, which the time-aware limiter would turn down (WP11.3c).
        sound.max_load_gain = f32::MAX;
        let mut audio = all_names_audio("each");
        let p = [12.0, 12.0];
        let w = weapon;
        let events = [
            (fire_at(w("rifle"), p, 0), "weapon.fire.bullet"),
            (fire_at(w("long_rifle"), p, 0), "weapon.fire.precision"),
            (fire_at(w("cannon"), p, 0), "weapon.fire.cannon"),
            (fire_at(w("rocket"), p, 0), "weapon.fire.rocket"),
            (fire_at(w("battery_shell"), p, 0), "weapon.fire.shell"),
            (fire_at(w("howitzer"), p, 0), "weapon.fire.howitzer"),
            (fire_at(w("satchel_charge"), p, 0), "weapon.fire.demolition"),
            (hit_at(w("rifle"), true, false, p, 0), "impact.bullet"),
            (hit_at(w("cannon"), true, true, p, 0), "impact.cannon"),
            (hit_at(w("rifle"), false, false, p, 0), "impact.miss"),
            (death_at(1.6, false, p, 0), "unit.destroyed.infantry"),
            (death_at(4.8, false, p, 0), "explosion.small"),
            (death_at(6.0, false, p, 0), "explosion.medium"),
            (death_at(8.0, true, p, 0), "explosion.large"),
        ];
        for (i, (ev, want)) in events.iter().enumerate() {
            let tick = 1 + 2 * i as u32;
            let ev = FxEvent {
                tick: u64::from(tick) - 1,
                ..*ev
            };
            fx.push_events(&[ev]);
            let (trace, stats) = game_frame(&mut fx, &mut sound, &mut audio, tick, listener(30.0));
            assert_eq!(trace.len(), 1, "{want}: {stats:?}");
            assert_eq!(trace[0].name, *want);
            assert_eq!((trace[0].gain, trace[0].pan), (1.0, 0.0), "{want}");
        }
    }

    #[test]
    fn a_name_with_no_sound_is_silent_and_gives_no_error() {
        // A bank without the fight sounds (the shipped one has them since WP11.3b): nothing plays, nothing is
        // counted as unknown.
        let (mut fx, mut sound) = setup();
        let root = root_with("silent", &[]);
        let mut audio = tracing_audio(&root.0);
        fx.push_events(&[
            fire_at(weapon("rifle"), [12.0, 12.0], 0),
            death_at(8.0, true, [12.0, 12.0], 0),
        ]);
        let (trace, stats) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        assert!(trace.is_empty());
        assert_eq!((stats.requested, stats.silent, stats.planned), (2, 2, 0));
        assert_eq!(audio.stats().unknown, 0, "no 'unknown sound' for an event");
        // And an event the effects make no sound for at all is not even requested.
        fx.push_events(&[FxEvent {
            kind: FxKind::Impact {
                cause: ImpactCause::Proximity,
                hit: false,
                splash: false,
                body: 0,
            },
            ..fire_at(weapon("rifle"), [12.0, 12.0], 1)
        }]);
        game_frame(&mut fx, &mut sound, &mut audio, 2, listener(30.0));
        assert_eq!(audio.stats().unknown, 0);
    }

    #[test]
    fn pan_and_gain_follow_where_the_event_is() {
        let (mut fx, mut sound) = setup();
        let mut audio = all_names_audio("pan");
        // 20 m right of the focus and 60 m behind it, camera at 30 m.
        fx.push_events(&[
            fire_at(weapon("cannon"), [32.0, 12.0], 0),
            fire_at(weapon("cannon"), [-10.0, 12.0], 0),
        ]);
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        // 20 m is inside the full-volume radius, 22 m left too; they are 42 m apart: two cues.
        assert_eq!(trace.len(), 2);
        let right = trace.iter().find(|t| t.pan > 0.0).expect("a right cue");
        let left = trace.iter().find(|t| t.pan < 0.0).expect("a left cue");
        assert!(right.pan > 0.3 && left.pan < -0.3, "{trace:?}");
        // The model's own numbers: pan = across / (pan_width + pan_growth * distance) * max_pan.
        let want = 20.0 / (10.0 + 30.0) * 0.9;
        assert!((right.pan - want).abs() < 1e-5, "{} vs {want}", right.pan);
    }

    #[test]
    fn zooming_out_is_never_louder_through_the_game_path() {
        // Several positions, each as one event in a fresh game, heard at growing camera distances. Every
        // frame goes through FxPlayer::frame -> FxSound::play_frame -> AudioSystem.
        let cams = [10.0, 30.0, 40.0, 60.0, 100.0, 250.0, 1000.0];
        let offsets = [0.0_f32, 15.0, 40.0, 60.0, 90.0, 110.0];
        let mut checked = 0;
        for off in offsets {
            let mut last = f32::INFINITY;
            for (i, cam) in cams.iter().enumerate() {
                let (mut fx, mut sound) = setup();
                let mut audio = all_names_audio("zoom");
                fx.push_events(&[fire_at(weapon("cannon"), [12.0 + off, 12.0], 0)]);
                let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(*cam));
                let g = trace.first().map_or(0.0, |t| t.gain);
                assert!(
                    g <= last + 1e-6,
                    "offset {off}: camera {cam} is louder ({g}) than the one before ({last})"
                );
                last = g;
                checked += usize::from(i > 0 && g > 0.0);
            }
        }
        assert!(checked > 10, "the grid must hear something: {checked}");
        // And the far end really is quieter than the near end for a source on the focus.
        let (mut fx, mut sound) = setup();
        let mut audio = all_names_audio("zoom2");
        fx.push_events(&[fire_at(weapon("cannon"), [12.0, 12.0], 0)]);
        let (near, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        let (mut fx, mut sound) = setup();
        fx.push_events(&[fire_at(weapon("cannon"), [12.0, 12.0], 0)]);
        let (far, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(400.0));
        assert!(far[0].gain < near[0].gain * 0.5, "{far:?} {near:?}");
    }

    #[test]
    fn a_sound_far_away_is_quieter_and_beyond_the_radius_gone() {
        let (mut fx, mut sound) = setup();
        let mut audio = all_names_audio("far");
        // This test is about distance: its bank plays every name at volume 1.0, which the limiter would turn down.
        sound.max_summed_gain = f32::MAX;
        sound.max_load_gain = f32::MAX;
        fx.push_events(&[
            fire_at(weapon("cannon"), [12.0, 12.0], 0),
            fire_at(weapon("cannon"), [12.0, 72.0], 0),
            fire_at(weapon("cannon"), [12.0, 300.0], 0),
        ]);
        let (trace, stats) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        assert_eq!(trace.len(), 2);
        assert!(trace.iter().any(|t| t.gain == 1.0));
        assert!(trace.iter().any(|t| t.gain > 0.0 && t.gain < 0.5));
        assert_eq!(stats.inaudible, 1);
    }

    #[test]
    fn a_volley_in_one_tick_merges_into_one_playback() {
        let (mut fx, mut sound) = setup();
        let mut audio = all_names_audio("volley");
        let shots: Vec<FxEvent> = (0..40)
            .map(|i| {
                fire_at(
                    weapon("rifle"),
                    [12.0 + (i % 8) as f32 * 0.5, 12.0 + (i / 8) as f32 * 0.5],
                    0,
                )
            })
            .collect();
        fx.push_events(&shots);
        let (trace, stats) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        assert_eq!(trace.len(), 1);
        assert_eq!((stats.requested, stats.merged, stats.planned), (40, 39, 1));
    }

    #[test]
    fn the_same_fight_sounds_the_same_twice() {
        let fight = |tag: &str| {
            let (mut fx, mut sound) = setup();
            let mut audio = all_names_audio(tag);
            let events = heavy_fight(1);
            fx.push_events(&events);
            game_frame(&mut fx, &mut sound, &mut audio, 2, listener(60.0)).0
        };
        let (a, b) = (fight("det1"), fight("det2"));
        assert!(!a.is_empty());
        assert_eq!(a, b);
    }

    /// A battle at the focus: `ticks` ticks of rifles, cannons, rockets, hits and deaths in a 60 m square.
    fn heavy_fight(ticks: u64) -> Vec<FxEvent> {
        let mut v = Vec::new();
        let mut n = 0u32;
        let mut spot = || {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (n >> 8) % 600;
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let z = (n >> 8) % 600;
            [x as f32 / 10.0 - 18.0, z as f32 / 10.0 - 18.0]
        };
        let kinds: Vec<u16> = ["rifle", "cannon", "rocket", "long_rifle", "battery_shell"]
            .iter()
            .map(|id| weapon(id))
            .collect();
        for t in 0..ticks {
            for i in 0..300 {
                let k = kinds[i % kinds.len()];
                v.push(fire_at(k, spot(), t));
                v.push(hit_at(k, true, i % 3 == 0, spot(), t));
            }
            for i in 0..20 {
                v.push(death_at([1.6, 4.8, 6.0, 8.0][i % 4], i % 4 == 3, spot(), t));
            }
        }
        v
    }

    #[test]
    fn a_heavy_fight_stays_inside_the_budgets() {
        let cfg = AudioConfig::embedded();
        let (mut fx, mut sound) = setup();
        let mut audio = all_names_audio("heavy");
        let events = heavy_fight(1);
        assert_eq!(events.len(), 620);
        let named = events.iter().filter(|e| fx.sound_name(e).is_some()).count();
        fx.push_events(&events);
        let (trace, stats) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(60.0));
        assert_eq!(stats.requested as usize, named);
        assert!(named > 600, "{named}");
        assert!(trace.len() <= cfg.positional.max_cues_per_frame as usize);
        assert!(!trace.is_empty());
        // Per event at most its voice limit.
        for name in NAMES {
            let n = trace.iter().filter(|t| t.name == name).count();
            let max = cfg.positional.rule(name).max_per_batch as usize;
            assert!(n <= max, "{name}: {n} > {max}");
        }
        // The loud kinds are not crowded out by the many rifles: a death or a shell is among the cues.
        assert!(
            trace
                .iter()
                .any(|t| t.name.starts_with("explosion") || t.name == "unit.destroyed.infantry")
        );
        assert_eq!(
            stats.planned + stats.merged + stats.limited + stats.spaced + stats.inaudible,
            stats.requested - stats.silent
        );
    }

    #[test]
    fn an_old_event_and_a_replayed_frame_are_silent() {
        let (mut fx, mut sound) = setup();
        let mut audio = all_names_audio("old");
        let limit = u64::from(fx.limits().max_event_age_ticks);
        fx.push_events(&[fire_at(weapon("cannon"), [12.0, 12.0], 0)]);
        // The picture takes it 41 ticks late (a minimised window): expired, so no sound either.
        let (trace, _) = game_frame(
            &mut fx,
            &mut sound,
            &mut audio,
            (limit + 1) as u32,
            listener(30.0),
        );
        assert!(trace.is_empty());
        // A fresh event plays once; a second frame that shows nothing new does not play it again.
        fx.push_events(&[fire_at(weapon("cannon"), [12.0, 12.0], 50)]);
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 51, listener(30.0));
        assert_eq!(trace.len(), 1);
        // The shown events are taken by the audio: a frame that does not call `FxPlayer::frame` has none, and
        // a planner with no memory of the spacing (a new one) hears nothing either.
        assert!(fx.shown().is_empty());
        FxSound::new(&AudioConfig::embedded()).play_frame(&mut fx, &mut audio);
        assert!(audio.take_trace().is_empty());
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 52, listener(30.0));
        assert!(trace.is_empty());
    }

    #[test]
    fn spacing_thins_a_steady_stream_and_a_far_one_more() {
        // One cannon firing every tick, for 40 ticks, near and far.
        let heard = |x: f32| {
            let (mut fx, mut sound) = setup();
            let mut audio = all_names_audio("stream");
            let mut n = 0;
            for t in 0..40u32 {
                fx.push_events(&[fire_at(weapon("cannon"), [x, 12.0], u64::from(t))]);
                n += game_frame(&mut fx, &mut sound, &mut audio, t + 1, listener(30.0))
                    .0
                    .len();
            }
            n
        };
        let (near, far) = (heard(12.0), heard(100.0));
        assert_eq!(
            near, 40,
            "min_spacing_ticks is 1 for the cannon: every tick"
        );
        assert!(far > 0 && far < near / 2, "{far} vs {near}");
    }

    #[test]
    fn zooming_out_makes_a_steady_stream_less_frequent_through_the_game_path() {
        let heard = |cam: f32| {
            let (mut fx, mut sound) = setup();
            let mut audio = all_names_audio("zoomstream");
            let mut n = 0;
            for t in 0..60u32 {
                fx.push_events(&[fire_at(weapon("cannon"), [42.0, 12.0], u64::from(t))]);
                n += game_frame(&mut fx, &mut sound, &mut audio, t + 1, listener(cam))
                    .0
                    .len();
            }
            n
        };
        let (close, middle, far) = (heard(30.0), heard(100.0), heard(400.0));
        assert!(
            close > middle && middle > far && far > 0,
            "{close} {middle} {far}"
        );
    }

    /// Gain, pan and number of cues of a 30-frame stream of cannon shots 20 m right of the focus.
    fn stream_through(sound: &mut FxSound, audio: &mut AudioSystem) -> (f32, f32, usize) {
        let mut fx = FxPlayer::embedded();
        let mut first = None;
        let mut n = 0;
        for t in 0..30u32 {
            fx.push_events(&[fire_at(weapon("cannon"), [32.0, 12.0], u64::from(t))]);
            let (trace, _) = game_frame(&mut fx, sound, audio, t + 1, listener(30.0));
            if first.is_none() {
                first = trace.first().map(|c| (c.gain, c.pan));
            }
            n += trace.len();
        }
        let (g, p) = first.expect("the first shot is heard");
        (g, p, n)
    }

    #[test]
    fn start_audio_follows_the_file_on_disk() {
        // The runner's start-up (`start_audio`) on a scratch root whose audio.ron differs from the shipped one:
        // half the pan width, half the sfx volume, and every event spaced 1000 ticks apart.
        let scratch = all_names_root("startup");
        let spacing = |s: &str, key: &str| {
            let mut out = String::new();
            for line in s.lines() {
                match line.find(key) {
                    Some(i) => {
                        let rest = &line[i + key.len()..];
                        let end = rest.find(',').unwrap();
                        out += &format!("{}{key}1000{}\n", &line[..i], &rest[end..]);
                    }
                    None => out += &format!("{line}\n"),
                }
            }
            out
        };
        let text = sf_audio::config::EMBEDDED_CONFIG
            .replace("max_pan: 0.9", "max_pan: 0.45")
            .replace("sfx_volume: 1.0", "sfx_volume: 0.5")
            .replace(
                "limiter: (ceiling: 0.95, release_ms: 150.0)",
                "limiter: (ceiling: 0.8, release_ms: 300.0)",
            );
        let text = spacing(
            &spacing(&text, "min_spacing_ticks: "),
            "far_spacing_ticks: ",
        );
        assert_ne!(text, sf_audio::config::EMBEDDED_CONFIG);
        std::fs::create_dir_all(scratch.0.join("config")).unwrap();
        std::fs::write(scratch.0.join("config/audio.ron"), &text).unwrap();
        let mut audio = tracing_audio(&scratch.0);
        let (mut sound, warning) = start_audio(&scratch.0, None, &mut audio);
        assert_eq!(warning, None, "the scratch file is valid");
        // The master limiter numbers of the file reach the audio system (WP11.3c).
        assert_eq!(
            (audio.limiter().ceiling, audio.limiter().release_ms),
            (0.8, 300.0)
        );
        let (gain, pan, cues) = stream_through(&mut sound, &mut audio);

        // The same root without the file: the shipped numbers.
        std::fs::remove_file(scratch.0.join("config/audio.ron")).unwrap();
        let mut shipped_audio = tracing_audio(&scratch.0);
        let (mut shipped, w) = start_audio(&scratch.0, None, &mut shipped_audio);
        assert_eq!(w, None);
        assert_eq!(shipped_audio.limiter().ceiling, 0.95);
        let (g0, p0, n0) = stream_through(&mut shipped, &mut shipped_audio);

        assert!((pan - p0 * 0.5).abs() < 1e-5, "pan {pan} vs shipped {p0}");
        assert!(
            (gain - g0 * 0.5).abs() < 1e-5,
            "gain {gain} vs shipped {g0}"
        );
        assert_eq!(cues, 1, "1000 ticks of spacing: one shot in 30 frames");
        assert!(n0 > 10, "shipped spacing lets the stream through: {n0}");
    }

    #[test]
    fn the_planner_follows_spatial_params_set_after_start() {
        // A later `set_spatial_params` (the settings screen) is what the planner uses too: here every sound is
        // made inaudible to the planner by raising `audible_gain`, so nothing is planned.
        let mut audio = all_names_audio("later");
        let (mut fx, mut sound) = setup();
        fx.push_events(&[fire_at(weapon("cannon"), [32.0, 12.0], 0)]);
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        assert_eq!(trace.len(), 1);
        let mut p = audio.spatial_params();
        p.audible_gain = 2.0;
        audio.set_spatial_params(p);
        fx.push_events(&[fire_at(weapon("cannon"), [32.0, 12.0], 40)]);
        let (trace, stats) = game_frame(&mut fx, &mut sound, &mut audio, 41, listener(30.0));
        assert!(trace.is_empty(), "{trace:?}");
        assert_eq!((stats.inaudible, stats.planned), (1, 0), "{stats:?}");
    }

    /// The cost of the sound selection in a heavy fight:`FxSound::plan_events` (what `play_frame` runs on the
    /// shown events) plus the `play_at` calls, on 620 events a frame for 40 frames. Run with `--release
    /// --nocapture` to see the numbers. The particle pool is left out (`FxPlayer::frame` is slow in a debug
    /// build and is not what is measured). No assertion about speed beyond a very loose one.
    #[test]
    fn the_cost_of_a_heavy_fight_frame() {
        let (fx, mut sound) = setup();
        let mut audio = all_names_audio("cost");
        let l = listener(60.0);
        audio.set_listener(l);
        let frames = 40u32;
        let fight = heavy_fight(1);
        let mut worst = std::time::Duration::ZERO;
        let mut total = std::time::Duration::ZERO;
        let mut cues = Vec::new();
        for f in 0..frames {
            let events: Vec<FxEvent> = fight
                .iter()
                .map(|e| FxEvent {
                    tick: u64::from(f),
                    ..*e
                })
                .collect();
            let started = std::time::Instant::now();
            sound.plan_events(
                &fx,
                &events,
                &l,
                &audio.spatial_params(),
                |n| audio.has_sound(n),
                &mut cues,
            );
            for c in &cues {
                audio.play_at(c.sound, c.pos);
            }
            let took = started.elapsed();
            let _ = audio.take_trace();
            total += took;
            worst = worst.max(took);
        }
        let t = sound.totals();
        let n = u64::from(frames);
        println!(
            "WP11.3 sound selection, {} events per frame: mean {:?}, worst {:?} over {frames} frames; \
             per frame {} requests, {} played, {} merged, {} limited, {} spaced, {} inaudible, {} silent",
            fight.len(),
            total / frames,
            worst,
            t.requested / n,
            t.played / n,
            t.merged / n,
            t.limited / n,
            t.spaced / n,
            t.inaudible / n,
            t.silent / n,
        );
        assert!(total / frames < std::time::Duration::from_millis(20));
    }

    // ---- the CC0 fight sounds (WP11.3b) --------------------------------------------------------------------

    /// Every fight event and the file of its CC0 sound in the shipped bank, as literals (swap-proof: a bank
    /// entry that points at another event's file, or a file that is not there, fails).
    const FIGHT_FILES: [(&str, &str); 18] = [
        ("weapon.fire.bullet", "audio/sfx/weapon_fire_bullet.wav"),
        (
            "weapon.fire.precision",
            "audio/sfx/weapon_fire_precision.wav",
        ),
        ("weapon.fire.cannon", "audio/sfx/weapon_fire_cannon.wav"),
        ("weapon.fire.rocket", "audio/sfx/weapon_fire_rocket.wav"),
        ("weapon.fire.shell", "audio/sfx/weapon_fire_shell.wav"),
        ("weapon.fire.howitzer", "audio/sfx/weapon_fire_howitzer.wav"),
        (
            "weapon.fire.demolition",
            "audio/sfx/weapon_fire_demolition.wav",
        ),
        ("impact.bullet", "audio/sfx/impact_bullet.wav"),
        ("impact.precision", "audio/sfx/impact_precision.wav"),
        ("impact.cannon", "audio/sfx/impact_cannon.wav"),
        ("impact.rocket", "audio/sfx/impact_rocket.wav"),
        ("impact.shell", "audio/sfx/impact_shell.wav"),
        ("impact.demolition", "audio/sfx/impact_demolition.wav"),
        ("impact.miss", "audio/sfx/impact_miss.wav"),
        (
            "unit.destroyed.infantry",
            "audio/sfx/unit_destroyed_infantry.wav",
        ),
        ("explosion.small", "audio/sfx/explosion_small.wav"),
        ("explosion.medium", "audio/sfx/explosion_medium.wav"),
        ("explosion.large", "audio/sfx/explosion_large.wav"),
    ];

    /// (event, volume, pitch_variation, max_instances) of the shipped bank, as literals: a volume set to 1.0, all
    /// of them halved, or a changed cap or pitch spread fails here.
    const FIGHT_TUNING: [(&str, f32, f32, u32); 18] = [
        ("weapon.fire.bullet", 0.7, 0.06, 6),
        ("weapon.fire.precision", 0.85, 0.04, 4),
        ("weapon.fire.cannon", 0.95, 0.05, 6),
        ("weapon.fire.rocket", 0.85, 0.04, 4),
        ("weapon.fire.shell", 0.85, 0.05, 4),
        ("weapon.fire.howitzer", 1.0, 0.03, 3),
        ("weapon.fire.demolition", 0.8, 0.0, 2),
        ("impact.bullet", 0.55, 0.08, 6),
        ("impact.precision", 0.7, 0.05, 4),
        ("impact.cannon", 0.85, 0.05, 6),
        ("impact.rocket", 0.9, 0.04, 4),
        ("impact.shell", 0.85, 0.05, 4),
        ("impact.demolition", 1.0, 0.03, 3),
        ("impact.miss", 0.5, 0.08, 4),
        ("unit.destroyed.infantry", 0.7, 0.06, 4),
        ("explosion.small", 0.8, 0.05, 4),
        ("explosion.medium", 0.95, 0.04, 4),
        ("explosion.large", 1.0, 0.03, 3),
    ];

    #[test]
    fn the_tuning_of_every_fight_sound_is_pinned() {
        let bank = shipped_bank();
        for (event, volume, pitch, cap) in FIGHT_TUNING {
            let d = bank.get(event).unwrap();
            assert_eq!(
                (d.volume, d.pitch_variation, d.max_instances),
                (volume, pitch, cap),
                "{event}"
            );
            assert!(
                d.original_as_is,
                "{event}: a mapped original must play as-is"
            );
        }
    }

    /// The six sounds WP11.3c redesigned and their variants after the first file (the entry's `file`), as literals.
    const FIGHT_VARIANTS: [(&str, [&str; 2]); 6] = [
        (
            "unit.destroyed.infantry",
            [
                "audio/sfx/unit_destroyed_infantry_shout.wav",
                "audio/sfx/unit_destroyed_infantry_grunt.wav",
            ],
        ),
        (
            "weapon.fire.demolition",
            [
                "audio/sfx/weapon_fire_demolition_drop.wav",
                "audio/sfx/weapon_fire_demolition_slow.wav",
            ],
        ),
        (
            "impact.bullet",
            [
                "audio/sfx/impact_bullet_metal.wav",
                "audio/sfx/impact_bullet_ricochet.wav",
            ],
        ),
        (
            "impact.precision",
            [
                "audio/sfx/impact_precision_deep.wav",
                "audio/sfx/impact_precision_slap.wav",
            ],
        ),
        (
            "impact.miss",
            [
                "audio/sfx/impact_miss_far.wav",
                "audio/sfx/impact_miss_skip.wav",
            ],
        ),
        (
            "weapon.fire.bullet",
            [
                "audio/sfx/weapon_fire_bullet_mg.wav",
                "audio/sfx/weapon_fire_bullet_heavy.wav",
            ],
        ),
    ];

    /// WP11.3c: the six redesigned sounds are in the shipped bank with three files each; through the game's own
    /// path (`play_at`) all three are heard and the same one never plays twice in a row; the other twelve events
    /// have one file.
    #[test]
    fn the_six_redesigned_sounds_play_their_variants_and_never_repeat() {
        let bank = shipped_bank();
        let mut audio = tracing_audio(&assets());
        audio.set_listener(listener(30.0));
        for (event, variants) in FIGHT_VARIANTS {
            let def = bank.get(event).unwrap();
            assert_eq!(def.variants, variants, "{event}");
            assert_eq!(def.files().count(), 3, "{event}");
            let mut heard = std::collections::BTreeSet::new();
            let mut last = String::new();
            for i in 0..30 {
                audio.play_at(event, [12.0, 0.0, 12.0]);
                let t = audio.take_trace().pop().unwrap();
                assert_ne!(t.file, last, "{event}: play {i} repeats {last}");
                assert!(
                    wav_samples(&t.file).iter().any(|v| v.abs() > 10_000),
                    "{}",
                    t.file
                );
                heard.insert(t.file.clone());
                last = t.file;
            }
            assert_eq!(heard.len(), 3, "{event}: {heard:?}");
            assert!(def.files().all(|f| heard.contains(f)), "{event}");
        }
        for (event, _) in FIGHT_FILES {
            if !FIGHT_VARIANTS.iter().any(|(e, _)| *e == event) {
                assert!(bank.get(event).unwrap().variants.is_empty(), "{event}");
            }
        }
    }

    /// WP11.3c, the load part of the limiter on its own: a bank that plays every name at volume 1.0, one cue per
    /// frame through the planner and `start_cues`, with the shipped numbers (ceiling 1.15, half-life 4 ticks, floor
    /// 0.12, protected from priority 4). A cue alone plays at full gain and the load is 1.0; 4 ticks later (the
    /// half-life) the load is 0.5 and the next cue gets what is left, 0.65; on the same tick there is no room and
    /// the cue plays at the floor 0.12; a large explosion (priority 5) at that moment is not turned down at all;
    /// after a long pause a cue is at full gain again; `reset` forgets the load, and so does a tick that goes back.
    #[test]
    fn the_load_limiter_fades_with_its_half_life() {
        let (fx, mut sound) = setup();
        assert_eq!(
            (
                sound.max_load_gain,
                sound.min_cue_scale,
                sound.protected_priority
            ),
            (1.15, 0.12, 4)
        );
        let mut audio = all_names_audio("load_fade");
        let l = listener(30.0);
        audio.set_listener(l);
        let mut cues = Vec::new();
        let mut play = |sound: &mut FxSound, ev: FxEvent| -> f32 {
            sound.plan_events(
                &fx,
                &[ev],
                &l,
                &audio.spatial_params(),
                |n| audio.has_sound(n),
                &mut cues,
            );
            assert_eq!(cues.len(), 1);
            sound.start_cues(&mut audio, &cues)
        };
        let at = [12.0, 12.0];
        let (cannon, rocket, shell) = (weapon("cannon"), weapon("rocket"), weapon("battery_shell"));
        assert_eq!(play(&mut sound, fire_at(cannon, at, 0)), 1.0);
        let half = play(&mut sound, fire_at(rocket, at, 4));
        assert!((half - 0.65).abs() < 1e-3, "{half}");
        let none = play(&mut sound, fire_at(shell, at, 4));
        assert!((none - 0.12).abs() < 1e-3, "no room: the floor, {none}");
        let big = play(&mut sound, death_at(8.0, true, at, 4));
        assert_eq!(big, 1.0, "a large explosion is not turned down by the load");
        assert_eq!(play(&mut sound, fire_at(cannon, at, 400)), 1.0);
        sound.reset();
        assert_eq!(play(&mut sound, fire_at(rocket, at, 0)), 1.0);
        // The sim goes back without `reset` (a restart): the load of the later ticks is forgotten.
        assert_eq!(play(&mut sound, fire_at(cannon, at, 500)), 1.0);
        assert!((play(&mut sound, fire_at(rocket, at, 500)) - 0.15).abs() < 1e-3);
        assert_eq!(
            play(&mut sound, fire_at(shell, at, 3)),
            1.0,
            "tick went back: empty load"
        );
    }

    /// WP11.3c: a mapped original is left alone when the load is full, and does not add to the load. A frame of
    /// bank sounds fills the load; a frame with only the original (`explosion.large`, mapped in the fixture) then
    /// plays at gain 1.0 and the load is the same after it as before.
    #[test]
    fn a_mapped_original_is_left_alone_when_the_load_is_full() {
        let (mut fx, mut sound) = setup();
        let mut audio = audio_with_one_original("original_full");
        loud_events(&mut fx);
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        assert_eq!(trace.len(), 3);
        let full = sound.load;
        assert!(
            full >= sound.max_load_gain - 1e-3,
            "the load is full: {full}"
        );
        fx.push_events(&[death_at(8.0, true, [12.0, 12.0], 1)]);
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 2, listener(30.0));
        assert_eq!(trace.len(), 1);
        assert_eq!(
            (trace[0].name.as_str(), trace[0].gain),
            ("explosion.large", 1.0)
        );
        // Only the fade of one tick has acted on the load; the original added nothing.
        assert!(sound.load <= full + 1e-6, "{} after {full}", sound.load);
    }

    fn shipped_bank() -> sf_audio::Bank {
        sf_audio::Bank::load(&assets().join("audio/bank.ron")).unwrap()
    }

    /// The 16-bit samples of a generated file (a 44-byte header, mono).
    fn wav_samples(file: &str) -> Vec<i16> {
        let b = std::fs::read(assets().join(file)).unwrap();
        assert_eq!(&b[36..40], b"data", "{file}");
        b[44..]
            .chunks(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect()
    }

    #[test]
    fn every_fight_event_has_a_non_silent_cc0_sound_in_the_shipped_bank() {
        let bank = shipped_bank();
        // The literal list is the event list of effects.ron (plus the large explosion).
        let mut listed: Vec<&str> = FIGHT_FILES.iter().map(|(e, _)| *e).collect();
        let mut named: Vec<&str> = NAMES.to_vec();
        named.push("explosion.large");
        listed.sort_unstable();
        named.sort_unstable();
        assert_eq!(listed, named);
        for (event, file) in FIGHT_FILES {
            let def = bank
                .get(event)
                .unwrap_or_else(|| panic!("{event} has no bank entry"));
            assert_eq!(def.file, file, "{event}");
            assert_eq!(def.category, sf_audio::Category::Sfx, "{event}");
            assert!(
                def.volume > 0.0 && def.volume <= 1.0,
                "{event} volume {}",
                def.volume
            );
            let samples = wav_samples(file);
            assert!(samples.iter().any(|s| s.abs() > 10_000), "{file} is silent");
        }
        // And the game's own path: each event is a sound for the audio system and plays at full gain x volume.
        let mut audio = tracing_audio(&assets());
        for (event, _) in FIGHT_FILES {
            assert!(audio.has_sound(event), "{event}");
            audio.set_listener(listener(30.0));
            audio.play_at(event, [12.0, 0.0, 12.0]);
        }
        let trace = audio.take_trace();
        assert_eq!(trace.len(), 18);
        for (t, (event, _)) in trace.iter().zip(FIGHT_FILES) {
            assert_eq!(t.name, event);
            assert_eq!(t.gain, bank.get(event).unwrap().volume, "{event}");
        }
        assert_eq!(audio.stats().unknown, 0);
    }

    /// Plays `frames` (events per tick, 20 ticks a second) through the planner and the audio system and mixes the
    /// traced playbacks, each file times its traced gain, at sample accuracy. Returns the peak of the sum as a
    /// share of full scale. Pan is ignored: with the player's pan law the louder channel is never above the
    /// centre gain, so this is an upper bound; pitch variation and the voice limits are ignored too.
    fn mixed_peak(frames: &[Vec<FxEvent>]) -> f32 {
        mixed_peak_limited(frames, None)
    }

    /// [`mixed_peak`] with the frame limiter set to `limit` (`None`: the shipped `max_summed_gain`).
    fn mixed_peak_limited(frames: &[Vec<FxEvent>], limit: Option<f32>) -> f32 {
        fight_mix(frames, limit)
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()))
    }

    /// The mixed fight of [`mixed_peak_limited`] itself, as samples (share of full scale).
    fn fight_mix(frames: &[Vec<FxEvent>], limit: Option<f32>) -> Vec<f32> {
        fight_mix_with(frames, limit, limit)
    }

    /// [`fight_mix`] with the two parts of the limiter set apart: the per-frame sum (`frame`) and the load over
    /// time (`load`); `None` is the shipped number, `Some(f32::MAX)` switches that part off.
    fn fight_mix_with(frames: &[Vec<FxEvent>], frame: Option<f32>, load: Option<f32>) -> Vec<f32> {
        fight_run(frames, frame, load).mix
    }

    /// What [`fight_run`] returns: the mixed samples and, for every cue that played, (sim tick, sound, the share
    /// of its own gain it played at).
    struct FightRun {
        mix: Vec<f32>,
        scales: Vec<(u64, String, f32)>,
    }

    fn fight_run(frames: &[Vec<FxEvent>], frame: Option<f32>, load: Option<f32>) -> FightRun {
        let (fx, mut sound) = setup();
        if let Some(frame) = frame {
            sound.max_summed_gain = frame;
        }
        if let Some(load) = load {
            sound.max_load_gain = load;
        }
        let mut audio = tracing_audio(&assets());
        let l = listener(30.0);
        audio.set_listener(l);
        let per_tick = 22_050 / 20;
        let mut mix = vec![0.0f32; frames.len() * per_tick + 3 * 22_050];
        let mut cues = Vec::new();
        let mut scales = Vec::new();
        let mut cache: std::collections::BTreeMap<String, Vec<i16>> = Default::default();
        for (f, events) in frames.iter().enumerate() {
            sound.plan_events(
                &fx,
                events,
                &l,
                &audio.spatial_params(),
                |n| audio.has_sound(n),
                &mut cues,
            );
            let own: Vec<f32> = cues.iter().map(|c| audio.gain_at(c.sound, c.pos)).collect();
            sound.start_cues(&mut audio, &cues);
            for (t, own) in audio.take_trace().into_iter().zip(own) {
                scales.push((f as u64, t.name.clone(), t.gain / own));
                // The file the trace says was picked (a sound with variants plays one of several).
                let samples = cache
                    .entry(t.file.clone())
                    .or_insert_with(|| wav_samples(&t.file));
                for (i, s) in samples.iter().enumerate() {
                    mix[f * per_tick + i] += f32::from(*s) / 32_768.0 * t.gain;
                }
            }
        }
        FightRun { mix, scales }
    }

    /// The samples of `mix` from 2 s on to the end of the fight (200 ticks, 10 s): the steady state, without the
    /// onset in which the first shots meet an empty load.
    fn steady(mix: &[f32]) -> &[f32] {
        &mix[2 * 22_050..200 * (22_050 / 20)]
    }

    /// Root mean square of `x`, over the samples above a thousandth of full scale (the sound, not its silence).
    fn rms_of_sound(x: &[f32]) -> f32 {
        let on: Vec<f32> = x.iter().copied().filter(|v| v.abs() > 0.001).collect();
        (on.iter().map(|v| v * v).sum::<f32>() / on.len().max(1) as f32).sqrt()
    }

    /// A voice line's RMS must be at least this share of the steady-state RMS of the 20-tank fight ([`steady`]:
    /// from 2 s on, so the onset does not count), for the unit voices of both sides (joe and cori) and, in
    /// `the_announcements_are_heard_over_a_fight`, for the announcements. Half is -6 dB, as in WP11.2b. WP11.3c
    /// raised the voice bank volumes from 0.35 to 0.95 so this holds with the louder fight (measured below).
    const VOICE_OVER_FIGHT_MIN: f32 = 0.5;

    /// WP11.2b: the unit voices at the default settings (voice volume 1.0, effects 1.0) are clearly heard
    /// over the 20-tank fight, and not louder than the loudest single fight sound. Each of the nine lines is
    /// played through the game's own path (`AudioSystem::play_as(.., Voice)`, the call of `unit_voice`) and its
    /// file scaled by the traced gain. Heard: the voice's loudness (RMS while it sounds) is at least half (-6 dB) that of the
    /// whole fight mix, and above the loudest fight sound's own RMS. Not louder: its peak is at most the peak
    /// of the loudest fight sound alone at the focus.
    #[test]
    fn the_unit_voices_are_heard_over_a_fight_and_not_louder_than_its_loudest_sound() {
        let cfg = AudioConfig::embedded();
        assert_eq!(cfg.mix.voice_volume, Some(1.0));
        assert_eq!(cfg.mix.sfx_volume, 1.0);
        let bank = shipped_bank();
        let fight = fight_mix(&tank_fight(), None);
        let fight_rms = rms_of_sound(steady(&fight));
        let (mut loudest_peak, mut loudest_rms, mut loudest) = (0.0f32, 0.0f32, "");
        for (name, ev) in every_fight_event([12.0, 12.0], 0) {
            let alone = fight_mix(&[vec![ev]], None);
            let peak = alone.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if peak > loudest_peak {
                (loudest_peak, loudest_rms, loudest) = (peak, rms_of_sound(&alone), name);
            }
        }
        let mut audio = tracing_audio(&assets());
        // WP11.2d: both sides, every line of each: the Meridian voice (joe) and the Veyran voice (cori).
        let events = [
            ("unit.select", 9),
            ("unit.move", 3),
            ("unit.attack", 3),
            ("unit.select.veyran", 9),
            ("unit.move.veyran", 3),
            ("unit.attack.veyran", 3),
        ];
        for (event, lines) in events {
            let def = bank.get(event).unwrap();
            assert_eq!(def.category, sf_audio::Category::Voice, "{event}");
            assert_eq!(def.files().count(), lines, "{event}");
            let mut heard = std::collections::BTreeSet::new();
            for _ in 0..120 {
                audio.play_as(event, sf_audio::Category::Voice);
                let t = audio.take_trace().pop().unwrap();
                let voice: Vec<f32> = wav_samples(&t.file)
                    .iter()
                    .map(|s| f32::from(*s) / 32_768.0 * t.gain)
                    .collect();
                let peak = voice.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                let rms = rms_of_sound(&voice);
                if heard.insert(t.file.clone()) {
                    println!(
                        "WP11.2b: {} peak {peak:.3} rms {rms:.3}; fight mix rms {fight_rms:.3}, loudest fight sound {loudest} peak {loudest_peak:.3} rms {loudest_rms:.3}",
                        t.file
                    );
                }
                assert!(
                    peak <= loudest_peak,
                    "{}: peak {peak} above {loudest} {loudest_peak}",
                    t.file
                );
                assert!(
                    rms >= fight_rms * VOICE_OVER_FIGHT_MIN,
                    "{}: rms {rms} below {VOICE_OVER_FIGHT_MIN} of the fight's {fight_rms}",
                    t.file
                );
            }
            assert_eq!(heard.len(), lines, "{event}: {heard:?}");
        }
    }

    /// WP11.3c (A3): the 19 announcements of the shipped bank, through the game's own path
    /// (`AudioSystem::play_as(.., Voice)`), are as loud as the unit voices: each line's RMS is at least
    /// [`VOICE_OVER_FIGHT_MIN`] of the steady-state RMS of the 20-tank fight, its peak is no higher than the
    /// loudest single fight sound's, and every one has the volume 0.95 of the unit voices (pinned).
    #[test]
    fn the_announcements_are_heard_over_a_fight() {
        let bank_text = std::fs::read_to_string(assets().join("audio/bank.ron")).unwrap();
        let names: Vec<&str> = bank_text
            .split('"')
            // `announce.refused` is a tone, not a spoken line: it has its own, lower volume (WP11.2e,
            // pinned by `announce::tests`).
            .filter(|t| t.starts_with("announce.") && *t != "announce.refused")
            .collect();
        assert_eq!(names.len(), 19, "{names:?}");
        let bank = shipped_bank();
        let fight_rms = rms_of_sound(steady(&fight_mix(&tank_fight(), None)));
        let mut loudest_peak = 0.0f32;
        for (_, ev) in every_fight_event([12.0, 12.0], 0) {
            loudest_peak = loudest_peak.max(peak_of(&fight_mix(&[vec![ev]], None)));
        }
        let mut audio = tracing_audio(&assets());
        let mut quietest = f32::MAX;
        for name in names {
            assert_eq!(bank.get(name).unwrap().volume, 0.95, "{name}");
            audio.play_as(name, sf_audio::Category::Voice);
            let t = audio.take_trace().pop().unwrap();
            let line: Vec<f32> = wav_samples(&t.file)
                .iter()
                .map(|v| f32::from(*v) / 32_768.0 * t.gain)
                .collect();
            let (rms, peak) = (rms_of_sound(&line), peak_of(&line));
            quietest = quietest.min(rms);
            assert!(rms >= fight_rms * VOICE_OVER_FIGHT_MIN, "{name}: rms {rms}");
            assert!(peak <= loudest_peak, "{name}: peak {peak}");
        }
        println!(
            "WP11.3c: announcements: quietest rms {quietest:.3} against the fight's steady {fight_rms:.3}"
        );
    }

    /// 20 tanks in a cluster at the focus fire a volley every 30 ticks, staggered, each shell hits 4 ticks later;
    /// two medium and one large explosion on top and a few infantry deaths: ten seconds of the loudest ordinary fight.
    fn tank_fight() -> Vec<Vec<FxEvent>> {
        let cannon = weapon("cannon");
        (0..200u64)
            .map(|t| {
                let mut v = Vec::new();
                for i in 0..20u64 {
                    let p = [12.0 + (i % 5) as f32, 12.0 + (i / 5) as f32];
                    if t % 30 == i * 3 % 30 {
                        v.push(fire_at(cannon, p, t));
                    }
                    if t >= 4 && (t - 4) % 30 == i * 3 % 30 {
                        v.push(hit_at(cannon, true, false, [p[0] + 8.0, p[1]], t));
                    }
                }
                if t == 60 || t == 62 {
                    v.push(death_at(6.0, false, [20.0, 14.0], t));
                }
                if t == 100 {
                    v.push(death_at(8.0, true, [14.0, 14.0], t));
                }
                if t % 40 == 0 {
                    v.push(death_at(1.6, false, [18.0, 16.0], t));
                }
                v
            })
            .collect()
    }

    /// The steady-state RMS of the 20-tank fight (from 2 s on) on main before WP11.3c (commit 37002cf3: old files, bank
    /// volumes 0.125-0.35, the per-frame limiter at 1.2 only), measured with this same harness on that commit:
    /// whole fight RMS 0.105, steady 0.108, peak 0.466.
    const OLD_STEADY_RMS: f32 = 0.108;

    /// RMS of the combat tracks as a share of full scale, measured across all 5 committed combat
    /// Ogg Vorbis files (calibrated near 9,158 / 32,768 = 0.2795; each within 4 % and mean within 1.5 %).
    fn music_combat_rms() -> f32 {
        let pinned = 9_158.0 / 32_768.0;
        let files = [
            "audio/music/combat_01_steel_advance.ogg",
            "audio/music/combat_02_breakthrough.ogg",
            "audio/music/combat_03_siege_line.ogg",
            "audio/music/combat_04_flank_maneuver.ogg",
            "audio/music/combat_05_iron_front.ogg",
        ];
        let mut sum = 0.0f32;
        for file in files {
            let (rate, samples) = sf_audio::decode_mono(&assets().join(file)).unwrap();
            assert_eq!(rate, 44_100, "{file}");
            let sq: f64 = samples.iter().map(|v| f64::from(*v) * f64::from(*v)).sum();
            let rms = (sq / samples.len() as f64).sqrt() as f32;
            assert!(
                (rms / pinned - 1.0).abs() < 0.04,
                "{file} rms {rms}, pinned {pinned}"
            );
            sum += rms;
        }
        let avg = sum / files.len() as f32;
        assert!(
            (avg / pinned - 1.0).abs() < 0.015,
            "combat avg rms {avg}, pinned {pinned}"
        );
        avg
    }

    /// The shipped music at the default settings: its RMS as a share of full scale.
    fn music_rms_at_default_settings() -> f32 {
        let cfg = AudioConfig::embedded();
        assert_eq!(cfg.mix.music_volume, 0.6);
        assert_eq!(cfg.mix.sfx_volume, 1.0);
        assert_eq!(cfg.mix.master_volume, 1.0);
        let bank = shipped_bank();
        for name in [
            "music.combat.01",
            "music.combat.02",
            "music.combat.03",
            "music.combat.04",
            "music.combat.05",
        ] {
            let combat = bank.get(name).unwrap();
            assert_eq!(combat.volume, 1.0, "{name}");
            assert_eq!(combat.category, sf_audio::Category::Music, "{name}");
        }
        music_combat_rms() * cfg.mix.music_volume
    }

    fn peak_of(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    /// `x` through the production master limiter with the shipped numbers (`audio.ron` `limiter`).
    fn master_limited(x: &[f32]) -> Vec<f32> {
        let mut y = x.to_vec();
        sf_audio::limit_samples(&mut y, 22_050, AudioConfig::embedded().limiter);
        y
    }

    /// The loudness rule of the fight against the music (WP11.3c, restates the peak rule of WP11.3b/11.4b, which
    /// was fight peak <= 0.5 against a music peak of 0.531 and left no room for a louder fight). Measured on the
    /// steady state of the 20-tank fight (from 2 s on; the onset, in which the first shots meet an empty load,
    /// is left out because it hid the quiet of the steady state in the first version of this rule), after the
    /// master limiter. The combat music at the default settings has an RMS of 0.168 (the file's 9,158 of
    /// 32,768, bank volume 1.0, `music_volume` 0.6). The rule: the fight's steady RMS is **at least twice
    /// what it was before WP11.3c** (0.108, so a dense fight is clearly louder, not quieter) and **at most
    /// 1.8 times the music's** (the fight may be louder than the music, by 5 dB at most). The music side is
    /// guarded by the pins in [`music_rms_at_default_settings`] and in `sf_music_gen`.
    #[test]
    fn a_20_tank_fight_is_at_most_1_8_times_the_music() {
        let music_rms = music_rms_at_default_settings();
        let run = fight_run(&tank_fight(), None, None);
        let raw = rms_of_sound(steady(&run.mix));
        let limited = master_limited(&run.mix);
        let rms = rms_of_sound(steady(&limited));
        println!(
            "WP11.3c: 20-tank fight steady rms {rms:.3} after the master limiter ({raw:.3} before), whole {:.3}, peak {:.3} ({:.3} before); old steady {OLD_STEADY_RMS}, music {music_rms:.3}; fight/old {:.2}, fight/music {:.2}",
            rms_of_sound(&limited),
            peak_of(&limited),
            peak_of(&run.mix),
            rms / OLD_STEADY_RMS,
            rms / music_rms
        );
        assert!(
            rms >= 2.0 * OLD_STEADY_RMS,
            "the dense fight is not clearly louder than before: {rms}"
        );
        assert!(
            rms <= 1.8 * music_rms,
            "fight rms {rms} above 1.8 times the music's {music_rms}"
        );
        assert!(peak_of(&limited) <= 0.95 + 1e-5, "{}", peak_of(&limited));
    }

    /// WP11.3c, the core of the WP: the cue limiter must not make a dense fight quieter than before (the first
    /// version did: a saturated load freed 0.109 of gain a tick, cannon fire played at 0.10 of its volume, a hit at 0.05,
    /// the large explosion at 0.04). Measured from tick 40 of the 20-tank fight (`tank_fight`), the share of
    /// its own gain each cue played at: cannon fire 0.30 (was 0.10), cannon hit 0.20 (was 0.054), the large
    /// explosion 1.0 (a death is protected, was 0.04), the floor `min_cue_scale` 0.12 is never undercut; a lone
    /// shot and its hit 4 ticks later (the first version ducked it from 0.85 to 0.40) keeps 0.79 of it.
    #[test]
    fn the_cue_limiter_keeps_every_cue_audible_in_a_dense_fight() {
        let run = fight_run(&tank_fight(), None, None);
        let mean = |name: &str| {
            let v: Vec<f32> = run
                .scales
                .iter()
                .filter(|(t, n, _)| *t >= 40 && n == name)
                .map(|(_, _, s)| *s)
                .collect();
            assert!(!v.is_empty(), "{name}: no cues");
            let min = v.iter().cloned().fold(9.0f32, f32::min);
            (v.iter().sum::<f32>() / v.len() as f32, min, v.len())
        };
        let (fire, fire_min, nf) = mean("weapon.fire.cannon");
        let (hit, hit_min, nh) = mean("impact.cannon");
        println!(
            "WP11.3c: dense fight, share of own gain from tick 40: cannon fire mean {fire:.3} min {fire_min:.3} ({nf} cues), cannon hit mean {hit:.3} min {hit_min:.3} ({nh} cues)"
        );
        assert!(fire >= 0.25, "{fire}");
        assert!(hit >= 0.15, "{hit}");
        let floor = AudioConfig::embedded().positional.min_cue_scale;
        assert!(fire_min >= floor - 1e-4 && hit_min >= floor - 1e-4);
        // A high-priority sound in a full fight: the large explosion at tick 100 plays at its full gain, and so
        // do the medium ones and the infantry deaths.
        for name in [
            "explosion.large",
            "explosion.medium",
            "unit.destroyed.infantry",
        ] {
            let (m, lo, n) = mean(name);
            println!("WP11.3c: {name}: mean {m:.3} min {lo:.3} ({n} cues)");
            assert!(lo >= 0.999, "{name} turned down to {lo}");
        }
        // A lone shot and its hit.
        let lone = fight_run(
            &[
                vec![fire_at(weapon("cannon"), [12.0, 12.0], 0)],
                vec![],
                vec![],
                vec![],
                vec![hit_at(weapon("cannon"), true, true, [20.0, 12.0], 4)],
            ],
            None,
            None,
        );
        println!("WP11.3c: lone shot and hit: {:?}", lone.scales);
        assert_eq!(lone.scales.len(), 2);
        assert!(lone.scales[0].2 >= 0.999);
        assert!(
            lone.scales[1].2 >= 0.75,
            "the hit is ducked by its own shot: {}",
            lone.scales[1].2
        );
        // And it is louder than the first version's model (a half-life of 6 and a ceiling of 1.0 with no
        // floor): that setting is not reachable any more, so this is pinned by the numbers above.
    }

    /// The combat music (loudest 13 s window by RMS, at its bank volume times the music volume) and two unit
    /// voice lines (at their bank volume, at 5 s and 8 s) mixed with the fight, at sample accuracy.
    fn fight_music_and_voice(fight: &[f32]) -> Vec<f32> {
        let cfg = AudioConfig::embedded();
        let bank = shipped_bank();
        let (rate, stereo_folded) =
            sf_audio::decode_mono(&assets().join("audio/music/combat_01_steel_advance.ogg"))
                .unwrap();
        assert_eq!(rate, 44_100);
        // 2:1 box downsample from 44,100 Hz to match the 22,050 Hz fight harness.
        let music: Vec<f32> = stereo_folded
            .chunks_exact(2)
            .map(|c| 0.5 * (c[0] + c[1]))
            .collect();
        let n = fight.len();
        let gain = bank.get("music.combat.01").unwrap().volume * cfg.mix.music_volume;
        let energy: Vec<f64> = music.iter().map(|v| f64::from(*v).powi(2)).collect();
        let (mut best, mut best_at) = (0.0f64, 0usize);
        for start in (0..music.len() - n).step_by(22_050) {
            let e: f64 = energy[start..start + n].iter().sum();
            if e > best {
                (best, best_at) = (e, start);
            }
        }
        let mut mix: Vec<f32> = fight
            .iter()
            .zip(&music[best_at..best_at + n])
            .map(|(f, m)| f + m * gain)
            .collect();
        let voice = bank.get("unit.attack").unwrap();
        for at in [5 * 22_050, 8 * 22_050] {
            for (i, v) in wav_samples("audio/voice/unit_attack_engaging.wav")
                .iter()
                .enumerate()
            {
                mix[at + i] += f32::from(*v) / 32_768.0 * voice.volume;
            }
        }
        mix
    }

    /// WP11.3c (A6): one howitzer peaks at 0.793, the combat music at 0.53, a voice at 0.7: summed they clip, and
    /// kira and the sound device do not limit. The sum of the 20-tank fight, the loudest 13 s of the combat music
    /// at the default volume and two voice lines is counted for samples above full scale before and after the
    /// master limiter (`sf_audio::limit_samples`, the effect the output runs, numbers from `audio.ron`).
    #[test]
    fn fight_music_and_voice_together_clip_without_the_master_limiter_and_not_with_it() {
        let run = fight_run(&tank_fight(), None, None);
        let mix = fight_music_and_voice(&run.mix);
        let clipped = mix.iter().filter(|v| v.abs() > 1.0).count();
        let limited = master_limited(&mix);
        let clipped_after = limited.iter().filter(|v| v.abs() > 1.0).count();
        let ceiling = AudioConfig::embedded().limiter.ceiling;
        println!(
            "WP11.3c: fight + music + voice: peak {:.3}, {clipped} of {} samples above full scale; after the master limiter peak {:.3}, {clipped_after} above",
            peak_of(&mix),
            mix.len(),
            peak_of(&limited)
        );
        assert!(
            clipped > 1_000,
            "without the limiter the sum clips: {clipped}"
        );
        // The numbers this measurement printed when updated for `combat_01_steel_advance.ogg` (`audio.md` 3c).
        assert!((peak_of(&mix) - 1.862).abs() < 0.01, "{}", peak_of(&mix));
        assert!((1_480..=1_600).contains(&clipped), "{clipped}");
        assert_eq!(clipped_after, 0);
        assert!(peak_of(&limited) <= ceiling + 1e-5, "{}", peak_of(&limited));
        // The limiter does not mute: the limited sum keeps most of its loudness.
        assert!(rms_of_sound(&limited) >= 0.7 * rms_of_sound(&mix));
    }

    /// One event of every fight kind at `p`, with the event name the game gives it (checked against
    /// `FxPlayer::sound_name`, the function the game uses).
    fn every_fight_event(p: [f32; 2], tick: u64) -> Vec<(&'static str, FxEvent)> {
        let w = weapon;
        let at = |e: FxEvent| FxEvent { tick, ..e };
        let all = vec![
            ("weapon.fire.bullet", fire_at(w("rifle"), p, 0)),
            ("weapon.fire.precision", fire_at(w("long_rifle"), p, 0)),
            ("weapon.fire.cannon", fire_at(w("cannon"), p, 0)),
            ("weapon.fire.rocket", fire_at(w("rocket"), p, 0)),
            ("weapon.fire.shell", fire_at(w("battery_shell"), p, 0)),
            ("weapon.fire.howitzer", fire_at(w("howitzer"), p, 0)),
            ("weapon.fire.demolition", fire_at(w("satchel_charge"), p, 0)),
            ("impact.bullet", hit_at(w("rifle"), true, false, p, 0)),
            (
                "impact.precision",
                hit_at(w("long_rifle"), true, false, p, 0),
            ),
            ("impact.cannon", hit_at(w("cannon"), true, true, p, 0)),
            ("impact.rocket", hit_at(w("rocket"), true, true, p, 0)),
            ("impact.shell", hit_at(w("battery_shell"), true, true, p, 0)),
            (
                "impact.demolition",
                hit_at(w("satchel_charge"), true, true, p, 0),
            ),
            ("impact.miss", hit_at(w("rifle"), false, false, p, 0)),
            ("unit.destroyed.infantry", death_at(1.6, false, p, 0)),
            ("explosion.small", death_at(4.8, false, p, 0)),
            ("explosion.medium", death_at(6.0, false, p, 0)),
            ("explosion.large", death_at(8.0, true, p, 0)),
        ];
        let fx = FxPlayer::embedded();
        all.into_iter()
            .map(|(name, e)| {
                let e = at(e);
                assert_eq!(fx.sound_name(&e), Some(name), "{name}");
                (name, e)
            })
            .collect()
    }

    /// Each of the 18 events alone at the focus: powerful (a single sound peaks at 0.35 of full scale or more;
    /// before WP11.3c the loudest peaked at 0.278) and under the ceiling of one frame (0.79 x the limit).
    #[test]
    fn every_fight_event_alone_is_audible_and_modest() {
        for (name, ev) in every_fight_event([12.0, 12.0], 0) {
            let peak = mixed_peak(&[vec![ev]]);
            println!("WP11.3b: {name} alone peaks at {peak:.3}");
            assert!((0.35..=0.8).contains(&peak), "{name}: {peak}");
        }
    }

    /// 20 tanks fire on the same tick and 20 shells land four ticks later, repeated every 30 ticks for 10 s, through
    /// the real planner (merge, `max_per_batch`, spacing).
    #[test]
    fn a_simultaneous_volley_of_20_tanks_is_not_louder_than_the_music() {
        let cannon = weapon("cannon");
        let frames: Vec<Vec<FxEvent>> = (0..200u64)
            .map(|t| {
                let mut v = Vec::new();
                for i in 0..20u64 {
                    let p = [12.0 + (i % 5) as f32, 12.0 + (i / 5) as f32];
                    if t % 30 == 0 {
                        v.push(fire_at(cannon, p, t));
                    }
                    if t % 30 == 4 {
                        v.push(hit_at(cannon, true, false, [p[0] + 8.0, p[1]], t));
                    }
                }
                v
            })
            .collect();
        let run = fight_run(&frames, None, None);
        let limited = master_limited(&run.mix);
        let rms = rms_of_sound(steady(&limited));
        println!(
            "WP11.3c: simultaneous 20-tank volley: peak {:.3} ({:.3} after the master limiter), steady rms {rms:.3}",
            peak_of(&run.mix),
            peak_of(&limited)
        );
        assert!(peak_of(&limited) <= 0.95 + 1e-5);
        assert!(peak_of(&limited) >= 0.5);
        // The artificial worst case (all 20 on one tick, over and over) sounds more of the time than the staggered
        // fight: its steady RMS may be up to 2.2 times the music's.
        assert!(rms <= music_rms_at_default_settings() * 2.2, "rms {rms}");
    }

    /// Peak of `names` fired together on the same tick at the focus, repeated four times.
    fn together_peak(names: &[&str]) -> f32 {
        together_peak_limited(names, None)
    }

    fn together_peak_limited(names: &[&str], limit: Option<f32>) -> f32 {
        let frames: Vec<Vec<FxEvent>> = (0..40u64)
            .map(|t| {
                if t % 10 == 0 {
                    every_fight_event([12.0, 12.0], t)
                        .into_iter()
                        .filter(|(n, _)| names.contains(n))
                        .map(|(_, e)| e)
                        .collect()
                } else {
                    Vec::new()
                }
            })
            .collect();
        mixed_peak_limited(&frames, limit)
    }

    const EIGHT: [&str; 8] = [
        "weapon.fire.cannon",
        "impact.cannon",
        "weapon.fire.rocket",
        "impact.rocket",
        "weapon.fire.howitzer",
        "impact.shell",
        "explosion.medium",
        "explosion.large",
    ];

    /// A heavy moment: four kinds on one tick at one spot (a cannon shot and its hit, a rocket, a medium
    /// explosion), eight kinds and all 18, repeated four times 10 ticks apart, stay under full scale with the
    /// shipped limiter; with the limiter out of the way they clip (the cause).
    #[test]
    fn a_heavy_moment_does_not_clip() {
        let four = [
            "weapon.fire.cannon",
            "impact.cannon",
            "weapon.fire.rocket",
            "explosion.medium",
        ];
        let all: Vec<&str> = FIGHT_FILES.iter().map(|(e, _)| *e).collect();
        let (p4, p8, p18) = (
            together_peak(&four),
            together_peak(&EIGHT),
            together_peak(&all),
        );
        println!("limiter: four kinds {p4:.3}, eight kinds {p8:.3}, all 18 kinds {p18:.3}");
        // Measured 18-11-2026 (the cue limiters of WP11.3c; they were 0.485, 0.582 and 0.384 before it).
        for (got, want) in [(p4, 0.719), (p8, 0.703), (p18, 0.627)] {
            assert!((got - want).abs() < 0.01, "{got} against {want}");
        }
        let (f4, f8, f18) = (
            together_peak_limited(&four, Some(f32::MAX)),
            together_peak_limited(&EIGHT, Some(f32::MAX)),
            together_peak_limited(&all, Some(f32::MAX)),
        );
        println!("limiter off: four {f4:.3}, eight {f8:.3}, all 18 {f18:.3}");
        for (got, want) in [(f4, 2.505), (f8, 4.654), (f18, 7.928)] {
            assert!((got - want).abs() < 0.02, "{got} against {want}");
        }
    }

    /// Three bank sounds at volume 1.0 at the focus: the frame sums to 3.0 at the listener's centre.
    fn loud_events(fx: &mut FxPlayer) {
        let at = [12.0, 12.0];
        fx.push_events(&[
            fire_at(weapon("cannon"), at, 0),
            fire_at(weapon("rocket"), at, 0),
            fire_at(weapon("battery_shell"), at, 0),
        ]);
    }

    /// The wiring: a loud frame through `play_frame` (what the runner calls), not through `start_cues`,
    /// plays at the limit. The system under test has no original sounds.
    #[test]
    fn play_frame_turns_a_loud_frame_down_to_the_limit() {
        let (mut fx, mut sound) = setup();
        // This test is about the per-frame bound; the load limit is switched off (it has its own tests).
        sound.max_load_gain = f32::MAX;
        let mut audio = all_names_audio("loud_frame");
        loud_events(&mut fx);
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        let sum: f32 = trace.iter().map(|t| t.gain).sum();
        println!(
            "limiter: {} cues through play_frame sum to {sum:.3}",
            trace.len()
        );
        assert_eq!(trace.len(), 3);
        assert!(
            (sum - sound.max_summed_gain).abs() < 1e-3,
            "summed gain {sum}"
        );
    }

    /// A scratch root whose bank holds every fight name (volume 1.0) and whose fixture "Red Alert" install,
    /// made here from our own encoder (no real file), maps `explosion.large` to a sound: with the original
    /// audio on, that event plays as an original.
    fn audio_with_one_original(tag: &str) -> Traced {
        use sf_audio::ra::RaAudioConfig;
        use sf_audio::ra::aud::{Compression, Pcm, encode};
        use sf_audio::ra::mix::{MixFormat, mix_id, write_mix};
        let root = all_names_root(tag);
        let d = &root.0;
        std::fs::write(
            d.join("audio/ra_mapping.ron"),
            r#"(sounds: {"explosion.large": "FIX.AUD"})"#,
        )
        .unwrap();
        let pcm = Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: (0..2000).map(|i| ((i % 50) * 400 - 10000) as i16).collect(),
        };
        let mix = write_mix(
            &[(mix_id("FIX.AUD"), &encode(&pcm, Compression::Ima))],
            MixFormat::Plain,
        );
        let install = d.join("fixture_install");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("SOUNDS.MIX"), mix).unwrap();
        let mut audio = tracing_audio(d);
        audio.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        for _ in 0..500 {
            audio.update();
            if audio.original_audio_status() != sf_audio::RaStatus::Loading {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            audio.original_audio_status(),
            sf_audio::RaStatus::Ready { mapped: 1 }
        );
        Traced { audio, _root: root }
    }

    /// WP11.2d: with a mapped Red Alert original for `unit.select`, a Veyran unit speaks the original too, through a real
    /// `AudioSystem` (`VoiceOut::original` -> `is_original`); `unit.move` has no original, so the Veyran voice plays its own
    /// bank event there.
    #[test]
    fn a_mapped_original_speaks_for_a_veyran_unit_too() {
        use sf_audio::ra::RaAudioConfig;
        use sf_audio::ra::aud::{Compression, Pcm, encode};
        use sf_audio::ra::mix::{MixFormat, mix_id, write_mix};
        let root = root_with(
            "ra_veyran",
            &[
                "unit.select",
                "unit.select.veyran",
                "unit.move",
                "unit.move.veyran",
            ],
        );
        let d = &root.0;
        std::fs::write(
            d.join("audio/ra_mapping.ron"),
            r#"(sounds: {"unit.select": "FIX.AUD"})"#,
        )
        .unwrap();
        let pcm = Pcm {
            sample_rate: 22050,
            channels: 1,
            samples: (0..2000).map(|i| ((i % 50) * 400 - 10000) as i16).collect(),
        };
        let mix = write_mix(
            &[(mix_id("FIX.AUD"), &encode(&pcm, Compression::Ima))],
            MixFormat::Plain,
        );
        let install = d.join("fixture_install");
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join("SOUNDS.MIX"), mix).unwrap();
        let mut audio = tracing_audio(d);
        audio.enable_original_audio(&RaAudioConfig {
            enabled: true,
            path: install.display().to_string(),
        });
        assert_eq!(
            settled_ra_status(&mut audio),
            sf_audio::RaStatus::Ready { mapped: 1 }
        );
        let mut voices = UnitVoices::new(AudioConfig::embedded().voices);
        assert!(voices.speak(UnitVoice::Select, Faction::Veyran, 10_000, &mut audio));
        assert!(voices.speak(UnitVoice::Move, Faction::Veyran, 20_000, &mut audio));
        let names: Vec<String> = audio.take_trace().into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["unit.select", "unit.move.veyran"]);
    }

    /// R4: a mapped original in a loud frame is neither counted in the sum nor turned down; the bank
    /// sounds still add up to the limit by themselves.
    #[test]
    fn a_mapped_original_is_not_counted_and_not_turned_down() {
        let (mut fx, mut sound) = setup();
        sound.max_load_gain = f32::MAX; // the per-frame bound is under test
        let mut audio = audio_with_one_original("original");
        assert!(audio.is_original("explosion.large") && !audio.is_original("weapon.fire.cannon"));
        loud_events(&mut fx);
        fx.push_events(&[death_at(8.0, true, [12.0, 12.0], 0)]);
        let (trace, _) = game_frame(&mut fx, &mut sound, &mut audio, 1, listener(30.0));
        assert_eq!(trace.len(), 4);
        let original: Vec<f32> = trace
            .iter()
            .filter(|t| t.name == "explosion.large")
            .map(|t| t.gain)
            .collect();
        let bank: f32 = trace
            .iter()
            .filter(|t| t.name != "explosion.large")
            .map(|t| t.gain)
            .sum();
        println!("limiter: original {original:?}, bank sounds sum {bank:.3}");
        assert_eq!(original, [1.0], "the original is not turned down");
        assert!(
            (bank - sound.max_summed_gain).abs() < 1e-3,
            "the original is not counted: bank sum {bank}"
        );
    }

    /// Through `start_cues`: a frame at the limit is untouched (factor 1), one above it is turned down to the limit.
    #[test]
    fn start_cues_turns_a_loud_frame_down_to_the_limit() {
        let (fx, mut sound) = setup();
        sound.max_load_gain = f32::MAX; // the per-frame bound is under test
        let mut audio = tracing_audio(&assets());
        let l = listener(30.0);
        audio.set_listener(l);
        let all: Vec<FxEvent> = every_fight_event([12.0, 12.0], 0)
            .into_iter()
            .map(|(_, e)| e)
            .collect();
        let mut cues = Vec::new();
        sound.plan_events(
            &fx,
            &all,
            &l,
            &audio.spatial_params(),
            |n| audio.has_sound(n),
            &mut cues,
        );
        let scale = sound.start_cues(&mut audio, &cues);
        let played: f32 = audio.take_trace().iter().map(|t| t.gain).sum();
        println!(
            "limiter: {} cues, factor {scale:.3}, summed gain {played:.3}",
            cues.len()
        );
        assert!(scale < 1.0);
        assert!((played - sound.max_summed_gain).abs() < 1e-3, "{played}");
        // One quiet cue is not touched.
        sound.reset();
        sound.plan_events(
            &fx,
            &all[..1],
            &l,
            &audio.spatial_params(),
            |n| audio.has_sound(n),
            &mut cues,
        );
        assert_eq!(sound.start_cues(&mut audio, &cues), 1.0);
    }

    // ---- the music mood (WP11.4) -------------------------------------------------------------------------

    #[test]
    fn the_weights_of_the_shipped_file_per_kind() {
        let w = AudioConfig::embedded().music.mood.weights;
        assert_eq!(mood_weight(&fire_at(1, [0.0; 2], 0).kind, &w), 1);
        assert_eq!(
            mood_weight(&hit_at(1, true, false, [0.0; 2], 0).kind, &w),
            1
        );
        assert_eq!(mood_weight(&death_at(4.0, false, [0.0; 2], 0).kind, &w), 3);
    }

    #[test]
    fn only_events_near_the_camera_focus_count() {
        let (_, mut sound) = setup();
        let cannon = weapon("cannon");
        // 80 m is the shipped radius: ten shots just inside count, ten just outside do not.
        let far: Vec<FxEvent> = (0..10)
            .map(|t| fire_at(cannon, [12.0 + 80.5, 12.0], t))
            .collect();
        assert_eq!(sound.mood_after(&far, [12.0, 12.0], 10), Mood::Calm);
        let near: Vec<FxEvent> = (0..10)
            .map(|t| fire_at(cannon, [12.0 + 79.5, 12.0], t))
            .collect();
        assert_eq!(sound.mood_after(&near, [12.0, 12.0], 10), Mood::Combat);
    }

    /// A scripted fight through the game's own path (events -> `FxPlayer::frame` -> `music_frame` ->
    /// `AudioSystem`): calm, a skirmish at ticks 100 to 160, calm again. The log lines are the evidence in the PR.
    #[test]
    fn a_scripted_fight_switches_the_music_with_hysteresis() {
        let root = root_with("mood_fight", &["calm_theme", "combat_theme"]);
        let mut cfg = AudioConfig::embedded();
        cfg.music.fallback.calm = vec!["calm_theme".into()];
        cfg.music.fallback.combat = vec!["combat_theme".into()];
        let mut audio = AudioSystem::silent(&root.0);
        audio.set_music_config(&cfg.music);
        audio.set_music_trace(true);
        let mut sound = FxSound::new(&cfg);
        let mut fx = FxPlayer::embedded();
        let cannon = weapon("cannon");
        let mut world = World::new(WorldConfig::new(1).with_map_size(8, 8)).unwrap();
        let mut log = Vec::new();
        for t in 0..800u64 {
            world.step();
            let mut ev = Vec::new();
            if (100..160).contains(&t) && t % 4 == 0 {
                ev.push(fire_at(cannon, [32.0, 12.0], t));
                ev.push(hit_at(cannon, true, false, [32.0, 12.0], t));
            }
            if t == 140 {
                ev.push(death_at(4.0, false, [30.0, 14.0], t));
            }
            if t == 120 {
                ev.push(fire_at(cannon, [2000.0, 2000.0], t)); // out of sight: not counted
            }
            fx.push_events(&ev);
            fx.frame(
                &SimSnapshot::capture(&world),
                &FlatGround::default(),
                &fx_frame(),
            );
            let now = world.tick().0;
            sound.music_frame(&fx, [12.0, 12.0], now, &mut audio);
            for tr in audio.take_music_trace() {
                log.push(format!(
                    "tick {now}: mood {} -> track {}",
                    tr.mood.name(),
                    tr.track
                ));
            }
            fx.clear_shown();
        }
        for l in &log {
            println!("{l}");
        }
        // Pinned: calm from the start; combat when the skirmish adds up to 6 (three volleys of shot plus hit,
        // ticks 100 to 108, shown at snapshot tick 109); calm 300 ticks after the last counted event (the
        // volley of tick 156; the far shot of tick 120 never counted). The skirmish itself, with 15 volleys
        // and a death, does not flip it back and forth.
        assert_eq!(
            log,
            [
                "tick 1: mood calm -> track calm_theme",
                "tick 109: mood combat -> track combat_theme",
                "tick 456: mood calm -> track calm_theme",
            ]
        );
    }

    // ---- the sound settings (WP11.5b) ----------------------------------------------------------

    use crate::settings::SoundSettings;
    use crate::unit_voice::{UnitVoice, UnitVoices};
    use sf_audio::{Category, RaStatus};
    use sf_data::units::Faction;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    /// Four different volumes: a slider wired to the wrong category gives another gain here.
    fn four_volumes() -> SoundSettings {
        SoundSettings {
            master: Some(90),
            music: Some(70),
            effects: Some(50),
            voices: Some(30),
            ..SoundSettings::default()
        }
    }

    #[test]
    fn each_slider_reaches_its_own_category_and_the_voices_are_not_the_effects() {
        let root = root_with("sliders", &["weapon.fire.cannon", "unit.move"]);
        let mut audio = tracing_audio(&root.0);
        let (_, warning, _) = start_audio_with(&root.0, None, &four_volumes(), &mut audio);
        assert_eq!(warning, None);
        assert!(near(audio.master_volume(), 0.9));
        assert!(near(audio.category_volume(Category::Music), 0.7));
        assert!(near(audio.category_volume(Category::Sfx), 0.5));
        assert!(near(audio.category_volume(Category::Voice), 0.3));
        // What the output would get: a shot at the effects' volume, a voice at the voices', both under
        // the master volume (the bank entries' own volume is 1.0).
        audio.play("weapon.fire.cannon");
        let mut voices = UnitVoices::new(AudioConfig::embedded().voices);
        assert!(voices.speak(UnitVoice::Move, Faction::Meridian, 10_000, &mut audio));
        let gains: Vec<(String, f32)> = audio
            .take_trace()
            .into_iter()
            .map(|t| (t.name, t.gain))
            .collect();
        assert_eq!(gains.len(), 2, "{gains:?}");
        assert_eq!(gains[0].0, "weapon.fire.cannon");
        assert!(near(gains[0].1, 0.5 * 0.9), "effects {gains:?}");
        assert_eq!(gains[1].0, "unit.move");
        assert!(near(gains[1].1, 0.3 * 0.9), "voices {gains:?}");
    }

    #[test]
    fn a_player_who_never_opened_the_page_hears_what_audio_ron_says() {
        // The shipped numbers: master 1, effects 1, music 0.6, voices 1 - what the game did before.
        let root = root_with("defaults", &["weapon.fire.cannon"]);
        let mut audio = tracing_audio(&root.0);
        let (_, _, base) = start_audio_with(&root.0, None, &SoundSettings::default(), &mut audio);
        assert_eq!(audio.master_volume(), 1.0);
        assert_eq!(audio.category_volume(Category::Sfx), 1.0);
        assert_eq!(audio.category_volume(Category::Music), 0.6);
        assert_eq!(audio.category_volume(Category::Voice), 1.0);
        assert_eq!(base, crate::settings::SoundBase::default());
        // An audio.ron on the disk with other numbers, and no voice volume (a file from before 11.5b):
        // those numbers, and the voices follow the effects.
        std::fs::create_dir_all(root.0.join("config")).unwrap();
        let text = sf_audio::config::EMBEDDED_CONFIG
            .replace("sfx_volume: 1.0", "sfx_volume: 0.5")
            .replace("music_volume: 0.6", "music_volume: 0.35");
        // Drop the two lines whole, whatever the line endings of the checkout are (CRLF on Windows).
        let text: String = text
            .lines()
            .filter(|l| !l.contains("voice_volume: Some") && !l.contains("master_volume: 1.0"))
            .flat_map(|l| [l, "\n"])
            .collect();
        assert!(!text.contains("voice_volume: Some") && !text.contains("master_volume: 1.0"));
        std::fs::write(root.0.join("config/audio.ron"), text).unwrap();
        let mut audio = tracing_audio(&root.0);
        let (_, warning, base) =
            start_audio_with(&root.0, None, &SoundSettings::default(), &mut audio);
        assert_eq!(warning, None, "an older audio.ron still reads");
        assert_eq!(audio.master_volume(), 1.0);
        assert_eq!(audio.category_volume(Category::Sfx), 0.5);
        assert_eq!(audio.category_volume(Category::Music), 0.35);
        assert_eq!(audio.category_volume(Category::Voice), 0.5);
        assert_eq!((base.effects, base.music, base.voices), (0.5, 0.35, 0.5));
        // The player's choice still wins over that file.
        let mut audio = tracing_audio(&root.0);
        start_audio_with(&root.0, None, &four_volumes(), &mut audio);
        assert!(near(audio.category_volume(Category::Sfx), 0.5));
        assert!(near(audio.category_volume(Category::Music), 0.7));
        assert!(near(audio.category_volume(Category::Voice), 0.3));
    }

    /// Lets the loader thread finish: the status after the Red Alert files were read (or not).
    fn settled_ra_status(audio: &mut AudioSystem) -> RaStatus {
        for _ in 0..500 {
            audio.update();
            if audio.original_audio_status() != RaStatus::Loading {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        audio.original_audio_status()
    }

    #[test]
    fn the_command_line_folder_wins_over_the_saved_switch_at_the_start() {
        let root = root_with("ra_cli", &["unit.move"]);
        let nothing = root.0.join("no_such_folder");
        let nothing = nothing.display().to_string();
        let saved_off = SoundSettings {
            ra_enabled: Some(false),
            ra_path: Some(nothing.clone()),
            ..SoundSettings::default()
        };
        // Saved off, no flag: off.
        let mut audio = tracing_audio(&root.0);
        start_audio_with(&root.0, None, &saved_off, &mut audio);
        assert_eq!(audio.original_audio_status(), RaStatus::Off);
        // Saved off, with the flag: reading that folder.
        let mut audio = tracing_audio(&root.0);
        start_audio_with(&root.0, Some(nothing.clone()), &saved_off, &mut audio);
        assert_ne!(audio.original_audio_status(), RaStatus::Off);
        // Saved on with a folder, no flag: reading it too (the saved path is used).
        let saved_on = SoundSettings {
            ra_enabled: Some(true),
            ra_path: Some(nothing),
            ..SoundSettings::default()
        };
        let mut audio = tracing_audio(&root.0);
        start_audio_with(&root.0, None, &saved_on, &mut audio);
        assert_ne!(audio.original_audio_status(), RaStatus::Off);
        // Saved on with no folder at all: nothing to read, no error, the game's own sounds.
        let no_folder = SoundSettings {
            ra_enabled: Some(true),
            ..SoundSettings::default()
        };
        let mut audio = tracing_audio(&root.0);
        start_audio_with(&root.0, None, &no_folder, &mut audio);
        assert_eq!(audio.original_audio_status(), RaStatus::Off);
    }

    #[test]
    fn the_switch_on_without_files_reads_nothing_and_the_game_keeps_its_own_sounds() {
        let root = root_with("ra_missing", &["unit.move"]);
        let folder = root.0.join("no_such_folder").display().to_string();
        let mut audio = tracing_audio(&root.0);
        let saved = SoundSettings {
            ra_enabled: Some(true),
            ra_path: Some(folder),
            ..SoundSettings::default()
        };
        start_audio_with(&root.0, None, &saved, &mut audio);
        // Read, found nothing: no sound of the Red Alert files replaces any event.
        assert_eq!(settled_ra_status(&mut audio), RaStatus::Ready { mapped: 0 });
        assert_eq!(audio.original_audio_catalog().unwrap().sound_count(), 0);
        // The event still has the bank's sound, and plays it: no panic, no error.
        let mut voices = UnitVoices::new(AudioConfig::embedded().voices);
        assert!(voices.speak(UnitVoice::Move, Faction::Meridian, 10_000, &mut audio));
        assert_eq!(audio.take_trace().len(), 1);
    }

    #[test]
    fn the_master_test_is_heard_with_the_effects_and_the_voices_at_zero() {
        let root = root_with("master_test", &[TEST_SOUND]);
        let mut audio = tracing_audio(&root.0);
        let saved = SoundSettings {
            master: Some(80),
            effects: Some(0),
            voices: Some(0),
            ..SoundSettings::default()
        };
        start_audio_with(&root.0, None, &saved, &mut audio);
        play_test_sound(&mut audio, Volume::Master);
        play_test_sound(&mut audio, Volume::Effects);
        let gains: Vec<f32> = audio.take_trace().iter().map(|t| t.gain).collect();
        assert_eq!(gains.len(), 2, "{gains:?}");
        assert!(near(gains[0], 0.8), "master test: {gains:?}");
        assert!(
            near(gains[1], 0.0),
            "the effects test follows its slider: {gains:?}"
        );
    }

    #[test]
    fn the_test_sounds_are_in_the_group_of_their_slider_and_the_music_has_none() {
        let root = root_with("test_sound", &[TEST_SOUND]);
        let mut audio = tracing_audio(&root.0);
        start_audio_with(&root.0, None, &four_volumes(), &mut audio);
        // The click's own volume in the real bank is 0.8; here (a scratch bank) it is 1.0.
        play_test_sound(&mut audio, Volume::Master);
        play_test_sound(&mut audio, Volume::Effects);
        play_test_sound(&mut audio, Volume::Voices);
        play_test_sound(&mut audio, Volume::Music);
        let gains: Vec<f32> = audio.take_trace().iter().map(|t| t.gain).collect();
        assert_eq!(gains.len(), 3, "the music has no test sound: {gains:?}");
        assert!(
            near(gains[0], 0.9),
            "master test plays in the interface group, under the master volume only: {gains:?}"
        );
        assert!(near(gains[1], 0.5 * 0.9), "{gains:?}");
        assert!(near(gains[2], 0.3 * 0.9), "{gains:?}");
        // The test sound is one of the shipped bank (CC0), never a mapped Red Alert one.
        assert!(
            sf_audio::Bank::load(&assets().join("audio/bank.ron"))
                .unwrap()
                .get(TEST_SOUND)
                .is_some()
        );
    }
}
